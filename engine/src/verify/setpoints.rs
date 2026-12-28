//! Regulator set-points and input-protection thresholds derived from the fitted dividers, at the
//! worst corner of resistor tolerance, reference tolerance, and feedback bias current.

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::mna::{DcCase, NtcCorner};
use crate::verify::rails::{loc, mismatch};
use crate::verify::supplies::{PowerTree, rail_range};

/// Lowest VBUS at which a 5 V USB source is still valid.
const USB_VBUS_MIN_V: f64 = 4.5;
/// Contracts up to this voltage never need more than [`OVLO_LOW_MAX_V`] past the input fuse.
const PD_LOW_MAX_V: f64 = 9.0;
const OVLO_LOW_MAX_V: f64 = 15.0;
/// Allowance for rounded catalog values.
const ROUNDING_V: f64 = 0.005;

pub fn check(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let pd = ckt
        .design
        .power_safety
        .as_ref()
        .and_then(|p| p.pd_sink.as_ref());
    for s in &tree.supplies {
        let here = |n: Node| loc(ckt, Some(s.part), Some(n));
        let who = ckt.refdes(s.part);
        match ckt.parts[s.part].model {
            Some(DeviceModel::Regulator {
                v_out_fixed_v,
                fb_pin,
                v_ref_v,
                v_ref_tol_pct,
                fb_bias_max_na,
                ..
            }) => {
                let Some(&vout) = s.vout.first() else {
                    continue;
                };
                let range = match (v_out_fixed_v, v_ref_v) {
                    (Some(v), _) => Some((*v, *v)),
                    (None, Some(v_ref)) => fb_pin
                        .as_ref()
                        .and_then(|p| ckt.pin_node(s.part, p))
                        .and_then(|fb| {
                            let reference = (*v_ref, *v_ref_tol_pct);
                            tree.trip_range(ckt, (fb, vout), reference, fb_bias_max_na * 1e-9)
                        }),
                    _ => None,
                };
                let Some((v_lo, v_hi)) = range else {
                    errs.push(
                        mismatch(format!("{who} has no valid feedback divider"))
                            .with_location(here(vout)),
                    );
                    continue;
                };
                for rail in &ckt.rails_at[vout] {
                    let (lo, hi) = rail_range(rail);
                    if v_lo < lo - ROUNDING_V || v_hi > hi + ROUNDING_V {
                        errs.push(
                            mismatch(format!(
                                "{who} regulates to {v_lo:.3}..{v_hi:.3} V over tolerance but rail `{}` is {lo:.3}..{hi:.3} V",
                                rail.id
                            ))
                            .with_measured(if v_hi > hi { v_hi } else { v_lo }, rail.v_nom_v)
                            .with_location(here(vout)),
                        );
                    }
                }
            }
            Some(DeviceModel::Efuse {
                en_uvlo_pin,
                ovlo_pin,
                v_ref_v,
                v_ref_tol_pct,
                abs_max_vin_v,
                en_abs_max_v,
                ..
            }) => {
                let Some(&vin) = s.vin.first() else { continue };
                let trip = |pin: &str| {
                    let node = ckt.pin_node(s.part, pin)?;
                    tree.trip_range(ckt, (node, vin), (*v_ref_v, *v_ref_tol_pct), 0.0)
                };
                let vin_min = pd.map_or_else(
                    || tree.volts[vin].map_or(0.0, |(lo, _)| lo),
                    |_| USB_VBUS_MIN_V,
                );
                match trip(en_uvlo_pin) {
                    Some((_, hi)) if hi <= vin_min => {}
                    v => errs.push(
                        mismatch(format!(
                            "{who} under-voltage lockout {v:?} V must be at or below {vin_min:.2} V"
                        ))
                        .with_location(here(vin)),
                    ),
                }
                if let Some(ovlo) = ovlo_pin {
                    let floor = pd.map_or_else(
                        || tree.volts[vin].map_or(0.0, |(_, hi)| hi),
                        |p| 1.05 * p.pd_max_contract_v,
                    );
                    let low_contract = pd.is_some_and(|p| p.pd_max_contract_v <= PD_LOW_MAX_V);
                    let ceiling = downstream_limit(ckt, s.vout.iter().copied())
                        .min(*abs_max_vin_v)
                        .min(if low_contract {
                            OVLO_LOW_MAX_V
                        } else {
                            f64::INFINITY
                        });
                    match trip(ovlo) {
                        Some((lo, hi)) if lo > floor && hi < ceiling => {}
                        v => errs.push(
                            Diagnostic::error(
                                "PD_SINK_UNPROTECTED",
                                format!(
                                    "{who} over-voltage lockout {v:?} V must lie between {floor:.2} V and {ceiling:.2} V over tolerance"
                                ),
                            )
                            .with_location(here(vin)),
                        ),
                    }
                }
                // Every input voltage the part survives must also be safe for its divider pins.
                for pin in std::iter::once(en_uvlo_pin).chain(ovlo_pin) {
                    let Some(node) = ckt.pin_node(s.part, pin) else {
                        continue;
                    };
                    let mut case = DcCase::new(tree.fixed(ckt, true), NtcCorner::Hot);
                    case.fixed.insert(vin, *abs_max_vin_v);
                    let v = tree
                        .net
                        .solve(&[node], &case)
                        .and_then(|r| r.volts.get(&node).copied());
                    if let Some(v) = v.filter(|v| v > en_abs_max_v) {
                        errs.push(
                            Diagnostic::error(
                                "PD_SINK_UNPROTECTED",
                                format!(
                                    "{who}.{pin} reaches {v:.2} V at {abs_max_vin_v:.1} V input, above its {en_abs_max_v:.1} V rating"
                                ),
                            )
                            .with_measured(v, *en_abs_max_v)
                            .with_location(here(node)),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    errs
}

/// Lowest input rating among the converters fed by `nodes`.
fn downstream_limit(ckt: &Circuit<'_>, nodes: impl Iterator<Item = Node>) -> f64 {
    let mut limit = f64::INFINITY;
    for node in nodes {
        for e in &ckt.eps[node] {
            let has = |pins: &[String]| pins.iter().any(|p| p == e.pin);
            match ckt.parts[e.part].model {
                Some(DeviceModel::Charger {
                    vbus_pins,
                    vbus_op_max_v,
                    ..
                }) if has(vbus_pins) => limit = limit.min(*vbus_op_max_v),
                Some(DeviceModel::Regulator {
                    vin_pins,
                    abs_max_vin_v,
                    ..
                }) if has(vin_pins) => limit = limit.min(*abs_max_vin_v),
                _ => {}
            }
        }
    }
    limit
}
