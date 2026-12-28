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

impl LogicSim<'_, '_> {
    pub fn level(&self, node: Node) -> Level {
        self.eval(node, &mut Vec::new())
    }

    fn pin_level(&self, part: usize, pin: &str, path: &mut Vec<Node>) -> Level {
        self.ckt
            .pin_node(part, pin)
            .map_or(Level::Float, |n| self.eval(n, path))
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
        if path.contains(&node) || path.len() > 24 {
            return Level::Float;
        }
        path.push(node);
        let mut seen = Drives::default();
        for i in 0..self.ckt.eps[node].len() {
            self.collect(node, i, path, &mut seen);
        }
        path.pop();
        seen.resolve()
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
                Level::Unknown => seen.unknown = true,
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
                            let l = self.pin_level(ep.part, &pole.throws[sel], path);
                            seen.strong.push(l);
                        }
                        (Some(sel), Some(t)) if sel == t => {
                            let l = self.pin_level(ep.part, &pole.com_pin, path);
                            seen.strong.push(l);
                        }
                        (Some(_), Some(_)) => {}
                        (None, _) => seen.unknown = true,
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
                channels, sel_pin, ..
            }) => {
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
                        _ => seen.unknown = true,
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
                if gate == on {
                    if let Some(p) = far.first() {
                        let l = self.pin_level(ep.part, p, path);
                        seen.strong.push(l);
                    }
                } else if gate == Level::Unknown {
                    seen.unknown = true;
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
            Some(_) if self.released || part.is_passive() => {}
            Some(_) => {
                seen.unknown |= matches!(ep.dir, "output" | "bidir" | "open_drain")
                    || (part.is_connector() && ep.dir == "passive");
            }
        }
    }
}

#[derive(Default)]
struct Drives {
    strong: Vec<Level>,
    unknown: bool,
    g_high: f64,
    g_low: f64,
}

impl Drives {
    /// Strong drivers win; otherwise the resistor divider decides.
    fn resolve(mut self) -> Level {
        self.strong.retain(|l| *l != Level::Float);
        if let Some(first) = self.strong.first() {
            return if self.strong.iter().all(|l| l == first) {
                *first
            } else {
                Level::Unknown
            };
        }
        let total = self.g_high + self.g_low;
        if self.unknown {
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
