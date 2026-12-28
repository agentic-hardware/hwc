//! Off-state leakage: Kirchhoff sum of every catalog leakage bound into a dead power island.

use std::collections::BTreeSet;

use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::kill_switch::OffState;
use crate::verify::supplies::PowerTree;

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

/// Sum the leakage that crosses from live nodes into the dead island `dead rails + signals`.
pub fn sum(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    state: &OffState<'_, '_>,
    signals: &BTreeSet<Node>,
) -> Leakage {
    let island = |n: &Node| state.dead.contains(n) || signals.contains(n);
    let live_volts = |n: &Node| {
        state
            .sim
            .powered
            .contains(n)
            .then(|| tree.volts[*n].map_or(0.0, |(_, hi)| hi))
    };
    let mut total = Leakage::default();
    for (i, part) in ckt.parts.iter().enumerate() {
        let who = ckt.refdes(i);
        let nodes = |pins: &[String]| ckt.pin_nodes(i, pins);
        let node = |pin: &str| ckt.pin_node(i, pin);
        if let Some((ohm, a, b)) = part.resistance_min() {
            if let (Some(a), Some(b)) = (node(a), node(b)) {
                let volts = match (island(&a), island(&b)) {
                    (true, false) => live_volts(&b),
                    (false, true) => live_volts(&a),
                    _ => None,
                };
                if let Some(v) = volts {
                    total.add(who, v / ohm * 1e6, v / ohm * 1e6);
                }
            }
            continue;
        }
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
            ) if nodes(vin_pins).iter().any(|n| live_volts(n).is_some())
                && nodes(vout_pins).iter().any(island) =>
            {
                total.add(who, *lo, *hi);
            }
            Some(DeviceModel::Isolator {
                channels,
                max_leakage_ua_25c,
                max_leakage_ua_85c,
                ..
            }) => {
                let crosses = channels.iter().any(|c| match (node(&c.a), node(&c.b)) {
                    (Some(a), Some(b)) => island(&a) != island(&b),
                    _ => false,
                });
                if crosses {
                    total.add(who, *max_leakage_ua_25c, *max_leakage_ua_85c);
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
