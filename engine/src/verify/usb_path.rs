//! Declared USB buses must really connect their two domains once the data switches are enabled:
//! right multiplexer throw, right polarity, and, for SuperSpeed, suitable coupling capacitors in
//! every lane and transmitters that face receivers.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::model::HighSpeedBus;
use crate::verify::circuit::{Circuit, Endpoint, Node};
use crate::verify::enables::positions_of;
use crate::verify::logic::{Level, LogicSim};
use crate::verify::mna::solve_resistors;
use crate::verify::supplies::PowerTree;

/// Series resistance that a USB data line tolerates.
const SERIES_MAX_OHM: f64 = 50.0;
/// Coupling capacitance that SuperSpeed links allow, in microfarads.
const AC_COUPLING_UF: [f64; 2] = [0.075, 0.265];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Polarity {
    Plus,
    Minus,
}

/// Transmit and receive pairs of a SuperSpeed link.
const SS_LANES: usize = 4;

/// A problem on a lane: message, node, and measured capacitance.
type Fault = (String, Node, Option<f64>);

/// Polarity in a pin or net name such as `D+`, `USB_DM`, `SSTXP1`, or `X_RX_N`. Later words
/// win, so a suffix such as `_C` or `_ISO` does not hide the polarity.
fn polarity(name: &str) -> Option<Polarity> {
    let up = name.to_ascii_uppercase();
    up.split(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '-'))
        .rev()
        .find_map(|word| {
            let word = word.trim_end_matches(|c: char| c.is_ascii_digit());
            let ends = |tails: &[&str]| tails.iter().any(|t| word.ends_with(t));
            if word == "P" || ends(&["D+", "DP", "TXP", "RXP"]) {
                Some(Polarity::Plus)
            } else if word == "N" || ends(&["D-", "DM", "DN", "TXN", "RXN"]) {
                Some(Polarity::Minus)
            } else {
                None
            }
        })
}

/// Direction of a SuperSpeed lane, seen from the part at one end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LaneDir {
    Tx,
    Rx,
}

/// Lane direction in a pin or net name such as `SSTXP1`, `TX1+`, or `X_RX_N`.
fn lane_dir(name: &str) -> Option<LaneDir> {
    let up = name.to_ascii_uppercase();
    up.split(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '-'))
        .rev()
        .find_map(|word| {
            let word: String = word.chars().filter(|c| !c.is_ascii_digit()).collect();
            match word.strip_prefix("SS").unwrap_or(&word) {
                "TX" | "TXP" | "TXN" | "TX+" | "TX-" => Some(LaneDir::Tx),
                "RX" | "RXP" | "RXN" | "RX+" | "RX-" => Some(LaneDir::Rx),
                _ => None,
            }
        })
}

type Graph = BTreeMap<Node, BTreeSet<Node>>;

/// Every node that `graph` connects to one of `starts`.
fn reach(graph: &Graph, starts: impl IntoIterator<Item = Node>) -> BTreeSet<Node> {
    let mut seen: BTreeSet<Node> = starts.into_iter().collect();
    let mut stack: Vec<Node> = seen.iter().copied().collect();
    while let Some(n) = stack.pop() {
        for &m in graph.get(&n).into_iter().flatten() {
            if seen.insert(m) {
                stack.push(m);
            }
        }
    }
    seen
}

struct Paths<'c, 'a> {
    ckt: &'c Circuit<'a>,
    edges: Graph,
    /// The edges that pass direct current: all but the capacitors.
    dc_edges: Graph,
    /// Series capacitors by their two nodes.
    caps: Vec<(usize, Node, Node, f64)>,
    /// Data switches that can never connect, with the reason.
    broken: Vec<(usize, Node, String)>,
}

impl<'c, 'a> Paths<'c, 'a> {
    fn build(ckt: &'c Circuit<'a>, tree: &PowerTree) -> Self {
        let mut p = Self {
            ckt,
            edges: BTreeMap::new(),
            dc_edges: BTreeMap::new(),
            caps: Vec::new(),
            broken: Vec::new(),
        };
        for i in 0..ckt.parts.len() {
            let part = ckt.parts[i];
            if let Some((ohm, a, b)) = part.resistance() {
                if ohm <= SERIES_MAX_OHM {
                    p.join_dc(tree, i, a, b);
                }
                continue;
            }
            match part.model {
                Some(DeviceModel::Capacitor {
                    pin_a, pin_b, c_uf, ..
                }) => {
                    if let Some((a, b)) = p.join(tree, i, pin_a, pin_b) {
                        p.caps.push((i, a, b, *c_uf));
                    }
                }
                Some(DeviceModel::ProtectionIc {
                    protected_pairs, ..
                }) => {
                    for [hv, lv] in protected_pairs {
                        p.join_dc(tree, i, hv, lv);
                    }
                }
                Some(DeviceModel::Isolator { .. }) => p.add_switch(tree, i),
                _ => {}
            }
        }
        p
    }

    /// Connect two pins, unless either sits on a supply or ground.
    fn join(&mut self, tree: &PowerTree, part: usize, a: &str, b: &str) -> Option<(Node, Node)> {
        let (a, b) = (self.ckt.pin_node(part, a)?, self.ckt.pin_node(part, b)?);
        let signal = |n: Node| !self.ckt.is_gnd(n) && !tree.supply_nodes.contains(&n);
        if a == b || !signal(a) || !signal(b) {
            return None;
        }
        self.edges.entry(a).or_default().insert(b);
        self.edges.entry(b).or_default().insert(a);
        Some((a, b))
    }

    /// Connect two pins with a path that also passes direct current.
    fn join_dc(&mut self, tree: &PowerTree, part: usize, a: &str, b: &str) {
        if let Some((a, b)) = self.join(tree, part, a, b) {
            self.dc_edges.entry(a).or_default().insert(b);
            self.dc_edges.entry(b).or_default().insert(a);
        }
    }

    /// Connect the channel group that is selected while the switch is enabled.
    fn add_switch(&mut self, tree: &PowerTree, part: usize) {
        let ckt = self.ckt;
        let Some(DeviceModel::Isolator {
            channels,
            en_pin,
            sel_pin,
            ..
        }) = ckt.parts[part].model
        else {
            return;
        };
        let sim_at = |poles| {
            let mut sim = LogicSim::new(ckt, &tree.supply_nodes, tree.live.clone());
            sim.poles = poles;
            sim
        };
        if let Some(en) = en_pin.as_ref().and_then(|p| ckt.pin_node(part, p)) {
            let never = positions_of(ckt, tree, en)
                .into_iter()
                .all(|poles| sim_at(poles).isolator_state(part) == Level::Low);
            if never {
                let why = format!("its enable net `{}` can never turn it on", ckt.label(en));
                self.broken.push((part, en, why));
                return;
            }
        }
        // Channels that share a pin are alternatives: the first is chosen by a low select pin.
        let select = sel_pin.as_ref().and_then(|p| ckt.pin_node(part, p));
        let chosen: Vec<usize> = match select.map(|n| sim_at(BTreeMap::new()).level(n)) {
            None => vec![0, 1],
            Some(Level::Low) => vec![0],
            Some(Level::High) => vec![1],
            Some(Level::Unknown) => vec![0, 1],
            Some(Level::Float) => {
                let n = select.unwrap_or_default();
                let why = format!("its select net `{}` floats", ckt.label(n));
                self.broken.push((part, n, why));
                return;
            }
        };
        for (i, ch) in channels.iter().enumerate() {
            let earlier = |pin: &str| {
                let before = channels[..i].iter();
                before.filter(|c| c.a == pin || c.b == pin).count()
            };
            let group = earlier(&ch.a).max(earlier(&ch.b));
            if chosen.contains(&group) {
                self.join_dc(tree, part, &ch.a, &ch.b);
            }
        }
    }

    /// Pins of parts in `domain` that can send or receive on the line, with their nodes.
    fn ends_in(&self, line: &BTreeSet<Node>, domain: &str) -> Vec<(Node, &Endpoint<'a>)> {
        let pins = line
            .iter()
            .flat_map(|&n| self.ckt.eps[n].iter().map(move |e| (n, e)));
        pins.filter(|(_, e)| {
            let part = self.ckt.parts[e.part];
            part.inst.domain == domain
                && !part.is_passive()
                && !matches!(e.dir, "ground" | "power_in" | "power_out" | "nc")
                && !matches!(
                    part.model,
                    None | Some(
                        DeviceModel::Isolator { .. }
                            | DeviceModel::ProtectionIc { .. }
                            | DeviceModel::Capacitor { .. }
                    )
                )
        })
        .collect()
    }

    /// Directions that the pins at one end of a lane, and the nets on them, claim.
    fn directions(&self, ends: &[(Node, &Endpoint<'a>)]) -> BTreeSet<LaneDir> {
        let mut out = BTreeSet::new();
        for (node, e) in ends {
            out.extend(match e.dir {
                "output" => Some(LaneDir::Tx),
                "input" => Some(LaneDir::Rx),
                _ => None,
            });
            out.extend(lane_dir(e.name));
            out.extend(self.ckt.nets_in[*node].iter().filter_map(|n| lane_dir(n)));
        }
        out
    }

    /// Capacitance in microfarads between two groups of nodes, with every capacitor of the line
    /// in its place: series and parallel parts combine. `None` when no value is defined.
    fn coupling_uf(
        &self,
        line: &BTreeSet<Node>,
        from: &BTreeSet<Node>,
        to: &BTreeSet<Node>,
    ) -> Option<f64> {
        // Nodes that direct current joins count as one, named after the lowest.
        let root = |n: Node| reach(&self.dc_edges, [n]).first().copied().unwrap_or(n);
        // A capacitor acts like a resistor of 1 / C.
        let links: Vec<(Node, Node, f64)> = self
            .caps
            .iter()
            .filter(|(_, a, b, _)| line.contains(a) && line.contains(b))
            .map(|&(_, a, b, uf)| (root(a), root(b), 1.0 / uf))
            .filter(|(a, b, _)| a != b)
            .collect();
        let mut fixed: BTreeMap<Node, f64> = to.iter().map(|&n| (root(n), 0.0)).collect();
        fixed.extend(from.iter().map(|&n| (root(n), 1.0)));
        let near = links.iter().flat_map(|&(a, b, _)| [a, b]).collect();
        let volts = solve_resistors(&links, &fixed, &near)?;
        // The current out of the group at one volt.
        let sources: BTreeSet<Node> = from.iter().map(|&n| root(n)).collect();
        let mut total = 0.0;
        for (a, b, ohm) in links {
            for (this, other) in [(a, b), (b, a)] {
                if sources.contains(&this) {
                    total += (volts.get(&this)? - volts.get(&other)?) / ohm;
                }
            }
        }
        Some(total)
    }

    /// Polarities named by the nets and by the pins at both ends. Pins of data switches carry
    /// channel names, not signal names, so they do not count.
    fn polarities(&self, line: &BTreeSet<Node>) -> BTreeSet<Polarity> {
        let nets = line.iter().flat_map(|n| self.ckt.nets_in[*n].iter());
        let pins = line
            .iter()
            .flat_map(|n| &self.ckt.eps[*n])
            .filter(|e| {
                let part = self.ckt.parts[e.part];
                !part.is_passive() && !matches!(part.model, Some(DeviceModel::Isolator { .. }))
            })
            .map(|e| &e.name);
        nets.chain(pins).filter_map(|n| polarity(n)).collect()
    }
}

/// Check that every SuperSpeed lane is coupled through suitable capacitors only, and that each
/// transmitter meets a receiver. Returns problems with a net and a measured value and limit.
fn check_lanes(paths: &Paths<'_, '_>, bus: &HighSpeedBus, lines: &[BTreeSet<Node>]) -> Vec<Fault> {
    let ckt = paths.ckt;
    let [lo, hi] = AC_COUPLING_UF;
    let fits = |uf: f64| (lo * (1.0 - 1e-9)..=hi * (1.0 + 1e-9)).contains(&uf);
    let mut faults: Vec<Fault> = Vec::new();
    let mut kinds: BTreeSet<(LaneDir, Polarity)> = BTreeSet::new();
    let mut connected = 0;
    for line in lines {
        let on_line = |a: &Node, b: &Node| line.contains(a) && line.contains(b);
        let caps = paths.caps.iter().filter(|(_, a, b, _)| on_line(a, b));
        let mut caps_fit = true;
        for &(part, a, _, uf) in caps {
            if !fits(uf) {
                caps_fit = false;
                let refdes = ckt.refdes(part);
                let msg =
                    format!("coupling capacitor {refdes} is {uf} uF; the link needs {lo}..{hi} uF");
                faults.push((msg, a, Some(uf)));
            }
        }
        let from = paths.ends_in(line, &bus.from_domain);
        let to = paths.ends_in(line, &bus.to_domain);
        let (Some(&(at, _)), false) = (from.first(), to.is_empty()) else {
            continue; // Already reported as not connected.
        };
        connected += 1;
        let nodes = |ends: &[(Node, &Endpoint<'_>)]| ends.iter().map(|e| e.0).collect();
        let (from_nodes, to_nodes): (BTreeSet<Node>, BTreeSet<Node>) = (nodes(&from), nodes(&to));
        let dc = reach(&paths.dc_edges, from_nodes.iter().copied());
        if !dc.is_disjoint(&to_nodes) {
            let msg = "a lane passes direct current; it needs a series coupling capacitor";
            faults.push((msg.to_string(), at, None));
            continue; // Both ends can be one node, whose names say nothing about direction.
        }
        if caps_fit {
            let total = paths.coupling_uf(line, &from_nodes, &to_nodes);
            if !total.is_some_and(fits) {
                let uf = total.unwrap_or(0.0);
                let msg = format!(
                    "the coupling capacitors of a lane combine to {uf:.4} uF; the link needs {lo}..{hi} uF"
                );
                faults.push((msg, at, Some(uf)));
            }
        }
        let (near, far) = (paths.directions(&from), paths.directions(&to));
        let single = |s: &BTreeSet<LaneDir>| s.first().copied().filter(|_| s.len() == 1);
        match (single(&near), single(&far)) {
            (Some(a), Some(b)) if a != b => {
                kinds.extend(paths.polarities(line).into_iter().map(|p| (a, p)));
            }
            (Some(a), Some(_)) => {
                let msg = format!("a lane joins {a:?} to {a:?}; transmit must meet receive");
                faults.push((msg, at, None));
            }
            _ => {
                let msg = format!(
                    "a lane has no single direction at each end: {near:?} in `{}`, {far:?} in `{}`",
                    bus.from_domain, bus.to_domain
                );
                faults.push((msg, at, None));
            }
        }
    }
    if faults.is_empty() && connected == SS_LANES && kinds.len() != SS_LANES {
        let at = lines[0].first().copied().unwrap_or_default();
        let msg = format!("its lanes are {kinds:?}, not one of each direction and polarity");
        faults.push((msg, at, None));
    }
    faults
}

fn check_bus(paths: &Paths<'_, '_>, bus: &HighSpeedBus, superspeed: bool) -> Vec<Diagnostic> {
    let ckt = paths.ckt;
    let mut errs = Vec::new();
    let fail = |code, msg: String, net: Option<&str>| {
        Diagnostic::coded(code, format!("bus `{}`: {msg}", bus.id)).with_location(Location {
            net: net.map(ToOwned::to_owned),
            ..Default::default()
        })
    };
    let mut lines: Vec<BTreeSet<Node>> = Vec::new();
    for net in &bus.nets {
        let Some(node) = ckt.node(net) else {
            let msg = format!("lists unknown net `{net}`");
            errs.push(fail(DiagnosticCode::Unconnected, msg, Some(net)));
            continue;
        };
        if lines.iter().any(|l| l.contains(&node)) {
            continue;
        }
        let line = reach(&paths.edges, [node]);
        let missing: Vec<&str> = [&bus.from_domain, &bus.to_domain]
            .into_iter()
            .filter(|d| paths.ends_in(&line, d).is_empty())
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            // Name only switches that touch this bus.
            let near = |part: usize| {
                let pins = ckt.parts[part].inst.pins.values();
                pins.filter_map(|n| ckt.node(n)).any(|n| line.contains(&n))
            };
            let why = paths
                .broken
                .iter()
                .find(|(part, ..)| near(*part))
                .map_or(String::new(), |(part, _, why)| {
                    format!(" ({}: {why})", ckt.refdes(*part))
                });
            let msg = format!("net `{net}` does not reach {missing:?} when enabled{why}");
            errs.push(fail(DiagnosticCode::Unconnected, msg, Some(net)));
        }
        if paths.polarities(&line).len() > 1 {
            let names: Vec<&str> = line.iter().map(|n| ckt.label(*n)).collect();
            let msg = format!("positive and negative data are swapped or shorted on {names:?}");
            errs.push(fail(DiagnosticCode::ErcError, msg, Some(net)));
        }
        lines.push(line);
    }
    let count = |p: Polarity| {
        let on = |l: &&BTreeSet<Node>| paths.polarities(l).contains(&p);
        lines.iter().filter(on).count()
    };
    // One pair, or a transmit and a receive pair.
    let pairs = if superspeed { 2 } else { 1 };
    if count(Polarity::Plus) < pairs || count(Polarity::Minus) < pairs {
        let msg = format!("its `nets` do not name {pairs} complete differential pair(s)");
        errs.push(fail(DiagnosticCode::Unconnected, msg, None));
    }
    if superspeed {
        if lines.len() != SS_LANES {
            let msg = format!(
                "its `nets` name {} separate lanes; a SuperSpeed link has {SS_LANES}",
                lines.len()
            );
            errs.push(fail(DiagnosticCode::Unconnected, msg, None));
        }
        for (msg, node, measured) in check_lanes(paths, bus, &lines) {
            let diag = fail(DiagnosticCode::ErcError, msg, Some(ckt.label(node)));
            errs.push(match measured {
                Some(uf) => diag.with_measured(uf, AC_COUPLING_UF[0]),
                None => diag,
            });
        }
    }
    errs
}

/// Check every declared USB bus; `None` when there is none.
pub fn check(ckt: &Circuit<'_>, tree: &PowerTree) -> Option<Vec<Diagnostic>> {
    let buses: Vec<(&HighSpeedBus, bool)> = ckt
        .design
        .manifest
        .high_speed_buses
        .iter()
        .filter_map(|b| {
            let proto = b.protocol.to_ascii_lowercase();
            let is = |p: &str| proto.starts_with(p);
            (is("usb2") || is("usb3")).then(|| (b, is("usb3")))
        })
        .collect();
    if buses.is_empty() {
        return None;
    }
    let paths = Paths::build(ckt, tree);
    Some(
        buses
            .into_iter()
            .flat_map(|(b, superspeed)| check_bus(&paths, b, superspeed))
            .collect(),
    )
}
