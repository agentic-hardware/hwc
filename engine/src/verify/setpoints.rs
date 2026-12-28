//! Regulator set-points and input-protection thresholds derived from the fitted dividers.

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::mna::{DcCase, NtcCorner};
use crate::verify::rails::{loc, mismatch};
use crate::verify::supplies::{PowerTree, rail_range};

/// Lowest VBUS at which a 5 V USB source is still valid.
const USB_VBUS_MIN_V: f64 = 4.5;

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
            Some(DeviceModel::Regulator { v_out_fixed_v, .. }) => {
                let Some(&vout) = s.vout.first() else {
                    continue;
                };
                let Some(v) = v_out_fixed_v.or_else(|| tree.feedback_setpoint(ckt, s.part)) else {
                    errs.push(
                        mismatch(format!("{who} has no valid feedback divider"))
                            .with_location(here(vout)),
                    );
                    continue;
                };
                for rail in &ckt.rails_at[vout] {
                    let (lo, hi) = rail_range(rail);
                    if v < lo - 1e-6 || v > hi + 1e-6 {
                        errs.push(
                            mismatch(format!(
                                "{who} regulates to {v:.3} V but rail `{}` is {lo:.3}..{hi:.3} V",
                                rail.id
                            ))
                            .with_measured(v, rail.v_nom_v)
                            .with_location(here(vout)),
                        );
                    }
                }
            }
            Some(DeviceModel::Efuse {
                en_uvlo_pin,
                ovlo_pin,
                v_ref_v,
                abs_max_vin_v,
                en_abs_max_v,
                ..
            }) => {
                let Some(&vin) = s.vin.first() else { continue };
                let trip = |pin: &str| {
                    let node = ckt.pin_node(s.part, pin)?;
                    tree.trip_voltage(ckt, node, vin, *v_ref_v)
                };
                let vin_min = pd.map_or_else(
                    || tree.volts[vin].map_or(0.0, |(lo, _)| lo),
                    |_| USB_VBUS_MIN_V,
                );
                match trip(en_uvlo_pin) {
                    Some(v) if v <= vin_min => {}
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
                    let ceiling = downstream_limit(ckt, s.vout.iter().copied()).min(*abs_max_vin_v);
                    match trip(ovlo) {
                        Some(v) if v > floor && v < ceiling => {}
                        v => errs.push(
                            Diagnostic::error(
                                "PD_SINK_UNPROTECTED",
                                format!(
                                    "{who} over-voltage lockout {v:?} V must lie between {floor:.2} V and {ceiling:.2} V"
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
