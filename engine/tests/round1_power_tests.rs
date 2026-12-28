//! Regression tests for the Round 1 power, enable, and kill-switch findings. Each defect stands
//! next to the corrected circuit, which must stay clean.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    add, add_signal, assert_clean, assert_fails, assert_passes, assert_says, capacitor,
    change_model, edited, link, part, pd_node, remove, resistor, set_model, set_ohm, wire,
};
use hwc_engine::ir::device_model::DeviceModel;
use hwc_engine::ir::loader::LoadedDesign;
use hwc_engine::verify::verify_design;

const KS: &str = "KILLSWITCH_BACKPOWER_PATH";
const MISMATCH: &str = "RAIL_VOLTAGE_MISMATCH";

// ---- TV-01: every domain that requires a kill switch must have one declared ----

fn unknowns(d: &LoadedDesign) -> (Vec<String>, bool) {
    let m = verify_design(d).manifest;
    let clean = m.is_gate_clean();
    (m.sets.unknown.into_iter().collect(), clean)
}

#[test]
fn tv01_deleted_kill_switch_is_unknown_not_silent() {
    let (unknown, clean) = unknowns(&edited(|d| d.manifest.kill_switches.clear()));
    assert!(unknown.contains(&"KS-DECL-port".to_string()), "{unknown:?}");
    assert!(!clean);
    // A switch for some other domain does not count.
    let (unknown, _) = unknowns(&edited(|d| {
        d.manifest.kill_switches[0].target_domain = "usb".to_string();
    }));
    assert!(unknown.contains(&"KS-DECL-port".to_string()), "{unknown:?}");
}

#[test]
fn tv01_the_domain_can_opt_in_or_out() {
    let require = |id: &str, want: bool| {
        edited(|d| {
            let dom = d.manifest.domains.iter_mut().find(|x| x.id == id).unwrap();
            dom.requires_kill_switch = Some(want);
        })
    };
    assert_clean(&require("port", true));
    let (unknown, clean) = unknowns(&require("usb", true));
    assert!(unknown.contains(&"KS-DECL-usb".to_string()) && !clean);
    let mut out = require("port", false);
    out.manifest.kill_switches.clear();
    let (unknown, _) = unknowns(&out);
    assert!(!unknown.iter().any(|u| u.starts_with("KS-DECL-")));
}

// ---- Challenger 1: two drivers on one control net ----

#[test]
fn c1_controller_pin_on_the_switch_net_needs_a_series_resistor() {
    let sense = |ohm: f64| {
        edited(|d| {
            set_ohm(d, "R40", 10_000.0);
            add_signal(d, "20", "PA4", "MCU_SW_SENSE");
            add(d, "R90", "SW1_SENSOR_EN", "MCU_SW_SENSE", resistor(ohm));
        })
    };
    assert_clean(&sense(100_000.0));
    assert_fails(&sense(10.0), "PWR-DRIVER-CONTENTION", KS);
    let direct = edited(|d| add_signal(d, "20", "PA4", "SW1_SENSOR_EN"));
    assert_fails(&direct, "PWR-DRIVER-CONTENTION", KS);
}

/// A rail reaches the enable through an analog switch that untraced logic controls.
#[test]
fn c1_analog_switch_that_can_override_the_kill_switch_is_caught() {
    let with = |throw: &str| {
        edited(|d| {
            let mut sw = part(d, "SW1").clone();
            sw.refdes = "U91".to_string();
            sw.role = "analog_switch".to_string();
            sw.pins.insert("1".to_string(), "SPARE_THROW".to_string());
            sw.pins.insert("2".to_string(), "PORT_PORT_EN".to_string());
            sw.pins.insert("3".to_string(), throw.to_string());
            d.manifest.instances.push(sw);
            add(d, "R90", "SPARE_THROW", "GND", resistor(100_000.0));
        })
    };
    assert_clean(&with("SPARE_THROW"));
    assert_fails(&with("V1V8"), "KS-", KS);
}

// ---- Challenger 1: enables in reset and between switch contacts ----

/// The slide switch drives the load switch and the bus isolator without a gate.
fn direct_switch(pull_down_ohm: f64) -> LoadedDesign {
    edited(|d| {
        remove(d, "U13");
        remove(d, "R43");
        remove(d, "R42");
        wire(d, "U10", "3", "SW1_SENSOR_EN");
        wire(d, "U11", "5", "SW1_SENSOR_EN");
        add_signal(d, "20", "PA4", "MCU_SENSOR_PWR_EN");
        add(d, "R90", "MCU_SENSOR_PWR_EN", "GND", resistor(100_000.0));
        set_ohm(d, "R40", pull_down_ohm);
        // One spare pin now carries the old enable signal.
        let u7 = part(d, "U7");
        u7.pins.remove("20");
        u7.nc_pins.push("20".to_string());
        let cc = d.manifest.controller_config.as_mut().unwrap();
        cc.signals.retain(|s| s.signal != "spare_20");
    })
}

#[test]
fn c1_enable_must_be_held_off_between_switch_contacts() {
    assert_passes(&direct_switch(10_000.0), "PWR-ENABLE-DEFAULTS");
    // The isolator pulls its enable up inside, so a weak pull-down leaves it half on.
    assert_says(
        &direct_switch(100_000.0),
        "PWR-ENABLE-DEFAULTS",
        "not held off",
    );
    assert_says(
        &direct_switch(30_000.0),
        "PWR-ENABLE-DEFAULTS",
        "pull-down is",
    );
    let mut open = direct_switch(10_000.0);
    remove(&mut open, "R40");
    assert_says(&open, "PWR-ENABLE-DEFAULTS", "not held off");
}

#[test]
fn c1_enable_must_be_off_while_the_controller_is_in_reset() {
    let direct = |pull: Option<&str>| {
        edited(|d| {
            remove(d, "U13");
            remove(d, "R42");
            remove(d, "R43");
            wire(d, "U10", "3", "MCU_SENSOR_PWR_EN");
            wire(d, "U11", "5", "MCU_SENSOR_PWR_EN");
            if let Some(net) = pull {
                add(d, "R90", "MCU_SENSOR_PWR_EN", net, resistor(10_000.0));
            }
        })
    };
    let check = "PWR-ENABLE-DEFAULTS";
    assert_passes(&direct(Some("GND")), check);
    assert_says(&direct(None), check, "not held off");
    assert_says(&direct(Some("V1V8")), check, "not held off");
    // A regulator whose enable is strapped to its input is always on by design.
    assert_clean(&edited(|d| {
        let pins = &part(d, "U6").pins;
        assert_eq!(pins["3"], pins["1"]);
    }));
}

#[test]
fn c1_controller_must_be_able_to_switch_the_rail_off() {
    // The gate input that firmware owned is strapped high.
    let strapped = edited(|d| wire(d, "U13", "2", "V1V8"));
    assert_says(&strapped, "PWR-ENABLE-DEFAULTS", "U10");
}

// ---- TV-05: leakage through real networks ----

#[test]
fn tv05_leakage_through_a_middle_node_is_summed() {
    let split = |ohm: f64| {
        edited(|d| {
            add(d, "R90", "V3V3", "LEAK_MID", resistor(ohm));
            add(d, "R91", "LEAK_MID", "VSENSOR", resistor(ohm));
        })
    };
    assert_clean(&split(1_500_000.0));
    assert_fails(&split(22_000.0), "KS-LEAKAGE/", KS);
    // The same middle node held near ground passes nothing on.
    let held = edited(|d| {
        add(d, "R90", "V3V3", "LEAK_MID", resistor(1_000_000.0));
        add(d, "R91", "LEAK_MID", "VSENSOR", resistor(1_000_000.0));
        add(d, "R92", "LEAK_MID", "GND", resistor(1_000.0));
    });
    assert_clean(&held);
}

#[test]
fn tv05_isolator_leakage_counts_every_wired_channel() {
    let leak = |each: bool| {
        edited(|d| {
            change_model(d, "U11", |m| {
                if let DeviceModel::Isolator {
                    leakage_per_channel,
                    max_leakage_ua_85c,
                    ..
                } = m
                {
                    *leakage_per_channel = each;
                    *max_leakage_ua_85c = 15.0;
                }
            });
        })
    };
    // Two channels of 15 uA exceed the 25 uA budget; one figure for the part does not.
    assert_clean(&leak(false));
    assert_fails(&leak(true), "KS-LEAKAGE/", KS);
}

// ---- Challenger 2: resistive bridges ----

#[test]
fn c2_parallel_and_chained_bridges_across_a_regulator_are_combined() {
    let parallel = |ohm: f64| {
        edited(|d| {
            add(d, "R90", "V3V3", "V1V8", resistor(ohm));
            add(d, "R91", "V3V3", "V1V8", resistor(ohm));
        })
    };
    assert_passes(&parallel(2_200.0), "PWR-NO-SHORTS");
    assert_fails(&parallel(1_500.0), "PWR-NO-SHORTS", MISMATCH);
    let chain = |ohm: f64| {
        edited(|d| {
            add(d, "R90", "V3V3", "HOP", resistor(ohm));
            add(d, "R91", "HOP", "V1V8", resistor(ohm));
        })
    };
    assert_passes(&chain(600.0), "PWR-NO-SHORTS");
    assert_fails(&chain(400.0), "PWR-NO-SHORTS", MISMATCH);
}

#[test]
fn c2_a_switch_throw_carries_its_rail_voltage() {
    let high = edited(|d| wire(d, "SW1", "3", "VBUS_PROT"));
    assert_fails(&high, "PWR-VOLTAGE-WINDOW", MISMATCH);
    assert_passes(&pd_node(), "PWR-VOLTAGE-WINDOW");
}

// ---- TV-03: set-points at the worst corner ----

fn with_tolerance(refdes: &str, pct: f64) -> LoadedDesign {
    edited(|d| {
        change_model(d, refdes, |m| {
            if let DeviceModel::Resistor { tol_pct, .. } = m {
                *tol_pct = pct;
            }
        });
    })
}

#[test]
fn tv03_feedback_divider_tolerance_counts() {
    assert_clean(&with_tolerance("R21", 0.1));
    // The nominal output is unchanged.
    assert_fails(&with_tolerance("R21", 5.0), "PWR-SETPOINTS", MISMATCH);
}

#[test]
fn tv03_feedback_bias_current_counts() {
    // The same ratio at ten times the resistance: 100 nA through 560 kohm moves it by 56 mV.
    let weak = edited(|d| {
        set_ohm(d, "R6", 560_000.0);
        set_ohm(d, "R7", 100_000.0);
    });
    assert_fails(&weak, "PWR-SETPOINTS", MISMATCH);
}

#[test]
fn tv03_input_lockouts_hold_over_tolerance() {
    let top = |refdes: &'static str, ohm: f64| edited(|d| set_ohm(d, refdes, ohm));
    // OVLO trips at 14.0 V nominal, then at 14.9 V, which passes 15 V in the worst case.
    assert_clean(&top("R3", 122_600.0));
    assert_fails(
        &top("R3", 131_300.0),
        "PWR-SETPOINTS",
        "PD_SINK_UNPROTECTED",
    );
    // UVLO at 4.47 V nominal can miss a 4.5 V input.
    assert_fails(&top("R1", 104_500.0), "PWR-SETPOINTS", MISMATCH);
}

// ---- TV-03: capacitors that decide function ----

const PASSIVES: &str = "PWR-CRITICAL-PASSIVES";

#[test]
fn tv03_core_capacitor_total_handles_series_and_parallel() {
    let caps = |a: f64, b: f64, extra: Option<f64>| {
        edited(|d| {
            set_model(d, "C36", capacitor(a));
            set_model(d, "C37", capacitor(b));
            if let Some(c) = extra {
                add(d, "C90", "U7_VCAP", "GND", capacitor(c));
            }
        })
    };
    assert_clean(&caps(10.0, 10.0, None));
    assert_clean(&caps(4.7, 4.7, Some(2.2)));
    for bad in [
        caps(10.0, 1_000.0, None),
        caps(4.7, 4.7, None),
        caps(10.0, 10.0, Some(4.7)),
    ] {
        assert_fails(&bad, PASSIVES, "DECOUPLING_IMPEDANCE");
    }
}

#[test]
fn tv03_output_bulk_is_counted_through_closed_links_only() {
    let less = edited(|d| remove(d, "C23"));
    assert_fails(&less, PASSIVES, "DECOUPLING_IMPEDANCE");
    let behind = |closed: bool| {
        edited(|d| {
            part(d, "C23")
                .pins
                .insert("1".to_string(), "V4V8_FAR".to_string());
            add(d, "JP1", "V4V8", "V4V8_FAR", link(0.0, closed));
        })
    };
    assert_passes(&behind(true), PASSIVES);
    assert_fails(&behind(false), PASSIVES, "DECOUPLING_IMPEDANCE");
}

#[test]
fn tv03_compensation_capacitor_is_required_and_bounded() {
    let with = |uf: f64| edited(|d| set_model(d, "C17", capacitor(uf)));
    assert_clean(&with(0.00047));
    assert_fails(&with(0.0001), PASSIVES, "SPICE_INSTABILITY");
    assert_fails(&with(0.0022), PASSIVES, "SPICE_INSTABILITY");
    let gone = edited(|d| remove(d, "C17"));
    assert_fails(&gone, PASSIVES, "SPICE_INSTABILITY");
}

// ---- TV-03: dead-battery termination ----

#[test]
fn tv03_dead_battery_pins_sit_on_the_connector_side() {
    for (pin, net) in [("6", "PD_CC2"), ("6", "CON_CC1")] {
        let d = edited(|d| wire(d, "U2", pin, net));
        assert_says(&d, "PD-SINK-PROTECTION", "dead-battery termination");
    }
    let open = edited(|d| {
        let u2 = part(d, "U2");
        u2.pins.remove("7");
        u2.nc_pins.push("7".to_string());
    });
    assert_says(&open, "PD-SINK-PROTECTION", "dead-battery termination");
}

// ---- TV-11: pin provenance ----

#[test]
fn tv11_every_pin_names_its_source() {
    use hwc_engine::ir::truth::PinTruth;
    let spoil = |f: &dyn Fn(&mut PinTruth)| {
        edited(|d| {
            let mpn = part(d, "U6").mpn.clone();
            f(&mut d.truths_by_mpn.get_mut(&mpn).unwrap().pins[0]);
        })
    };
    assert_passes(&pd_node(), "CAT-PIN-PROVENANCE");
    let edits: [&dyn Fn(&mut PinTruth); 4] = [
        &|p| p.provenance.page = 0,
        &|p| p.provenance.table_ref = "  ".to_string(),
        &|p| p.provenance.source_sha256 = "A".repeat(64),
        &|p| p.provenance.source_sha256 = "ab".to_string(),
    ];
    for f in edits {
        assert_fails(&spoil(f), "CAT-PIN-PROVENANCE", "PINOUT_UNVERIFIED");
    }
}
