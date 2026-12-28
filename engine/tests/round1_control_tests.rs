//! Regression tests for the Round 1 controller, bus, USB, and isolation findings. Each defect
//! stands next to the corrected circuit.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    add, assert_clean, assert_fails, assert_passes, assert_says, capacitor, change_model, edited,
    link, part, pd_node, remove, resistor, wire,
};
use hwc_engine::ir::device_model::DeviceModel;
use hwc_engine::ir::loader::LoadedDesign;

// ---- TV-02: pins and signals match both ways ----

const SYNC: &str = "FW-NETLIST-SYNC";

#[test]
fn tv02_wired_pin_without_a_signal_is_caught() {
    for name in ["sensor_pwr_en", "i2c1_scl", "usb_dp", "swo"] {
        let d = edited(|d| {
            let cc = d.manifest.controller_config.as_mut().unwrap();
            cc.signals.retain(|s| s.signal != name);
        });
        assert_fails(&d, SYNC, "PINMUX_CONFLICT");
    }
}

/// Two enables take their net from the naming rule, `<PREFIX>_<SIGNAL>`.
fn by_name(pins: [&str; 2]) -> LoadedDesign {
    edited(|d| {
        d.manifest.fw_header_prefix = "mcu".to_string();
        let cc = d.manifest.controller_config.as_mut().unwrap();
        for (name, pin) in ["sensor_pwr_en", "usb_data_en"].into_iter().zip(pins) {
            let sig = cc.signals.iter_mut().find(|s| s.signal == name).unwrap();
            sig.net = None;
            sig.pin = pin.to_string();
        }
    })
}

#[test]
fn tv02_swapped_pins_are_caught_by_net_name() {
    assert_clean(&by_name(["PB0", "PA8"]));
    assert_fails(&by_name(["PA8", "PB0"]), SYNC, "PINMUX_CONFLICT");
    // An explicit net must match exactly.
    let d = edited(|d| {
        let cc = d.manifest.controller_config.as_mut().unwrap();
        cc.signals[0].net = Some("MCU_CC_FLT".to_string());
    });
    assert_fails(&d, SYNC, "PINMUX_CONFLICT");
}

// ---- TV-10: I2C timing register ----

#[test]
fn tv10_timing_register_must_hold_sda() {
    let with = |reg: &str, hold: Option<u32>| {
        edited(|d| {
            let bus = &mut d.manifest.i2c_buses[0];
            bus.timingr_hex = Some(reg.to_string());
            bus.sda_hold_ns = hold;
        })
    };
    // 16 MHz: PRESC 1 and SDADEL 2 give 250 ns.
    assert_clean(&with("0x10420F13", None));
    assert_clean(&with("0x10420F13", Some(300)));
    for (reg, hold) in [
        ("0x10400F13", None),      // SDADEL 0
        ("0x00410F13", None),      // 62.5 ns
        ("0x10420F13", Some(600)), // Less than half of the declared hold time.
        ("0x1042ZZZZ", None),
        ("0x110420F13", None),
        ("", None),
    ] {
        assert_fails(
            &with(reg, hold),
            "FW-BUS-ADDRESSES",
            "PRE_SILICON_BOOT_FAIL",
        );
    }
}

// ---- TV-09: USB data path ----

const USB: &str = "NET-USB-CONNECTIVITY";

#[test]
fn tv09_usb_path_through_the_data_switch() {
    assert_passes(&pd_node(), USB);
    let wrong_throw = edited(|d| wire(d, "U4", "9", "V3V3"));
    assert_says(&wrong_throw, USB, "does not reach");
    let swapped = edited(|d| {
        wire(d, "U4", "1", "MCU_USB2_DM");
        wire(d, "U4", "2", "MCU_USB2_DP");
    });
    assert_says(&swapped, USB, "swapped or shorted");
    // The transistor that enables the switch can never turn on.
    let dead = edited(|d| wire(d, "Q3", "1", "GND"));
    assert_says(&dead, USB, "can never turn it on");
    let floating = edited(|d| {
        remove(d, "R12");
        wire(d, "U4", "9", "FLOATING_SELECT");
    });
    assert_says(&floating, USB, "floats");
    let unknown = edited(|d| {
        d.manifest.high_speed_buses[0]
            .nets
            .push("NO_SUCH_NET".to_string());
    });
    assert_says(&unknown, USB, "unknown net");
    let half = edited(|d| {
        d.manifest.high_speed_buses[0]
            .nets
            .retain(|n| n.ends_with("DP"));
    });
    assert_says(&half, USB, "complete differential pair");
}

/// A SuperSpeed link between two headers, with a coupling capacitor in each transmit line.
fn superspeed(uf: f64) -> LoadedDesign {
    edited(|d| {
        for (refdes, domain, side) in [("J90", "usb", "A"), ("J91", "ctl", "B")] {
            let mut j = part(d, "J4").clone();
            j.refdes = refdes.to_string();
            j.domain = domain.to_string();
            for (pin, line) in [("1", "TX_P"), ("2", "TX_N"), ("3", "RX_P"), ("4", "RX_N")] {
                // Receive lines run straight through.
                let net = if line.starts_with("RX") {
                    format!("SS_{line}")
                } else {
                    format!("SS_{side}_{line}")
                };
                j.pins.insert(pin.to_string(), net);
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
        add(d, "C90", "SS_A_TX_P", "SS_B_TX_P", capacitor(uf));
        add(d, "C91", "SS_A_TX_N", "SS_B_TX_N", capacitor(0.1));
        let mut bus = d.manifest.high_speed_buses[0].clone();
        bus.id = "usb3".to_string();
        bus.protocol = "usb3".to_string();
        bus.nets = ["SS_A_TX_P", "SS_A_TX_N", "SS_RX_P", "SS_RX_N"]
            .map(String::from)
            .to_vec();
        d.manifest.high_speed_buses.push(bus);
    })
}

#[test]
fn tv03_superspeed_coupling_capacitors_are_in_range() {
    for uf in [0.075, 0.1, 0.22, 0.265] {
        assert_passes(&superspeed(uf), USB);
    }
    for uf in [0.01, 0.07, 0.27, 1.0] {
        assert_says(&superspeed(uf), USB, "coupling capacitor");
    }
    let mut missing = superspeed(0.1);
    remove(&mut missing, "C90");
    assert_says(&missing, USB, "does not reach");
}

// ---- Challenger 3 and 9: control reaches through isolators and links ----

/// A data switch that can short the controller reset, enabled from `enable`.
fn reset_switch(enable: &str) -> LoadedDesign {
    edited(|d| {
        let mut u = part(d, "U4").clone();
        u.refdes = "U90".to_string();
        u.domain = "ctl".to_string();
        for (pin, net) in [
            ("1", "GND"),
            ("2", "GND"),
            ("6", enable),
            ("7", "MCU_NRST"),
            ("8", "MCU_NRST"),
        ] {
            u.pins.insert(pin.to_string(), net.to_string());
        }
        d.manifest.instances.push(u);
    })
}

#[test]
fn c3_isolator_control_pins_carry_influence() {
    let check = "SEC-CONTROLLER-ISOLATION";
    assert_passes(&reset_switch("MCU_USB_DATA_EN"), check);
    assert_fails(&reset_switch("PORT_SCL_ISO"), check, "ROT_BOOTCHAIN_BROKEN");
}

#[test]
fn c9_control_of_the_controller_supply_through_a_zero_ohm_link() {
    let with = |net: &'static str| {
        edited(|d| {
            wire(d, "U6", "3", "U6_EN");
            add(d, "JP1", net, "U6_EN", link(0.0, true));
        })
    };
    let check = "SEC-CONTROLLER-POWER";
    assert_passes(&with("V3V3"), check);
    assert_fails(&with("PORT_SCL_ISO"), check, "ROT_BOOTCHAIN_BROKEN");
}

// ---- Challenger 5: I2C lines and pull-ups ----

const I2C: &str = "SEC-I2C-CONTENTION";

#[test]
fn c5_clock_and_data_must_not_be_joined() {
    let join = |ohm: f64| {
        edited(|d| {
            add(d, "R90", "MCU_I2C2_SCL", "MCU_I2C2_SDA", resistor(ohm));
        })
    };
    assert_clean(&join(1_000_000.0));
    assert_fails(&join(10.0), I2C, "KILLSWITCH_BUS_HANG");
    let linked = edited(|d| {
        add(d, "JP1", "MCU_I2C2_SCL", "MCU_I2C2_SDA", link(0.0, true));
    });
    assert_fails(&linked, I2C, "KILLSWITCH_BUS_HANG");
}

#[test]
fn c5_pull_ups_are_judged_on_each_side_of_an_isolator() {
    let forbids = |yes: bool, d: &mut LoadedDesign| {
        change_model(d, "U11", |m| {
            if let DeviceModel::Isolator {
                b_side_forbids_pullup,
                ..
            } = m
            {
                *b_side_forbids_pullup = yes;
            }
        });
    };
    let pull = |d: &mut LoadedDesign| {
        add(d, "R90", "VSENSOR", "PORT_SCL_ISO", resistor(4_700.0));
        add(d, "R91", "VSENSOR", "PORT_SDA_ISO", resistor(4_700.0));
    };
    // The part has its own current source on the far side, so any resistor there is a fault.
    assert_passes(&pd_node(), I2C);
    assert_fails(&edited(pull), I2C, "KILLSWITCH_BUS_HANG");
    // An ordinary isolator needs those resistors; the near side does not supply them.
    let needs = edited(|d| {
        forbids(false, d);
        pull(d);
    });
    assert_passes(&needs, I2C);
    assert_fails(&edited(|d| forbids(false, d)), I2C, "KILLSWITCH_BUS_HANG");
    // The far side does not replace a missing near-side pull-up.
    assert_fails(&edited(|d| remove(d, "R36")), I2C, "KILLSWITCH_BUS_HANG");
}
