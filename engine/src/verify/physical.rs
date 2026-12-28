//! Optional RF coexistence and mechanical, thermal, and assembly checks.

use serde_json::{Value, json};

use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::{MechanicsSpec, RfChainSpec, VerificationMode};
use crate::verify::circuit::Circuit;
use crate::verify::{CheckTracker, round_to};

const RF_SECTIONS: [(&str, &str); 4] = [
    ("RF-BAND-PERFORMANCE", "RF_S11_OUT_OF_BAND"),
    ("RF-KEEPOUT-ISOLATION", "ANTENNA_KEEPOUT_VIOLATION"),
    ("RF-HARMONIC-DESENSE", "RF_HARMONIC_DESENSE"),
    ("RF-SAR-LIMITS", "RF_SAR_LIMIT_EXCEEDED"),
];

pub fn verify_rf(design: &LoadedDesign, ckt: Option<&Circuit<'_>>, tr: &mut CheckTracker) -> Value {
    let chains = &design.manifest.rf_chains;
    if chains.is_empty() {
        if !design.budget.required_rf_bands.is_empty() {
            for (id, sub) in RF_SECTIONS {
                tr.mark_unknown(
                    id,
                    Diagnostic::error(sub, "required_rf_bands are set but rf_chains is empty"),
                );
            }
        }
        return Value::Null;
    }
    let ids = RF_SECTIONS.map(|(id, _)| id);
    tr.section(ids[0], check_bands(design));
    tr.section(ids[1], chains.iter().flat_map(check_antenna).collect());
    if design.manifest.clocks.is_empty() {
        tr.mark_unknown(
            ids[2],
            Diagnostic::error(
                "RF_HARMONIC_DESENSE",
                "receivers are declared but no clocks are, so desense cannot be checked",
            ),
        );
    } else {
        tr.section(ids[2], check_harmonics(design));
    }
    let mut sar = check_sar(design);
    if let Some(ckt) = ckt {
        sar.extend(check_power_reduction_pin(ckt));
    }
    tr.section(ids[3], sar);
    json!({ "chains_checked": chains.len(), "clocks_checked": design.manifest.clocks.len() })
}

/// A combined band name such as `n77_n78` covers each of its parts.
fn covers(declared: &str, wanted: &str) -> bool {
    declared.eq_ignore_ascii_case(wanted)
        || declared
            .split(['_', '/'])
            .any(|t| t.eq_ignore_ascii_case(wanted))
}

fn check_bands(design: &LoadedDesign) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let bands = || design.manifest.rf_chains.iter().flat_map(|c| &c.bands);
    for want in &design.budget.required_rf_bands {
        if !bands().any(|b| covers(&b.name, want)) {
            errs.push(Diagnostic::error(
                "RF_S11_OUT_OF_BAND",
                format!("required band `{want}` has no RF chain"),
            ));
        }
    }
    for b in bands() {
        if !(b.f_low_mhz > 0.0 && b.f_high_mhz > b.f_low_mhz) {
            errs.push(Diagnostic::error(
                "RF_S11_OUT_OF_BAND",
                format!("band `{}` has an invalid frequency range", b.name),
            ));
        }
        if b.s11_db > b.max_s11_db + 1e-6 {
            errs.push(
                Diagnostic::error(
                    "RF_S11_OUT_OF_BAND",
                    format!(
                        "band `{}` return loss {:.1} dB is worse than {:.1} dB",
                        b.name, b.s11_db, b.max_s11_db
                    ),
                )
                .with_measured(b.s11_db, b.max_s11_db),
            );
        }
        if b.efficiency_pct < b.min_efficiency_pct - 1e-6 {
            errs.push(
                Diagnostic::error(
                    "RF_EFFICIENCY_LOW",
                    format!(
                        "band `{}` efficiency {:.1} % is below {:.1} %",
                        b.name, b.efficiency_pct, b.min_efficiency_pct
                    ),
                )
                .with_measured(b.efficiency_pct, b.min_efficiency_pct),
            );
        }
    }
    errs
}

fn check_antenna(c: &RfChainSpec) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (sub, what, unit, value, min) in [
        (
            "ANTENNA_KEEPOUT_VIOLATION",
            "antenna keepout",
            "mm",
            c.antenna_keepout_clear_mm,
            c.antenna_keepout_min_mm,
        ),
        (
            "RF_ISOLATION_LOW",
            "isolation",
            "dB",
            c.isolation_db,
            c.min_isolation_db,
        ),
    ] {
        if value < min - 1e-6 {
            errs.push(
                Diagnostic::error(
                    sub,
                    format!(
                        "RF chain `{}` {what} {value:.2} {unit} is below {min:.2} {unit}",
                        c.id
                    ),
                )
                .with_measured(value, min),
            );
        }
    }
    errs
}

fn check_harmonics(design: &LoadedDesign) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for clk in &design.manifest.clocks {
        for order in 1..=clk.max_harmonic {
            let f = clk.freq_mhz * f64::from(order);
            let spur = clk.fundamental_dbm - clk.rolloff_db_per_order * f64::from(order - 1);
            for band in design.manifest.rf_chains.iter().flat_map(|c| &c.bands) {
                if (band.f_low_mhz..=band.f_high_mhz).contains(&f) && spur > band.rx_noise_floor_dbm
                {
                    errs.push(
                        Diagnostic::error(
                            "RF_HARMONIC_DESENSE",
                            format!(
                                "clock `{}` harmonic {order} ({f:.2} MHz, {spur:.1} dBm) lands in band `{}` above its {:.1} dBm floor",
                                clk.name, band.name, band.rx_noise_floor_dbm
                            ),
                        )
                        .with_measured(spur, band.rx_noise_floor_dbm),
                    );
                }
            }
        }
    }
    errs
}

fn check_sar(design: &LoadedDesign) -> Vec<Diagnostic> {
    let b = &design.budget;
    let mut errs = Vec::new();
    if b.sar_fcc_1g_limit_w_per_kg.is_none() && b.sar_ce_10g_limit_w_per_kg.is_none() {
        errs.push(Diagnostic::error(
            "RF_SAR_LIMIT_EXCEEDED",
            "transmitters are declared but the budget has no SAR limit",
        ));
    }
    for c in &design.manifest.rf_chains {
        for (what, value, limit) in [
            (
                "1 g head",
                c.sar_head_1g_w_per_kg,
                b.sar_fcc_1g_limit_w_per_kg,
            ),
            (
                "10 g body",
                c.sar_body_10g_w_per_kg,
                b.sar_ce_10g_limit_w_per_kg,
            ),
        ] {
            if let Some(limit) = limit.filter(|l| value > l + 1e-6) {
                errs.push(
                    Diagnostic::error(
                        "RF_SAR_LIMIT_EXCEEDED",
                        format!(
                            "RF chain `{}` {what} SAR {value:.2} W/kg is above {limit:.2}",
                            c.id
                        ),
                    )
                    .with_measured(value, limit),
                );
            }
        }
    }
    errs
}

/// A cellular module's power-reduction input must be wired to the controller or its isolator.
fn check_power_reduction_pin(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for i in ckt.parts_with_role("modem") {
        let who = ckt.refdes(i);
        let here = |net: Option<String>| Location {
            refdes: Some(who.to_string()),
            net,
            ..Default::default()
        };
        let nodes = ckt.nodes_by_pin_name(i, |n| n.to_ascii_uppercase().starts_with("DPR"));
        let driven = nodes.iter().any(|n| {
            ckt.eps[*n].iter().any(|e| {
                matches!(
                    ckt.parts[e.part].model,
                    Some(DeviceModel::Mcu { .. } | DeviceModel::Isolator { .. })
                )
            })
        });
        if !driven
            || !ckt.parts[i]
                .inst
                .prop_bool("dpr_default_reduced")
                .unwrap_or(false)
        {
            errs.push(
                Diagnostic::error(
                    "RF_SAR_LIMIT_EXCEEDED",
                    format!("{who} power-reduction pin must be controller-driven and default to reduced power"),
                )
                .with_location(here(nodes.first().map(|n| ckt.label(*n).to_string()))),
            );
        }
    }
    errs
}

pub fn verify_mechanics(design: &LoadedDesign, tr: &mut CheckTracker) -> Value {
    let Some(m) = &design.mechanics else {
        if design.manifest.mode == VerificationMode::Envelope {
            tr.mark_unknown(
                "MEC-Z-STACKUP",
                Diagnostic::error("Z_STACKUP_OVERFLOW", "envelope designs need mechanics.toml"),
            );
        }
        return Value::Null;
    };
    let mut worst_z = 0.0f64;
    if m.z_columns.is_empty() {
        tr.mark_unknown(
            "MEC-Z-STACKUP",
            Diagnostic::error("Z_STACKUP_OVERFLOW", "mechanics.toml has no z_columns"),
        );
    } else {
        let (errs, z) = check_z(design, m);
        worst_z = z;
        tr.section("MEC-Z-STACKUP", errs);
    }
    let swell = check_swell(design, m, tr);
    tr.section("MEC-KEEPOUT-COLLISION", check_keepouts(m));
    tr.section(
        "MEC-FPC-BEND",
        m.fpc_routes
            .iter()
            .filter(|f| f.bend_radius_mm < f.min_bend_radius_mm - 1e-6)
            .map(|f| {
                Diagnostic::error(
                    "FPC_BEND_RADIUS_VIOLATION",
                    format!(
                        "flex `{}` bends at {:.2} mm; {:.2} mm is the minimum",
                        f.name, f.bend_radius_mm, f.min_bend_radius_mm
                    ),
                )
                .with_measured(f.bend_radius_mm, f.min_bend_radius_mm)
            })
            .collect(),
    );
    tr.section(
        "MEC-ASSEMBLY-REACH",
        m.assembly_steps
            .iter()
            .filter(|s| !s.accessible)
            .map(|s| {
                Diagnostic::error(
                    "ASSEMBLY_UNREACHABLE",
                    format!(
                        "assembly step {} `{}` is blocked by {}",
                        s.step,
                        s.name,
                        s.blocked_by.as_deref().unwrap_or("an unnamed part")
                    ),
                )
            })
            .collect(),
    );
    let (errs, thermal) = check_thermal(design, m);
    tr.section("THM-MULTILAYER-LIMITS", errs);
    json!({
        "max_z_worst_case_mm": round_to(worst_z, 3),
        "battery_swell_pct": swell.map(|s| round_to(s, 2)),
        "thermal": thermal,
    })
}

fn check_z(design: &LoadedDesign, m: &MechanicsSpec) -> (Vec<Diagnostic>, f64) {
    let limit = design.budget.z_max_mm;
    let mut errs = Vec::new();
    let mut worst = 0.0f64;
    for col in &m.z_columns {
        let nominal: f64 = col.slices.iter().map(|s| s.nominal_mm).sum();
        let tol: f64 = col.slices.iter().map(|s| s.tol_mm.abs()).sum();
        let rss = col
            .slices
            .iter()
            .map(|s| s.tol_mm.powi(2))
            .sum::<f64>()
            .sqrt();
        worst = worst.max(nominal + tol);
        if col.slices.is_empty() || nominal + tol > limit + 1e-6 {
            errs.push(
                Diagnostic::error(
                    "Z_STACKUP_OVERFLOW",
                    format!(
                        "column `{}` is {nominal:.2} mm nominal, {:.2} mm statistical, {:.2} mm worst case; the limit is {limit:.2} mm",
                        col.name,
                        nominal + rss,
                        nominal + tol
                    ),
                )
                .with_measured(nominal + tol, limit),
            );
        }
    }
    (errs, worst)
}

fn check_swell(design: &LoadedDesign, m: &MechanicsSpec, tr: &mut CheckTracker) -> Option<f64> {
    let has_battery = design.budget.battery_capacity_mah_nominal.is_some();
    let Some(cav) = &m.battery_cavity else {
        if has_battery && design.manifest.mode == VerificationMode::Envelope {
            tr.mark_unknown(
                "MEC-BATTERY-SWELL",
                Diagnostic::error(
                    "Z_STACKUP_OVERFLOW",
                    "a battery is budgeted but mechanics.toml has no battery_cavity",
                ),
            );
        }
        return None;
    };
    let free = cav.cavity_z_mm - cav.cell_nominal_z_mm - cav.thermal_break_mm;
    let pct = free / cav.cell_nominal_z_mm * 100.0;
    let min = cav
        .min_swell_pct
        .max(design.budget.battery_eol_swell_pct_min.unwrap_or(0.0));
    let mut errs = Vec::new();
    if !pct.is_finite() || pct < min - 1e-6 {
        errs.push(
            Diagnostic::error(
                "Z_STACKUP_OVERFLOW",
                format!("battery cavity allows {pct:.2} % swelling; {min:.1} % is the minimum"),
            )
            .with_measured(pct, min),
        );
    }
    tr.section("MEC-BATTERY-SWELL", errs);
    Some(pct)
}

fn check_keepouts(m: &MechanicsSpec) -> Vec<Diagnostic> {
    const EPS: f64 = 1e-4;
    let mut errs = Vec::new();
    for (i, a) in m.keepouts_3d.iter().enumerate() {
        if (0..3).any(|k| a.bbox_mm[k] >= a.bbox_mm[k + 3]) {
            errs.push(Diagnostic::coded(
                DiagnosticCode::Collision,
                format!("keepout `{}` has an empty or inverted box", a.refdes),
            ));
        }
        for b in &m.keepouts_3d[i + 1..] {
            let overlap = (0..3).all(|k| {
                a.bbox_mm[k] < b.bbox_mm[k + 3] - EPS && b.bbox_mm[k] < a.bbox_mm[k + 3] - EPS
            });
            if overlap {
                errs.push(
                    Diagnostic::coded(
                        DiagnosticCode::Collision,
                        format!("keepouts `{}` and `{}` overlap", a.refdes, b.refdes),
                    )
                    .with_location(Location {
                        refdes: Some(a.refdes.clone()),
                        layer: Some(a.layer.clone()),
                        bbox_mm: Some(a.bbox_mm),
                        ..Default::default()
                    }),
                );
            }
        }
    }
    errs
}

/// Series thermal network through a layered stack, including heat from charging.
fn check_thermal(design: &LoadedDesign, m: &MechanicsSpec) -> (Vec<Diagnostic>, Value) {
    let (t, b) = (&m.thermal_model, &design.budget);
    let bad_layer = t
        .layers
        .iter()
        .any(|l| !(l.k_w_per_mk > 0.0 && l.area_mm2 > 0.0 && l.thickness_mm > 0.0));
    // A sealed assembly has at least a board, an air or battery gap, and a cover. A bare board
    // has one layer.
    let min_layers = if m.battery_cavity.is_some() { 3 } else { 1 };
    if t.kind != "multilayer" || t.layers.len() < min_layers || bad_layer {
        return (
            vec![Diagnostic::error(
                "THERMAL_SKIN_LIMIT",
                format!(
                    "thermal model `{}` is rejected; use `multilayer` with at least {min_layers} valid layer(s)",
                    t.kind
                ),
            )],
            Value::Null,
        );
    }
    let r_stack: f64 = t
        .layers
        .iter()
        .map(|l| l.thickness_mm * 1e3 / (l.k_w_per_mk * l.area_mm2))
        .sum();
    let p = t.steady_power_w;
    // While charging, compute is throttled to 80 % and the charger adds its own loss.
    let p_skin = p.max(0.8 * p + t.batt_charge_loss_w);
    let rise = p_skin * t.r_theta_skin_to_amb_degc_per_w;
    let skin = t.ambient_degc + rise;
    let junction = skin + p * (t.r_theta_jc_degc_per_w + r_stack);
    let battery = t.ambient_degc
        + 4.0 * t.batt_charge_loss_w
        + rise * 12.0 / (12.0 + t.r_theta_batt_break_degc_per_w);
    let mut errs = Vec::new();
    for (sub, what, value, limit) in [
        (
            "THERMAL_SKIN_LIMIT",
            "steady power (W)",
            p,
            Some(b.max_steady_power_w),
        ),
        (
            "THERMAL_SKIN_LIMIT",
            "skin temperature (degC)",
            skin,
            Some(b.max_skin_temp_degc),
        ),
        (
            "THERMAL_JUNCTION_LIMIT",
            "junction temperature (degC)",
            junction,
            Some(b.max_junction_temp_degc),
        ),
        (
            "THERMAL_BATT_CHARGE_LIMIT",
            "battery temperature (degC)",
            battery,
            b.max_batt_charge_temp_degc,
        ),
    ] {
        if let Some(limit) = limit
            // A NaN from a zero thermal resistance must fail too.
            && (value.is_nan() || value > limit + 1e-6)
        {
            errs.push(
                Diagnostic::error(sub, format!("{what} {value:.2} is above {limit:.2}"))
                    .with_measured(value, limit),
            );
        }
    }
    let value = json!({
        "skin_degc": round_to(skin, 2),
        "junction_degc": round_to(junction, 2),
        "battery_degc": round_to(battery, 2),
    });
    (errs, value)
}
