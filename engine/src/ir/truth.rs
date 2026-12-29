//! `ComponentTruth` v2 (`0.1.0`/`0.2.0`) and `PartRecord` serde types matching
//! `schemas/component-truth.schema.json`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentTruth {
    pub schema_version: String,
    pub mpn: String,
    pub manufacturer: String,
    pub role: String,
    pub package: String,
    #[serde(default)]
    pub package_pad_count: Option<usize>,
    #[serde(default)]
    pub part_record_sha256: Option<String>,
    #[serde(default)]
    pub errata_audit_status: Option<String>,
    #[serde(default)]
    pub vendor_step_sha256: Option<String>,
    #[serde(default)]
    pub mandatory_support_circuits: Vec<String>,
    #[serde(default)]
    pub passive_spec: Option<PassiveSpec>,
    pub openness: OpennessSpec,
    pub drivers: DriversSpec,
    pub pins: Vec<PinTruth>,
    #[serde(default)]
    pub power_rails: Vec<RailRequirement>,
    #[serde(default)]
    pub errata: Vec<Erratum>,
    pub body_bounds_mm: BodyBounds,
    pub provenance: TruthProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassiveSpec {
    #[serde(default)]
    pub c_eff_at_v_bias_uf: Option<f64>,
    #[serde(default)]
    pub v_bias_v: Option<f64>,
    #[serde(default)]
    pub v_rated_v: Option<f64>,
    #[serde(default)]
    pub i_sat_a: Option<f64>,
    #[serde(default)]
    pub v_rwm_v: Option<f64>,
    #[serde(default)]
    pub v_clamp_v: Option<f64>,
    #[serde(default)]
    pub bidirectional: Option<bool>,
    #[serde(default)]
    pub r_dc_mohm: Option<f64>,
    #[serde(default)]
    pub dielectric: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpennessSpec {
    pub tier: String,
    pub nda_required: bool,
    #[serde(default)]
    pub trm_public: Option<bool>,
    #[serde(default)]
    pub blobs: Vec<BlobEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlobEntry {
    pub name: String,
    pub redistributable: bool,
    pub signed: bool,
    pub purpose: String,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub execution_stage: Option<String>,
    #[serde(default)]
    pub target_unit: Option<String>,
    #[serde(default)]
    pub dma_capable: Option<bool>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub license_spdx: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriversSpec {
    pub linux_mainline: DriverStatus,
    pub uboot_mainline: DriverStatus,
    pub zephyr_mainline: DriverStatus,
    #[serde(default)]
    pub libcamera_supported: Option<bool>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverStatus {
    pub status: String,
    #[serde(default)]
    pub since_version: Option<String>,
    #[serde(default)]
    pub driver_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinTruth {
    pub pin_id: String,
    #[serde(default)]
    pub ball_coord: Option<String>,
    pub name: String,
    pub direction: String,
    pub power_domain: String,
    #[serde(default)]
    pub abs_min_v: Option<f64>,
    pub abs_max_v: f64,
    pub active_low: bool,
    #[serde(default)]
    pub esd_clamp_to_rail: Option<bool>,
    #[serde(default)]
    pub diff_pair_group: Option<String>,
    #[serde(default)]
    pub diff_polarity: Option<String>,
    #[serde(default)]
    pub strapping_role: Option<String>,
    #[serde(default)]
    pub mux_functions: Vec<String>,
    #[serde(default)]
    pub signal_polarity: Option<String>,
    #[serde(default)]
    pub io_domain: Option<String>,
    #[serde(default)]
    pub dvfs_group: Option<String>,
    #[serde(default)]
    pub nc_datasheet_citation: Option<String>,
    pub provenance: PinProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinProvenance {
    pub source_sha256: String,
    pub page: u32,
    pub table_ref: String,
    pub cross_checked_via: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RailRequirement {
    pub name: String,
    pub v_nom_v: f64,
    pub v_min_v: f64,
    pub v_max_v: f64,
    #[serde(default)]
    pub i_typ_ma: Option<f64>,
    pub i_max_ma: f64,
    #[serde(default)]
    pub max_ripple_mvpp: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Erratum {
    pub erratum_id: String,
    pub severity: String,
    pub summary: String,
    #[serde(default)]
    pub affected_peripherals: Vec<String>,
    pub mitigated: bool,
    #[serde(default)]
    pub mitigation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyBounds {
    pub courtyard_x_mm: f64,
    pub courtyard_y_mm: f64,
    pub max_height_mm: f64,
    #[serde(default)]
    pub thermal_theta_ja_degc_per_w: Option<f64>,
    #[serde(default)]
    pub tj_max_degc: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TruthProvenance {
    pub source_tool: String,
    pub datasheet_sha256: String,
    pub revision: String,
    pub extracted_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartAssets {
    #[serde(default)]
    pub datasheet_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartPackage {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartRecord {
    pub mpn: String,
    #[serde(default)]
    pub manufacturer: Option<String>,
    #[serde(default)]
    pub lifecycle: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub package: Option<PartPackage>,
    #[serde(default)]
    pub assets: Option<PartAssets>,
}

/// Returns true for power/ground pins that may never be left unconnected or in `nc_pins`.
pub fn is_power_or_ground_pin(pin: &PinTruth) -> bool {
    matches!(pin.direction.as_str(), "power_in" | "power_out" | "ground")
}

/// Returns true if the MPN string is a known placeholder rather than a real orderable part.
pub fn is_placeholder_mpn(mpn: &str) -> bool {
    let upper = mpn.trim().to_ascii_uppercase();
    upper.is_empty()
        || upper.starts_with("TBD")
        || upper.starts_with("PLACEHOLDER")
        || upper.starts_with("GENERIC")
        || upper.starts_with("UNKNOWN")
        || upper.starts_with("TODO")
        || upper.contains("PLACEHOLDER")
}

/// Numeric rank for openness tiers (`O0`=0 .. `O4`=4).
pub fn openness_rank(tier: &str) -> Option<u8> {
    match tier {
        "O0" => Some(0),
        "O1" => Some(1),
        "O2" => Some(2),
        "O3" => Some(3),
        "O4" => Some(4),
        _ => None,
    }
}
