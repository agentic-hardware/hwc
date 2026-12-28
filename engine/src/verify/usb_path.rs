//! Declared USB buses must really connect their two domains once the data switches are enabled:
//! right multiplexer throw, right polarity, and suitable coupling capacitors.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::model::HighSpeedBus;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::enables::positions_of;
use crate::verify::logic::{Level, LogicSim};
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

struct Paths<'c, 'a> {
    ckt: &'c Circuit<'a>,
    edges: BTreeMap<Node, BTreeSet<Node>>,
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
            caps: Vec::new(),
            broken: Vec::new(),
        };
        for i in 0..ckt.parts.len() {
            let part = ckt.parts[i];
            if let Some((ohm, a, b)) = part.resistance() {
                if ohm <= SERIES_MAX_OHM {
                    p.join(tree, i, a, b);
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
                        p.join(tree, i, hv, lv);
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
                self.join(tree, part, &ch.a, &ch.b);
            }
        }
    }

    fn line(&self, start: Node) -> BTreeSet<Node> {
        let mut seen = BTreeSet::from([start]);
        let mut stack = vec![start];
        while let Some(n) = stack.pop() {
            for &m in self.edges.get(&n).into_iter().flatten() {
                if seen.insert(m) {
                    stack.push(m);
                }
            }
        }
        seen
    }

    /// Whether a part in `domain` can send or receive on the line.
    fn ends_in(&self, line: &BTreeSet<Node>, domain: &str) -> bool {
        line.iter().flat_map(|n| &self.ckt.eps[*n]).any(|e| {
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
        let line = paths.line(node);
        let missing: Vec<&str> = [&bus.from_domain, &bus.to_domain]
            .into_iter()
            .filter(|d| !paths.ends_in(&line, d))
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
        let [lo, hi] = AC_COUPLING_UF;
        for &(part, a, b, uf) in &paths.caps {
            let on_bus = lines.iter().any(|l| l.contains(&a) && l.contains(&b));
            if on_bus && !(lo..=hi).contains(&uf) {
                let msg = format!(
                    "coupling capacitor {} is {uf} uF; the link needs {lo}..{hi} uF",
                    ckt.refdes(part)
                );
                errs.push(
                    fail(DiagnosticCode::ErcError, msg, Some(ckt.label(a))).with_measured(uf, lo),
                );
            }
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
