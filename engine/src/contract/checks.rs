//! Plain-language titles and descriptions for denominator check IDs, loaded from
//! `schemas/check-descriptions.json` (single source shared with the web workbench).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
struct CheckDocEntry {
    area: String,
    title: String,
    description: String,
}

#[derive(Debug, Deserialize)]
struct CheckCatalog {
    checks: BTreeMap<String, CheckDocEntry>,
    prefixes: BTreeMap<String, CheckDocEntry>,
}

/// Human-readable metadata for a denominator check ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckDoc {
    pub area: String,
    pub title: String,
    pub description: String,
}

fn catalog() -> &'static CheckCatalog {
    static CATALOG: OnceLock<CheckCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let raw = include_str!("../../../schemas/check-descriptions.json");
        serde_json::from_str(raw).unwrap_or_else(|e| panic!("invalid check-descriptions.json: {e}"))
    })
}

/// Resolve an exact or parametric denominator check ID to its plain-language documentation.
pub fn describe_check(id: &str) -> Option<CheckDoc> {
    let cat = catalog();
    if let Some(entry) = cat.checks.get(id) {
        return Some(CheckDoc {
            area: entry.area.clone(),
            title: entry.title.clone(),
            description: entry.description.clone(),
        });
    }
    for (prefix, entry) in &cat.prefixes {
        if let Some(target) = id.strip_prefix(prefix) {
            return Some(CheckDoc {
                area: entry.area.clone(),
                title: entry.title.replace("{target}", target),
                description: entry.description.replace("{target}", target),
            });
        }
    }
    None
}
