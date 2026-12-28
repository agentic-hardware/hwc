//! Optional USB-PD sink and battery-charger safety. Each half is checked only when the product
//! declares it, and becomes `unknown` when the hardware is fitted but undeclared.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::contract::denominator::is_lowercase_sha256;
use crate::contract::diagnostic::{Diagnostic, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::{BatteryChargerSafetySpec, PdSinkSafetySpec};
use crate::verify::circuit::{Circuit, Node};
use crate::verify::ntc::{self, NtcStats};
use crate::verify::supplies::PowerTree;
use crate::verify::{CheckTracker, round_to};

/// VBUS capacitor rating floor for contracts of 9 V and above. The product file cannot lower it.
const VBUS_CAP_FLOOR_V: f64 = 35.0;
const PD_HIGH_VOLTAGE_V: f64 = 9.0;
const HYSTERESIS_MIN_C: f64 = 0.8;
const IWDG_MAX_S: f64 = 2.0;
const REQUIRED_BARRIERS: [&str; 5] = ["ovp", "uvp", "ocp", "ntc_cutoff", "secondary_protector"];

fn pd(msg: String) -> Diagnostic {
    Diagnostic::error("PD_SINK_UNPROTECTED", msg)
}

fn batt(msg: String) -> Diagnostic {
    Diagnostic::error("BATT_SAFETY_MISSING", msg)
}

fn at(ckt: &Circuit<'_>, part: usize, node: Node) -> Location {
    Location {
        refdes: Some(ckt.refdes(part).to_string()),
        net: Some(ckt.label(node).to_string()),
        ..Default::default()
    }
}

fn sections(
    design: &LoadedDesign,
) -> (Option<&PdSinkSafetySpec>, Option<&BatteryChargerSafetySpec>) {
    design.power_safety.as_ref().map_or((None, None), |p| {
        (p.pd_sink.as_ref(), p.battery_charger.as_ref())
    })
}

/// Envelope mode: check the declared limits only.
pub fn verify_declared(design: &LoadedDesign, tr: &mut CheckTracker) -> Value {
    let (pd_spec, charger) = sections(design);
    if let Some(p) = pd_spec {
        tr.section("PD-SINK-PROTECTION", check_pd_limits(p));
    }
    match charger {
        Some(c) => {
            let (errs, stats) = check_charger_limits(design, c);
            tr.section("BATT-SAFETY-BARRIERS", errs);
            stats_json(stats)
        }
        None if design.budget.battery_capacity_mah_nominal.is_some() => {
            tr.mark_unknown(
                "BATT-SAFETY-BARRIERS",
                batt("a battery is budgeted but [battery_charger] is missing".to_string()),
            );
            stats_json(None)
        }
        None => stats_json(None),
    }
}

/// Full-netlist mode: check the declared limits and the fitted parts.
pub fn verify(ckt: &Circuit<'_>, tree: &PowerTree, tr: &mut CheckTracker) -> Value {
    let design = ckt.design;
    let (pd_spec, charger_spec) = sections(design);
    let vbus = connector_nodes(ckt, |n| n.starts_with("VBUS"));
    match pd_spec {
        Some(p) => {
            let mut errs = check_pd_limits(p);
            errs.extend(check_pd_netlist(ckt, tree, p, &vbus));
            tr.section("PD-SINK-PROTECTION", errs);
        }
        None if !vbus.is_empty() => tr.mark_unknown(
            "PD-SINK-PROTECTION",
            pd("a USB power connector is fitted but [pd_sink] is missing".to_string()),
        ),
        None => {}
    }
    let fitted: Vec<usize> = (0..ckt.parts.len())
        .filter(|&i| matches!(ckt.parts[i].model, Some(DeviceModel::Charger { .. })))
        .collect();
    let Some(spec) = charger_spec else {
        if !fitted.is_empty() {
            tr.mark_unknown(
                "BATT-SAFETY-BARRIERS",
                batt("a battery charger is fitted but [battery_charger] is missing".to_string()),
            );
        }
        return stats_json(None);
    };
    let (mut errs, stats) = check_charger_limits(design, spec);
    errs.extend(check_barrier_parts(ckt));
    errs.extend(ntc::check_fitted_values(ckt, &spec.ntc_network));
    errs.extend(check_pack_protector(ckt));
    if fitted.is_empty() {
        errs.push(batt(
            "[battery_charger] is declared but no charger is fitted".to_string(),
        ));
    }
    for i in fitted {
        errs.extend(check_charger_part(ckt, tree, spec, stats.as_ref(), i));
    }
    tr.section("BATT-SAFETY-BARRIERS", errs);
    stats_json(stats)
}

fn stats_json(stats: Option<NtcStats>) -> Value {
    stats.map_or_else(
        || json!({ "ntc_cutoff": null }),
        |s| {
            json!({ "ntc_cutoff": {
                "trip_min_degc": round_to(s.trip_min_c, 2),
                "trip_max_degc": round_to(s.trip_max_c, 2),
                "hysteresis_min_degc": round_to(s.hysteresis_min_c, 2),
                "corners": 2048,
            }})
        },
    )
}

/// Nodes of USB power-connector pins whose catalog name satisfies `pred`. A USB power connector
/// is an external connector with at least one `VBUS` pin.
pub fn connector_nodes(ckt: &Circuit<'_>, pred: impl Fn(&str) -> bool) -> BTreeSet<Node> {
    (0..ckt.parts.len())
        .filter(|&i| {
            matches!(
                ckt.parts[i].model,
                Some(DeviceModel::Connector {
                    is_external: true,
                    ..
                })
            )
        })
        .filter(|&i| {
            !ckt.nodes_by_pin_name(i, |n| n.starts_with("VBUS"))
                .is_empty()
        })
        .flat_map(|i| ckt.nodes_by_pin_name(i, |n| pred(&n.to_ascii_uppercase())))
        .filter(|n| !ckt.is_gnd(*n))
        .collect()
}

fn check_pd_limits(p: &PdSinkSafetySpec) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let v = p.pd_max_contract_v;
    if !v.is_finite() || !(5.0..=48.0).contains(&v) {
        errs.push(pd(format!("pd_max_contract_v {v} V must be 5..48 V")));
    }
    if v >= PD_HIGH_VOLTAGE_V && p.vbus_cap_rated_min_v < VBUS_CAP_FLOOR_V {
        errs.push(
            pd(format!(
                "vbus_cap_rated_min_v {:.1} V is below the {VBUS_CAP_FLOOR_V:.0} V floor for a {v:.0} V contract",
                p.vbus_cap_rated_min_v
            ))
            .with_measured(p.vbus_cap_rated_min_v, VBUS_CAP_FLOOR_V),
        );
    }
    for (name, limit) in [
        ("vbus_tvs_v_rwm_min_v", p.vbus_tvs_v_rwm_min_v),
        ("vbus_efuse_abs_max_min_v", p.vbus_efuse_abs_max_min_v),
        ("vbus_cap_rated_min_v", p.vbus_cap_rated_min_v),
    ] {
        if !limit.is_finite() || limit < 1.05 * v {
            errs.push(pd(format!(
                "{name} {limit:.1} V is below 105 % of the {v:.0} V contract"
            )));
        }
    }
    errs
}

fn check_pd_netlist(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    p: &PdSinkSafetySpec,
    vbus: &BTreeSet<Node>,
) -> Vec<Diagnostic> {
    if vbus.is_empty() {
        return vec![pd(
            "[pd_sink] is declared but no external VBUS pin is wired".to_string(),
        )];
    }
    let mut errs = Vec::new();
    let v = p.pd_max_contract_v;
    let mut contract_nodes = vbus.clone();
    let (mut tvs, mut efuse) = (false, false);
    let tvs_min = p.vbus_tvs_v_rwm_min_v.max(v);
    let efuse_min = p.vbus_efuse_abs_max_min_v.max(v);
    for (i, part) in ckt.parts.iter().enumerate() {
        let on_vbus = |pins: &[String]| !ckt.pin_nodes(i, pins).is_disjoint(vbus);
        match part.model {
            Some(DeviceModel::Tvs {
                anode_pins,
                cathode_pins,
                v_rwm_v,
                ..
            }) if on_vbus(cathode_pins) || on_vbus(anode_pins) => {
                let returns = ckt.pin_nodes(i, anode_pins).iter().any(|n| ckt.is_gnd(*n));
                if on_vbus(cathode_pins) && returns && *v_rwm_v >= tvs_min - 1e-6 {
                    tvs = true;
                } else {
                    errs.push(
                        pd(format!(
                            "{} on VBUS must stand off {tvs_min:.1} V with its cathode on VBUS and anode on ground (rated {v_rwm_v:.1} V)",
                            ckt.refdes(i)
                        ))
                        .with_measured(*v_rwm_v, tvs_min),
                    );
                }
            }
            Some(DeviceModel::Efuse {
                vin_pins,
                abs_max_vin_v,
                ..
            }) if on_vbus(vin_pins) => {
                efuse = true;
                if *abs_max_vin_v < efuse_min - 1e-6 {
                    errs.push(
                        pd(format!(
                            "{} is rated {abs_max_vin_v:.1} V; VBUS needs {efuse_min:.1} V",
                            ckt.refdes(i)
                        ))
                        .with_measured(*abs_max_vin_v, efuse_min),
                    );
                }
            }
            _ => {}
        }
    }
    for s in &tree.supplies {
        if matches!(ckt.parts[s.part].model, Some(DeviceModel::Efuse { .. }))
            && !s.vin.is_disjoint(vbus)
        {
            contract_nodes.extend(&s.vout);
        }
    }
    if !tvs {
        errs.push(pd(format!(
            "no surge clamp rated {tvs_min:.1} V protects VBUS"
        )));
    }
    if !efuse {
        errs.push(pd(
            "no electronic fuse is fitted between VBUS and the product".to_string(),
        ));
    }
    let cap_min = if v >= PD_HIGH_VOLTAGE_V {
        p.vbus_cap_rated_min_v.max(VBUS_CAP_FLOOR_V)
    } else {
        p.vbus_cap_rated_min_v
    };
    for &node in &contract_nodes {
        for e in &ckt.eps[node] {
            if let Some(DeviceModel::Capacitor { v_rated_v, .. }) = ckt.parts[e.part].model
                && *v_rated_v < cap_min - 1e-6
            {
                errs.push(
                    pd(format!(
                        "{} on `{}` is rated {v_rated_v:.1} V; VBUS capacitors need {cap_min:.0} V",
                        ckt.refdes(e.part),
                        ckt.label(node)
                    ))
                    .with_measured(*v_rated_v, cap_min)
                    .with_location(at(ckt, e.part, node)),
                );
            }
        }
    }
    errs.extend(check_dead_battery_ties(ckt));
    errs.extend(check_cc_lines(ckt, p));
    errs
}

/// A sink with a flat battery is found only through the termination inside its CC protector, so
/// those pins must sit on the connector side of the CC lines.
fn check_dead_battery_ties(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (i, part) in ckt.parts.iter().enumerate() {
        let Some(DeviceModel::ProtectionIc { rpd_ties, .. }) = part.model else {
            continue;
        };
        for [rpd, cc] in rpd_ties {
            let (a, b) = (ckt.pin_node(i, rpd), ckt.pin_node(i, cc));
            if a.is_none() || a != b {
                let net = |p: &String| part.inst.pins.get(p).map_or("nothing", String::as_str);
                errs.push(pd(format!(
                    "{}.{rpd} is on `{}` but its dead-battery termination needs the connector CC net of pin {cc}, `{}`",
                    ckt.refdes(i),
                    net(rpd),
                    net(cc)
                )));
            }
        }
    }
    errs
}

/// Every connector CC pin must reach silicon only through a protector that survives VBUS.
fn check_cc_lines(ckt: &Circuit<'_>, p: &PdSinkSafetySpec) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let v = p.pd_max_contract_v;
    let lines = connector_nodes(ckt, |n| n == "CC1" || n == "CC2");
    if lines.is_empty() && v > 5.0 {
        errs.push(pd(
            "no connector CC pin is wired, so no contract can be negotiated".to_string(),
        ));
    }
    for node in lines {
        let mut protected = false;
        for e in &ckt.eps[node] {
            let part = ckt.parts[e.part];
            if let Some(DeviceModel::ProtectionIc {
                protected_pairs,
                hv_abs_max_v,
                lv_abs_max_v,
                ..
            }) = part.model
                && let Some([_, lv]) = protected_pairs.iter().find(|[hv, _]| hv == e.pin)
            {
                protected = *hv_abs_max_v >= v && *lv_abs_max_v >= p.cc_abs_max_v - 1e-6;
                if let Some(inner) = ckt.pin_node(e.part, lv) {
                    for q in ckt.eps[inner]
                        .iter()
                        .filter(|q| q.abs_max_v < p.cc_abs_max_v - 1e-6)
                    {
                        errs.push(
                            pd(format!(
                                "{}.{} on protected CC net `{}` is rated {:.1} V, below {:.1} V",
                                ckt.refdes(q.part),
                                q.pin,
                                ckt.label(inner),
                                q.abs_max_v,
                                p.cc_abs_max_v
                            ))
                            .with_measured(q.abs_max_v, p.cc_abs_max_v),
                        );
                    }
                }
            } else if !part.is_passive() && !part.is_connector() && e.abs_max_v < v {
                errs.push(
                    pd(format!(
                        "{}.{} ({:.1} V rated) sits on connector CC net `{}` without protection",
                        ckt.refdes(e.part),
                        e.pin,
                        e.abs_max_v,
                        ckt.label(node)
                    ))
                    .with_location(at(ckt, e.part, node)),
                );
            }
        }
        if !protected && v >= PD_HIGH_VOLTAGE_V {
            errs.push(pd(format!(
                "connector CC net `{}` has no protector rated for {v:.0} V",
                ckt.label(node)
            )));
        }
    }
    errs
}

fn check_charger_limits(
    design: &LoadedDesign,
    c: &BatteryChargerSafetySpec,
) -> (Vec<Diagnostic>, Option<NtcStats>) {
    let mut errs = Vec::new();
    if !(c.charger_vreg_v > 0.0 && c.charger_vreg_v <= c.charger_vreg_ceiling_v + 1e-9) {
        errs.push(
            batt(format!(
                "charge voltage {:.3} V is above the {:.3} V ceiling",
                c.charger_vreg_v, c.charger_vreg_ceiling_v
            ))
            .with_measured(c.charger_vreg_v, c.charger_vreg_ceiling_v),
        );
    }
    if c.charger_watchdog_cfg != "00" {
        errs.push(batt(format!(
            "charger watchdog must be `00`, got `{}`",
            c.charger_watchdog_cfg
        )));
    }
    if !(c.controller_iwdg_max_s > 0.0 && c.controller_iwdg_max_s <= IWDG_MAX_S + 1e-9) {
        errs.push(
            batt(format!(
                "controller watchdog {:.2} s must be at most {IWDG_MAX_S:.1} s",
                c.controller_iwdg_max_s
            ))
            .with_measured(c.controller_iwdg_max_s, IWDG_MAX_S),
        );
    }
    if !c.hw_ce_n_inhibit {
        errs.push(batt("hw_ce_n_inhibit must be true".to_string()));
    }
    let barriers = design
        .power_safety
        .as_ref()
        .map_or(&[][..], |p| p.barriers.as_slice());
    for kind in REQUIRED_BARRIERS {
        match barriers.iter().filter(|b| b.kind == kind).count() {
            0 => errs.push(batt(format!("safety barrier `{kind}` is missing"))),
            1 => {}
            n => errs.push(batt(format!(
                "safety barrier `{kind}` is declared {n} times"
            ))),
        }
    }
    for b in barriers {
        if !is_lowercase_sha256(&b.datasheet_sha256) || b.mpn.trim().is_empty() {
            errs.push(batt(format!(
                "barrier `{}` has no MPN or datasheet hash",
                b.kind
            )));
        }
        if !(b.rated_value > 0.0 && b.operating_max_value <= b.rated_value + 1e-9) {
            errs.push(
                batt(format!(
                    "barrier `{}` operates at {} {}, above its {} rating",
                    b.kind, b.operating_max_value, b.rated_unit, b.rated_value
                ))
                .with_measured(b.operating_max_value, b.rated_value),
            );
        }
    }
    let limit = design
        .budget
        .max_batt_charge_temp_degc
        .map_or(c.hw_charge_cutoff_max_degc, |b| {
            b.min(c.hw_charge_cutoff_max_degc)
        });
    let window_ok = c.regn_min_v > 0.0 && c.regn_max_v >= c.regn_min_v;
    let stats = window_ok
        .then(|| ntc::solve_corners(&c.ntc_network, c.regn_min_v, c.regn_max_v))
        .flatten();
    let Some(s) = stats else {
        errs.push(batt(
            "the thermistor cut-off network has no physical solution".to_string(),
        ));
        return (errs, None);
    };
    if s.trip_max_c > limit + 1e-6 {
        errs.push(
            batt(format!(
                "hot cut-off can trip as late as {:.2} degC, above {limit:.1} degC",
                s.trip_max_c
            ))
            .with_measured(s.trip_max_c, limit),
        );
    }
    if s.hysteresis_min_c < HYSTERESIS_MIN_C {
        errs.push(
            batt(format!(
                "cut-off hysteresis {:.2} degC is below {HYSTERESIS_MIN_C:.1} degC",
                s.hysteresis_min_c
            ))
            .with_measured(s.hysteresis_min_c, HYSTERESIS_MIN_C),
        );
    }
    if !s.short_ntc_safe {
        errs.push(batt(
            "a shorted thermistor would not inhibit charging".to_string(),
        ));
    }
    (errs, stats)
}

fn check_barrier_parts(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let barriers = ckt
        .design
        .power_safety
        .as_ref()
        .map_or(&[][..], |p| p.barriers.as_slice());
    for b in barriers {
        let parts: Vec<usize> = ckt
            .parts_with_role(&b.role_ref)
            .into_iter()
            .filter(|&i| ckt.parts[i].inst.mpn == b.mpn)
            .collect();
        if parts.is_empty() {
            errs.push(batt(format!(
                "barrier `{}` part {} (role `{}`) is not fitted",
                b.kind, b.mpn, b.role_ref
            )));
            continue;
        }
        let Some(target) = ckt.node(&b.net) else {
            errs.push(batt(format!(
                "barrier `{}` names unknown net `{}`",
                b.kind, b.net
            )));
            continue;
        };
        // The part may sense its net directly or through one filter resistor.
        let mut near: BTreeSet<Node> = BTreeSet::from([target]);
        for i in 0..ckt.parts.len() {
            if let Some((_, a, c)) = ckt.parts[i].resistance()
                && let (Some(a), Some(c)) = (ckt.pin_node(i, a), ckt.pin_node(i, c))
            {
                if a == target {
                    near.insert(c);
                } else if c == target {
                    near.insert(a);
                }
            }
        }
        let touches = parts.iter().any(|&i| {
            ckt.parts[i]
                .inst
                .pins
                .values()
                .filter_map(|n| ckt.node(n))
                .any(|n| near.contains(&n) && !ckt.is_gnd(n))
        });
        if !touches {
            errs.push(batt(format!(
                "barrier `{}` part {} is not connected to `{}`",
                b.kind, b.mpn, b.net
            )));
        }
    }
    errs
}

/// The secondary protector must switch series FETs between the cell and system ground.
fn check_pack_protector(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for i in ckt.parts_with_role("secondary_protector") {
        let drives = ckt.nodes_by_pin_name(i, |n| matches!(n, "COUT" | "DOUT"));
        let gated: BTreeSet<usize> = drives
            .iter()
            .flat_map(|n| ckt.eps[*n].iter())
            .filter(|e| match ckt.parts[e.part].model {
                Some(DeviceModel::Mosfet { gate_pins, .. }) => gate_pins.iter().any(|g| g == e.pin),
                _ => false,
            })
            .map(|e| e.part)
            .collect();
        if drives.len() < 2 || gated.len() < 2 {
            errs.push(batt(format!(
                "{} must drive separate charge and discharge FETs (found {})",
                ckt.refdes(i),
                gated.len()
            )));
        }
        for c in ckt.parts_with_role("battery_connector") {
            let grounded = ckt.eps.iter().enumerate().any(|(n, eps)| {
                ckt.is_gnd(n) && eps.iter().any(|e| e.part == c && e.dir == "ground")
            });
            if grounded {
                errs.push(batt(format!(
                    "{} connects the cell negative straight to ground, bypassing {}",
                    ckt.refdes(c),
                    ckt.refdes(i)
                )));
            }
        }
    }
    errs
}

fn check_charger_part(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    spec: &BatteryChargerSafetySpec,
    stats: Option<&NtcStats>,
    part: usize,
) -> Vec<Diagnostic> {
    let Some(DeviceModel::Charger {
        ce_pin,
        ts_pin,
        vbus_op_max_v,
        ..
    }) = ckt.parts[part].model
    else {
        return Vec::new();
    };
    let who = ckt.refdes(part);
    let inst = ckt.parts[part].inst;
    let mut errs = Vec::new();
    if spec.charger_abs_max_v > *vbus_op_max_v + 1e-9 {
        errs.push(batt(format!(
            "charger_abs_max_v {:.1} V is above the {vbus_op_max_v:.1} V operating limit of {who}",
            spec.charger_abs_max_v
        )));
    }
    if let Some(v) = inst.prop_f64("vreg_v")
        && v > spec.charger_vreg_ceiling_v + 1e-9
    {
        errs.push(
            batt(format!(
                "{who} is set to {v:.3} V, above the {:.3} V ceiling",
                spec.charger_vreg_ceiling_v
            ))
            .with_measured(v, spec.charger_vreg_ceiling_v),
        );
    }
    if let Some(cfg) = inst.prop_str("watchdog_cfg")
        && cfg != "00"
    {
        errs.push(batt(format!("{who} watchdog must be `00`, got `{cfg}`")));
    }
    let ts_ok = ts_pin.as_ref().is_none_or(|p| {
        ckt.pin_node(part, p).is_some_and(|n| {
            ckt.eps[n].iter().any(|e| {
                matches!(
                    ckt.parts[e.part].model,
                    Some(DeviceModel::NtcThermistor { .. })
                )
            })
        })
    });
    if !ts_ok {
        errs.push(batt(format!(
            "{who} temperature-sense pin has no thermistor"
        )));
    }
    match ckt.pin_node(part, ce_pin) {
        None => errs.push(batt(format!("{who} charge-enable pin is not wired"))),
        Some(n) if ckt.is_gnd(n) || tree.supply_nodes.contains(&n) => errs.push(
            batt(format!(
                "{who} charge-enable pin is tied to `{}`, so the hardware cut-off cannot act",
                ckt.label(n)
            ))
            .with_location(at(ckt, part, n)),
        ),
        Some(n) => {
            if let Some(s) = stats {
                errs.extend(ntc::check_fitted_cutoff(ckt, tree, spec, s, n));
            }
        }
    }
    errs
}
