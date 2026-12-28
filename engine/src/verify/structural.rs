//! Structural checks: pin parity, net hygiene, catalog coverage, openness, errata, driver
//! status, budget, and board stackup.

use std::collections::BTreeSet;

use crate::contract::denominator::is_lowercase_sha256;
use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;
use crate::ir::truth::{is_placeholder_mpn, is_power_or_ground_pin, openness_rank};
use crate::verify::CheckTracker;
use crate::verify::circuit::{Circuit, Node};

const COPPER_MM_PER_OZ: f64 = 0.035;

fn at(refdes: &str) -> Location {
    Location {
        refdes: Some(refdes.to_string()),
        ..Default::default()
    }
}

fn on_net(net: &str) -> Location {
    Location {
        net: Some(net.to_string()),
        ..Default::default()
    }
}

fn fitted(design: &LoadedDesign) -> impl Iterator<Item = &Instance> {
    design.manifest.instances.iter().filter(|i| !i.dnp)
}

/// Checks that apply to every design, whatever its mode.
pub fn verify_common(design: &LoadedDesign, tr: &mut CheckTracker) {
    if design.manifest.domains.is_empty() {
        tr.mark_unknown(
            "STR-TRUST-DOMAINS",
            Diagnostic::error("BLOB_POLICY_VIOLATION", "design declares no trust domains"),
        );
    } else {
        tr.section("STR-TRUST-DOMAINS", check_domains(design));
    }
    if design.manifest.instances.is_empty() {
        tr.mark_unknown(
            "STR-INSTANCES",
            Diagnostic::error("PINOUT_UNVERIFIED", "design has no component instances"),
        );
    } else {
        tr.section("STR-INSTANCES", check_instances(design));
        tr.section("STR-OPENNESS-POLICY", check_openness(design));
    }
    tr.section("STR-BUDGET-CAPS", check_budget(design));
    tr.section("DFM-STACKUP-RULES", check_stackup(design));
}

fn check_domains(design: &LoadedDesign) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let mut seen = BTreeSet::new();
    for d in &design.manifest.domains {
        if !seen.insert(d.id.as_str()) {
            errs.push(Diagnostic::error(
                "BLOB_POLICY_VIOLATION",
                format!("trust domain `{}` is declared twice", d.id),
            ));
        }
        if openness_rank(&d.max_openness).is_none_or(|r| r > 2) {
            errs.push(Diagnostic::error(
                "BLOB_POLICY_VIOLATION",
                format!(
                    "domain `{}` max_openness `{}` must be O0, O1, or O2",
                    d.id, d.max_openness
                ),
            ));
        }
    }
    errs
}

fn check_instances(design: &LoadedDesign) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let mut seen = BTreeSet::new();
    for inst in &design.manifest.instances {
        if !seen.insert(inst.refdes.as_str()) {
            errs.push(
                Diagnostic::error(
                    "PINOUT_UNVERIFIED",
                    format!("duplicate refdes `{}`", inst.refdes),
                )
                .with_location(at(&inst.refdes)),
            );
        }
        if is_placeholder_mpn(&inst.mpn) {
            errs.push(
                Diagnostic::error(
                    "PINOUT_UNVERIFIED",
                    format!("{} uses placeholder MPN `{}`", inst.refdes, inst.mpn),
                )
                .with_location(at(&inst.refdes)),
            );
        }
        if inst.qty == 0 || inst.unit_cost_usd < 0.0 || !inst.unit_cost_usd.is_finite() {
            errs.push(
                Diagnostic::error(
                    "PINOUT_UNVERIFIED",
                    format!("{} has an invalid quantity or unit cost", inst.refdes),
                )
                .with_location(at(&inst.refdes)),
            );
        }
    }
    errs
}

fn check_openness(design: &LoadedDesign) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for inst in fitted(design) {
        let truth = design.truth_for(inst);
        let tier = truth
            .map(|t| t.openness.tier.as_str())
            .or_else(|| inst.prop_str("openness_tier"));
        let Some(domain) = design.manifest.domains.iter().find(|d| d.id == inst.domain) else {
            errs.push(
                Diagnostic::error(
                    "BLOB_POLICY_VIOLATION",
                    format!("{} is in undeclared domain `{}`", inst.refdes, inst.domain),
                )
                .with_location(at(&inst.refdes)),
            );
            continue;
        };
        let nda = truth.is_some_and(|t| t.openness.nda_required);
        let diag = match (
            tier.and_then(openness_rank),
            openness_rank(&domain.max_openness),
        ) {
            (None, _) => Diagnostic::error(
                "BLOB_POLICY_VIOLATION",
                format!("{} ({}) has no valid openness tier", inst.refdes, inst.mpn),
            ),
            (Some(rank), _) if rank >= 3 || nda => Diagnostic::error(
                "SILICON_NDA_LOCKED",
                format!(
                    "{} ({}) is {} or NDA-locked, which is never allowed",
                    inst.refdes,
                    inst.mpn,
                    tier.unwrap_or("?")
                ),
            ),
            (Some(rank), Some(max)) if rank > max => Diagnostic::error(
                "BLOB_POLICY_VIOLATION",
                format!(
                    "{} ({}) is {}, above the {} limit of domain `{}`",
                    inst.refdes,
                    inst.mpn,
                    tier.unwrap_or("?"),
                    domain.max_openness,
                    domain.id
                ),
            ),
            _ => continue,
        };
        errs.push(diag.with_location(at(&inst.refdes)));
    }
    errs
}

fn check_budget(design: &LoadedDesign) -> Vec<Diagnostic> {
    let b = &design.budget;
    let bom: f64 = fitted(design)
        .map(|i| i.unit_cost_usd * f64::from(i.qty))
        .sum();
    let mut errs = Vec::new();
    for (what, value, limit) in [
        (
            "projected cycle spend",
            b.cycle_spend_projected_usd,
            b.cycle_spend_cap_usd,
        ),
        ("BOM target", b.bom_qty100_target_usd, b.bom_qty100_max_usd),
        ("BOM roll-up", bom, b.bom_qty100_max_usd),
    ] {
        if value > limit + 1e-6 || !value.is_finite() || !limit.is_finite() {
            errs.push(
                Diagnostic::coded(
                    DiagnosticCode::DataInkHygiene,
                    format!("{what} ${value:.2} is above the ${limit:.2} cap"),
                )
                .with_measured(value, limit),
            );
        }
    }
    if let (Some(nominal), Some(min)) = (b.battery_capacity_mah_nominal, b.battery_capacity_mah_min)
        && nominal < min - 1e-6
    {
        errs.push(
            Diagnostic::error(
                "Z_STACKUP_OVERFLOW",
                format!("battery capacity {nominal:.0} mAh is below the {min:.0} mAh minimum"),
            )
            .with_measured(nominal, min),
        );
    }
    errs
}

fn check_stackup(design: &LoadedDesign) -> Vec<Diagnostic> {
    let st = &design.stackup;
    let mut errs = Vec::new();
    let mut fail = |msg: String| errs.push(Diagnostic::error("HDI_FAB_CAPABILITY", msg));
    if st.layers.len() != st.layer_count as usize || st.layers.is_empty() {
        fail(format!(
            "stackup lists {} layers but layer_count is {}",
            st.layers.len(),
            st.layer_count
        ));
    }
    let sum: f64 = st
        .layers
        .iter()
        .map(|l| l.dielectric_above_mm + l.copper_oz * COPPER_MM_PER_OZ)
        .sum();
    if (sum - st.bare_thickness_mm).abs() > 0.03 {
        fail(format!(
            "layer sum {sum:.4} mm disagrees with bare_thickness_mm {:.4} mm",
            st.bare_thickness_mm
        ));
    }
    let fin_min = st.bare_thickness_mm - st.bare_tol_mm + st.mask_allowance_mm[0];
    let fin_max = st.bare_thickness_mm + st.bare_tol_mm + st.mask_allowance_mm[1];
    let lo = st.nominal_thickness_mm * (1.0 - st.tolerance_pct / 100.0);
    let hi = st.nominal_thickness_mm * (1.0 + st.tolerance_pct / 100.0);
    if fin_min < lo - 1e-6 || fin_max > hi + 1e-6 {
        fail(format!(
            "finished thickness [{fin_min:.4}, {fin_max:.4}] mm is outside [{lo:.4}, {hi:.4}] mm"
        ));
    }
    if !st.ul94_rating.replace([' ', '-'], "").contains("94V0") {
        fail(format!(
            "laminate rating `{}` must be UL 94 V-0",
            st.ul94_rating
        ));
    }
    if st.min_annular_ring_mm * 2.0 + st.min_drill_mm > st.min_via_pad_mm + 1e-6 {
        fail("via pad is smaller than drill + 2 x annular ring".to_string());
    }
    for (name, v) in [
        ("min_trace_um", st.min_trace_um),
        ("min_space_um", st.min_space_um),
        ("min_drill_mm", st.min_drill_mm),
        ("min_annular_ring_mm", st.min_annular_ring_mm),
    ] {
        if v <= 0.0 || !v.is_finite() {
            fail(format!("{name} must be positive"));
        }
    }
    if st.stacked_vias_allowed && !st.microvias_allowed {
        fail("stacked vias need microvias_allowed = true".to_string());
    }
    for z in &st.impedances {
        if z.mode == "differential" && z.gap_mm.is_none_or(|g| g <= 0.0) {
            fail(format!("differential impedance `{}` has no gap", z.id));
        }
        if z.trace_width_mm * 1000.0 < st.min_trace_um - 1e-6
            || z.gap_mm
                .is_some_and(|g| g * 1000.0 < st.min_space_um - 1e-6)
        {
            fail(format!(
                "impedance `{}` geometry is below the trace/space minimum",
                z.id
            ));
        }
    }
    errs
}

/// Envelope designs may name parts that have no pin-level truth yet, but each one still needs
/// an openness tier and a budget. The remaining required sections are checked by their owners.
pub fn verify_envelope(design: &LoadedDesign, tr: &mut CheckTracker) {
    let mut errs = Vec::new();
    for inst in fitted(design) {
        if !inst.pins.is_empty() && design.truth_for(inst).is_none() {
            errs.push(
                Diagnostic::error(
                    "PINOUT_UNVERIFIED",
                    format!("{} wires pins without a verified pinout", inst.refdes),
                )
                .with_location(at(&inst.refdes)),
            );
        }
    }
    tr.section("ENV-NO-UNVERIFIED-PINS", errs);
}

/// Pin-level checks for full-netlist designs.
pub fn verify_netlist(ckt: &Circuit<'_>, tr: &mut CheckTracker) {
    tr.section(
        "NET-COMPILE",
        ckt.netlist
            .compile_errors
            .iter()
            .map(|e| Diagnostic::error("PINOUT_UNVERIFIED", e.clone()))
            .collect(),
    );
    tr.section("NET-PIN-PARITY", check_pin_parity(ckt));
    tr.section("NET-NO-DANGLING", check_net_hygiene(ckt));
    tr.section("NET-GROUND-CONTINUITY", check_grounds(ckt));
    tr.section("CAT-DEVICE-MODELS", check_models(ckt));
    tr.section("CAT-PIN-PROVENANCE", check_provenance(ckt));
    tr.section("CAT-ERRATA-AUDIT", check_errata(ckt));
    tr.section("CAT-DRIVER-STATUS", check_drivers(ckt));
}

fn check_pin_parity(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for part in &ckt.parts {
        let inst = part.inst;
        let mut fail = |msg: String| {
            errs.push(
                Diagnostic::error("PINOUT_UNVERIFIED", format!("{}: {msg}", inst.refdes))
                    .with_location(at(&inst.refdes)),
            );
        };
        let Some(truth) = part.truth else {
            fail(format!("no verified pinout for MPN `{}`", inst.mpn));
            continue;
        };
        let nc: BTreeSet<&str> = inst.nc_pins.iter().map(String::as_str).collect();
        for pin in &truth.pins {
            let id = pin.pin_id.as_str();
            let wired = inst.pins.contains_key(id);
            match (wired, nc.contains(id)) {
                (false, false) => fail(format!("pin {id} ({}) is neither wired nor NC", pin.name)),
                (true, true) => fail(format!("pin {id} ({}) is both wired and NC", pin.name)),
                (false, true) if is_power_or_ground_pin(pin) => {
                    fail(format!(
                        "power or ground pin {id} ({}) is marked NC",
                        pin.name
                    ));
                }
                (true, false) if pin.direction == "nc" => {
                    fail(format!("no-connect pin {id} ({}) is wired", pin.name));
                }
                _ => {}
            }
        }
        for id in nc {
            if !truth.pins.iter().any(|p| p.pin_id == id) {
                fail(format!("nc_pins lists unknown pin {id}"));
            }
        }
    }
    errs
}

pub(crate) fn is_synthetic_nc(net: &str) -> bool {
    let up = net.to_ascii_uppercase();
    let rest = up.strip_prefix("NC");
    rest.is_some_and(|r| {
        r.is_empty() || r.starts_with(['_', '-']) || r.as_bytes()[0].is_ascii_digit()
    }) || up.starts_with("UNCONNECTED")
        || up.starts_with("NO_CONNECT")
        || up.starts_with("N/C")
}

fn check_net_hygiene(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    if ckt.netlist.nets.is_empty() {
        errs.push(Diagnostic::coded(
            DiagnosticCode::Unconnected,
            "design has no nets",
        ));
    }
    for (net, eps) in &ckt.netlist.nets {
        let msg = if net.trim().is_empty() {
            "a pin is wired to an empty net name".to_string()
        } else if is_synthetic_nc(net) {
            format!("net `{net}` is a synthetic no-connect name; list the pin in nc_pins")
        } else if eps.len() < 2 {
            format!(
                "net `{net}` has a single pin ({}.{})",
                eps[0].refdes, eps[0].pin_id
            )
        } else {
            continue;
        };
        let diag = if is_synthetic_nc(net) {
            Diagnostic::error("PINOUT_UNVERIFIED", msg)
        } else {
            Diagnostic::coded(DiagnosticCode::Unconnected, msg)
        };
        errs.push(diag.with_location(on_net(net)));
    }
    errs
}

/// The one ground pin group allowed off system ground: a battery pack negative that a
/// secondary protector senses and that reaches ground only through protection MOSFETs.
fn protected_pack_negative(ckt: &Circuit<'_>) -> Option<Node> {
    let grounds = |role: &str| -> BTreeSet<Node> {
        ckt.parts_with_role(role)
            .into_iter()
            .flat_map(|i| {
                ckt.eps
                    .iter()
                    .enumerate()
                    .filter(move |(_, eps)| eps.iter().any(|e| e.part == i && e.dir == "ground"))
                    .map(|(n, _)| n)
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let (cell, prot) = (grounds("battery_connector"), grounds("secondary_protector"));
    let shared: Vec<Node> = cell
        .intersection(&prot)
        .copied()
        .filter(|n| !ckt.is_gnd(*n))
        .collect();
    let [node] = shared[..] else { return None };
    let through_fet = ckt.eps[node].iter().any(|e| {
        matches!(
            ckt.parts[e.part].model,
            Some(crate::ir::device_model::DeviceModel::Mosfet { .. })
        )
    });
    through_fet.then_some(node)
}

fn check_grounds(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let Some(gnd) = ckt.gnd else {
        return vec![Diagnostic::error(
            "PINOUT_UNVERIFIED",
            "design has no system ground net",
        )];
    };
    let pack_neg = protected_pack_negative(ckt);
    let mut errs = Vec::new();
    for (node, eps) in ckt.eps.iter().enumerate() {
        if node == gnd || Some(node) == pack_neg {
            continue;
        }
        for e in eps.iter().filter(|e| e.dir == "ground") {
            // A discrete FET source is a ground pin only by catalog convention.
            errs.push(
                Diagnostic::error(
                    "PINOUT_UNVERIFIED",
                    format!(
                        "{}.{} ({}) is a ground pin on `{}`, not on system ground `{}`",
                        ckt.refdes(e.part),
                        e.pin,
                        e.name,
                        ckt.label(node),
                        ckt.label(gnd)
                    ),
                )
                .with_location(Location {
                    refdes: Some(ckt.refdes(e.part).to_string()),
                    net: Some(ckt.label(node).to_string()),
                    ..Default::default()
                }),
            );
        }
    }
    errs
}

fn check_models(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    ckt.parts
        .iter()
        .filter(|p| p.model.is_none())
        .map(|p| {
            Diagnostic::error(
                "PINOUT_UNVERIFIED",
                format!(
                    "{} ({}) has no electrical model in the device catalog",
                    p.inst.refdes, p.inst.mpn
                ),
            )
            .with_location(at(&p.inst.refdes))
        })
        .collect()
}

/// One representative part per pinout record, so a repeated part gives one diagnostic. Records
/// can share an MPN: a connector has one per board position.
fn unique_truths<'a>(ckt: &Circuit<'a>) -> Vec<(&'a str, &'a crate::ir::truth::ComponentTruth)> {
    let mut seen = BTreeSet::new();
    ckt.parts
        .iter()
        .filter_map(|p| {
            let t = p.truth?;
            seen.insert((t.mpn.as_str(), p.inst.truth_file.as_deref()))
                .then_some((p.inst.refdes.as_str(), t))
        })
        .collect()
}

/// Every pin of a fitted part must say which page and table of which document it came from.
fn check_provenance(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (refdes, truth) in unique_truths(ckt) {
        let bad: Vec<&str> = truth
            .pins
            .iter()
            .filter(|p| {
                let src = &p.provenance;
                !is_lowercase_sha256(&src.source_sha256)
                    || src.page < 1
                    || src.table_ref.trim().is_empty()
            })
            .map(|p| p.pin_id.as_str())
            .collect();
        if !bad.is_empty() {
            errs.push(
                Diagnostic::error(
                    "PINOUT_UNVERIFIED",
                    format!(
                        "{}: pins {bad:?} have no valid source hash, page, and table",
                        truth.mpn
                    ),
                )
                .with_location(at(refdes)),
            );
        }
    }
    errs
}

fn check_errata(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (refdes, truth) in unique_truths(ckt) {
        let audit = truth.errata_audit_status.as_deref().unwrap_or("unreviewed");
        if !matches!(audit, "verified_clean" | "mitigated") {
            errs.push(
                Diagnostic::error(
                    "ERRATA_UNMITIGATED",
                    format!("{}: errata audit status is `{audit}`", truth.mpn),
                )
                .with_location(at(refdes)),
            );
        }
        for e in &truth.errata {
            let explained = e
                .mitigation
                .as_deref()
                .is_some_and(|m| !m.trim().is_empty());
            if !e.mitigated || !explained {
                errs.push(
                    Diagnostic::error(
                        "ERRATA_UNMITIGATED",
                        format!("{}: erratum `{}` is not mitigated", truth.mpn, e.erratum_id),
                    )
                    .with_location(at(refdes)),
                );
            }
        }
    }
    errs
}

fn check_drivers(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (refdes, truth) in unique_truths(ckt) {
        let d = &truth.drivers;
        for (stack, status) in [
            ("linux", &d.linux_mainline.status),
            ("u-boot", &d.uboot_mainline.status),
            ("zephyr", &d.zephyr_mainline.status),
        ] {
            if !matches!(status.as_str(), "mainline" | "partial" | "not_applicable") {
                errs.push(
                    Diagnostic::error(
                        "DRIVER_MISSING_MAINLINE",
                        format!("{}: {stack} driver status is `{status}`", truth.mpn),
                    )
                    .with_location(at(refdes)),
                );
            }
        }
    }
    errs
}
