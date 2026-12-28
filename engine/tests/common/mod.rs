//! Builds a synthetic product in a temporary directory. It uses the shared catalog but no
//! product from `designs/`.

#![allow(dead_code, clippy::unwrap_used)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use hwc_engine::contract::diagnostic::DiagnosticCode;
use hwc_engine::ir::device_model::DeviceModel;
use hwc_engine::ir::loader::{LoadedDesign, load_design};
use hwc_engine::ir::model::Instance;
use hwc_engine::verify::{VerifyOutput, verify_design};

pub const CATALOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../catalog");
const PD_NODE: &str = include_str!("pd_node.txt");

/// Temporary directory, removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hwc-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, name: &str, text: &str) {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn q(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// `[[instances]]` tables from lines of `refdes mpn role domain pin=net ... [nc=1,2]`.
fn instances_toml(table: &str) -> String {
    let mut s = String::new();
    for line in table
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let w: Vec<&str> = line.split_whitespace().collect();
        let _ = writeln!(s, "[[instances]]\nrefdes = {}\nmpn = {}", q(w[0]), q(w[1]));
        let _ = writeln!(
            s,
            "role = {}\ndomain = {}\nunit_cost_usd = 0.1",
            q(w[2]),
            q(w[3])
        );
        let mut pins = String::new();
        for (pin, net) in w[4..].iter().map(|p| p.split_once('=').unwrap()) {
            if pin == "nc" {
                let list: Vec<String> = net.split(',').map(q).collect();
                let _ = writeln!(s, "nc_pins = [{}]", list.join(", "));
            } else {
                let _ = writeln!(pins, "{} = {}", q(pin), q(net));
            }
        }
        let _ = writeln!(s, "[instances.pins]\n{pins}");
    }
    s
}

const BUDGET: &str = r#"
schema_version = "0.1.0"
device_id = "synthetic-pd-node"
z_max_mm = 20.0
bom_qty100_target_usd = 40.0
bom_qty100_max_usd = 60.0
cycle_spend_cap_usd = 100.0
cycle_spend_projected_usd = 50.0
max_steady_power_w = 2.0
max_skin_temp_degc = 60.0
max_junction_temp_degc = 105.0
"#;

const STACKUP: &str = r#"
schema_version = "0.1.0"
layer_count = 2
stackup_code = "S/S"
laminate = "FR-4"
ul94_rating = "UL 94 V-0"
nominal_thickness_mm = 1.6
tolerance_pct = 10.0
bare_thickness_mm = 1.56
bare_tol_mm = 0.11
mask_allowance_mm = [0.03, 0.05]
min_trace_um = 150.0
min_space_um = 150.0
min_drill_mm = 0.3
min_via_pad_mm = 0.6
min_annular_ring_mm = 0.15
microvias_allowed = false
vippo_allowed = false
stacked_vias_allowed = false
layers = [
  { index = 1, name = "TOP", kind = "signal", copper_oz = 1.0, dielectric_above_mm = 0.0 },
  { index = 2, name = "BOT", kind = "signal", copper_oz = 1.0, dielectric_above_mm = 1.5 },
]
"#;

const PD_SINK: &str = r#"
schema_version = "0.1.0"
[pd_sink]
pd_max_contract_v = 9.0
vbus_tvs_v_rwm_min_v = 24.0
vbus_cap_rated_min_v = 35.0
vbus_efuse_abs_max_min_v = 28.0
"#;

fn rail(id: &str, v: f64, parent: &str, domain: &str) -> String {
    let parent = if parent.is_empty() {
        String::new()
    } else {
        format!("parent_rail = {}\n", q(parent))
    };
    format!(
        "[[rails]]\nid = {}\nv_nom_v = {v:?}\nv_tol_pct = 3.0\ni_rated_ma = 2000.0\n\
         load_ma_steady = 50.0\nload_ma_burst = 100.0\nsource_domain = {}\n{parent}\n",
        q(id),
        q(domain)
    )
}

/// USB-PD sensor node: 9 V sink, no battery, no radio, one slide-switch-isolated sensor port.
pub fn pd_node_toml() -> String {
    let mut s = format!(
        r#"
schema_version = "0.1.0"
design_id = "synthetic-pd-node"
revision = "t0"
gate_id = "G0"
trust_scope = "TEST"
mode = "full_netlist"
catalog_dir = {}
fw_header_prefix = "node"

[controller_config]
mcu_mpn = "STM32U575RIT6"
host_i2c_bus = "i2c3"
low_power_mode = "STOP2"
iwdg_timeout_ms = 1500

[debug_policy]
production_fuse_locked = false
swd_gated_or_removable = true
undeclared_debug_headers = []
"#,
        q(CATALOG)
    );
    for (signal, pin, net, extra) in [
        (
            "cc_flt_n",
            "PB2",
            "MCU_CC_FLT_N",
            "exti = true\nactive_low = true",
        ),
        (
            "pd_int_n",
            "PC4",
            "MCU_FUSB_INT_N",
            "exti = true\nactive_low = true",
        ),
        (
            "vbus_flt_n",
            "PA3",
            "MCU_VBUS_FLT_N",
            "exti = true\nactive_low = true",
        ),
        ("i2c1_scl", "PB6", "MCU_I2C1_SCL", "af = \"AF4:I2C1_SCL\""),
        ("i2c1_sda", "PB7", "MCU_I2C1_SDA", "af = \"AF4:I2C1_SDA\""),
        ("i2c2_scl", "PB13", "MCU_I2C2_SCL", "af = \"AF4:I2C2_SCL\""),
        ("i2c2_sda", "PB14", "MCU_I2C2_SDA", "af = \"AF4:I2C2_SDA\""),
        ("i2c3_scl", "PC0", "MCU_I2C3_SCL", "af = \"AF4:I2C3_SCL\""),
        ("i2c3_sda", "PC1", "MCU_I2C3_SDA", "af = \"AF4:I2C3_SDA\""),
        ("sensor_pwr_en", "PB0", "MCU_SENSOR_PWR_EN", ""),
        ("usb_data_en", "PA8", "MCU_USB_DATA_EN", ""),
        ("pg_3v3", "PC6", "MCU_3V3_PG", ""),
        ("vsys_pg", "PC7", "MCU_VSYS_PG", ""),
        ("usb_dm", "PA11", "MCU_USB2_DM", ""),
        ("usb_dp", "PA12", "MCU_USB2_DP", ""),
        ("swo", "PB3", "MCU_SWO", ""),
    ] {
        let _ = writeln!(
            s,
            "[[controller_config.signals]]\nsignal = {}\npin = {}\nnet = {}\nio_voltage_v = 1.8\n{extra}",
            q(signal),
            q(pin),
            q(net)
        );
    }
    for (id, class, tier, untrusted, extra) in [
        ("ctl", "embedded_controller", "O1", false, ""),
        ("usb", "external_io", "O1", true, ""),
        (
            "port",
            "sensors_av",
            "O2",
            true,
            "requires_kill_switch = true",
        ),
        ("dbg", "debug", "O1", true, ""),
    ] {
        let _ = writeln!(
            s,
            "[[domains]]\nid = {}\nclass = {}\nmax_openness = {}\nuntrusted = {untrusted}\n{extra}",
            q(id),
            q(class),
            q(tier)
        );
    }
    s.push_str(
        r#"
[[kill_switches]]
id = "port_off"
target_domain = "port"
cut_rails = ["VSENSOR"]
crossing_nets = ["PORT_SCL_ISO", "PORT_SDA_ISO"]
max_leakage_ua = 25.0

[[high_speed_buses]]
id = "usb2"
protocol = "usb2"
from_domain = "usb"
to_domain = "ctl"
nets = ["CON_USB2_DP", "CON_USB2_DM", "MCU_USB2_DP", "MCU_USB2_DM"]
"#,
    );
    for (bus, io, wake, addr) in [
        ("i2c1", 1.8, false, 72),
        ("i2c2", 1.8, false, 34),
        ("i2c3", 1.8, true, 56),
    ] {
        let _ = writeln!(
            s,
            "[[i2c_buses]]\nbus_id = {}\nperipheral_name = {}\nio_voltage_v = {io:?}\n\
             wake_required = {wake}\n\
             devices = [{{ name = \"dev\", addr_7bit = {addr}, domain = \"ctl\" }}]",
            q(&format!("bus_{bus}")),
            q(bus)
        );
    }
    s.push_str(&rail("VBUS_IN", 9.0, "", "usb"));
    s.push_str(&rail("VBUS_PROT", 9.0, "VBUS_IN", "usb"));
    s.push_str(&rail("V4V8", 4.814, "VBUS_PROT", "ctl"));
    s.push_str(&rail("V3V3", 3.3, "V4V8", "ctl"));
    s.push_str(&rail("V1V8", 1.8, "V3V3", "ctl"));
    s.push_str(&rail("VSENSOR", 3.3, "V3V3", "ctl"));
    s.push_str(&instances_toml(PD_NODE));
    s
}

/// Write a design directory from its TOML files.
pub fn write_design(design: &str, power_safety: Option<&str>) -> TempDir {
    let dir = TempDir::new();
    dir.write("design.toml", design);
    dir.write("budget.toml", BUDGET);
    dir.write("stackup.toml", STACKUP);
    if let Some(p) = power_safety {
        dir.write("power_safety.toml", p);
    }
    dir
}

pub fn pd_node_dir() -> TempDir {
    write_design(&pd_node_toml(), Some(PD_SINK))
}

pub fn pd_node() -> LoadedDesign {
    let dir = pd_node_dir();
    load_design(dir.path()).expect("the synthetic product loads")
}

/// A design that is only a set of parts, for emitter and netlist tests.
pub fn parts_only(design_id: &str, table: &str) -> LoadedDesign {
    let text = format!(
        "schema_version = \"0.1.0\"\ndesign_id = {}\nrevision = \"t0\"\ngate_id = \"G0\"\n\
         trust_scope = \"TEST\"\ncatalog_dir = {}\n{}",
        q(design_id),
        q(CATALOG),
        instances_toml(table)
    );
    let dir = write_design(&text, None);
    load_design(dir.path()).expect("the parts-only design loads")
}

// ---- Edits ----

pub fn part<'a>(d: &'a mut LoadedDesign, refdes: &str) -> &'a mut Instance {
    d.manifest
        .instances
        .iter_mut()
        .find(|i| i.refdes == refdes)
        .unwrap_or_else(|| panic!("no part {refdes}"))
}

/// Wire a pin that was listed as unconnected, or move a wired pin.
pub fn wire(d: &mut LoadedDesign, refdes: &str, pin: &str, net: &str) {
    let p = part(d, refdes);
    p.nc_pins.retain(|n| n != pin);
    p.pins.insert(pin.to_string(), net.to_string());
}

/// Give a part a private model, leaving other parts with the same number alone.
pub fn set_model(d: &mut LoadedDesign, refdes: &str, model: DeviceModel) {
    let inst = part(d, refdes).clone();
    let mpn = format!("{}-TEST-{refdes}", inst.mpn);
    let mut truth = d.truth_for(&inst).unwrap().clone();
    truth.mpn.clone_from(&mpn);
    d.truths_by_mpn.insert(mpn.clone(), truth);
    d.device_models.models.insert(mpn.clone(), model);
    part(d, refdes).mpn = mpn;
}

/// Add a two-pin part (pins `1` and `2`) with the given model.
pub fn add(d: &mut LoadedDesign, refdes: &str, a: &str, b: &str, model: DeviceModel) {
    let mut inst = part(d, "R1").clone();
    inst.refdes = refdes.to_string();
    inst.pins = [
        ("1".to_string(), a.to_string()),
        ("2".to_string(), b.to_string()),
    ]
    .into();
    d.manifest.instances.push(inst);
    set_model(d, refdes, model);
}

pub fn resistor(ohm: f64) -> DeviceModel {
    DeviceModel::Resistor {
        r_ohm: ohm,
        tol_pct: 1.0,
        pin_a: "1".to_string(),
        pin_b: "2".to_string(),
    }
}

pub fn link(r_ohm: f64, closed: bool) -> DeviceModel {
    DeviceModel::JumperLink {
        r_ohm,
        closed,
        pin_a: "1".to_string(),
        pin_b: "2".to_string(),
    }
}

/// Thermistor with its resistance when hot, at 25 C, and when cold.
pub fn ntc(hot: f64, r25: f64, cold: f64) -> DeviceModel {
    DeviceModel::NtcThermistor {
        r25_ohm: r25,
        beta_k: 3_435.0,
        r_hot_ohm: hot,
        r_cold_ohm: cold,
        tol_pct: 1.0,
        pin_a: "1".to_string(),
        pin_b: "2".to_string(),
    }
}

/// A capacitor of the given value.
pub fn capacitor(c_uf: f64) -> DeviceModel {
    DeviceModel::Capacitor {
        c_uf,
        v_rated_v: 50.0,
        esr_mohm: None,
        dielectric: None,
        pin_a: "1".to_string(),
        pin_b: "2".to_string(),
    }
}

/// The part's own model after `change`.
pub fn change_model(d: &mut LoadedDesign, refdes: &str, change: impl FnOnce(&mut DeviceModel)) {
    let inst = part(d, refdes).clone();
    let mut model = d.model_for(&inst).unwrap().clone();
    change(&mut model);
    set_model(d, refdes, model);
}

pub fn set_ohm(d: &mut LoadedDesign, refdes: &str, ohm: f64) {
    change_model(d, refdes, |m| match m {
        DeviceModel::Resistor { r_ohm, .. } => *r_ohm = ohm,
        other => panic!("not a resistor: {other:?}"),
    });
}

pub fn remove(d: &mut LoadedDesign, refdes: &str) {
    d.manifest.instances.retain(|i| i.refdes != refdes);
}

/// Wire a spare controller pin and declare its signal, as a complete design must.
pub fn add_signal(d: &mut LoadedDesign, number: &str, pin: &str, net: &str) {
    wire(d, "U7", number, net);
    let cc = d.manifest.controller_config.as_mut().unwrap();
    let mut sig = cc.signals.last().unwrap().clone();
    sig.signal = format!("spare_{number}");
    sig.pin = pin.to_string();
    sig.net = Some(net.to_string());
    cc.signals.push(sig);
}

/// The synthetic product after one edit.
pub fn edited(edit: impl FnOnce(&mut LoadedDesign)) -> LoadedDesign {
    let mut d = pd_node();
    edit(&mut d);
    d
}

/// A SuperSpeed link between two headers. Each transmit line crosses to the receive line of the
/// other header through its own coupling capacitor: `C90` has `uf`, `C91` to `C93` have 0.1 uF.
pub fn superspeed(uf: f64) -> LoadedDesign {
    edited(|d| {
        for (refdes, domain, side) in [("J90", "usb", "A"), ("J91", "ctl", "B")] {
            let mut j = part(d, "J4").clone();
            j.refdes = refdes.to_string();
            j.domain = domain.to_string();
            for (pin, line) in [("1", "TX_P"), ("2", "TX_N"), ("3", "RX_P"), ("4", "RX_N")] {
                j.pins.insert(pin.to_string(), format!("SS_{side}_{line}"));
            }
            d.manifest.instances.push(j);
            // The header borrows its pinout from a power header, so make every pin a signal.
            change_model(d, refdes, |_| {});
            let mpn = part(d, refdes).mpn.clone();
            for pin in &mut d.truths_by_mpn.get_mut(&mpn).unwrap().pins {
                pin.direction = "bidir".to_string();
                pin.name = format!("IO{}", pin.pin_id);
            }
        }
        for (refdes, tx, rx, uf) in [
            ("C90", "SS_A_TX_P", "SS_B_RX_P", uf),
            ("C91", "SS_A_TX_N", "SS_B_RX_N", 0.1),
            ("C92", "SS_B_TX_P", "SS_A_RX_P", 0.1),
            ("C93", "SS_B_TX_N", "SS_A_RX_N", 0.1),
        ] {
            add(d, refdes, tx, rx, capacitor(uf));
        }
        let mut bus = d.manifest.high_speed_buses[0].clone();
        bus.id = "usb3".to_string();
        bus.protocol = "usb3".to_string();
        bus.nets = ["SS_A_TX_P", "SS_A_TX_N", "SS_A_RX_P", "SS_A_RX_N"]
            .map(String::from)
            .to_vec();
        d.manifest.high_speed_buses.push(bus);
    })
}

/// The link with both pairs of one header swapped. Plus still meets plus.
pub fn swapped_superspeed() -> LoadedDesign {
    let mut d = superspeed(0.1);
    for (refdes, pin, net) in [
        ("C90", "2", "SS_B_TX_P"),
        ("C91", "2", "SS_B_TX_N"),
        ("C92", "1", "SS_B_RX_P"),
        ("C93", "1", "SS_B_RX_N"),
    ] {
        wire(&mut d, refdes, pin, net);
    }
    d
}

// ---- Verdicts ----

/// The check `id` fails with an `ERC_ERROR` that contains `text`.
pub fn assert_erc(d: &LoadedDesign, id: &str, text: &str) {
    assert_says(d, id, text);
    let errors = verify_design(d).report.errors;
    assert!(
        errors
            .iter()
            .any(|e| e.code == DiagnosticCode::ErcError && e.message.contains(text)),
        "no ERC_ERROR with `{text}`: {errors:?}"
    );
}

/// The check `id` ran and passed, whatever the rest of the design does.
pub fn assert_passes(d: &LoadedDesign, id: &str) {
    let out = verify_design(d);
    assert!(
        out.manifest.sets.passed.iter().any(|p| p == id),
        "{id} did not pass: {:#?}",
        findings(&out)
    );
}

/// The check `id` fails, and one finding contains `text`.
pub fn assert_says(d: &LoadedDesign, id: &str, text: &str) {
    let out = verify_design(d);
    let all = findings(&out);
    assert!(
        out.manifest.sets.failed.iter().any(|f| f.starts_with(id))
            && all.iter().any(|f| f.contains(text)),
        "expected `{text}` from {id}, got {all:#?} from {:?}",
        out.manifest.sets.failed
    );
}

/// All `SUBCODE: message` lines of a check.
pub fn findings(out: &VerifyOutput) -> Vec<String> {
    out.report
        .errors
        .iter()
        .map(|e| format!("{}: {}", e.subcode.as_deref().unwrap_or("-"), e.message))
        .collect()
}

pub fn assert_clean(d: &LoadedDesign) {
    let out = verify_design(d);
    assert!(
        out.report.ok && out.manifest.is_gate_clean(),
        "expected a clean check, got {:#?} and unknown {:?}",
        findings(&out),
        out.manifest.sets.unknown
    );
}

/// The check `id` (or one below it) fails with `subcode`.
pub fn assert_fails(d: &LoadedDesign, id: &str, subcode: &str) {
    let out = verify_design(d);
    let failed = out.manifest.sets.failed.iter().any(|f| f.starts_with(id));
    let coded = out
        .report
        .errors
        .iter()
        .any(|e| e.subcode.as_deref() == Some(subcode));
    assert!(
        failed && coded,
        "expected {subcode} from {id}, got {:#?} from {:?}",
        findings(&out),
        out.manifest.sets.failed
    );
}
