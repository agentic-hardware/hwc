//! Controller pinmux, low-power wake, boot order, and I2C address checks, driven entirely by
//! the controller catalog.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Value, json};

use crate::contract::diagnostic::{Diagnostic, Location};
use crate::ir::device_model::{DeviceModel, McuCatalog};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::{ControllerConfig, ControllerSignalSpec, I2cBusSpec, VerificationMode};
use crate::ir::netlist::NetlistGraph;
use crate::ir::truth::{ComponentTruth, PinTruth};
use crate::verify::CheckTracker;
use crate::verify::circuit::Circuit;

const SDA_HOLD_MIN_NS: u32 = 100;
/// Share of the declared SDA hold time that the timing register must provide.
const SDA_HOLD_SHARE: f64 = 0.5;

#[derive(Debug, Clone, Serialize)]
pub struct PinmuxSummary {
    pub mcu: String,
    pub total_signals: usize,
    pub exti_count: usize,
    pub exti_lines: Vec<u8>,
    pub host_i2c_bus: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

fn pinmux(msg: String) -> Diagnostic {
    Diagnostic::error("PINMUX_CONFLICT", msg)
}

fn boot(msg: String) -> Diagnostic {
    Diagnostic::error("PRE_SILICON_BOOT_FAIL", msg)
}

pub fn verify(design: &LoadedDesign, ckt: Option<&Circuit<'_>>, tr: &mut CheckTracker) -> Value {
    check_i2c_buses(design, tr);
    let Some(cc) = &design.manifest.controller_config else {
        let mcu_fitted = design
            .manifest
            .instances
            .iter()
            .any(|i| !i.dnp && matches!(design.model_for(i), Some(DeviceModel::Mcu { .. })));
        if design.manifest.mode == VerificationMode::FullNetlist && mcu_fitted {
            tr.mark_unknown(
                "FW-PINMUX",
                pinmux("a controller is fitted but [controller_config] is missing".to_string()),
            );
        }
        return Value::Null;
    };
    if cc.signals.is_empty() {
        tr.mark_unknown(
            "FW-PINMUX",
            pinmux("[controller_config] declares no signals".to_string()),
        );
        return json!({ "mcu": cc.mcu_mpn, "signals_checked": 0 });
    }
    let Some(cat) = design.mcu_catalog_for(&cc.mcu_mpn) else {
        tr.mark_unknown(
            "FW-PINMUX",
            pinmux(format!("no controller catalog entry for `{}`", cc.mcu_mpn)),
        );
        return json!({ "mcu": cc.mcu_mpn, "signals_checked": 0 });
    };
    let (errs, lines) = check_pins(cc, cat);
    tr.section("FW-PINMUX", errs);
    tr.section("FW-IO-BANK-VOLTAGE", check_banks(cc, cat));
    tr.section("FW-LOW-POWER-WAKE", check_wake(design, cc, cat));
    tr.section("FW-BOOT-ORDER", check_boot(cc, cat));
    if let Some(ckt) = ckt {
        tr.section("FW-NETLIST-SYNC", check_netlist(ckt, cc));
    }
    json!({
        "mcu": cc.mcu_mpn,
        "signals_checked": cc.signals.len(),
        "exti_lines_used": lines,
        "host_i2c_bus": cc.host_i2c_bus,
    })
}

fn check_i2c_buses(design: &LoadedDesign, tr: &mut CheckTracker) {
    let m = &design.manifest;
    if m.i2c_buses.is_empty() {
        if m.controller_config.is_some() {
            tr.mark_unknown(
                "FW-BUS-ADDRESSES",
                Diagnostic::error(
                    "BUS_ADDR_COLLISION",
                    "a controller is configured but no i2c_buses are declared",
                ),
            );
        }
        return;
    }
    let mut errs = Vec::new();
    for bus in &m.i2c_buses {
        let mut seen: BTreeMap<u8, &str> = BTreeMap::new();
        for dev in &bus.devices {
            let addr = dev.addr_7bit;
            if !(0x08..=0x77).contains(&addr) {
                errs.push(Diagnostic::error(
                    "BUS_ADDR_COLLISION",
                    format!(
                        "I2C bus `{}`: `{}` uses reserved or invalid address 0x{addr:02x}",
                        bus.bus_id, dev.name
                    ),
                ));
            }
            if let Some(prev) = seen.insert(addr, &dev.name) {
                errs.push(Diagnostic::error(
                    "BUS_ADDR_COLLISION",
                    format!(
                        "I2C bus `{}`: `{prev}` and `{}` both use address 0x{addr:02x}",
                        bus.bus_id, dev.name
                    ),
                ));
            }
        }
        if let Some(ns) = bus.sda_hold_ns
            && ns < SDA_HOLD_MIN_NS
        {
            errs.push(
                boot(format!(
                    "I2C bus `{}` holds SDA for {ns} ns; {SDA_HOLD_MIN_NS} ns is the minimum",
                    bus.bus_id
                ))
                .with_measured(f64::from(ns), f64::from(SDA_HOLD_MIN_NS)),
            );
        }
        errs.extend(check_timing_register(bus));
    }
    tr.section("FW-BUS-ADDRESSES", errs);
}

/// SDA hold time in nanoseconds that a timing register value gives: `(PRESC + 1) * SDADEL` kernel
/// clock periods.
fn register_hold_ns(value: u32, kernel_clock_mhz: f64) -> f64 {
    let (presc, sdadel) = ((value >> 28) & 0xF, (value >> 16) & 0xF);
    f64::from((presc + 1) * sdadel) * 1000.0 / kernel_clock_mhz
}

/// The register value that firmware will load must itself give the hold time the bus needs.
fn check_timing_register(bus: &I2cBusSpec) -> Option<Diagnostic> {
    let raw = bus.timingr_hex.as_deref()?;
    let fail = |msg: String| boot(format!("I2C bus `{}` timing register: {msg}", bus.bus_id));
    let text = raw.trim();
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    let Ok(value) = u32::from_str_radix(digits, 16) else {
        return Some(fail(format!("`{raw}` is not a 32-bit hex value")));
    };
    let Some(clock_mhz) = bus.kernel_clock_mhz else {
        return Some(fail(
            "kernel_clock_mhz is not declared, so the hold time is unknown".to_string(),
        ));
    };
    if !(clock_mhz > 0.0 && clock_mhz.is_finite()) {
        return Some(fail(format!("kernel clock {clock_mhz} MHz is not valid")));
    }
    let hold = register_hold_ns(value, clock_mhz);
    let declared = bus
        .sda_hold_ns
        .map_or(0.0, |ns| f64::from(ns) * SDA_HOLD_SHARE);
    let need = f64::from(SDA_HOLD_MIN_NS).max(declared);
    // A zero SDADEL field gives zero hold time, which is always below the minimum.
    (hold < need).then(|| {
        fail(format!(
            "`{raw}` holds SDA for {hold:.0} ns; this bus needs {need:.0} ns"
        ))
        .with_measured(hold, need)
    })
}

/// Interrupt line number of a pin such as `<prefix><port><number>`.
pub fn exti_line(pin: &str, cat: &McuCatalog) -> Option<u8> {
    let rest = pin.strip_prefix(cat.exti_prefix.as_str())?;
    let mut chars = rest.chars();
    chars.next().filter(char::is_ascii_uppercase)?;
    let line: u8 = chars.as_str().parse().ok()?;
    (line <= cat.exti_max_line).then_some(line)
}

fn check_pins(cc: &ControllerConfig, cat: &McuCatalog) -> (Vec<Diagnostic>, Vec<u8>) {
    let mut errs = Vec::new();
    let mut pins: BTreeMap<&str, &str> = BTreeMap::new();
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    let mut lines: BTreeMap<u8, &str> = BTreeMap::new();
    for s in &cc.signals {
        if names.insert(&s.signal, &s.pin).is_some() {
            errs.push(pinmux(format!("signal `{}` is declared twice", s.signal)));
        }
        if let Some(prev) = pins.insert(&s.pin, &s.signal) {
            errs.push(pinmux(format!(
                "pin `{}` is assigned to both `{prev}` and `{}`",
                s.pin, s.signal
            )));
        }
        if s.exti {
            match exti_line(&s.pin, cat) {
                None => errs.push(pinmux(format!(
                    "signal `{}` needs an interrupt but pin `{}` has no interrupt line",
                    s.signal, s.pin
                ))),
                Some(line) => {
                    if let Some(prev) = lines.insert(line, &s.signal) {
                        errs.push(pinmux(format!(
                            "interrupt line {line} is shared by `{prev}` and `{}`",
                            s.signal
                        )));
                    }
                }
            }
        }
        if s.is_tamper && !cat.tamper_pins.contains(&s.pin) {
            errs.push(pinmux(format!(
                "tamper signal `{}` is on `{}`; allowed pins are {:?}",
                s.signal, s.pin, cat.tamper_pins
            )));
        }
        match &s.af {
            Some(af) if cat.valid_afs.get(af) != Some(&s.pin) => errs.push(pinmux(format!(
                "signal `{}`: function `{af}` is not available on pin `{}`",
                s.signal, s.pin
            ))),
            None if cat.af_required_signals.contains(&s.signal) => errs.push(pinmux(format!(
                "signal `{}` ({}) needs an alternate function",
                s.signal, s.pin
            ))),
            _ => {}
        }
        if s.active_low && cat.inverting_driver_signals.contains(&s.signal) {
            errs.push(pinmux(format!(
                "signal `{}` drives an inverting transistor, so it must be active_low = false",
                s.signal
            )));
        }
    }
    (errs, lines.into_keys().collect())
}

fn check_banks(cc: &ControllerConfig, cat: &McuCatalog) -> Vec<Diagnostic> {
    cc.signals
        .iter()
        .filter(|s| (s.io_voltage_v - cat.io_bank_nominal_v).abs() > cat.io_bank_tol_v + 1e-9)
        .map(|s| {
            Diagnostic::error(
                "IO_BANK_VOLTAGE_CONFLICT",
                format!(
                    "signal `{}` ({}) is {:.2} V but its bank runs at {:.2} V",
                    s.signal, s.pin, s.io_voltage_v, cat.io_bank_nominal_v
                ),
            )
            .with_measured(s.io_voltage_v, cat.io_bank_nominal_v)
        })
        .collect()
}

fn check_wake(design: &LoadedDesign, cc: &ControllerConfig, cat: &McuCatalog) -> Vec<Diagnostic> {
    let can_wake = |bus: &str| {
        cat.low_power_wake_i2c
            .iter()
            .any(|b| b.eq_ignore_ascii_case(bus))
    };
    let mut errs = Vec::new();
    let sleeps = !matches!(
        cc.low_power_mode.to_ascii_lowercase().as_str(),
        "" | "none" | "run"
    );
    if sleeps && !can_wake(&cc.host_i2c_bus) {
        errs.push(boot(format!(
            "host bus `{}` cannot wake the controller from {}; use one of {:?}",
            cc.host_i2c_bus, cc.low_power_mode, cat.low_power_wake_i2c
        )));
    }
    for bus in design.manifest.i2c_buses.iter().filter(|b| b.wake_required) {
        if !can_wake(&bus.peripheral_name) {
            errs.push(boot(format!(
                "I2C bus `{}` must wake the controller but `{}` cannot",
                bus.bus_id, bus.peripheral_name
            )));
        }
    }
    let wake_pins: Vec<&String> = cat.wake_i2c_pins.values().flatten().collect();
    for s in cc.signals.iter().filter(|s| s.requires_lp_wake) {
        let is_i2c = s.signal.to_ascii_lowercase().starts_with("i2c");
        let ok = if is_i2c {
            wake_pins.contains(&&s.pin)
        } else {
            s.exti
        };
        if !ok {
            errs.push(boot(format!(
                "signal `{}` on `{}` cannot wake the controller from {}",
                s.signal, s.pin, cc.low_power_mode
            )));
        }
    }
    errs
}

fn check_boot(cc: &ControllerConfig, cat: &McuCatalog) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    if cc.iwdg_timeout_ms == 0 || cc.iwdg_timeout_ms > cat.max_iwdg_ms {
        errs.push(
            boot(format!(
                "watchdog timeout {} ms must be 1..={} ms",
                cc.iwdg_timeout_ms, cat.max_iwdg_ms
            ))
            .with_measured(f64::from(cc.iwdg_timeout_ms), f64::from(cat.max_iwdg_ms)),
        );
    }
    // Each required step must appear after the previous one.
    let mut steps = cc.boot_release_sequence.iter();
    if !cc
        .required_boot_order
        .iter()
        .all(|want| steps.any(|s| s == want))
    {
        errs.push(boot(format!(
            "boot release sequence {:?} does not follow the required order {:?}",
            cc.boot_release_sequence, cc.required_boot_order
        )));
    }
    errs
}

/// Catalog pin for a port name such as `PC13`, whose truth name may carry a suffix.
pub fn truth_pin<'a>(truth: &'a ComponentTruth, port: &str) -> Option<&'a PinTruth> {
    truth.pins.iter().find(|p| {
        p.name
            .strip_prefix(port)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
    })
}

fn check_netlist(ckt: &Circuit<'_>, cc: &ControllerConfig) -> Vec<Diagnostic> {
    let mcus: Vec<usize> = (0..ckt.parts.len())
        .filter(|&i| matches!(ckt.parts[i].model, Some(DeviceModel::Mcu { .. })))
        .collect();
    let Some(&mcu) = mcus.iter().find(|&&i| ckt.parts[i].inst.mpn == cc.mcu_mpn) else {
        let fitted: Vec<&str> = mcus
            .iter()
            .map(|&i| ckt.parts[i].inst.mpn.as_str())
            .collect();
        return vec![pinmux(format!(
            "controller_config names `{}` but the fitted controller is {fitted:?}",
            cc.mcu_mpn
        ))];
    };
    let mut errs: Vec<Diagnostic> = cc
        .signals
        .iter()
        .filter_map(|s| check_signal(ckt, mcu, s))
        .collect();
    errs.extend(check_undeclared_pins(ckt, mcu, cc));
    errs
}

/// Every wired function pin of the controller must be declared, or firmware would never learn
/// that the net exists. Supply, reset, debug, crystal, and boot-strap pins have fixed functions.
fn check_undeclared_pins(ckt: &Circuit<'_>, mcu: usize, cc: &ControllerConfig) -> Vec<Diagnostic> {
    let part = ckt.parts[mcu];
    let (
        Some(truth),
        Some(DeviceModel::Mcu {
            vdd_pins,
            vcap_pins,
            reset_pin,
            swd_pins,
            ..
        }),
    ) = (part.truth, part.model)
    else {
        return Vec::new(); // Pin parity and model coverage already report these.
    };
    let declared: BTreeSet<&str> = cc
        .signals
        .iter()
        .filter_map(|s| truth_pin(truth, &s.pin))
        .map(|p| p.pin_id.as_str())
        .collect();
    let fixed: BTreeSet<&str> = vdd_pins
        .iter()
        .chain(vcap_pins)
        .chain(reset_pin)
        .chain(swd_pins)
        .map(String::as_str)
        .collect();
    truth
        .pins
        .iter()
        .filter(|p| {
            let name = p.name.to_ascii_uppercase();
            matches!(
                p.direction.as_str(),
                "bidir" | "input" | "output" | "open_drain"
            ) && !name.contains("OSC")
                && !name.contains("BOOT")
        })
        .filter(|p| !fixed.contains(p.pin_id.as_str()) && !declared.contains(p.pin_id.as_str()))
        .filter_map(|p| Some((p, part.inst.pins.get(&p.pin_id)?)))
        .map(|(p, net)| {
            pinmux(format!(
                "{}.{} ({}) is wired to `{net}` but controller_config declares no signal for it",
                ckt.refdes(mcu),
                p.pin_id,
                p.name
            ))
            .with_location(Location {
                refdes: Some(ckt.refdes(mcu).to_string()),
                net: Some(net.clone()),
                ..Default::default()
            })
        })
        .collect()
}

/// Whether `net` is the net that a signal names: its explicit `net`, or else `<PREFIX>_<SIGNAL>`
/// or `<SIGNAL>`. Letter case and punctuation do not matter; polarity suffixes do.
fn net_matches(net: &str, s: &ControllerSignalSpec, prefix: &str) -> bool {
    if let Some(want) = &s.net {
        return net == want;
    }
    let normal = |t: &str| -> String {
        t.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect()
    };
    let (net, signal) = (normal(net), normal(&s.signal));
    net == signal || net == format!("{}_{signal}", normal(prefix))
}

fn check_signal(ckt: &Circuit<'_>, mcu: usize, s: &ControllerSignalSpec) -> Option<Diagnostic> {
    let who = format!("signal `{}` ({})", s.signal, s.pin);
    let here = |net: Option<String>| Location {
        refdes: Some(ckt.refdes(mcu).to_string()),
        net,
        ..Default::default()
    };
    let drift = |msg: String| Some(Diagnostic::error("DTS_NETLIST_DRIFT", msg));
    let Some(pin) = ckt.parts[mcu].truth.and_then(|t| truth_pin(t, &s.pin)) else {
        return Some(pinmux(format!(
            "{who} uses a pin this package does not have"
        )));
    };
    let Some(node) = ckt.pin_node(mcu, &pin.pin_id) else {
        return drift(format!("{who} is not wired in the netlist"));
    };
    let label = ckt.label(node).to_string();
    if ckt.is_gnd(node) || !ckt.rails_at[node].is_empty() {
        return Some(
            pinmux(format!("{who} is shorted to `{label}`")).with_location(here(Some(label))),
        );
    }
    // Compare the net on the pin itself: a merged node label could hide a swapped wire.
    let wired = &ckt.parts[mcu].inst.pins[&pin.pin_id];
    let prefix = &ckt.design.manifest.fw_header_prefix;
    if !net_matches(wired, s, prefix) {
        let want = s
            .net
            .clone()
            .unwrap_or_else(|| format!("{prefix}_{}", s.signal).to_ascii_uppercase());
        return Some(
            pinmux(format!(
                "{who} is wired to `{wired}`, not to its declared net `{want}`"
            ))
            .with_location(here(Some(wired.clone()))),
        );
    }
    if let Some(role) = &s.expected_net_role
        && !ckt.eps[node]
            .iter()
            .any(|e| &ckt.parts[e.part].inst.role == role)
    {
        return drift(format!("{who} on `{label}` does not reach a `{role}` part"));
    }
    None
}

/// Check the declared pinmux and summarise it.
pub fn solve_pinmux(design: &LoadedDesign) -> Result<PinmuxSummary, String> {
    let Some(cc) = &design.manifest.controller_config else {
        return Err("design has no [controller_config] section".to_string());
    };
    let netlist = NetlistGraph::compile(design);
    let full = design.manifest.mode == VerificationMode::FullNetlist;
    let circuit = full.then(|| Circuit::build(design, &netlist));
    let mut tr = CheckTracker::default();
    verify(design, circuit.as_ref(), &mut tr);
    let mut exti_lines: Vec<u8> = design
        .mcu_catalog_for(&cc.mcu_mpn)
        .map(|cat| {
            cc.signals
                .iter()
                .filter(|s| s.exti)
                .filter_map(|s| exti_line(&s.pin, cat))
                .collect()
        })
        .unwrap_or_default();
    exti_lines.sort_unstable();
    Ok(PinmuxSummary {
        mcu: cc.mcu_mpn.clone(),
        total_signals: cc.signals.len(),
        exti_count: exti_lines.len(),
        exti_lines,
        host_i2c_bus: cc.host_i2c_bus.clone(),
        ok: tr.errors.is_empty(),
        problems: tr.errors.into_iter().map(|d| d.message).collect(),
    })
}
