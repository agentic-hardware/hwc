//! Declarative, product-agnostic TOML hardware design model.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::contract::sculta_meta::Keepout3D;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VerificationMode {
    #[default]
    FullNetlist,
    Envelope,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductBrief {
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub target_users: String,
    #[serde(default)]
    pub key_capabilities: Vec<String>,
    #[serde(default)]
    pub architecture_overview: String,
    #[serde(default)]
    pub verification_scope: String,
    #[serde(default)]
    pub non_goals: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignManifest {
    pub schema_version: String,
    pub design_id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub brief: Option<ProductBrief>,
    pub revision: String,
    pub gate_id: String,
    pub trust_scope: String,
    #[serde(default)]
    pub po_status: String,
    #[serde(default)]
    pub mode: VerificationMode,
    #[serde(default = "default_catalog_dir")]
    pub catalog_dir: String,
    #[serde(default = "default_header_prefix")]
    pub fw_header_prefix: String,
    #[serde(default)]
    pub includes: Vec<String>,
    #[serde(default)]
    pub domains: Vec<TrustDomain>,
    #[serde(default)]
    pub controller_config: Option<ControllerConfig>,
    #[serde(default)]
    pub boot_policy: Option<BootPolicy>,
    #[serde(default)]
    pub debug_policy: Option<DebugPolicy>,
    #[serde(default)]
    pub kill_switches: Vec<KillSwitchSpec>,
    #[serde(default)]
    pub high_speed_buses: Vec<HighSpeedBus>,
    #[serde(default)]
    pub i2c_buses: Vec<I2cBusSpec>,
    #[serde(default)]
    pub clocks: Vec<ClockSource>,
    #[serde(default)]
    pub rf_chains: Vec<RfChainSpec>,
    #[serde(default)]
    pub instances: Vec<Instance>,
    #[serde(default)]
    pub rails: Vec<RailSpec>,
    #[serde(default)]
    pub sequencing_edges: Vec<SequencingEdge>,
}

fn default_catalog_dir() -> String {
    "../../catalog".to_string()
}

fn default_header_prefix() -> String {
    "EC".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubsystemFragment {
    #[serde(default)]
    pub instances: Vec<Instance>,
    #[serde(default)]
    pub rails: Vec<RailSpec>,
    #[serde(default)]
    pub sequencing_edges: Vec<SequencingEdge>,
    #[serde(default)]
    pub kill_switches: Vec<KillSwitchSpec>,
    #[serde(default)]
    pub high_speed_buses: Vec<HighSpeedBus>,
    #[serde(default)]
    pub i2c_buses: Vec<I2cBusSpec>,
    #[serde(default)]
    pub clocks: Vec<ClockSource>,
    #[serde(default)]
    pub rf_chains: Vec<RfChainSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustDomain {
    pub id: String,
    pub class: String,
    pub max_openness: String,
    #[serde(default)]
    pub untrusted: bool,
    #[serde(default)]
    pub requires_kill_switch: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub refdes: String,
    pub mpn: String,
    pub role: String,
    pub domain: String,
    #[serde(default)]
    pub sheet: Option<String>,
    #[serde(default)]
    pub block: Option<String>,
    #[serde(default)]
    pub truth_file: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub unit_cost_usd: f64,
    #[serde(default = "default_qty")]
    pub qty: u32,
    #[serde(default)]
    pub dnp: bool,
    #[serde(default)]
    pub placement_mm: Option<[f64; 3]>,
    #[serde(default)]
    pub props: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub pins: BTreeMap<String, String>,
    #[serde(default)]
    pub nc_pins: Vec<String>,
}

fn default_qty() -> u32 {
    1
}

impl Instance {
    pub fn prop_f64(&self, key: &str) -> Option<f64> {
        match self.props.get(key)? {
            toml::Value::Float(v) => Some(*v),
            toml::Value::Integer(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn prop_bool(&self, key: &str) -> Option<bool> {
        self.props.get(key)?.as_bool()
    }

    pub fn prop_str(&self, key: &str) -> Option<&str> {
        self.props.get(key)?.as_str()
    }

    pub fn prop_str_list(&self, key: &str) -> Vec<String> {
        self.props
            .get(key)
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(ToOwned::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RailSpec {
    pub id: String,
    pub v_nom_v: f64,
    pub v_tol_pct: f64,
    pub i_rated_ma: f64,
    pub load_ma_steady: f64,
    pub load_ma_burst: f64,
    #[serde(default)]
    pub source_domain: Option<String>,
    #[serde(default)]
    pub source_net: Option<String>,
    #[serde(default)]
    pub parent_rail: Option<String>,
    #[serde(default)]
    pub path_r_ohm: Option<f64>,
    #[serde(default)]
    pub allow_negative_v: bool,
    #[serde(default)]
    pub bipolar_signal: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequencingEdge {
    pub from_rail: String,
    pub to_rail: String,
    pub min_delay_ms: f64,
    #[serde(default)]
    pub max_delay_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KillSwitchSpec {
    pub id: String,
    pub target_domain: String,
    pub cut_rails: Vec<String>,
    #[serde(default)]
    pub crossing_nets: Vec<String>,
    #[serde(default)]
    pub max_leakage_ua: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HighSpeedBus {
    pub id: String,
    pub protocol: String,
    pub from_domain: String,
    pub to_domain: String,
    #[serde(default)]
    pub dma_capable: bool,
    #[serde(default)]
    pub target_ohm: Option<f64>,
    #[serde(default)]
    pub nets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct I2cBusSpec {
    pub bus_id: String,
    pub peripheral_name: String,
    pub io_voltage_v: f64,
    pub wake_required: bool,
    /// Peripheral kernel clock. Required with `timingr_hex`, whose fields count its periods.
    #[serde(default)]
    pub kernel_clock_mhz: Option<f64>,
    #[serde(default)]
    pub timingr_hex: Option<String>,
    #[serde(default)]
    pub sda_hold_ns: Option<u32>,
    #[serde(default)]
    pub devices: Vec<I2cDeviceSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct I2cDeviceSpec {
    pub name: String,
    pub addr_7bit: u8,
    pub domain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockSource {
    pub name: String,
    pub freq_mhz: f64,
    pub max_harmonic: u32,
    pub fundamental_dbm: f64,
    pub rolloff_db_per_order: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RfChainSpec {
    pub id: String,
    pub bands: Vec<RfBandSpec>,
    pub antenna_keepout_clear_mm: f64,
    pub antenna_keepout_min_mm: f64,
    pub isolation_db: f64,
    pub min_isolation_db: f64,
    pub sar_head_1g_w_per_kg: f64,
    pub sar_body_10g_w_per_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RfBandSpec {
    pub name: String,
    pub f_low_mhz: f64,
    pub f_high_mhz: f64,
    pub rx_noise_floor_dbm: f64,
    pub s11_db: f64,
    pub max_s11_db: f64,
    pub efficiency_pct: f64,
    pub min_efficiency_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerConfig {
    pub mcu_mpn: String,
    pub host_i2c_bus: String,
    pub low_power_mode: String,
    pub iwdg_timeout_ms: u32,
    #[serde(default)]
    pub boot_release_sequence: Vec<String>,
    #[serde(default)]
    pub required_boot_order: Vec<String>,
    #[serde(default)]
    pub signals: Vec<ControllerSignalSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerSignalSpec {
    pub signal: String,
    pub pin: String,
    #[serde(default)]
    pub net: Option<String>,
    #[serde(default)]
    pub af: Option<String>,
    pub io_voltage_v: f64,
    #[serde(default)]
    pub exti: bool,
    #[serde(default)]
    pub active_low: bool,
    #[serde(default)]
    pub requires_lp_wake: bool,
    #[serde(default)]
    pub is_tamper: bool,
    #[serde(default)]
    pub is_sense: bool,
    #[serde(default)]
    pub expected_net_role: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootPolicy {
    pub measured_boot: bool,
    pub anti_rollback_counters: bool,
    pub boot_flash_layer: String,
    pub nor_qe_bit: u8,
    pub nor_bp_relock: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DebugPolicy {
    pub production_fuse_locked: bool,
    pub swd_gated_or_removable: bool,
    pub undeclared_debug_headers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetSpec {
    pub schema_version: String,
    pub device_id: String,
    pub z_max_mm: f64,
    pub bom_qty100_target_usd: f64,
    pub bom_qty100_max_usd: f64,
    pub cycle_spend_cap_usd: f64,
    pub cycle_spend_projected_usd: f64,
    #[serde(default)]
    pub required_rf_bands: Vec<String>,
    /// Domains that must have a kill switch. `design.toml` cannot waive this requirement.
    #[serde(default)]
    pub required_kill_switch_domains: Vec<String>,
    #[serde(default)]
    pub battery_capacity_mah_min: Option<f64>,
    #[serde(default)]
    pub battery_capacity_mah_nominal: Option<f64>,
    #[serde(default)]
    pub battery_eol_swell_pct_min: Option<f64>,
    #[serde(default)]
    pub sar_fcc_1g_limit_w_per_kg: Option<f64>,
    #[serde(default)]
    pub sar_ce_10g_limit_w_per_kg: Option<f64>,
    pub max_steady_power_w: f64,
    pub max_skin_temp_degc: f64,
    pub max_junction_temp_degc: f64,
    #[serde(default)]
    pub max_batt_charge_temp_degc: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackupSpec {
    pub schema_version: String,
    pub layer_count: u32,
    pub stackup_code: String,
    pub laminate: String,
    pub ul94_rating: String,
    pub nominal_thickness_mm: f64,
    pub tolerance_pct: f64,
    pub bare_thickness_mm: f64,
    pub bare_tol_mm: f64,
    pub mask_allowance_mm: [f64; 2],
    pub min_trace_um: f64,
    pub min_space_um: f64,
    pub min_drill_mm: f64,
    pub min_via_pad_mm: f64,
    pub min_annular_ring_mm: f64,
    pub microvias_allowed: bool,
    pub vippo_allowed: bool,
    pub stacked_vias_allowed: bool,
    pub layers: Vec<StackupLayer>,
    #[serde(default)]
    pub impedances: Vec<ImpedanceRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackupLayer {
    pub index: u32,
    pub name: String,
    pub kind: String,
    pub copper_oz: f64,
    pub dielectric_above_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpedanceRule {
    pub id: String,
    pub mode: String,
    pub target_ohm: f64,
    pub tolerance_pct: f64,
    pub trace_width_mm: f64,
    #[serde(default)]
    pub gap_mm: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicsSpec {
    pub schema_version: String,
    pub coord_frame: String,
    pub board_size_mm: [f64; 2],
    pub pcb_thickness_mm: f64,
    pub z_columns: Vec<ZColumn>,
    #[serde(default)]
    pub battery_cavity: Option<BatteryCavity>,
    #[serde(default)]
    pub keepouts_3d: Vec<Keepout3D>,
    #[serde(default)]
    pub fpc_routes: Vec<FpcRoute>,
    #[serde(default)]
    pub assembly_steps: Vec<AssemblyStep>,
    pub thermal_model: ThermalModelSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZColumn {
    pub name: String,
    pub slices: Vec<ZSlice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZSlice {
    pub part: String,
    pub nominal_mm: f64,
    pub tol_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatteryCavity {
    pub cell_nominal_z_mm: f64,
    pub cavity_z_mm: f64,
    pub thermal_break_mm: f64,
    pub min_swell_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FpcRoute {
    pub name: String,
    pub bend_radius_mm: f64,
    pub min_bend_radius_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyStep {
    pub step: u32,
    pub name: String,
    pub accessible: bool,
    #[serde(default)]
    pub blocked_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermalModelSpec {
    pub kind: String,
    pub ambient_degc: f64,
    pub steady_power_w: f64,
    pub layers: Vec<ThermalLayerSpec>,
    pub r_theta_jc_degc_per_w: f64,
    #[serde(default)]
    pub r_theta_batt_break_degc_per_w: f64,
    pub r_theta_skin_to_amb_degc_per_w: f64,
    #[serde(default)]
    pub batt_charge_loss_w: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermalLayerSpec {
    pub name: String,
    pub thickness_mm: f64,
    pub k_w_per_mk: f64,
    pub area_mm2: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerSafetySpec {
    pub schema_version: String,
    #[serde(default)]
    pub pd_sink: Option<PdSinkSafetySpec>,
    #[serde(default)]
    pub battery_charger: Option<BatteryChargerSafetySpec>,
    #[serde(default)]
    pub barriers: Vec<SafetyBarrier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdSinkSafetySpec {
    pub pd_max_contract_v: f64,
    pub vbus_tvs_v_rwm_min_v: f64,
    pub vbus_cap_rated_min_v: f64,
    pub vbus_efuse_abs_max_min_v: f64,
    #[serde(default = "d_cc_abs")]
    pub cc_abs_max_v: f64,
    #[serde(default = "d_true_b")]
    pub usb_data_gate_required: bool,
}

fn d_cc_abs() -> f64 {
    6.0
}

fn d_true_b() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatteryChargerSafetySpec {
    pub charger_abs_max_v: f64,
    pub charger_vreg_v: f64,
    pub charger_vreg_ceiling_v: f64,
    pub charger_watchdog_cfg: String,
    pub hw_charge_cutoff_max_degc: f64,
    pub controller_iwdg_max_s: f64,
    pub hw_ce_n_inhibit: bool,
    pub dpr_throttle_vbat_v: f64,
    pub dpr_modem_burst_cap_a: f64,
    pub r_vsys_path_ohm: f64,
    pub r_vbat_path_ohm: f64,
    pub regn_min_v: f64,
    pub regn_max_v: f64,
    pub ntc_network: NtcNetworkSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NtcNetworkSpec {
    pub r_pu_ntc_ohm: f64,
    pub r1_ohm: f64,
    pub r2_ohm: f64,
    pub r3_ohm: f64,
    pub r_s_ohm: f64,
    pub r_hys_ohm: f64,
    pub r_pu_out_ohm: f64,
    pub r_ser_ohm: f64,
    pub r_pd_ohm: f64,
    pub r_ce_pu_ohm: f64,
    pub r_tol_frac: f64,
    pub ntc_r25_ohm: f64,
    pub ntc_beta_k: f64,
    pub ntc_tol_frac: f64,
    pub comp_vos_max_v: f64,
    pub comp_ib_max_a: f64,
    pub comp_ioh_max_a: f64,
    pub comp_vol_max_v: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SafetyBarrier {
    pub kind: String,
    pub role_ref: String,
    pub mpn: String,
    pub net: String,
    pub rated_value: f64,
    pub rated_unit: String,
    pub operating_max_value: f64,
    pub datasheet_sha256: String,
}
