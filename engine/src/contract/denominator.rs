//! Independent Denominator Owner completeness manifest (`ADR 0012`).
//!
//! Enforces exact disjoint set algebra:
//!   checked  == passed U failed U waived
//!   required == checked U unknown
//!   all pairs among (passed, failed, waived, unknown) are disjoint
//!   gate-clean iff required non-empty, checked non-empty, failed == 0,
//!                  unknown == 0, and every waiver expires strictly after gate_id.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DENOMINATOR_SCHEMA_VERSION: &str = "0.1.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaivedItem {
    pub id: String,
    pub rationale: String,
    pub approver: String,
    pub expires_gate: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenominatorSets {
    pub required: Vec<String>,
    pub checked: Vec<String>,
    pub passed: Vec<String>,
    pub failed: Vec<String>,
    pub waived: Vec<WaivedItem>,
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenominatorSummary {
    pub required_count: usize,
    pub checked_count: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub waived_count: usize,
    pub unknown_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenominatorManifest {
    pub schema_version: String,
    pub gate_id: String,
    pub owner: String,
    pub artifact_sha256: String,
    pub sets: DenominatorSets,
    pub summary: DenominatorSummary,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn is_lowercase_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn parse_gate_rank(gate: &str) -> Option<u8> {
    let bytes = gate.as_bytes();
    if bytes.len() == 2 && bytes[0] == b'G' && (b'0'..=b'7').contains(&bytes[1]) {
        Some(bytes[1] - b'0')
    } else {
        None
    }
}

impl DenominatorManifest {
    pub fn from_results(
        gate_id: &str,
        owner: &str,
        artifact_sha256: &str,
        required: Vec<String>,
        failed: Vec<String>,
        unknown: Vec<String>,
        waived: Vec<WaivedItem>,
    ) -> Self {
        let mut req_set: BTreeSet<String> = required.into_iter().collect();
        let failed_set: BTreeSet<String> = failed.into_iter().collect();
        let unknown_set: BTreeSet<String> = unknown.into_iter().collect();
        let waived_set: BTreeSet<String> = waived.iter().map(|w| w.id.clone()).collect();
        for id in failed_set
            .iter()
            .chain(unknown_set.iter())
            .chain(waived_set.iter())
        {
            req_set.insert(id.clone());
        }

        let passed: Vec<String> = req_set
            .iter()
            .filter(|id| {
                !failed_set.contains(*id) && !unknown_set.contains(*id) && !waived_set.contains(*id)
            })
            .cloned()
            .collect();
        let failed_vec: Vec<String> = failed_set.into_iter().collect();
        let unknown_vec: Vec<String> = unknown_set.into_iter().collect();
        let checked: Vec<String> = passed
            .iter()
            .chain(failed_vec.iter())
            .chain(waived_set.iter())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let required_vec: Vec<String> = req_set.into_iter().collect();

        let summary = DenominatorSummary {
            required_count: required_vec.len(),
            checked_count: checked.len(),
            passed_count: passed.len(),
            failed_count: failed_vec.len(),
            waived_count: waived.len(),
            unknown_count: unknown_vec.len(),
        };

        Self {
            schema_version: DENOMINATOR_SCHEMA_VERSION.to_string(),
            gate_id: gate_id.to_string(),
            owner: owner.to_string(),
            artifact_sha256: artifact_sha256.to_string(),
            sets: DenominatorSets {
                required: required_vec,
                checked,
                passed,
                failed: failed_vec,
                waived,
                unknown: unknown_vec,
            },
            summary,
        }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.schema_version != DENOMINATOR_SCHEMA_VERSION {
            errors.push(format!(
                "unsupported schema_version `{}`",
                self.schema_version
            ));
        }
        if parse_gate_rank(&self.gate_id).is_none() {
            errors.push(format!("invalid gate_id `{}`", self.gate_id));
        }
        if self.owner.trim().is_empty() {
            errors.push("owner must not be blank".to_string());
        }
        if !is_lowercase_sha256(&self.artifact_sha256) {
            errors.push("artifact_sha256 must be lowercase 64-hex".to_string());
        }
        if self.sets.required.is_empty() {
            errors.push("sets.required must not be empty".to_string());
        }

        let waived_ids: Vec<String> = self.sets.waived.iter().map(|w| w.id.clone()).collect();
        for (idx, w) in self.sets.waived.iter().enumerate() {
            if w.rationale.trim().is_empty() {
                errors.push(format!("sets.waived[{idx}].rationale blank"));
            }
            if w.approver.trim().is_empty() {
                errors.push(format!("sets.waived[{idx}].approver blank"));
            }
            if parse_gate_rank(&w.expires_gate).is_none() {
                errors.push(format!(
                    "sets.waived[{idx}].expires_gate `{}` invalid",
                    w.expires_gate
                ));
            }
        }

        let required = unique_set("required", &self.sets.required, &mut errors);
        let checked = unique_set("checked", &self.sets.checked, &mut errors);
        let passed = unique_set("passed", &self.sets.passed, &mut errors);
        let failed = unique_set("failed", &self.sets.failed, &mut errors);
        let waived = unique_set("waived", &waived_ids, &mut errors);
        let unknown = unique_set("unknown", &self.sets.unknown, &mut errors);

        for (na, a, nb, b) in [
            ("passed", &passed, "failed", &failed),
            ("passed", &passed, "waived", &waived),
            ("passed", &passed, "unknown", &unknown),
            ("failed", &failed, "waived", &waived),
            ("failed", &failed, "unknown", &unknown),
            ("waived", &waived, "unknown", &unknown),
        ] {
            for item in a.intersection(b) {
                errors.push(format!("sets.{na} and sets.{nb} overlap on `{item}`"));
            }
        }

        let exp_checked: BTreeSet<String> = passed
            .iter()
            .chain(failed.iter())
            .chain(waived.iter())
            .cloned()
            .collect();
        if checked != exp_checked {
            errors.push("sets.checked != passed U failed U waived".to_string());
        }

        let exp_required: BTreeSet<String> = exp_checked.union(&unknown).cloned().collect();
        if required != exp_required {
            errors.push("sets.required != checked U unknown".to_string());
        }

        let counts = [
            (
                "required_count",
                self.summary.required_count,
                self.sets.required.len(),
            ),
            (
                "checked_count",
                self.summary.checked_count,
                self.sets.checked.len(),
            ),
            (
                "passed_count",
                self.summary.passed_count,
                self.sets.passed.len(),
            ),
            (
                "failed_count",
                self.summary.failed_count,
                self.sets.failed.len(),
            ),
            (
                "waived_count",
                self.summary.waived_count,
                self.sets.waived.len(),
            ),
            (
                "unknown_count",
                self.summary.unknown_count,
                self.sets.unknown.len(),
            ),
        ];
        for (name, actual, expected) in counts {
            if actual != expected {
                errors.push(format!("summary.{name} ({actual}) != {expected}"));
            }
        }
        errors
    }

    pub fn is_gate_clean(&self) -> bool {
        let Some(gate_rank) = parse_gate_rank(&self.gate_id) else {
            return false;
        };
        if !self.validate().is_empty() {
            return false;
        }
        if self.sets.required.is_empty()
            || self.sets.checked.is_empty()
            || !self.sets.failed.is_empty()
            || !self.sets.unknown.is_empty()
            || self.sets.passed.len() + self.sets.waived.len() != self.sets.required.len()
        {
            return false;
        }
        self.sets.waived.iter().all(|w| {
            parse_gate_rank(&w.expires_gate)
                .map(|r| r > gate_rank)
                .unwrap_or(false)
        })
    }
}

fn unique_set(label: &str, items: &[String], errors: &mut Vec<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (idx, item) in items.iter().enumerate() {
        if item.trim().is_empty() {
            errors.push(format!("sets.{label}[{idx}] must not be blank"));
        } else if !out.insert(item.clone()) {
            errors.push(format!("sets.{label} duplicate `{item}`"));
        }
    }
    out
}
