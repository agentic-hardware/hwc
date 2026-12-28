//! Capacitors that decide whether a part works at all: controller core supply, regulator output
//! bulk, and compensation. Each is measured on the fitted network, not read from a declaration.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, LINK_MAX_OHM, Node};
use crate::verify::mna::solve_resistors;
use crate::verify::rails::loc;
use crate::verify::supplies::PowerTree;

/// Catalog limits are printed with few digits, so allow for rounding.
const ROUNDING: f64 = 1e-6;

/// Capacitance from `node` to ground in microfarads, through any series and parallel network of
/// capacitors that does not pass another supply.
pub(super) fn to_ground_uf(ckt: &Circuit<'_>, tree: &PowerTree, node: Node) -> f64 {
    let Some(gnd) = ckt.gnd.filter(|g| *g != node) else {
        return 0.0;
    };
    let open = |n: Node| n == node || n == gnd || !tree.supply_nodes.contains(&n);
    // Capacitances combine like conductances, so 1/C stands in for resistance.
    let links: Vec<(Node, Node, f64)> = (0..ckt.parts.len())
        .filter_map(|i| {
            let Some(DeviceModel::Capacitor {
                c_uf, pin_a, pin_b, ..
            }) = ckt.parts[i].model
            else {
                return None;
            };
            let (a, b) = (ckt.pin_node(i, pin_a)?, ckt.pin_node(i, pin_b)?);
            (*c_uf > 0.0 && a != b && open(a) && open(b)).then_some((a, b, 1.0 / c_uf))
        })
        .collect();
    let fixed = BTreeMap::from([(node, 1.0), (gnd, 0.0)]);
    let ends = BTreeSet::from([node, gnd]);
    let Some(volts) = solve_resistors(&links, &fixed, &ends) else {
        return 0.0;
    };
    links
        .iter()
        .filter(|(a, b, _)| *a == node || *b == node)
        .filter_map(|&(a, b, x)| Some((1.0 - volts.get(if a == node { &b } else { &a })?) / x))
        .sum()
}

/// Capacitance from the output pins of a regulator to ground, counting capacitors behind closed
/// jumpers and shunts. Removable connectors do not count: the regulator must also be stable
/// while they are unplugged.
fn output_bulk_uf(ckt: &Circuit<'_>, part: usize, vout_pins: &[String]) -> f64 {
    let inst = ckt.parts[part].inst;
    let mut nets: BTreeSet<&str> = vout_pins
        .iter()
        .filter_map(|p| inst.pins.get(p))
        .map(String::as_str)
        .collect();
    let ends = |i: usize, a: &str, b: &str| {
        let pins = &ckt.parts[i].inst.pins;
        Some((pins.get(a)?.as_str(), pins.get(b)?.as_str()))
    };
    let grounded = |net: &str| ckt.node(net).is_some_and(|n| ckt.is_gnd(n));
    let links: Vec<(&str, &str)> = (0..ckt.parts.len())
        .filter_map(|i| match ckt.parts[i].model? {
            DeviceModel::JumperLink {
                r_ohm,
                closed: true,
                pin_a,
                pin_b,
            }
            | DeviceModel::Resistor {
                r_ohm,
                pin_a,
                pin_b,
                ..
            } if *r_ohm <= LINK_MAX_OHM => ends(i, pin_a, pin_b),
            _ => None,
        })
        .collect();
    loop {
        let before = nets.len();
        for &(a, b) in &links {
            if (nets.contains(a) || nets.contains(b)) && !grounded(a) && !grounded(b) {
                nets.extend([a, b]);
            }
        }
        if nets.len() == before {
            break;
        }
    }
    (0..ckt.parts.len())
        .filter_map(|i| {
            let Some(DeviceModel::Capacitor {
                c_uf, pin_a, pin_b, ..
            }) = ckt.parts[i].model
            else {
                return None;
            };
            let (a, b) = ends(i, pin_a, pin_b)?;
            ((nets.contains(a) && grounded(b)) || (nets.contains(b) && grounded(a)))
                .then_some(*c_uf)
        })
        .sum()
}

pub fn check(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (i, part) in ckt.parts.iter().enumerate() {
        let who = ckt.refdes(i);
        match part.model {
            Some(DeviceModel::Mcu {
                vcap_pins,
                vcap_range_uf: Some([lo, hi]),
                ..
            }) => {
                for node in ckt.pin_nodes(i, vcap_pins) {
                    let uf = to_ground_uf(ckt, tree, node);
                    if uf < lo * (1.0 - ROUNDING) || uf > hi * (1.0 + ROUNDING) {
                        errs.push(
                            Diagnostic::error(
                                "DECOUPLING_IMPEDANCE",
                                format!(
                                    "{who} core supply `{}` has {uf:.4} uF; it needs {lo}..{hi} uF",
                                    ckt.label(node)
                                ),
                            )
                            .with_measured(uf, if uf < *lo { *lo } else { *hi })
                            .with_location(loc(
                                ckt,
                                Some(i),
                                Some(node),
                            )),
                        );
                    }
                }
            }
            Some(DeviceModel::Regulator {
                vout_pins,
                min_vout_bulk_uf,
                comp_pin,
                comp_hf_cap_range_pf,
                ..
            }) => {
                if let Some(min) = min_vout_bulk_uf {
                    let uf = output_bulk_uf(ckt, i, vout_pins);
                    if uf < min * (1.0 - ROUNDING) {
                        errs.push(
                            Diagnostic::error(
                                "DECOUPLING_IMPEDANCE",
                                format!("{who} has {uf:.2} uF on its output; it needs {min} uF"),
                            )
                            .with_measured(uf, *min)
                            .with_location(loc(
                                ckt,
                                Some(i),
                                ckt.pin_nodes(i, vout_pins).first().copied(),
                            )),
                        );
                    }
                }
                if let (Some(pin), Some([lo, hi])) = (comp_pin, comp_hf_cap_range_pf)
                    && let Some(node) = ckt.pin_node(i, pin)
                {
                    let pf = to_ground_uf(ckt, tree, node) * 1e6;
                    if pf < lo * (1.0 - ROUNDING) || pf > hi * (1.0 + ROUNDING) {
                        errs.push(
                            Diagnostic::error(
                                "SPICE_INSTABILITY",
                                format!(
                                    "{who} has {pf:.0} pF straight from its compensation pin to ground; it needs {lo}..{hi} pF"
                                ),
                            )
                            .with_measured(pf, if pf < *lo { *lo } else { *hi })
                            .with_location(loc(ckt, Some(i), Some(node))),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    errs
}
