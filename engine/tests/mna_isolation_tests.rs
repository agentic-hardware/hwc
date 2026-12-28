//! Electrical and isolation defects, each next to a harmless neighbour that must stay clean.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    add, add_signal, assert_clean, assert_fails, link, ntc, part, pd_node, resistor, set_model,
    wire,
};
use hwc_engine::ir::device_model::{DeviceModel, SpdtPole};
use hwc_engine::ir::loader::LoadedDesign;
use hwc_engine::ir::model::NtcNetworkSpec;
use hwc_engine::verify::mna::solve_linear_system;
use hwc_engine::verify::ntc::solve_corners;

/// Fit a copy of the board's N-channel MOSFET (gate 1, source 2, drain 3) between other nets.
fn add_nmos(d: &mut LoadedDesign, refdes: &str, source: &str, drain: &str, gate: &str) {
    let mut q = part(d, "Q3").clone();
    q.refdes = refdes.to_string();
    for (pin, net) in [("1", gate), ("2", source), ("3", drain)] {
        q.pins.insert(pin.to_string(), net.to_string());
    }
    d.manifest.instances.push(q);
}

// ---- Linear solver ----

#[test]
fn linear_solver_pivots_and_rejects_bad_systems() {
    // A zero on the diagonal needs a row swap.
    let x = solve_linear_system(
        vec![
            vec![0.0, 2.0, 1.0],
            vec![1.0, 1.0, 1.0],
            vec![2.0, 1.0, -1.0],
        ],
        vec![7.0, 6.0, 1.0],
    )
    .unwrap();
    for (got, want) in x.iter().zip([1.0, 2.0, 3.0]) {
        assert!((got - want).abs() < 1e-12, "{x:?}");
    }
    // Conductances from 1 nS to 100 S in one matrix.
    let x =
        solve_linear_system(vec![vec![100.0, 0.0], vec![-1e-9, 2e-9]], vec![100.0, 0.0]).unwrap();
    assert!((x[1] - 0.5).abs() < 1e-9, "{x:?}");
    assert!(solve_linear_system(vec![vec![1.0, 1.0], vec![2.0, 2.0]], vec![1.0, 2.0]).is_none());
    assert!(solve_linear_system(vec![vec![1.0]], vec![1.0, 2.0]).is_none());
    assert!(solve_linear_system(vec![vec![f64::NAN]], vec![1.0]).is_none());
}

// ---- X1: switch poles are tracked by common pin ----

/// Give the slide switch a second pole whose common pin shares the first pole's net.
fn with_second_pole(throw_net: &str) -> LoadedDesign {
    let mut d = pd_node();
    let mut poles = match d.model_for(part(&mut d.clone(), "SW1")).unwrap() {
        DeviceModel::SpdtSwitch { poles } => poles.clone(),
        other => panic!("SW1 is {other:?}"),
    };
    poles.push(SpdtPole {
        com_pin: "5".to_string(),
        throws: vec!["6".to_string()],
    });
    set_model(&mut d, "SW1", DeviceModel::SpdtSwitch { poles });
    let mpn = part(&mut d, "SW1").mpn.clone();
    let truth = d.truths_by_mpn.get_mut(&mpn).unwrap();
    let com = truth.pins.iter().find(|p| p.pin_id == "2").unwrap().clone();
    for id in ["5", "6"] {
        let mut p = com.clone();
        p.pin_id = id.to_string();
        truth.pins.push(p);
    }
    wire(&mut d, "SW1", "5", "SW1_SENSOR_EN");
    wire(&mut d, "SW1", "6", throw_net);
    d
}

#[test]
fn x1_second_pole_on_the_same_common_net_is_enumerated() {
    // A pole with a weak load does nothing; one that adds a rail defeats the cut, and one that
    // adds ground shorts the rail of the first pole.
    let mut loaded = with_second_pole("SPARE_THROW");
    add(&mut loaded, "R90", "SPARE_THROW", "GND", resistor(10_000.0));
    assert_clean(&loaded);
    assert_fails(
        &with_second_pole("GND"),
        "PWR-DRIVER-CONTENTION",
        "KILLSWITCH_BACKPOWER_PATH",
    );
    assert_fails(
        &with_second_pole("V1V8"),
        "KS-",
        "KILLSWITCH_BACKPOWER_PATH",
    );
}

// ---- X2: zero-ohm links join nets exactly ----

#[test]
fn x2_zero_ohm_link_on_an_enable_net_defeats_the_kill_switch() {
    let with = |closed: bool| {
        let mut d = pd_node();
        let enable = part(&mut d, "U10").pins["3"].clone();
        add(&mut d, "JP1", &enable, "V3V3", link(0.0, closed));
        d
    };
    assert_clean(&with(false));
    assert_fails(&with(true), "KS-", "KILLSWITCH_BACKPOWER_PATH");
}

#[test]
fn x2_impossible_resistances_are_rejected() {
    for model in [link(-0.01, true), resistor(0.0), resistor(-10.0)] {
        let mut d = pd_node();
        // In parallel with an existing pull-down, so only the value can be at fault.
        add(&mut d, "R900", "MCU_BOOT0", "GND", model.clone());
        assert_fails(&d, "PWR-MODEL-PHYSICAL", "RAIL_VOLTAGE_MISMATCH");
    }
    let mut d = pd_node();
    add(&mut d, "R900", "MCU_BOOT0", "GND", resistor(10_000.0));
    assert_clean(&d);
}

// ---- X3: body diodes conduct whatever the gate does ----

#[test]
fn x3_reverse_body_diode_bypasses_isolation_into_the_controller() {
    let mut d = pd_node();
    // Gate grounded: the channel is off, but source to drain still conducts.
    add_nmos(&mut d, "Q90", "PORT_SCL_ISO", "MCU_SENSOR_PWR_EN", "GND");
    assert_fails(&d, "SEC-CONTROLLER-ISOLATION", "KILLSWITCH_BACKPOWER_PATH");
    let mut d = pd_node();
    add_nmos(&mut d, "Q90", "MCU_SENSOR_PWR_EN", "PORT_SCL_ISO", "GND");
    assert_fails(&d, "SEC-CONTROLLER-ISOLATION", "KILLSWITCH_BACKPOWER_PATH");
    // The same transistor inside the untrusted port is harmless.
    let mut d = pd_node();
    add_nmos(&mut d, "Q90", "GND", "PORT_SCL_ISO", "GND");
    assert_clean(&d);
}

#[test]
fn x3_diode_lets_untrusted_silicon_pull_reset_low() {
    let diode = |a: &str, k: &str| {
        let mut d = pd_node();
        add(
            &mut d,
            "D90",
            a,
            k,
            DeviceModel::Diode {
                anode_pins: vec!["1".to_string()],
                cathode_pins: vec!["2".to_string()],
                v_fwd_v: 0.3,
                i_rev_ua_25c: 0.1,
                i_rev_ua_85c: 1.0,
            },
        );
        d
    };
    let check = "SEC-CONTROLLER-ISOLATION";
    assert_fails(
        &diode("MCU_NRST", "PORT_SCL_ISO"),
        check,
        "ROT_BOOTCHAIN_BROKEN",
    );
    assert_fails(
        &diode("PORT_SCL_ISO", "MCU_NRST"),
        check,
        "ROT_BOOTCHAIN_BROKEN",
    );
}

// ---- X4: push-pull outputs on I2C ----

fn push_pull() -> DeviceModel {
    DeviceModel::LogicGate {
        op: "and".to_string(),
        vcc_pin: "1".to_string(),
        in_pins: Vec::new(),
        out_pins: vec!["2".to_string()],
        i_off_supported: true,
        i_off_ua_25c: 0.0,
        i_off_ua_85c: 0.0,
    }
}

#[test]
fn x4_push_pull_driver_on_an_i2c_line_or_a_bridged_net() {
    let mut direct = pd_node();
    add(&mut direct, "U90", "V1V8", "MCU_I2C2_SDA", push_pull());
    assert_fails(&direct, "SEC-I2C-CONTENTION", "KILLSWITCH_BUS_HANG");

    let mut bridged = pd_node();
    add(&mut bridged, "U90", "V1V8", "SDA_STUB", push_pull());
    add(
        &mut bridged,
        "R90",
        "SDA_STUB",
        "MCU_I2C2_SDA",
        resistor(100.0),
    );
    assert_fails(&bridged, "SEC-I2C-CONTENTION", "KILLSWITCH_BUS_HANG");

    // The same driver on an ordinary net is fine.
    let mut other = pd_node();
    add(&mut other, "U90", "V1V8", "LED", push_pull());
    add(&mut other, "R90", "LED", "GND", resistor(1_000.0));
    assert_clean(&other);
}

// ---- X5/X6: thermistors are checked hot and cold ----

/// Regulator enable divider with a thermistor in one position. The enable threshold is near
/// 1.2 V and the input is as low as 4.4 V.
fn enable_divider(top: DeviceModel, bottom: DeviceModel) -> LoadedDesign {
    let mut d = pd_node();
    set_model(&mut d, "R19", top);
    set_model(&mut d, "R20", bottom);
    d
}

#[test]
fn x5_hot_thermistor_that_shorts_an_enable_is_caught() {
    let bottom = ntc(1_000.0, 10_000.0, 42_000.0);
    assert_clean(&enable_divider(resistor(1_000.0), bottom.clone()));
    // Enough when cold (42 kOhm), but the hot 1 kOhm pulls the enable too low.
    let hot = enable_divider(resistor(10_000.0), bottom);
    assert_fails(&hot, "PWR-ENABLE-LEVELS", "RAIL_VOLTAGE_MISMATCH");
    // A thermistor that stays high when hot cannot pull a safety input low.
    let weak = enable_divider(resistor(1_000.0), ntc(42_000.0, 45_000.0, 47_000.0));
    assert_fails(&weak, "PWR-MODEL-PHYSICAL", "RAIL_VOLTAGE_MISMATCH");
}

#[test]
fn x6_cold_thermistor_that_starves_an_enable_is_caught() {
    assert_clean(&enable_divider(
        ntc(1_000.0, 1_500.0, 2_000.0),
        resistor(5_100.0),
    ));
    // Fine when hot (1 kOhm), but 42 kOhm when cold.
    let cold = enable_divider(ntc(1_000.0, 10_000.0, 42_000.0), resistor(5_100.0));
    assert_fails(&cold, "PWR-ENABLE-LEVELS", "RAIL_VOLTAGE_MISMATCH");
}

#[test]
fn thermistor_bridge_out_of_an_untrusted_domain_is_a_path() {
    let mut d = pd_node();
    add(
        &mut d,
        "RT9",
        "PORT_SCL_ISO",
        "MCU_SENSOR_PWR_EN",
        ntc(1_000.0, 10_000.0, 42_000.0),
    );
    assert_fails(&d, "SEC-CONTROLLER-ISOLATION", "KILLSWITCH_BACKPOWER_PATH");
}

#[test]
fn window_comparator_trip_point_follows_the_ladder() {
    let network = |r3_ohm: f64| NtcNetworkSpec {
        r_pu_ntc_ohm: 30_100.0,
        r1_ohm: 46_400.0,
        r2_ohm: 38_300.0,
        r3_ohm,
        r_s_ohm: 39_200.0,
        r_hys_ohm: 4_700_000.0,
        r_pu_out_ohm: 10_000.0,
        r_ser_ohm: 56_000.0,
        r_pd_ohm: 120_000.0,
        r_ce_pu_ohm: 22_000.0,
        r_tol_frac: 0.001,
        ntc_r25_ohm: 10_000.0,
        ntc_beta_k: 3_435.0,
        ntc_tol_frac: 0.01,
        comp_vos_max_v: 0.0035,
        comp_ib_max_a: 20e-9,
        comp_ioh_max_a: 1e-6,
        comp_vol_max_v: 0.4,
    };
    let good = solve_corners(&network(16_200.0), 4.35, 6.4).unwrap();
    assert!(good.trip_max_c <= 45.0, "{}", good.trip_max_c);
    assert!(good.trip_min_c > 35.0, "{}", good.trip_min_c);
    assert!(good.hysteresis_min_c >= 0.8, "{}", good.hysteresis_min_c);
    assert!(good.short_ntc_safe);
    let bad = solve_corners(&network(10_000.0), 4.35, 6.4).unwrap();
    assert!(bad.trip_max_c > 50.0, "{}", bad.trip_max_c);
}

// ---- X7: gates carry control ----

#[test]
fn x7_untrusted_gate_that_resets_the_controller_is_caught() {
    let mut d = pd_node();
    add_nmos(&mut d, "Q90", "GND", "MCU_NRST", "PORT_SCL_ISO");
    assert_fails(&d, "SEC-CONTROLLER-ISOLATION", "ROT_BOOTCHAIN_BROKEN");
    // The controller may use the same transistor on its own reset.
    let mut d = pd_node();
    add_nmos(&mut d, "Q90", "GND", "MCU_NRST", "MCU_USB_DATA_EN");
    assert_clean(&d);
}

// ---- X8: high-resistance sensing ----

/// Divide a live rail down to an unused controller input through `top_ohm`.
fn rail_sense(rail: &str, top_ohm: f64) -> LoadedDesign {
    let mut d = pd_node();
    add_signal(&mut d, "20", "PA4", "MCU_SENSE");
    add(&mut d, "R90", rail, "MCU_SENSE", resistor(top_ohm));
    add(&mut d, "R91", "MCU_SENSE", "GND", resistor(top_ohm / 10.0));
    d
}

#[test]
fn x8_high_resistance_rail_sensing_is_allowed() {
    assert_clean(&rail_sense("VBUS_PROT", 100_000.0));
    assert_clean(&rail_sense("V3V3", 100_000.0));
}

#[test]
fn x8_low_resistance_or_reset_pin_sensing_is_not() {
    let sense = |ohm: f64, net: &str| {
        let mut d = pd_node();
        add(&mut d, "R90", "PORT_SCL_ISO", net, resistor(ohm));
        d
    };
    let check = "SEC-CONTROLLER-ISOLATION";
    assert_fails(
        &sense(1_000.0, "MCU_SENSOR_PWR_EN"),
        check,
        "KILLSWITCH_BACKPOWER_PATH",
    );
    assert_fails(&sense(100_000.0, "MCU_NRST"), check, "ROT_BOOTCHAIN_BROKEN");
}

// ---- VBUS capacitor floor ----

#[test]
fn vbus_capacitors_need_35_volts_for_contracts_of_9_volts_and_more() {
    let with = |rated: f64, declared: f64| {
        let mut d = pd_node();
        set_model(
            &mut d,
            "C1",
            DeviceModel::Capacitor {
                c_uf: 10.0,
                v_rated_v: rated,
                esr_mohm: None,
                dielectric: None,
                pin_a: "1".to_string(),
                pin_b: "2".to_string(),
            },
        );
        let sink = d.power_safety.as_mut().unwrap().pd_sink.as_mut().unwrap();
        sink.vbus_cap_rated_min_v = declared;
        d
    };
    assert_clean(&with(35.0, 35.0));
    assert_fails(
        &with(25.0, 35.0),
        "PD-SINK-PROTECTION",
        "PD_SINK_UNPROTECTED",
    );
    // Lowering the declared limit does not lower the floor.
    assert_fails(
        &with(25.0, 25.0),
        "PD-SINK-PROTECTION",
        "PD_SINK_UNPROTECTED",
    );
    assert_fails(
        &with(50.0, 25.0),
        "PD-SINK-PROTECTION",
        "PD_SINK_UNPROTECTED",
    );
}

// ---- Kill-switch leakage ----

#[test]
fn off_state_leakage_is_limited_at_85_degrees() {
    let bleed = |ohm: f64| {
        let mut d = pd_node();
        add(&mut d, "R90", "V3V3", "VSENSOR", resistor(ohm));
        d
    };
    // 3.3 V across 3.3 MOhm adds 1 uA; across 47 kOhm it adds 70 uA to a 25 uA budget.
    assert_clean(&bleed(3_300_000.0));
    assert_fails(&bleed(47_000.0), "KS-LEAKAGE/", "KILLSWITCH_BACKPOWER_PATH");
}
