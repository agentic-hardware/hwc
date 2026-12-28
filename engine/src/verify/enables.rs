//! Enable pins in the states that firmware does not control: controller in reset, and hand
//! switches between their contacts, whatever level firmware drives then. Also proves that the controller can turn each supply off,
//! and that no low-impedance driver fights a switch or an output on a control net.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::{Diagnostic, DiagnosticCode};
use crate::ir::device_model::DeviceModel;
use crate::verify::CheckTracker;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::kill_switch::mechanical_poles;
use crate::verify::logic::{
    INTERNAL_PULL_UP_OHM, Level, LogicSim, McuPins, PoleKey, channel_flow, electronic_control,
};
use crate::verify::mna::{DcCase, NtcCorner};
use crate::verify::rails::loc;
use crate::verify::supplies::{Enable, PowerTree, SupplyKind, VOH_FRACTION};

/// Weakest pull-down that reliably beats the pull-up inside an isolator's enable pin.
const INTERNAL_PULL_DOWN_MAX_OHM: f64 = 25_000.0;
/// Enable-low threshold when the catalog gives none.
const DEFAULT_VIL_V: f64 = 0.4;
/// Smallest enable-high threshold, as a part of the supply, when the catalog gives none.
const DEFAULT_VIH_SHARE: f64 = 0.7;
/// Up to this many controller pins, every combination of their levels is tried.
const MAX_FREE_GPIOS: usize = 6;
/// Largest number of switch position combinations that are tried.
const MAX_POSITIONS: usize = 256;

/// Everything that can decide the level of one control net, traced back to the supplies.
#[derive(Default)]
struct Cone {
    nodes: BTreeSet<Node>,
    /// The start net plus every transistor gate, logic input, and select pin behind it.
    controls: BTreeSet<Node>,
    poles: Vec<(PoleKey, usize)>,
    /// General-purpose controller pins, by part index and pin id.
    mcu_gpios: Vec<(usize, String)>,
    /// A logic gate combines the state of a hand switch with something else.
    gated_switch: bool,
}

fn gpio(ckt: &Circuit<'_>, part: usize, pin: &str, dir: &str) -> bool {
    matches!(ckt.parts[part].model, Some(DeviceModel::Mcu { reset_pin, .. })
        if reset_pin.as_deref() != Some(pin) && matches!(dir, "bidir" | "output"))
}

impl Cone {
    fn trace(ckt: &Circuit<'_>, tree: &PowerTree, start: Node) -> Self {
        let hand = mechanical_poles(ckt);
        let mut wide = DcCase::new(tree.fixed(ckt, true), NtcCorner::Hot);
        for i in 0..ckt.parts.len() {
            for pole in ckt.parts[i].poles() {
                let com = ckt.pin_node(i, &pole.com_pin);
                for throw in pole.throws.iter().filter_map(|t| ckt.pin_node(i, t)) {
                    wide.closed.extend(com.map(|c| (c, throw)));
                }
            }
        }
        let mut cone = Self::default();
        cone.controls.insert(start);
        let mut queue = vec![start];
        let mut gates: BTreeSet<usize> = BTreeSet::new();
        while let Some(from) = queue.pop() {
            for node in tree.net.component(&[from], &wide).0 {
                if wide.fixed.contains_key(&node) || !cone.nodes.insert(node) {
                    continue;
                }
                for e in &ckt.eps[node] {
                    let has = |pins: &[String]| pins.iter().any(|p| p == e.pin);
                    let mut inputs: Vec<Node> = Vec::new();
                    match ckt.parts[e.part].model {
                        Some(DeviceModel::LogicGate {
                            in_pins, out_pins, ..
                        }) if has(out_pins) => {
                            gates.insert(e.part);
                            inputs.extend(ckt.pin_nodes(e.part, in_pins));
                        }
                        Some(DeviceModel::Mosfet {
                            gate_pins,
                            source_pins,
                            drain_pins,
                            ..
                        }) if has(source_pins) || has(drain_pins) => {
                            inputs.extend(ckt.pin_nodes(e.part, gate_pins));
                        }
                        Some(DeviceModel::Isolator {
                            channels,
                            en_pin,
                            sel_pin,
                            ..
                        }) => {
                            for (i, c) in channels.iter().enumerate() {
                                let (ab, ba) = channel_flow(ckt, e.part, i, c);
                                let source = match () {
                                    () if c.b == e.pin && ab => &c.a,
                                    () if c.a == e.pin && ba => &c.b,
                                    () => continue,
                                };
                                let pins = [Some(source), en_pin.as_ref(), sel_pin.as_ref()];
                                let found = pins.into_iter().flatten();
                                inputs.extend(found.filter_map(|p| ckt.pin_node(e.part, p)));
                            }
                        }
                        Some(DeviceModel::SpdtSwitch { .. }) => {
                            inputs.extend(electronic_control(ckt, e.part).map(|c| c.0));
                            for (key, throws) in hand.iter().filter(|(k, _)| k.0 == e.part) {
                                let entry = (key.clone(), *throws);
                                let touches = ckt.parts[e.part].poles().iter().any(|p| {
                                    p.com_pin == key.1 && (p.com_pin == e.pin || has(&p.throws))
                                });
                                if touches && !cone.poles.contains(&entry) {
                                    cone.poles.push(entry);
                                }
                            }
                        }
                        Some(DeviceModel::Mcu { .. }) => {
                            let pin = (e.part, e.pin.to_string());
                            if gpio(ckt, e.part, e.pin, e.dir) && !cone.mcu_gpios.contains(&pin) {
                                cone.mcu_gpios.push(pin);
                            }
                        }
                        _ => {}
                    }
                    inputs.retain(|n| !wide.fixed.contains_key(n));
                    cone.controls.extend(&inputs);
                    queue.extend(inputs);
                }
            }
        }
        cone.gated_switch = !gates.is_empty() && !cone.poles.is_empty();
        cone
    }

    /// Every combination of closed switch positions, or one switch at a time when there are
    /// too many.
    fn positions(&self) -> Vec<BTreeMap<PoleKey, usize>> {
        let mut out = vec![BTreeMap::new()];
        for (key, throws) in &self.poles {
            if out.len() * throws > MAX_POSITIONS {
                break;
            }
            out = out
                .iter()
                .flat_map(|base| {
                    (0..*throws).map(move |t| {
                        let mut pos: BTreeMap<PoleKey, usize> = base.clone();
                        pos.insert(key.clone(), t);
                        pos
                    })
                })
                .collect();
        }
        out
    }

    /// Independent levels of the controller pins: every combination, or, when there are too
    /// many, all alike and all alike but one.
    fn gpio_levels(&self) -> Vec<BTreeMap<(usize, String), Level>> {
        let k = self.mcu_gpios.len();
        let levels = |high: &dyn Fn(usize) -> bool| {
            let pins = self.mcu_gpios.iter().cloned().enumerate();
            pins.map(|(i, pin)| (pin, if high(i) { Level::High } else { Level::Low }))
                .collect()
        };
        if k <= MAX_FREE_GPIOS {
            return (0..1usize << k)
                .map(|m| levels(&|i| m >> i & 1 == 1))
                .collect();
        }
        let mut out = vec![levels(&|_| false), levels(&|_| true)];
        for one in 0..k {
            out.push(levels(&|i| i == one));
            out.push(levels(&|i| i != one));
        }
        out
    }
}

/// Every combination of hand-switch positions that can matter to `node`.
pub(super) fn positions_of(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    node: Node,
) -> Vec<BTreeMap<PoleKey, usize>> {
    Cone::trace(ckt, tree, node).positions()
}

/// Voltage of a control net in one simulated state.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Settled {
    Volts(f64, f64),
    Floating,
    /// Another part drives the net to a level that the design does not fix.
    Undetermined,
}

/// Solve the network around `node` with every output at the level that `sim` gives it.
fn settled(ckt: &Circuit<'_>, tree: &PowerTree, sim: &LogicSim<'_, '_>, node: Node) -> Settled {
    let mut closed: Vec<(Node, Node)> = Vec::new();
    for i in 0..ckt.parts.len() {
        if let Some(DeviceModel::Mosfet {
            polarity,
            gate_pins,
            source_pins,
            drain_pins,
            ..
        }) = ckt.parts[i].model
        {
            let first = |pins: &[String]| pins.first().and_then(|p| ckt.pin_node(i, p));
            let on = if polarity == "pmos" {
                Level::Low
            } else {
                Level::High
            };
            if first(gate_pins).is_some_and(|g| sim.level(g) == on) {
                closed.extend(first(source_pins).zip(first(drain_pins)));
            }
        }
        for pole in ckt.parts[i].poles() {
            let throw = sim
                .pole_throw(i, &pole.com_pin)
                .and_then(|t| ckt.pin_node(i, &pole.throws[t]));
            closed.extend(ckt.pin_node(i, &pole.com_pin).zip(throw));
        }
    }
    let mut range: Option<(f64, f64)> = None;
    for max in [false, true] {
        let mut case = DcCase::new(tree.fixed(ckt, max), NtcCorner::Hot);
        case.closed.clone_from(&closed);
        let (nodes, _) = tree.net.component(&[node], &case);
        for &n in &nodes {
            if case.fixed.contains_key(&n) {
                continue;
            }
            for e in &ckt.eps[n] {
                if let Some(DeviceModel::Isolator {
                    en_pin: Some(en),
                    en_has_internal_pullup: true,
                    ..
                }) = ckt.parts[e.part].model
                    && en == e.pin
                    && sim.part_powered(e.part)
                    && let Some((lo, hi)) = tree.drive_supply(ckt, e.part, e.pin)
                {
                    let v_sup = if max { hi } else { lo };
                    case.sink_a.push((n, -v_sup / INTERNAL_PULL_UP_OHM));
                }
                // The level of an output comes from the net; a controller pin brings its own.
                let mut level = sim.level(n);
                let output = match ckt.parts[e.part].model {
                    Some(DeviceModel::LogicGate { out_pins, .. }) => {
                        out_pins.iter().any(|p| p == e.pin) && sim.part_powered(e.part)
                    }
                    Some(DeviceModel::Isolator { channels, .. }) => {
                        sim.isolator_state(e.part) != Level::Low
                            && channels.iter().enumerate().any(|(i, c)| {
                                let (ab, ba) = channel_flow(ckt, e.part, i, c);
                                (c.b == e.pin && ab) || (c.a == e.pin && ba)
                            })
                    }
                    Some(DeviceModel::Mcu { .. }) if gpio(ckt, e.part, e.pin, e.dir) => {
                        match sim.mcu_command(e.part, e.pin) {
                            // A switch or output on the same net wins over the command. A pin that
                            // is driven on its own is the worst case, so it also counts next to
                            // a driver of unknown level.
                            Some(l)
                                if level == l
                                    || (level == Level::Unknown && sim.mcu == McuPins::HighZ) =>
                            {
                                level = l;
                                true
                            }
                            _ => false,
                        }
                    }
                    Some(DeviceModel::Ic { .. }) => e.dir == "output" && sim.part_powered(e.part),
                    _ => false,
                };
                if !output {
                    continue;
                }
                let volts = match level {
                    Level::Low => 0.0,
                    Level::High => match tree.drive_supply(ckt, e.part, e.pin) {
                        Some((_, hi)) if max => hi,
                        Some((lo, _)) => lo * VOH_FRACTION,
                        None => return Settled::Undetermined,
                    },
                    _ => return Settled::Undetermined,
                };
                case.fixed.insert(n, volts);
            }
        }
        for ntc in NtcCorner::BOTH {
            case.ntc = ntc;
            let solved = tree.net.solve(&[node], &case);
            let Some(v) = solved.and_then(|s| s.volts.get(&node).copied()) else {
                return Settled::Floating;
            };
            range = Some(range.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))));
        }
    }
    range.map_or(Settled::Floating, |(lo, hi)| Settled::Volts(lo, hi))
}

fn is_off(en: &Enable, s: Settled) -> bool {
    match s {
        Settled::Volts(_, hi) if !en.active_low => hi <= en.vil_v.unwrap_or(DEFAULT_VIL_V) + 1e-6,
        Settled::Volts(lo, _) => lo >= en.vih_v - 1e-6,
        _ => false,
    }
}

/// Parts in the supply chain of a controller. They must run before firmware does.
fn feeds_controller(ckt: &Circuit<'_>, tree: &PowerTree) -> BTreeSet<usize> {
    let mut queue: Vec<Node> = (0..ckt.parts.len())
        .filter(|&i| matches!(ckt.parts[i].model, Some(DeviceModel::Mcu { .. })))
        // The first supply pin is the core supply; others can be optional banks.
        .filter_map(|i| ckt.pin_node(i, ckt.parts[i].supply_pins().first()?))
        .collect();
    let mut seen: BTreeSet<Node> = BTreeSet::new();
    let mut out = BTreeSet::new();
    while let Some(n) = queue.pop() {
        if !seen.insert(n) {
            continue;
        }
        for s in tree.supplies.iter().filter(|s| s.vout.contains(&n)) {
            out.insert(s.part);
            queue.extend(&s.vin);
        }
    }
    out
}

struct Checker<'c, 'a> {
    ckt: &'c Circuit<'a>,
    tree: &'c PowerTree,
    errs: Vec<Diagnostic>,
    seen: BTreeSet<(usize, Node)>,
}

impl<'c, 'a> Checker<'c, 'a> {
    fn sim(&self, mcu: McuPins) -> LogicSim<'c, 'a> {
        let mut sim = LogicSim::new(self.ckt, &self.tree.supply_nodes, self.tree.live.clone());
        sim.mcu = mcu;
        sim
    }

    fn report(&mut self, part: usize, node: Node, on_switch: bool, msg: String) {
        if !self.seen.insert((part, node)) {
            return;
        }
        let diag = if on_switch {
            Diagnostic::error("KILLSWITCH_BACKPOWER_PATH", msg)
        } else {
            Diagnostic::coded(DiagnosticCode::ErcError, msg)
        };
        self.errs
            .push(diag.with_location(loc(self.ckt, Some(part), Some(node))));
    }

    /// Every control net behind an enable must have a defined level while the controller is in
    /// reset, with the switches in any position or in none.
    fn check_defined(&mut self, part: usize, cone: &Cone) -> bool {
        let mut states = vec![(BTreeMap::new(), true)];
        states.extend(cone.positions().into_iter().map(|p| (p, false)));
        let mut defined = true;
        for (poles, open) in states {
            let mut sim = self.sim(McuPins::HighZ);
            sim.poles = poles;
            sim.open_travel = open;
            for &n in &cone.controls {
                if sim.level(n) == Level::Float {
                    defined = false;
                    let msg = format!(
                        "{}: control net `{}` floats while the controller is in reset{}",
                        self.ckt.refdes(part),
                        self.ckt.label(n),
                        if open && !cone.poles.is_empty() {
                            " and the switch is between contacts"
                        } else {
                            ""
                        }
                    );
                    self.report(part, n, !cone.poles.is_empty(), msg);
                }
            }
        }
        defined
    }

    /// With the controller in reset and every switch between contacts, the output must be off.
    fn check_reset_off(&mut self, part: usize, node: Node, en: &Enable, cone: &Cone) {
        let mut sim = self.sim(McuPins::HighZ);
        sim.open_travel = true;
        let state = settled(self.ckt, self.tree, &sim, node);
        if state == Settled::Undetermined || is_off(en, state) {
            return;
        }
        let msg = format!(
            "{} enable net `{}` is not held off while the controller is in reset{}: {state:?}",
            self.ckt.refdes(part),
            self.ckt.label(node),
            if cone.poles.is_empty() {
                ""
            } else {
                " and the switch is between contacts"
            }
        );
        self.report(part, node, !cone.poles.is_empty(), msg);
    }

    /// With every switch between contacts, no levels that firmware drives may lift a switch pole,
    /// raise a control net that should be low, or turn the output on. A sense resistor that is
    /// strong against the pull-down of the pole does all three.
    fn check_open_travel_driven(&mut self, part: usize, node: Node, en: &Enable, cone: &Cone) {
        if cone.poles.is_empty() {
            return;
        }
        let (ckt, tree) = (self.ckt, self.tree);
        let grounded: Vec<Node> = cone
            .poles
            .iter()
            .filter_map(|((sw, com), _)| {
                let pole = ckt.parts[*sw].poles().iter().find(|p| p.com_pin == *com)?;
                let mut throws = pole.throws.iter().filter_map(|t| ckt.pin_node(*sw, t));
                let com = ckt.pin_node(*sw, com)?;
                (throws.any(|t| ckt.is_gnd(t)) && !is_fixed(ckt, tree, com)).then_some(com)
            })
            .collect();
        let is_low = |s: Settled| matches!(s, Settled::Volts(_, hi) if hi <= DEFAULT_VIL_V + 1e-6);
        let off_level = if en.active_low {
            Level::High
        } else {
            Level::Low
        };
        let when = "while the switch is between contacts and firmware drives its pins";
        for levels in cone.gpio_levels() {
            let mut sim = self.sim(McuPins::HighZ);
            sim.mcu_overrides = levels;
            sim.open_travel = true;
            for &pole in &grounded {
                let state = settled(ckt, tree, &sim, pole);
                if !is_low(state) {
                    let msg = format!(
                        "switch net `{}` does not stay below {DEFAULT_VIL_V} V {when}: {state:?}",
                        ckt.label(pole)
                    );
                    self.report(part, pole, true, msg);
                }
            }
            for &c in cone
                .controls
                .iter()
                .filter(|c| sim.level(**c) == Level::Low)
            {
                let state = settled(ckt, tree, &sim, c);
                if !is_low(state) {
                    let msg = format!(
                        "control net `{}` is not a valid low {when}: {state:?}",
                        ckt.label(c)
                    );
                    self.report(part, c, true, msg);
                }
            }
            let (level, state) = (sim.level(node), settled(ckt, tree, &sim, node));
            if level != off_level || !is_off(en, state) {
                let msg = format!(
                    "{} is not held off through `{}` {when}: {level:?}, {state:?}",
                    ckt.refdes(part),
                    ckt.label(node)
                );
                self.report(part, node, true, msg);
            }
        }
    }

    /// Whether the controller, with its pins at `level`, turns the supply off in every position.
    fn commanded_off(&self, node: Node, en: &Enable, cone: &Cone, level: Level) -> Vec<bool> {
        cone.positions()
            .into_iter()
            .map(|poles| {
                let mut sim = self.sim(McuPins::Drive(level));
                sim.poles = poles;
                is_off(en, settled(self.ckt, self.tree, &sim, node))
            })
            .collect()
    }

    fn check_authority(&mut self, part: usize, node: Node, en: &Enable, cone: &Cone) {
        let low = self.commanded_off(node, en, cone, Level::Low);
        let high = self.commanded_off(node, en, cone, Level::High);
        // A sense tap on a switch net gives the controller no control, and none is claimed.
        if !cone.gated_switch && low == high {
            return;
        }
        if low.iter().all(|off| *off) || high.iter().all(|off| *off) {
            return;
        }
        let msg = format!(
            "the controller cannot turn {} off through `{}` while the switches are on",
            self.ckt.refdes(part),
            self.ckt.label(node)
        );
        self.report(part, node, !cone.poles.is_empty(), msg);
    }

    /// An enable pin with its own pull-up needs an external pull-down that is strong enough.
    fn check_internal_pull_up(&mut self, part: usize, node: Node) {
        let mut case = DcCase::new(
            self.tree
                .fixed(self.ckt, false)
                .into_keys()
                .filter(|n| self.ckt.is_gnd(*n))
                .map(|n| (n, 0.0))
                .collect(),
            NtcCorner::Hot,
        );
        // One microamp into the net reads its resistance to ground in megohms.
        case.sink_a.push((node, -1e-6));
        let ohm = self
            .tree
            .net
            .solve(&[node], &case)
            .and_then(|s| s.volts.get(&node).copied())
            .map_or(f64::INFINITY, |v| v * 1e6);
        if ohm > INTERNAL_PULL_DOWN_MAX_OHM {
            let msg = format!(
                "{} pulls its enable net `{}` up internally; the pull-down is {ohm:.0} ohm but must be at most {INTERNAL_PULL_DOWN_MAX_OHM:.0} ohm",
                self.ckt.refdes(part),
                self.ckt.label(node)
            );
            self.report(part, node, true, msg);
        }
    }
}

/// Nodes of the rails that any kill switch cuts.
fn cut_nodes(ckt: &Circuit<'_>) -> BTreeSet<Node> {
    ckt.design
        .manifest
        .kill_switches
        .iter()
        .flat_map(|k| &k.cut_rails)
        .filter_map(|r| ckt.rail_node(r))
        .collect()
}

pub fn verify(ckt: &Circuit<'_>, tree: &PowerTree, tr: &mut CheckTracker) {
    let mut chk = Checker {
        ckt,
        tree,
        errs: Vec::new(),
        seen: BTreeSet::new(),
    };
    let mut watched: BTreeMap<Node, (usize, bool)> = BTreeMap::new();
    let steerable = |cone: &Cone| !cone.mcu_gpios.is_empty() || !cone.poles.is_empty();
    let always_on = feeds_controller(ckt, tree);
    for s in tree.supplies.iter().filter(|s| s.kind != SupplyKind::Efuse) {
        let Some(en) = s.en else { continue };
        let Some(node) = en.node.filter(|n| !is_fixed(ckt, tree, *n)) else {
            continue;
        };
        let cone = Cone::trace(ckt, tree, node);
        if !steerable(&cone) {
            continue; // A strap or divider from a supply: always on by design.
        }
        for &n in &cone.controls {
            watched.insert(n, (s.part, !cone.poles.is_empty()));
        }
        let defined = chk.check_defined(s.part, &cone);
        if always_on.contains(&s.part) {
            continue;
        }
        if defined {
            chk.check_reset_off(s.part, node, &en, &cone);
            chk.check_open_travel_driven(s.part, node, &en, &cone);
        }
        chk.check_authority(s.part, node, &en, &cone);
    }
    let cut = cut_nodes(ckt);
    for i in 0..ckt.parts.len() {
        let (en_pin, active_low, pulled_up) = match ckt.parts[i].model {
            Some(DeviceModel::Isolator {
                en_pin: Some(p),
                en_active_low,
                en_has_internal_pullup,
                ..
            }) => (p, *en_active_low, *en_has_internal_pullup),
            // Its level is checked with the thermal cut-off; here it only must not float.
            Some(DeviceModel::Charger { ce_pin, .. }) => (ce_pin, true, false),
            _ => continue,
        };
        let Some(node) = ckt.pin_node(i, en_pin).filter(|n| !is_fixed(ckt, tree, *n)) else {
            continue;
        };
        let cone = Cone::trace(ckt, tree, node);
        let charger = matches!(ckt.parts[i].model, Some(DeviceModel::Charger { .. }));
        let supply_cut = ckt.parts[i]
            .supply_pins()
            .iter()
            .filter_map(|p| ckt.pin_node(i, p))
            .any(|n| cut.contains(&n));
        if !steerable(&cone) || !(charger || supply_cut || !cone.poles.is_empty()) {
            continue;
        }
        for &n in &cone.controls {
            watched.insert(n, (i, !cone.poles.is_empty()));
        }
        let defined = chk.check_defined(i, &cone);
        if charger {
            continue;
        }
        if defined {
            // Without a live supply the threshold is out of reach, so the check fails.
            let v_sup = tree.drive_supply(ckt, i, en_pin);
            let en = Enable {
                node: Some(node),
                active_low,
                vil_v: None,
                vih_v: v_sup.map_or(f64::INFINITY, |(lo, _)| DEFAULT_VIH_SHARE * lo),
            };
            let mut sim = chk.sim(McuPins::HighZ);
            sim.open_travel = true;
            let want = if en.active_low {
                Level::High
            } else {
                Level::Low
            };
            let level = sim.level(node);
            if level != want {
                let msg = format!(
                    "isolator {} is not held off through `{}` while the controller is in reset and the switch is between contacts ({level:?})",
                    ckt.refdes(i),
                    ckt.label(node)
                );
                chk.report(i, node, true, msg);
            }
            chk.check_open_travel_driven(i, node, &en, &cone);
        }
        if pulled_up && !active_low {
            chk.check_internal_pull_up(i, node);
        }
    }
    tr.section("PWR-ENABLE-DEFAULTS", std::mem::take(&mut chk.errs));
    chk.seen.clear();
    check_contention(&mut chk, &watched);
    tr.section("PWR-DRIVER-CONTENTION", chk.errs);
}

fn is_fixed(ckt: &Circuit<'_>, tree: &PowerTree, node: Node) -> bool {
    ckt.is_gnd(node) || tree.supply_nodes.contains(&node)
}

/// No free-running output may share a net with a closed switch or another output.
fn check_contention(chk: &mut Checker<'_, '_>, watched: &BTreeMap<Node, (usize, bool)>) {
    let ckt = chk.ckt;
    let what = "is driven by a switch or output and, through less than 1 kohm, by another driver";
    for ((part, com), throws) in mechanical_poles(ckt) {
        let Some(node) = ckt.pin_node(part, &com) else {
            continue;
        };
        let fought = (0..throws).any(|t| {
            let mut sim = chk.sim(McuPins::Any);
            sim.poles.insert((part, com.clone()), t);
            sim.contention(node)
        });
        if fought {
            let msg = format!("switch net `{}` {what}", ckt.label(node));
            chk.report(part, node, true, msg);
        }
    }
    let sim = chk.sim(McuPins::Any);
    for (&node, &(part, on_switch)) in watched {
        if sim.contention(node) {
            let msg = format!("control net `{}` {what}", ckt.label(node));
            chk.report(part, node, on_switch, msg);
        }
    }
}
