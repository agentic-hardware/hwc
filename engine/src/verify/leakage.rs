//! Off-state leakage into a dead power island: an exact solve of the resistor network around it,
//! plus every catalog leakage bound that crosses its edge.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::kill_switch::{OffState, live_driver};
use crate::verify::mna::solve_resistors;
use crate::verify::supplies::PowerTree;

/// Resistance of a closed switch contact.
const CONTACT_OHM: f64 = 0.01;

#[derive(Debug, Default)]
pub struct Leakage {
    pub ua_25c: f64,
    pub ua_85c: f64,
    terms: Vec<(f64, String)>,
}

impl Leakage {
    fn add(&mut self, who: &str, ua_25c: f64, ua_85c: f64) {
        self.ua_25c += ua_25c;
        self.ua_85c += ua_85c;
        self.terms.push((ua_85c.max(ua_25c), who.to_string()));
    }

    /// The three largest contributors, for diagnostics.
    pub fn largest(&self) -> String {
        let mut terms = self.terms.clone();
        terms.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let top: Vec<String> = terms
            .iter()
            .take(3)
            .map(|(ua, who)| format!("{who} {ua:.1} uA"))
            .collect();
        top.join(", ")
    }
}

/// Voltage of every node that has a source of its own while the switch is off: live rails, and
/// the outputs of parts that still have power. The island and ground sit at 0 V.
fn sources(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    state: &OffState<'_, '_>,
    island: &BTreeSet<Node>,
) -> BTreeMap<Node, f64> {
    let top = |n: Node| tree.volts[n].map_or(0.0, |(_, hi)| hi);
    let mut fixed: BTreeMap<Node, f64> = island.iter().map(|n| (*n, 0.0)).collect();
    fixed.extend(ckt.gnd.map(|g| (g, 0.0)));
    for &n in &tree.supply_nodes {
        let live = state.sim.powered.contains(&n);
        fixed.entry(n).or_insert(if live { top(n) } else { 0.0 });
    }
    for (node, eps) in ckt.eps.iter().enumerate() {
        if fixed.contains_key(&node) {
            continue;
        }
        let volts = eps
            .iter()
            .filter(|e| {
                live_driver(ckt, &state.sim, &BTreeSet::new(), e.part, e.pin, e.dir).is_some()
            })
            .filter_map(|e| {
                // A module behind a connector drives no higher than its own supply.
                let module = || {
                    let pins = ckt.eps.iter().enumerate();
                    pins.filter(|(n, _)| state.sim.powered.contains(n))
                        .filter(|(_, eps)| {
                            eps.iter().any(|x| {
                                x.part == e.part && matches!(x.dir, "power_in" | "power_out")
                            })
                        })
                        .map(|(n, _)| top(n))
                        .reduce(f64::min)
                };
                tree.drive_supply(ckt, e.part, e.pin)
                    .map(|(_, hi)| hi)
                    .or_else(module)
            })
            .reduce(f64::max);
        if let Some(v) = volts {
            fixed.insert(node, v);
        }
    }
    fixed
}

/// Current through each resistor into the island, in microamps, with every node between the
/// sources and the island solved exactly.
fn resistive(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    state: &OffState<'_, '_>,
    island: &BTreeSet<Node>,
) -> Option<Vec<(usize, f64)>> {
    let fixed = sources(ckt, tree, state, island);
    let mut links: Vec<(usize, Node, Node, f64)> = Vec::new();
    for (i, part) in ckt.parts.iter().enumerate() {
        if let Some((ohm, a, b)) = part.resistance_min() {
            let ends = ckt.pin_node(i, a).zip(ckt.pin_node(i, b));
            links.extend(ends.map(|(a, b)| (i, a, b, ohm)));
        }
        for pole in part.poles() {
            let throws: Vec<Node> = match state.sim.pole_throw(i, &pole.com_pin) {
                Some(t) => ckt.pin_node(i, &pole.throws[t]).into_iter().collect(),
                // An unknown position counts as the one with the highest voltage.
                None => pole
                    .throws
                    .iter()
                    .filter_map(|t| ckt.pin_node(i, t))
                    .max_by(|a, b| {
                        let v = |n: &Node| fixed.get(n).copied().unwrap_or(0.0);
                        v(a).total_cmp(&v(b))
                    })
                    .into_iter()
                    .collect(),
            };
            if let Some(com) = ckt.pin_node(i, &pole.com_pin) {
                links.extend(throws.into_iter().map(|t| (i, com, t, CONTACT_OHM)));
            }
        }
    }
    let plain: Vec<(Node, Node, f64)> = links.iter().map(|l| (l.1, l.2, l.3)).collect();
    let volts = solve_resistors(&plain, &fixed, island)?;
    let mut out = Vec::new();
    for &(part, a, b, ohm) in &links {
        for (inside, outside) in [(a, b), (b, a)] {
            if island.contains(&inside) && !island.contains(&outside) {
                let ua = volts.get(&outside).copied().unwrap_or(0.0) / ohm * 1e6;
                if ua > 1e-9 {
                    out.push((part, ua));
                }
            }
        }
    }
    Some(out)
}

/// Sum the leakage that crosses from live nodes into the dead island `dead rails + signals`.
pub fn sum(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    state: &OffState<'_, '_>,
    signals: &BTreeSet<Node>,
) -> Leakage {
    let island = |n: &Node| state.dead.contains(n) || signals.contains(n);
    let live = |n: &Node| state.sim.powered.contains(n);
    let mut total = Leakage::default();
    let nodes: BTreeSet<Node> = state.dead.union(signals).copied().collect();
    match resistive(ckt, tree, state, &nodes) {
        Some(currents) => {
            for (part, ua) in currents {
                total.add(ckt.refdes(part), ua, ua);
            }
        }
        None => total.add(
            "an unsolvable resistor network",
            f64::INFINITY,
            f64::INFINITY,
        ),
    }
    for (i, part) in ckt.parts.iter().enumerate() {
        let who = ckt.refdes(i);
        let nodes = |pins: &[String]| ckt.pin_nodes(i, pins);
        let node = |pin: &str| ckt.pin_node(i, pin);
        // Does the part bridge a live, non-ground node and the island?
        let bridges = |x: &BTreeSet<Node>, y: &BTreeSet<Node>| {
            let outside = |n: &Node| !island(n) && !ckt.is_gnd(*n);
            (x.iter().any(island) && y.iter().any(outside))
                || (y.iter().any(island) && x.iter().any(outside))
        };
        match part.model {
            Some(
                DeviceModel::Regulator {
                    vin_pins,
                    vout_pins,
                    i_off_ua_25c: lo,
                    i_off_ua_85c: hi,
                    ..
                }
                | DeviceModel::Efuse {
                    vin_pins,
                    vout_pins,
                    i_off_ua_25c: lo,
                    i_off_ua_85c: hi,
                    ..
                }
                | DeviceModel::LoadSwitch {
                    vin_pins,
                    vout_pins,
                    i_sd_ua_25c: lo,
                    i_sd_ua_85c: hi,
                    ..
                },
            ) if nodes(vin_pins).iter().any(live) && nodes(vout_pins).iter().any(island) => {
                total.add(who, *lo, *hi);
            }
            Some(DeviceModel::Isolator {
                channels,
                leakage_per_channel,
                max_leakage_ua_25c,
                max_leakage_ua_85c,
                ..
            }) => {
                // Pins on the dead side of each channel that crosses the edge of the island.
                let dead_pins: BTreeSet<&str> = channels
                    .iter()
                    .filter_map(|c| {
                        let (a, b) = (node(&c.a)?, node(&c.b)?);
                        match (island(&a), island(&b)) {
                            (true, false) => Some(c.a.as_str()),
                            (false, true) => Some(c.b.as_str()),
                            _ => None,
                        }
                    })
                    .collect();
                // The bound covers one conductor or the whole package, as the catalog says.
                let count = if *leakage_per_channel {
                    dead_pins.len()
                } else {
                    dead_pins.len().min(1)
                };
                if count > 0 {
                    let k = count as f64;
                    total.add(who, k * max_leakage_ua_25c, k * max_leakage_ua_85c);
                }
            }
            Some(DeviceModel::LogicGate {
                out_pins,
                vcc_pin,
                i_off_ua_25c,
                i_off_ua_85c,
                ..
            }) if nodes(out_pins).iter().any(island)
                && node(vcc_pin).is_some_and(|n| !island(&n)) =>
            {
                total.add(who, *i_off_ua_25c, *i_off_ua_85c);
            }
            Some(DeviceModel::Ic {
                vcc_pins,
                max_leakage_ua_25c,
                max_leakage_ua_85c,
                ..
            }) if !nodes(vcc_pins).iter().any(island)
                && part
                    .inst
                    .pins
                    .values()
                    .filter_map(|n| ckt.node(n))
                    .any(|n| signals.contains(&n)) =>
            {
                total.add(who, *max_leakage_ua_25c, *max_leakage_ua_85c);
            }
            Some(
                DeviceModel::Diode {
                    anode_pins,
                    cathode_pins,
                    i_rev_ua_25c,
                    i_rev_ua_85c,
                    ..
                }
                | DeviceModel::Zener {
                    anode_pins,
                    cathode_pins,
                    i_rev_ua_25c,
                    i_rev_ua_85c,
                    ..
                },
            ) if bridges(&nodes(anode_pins), &nodes(cathode_pins)) => {
                total.add(who, *i_rev_ua_25c, *i_rev_ua_85c);
            }
            Some(DeviceModel::Mosfet {
                source_pins,
                drain_pins,
                i_dss_ua_25c,
                i_dss_ua_85c,
                ..
            }) if bridges(&nodes(source_pins), &nodes(drain_pins)) => {
                total.add(who, *i_dss_ua_25c, *i_dss_ua_85c);
            }
            // Analog switches have no leakage in the model, so the instance declares it.
            Some(DeviceModel::SpdtSwitch { poles }) => {
                let crosses = poles.iter().any(|p| {
                    let com = node(&p.com_pin).is_some_and(|n| island(&n));
                    let live_throw = p
                        .throws
                        .iter()
                        .filter_map(|t| node(t))
                        .any(|n| !island(&n) && !ckt.is_gnd(n));
                    com && live_throw
                });
                if crosses {
                    let ua = part.inst.prop_f64("leakage_ua").unwrap_or(0.0);
                    total.add(who, ua, ua);
                }
            }
            _ => {}
        }
    }
    total
}
