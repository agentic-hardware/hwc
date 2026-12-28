//! Shorted rails, bypassed regulators, overloaded resistors, and outputs tied to a supply.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::logic::channel_flow;
use crate::verify::mna::solve_resistors;
use crate::verify::rails::{loc, mismatch};
use crate::verify::supplies::{PowerTree, SupplyKind};

/// Rated power of the smallest chip resistors in the catalog.
const RESISTOR_MAX_W: f64 = 0.1;
/// Resistances below this across a switch or regulator defeat it.
const BYPASS_MAX_OHM: f64 = 1000.0;

pub(super) fn check(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (node, rails) in ckt.rails_at.iter().enumerate() {
        if rails.len() > 1 || (!rails.is_empty() && ckt.is_gnd(node)) {
            let ids: Vec<&str> = rails.iter().map(|r| r.id.as_str()).collect();
            let what = if ckt.is_gnd(node) {
                " to ground"
            } else {
                " together"
            };
            errs.push(
                mismatch(format!("rails {ids:?} are shorted{what}")).with_location(loc(
                    ckt,
                    None,
                    Some(node),
                )),
            );
        }
    }
    let mut across: BTreeMap<(Node, Node), f64> = BTreeMap::new();
    for (i, part) in ckt.parts.iter().enumerate() {
        if let Some((ohm, a, b)) = part.resistance()
            && let (Some(a), Some(b)) = (ckt.pin_node(i, a), ckt.pin_node(i, b))
        {
            // Parallel resistors add their conductance.
            across
                .entry((a.min(b), a.max(b)))
                .and_modify(|r| *r = 1.0 / (1.0 / *r + 1.0 / ohm))
                .or_insert(ohm);
            check_dissipation(ckt, tree, i, (a, b, ohm), &mut errs);
        }
        for pole in part.poles() {
            let com = ckt.pin_node(i, &pole.com_pin);
            if com.is_some() && pole.throws.iter().any(|t| ckt.pin_node(i, t) == com) {
                errs.push(
                    mismatch(format!(
                        "{} pole {} is shorted to one of its own throws",
                        ckt.refdes(i),
                        pole.com_pin
                    ))
                    .with_location(loc(ckt, Some(i), com)),
                );
            }
        }
    }
    for s in tree
        .supplies
        .iter()
        .filter(|s| s.kind != SupplyKind::Derived)
    {
        for (&vin, &vout) in s
            .vin
            .iter()
            .flat_map(|a| s.vout.iter().map(move |b| (a, b)))
        {
            if vin == vout || bridge_ohm(ckt, tree, &across, vin, vout) < BYPASS_MAX_OHM {
                errs.push(
                    mismatch(format!(
                        "{} is bypassed between `{}` and `{}`",
                        ckt.refdes(s.part),
                        ckt.label(vin),
                        ckt.label(vout)
                    ))
                    .with_location(loc(ckt, Some(s.part), Some(vout))),
                );
            }
        }
    }
    for (node, eps) in ckt.eps.iter().enumerate() {
        if !ckt.is_gnd(node) && !tree.supply_nodes.contains(&node) {
            continue;
        }
        for e in eps {
            if drives_actively(ckt, e.part, e.pin, e.dir) {
                errs.push(
                    mismatch(format!(
                        "output {}.{} ({}) is tied directly to `{}`",
                        ckt.refdes(e.part),
                        e.pin,
                        e.name,
                        ckt.label(node)
                    ))
                    .with_location(loc(ckt, Some(e.part), Some(node))),
                );
            }
        }
    }
    errs
}

/// Resistance between two supply nodes through resistors alone, over any number of hops. Paths
/// through ground or another supply are not a bridge.
fn bridge_ohm(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    across: &BTreeMap<(Node, Node), f64>,
    from: Node,
    to: Node,
) -> f64 {
    let ends = BTreeSet::from([from, to]);
    let open = |n: &Node| ends.contains(n) || !(ckt.is_gnd(*n) || tree.supply_nodes.contains(n));
    let links: Vec<(Node, Node, f64)> = across
        .iter()
        .filter(|((a, b), _)| open(a) && open(b))
        .map(|((a, b), ohm)| (*a, *b, *ohm))
        .collect();
    // One volt from end to end, so the current into `to` is the conductance.
    let fixed = BTreeMap::from([(from, 1.0), (to, 0.0)]);
    let Some(volts) = solve_resistors(&links, &fixed, &ends) else {
        return 0.0;
    };
    let amps: f64 = links
        .iter()
        .filter(|(a, b, _)| *a == to || *b == to)
        .filter_map(|&(a, b, ohm)| Some(volts.get(if a == to { &b } else { &a })? / ohm))
        .sum();
    if amps > 0.0 {
        1.0 / amps
    } else {
        f64::INFINITY
    }
}

/// Whether a pin is a logic output that must never sit on a rail or on ground.
pub(super) fn drives_actively(ckt: &Circuit<'_>, part: usize, pin: &str, dir: &str) -> bool {
    match ckt.parts[part].model {
        Some(DeviceModel::LogicGate { out_pins, .. }) => out_pins.iter().any(|p| p == pin),
        Some(DeviceModel::Comparator { channels, .. }) => channels.iter().any(|c| c.out == pin),
        Some(DeviceModel::Isolator { channels, .. }) => {
            channels.iter().enumerate().any(|(i, c)| {
                let (ab, ba) = channel_flow(ckt, part, i, c);
                (c.b == pin && ab && !ba) || (c.a == pin && ba && !ab)
            })
        }
        Some(DeviceModel::Ic { .. }) => matches!(dir, "output" | "open_drain"),
        _ => false,
    }
}

fn check_dissipation(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    part: usize,
    (a, b, ohm): (Node, Node, f64),
    errs: &mut Vec<Diagnostic>,
) {
    let fixed = tree.fixed(ckt, true);
    if let (Some(va), Some(vb)) = (fixed.get(&a), fixed.get(&b)) {
        let watts = (va - vb).powi(2) / ohm;
        if watts > RESISTOR_MAX_W {
            errs.push(
                mismatch(format!(
                    "{} dissipates {watts:.2} W between `{}` and `{}`",
                    ckt.refdes(part),
                    ckt.label(a),
                    ckt.label(b)
                ))
                .with_measured(watts, RESISTOR_MAX_W)
                .with_location(loc(ckt, Some(part), Some(a))),
            );
        }
    }
}
