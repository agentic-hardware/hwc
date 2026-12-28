//! Regression tests for the Round 2 critic findings: required kill switches, SuperSpeed lanes,
//! firmware-driven pins during switch travel, and the I2C kernel clock.

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{
    TempDir, add, add_signal, assert_clean, assert_erc, assert_fails, assert_passes, assert_says,
    capacitor, change_model, edited, link, part, remove, resistor, set_ohm, superspeed,
    swapped_superspeed, wire,
};
use hwc_engine::emit::emit_all;
use hwc_engine::ir::device_model::DeviceModel;
use hwc_engine::ir::loader::{LoadedDesign, load_design};
use hwc_engine::mutate::run_mutation_suite;
use hwc_engine::verify::verify_design;

const KS: &str = "KILLSWITCH_BACKPOWER_PATH";
const ENABLES: &str = "PWR-ENABLE-DEFAULTS";
const USB: &str = "NET-USB-CONNECTIVITY";

// ---- TV-01: the product, not the engine, decides which domains need a switch ----

fn missing_switches(d: &LoadedDesign) -> (Vec<String>, bool) {
    let m = verify_design(d).manifest;
    let clean = m.is_gate_clean();
    let mut out: Vec<String> = m.sets.unknown.into_iter().collect();
    out.retain(|u| u.starts_with("KS-DECL-"));
    (out, clean)
}

fn kill_switch_checks(d: &LoadedDesign) -> Vec<String> {
    let mut out: Vec<String> = verify_design(d).manifest.sets.required;
    out.retain(|c| c.starts_with("KS-"));
    out
}

/// The synthetic product without its switch, with one domain class, trust, and flag.
fn without_switch(class: &str, untrusted: bool, flag: Option<bool>) -> LoadedDesign {
    edited(|d| {
        let dom = d.manifest.domains.iter_mut().find(|x| x.id == "port");
        let dom = dom.unwrap();
        dom.class = class.to_string();
        dom.untrusted = untrusted;
        dom.requires_kill_switch = flag;
        d.manifest.kill_switches.clear();
    })
}

const SWITCHED_CLASSES: [&str; 6] = [
    "camera",
    "microphone",
    "baseband",
    "wifi_bt",
    "gnss",
    "sensors_av",
];

#[test]
fn tv01_no_domain_class_implies_a_switch() {
    for class in SWITCHED_CLASSES {
        for untrusted in [false, true] {
            for flag in [None, Some(false)] {
                let d = without_switch(class, untrusted, flag);
                assert!(d.budget.required_kill_switch_domains.is_empty());
                let checks = kill_switch_checks(&d);
                assert!(checks.is_empty(), "{class} {untrusted} {flag:?} {checks:?}");
            }
        }
        let (missing, clean) = missing_switches(&without_switch(class, false, Some(true)));
        assert_eq!(missing, ["KS-DECL-port"], "{class}");
        assert!(!clean);
    }
}

#[test]
fn tv01_the_design_cannot_waive_a_budget_switch() {
    for flag in [None, Some(false), Some(true)] {
        let mut d = without_switch("sensors_av", false, flag);
        d.budget.required_kill_switch_domains = vec!["port".to_string()];
        let (missing, clean) = missing_switches(&d);
        assert_eq!(missing, ["KS-DECL-port"], "{flag:?}");
        assert!(!clean);
        // Deleting the domain itself does not remove the requirement either.
        d.manifest.domains.retain(|x| x.id != "port");
        let (missing, clean) = missing_switches(&d);
        assert_eq!(missing, ["KS-DECL-port"], "{flag:?}");
        assert!(!clean);
    }
}

/// Only the phones have switches, and their budgets keep every one of them required.
#[test]
fn tv01_no_product_switch_can_be_dropped_silently() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../designs");
    let mut counts = BTreeMap::new();
    for dir in fs::read_dir(root).unwrap() {
        let dir = dir.unwrap().path();
        if !dir.join("design.toml").is_file() {
            continue;
        }
        let base = load_design(&dir).unwrap();
        let switches = &base.manifest.kill_switches;
        let name = dir.file_name().unwrap().to_str().unwrap().to_string();
        counts.insert(name, switches.len());
        if switches.is_empty() {
            assert!(kill_switch_checks(&base).is_empty());
        }
        for (i, ks) in switches.iter().enumerate() {
            let mut d = base.clone();
            d.manifest.kill_switches.remove(i);
            for dom in &mut d.manifest.domains {
                dom.requires_kill_switch = Some(false);
            }
            let (missing, clean) = missing_switches(&d);
            assert_eq!(missing, [format!("KS-DECL-{}", ks.target_domain)]);
            assert!(!clean);
        }
    }
    let expected = [
        ("openphone-pocket-evt1", 5),
        ("openphone-track-b", 5),
        ("reference-usb-pd-sensor-hub", 0),
    ];
    assert_eq!(counts, expected.map(|(n, c)| (n.to_string(), c)).into());
}

/// A trusted domain that asks for a switch, with no budget entry, is no completeness failure.
#[test]
fn tv01_an_opt_in_switch_passes_the_mutation_suite() {
    let d = edited(|d| {
        let dom = d.manifest.domains.iter_mut().find(|x| x.id == "port");
        let dom = dom.unwrap();
        dom.untrusted = false;
        dom.requires_kill_switch = Some(true);
    });
    assert!(d.budget.required_kill_switch_domains.is_empty());
    let probes = |d: &LoadedDesign| {
        let r = run_mutation_suite(d, None);
        assert!(r.ok, "{:#?}", r.invariances);
        let inv = r.invariances.iter().find(|i| i.id.starts_with("INV-2"));
        inv.unwrap().detail.clone()
    };
    let detail = probes(&d);
    assert!(detail.contains("kill_switches.port_off"), "{detail}");
    assert!(!detail.contains("+flag"), "{detail}");
    // With a budget entry the suite also proves that the domain cannot opt out.
    let mut d = d;
    d.budget.required_kill_switch_domains = vec!["port".to_string()];
    let detail = probes(&d);
    assert!(
        detail.contains("kill_switches.port_off+flag_false"),
        "{detail}"
    );
}

// ---- TV-03 and TV-09: SuperSpeed lanes ----

/// The link with `C90` replaced by other parts between the same two nets.
fn lane_with(parts: &[(&str, &str, &str, DeviceModel)]) -> LoadedDesign {
    let mut d = superspeed(0.1);
    remove(&mut d, "C90");
    for (refdes, a, b, model) in parts {
        add(&mut d, refdes, a, b, model.clone());
    }
    d
}

#[test]
fn tv03_every_lane_blocks_direct_current() {
    let (a, b) = ("SS_A_TX_P", "SS_B_RX_P");
    for bridge in [link(0.0, true), resistor(0.01), resistor(10.0)] {
        let d = lane_with(&[("R90", a, b, bridge.clone())]);
        assert_erc(&d, USB, "passes direct current");
        // A capacitor beside the bridge does not help.
        let d = lane_with(&[("R90", a, b, bridge), ("C94", a, b, capacitor(0.1))]);
        assert_erc(&d, USB, "passes direct current");
    }
    // The same resistor in series with the capacitor is harmless.
    let d = lane_with(&[
        ("R90", a, "SS_MID", resistor(10.0)),
        ("C94", "SS_MID", b, capacitor(0.1)),
    ]);
    assert_passes(&d, USB);
}

#[test]
fn tv03_capacitors_of_a_lane_are_combined() {
    let (a, b) = ("SS_A_TX_P", "SS_B_RX_P");
    let series = |x: f64, y: f64| {
        lane_with(&[
            ("C94", a, "SS_MID", capacitor(x)),
            ("C95", "SS_MID", b, capacitor(y)),
        ])
    };
    assert_passes(&series(0.22, 0.22), USB);
    assert_erc(&series(0.1, 0.1), USB, "combine to 0.0500 uF");
    // One bad value counts even if the total would fit.
    assert_erc(&series(0.1, 1.0), USB, "coupling capacitor C95");
    let parallel = |x: f64| lane_with(&[("C94", a, b, capacitor(x)), ("C95", a, b, capacitor(x))]);
    assert_passes(&parallel(0.1), USB);
    assert_erc(&parallel(0.22), USB, "combine to 0.4400 uF");
}

#[test]
fn tv09_transmit_must_meet_receive() {
    assert_passes(&superspeed(0.1), USB);
    // Both pairs of one header swap places; plus still meets plus.
    assert_erc(&swapped_superspeed(), USB, "transmit must meet receive");
    // Pin directions count as well as names.
    let mut d = superspeed(0.1);
    let mpn = part(&mut d, "J91").mpn.clone();
    let truth = d.truths_by_mpn.get_mut(&mpn).unwrap();
    let pin = truth.pins.iter_mut().find(|p| p.pin_id == "3").unwrap();
    pin.direction = "output".to_string();
    assert_erc(&d, USB, "no single direction");
    // A bus that names only three lanes is not complete.
    let mut d = superspeed(0.1);
    d.manifest.high_speed_buses[1].nets.pop();
    assert_says(&d, USB, "3 separate lanes");
}

// ---- TV-04: firmware drives its pins while a switch is between contacts ----

/// The slide switch with a pull-down and a controller pin that senses it.
fn sensed_switch(pull_down_ohm: f64, sense_ohm: f64) -> LoadedDesign {
    edited(|d| {
        set_ohm(d, "R40", pull_down_ohm);
        add_signal(d, "20", "PA4", "MCU_SW_SENSE");
        add(
            d,
            "R90",
            "SW1_SENSOR_EN",
            "MCU_SW_SENSE",
            resistor(sense_ohm),
        );
    })
}

#[test]
fn tv04_sense_pin_cannot_lift_an_open_switch_pole() {
    assert_clean(&sensed_switch(10_000.0, 100_000.0));
    let strong = sensed_switch(100_000.0, 10_000.0);
    assert_fails(&strong, ENABLES, KS);
    assert_says(&strong, ENABLES, "`SW1_SENSOR_EN` does not stay below");
    assert_says(&strong, ENABLES, "U10 is not held off");
    // 0.46 V counts as low in a resistor ratio, but it is not a valid low level.
    assert_says(
        &sensed_switch(33_000.0, 100_000.0),
        ENABLES,
        "`SW1_SENSOR_EN` does not stay below",
    );
}

#[test]
fn tv04_marginal_divider_behind_a_gate_is_caught() {
    let gate_input = |pull_down_ohm: f64| {
        edited(|d| {
            wire(d, "U13", "2", "GATE_IN");
            add(
                d,
                "R90",
                "MCU_SENSOR_PWR_EN",
                "GATE_IN",
                resistor(100_000.0),
            );
            add(d, "R91", "GATE_IN", "GND", resistor(pull_down_ohm));
        })
    };
    assert_passes(&gate_input(10_000.0), ENABLES);
    assert_fails(&gate_input(33_000.0), ENABLES, KS);
    assert_says(
        &gate_input(33_000.0),
        ENABLES,
        "`GATE_IN` is not a valid low",
    );
}

#[test]
fn tv04_controller_pins_are_driven_independently() {
    // The gate output is high only while its two controller pins differ.
    let with = |series_ohm: f64| {
        edited(|d| {
            set_ohm(d, "R40", 10_000.0);
            add_signal(d, "20", "PA4", "MCU_OTHER");
            add(d, "R91", "MCU_OTHER", "GND", resistor(100_000.0));
            let mut gate = part(d, "U13").clone();
            gate.refdes = "U90".to_string();
            for (pin, net) in [
                ("1", "MCU_SENSOR_PWR_EN"),
                ("2", "MCU_OTHER"),
                ("4", "DIFFER"),
            ] {
                gate.pins.insert(pin.to_string(), net.to_string());
            }
            d.manifest.instances.push(gate);
            change_model(d, "U90", |m| match m {
                DeviceModel::LogicGate { op, .. } => *op = "xor".to_string(),
                other => panic!("not a gate: {other:?}"),
            });
            add(d, "R90", "DIFFER", "SW1_SENSOR_EN", resistor(series_ohm));
        })
    };
    assert_passes(&with(100_000.0), ENABLES);
    assert_says(
        &with(10_000.0),
        ENABLES,
        "`SW1_SENSOR_EN` does not stay below",
    );
}

// ---- TV-10: the I2C kernel clock is declared once ----

fn timed(mhz: Option<f64>, reg: &str) -> LoadedDesign {
    edited(|d| {
        let bus = &mut d.manifest.i2c_buses[0];
        bus.kernel_clock_mhz = mhz;
        bus.timingr_hex = Some(reg.to_string());
        bus.sda_hold_ns = Some(150);
    })
}

#[test]
fn tv10_timing_register_needs_its_kernel_clock() {
    let check = "FW-BUS-ADDRESSES";
    assert_clean(&timed(Some(160.0), "0x30962939"));
    // The same register gives 25 ns when its delay field is 1.
    for bad in [timed(None, "0x30962939"), timed(Some(160.0), "0x30912939")] {
        assert_fails(&bad, check, "PRE_SILICON_BOOT_FAIL");
    }
    assert_says(
        &timed(None, "0x30962939"),
        check,
        "kernel_clock_mhz is not declared",
    );
}

#[test]
fn tv10_kernel_clock_reaches_the_firmware_header() {
    let header = |d: &LoadedDesign| {
        let dir = TempDir::new();
        emit_all(d, dir.path()).unwrap();
        fs::read_to_string(dir.path().join("board_pins.h")).unwrap()
    };
    let text = header(&timed(Some(160.0), "0x30962939"));
    assert!(
        text.contains("#define NODE_I2C1_KERNEL_HZ 160000000U\n"),
        "{text}"
    );
    assert!(!header(&edited(|_| {})).contains("KERNEL_HZ"));
}
