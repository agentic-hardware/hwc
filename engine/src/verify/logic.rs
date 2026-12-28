//! Four-level logic simulation used to decide which switches, isolators, and load switches are
//! on in a given power state. Unknown firmware behaviour stays `Unknown`; it never resolves to
//! a convenient answer.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::device_model::{DeviceModel, IsoChannel};
use crate::verify::circuit::{Circuit, Node};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Low,
    High,
    Unknown,
    Float,
}

/// A switch pole, keyed by part index and **common pin id** (never by the common net, which two
/// poles may share).
pub type PoleKey = (usize, String);

/// What the controller's general-purpose pins do in a simulated state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McuPins {
    /// Firmware may do anything.
    Any,
    /// High impedance, as during reset.
    HighZ,
    /// Every pin drives this level.
    Drive(Level),
}

impl McuPins {
    fn driven(self) -> Option<Level> {
        match self {
            Self::Drive(l) => Some(l),
            Self::Any | Self::HighZ => None,
        }
    }
}

/// Weakest internal pull-up that isolator data sheets give for an enable pin.
pub const INTERNAL_PULL_UP_OHM: f64 = 150_000.0;
/// A driver behind less series resistance than this can fight a switch or another output.
pub const CONTENTION_MAX_OHM: f64 = 1_000.0;

/// Longest chain of nets that is followed.
const MAX_DEPTH: usize = 24;

pub struct LogicSim<'c, 'a> {
    pub ckt: &'c Circuit<'a>,
    /// Every node that is a supply output, energised or not.
    pub supply_nodes: &'c BTreeSet<Node>,
    /// Supply nodes that are energised in this state.
    pub powered: BTreeSet<Node>,
    /// Selected throw index of mechanically operated poles.
    pub poles: BTreeMap<PoleKey, usize>,
    /// Treat firmware pins, connector pins, and open-drain outputs as high impedance.
    pub released: bool,
    pub mcu: McuPins,
    /// Levels that firmware drives on single pins, by part index and pin id. They add to
    /// `McuPins::HighZ` and win over `McuPins::Drive`; under `McuPins::Any` they do nothing.
    pub mcu_overrides: BTreeMap<(usize, String), Level>,
    /// Mechanical poles without a selected throw touch neither contact (break-before-make).
    pub open_travel: bool,
}

/// Control pin and (normally-closed, normally-open) throw indices of an electronic SPDT switch.
pub fn electronic_control(ckt: &Circuit<'_>, part: usize) -> Option<(Node, usize, usize)> {
    let truth = ckt.parts[part].truth?;
    let ctrl = truth.pins.iter().find(|p| {
        p.direction == "input"
            && matches!(
                p.name.to_ascii_uppercase().as_str(),
                "IN" | "SEL" | "S" | "CTRL" | "CTL"
            )
    })?;
    let node = ckt.pin_node(part, &ctrl.pin_id)?;
    let throws = &ckt.parts[part].poles().first()?.throws;
    let named = |prefix: &str| {
        throws.iter().position(|t| {
            truth
                .pins
                .iter()
                .any(|p| &p.pin_id == t && p.name.to_ascii_uppercase().starts_with(prefix))
        })
    };
    Some((node, named("NC")?, named("NO")?))
}

/// Effective `(a_to_b, b_to_a)` flow of an isolator channel after strapped direction pins.
pub fn channel_flow(ckt: &Circuit<'_>, part: usize, index: usize, ch: &IsoChannel) -> (bool, bool) {
    match ch.dir.as_str() {
        "a_to_b" => return (true, false),
        "b_to_a" => return (false, true),
        _ => {}
    }
    let Some(DeviceModel::Isolator {
        dir_pins, channels, ..
    }) = ckt.parts[part].model
    else {
        return (true, true);
    };
    let pin = match dir_pins.len() {
        0 => return (true, true),
        1 => dir_pins.first(),
        n if n == channels.len() => dir_pins.get(index),
        _ => None,
    };
    match pin.and_then(|p| ckt.pin_node(part, p)) {
        Some(n) if ckt.is_gnd(n) => (false, true),
        Some(n) if !ckt.rails_at[n].is_empty() => (true, false),
        _ => (true, true),
    }
}

impl<'c, 'a> LogicSim<'c, 'a> {
    /// A state with unknown switch positions and unknown firmware.
    pub fn new(
        ckt: &'c Circuit<'a>,
        supply_nodes: &'c BTreeSet<Node>,
        powered: BTreeSet<Node>,
    ) -> Self {
        Self {
            ckt,
            supply_nodes,
            powered,
            poles: BTreeMap::new(),
            released: false,
            mcu: McuPins::Any,
            mcu_overrides: BTreeMap::new(),
            open_travel: false,
        }
    }

    /// Whether a switch or an output on `node` can be fought by another low-impedance driver.
    pub fn contention(&self, node: Node) -> bool {
        if self.ckt.is_gnd(node) || self.supply_nodes.contains(&node) {
            return false;
        }
        self.drives(node, &mut Vec::new()).contended()
    }

    /// Level that this state makes a general-purpose controller pin drive, if any.
    pub fn mcu_command(&self, part: usize, pin: &str) -> Option<Level> {
        let single = || self.mcu_overrides.get(&(part, pin.to_string())).copied();
        match self.mcu {
            McuPins::Any => None,
            _ if self.mcu_overrides.is_empty() => self.mcu.driven(),
            _ => single().or(self.mcu.driven()),
        }
    }

    pub fn level(&self, node: Node) -> Level {
        self.eval(node, &mut Vec::new())
    }

    fn pin_level(&self, part: usize, pin: &str, path: &mut Vec<Node>) -> Level {
        self.ckt
            .pin_node(part, pin)
            .map_or(Level::Float, |n| self.eval(n, path))
    }

    fn is_mechanical(&self, part: usize) -> bool {
        electronic_control(self.ckt, part).is_none()
    }

    /// Selected throw of a pole, from its mechanical position or its control pin.
    pub fn pole_throw(&self, part: usize, com_pin: &str) -> Option<usize> {
        self.throw_at(part, com_pin, &mut Vec::new())
    }

    fn throw_at(&self, part: usize, com_pin: &str, path: &mut Vec<Node>) -> Option<usize> {
        if let Some(&t) = self.poles.get(&(part, com_pin.to_string())) {
            return Some(t);
        }
        let (ctrl, nc, no) = electronic_control(self.ckt, part)?;
        match self.eval(ctrl, path) {
            Level::Low => Some(nc),
            Level::High => Some(no),
            _ => None,
        }
    }

    /// True when every supply pin of the part is energised.
    pub fn part_powered(&self, part: usize) -> bool {
        self.ckt.parts[part].supply_pins().iter().all(|p| {
            self.ckt
                .pin_node(part, p)
                .is_some_and(|n| !self.supply_nodes.contains(&n) || self.powered.contains(&n))
        })
    }

    /// Whether an isolator can pass a signal: `Low` = certainly off, `High` = certainly on.
    pub fn isolator_state(&self, part: usize) -> Level {
        self.isolator_at(part, &mut Vec::new())
    }

    fn isolator_at(&self, part: usize, path: &mut Vec<Node>) -> Level {
        let Some(DeviceModel::Isolator {
            en_pin,
            en_active_low,
            ..
        }) = self.ckt.parts[part].model
        else {
            return Level::Unknown;
        };
        if !self.part_powered(part) {
            return Level::Low;
        }
        match en_pin {
            None => Level::High,
            Some(p) => match (self.pin_level(part, p, path), en_active_low) {
                (Level::High, false) | (Level::Low, true) => Level::High,
                (Level::Low, false) | (Level::High, true) => Level::Low,
                _ => Level::Unknown,
            },
        }
    }

    fn eval(&self, node: Node, path: &mut Vec<Node>) -> Level {
        if self.ckt.is_gnd(node) {
            return Level::Low;
        }
        if self.supply_nodes.contains(&node) {
            return if self.powered.contains(&node) {
                Level::High
            } else {
                Level::Low
            };
        }
        if path.contains(&node) || path.len() > MAX_DEPTH {
            return Level::Float;
        }
        self.drives(node, path).resolve()
    }

    fn drives(&self, node: Node, path: &mut Vec<Node>) -> Drives {
        path.push(node);
        let mut seen = Drives::default();
        for i in 0..self.ckt.eps[node].len() {
            self.collect(node, i, path, &mut seen);
        }
        path.pop();
        seen.strong.retain(|l| *l != Level::Float);
        seen
    }

    /// Add whatever drives the far side of a switch. A closed switch joins the two nets, so a
    /// weak pull resistor on the far side stays weak; one in an unknown position may or may not.
    fn join(&self, part: usize, pin: &str, closed: bool, path: &mut Vec<Node>, seen: &mut Drives) {
        let Some(node) = self.ckt.pin_node(part, pin) else {
            return;
        };
        let far = if self.ckt.is_gnd(node) || self.supply_nodes.contains(&node) {
            Drives {
                strong: vec![self.eval(node, path)],
                ..Drives::default()
            }
        } else if path.contains(&node) || path.len() > MAX_DEPTH {
            return;
        } else {
            self.drives(node, path)
        };
        if closed {
            seen.merge(far);
        } else {
            seen.driven |= far.driven || far.sinks || !far.strong.is_empty();
            seen.weak |= far.weak || far.commanded.is_some() || far.g_high + far.g_low > 0.0;
        }
    }

    /// Add the contribution of endpoint `i` on `node`.
    fn collect(&self, node: Node, i: usize, path: &mut Vec<Node>, seen: &mut Drives) {
        let ep = self.ckt.eps[node][i];
        let part = self.ckt.parts[ep.part];
        if let Some((ohm, a, b)) = part.resistance_min() {
            let other = if ep.pin == a { b } else { a };
            match self.pin_level(ep.part, other, path) {
                Level::High => seen.g_high += 1.0 / ohm,
                Level::Low => seen.g_low += 1.0 / ohm,
                Level::Unknown if ohm < CONTENTION_MAX_OHM => seen.driven = true,
                Level::Unknown => seen.weak = true,
                Level::Float => {}
            }
            return;
        }
        let has = |pins: &[String]| pins.iter().any(|p| p == ep.pin);
        match part.model {
            Some(DeviceModel::SpdtSwitch { poles }) => {
                for pole in poles {
                    let throw = pole.throws.iter().position(|t| t == ep.pin);
                    if pole.com_pin != ep.pin && throw.is_none() {
                        continue;
                    }
                    match (self.throw_at(ep.part, &pole.com_pin, path), throw) {
                        (Some(sel), None) => {
                            self.join(ep.part, &pole.throws[sel], true, path, seen);
                        }
                        (Some(sel), Some(t)) if sel == t => {
                            self.join(ep.part, &pole.com_pin, true, path, seen);
                        }
                        (Some(_), Some(_)) => {}
                        (None, _) if self.open_travel && self.is_mechanical(ep.part) => {}
                        (None, Some(_)) => {
                            self.join(ep.part, &pole.com_pin, false, path, seen);
                        }
                        (None, None) => {
                            for t in &pole.throws {
                                self.join(ep.part, t, false, path, seen);
                            }
                        }
                    }
                }
            }
            Some(DeviceModel::LogicGate {
                op,
                in_pins,
                out_pins,
                ..
            }) => {
                if has(out_pins) && self.part_powered(ep.part) {
                    let ins: Vec<Level> = in_pins
                        .iter()
                        .map(|p| self.pin_level(ep.part, p, path))
                        .collect();
                    seen.strong.push(gate_output(op, &ins));
                }
            }
            Some(DeviceModel::Isolator {
                channels,
                sel_pin,
                en_pin,
                en_has_internal_pullup,
                ..
            }) => {
                if *en_has_internal_pullup
                    && en_pin.as_deref() == Some(ep.pin)
                    && self.part_powered(ep.part)
                {
                    seen.g_high += 1.0 / INTERNAL_PULL_UP_OHM;
                }
                for (i, ch) in channels.iter().enumerate() {
                    let (ab, ba) = channel_flow(self.ckt, ep.part, i, ch);
                    let src = if ch.b == ep.pin && ab {
                        &ch.a
                    } else if ch.a == ep.pin && ba {
                        &ch.b
                    } else {
                        continue;
                    };
                    match self.isolator_at(ep.part, path) {
                        Level::Low => {}
                        Level::High if sel_pin.is_none() => {
                            let l = self.pin_level(ep.part, src, path);
                            seen.strong.push(l);
                        }
                        _ => seen.driven = true,
                    }
                }
            }
            Some(DeviceModel::Mosfet {
                polarity,
                gate_pins,
                source_pins,
                drain_pins,
                ..
            }) => {
                let far = if has(drain_pins) {
                    source_pins
                } else if has(source_pins) {
                    drain_pins
                } else {
                    return;
                };
                let gate = gate_pins
                    .first()
                    .map_or(Level::Float, |g| self.pin_level(ep.part, g, path));
                let on = if polarity == "pmos" {
                    Level::Low
                } else {
                    Level::High
                };
                if let Some(p) = far.first()
                    && (gate == on || gate == Level::Unknown)
                {
                    self.join(ep.part, p, gate == on, path, seen);
                }
            }
            // A power-good output pulls low until its own regulator is up, then releases.
            Some(DeviceModel::Regulator {
                pg_pin: Some(pg),
                vout_pins,
                ..
            }) if pg == ep.pin => {
                let mut outs = self.ckt.pin_nodes(ep.part, vout_pins).into_iter();
                if !outs.all(|n| self.powered.contains(&n)) {
                    seen.strong.push(Level::Low);
                }
            }
            Some(DeviceModel::MomentarySwitch { .. }) | None => {}
            Some(DeviceModel::Mcu { reset_pin, .. })
                if self.mcu != McuPins::Any && reset_pin.as_deref() != Some(ep.pin) =>
            {
                if matches!(ep.dir, "output" | "bidir") {
                    seen.commanded = self.mcu_command(ep.part, ep.pin).or(seen.commanded);
                }
            }
            Some(_) if self.released || part.is_passive() => {}
            Some(_) => {
                seen.sinks |= ep.dir == "open_drain";
                seen.driven |= matches!(ep.dir, "output" | "bidir")
                    || (part.is_connector() && ep.dir == "passive");
            }
        }
    }
}

#[derive(Default)]
struct Drives {
    /// Levels from outputs and closed switches.
    strong: Vec<Level>,
    /// A low-impedance driver of unknown level.
    driven: bool,
    /// An open-drain output that may pull low.
    sinks: bool,
    /// An unknown level behind enough resistance to lose against any strong driver.
    weak: bool,
    /// Level that the simulated controller state asks for.
    commanded: Option<Level>,
    g_high: f64,
    g_low: f64,
}

impl Drives {
    fn merge(&mut self, far: Self) {
        self.strong.extend(far.strong);
        self.driven |= far.driven;
        self.sinks |= far.sinks;
        self.weak |= far.weak;
        self.commanded = self.commanded.or(far.commanded);
        self.g_high += far.g_high;
        self.g_low += far.g_low;
    }

    fn contended(&self) -> bool {
        let has = |l: Level| self.strong.contains(&l);
        (!self.strong.is_empty() && self.driven)
            || (has(Level::High) && (self.sinks || has(Level::Low)))
    }

    /// Strong drivers win unless something fights them; otherwise the resistor divider decides.
    fn resolve(self) -> Level {
        if let Some(first) = self.strong.first() {
            return if !self.contended() && self.strong.iter().all(|l| l == first) {
                *first
            } else {
                Level::Unknown
            };
        }
        if self.driven || self.sinks {
            return Level::Unknown;
        }
        if let Some(l) = self.commanded {
            return l;
        }
        let total = self.g_high + self.g_low;
        if self.weak {
            Level::Unknown
        } else if total == 0.0 {
            Level::Float
        } else if self.g_high >= 0.7 * total {
            Level::High
        } else if self.g_high <= 0.3 * total {
            Level::Low
        } else {
            Level::Unknown
        }
    }
}

fn gate_output(op: &str, ins: &[Level]) -> Level {
    let known = |l: &Level| matches!(l, Level::Low | Level::High);
    match op {
        "and" if ins.contains(&Level::Low) => Level::Low,
        "and" if ins.iter().all(|l| *l == Level::High) => Level::High,
        "not" => match ins.first() {
            Some(Level::Low) => Level::High,
            Some(Level::High) => Level::Low,
            _ => Level::Unknown,
        },
        "xor" if ins.iter().all(known) => {
            if ins.iter().filter(|l| **l == Level::High).count() % 2 == 1 {
                Level::High
            } else {
                Level::Low
            }
        }
        _ => Level::Unknown,
    }
}
