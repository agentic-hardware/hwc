//! The 24 planted defects. Each one finds its target by device model, role, or graph position,
//! and returns `false` when the design has nothing it could be planted on.

use std::collections::BTreeSet;

use crate::ir::device_model::{DeviceModel, SpdtPole};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::{HighSpeedBus, SequencingEdge};
use crate::ir::netlist::NetlistGraph;
use crate::ir::truth::ComponentTruth;
use crate::mutate::edit::{
    add_two_pin, controller, controller_supply, cut_rail, find, fork_part, ground, net_at,
    unused_refdes, with_circuit,
};
use crate::verify::isolation::foreign_nodes;

pub struct Defect {
    pub id: &'static str,
    /// Subcode that must be reported.
    pub subcode: &'static str,
    /// Prefix of the denominator ID that must fail, so that a lucky side effect does not count.
    pub check: &'static str,
    pub plant: fn(&mut LoadedDesign) -> bool,
}

macro_rules! defects {
    ($($id:literal, $subcode:literal, $check:literal, $plant:path;)*) => {
        &[$(Defect { id: $id, subcode: $subcode, check: $check, plant: $plant }),*]
    };
}

pub const DEFECTS: &[Defect] = defects! {
    "M01_PLACEHOLDER_MPN", "PINOUT_UNVERIFIED", "NET-PIN-PARITY", placeholder_mpn;
    "M02_UNWIRED_GROUND_PIN", "PINOUT_UNVERIFIED", "NET-PIN-PARITY", unwired_ground_pin;
    "M03_SYNTHETIC_NC_NET", "PINOUT_UNVERIFIED", "NET-NO-DANGLING", synthetic_nc_net;
    "M04_NDA_LOCKED_PART", "SILICON_NDA_LOCKED", "STR-OPENNESS-POLICY", nda_locked_part;
    "M05_UNREVIEWED_ERRATA", "ERRATA_UNMITIGATED", "CAT-ERRATA-AUDIT", unreviewed_errata;
    "M06_VBUS_TVS_5V5", "PD_SINK_UNPROTECTED", "PD-SINK-PROTECTION", weak_vbus_tvs;
    "M07_VBUS_CAP_25V", "PD_SINK_UNPROTECTED", "PD-SINK-PROTECTION", weak_vbus_cap;
    "M08_CHARGER_ENABLE_GROUNDED", "BATT_SAFETY_MISSING", "BATT-SAFETY-BARRIERS", grounded_charge_enable;
    "M09_CHARGER_VREG_HIGH", "BATT_SAFETY_MISSING", "BATT-SAFETY-BARRIERS", high_charge_voltage;
    "M10_NTC_CUTOFF_HIGH", "BATT_SAFETY_MISSING", "BATT-SAFETY-BARRIERS", high_charge_cutoff;
    "M11_UNIPOLAR_ESD_ON_AUDIO", "RAIL_VOLTAGE_MISMATCH", "PWR-VOLTAGE-WINDOW", unipolar_esd;
    "M12_RAIL_SEQ_CYCLE", "RAIL_SEQ_CYCLE", "PWR-SEQUENCING-DAG", sequencing_cycle;
    "M13_UNTRUSTED_CONTROLLER_POWER", "ROT_BOOTCHAIN_BROKEN", "SEC-CONTROLLER-POWER", foreign_controller_power;
    "M14_DUAL_SPI_DRIVER", "ROT_BOOTCHAIN_BROKEN", "SEC-SHARED-FLASH", dual_spi_driver;
    "M15_KILL_SWITCH_BYPASS", "KILLSWITCH_BACKPOWER_PATH", "KS-", kill_switch_bypass;
    "M16_UNTRUSTED_DMA_BUS", "BASEBAND_DMA_EXPOSED", "SEC-DMA-ISOLATION", untrusted_dma_bus;
    "M17_USB_GATE_DEFAULT_CLOSED", "USB_BADUSB_UNPROTECTED", "SEC-USB-DATA-GATE", closed_usb_gate;
    "M18_HOST_BUS_CANNOT_WAKE", "PRE_SILICON_BOOT_FAIL", "FW-LOW-POWER-WAKE", host_bus_without_wake;
    "M19_EXTI_LINE_COLLISION", "PINMUX_CONFLICT", "FW-PINMUX", exti_collision;
    "M20_UNIFORM_BRICK_THERMAL", "THERMAL_SKIN_LIMIT", "THM-MULTILAYER-LIMITS", uniform_brick;
    "M21_X1_SPDT_MULTI_POLE_TIE", "KILLSWITCH_BACKPOWER_PATH", "KS-", spdt_second_pole;
    "M22_X2_ZERO_OHM_ON_ENABLE", "KILLSWITCH_BACKPOWER_PATH", "KS-", zero_ohm_on_enable;
    "M23_X3_REVERSE_DIODE_BYPASS", "ROT_BOOTCHAIN_BROKEN", "SEC-CONTROLLER-ISOLATION", reverse_diode;
    "M24_X4_PUSH_PULL_ON_I2C", "KILLSWITCH_BUS_HANG", "SEC-I2C-CONTENTION", push_pull_on_i2c;
};

fn placeholder_mpn(d: &mut LoadedDesign) -> bool {
    let Some(inst) = d.manifest.instances.iter_mut().find(|i| !i.dnp) else {
        return false;
    };
    inst.mpn = "TBD-PLACEHOLDER".to_string();
    true
}

fn unwired_ground_pin(d: &mut LoadedDesign) -> bool {
    let target = d
        .manifest
        .instances
        .iter()
        .enumerate()
        .find_map(|(i, inst)| {
            let truth = d.truth_for(inst).filter(|_| !inst.dnp)?;
            let pin = truth
                .pins
                .iter()
                .find(|p| p.direction == "ground" && inst.pins.contains_key(&p.pin_id))?;
            Some((i, pin.pin_id.clone()))
        });
    let Some((i, pin)) = target else {
        return false;
    };
    d.manifest.instances[i].pins.remove(&pin).is_some()
}

/// Rename a whole net, so that only its name is wrong.
fn synthetic_nc_net(d: &mut LoadedDesign) -> bool {
    let netlist = NetlistGraph::compile(d);
    let Some(victim) = netlist
        .nets
        .iter()
        .find(|(n, eps)| eps.len() == 2 && !netlist.rail_ids.contains(*n))
        .map(|(n, _)| n.clone())
    else {
        return false;
    };
    for net in d
        .manifest
        .instances
        .iter_mut()
        .flat_map(|i| i.pins.values_mut())
    {
        if *net == victim {
            *net = "NC_UNMODELED".to_string();
        }
    }
    true
}

fn edit_first_truth(d: &mut LoadedDesign, edit: impl FnOnce(&mut ComponentTruth)) -> bool {
    let Some(part) = find(d, |_, _| true) else {
        return false;
    };
    fork_part(d, part, |_, t| edit(t))
}

fn nda_locked_part(d: &mut LoadedDesign) -> bool {
    edit_first_truth(d, |t| {
        t.openness.tier = "O3".to_string();
        t.openness.nda_required = true;
    })
}

fn unreviewed_errata(d: &mut LoadedDesign) -> bool {
    edit_first_truth(d, |t| {
        t.errata_audit_status = Some("unreviewed".to_string())
    })
}

fn weak_vbus_tvs(d: &mut LoadedDesign) -> bool {
    let has_sink = d.power_safety.as_ref().is_some_and(|p| p.pd_sink.is_some());
    let Some(part) = find(d, |i, m| {
        has_sink && i.role == "vbus_tvs" && matches!(m, DeviceModel::Tvs { .. })
    }) else {
        return false;
    };
    fork_part(d, part, |m, _| {
        if let DeviceModel::Tvs { v_rwm_v, .. } = m {
            *v_rwm_v = 5.5;
        }
    })
}

/// 25 V survives a 9 V contract but not a faulty 28 V source, so the 35 V floor must catch it.
fn weak_vbus_cap(d: &mut LoadedDesign) -> bool {
    let has_sink = d.power_safety.as_ref().is_some_and(|p| p.pd_sink.is_some());
    let Some(part) = find(d, |i, m| {
        has_sink && i.role == "vbus_upstream_cap" && matches!(m, DeviceModel::Capacitor { .. })
    }) else {
        return false;
    };
    fork_part(d, part, |m, _| {
        if let DeviceModel::Capacitor { v_rated_v, .. } = m {
            *v_rated_v = 25.0;
        }
    })
}

fn grounded_charge_enable(d: &mut LoadedDesign) -> bool {
    let (Some(part), Some(gnd)) = (
        find(d, |_, m| matches!(m, DeviceModel::Charger { .. })),
        ground(d),
    ) else {
        return false;
    };
    let Some(DeviceModel::Charger { ce_pin, .. }) =
        d.model_for(&d.manifest.instances[part]).cloned()
    else {
        return false;
    };
    d.manifest.instances[part]
        .pins
        .insert(ce_pin, gnd)
        .is_some()
}

fn high_charge_voltage(d: &mut LoadedDesign) -> bool {
    let Some(b) = d
        .power_safety
        .as_mut()
        .and_then(|p| p.battery_charger.as_mut())
    else {
        return false;
    };
    b.charger_vreg_v = b.charger_vreg_ceiling_v + 0.15;
    true
}

/// Lower the bottom reference resistor, in the declaration and in the fitted part alike.
fn high_charge_cutoff(d: &mut LoadedDesign) -> bool {
    let Some(part) = find(d, |i, m| {
        i.prop_str("ntc_param") == Some("r3") && matches!(m, DeviceModel::Resistor { .. })
    }) else {
        return false;
    };
    let Some(b) = d
        .power_safety
        .as_mut()
        .and_then(|p| p.battery_charger.as_mut())
    else {
        return false;
    };
    let ohm = b.ntc_network.r3_ohm * 0.6;
    b.ntc_network.r3_ohm = ohm;
    if let Some(v) = d.manifest.instances[part].props.get_mut("r_ohm") {
        *v = toml::Value::Float(ohm);
    }
    fork_part(d, part, |m, _| {
        if let DeviceModel::Resistor { r_ohm, .. } = m {
            *r_ohm = ohm;
        }
    })
}

fn unipolar_esd(d: &mut LoadedDesign) -> bool {
    let Some(part) = find(d, |_, m| {
        matches!(
            m,
            DeviceModel::Tvs {
                bidirectional: true,
                ..
            }
        )
    }) else {
        return false;
    };
    fork_part(d, part, |m, _| {
        if let DeviceModel::Tvs { bidirectional, .. } = m {
            *bidirectional = false;
        }
    })
}

fn sequencing_cycle(d: &mut LoadedDesign) -> bool {
    let edge = |from: &str, to: &str| SequencingEdge {
        from_rail: from.to_string(),
        to_rail: to.to_string(),
        min_delay_ms: 1.0,
        max_delay_ms: None,
    };
    if let Some(e) = d.manifest.sequencing_edges.first().cloned() {
        d.manifest
            .sequencing_edges
            .push(edge(&e.to_rail, &e.from_rail));
        return true;
    }
    let [a, b, ..] = d.manifest.rails.as_slice() else {
        return false;
    };
    let pair = [edge(&a.id, &b.id), edge(&b.id, &a.id)];
    d.manifest.sequencing_edges.extend(pair);
    true
}

/// Domain that must not control the controller, other than the external power entry.
fn foreign_domain(d: &LoadedDesign) -> Option<String> {
    d.manifest
        .domains
        .iter()
        .find(|t| t.class == "ap_rich_os")
        .or_else(|| {
            d.manifest
                .domains
                .iter()
                .find(|t| t.untrusted && !matches!(t.class.as_str(), "external_io" | "debug"))
        })
        .map(|t| t.id.clone())
}

fn foreign_controller_power(d: &mut LoadedDesign) -> bool {
    let (Some(domain), Some(net)) = (foreign_domain(d), controller_supply(d)) else {
        return false;
    };
    let node = with_circuit(d, |c| {
        d.manifest
            .rails
            .iter()
            .position(|r| c.rail_node(&r.id).is_some() && c.rail_node(&r.id) == c.node(&net))
    });
    let Some(rail) = node else {
        return false;
    };
    d.manifest.rails[rail].source_domain = Some(domain);
    true
}

/// Fit a second copy of the part that drives a shared memory or secure element.
fn dual_spi_driver(d: &mut LoadedDesign) -> bool {
    let mut lines: BTreeSet<&String> = BTreeSet::new();
    for inst in d.manifest.instances.iter().filter(|i| !i.dnp) {
        if let Some(DeviceModel::Ic { spi_pins, .. }) = d.model_for(inst) {
            lines.extend(spi_pins.iter().filter_map(|p| inst.pins.get(p)));
        }
    }
    let Some(part) = find(d, |i, m| match m {
        DeviceModel::Isolator { channels, .. } => channels.iter().any(|c| {
            [&c.a, &c.b]
                .into_iter()
                .any(|p| i.pins.get(p).is_some_and(|n| lines.contains(n)))
        }),
        _ => false,
    }) else {
        return false;
    };
    let mut copy = d.manifest.instances[part].clone();
    copy.refdes = unused_refdes(d);
    d.manifest.instances.push(copy);
    true
}

fn kill_switch_bypass(d: &mut LoadedDesign) -> bool {
    let (Some(live), Some(cut)) = (controller_supply(d), cut_rail(d)) else {
        return false;
    };
    add_two_pin(d, live, cut, |pin_a, pin_b| DeviceModel::Resistor {
        r_ohm: 100.0,
        tol_pct: 1.0,
        pin_a,
        pin_b,
    })
}

fn untrusted_dma_bus(d: &mut LoadedDesign) -> bool {
    let from = d
        .manifest
        .domains
        .iter()
        .find(|t| t.untrusted && t.class == "baseband")
        .or_else(|| {
            d.manifest
                .domains
                .iter()
                .find(|t| t.untrusted && t.class != "debug")
        });
    let to = d.manifest.domains.iter().find(|t| !t.untrusted);
    let (Some(from), Some(to)) = (from, to) else {
        return false;
    };
    let bus = HighSpeedBus {
        id: "planted_dma".to_string(),
        protocol: "pcie".to_string(),
        from_domain: from.id.clone(),
        to_domain: to.id.clone(),
        dma_capable: true,
        target_ohm: None,
        nets: Vec::new(),
    };
    d.manifest.high_speed_buses.push(bus);
    true
}

fn closed_usb_gate(d: &mut LoadedDesign) -> bool {
    let Some(part) = find(d, |i, m| {
        i.role == "usb_data_gate"
            && matches!(
                m,
                DeviceModel::Isolator {
                    en_pin: Some(_),
                    ..
                }
            )
    }) else {
        return false;
    };
    let Some(DeviceModel::Isolator {
        en_pin: Some(en),
        en_active_low,
        vcca_pins,
        ..
    }) = d.model_for(&d.manifest.instances[part]).cloned()
    else {
        return false;
    };
    let on = if en_active_low {
        ground(d)
    } else {
        vcca_pins.iter().find_map(|p| net_at(d, part, p))
    };
    on.is_some_and(|net| d.manifest.instances[part].pins.insert(en, net).is_some())
}

fn host_bus_without_wake(d: &mut LoadedDesign) -> bool {
    let Some(cc) = d.manifest.controller_config.as_ref() else {
        return false;
    };
    let Some(cat) = d.mcu_catalog_for(&cc.mcu_mpn) else {
        return false;
    };
    let other = d
        .manifest
        .i2c_buses
        .iter()
        .map(|b| b.peripheral_name.clone())
        .find(|n| !cat.low_power_wake_i2c.contains(n));
    let (Some(other), Some(cc)) = (other, d.manifest.controller_config.as_mut()) else {
        return false;
    };
    cc.host_i2c_bus = other;
    true
}

/// Move one interrupt signal to another port's pin with the same bit as a second signal.
fn exti_collision(d: &mut LoadedDesign) -> bool {
    let Some(cc) = d.manifest.controller_config.as_ref() else {
        return false;
    };
    let Some(prefix) = d
        .mcu_catalog_for(&cc.mcu_mpn)
        .map(|c| c.exti_prefix.clone())
    else {
        return false;
    };
    let used: BTreeSet<&str> = cc.signals.iter().map(|s| s.pin.as_str()).collect();
    let exti: Vec<usize> = (0..cc.signals.len())
        .filter(|i| cc.signals[*i].exti)
        .collect();
    let [first, .., last] = exti.as_slice() else {
        return false;
    };
    let bit: String = cc.signals[*first]
        .pin
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .collect();
    let free = ('A'..='I')
        .map(|port| format!("{prefix}{port}{bit}"))
        .find(|p| !used.contains(p.as_str()));
    let (Some(free), last) = (free, *last) else {
        return false;
    };
    if let Some(cc) = d.manifest.controller_config.as_mut() {
        cc.signals[last].pin = free;
    }
    true
}

fn uniform_brick(d: &mut LoadedDesign) -> bool {
    let Some(m) = d.mechanics.as_mut() else {
        return false;
    };
    m.thermal_model.kind = "uniform_brick".to_string();
    true
}

/// A second pole shares the first pole's common net and can tie it to a live rail. Tracking
/// poles by common net instead of common pin would merge the two and miss this.
fn spdt_second_pole(d: &mut LoadedDesign) -> bool {
    let Some(live) = controller_supply(d) else {
        return false;
    };
    let Some(part) = kill_switch_pole(d) else {
        return false;
    };
    let Some(DeviceModel::SpdtSwitch { poles }) = d.model_for(&d.manifest.instances[part]) else {
        return false;
    };
    let Some(com_pin) = poles.first().map(|p| p.com_pin.clone()) else {
        return false;
    };
    let Some(com_net) = net_at(d, part, &com_pin) else {
        return false;
    };
    let forked = fork_part(d, part, |m, t| {
        if let DeviceModel::SpdtSwitch { poles } = m {
            poles.push(SpdtPole {
                com_pin: "P2C".to_string(),
                throws: vec!["P2T".to_string()],
            });
        }
        if let Some(com) = t.pins.iter().find(|p| p.pin_id == com_pin).cloned() {
            for id in ["P2C", "P2T"] {
                let mut pin = com.clone();
                pin.pin_id = id.to_string();
                pin.name = id.to_string();
                t.pins.push(pin);
            }
        }
    });
    let pins = &mut d.manifest.instances[part].pins;
    pins.insert("P2C".to_string(), com_net);
    pins.insert("P2T".to_string(), live);
    forked
}

/// Slide switch that operates a kill switch, rather than some other selector.
fn kill_switch_pole(d: &LoadedDesign) -> Option<usize> {
    find(d, |i, m| {
        i.role.starts_with("kill_switch") && matches!(m, DeviceModel::SpdtSwitch { .. })
    })
}

/// Tie the enable of the part that feeds a cut rail straight to that part's own input.
fn zero_ohm_on_enable(d: &mut LoadedDesign) -> bool {
    let cuts: BTreeSet<String> = with_circuit(d, |c| {
        d.manifest
            .kill_switches
            .iter()
            .flat_map(|k| &k.cut_rails)
            .filter_map(|r| c.rail_node(r))
            .map(|n| c.label(n).to_string())
            .collect()
    });
    let nets = d
        .manifest
        .instances
        .iter()
        .filter(|i| !i.dnp)
        .find_map(|i| {
            let (vin, vout, en) = match d.model_for(i)? {
                DeviceModel::Regulator {
                    vin_pins,
                    vout_pins,
                    en_pin: Some(en),
                    en_active_low: false,
                    ..
                }
                | DeviceModel::LoadSwitch {
                    vin_pins,
                    vout_pins,
                    en_pin: en,
                    en_active_low: false,
                    ..
                } => (vin_pins, vout_pins, en),
                _ => return None,
            };
            let feeds_cut = vout
                .iter()
                .any(|p| i.pins.get(p).is_some_and(|n| cuts.contains(n)));
            let vin = vin.iter().find_map(|p| i.pins.get(p))?;
            feeds_cut.then_some((i.pins.get(en)?.clone(), vin.clone()))
        });
    let Some((en, vin)) = nets else {
        return false;
    };
    add_two_pin(d, en, vin, |pin_a, pin_b| DeviceModel::JumperLink {
        r_ohm: 0.0,
        closed: true,
        pin_a,
        pin_b,
    })
}

/// A diode whose cathode is on untrusted silicon can pull the controller's reset pin low.
fn reverse_diode(d: &mut LoadedDesign) -> bool {
    let Some(mcu) = controller(d) else {
        return false;
    };
    let reset = match d.model_for(&d.manifest.instances[mcu]) {
        Some(DeviceModel::Mcu {
            reset_pin: Some(p), ..
        }) => net_at(d, mcu, p),
        _ => None,
    };
    let foreign = with_circuit(d, |c| {
        foreign_nodes(c)
            .into_iter()
            .find(|n| c.rails_at[*n].is_empty())
            .map(|n| c.label(n).to_string())
    });
    let (Some(reset), Some(foreign)) = (reset, foreign) else {
        return false;
    };
    add_two_pin(d, reset, foreign, |anode, cathode| DeviceModel::Diode {
        anode_pins: vec![anode],
        cathode_pins: vec![cathode],
        v_fwd_v: 0.3,
        i_rev_ua_25c: 0.1,
        i_rev_ua_85c: 1.0,
    })
}

fn push_pull_on_i2c(d: &mut LoadedDesign) -> bool {
    let line = d
        .manifest
        .instances
        .iter()
        .filter(|i| !i.dnp)
        .find_map(|i| match d.model_for(i)? {
            DeviceModel::Ic { i2c_pins, .. } => {
                i2c_pins.iter().find_map(|p| i.pins.get(p)).cloned()
            }
            _ => None,
        });
    let (Some(line), Some(supply)) = (line, controller_supply(d)) else {
        return false;
    };
    add_two_pin(d, supply, line, |vcc_pin, out| DeviceModel::LogicGate {
        op: "and".to_string(),
        vcc_pin,
        in_pins: Vec::new(),
        out_pins: vec![out],
        i_off_supported: true,
        i_off_ua_25c: 0.0,
        i_off_ua_85c: 0.0,
    })
}
