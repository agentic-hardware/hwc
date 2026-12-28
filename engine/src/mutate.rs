//! Proves that the verifiers catch real defects: 24 planted defects and up to 3 invariances.

mod defects;
mod edit;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use serde::Serialize;

use crate::contract::denominator::{DenominatorManifest, WaivedItem};
use crate::ir::loader::LoadedDesign;
use crate::mutate::defects::{DEFECTS, Defect};
use crate::spice::bind;
use crate::verify::kill_switch::needs_kill_switch;
use crate::verify::{VerifyOutput, verify_design};

#[derive(Debug, Clone, Serialize)]
pub struct MutationOutcome {
    pub id: String,
    pub expected_subcode: String,
    pub expected_check: String,
    /// `false` when the design has nothing this defect could be planted on.
    pub applicable: bool,
    pub caught: bool,
    pub observed_subcodes: Vec<String>,
    pub failed_checks: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvarianceOutcome {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MutateReport {
    pub ok: bool,
    pub design_id: String,
    pub baseline_clean: bool,
    pub mutations_total: usize,
    pub mutations_applicable: usize,
    pub mutations_caught: usize,
    pub invariances_total: usize,
    pub invariances_passed: usize,
    pub mutations: Vec<MutationOutcome>,
    pub invariances: Vec<InvarianceOutcome>,
}

fn is_clean(out: &VerifyOutput) -> bool {
    out.report.ok && out.report.warnings.is_empty() && out.manifest.is_gate_clean()
}

fn run_defect(base: &LoadedDesign, defect: &Defect) -> MutationOutcome {
    let mut d = base.clone();
    let applicable = (defect.plant)(&mut d);
    let mut outcome = MutationOutcome {
        id: defect.id.to_string(),
        expected_subcode: defect.subcode.to_string(),
        expected_check: defect.check.to_string(),
        applicable,
        caught: false,
        observed_subcodes: Vec::new(),
        failed_checks: Vec::new(),
    };
    if !applicable {
        return outcome;
    }
    let out = verify_design(&d);
    outcome.observed_subcodes = out
        .report
        .errors
        .iter()
        .filter_map(|e| e.subcode.clone())
        .collect();
    outcome.observed_subcodes.sort();
    outcome.observed_subcodes.dedup();
    outcome.failed_checks = out.manifest.sets.failed;
    outcome.caught = out.report.strict_failed
        && outcome
            .observed_subcodes
            .iter()
            .any(|s| s == defect.subcode)
        && outcome
            .failed_checks
            .iter()
            .any(|c| c.starts_with(defect.check));
    outcome
}

/// Run every defect, several at a time, and return the outcomes in catalog order.
fn run_defects(base: &LoadedDesign) -> Vec<MutationOutcome> {
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism()
        .map_or(2, usize::from)
        .min(DEFECTS.len());
    let mut done: Vec<(usize, MutationOutcome)> = thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(defect) = DEFECTS.get(i) else {
                            return out;
                        };
                        out.push((i, run_defect(base, defect)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a mutation worker panicked"))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, m)| m).collect()
}

/// Run the suite. `peer` is a different product that must also verify clean.
pub fn run_mutation_suite(base: &LoadedDesign, peer: Option<&LoadedDesign>) -> MutateReport {
    let baseline = verify_design(base);
    let baseline_clean = is_clean(&baseline);
    let mutations = run_defects(base);
    let mut invariances = vec![
        uniform_rename(base, &baseline, &mutations),
        denominator_completeness(base),
    ];
    invariances.extend(cross_product(base, peer));
    let mutations_applicable = mutations.iter().filter(|m| m.applicable).count();
    let mutations_caught = mutations.iter().filter(|m| m.caught).count();
    let invariances_passed = invariances.iter().filter(|i| i.passed).count();
    MutateReport {
        ok: baseline_clean
            && mutations_applicable > 0
            && mutations_caught == mutations_applicable
            && invariances_passed == invariances.len(),
        design_id: base.manifest.design_id.clone(),
        baseline_clean,
        mutations_total: mutations.len(),
        mutations_applicable,
        mutations_caught,
        invariances_total: invariances.len(),
        invariances_passed,
        mutations,
        invariances,
    }
}

fn invariance(id: &str, problems: Vec<String>, detail: String) -> InvarianceOutcome {
    InvarianceOutcome {
        id: id.to_string(),
        passed: problems.is_empty(),
        detail: if problems.is_empty() {
            detail
        } else {
            problems.join("; ")
        },
    }
}

/// `INV-1`: new reference designators, in a different sort order, change no verdict.
fn uniform_rename(
    base: &LoadedDesign,
    baseline: &VerifyOutput,
    mutations: &[MutationOutcome],
) -> InvarianceOutcome {
    let mut renamed = base.clone();
    let count = renamed.manifest.instances.len();
    let mut names = BTreeMap::new();
    let mut keepouts: Vec<&mut String> = renamed
        .mechanics
        .iter_mut()
        .flat_map(|m| m.keepouts_3d.iter_mut().map(|k| &mut k.refdes))
        .collect();
    for (i, inst) in renamed.manifest.instances.iter_mut().enumerate() {
        let new = format!("X{:05}", count - i);
        names.insert(inst.refdes.clone(), new.clone());
        keepouts.retain_mut(|k| {
            let hit = **k == inst.refdes;
            if hit {
                k.clone_from(&new);
            }
            !hit
        });
        inst.refdes = new;
    }
    for deck in renamed.spice_decks.values_mut() {
        *deck = bind::rename(deck, &names);
    }
    let mut problems = Vec::new();
    let clean = verify_design(&renamed);
    if !is_clean(&clean) || !is_clean(baseline) {
        problems.push(format!(
            "clean check reports {} errors before and {} after the rename",
            baseline.report.summary.errors, clean.report.summary.errors
        ));
    }
    if clean.manifest.sets != baseline.manifest.sets {
        problems.push("the denominator changed with the names".to_string());
    }
    for (before, after) in mutations.iter().zip(run_defects(&renamed)) {
        if (before.applicable, before.caught) != (after.applicable, after.caught) {
            problems.push(format!(
                "{} has a different verdict after the rename",
                before.id
            ));
        }
    }
    invariance(
        "INV-1_UNIFORM_REFDES_RENAME",
        problems,
        format!("{count} parts renamed; clean check and all mutation verdicts are unchanged"),
    )
}

/// `INV-2`: removing a required section gives `unknown`, never a silent pass.
fn denominator_completeness(base: &LoadedDesign) -> InvarianceOutcome {
    type Removal = (&'static str, bool, fn(&mut LoadedDesign));
    let sink = base
        .power_safety
        .as_ref()
        .is_some_and(|p| p.pd_sink.is_some());
    let charger = base
        .power_safety
        .as_ref()
        .is_some_and(|p| p.battery_charger.is_some());
    let removals: [Removal; 6] = [
        ("domains", true, |d| d.manifest.domains.clear()),
        ("instances", true, |d| d.manifest.instances.clear()),
        (
            "rf_chains",
            !base.budget.required_rf_bands.is_empty(),
            |d| {
                d.manifest.rf_chains.clear();
            },
        ),
        (
            "controller_config",
            base.manifest.controller_config.is_some(),
            |d| {
                d.manifest.controller_config = None;
            },
        ),
        ("pd_sink", sink, |d| {
            if let Some(p) = d.power_safety.as_mut() {
                p.pd_sink = None;
            }
        }),
        ("battery_charger", charger, |d| {
            if let Some(p) = d.power_safety.as_mut() {
                p.battery_charger = None;
            }
        }),
    ];
    let mut trials: Vec<(String, LoadedDesign)> = Vec::new();
    for (name, _, remove) in removals.into_iter().filter(|(_, present, _)| *present) {
        let mut d = base.clone();
        remove(&mut d);
        trials.push((name.to_string(), d));
    }
    // Each required kill switch on its own: the others must not hide the gap.
    for (i, ks) in base.manifest.kill_switches.iter().enumerate() {
        let all = &base.manifest.kill_switches;
        let sole = all
            .iter()
            .filter(|k| k.target_domain == ks.target_domain)
            .count()
            == 1;
        let required = base
            .manifest
            .domains
            .iter()
            .any(|d| d.id == ks.target_domain && needs_kill_switch(base, d));
        if sole && required {
            let mut d = base.clone();
            d.manifest.kill_switches.remove(i);
            // A switch that the budget demands stays required when the domain tries to opt out.
            let by_budget = &base.budget.required_kill_switch_domains;
            let opted_out = by_budget.contains(&ks.target_domain).then(|| {
                let mut d = d.clone();
                for dom in &mut d.manifest.domains {
                    if dom.id == ks.target_domain {
                        dom.requires_kill_switch = Some(false);
                    }
                }
                (format!("kill_switches.{}+flag_false", ks.id), d)
            });
            trials.push((format!("kill_switches.{}", ks.id), d));
            trials.extend(opted_out);
        }
    }
    let mut problems = Vec::new();
    let mut tried = Vec::new();
    for (name, d) in trials {
        let out = verify_design(&d);
        if out.manifest.summary.unknown_count == 0 || out.manifest.is_gate_clean() {
            problems.push(format!("removing `{name}` leaves nothing unknown"));
        }
        tried.push(name);
    }

    let id = || vec!["REQ-1".to_string()];
    let sha = &base.design_sha256;
    let build = |gate: &str, required, unknown, waived| {
        DenominatorManifest::from_results(
            gate,
            "denominator-owner",
            sha,
            required,
            vec![],
            unknown,
            waived,
        )
    };
    let waiver = WaivedItem {
        id: "REQ-1".to_string(),
        rationale: "synthetic".to_string(),
        approver: "synthetic".to_string(),
        expires_gate: "G2".to_string(),
    };
    for (what, manifest, must_be_clean) in [
        (
            "an empty denominator",
            build("G1", vec![], vec![], vec![]),
            false,
        ),
        (
            "an all-unknown denominator",
            build("G1", id(), id(), vec![]),
            false,
        ),
        (
            "a waiver that expires at its own gate",
            build("G2", id(), vec![], vec![waiver]),
            false,
        ),
        (
            "a fully passed denominator",
            build("G1", id(), vec![], vec![]),
            true,
        ),
    ] {
        if manifest.is_gate_clean() != must_be_clean {
            problems.push(format!("{what} is judged wrongly"));
        }
    }
    invariance(
        "INV-2_DENOMINATOR_COMPLETENESS",
        problems,
        format!("removing each of [{}] gives unknown > 0", tried.join(", ")),
    )
}

/// `INV-3`: a second, different product passes the same engine. Without one there is nothing to
/// prove, so the invariance is left out rather than counted as passed.
fn cross_product(base: &LoadedDesign, peer: Option<&LoadedDesign>) -> Option<InvarianceOutcome> {
    let peer = peer.filter(|p| p.manifest.design_id != base.manifest.design_id)?;
    let mut problems = Vec::new();
    let out = verify_design(peer);
    if !is_clean(&out) {
        let first = out.report.errors.first().map_or("", |e| e.message.as_str());
        problems.push(format!(
            "peer `{}` has {} errors and {} unknown checks: {first}",
            peer.manifest.design_id, out.report.summary.errors, out.manifest.summary.unknown_count
        ));
    }
    Some(invariance(
        "INV-3_CROSS_PRODUCT_GENERALITY",
        problems,
        format!(
            "peer `{}` passes {} checks",
            peer.manifest.design_id, out.manifest.summary.passed_count
        ),
    ))
}
