//! Orchestrates the structural, electrical, isolation, and domain verifiers and records an
//! explicit denominator ID for every section that was (or could not be) checked.

pub mod circuit;
pub mod domains;
pub mod enables;
pub mod gating;
pub mod isolation;
pub mod kill_switch;
pub mod leakage;
pub mod logic;
pub mod mna;
pub mod ntc;
pub mod passives;
pub mod physical;
pub mod power_safety;
pub mod rails;
pub mod reach;
pub mod setpoints;
pub mod shorts;
pub mod structural;
pub mod supplies;
pub mod usb_path;

use serde_json::{Value, json};

use crate::contract::denominator::DenominatorManifest;
use crate::contract::diagnostic::{Diagnostic, VerifierReport};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::VerificationMode;
use crate::ir::netlist::NetlistGraph;
use crate::spice::bind;
use crate::verify::circuit::Circuit;
use crate::verify::supplies::PowerTree;

pub struct VerifyOutput {
    pub report: VerifierReport,
    pub manifest: DenominatorManifest,
    pub metrics: Value,
}

/// Collects diagnostics and denominator IDs. A check is recorded exactly once per ID.
#[derive(Default)]
pub struct CheckTracker {
    pub required: Vec<String>,
    pub failed: Vec<String>,
    pub unknown: Vec<String>,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

impl CheckTracker {
    /// Record `id` as checked; it fails when `errs` is non-empty.
    pub fn section(&mut self, id: &str, errs: Vec<Diagnostic>) {
        self.required.push(id.to_string());
        if !errs.is_empty() {
            self.failed.push(id.to_string());
            self.errors.extend(errs);
        }
    }

    /// Record `id` as required but impossible to evaluate.
    pub fn mark_unknown(&mut self, id: &str, diag: Diagnostic) {
        self.required.push(id.to_string());
        self.unknown.push(id.to_string());
        self.errors.push(diag);
    }
}

pub fn verify_design(design: &LoadedDesign) -> VerifyOutput {
    let netlist = NetlistGraph::compile(design);
    let mut tr = CheckTracker::default();
    let mut metrics = serde_json::Map::new();
    let full = design.manifest.mode == VerificationMode::FullNetlist;

    if !design.spice_decks.is_empty() {
        tr.section("SPICE-DECK-BINDINGS", bind::check(design));
    }
    structural::verify_common(design, &mut tr);
    rails::verify_rail_declarations(design, &mut tr);
    if full {
        let circuit = Circuit::build(design, &netlist);
        structural::verify_netlist(&circuit, &mut tr);
        let tree = PowerTree::solve(&circuit);
        rails::verify(&circuit, &tree, &mut tr);
        enables::verify(&circuit, &tree, &mut tr);
        metrics.insert(
            "power_safety".to_string(),
            power_safety::verify(&circuit, &tree, &mut tr),
        );
        isolation::verify(&circuit, &tree, &mut tr);
        if let Some(errs) = usb_path::check(&circuit, &tree) {
            tr.section("NET-USB-CONNECTIVITY", errs);
        }
        metrics.insert(
            "kill_switches".to_string(),
            kill_switch::verify(&circuit, &tree, &mut tr),
        );
        metrics.insert(
            "controller".to_string(),
            domains::verify(design, Some(&circuit), &mut tr),
        );
        metrics.insert(
            "rf".to_string(),
            physical::verify_rf(design, Some(&circuit), &mut tr),
        );
    } else {
        structural::verify_envelope(design, &mut tr);
        metrics.insert(
            "power_safety".to_string(),
            power_safety::verify_declared(design, &mut tr),
        );
        isolation::verify_declared(design, &mut tr);
        kill_switch::verify_declared(design, &mut tr);
        metrics.insert(
            "controller".to_string(),
            domains::verify(design, None, &mut tr),
        );
        metrics.insert("rf".to_string(), physical::verify_rf(design, None, &mut tr));
    }
    metrics.insert(
        "mechanics".to_string(),
        physical::verify_mechanics(design, &mut tr),
    );
    metrics.insert(
        "mode".to_string(),
        json!(if full { "full_netlist" } else { "envelope" }),
    );
    metrics.insert("design_sha256".to_string(), json!(design.design_sha256));
    metrics.insert(
        "instance_count".to_string(),
        json!(design.manifest.instances.len()),
    );
    metrics.insert("net_count".to_string(), json!(netlist.nets.len()));

    let manifest = DenominatorManifest::from_results(
        &design.manifest.gate_id,
        "denominator-owner",
        &design.design_sha256,
        tr.required,
        tr.failed,
        tr.unknown,
        Vec::new(),
    );
    // `elapsed_ms` stays `None` so identical inputs give byte-identical reports.
    let report = VerifierReport::build("hwc", tr.errors, tr.warnings, None, None, None);
    VerifyOutput {
        report,
        manifest,
        metrics: Value::Object(metrics),
    }
}

pub(crate) fn round_to(v: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (v * k).round() / k
}
