//! Declarative catalog electrical primitive models (`catalog/models.toml`) and MCU pinmux tables (`catalog/mcu/*.toml`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceModelCatalog {
    pub schema_version: String,
    #[serde(default)]
    pub models: BTreeMap<String, DeviceModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpdtPole {
    pub com_pin: String,
    pub throws: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IsoChannel {
    pub a: String,
    pub b: String,
    /// `"a_to_b"`, `"b_to_a"`, or `"bidir"`.
    pub dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompChannel {
    pub inp: String,
    pub inm: String,
    pub out: String,
}

fn d_pin1() -> String {
    "1".to_string()
}

fn d_pin2() -> String {
    "2".to_string()
}

fn d_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
// A catalog holds about a hundred of these, so boxing would cost clarity and save nothing.
#[allow(clippy::large_enum_variant)]
pub enum DeviceModel {
    Resistor {
        r_ohm: f64,
        #[serde(default)]
        tol_pct: f64,
        #[serde(default = "d_pin1")]
        pin_a: String,
        #[serde(default = "d_pin2")]
        pin_b: String,
    },
    NtcThermistor {
        r25_ohm: f64,
        beta_k: f64,
        r_hot_ohm: f64,
        r_cold_ohm: f64,
        #[serde(default)]
        tol_pct: f64,
        #[serde(default = "d_pin1")]
        pin_a: String,
        #[serde(default = "d_pin2")]
        pin_b: String,
    },
    Capacitor {
        c_uf: f64,
        v_rated_v: f64,
        #[serde(default)]
        esr_mohm: Option<f64>,
        #[serde(default)]
        dielectric: Option<String>,
        #[serde(default = "d_pin1")]
        pin_a: String,
        #[serde(default = "d_pin2")]
        pin_b: String,
    },
    Inductor {
        l_uh: f64,
        r_dc_mohm: f64,
        i_sat_a: f64,
        #[serde(default = "d_pin1")]
        pin_a: String,
        #[serde(default = "d_pin2")]
        pin_b: String,
    },
    JumperLink {
        #[serde(default)]
        r_ohm: f64,
        #[serde(default = "d_true")]
        closed: bool,
        #[serde(default = "d_pin1")]
        pin_a: String,
        #[serde(default = "d_pin2")]
        pin_b: String,
    },
    Diode {
        anode_pins: Vec<String>,
        cathode_pins: Vec<String>,
        #[serde(default)]
        v_fwd_v: f64,
        #[serde(default)]
        i_rev_ua_25c: f64,
        #[serde(default)]
        i_rev_ua_85c: f64,
    },
    Zener {
        anode_pins: Vec<String>,
        cathode_pins: Vec<String>,
        #[serde(default)]
        v_fwd_v: f64,
        v_zener_v: f64,
        v_zener_min_v: f64,
        v_zener_max_v: f64,
        #[serde(default)]
        i_rev_ua_25c: f64,
        #[serde(default)]
        i_rev_ua_85c: f64,
    },
    Tvs {
        anode_pins: Vec<String>,
        cathode_pins: Vec<String>,
        v_rwm_v: f64,
        v_clamp_v: f64,
        #[serde(default)]
        bidirectional: bool,
    },
    Mosfet {
        /// `"nmos"` or `"pmos"`.
        polarity: String,
        gate_pins: Vec<String>,
        source_pins: Vec<String>,
        drain_pins: Vec<String>,
        #[serde(default)]
        v_th_min_v: f64,
        #[serde(default)]
        v_th_max_v: f64,
        #[serde(default)]
        r_ds_on_mohm: f64,
        #[serde(default)]
        i_dss_ua_25c: f64,
        #[serde(default)]
        i_dss_ua_85c: f64,
    },
    SpdtSwitch {
        poles: Vec<SpdtPole>,
    },
    MomentarySwitch {
        pin_a: Vec<String>,
        pin_b: Vec<String>,
    },
    Regulator {
        vin_pins: Vec<String>,
        vout_pins: Vec<String>,
        #[serde(default)]
        en_pin: Option<String>,
        #[serde(default)]
        en_active_low: bool,
        #[serde(default)]
        en_vil_max_v: Option<f64>,
        #[serde(default)]
        en_vih_min_v: Option<f64>,
        #[serde(default)]
        fb_pin: Option<String>,
        #[serde(default)]
        v_ref_v: Option<f64>,
        #[serde(default = "d_vref_tol")]
        v_ref_tol_pct: f64,
        #[serde(default)]
        fb_bias_max_na: f64,
        #[serde(default)]
        v_out_fixed_v: Option<f64>,
        #[serde(default)]
        min_vout_bulk_uf: Option<f64>,
        #[serde(default)]
        comp_pin: Option<String>,
        #[serde(default)]
        comp_hf_cap_range_pf: Option<[f64; 2]>,
        #[serde(default)]
        pg_pin: Option<String>,
        #[serde(default)]
        dr_high_pin: Option<String>,
        #[serde(default)]
        dr_low_pin: Option<String>,
        #[serde(default)]
        sw_pin: Option<String>,
        #[serde(default)]
        active_discharge_ohm: Option<f64>,
        #[serde(default)]
        i_off_ua_25c: f64,
        #[serde(default)]
        i_off_ua_85c: f64,
        abs_max_vin_v: f64,
    },
    LoadSwitch {
        vin_pins: Vec<String>,
        vout_pins: Vec<String>,
        en_pin: String,
        #[serde(default)]
        en_active_low: bool,
        #[serde(default)]
        en_vil_max_v: f64,
        #[serde(default)]
        en_vih_min_v: f64,
        #[serde(default)]
        qod_pin: Option<String>,
        #[serde(default)]
        r_on_mohm: f64,
        #[serde(default)]
        i_sd_ua_25c: f64,
        #[serde(default)]
        i_sd_ua_85c: f64,
    },
    Efuse {
        vin_pins: Vec<String>,
        vout_pins: Vec<String>,
        en_uvlo_pin: String,
        #[serde(default)]
        ovlo_pin: Option<String>,
        v_ref_v: f64,
        #[serde(default = "d_vref_tol")]
        v_ref_tol_pct: f64,
        abs_max_vin_v: f64,
        en_abs_max_v: f64,
        #[serde(default)]
        i_off_ua_25c: f64,
        #[serde(default)]
        i_off_ua_85c: f64,
    },
    Charger {
        vbus_pins: Vec<String>,
        bat_pins: Vec<String>,
        sys_pins: Vec<String>,
        ce_pin: String,
        #[serde(default)]
        ce_active_low: bool,
        #[serde(default)]
        regn_pin: Option<String>,
        #[serde(default)]
        ts_pin: Option<String>,
        vbus_abs_max_v: f64,
        vbus_op_max_v: f64,
    },
    Isolator {
        vcca_pins: Vec<String>,
        #[serde(default)]
        vccb_pins: Vec<String>,
        #[serde(default)]
        en_pin: Option<String>,
        #[serde(default)]
        en_active_low: bool,
        #[serde(default)]
        en_has_internal_pullup: bool,
        #[serde(default)]
        sel_pin: Option<String>,
        #[serde(default)]
        dir_pins: Vec<String>,
        #[serde(default)]
        i_off_supported: bool,
        #[serde(default)]
        open_drain_safe: bool,
        #[serde(default)]
        b_side_forbids_pullup: bool,
        #[serde(default)]
        leakage_per_channel: bool,
        #[serde(default)]
        max_leakage_ua_25c: f64,
        #[serde(default)]
        max_leakage_ua_85c: f64,
        #[serde(default)]
        channels: Vec<IsoChannel>,
    },
    LogicGate {
        /// `"and"`, `"xor"`, `"not"`, or `"dff"`.
        op: String,
        vcc_pin: String,
        in_pins: Vec<String>,
        out_pins: Vec<String>,
        #[serde(default)]
        i_off_supported: bool,
        #[serde(default)]
        i_off_ua_25c: f64,
        #[serde(default)]
        i_off_ua_85c: f64,
    },
    Comparator {
        vcc_pin: String,
        #[serde(default = "d_true")]
        open_drain: bool,
        channels: Vec<CompChannel>,
        #[serde(default)]
        v_uvlo_min_v: f64,
        #[serde(default)]
        vos_max_mv: f64,
        #[serde(default)]
        vol_max_v: f64,
    },
    Mcu {
        vdd_pins: Vec<String>,
        #[serde(default)]
        vcap_pins: Vec<String>,
        #[serde(default)]
        vcap_range_uf: Option<[f64; 2]>,
        #[serde(default)]
        reset_pin: Option<String>,
        #[serde(default)]
        swd_pins: Vec<String>,
        mcu_profile: String,
    },
    ProtectionIc {
        #[serde(default)]
        vpwr_pins: Vec<String>,
        #[serde(default)]
        protected_pairs: Vec<[String; 2]>,
        #[serde(default)]
        rpd_ties: Vec<[String; 2]>,
        #[serde(default)]
        hv_abs_max_v: f64,
        #[serde(default)]
        lv_abs_max_v: f64,
    },
    Ic {
        #[serde(default)]
        vcc_pins: Vec<String>,
        #[serde(default)]
        i2c_pins: Vec<String>,
        #[serde(default)]
        spi_pins: Vec<String>,
        #[serde(default)]
        en_pin: Option<String>,
        #[serde(default)]
        i_off_supported: bool,
        #[serde(default)]
        max_leakage_ua_25c: f64,
        #[serde(default)]
        max_leakage_ua_85c: f64,
    },
    Connector {
        #[serde(default)]
        is_external: bool,
        #[serde(default)]
        is_debug: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McuCatalog {
    pub schema_version: String,
    pub mpn: String,
    pub package: String,
    pub io_bank_nominal_v: f64,
    #[serde(default = "d_io_tol")]
    pub io_bank_tol_v: f64,
    pub exti_prefix: String,
    pub exti_max_line: u8,
    pub max_iwdg_ms: u32,
    #[serde(default)]
    pub low_power_wake_i2c: Vec<String>,
    #[serde(default)]
    pub wake_i2c_pins: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub tamper_pins: Vec<String>,
    #[serde(default)]
    pub valid_afs: BTreeMap<String, String>,
    #[serde(default)]
    pub af_required_signals: Vec<String>,
    #[serde(default)]
    pub inverting_driver_signals: Vec<String>,
}

fn d_io_tol() -> f64 {
    0.05
}

fn d_vref_tol() -> f64 {
    1.0
}

impl DeviceModelCatalog {
    pub fn get(&self, mpn: &str) -> Option<&DeviceModel> {
        self.models.get(mpn)
    }
}
