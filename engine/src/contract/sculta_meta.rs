//! Strict `.sculta-meta.json` v1.0 writer (`sculta_meta::Keepout3D` shape only).

use serde::{Deserialize, Serialize};

pub const SCULTA_META_VERSION: &str = "1.0";

/// Exact `sculta_meta::Keepout3D` shape — never add extra fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keepout3D {
    pub refdes: String,
    pub bbox_mm: [f64; 6],
    pub layer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScultaMeta {
    pub schema_version: String,
    pub keepouts_3d: Vec<Keepout3D>,
}

impl ScultaMeta {
    pub fn new(keepouts_3d: Vec<Keepout3D>) -> Self {
        Self {
            schema_version: SCULTA_META_VERSION.to_string(),
            keepouts_3d,
        }
    }
}
