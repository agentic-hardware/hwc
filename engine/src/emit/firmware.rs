//! Firmware-side outputs: C pin header, Zephyr devicetree overlay, and Renode platform.

use std::fmt::Write as _;

use crate::emit::GENERATOR;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::ControllerConfig;
use crate::verify::domains::exti_line;

/// Upper-case C identifier; every other character becomes `_`.
fn c_ident(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn c_string(raw: &str) -> String {
    format!("\"{}\"", raw.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Text that is safe inside a C comment.
fn comment(raw: &str) -> String {
    raw.replace("*/", "* /").replace(['\n', '\r'], " ")
}

/// Non-negative value scaled to an integer macro.
fn scaled(name: &str, value: f64, factor: f64) -> Result<u32, String> {
    let v = (value * factor).round();
    if (0.0..=f64::from(u32::MAX)).contains(&v) {
        Ok(v as u32)
    } else {
        Err(format!(
            "{name} = {value} does not fit an unsigned 32-bit macro"
        ))
    }
}

/// Unsigned hex literal without a suffix, checked so that it cannot inject other text.
fn hex_literal(name: &str, raw: &str) -> Result<String, String> {
    let digits = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    u32::from_str_radix(digits, 16)
        .map(|v| format!("0x{v:08X}"))
        .map_err(|_| format!("{name} `{raw}` is not a 32-bit hex value"))
}

fn decode_i2c_timing_comment(raw: &str, kernel_mhz: f64) -> Option<String> {
    let digits = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    let value = u32::from_str_radix(digits, 16).ok()?;
    let presc = (value >> 28) & 0xF;
    let scldel = (value >> 20) & 0xF;
    let sdadel = (value >> 16) & 0xF;
    let sclh = (value >> 8) & 0xFF;
    let scll = value & 0xFF;
    let tick_ns = f64::from(presc + 1) * 1000.0 / kernel_mhz;
    let hold_ns = tick_ns * f64::from(sdadel);
    let setup_ns = tick_ns * f64::from(scldel + 1);
    let scl_khz = 1_000_000.0 / (tick_ns * f64::from(sclh + 1 + scll + 1));
    Some(format!(
        "PRESC={presc} SCLDEL={scldel} SDADEL={sdadel} SCLH={sclh} SCLL={scll}; \
         hold={hold_ns:.0} ns, setup={setup_ns:.0} ns, ~{scl_khz:.0} kHz"
    ))
}

fn define_controller(
    s: &mut String,
    p: &str,
    design: &LoadedDesign,
    cc: &ControllerConfig,
) -> Result<(), String> {
    let _ = writeln!(s, "\n/* Controller configuration */");
    let _ = writeln!(s, "#define {p}_MCU_MPN {}", c_string(&cc.mcu_mpn));
    let _ = writeln!(s, "#define {p}_HOST_I2C_BUS {}", c_string(&cc.host_i2c_bus));
    let _ = writeln!(
        s,
        "#define {p}_LOW_POWER_MODE {}",
        c_string(&cc.low_power_mode)
    );
    let _ = writeln!(s, "#define {p}_IWDG_TIMEOUT_MS {}U", cc.iwdg_timeout_ms);
    let _ = writeln!(s, "#define {p}_SIGNAL_COUNT {}U", cc.signals.len());
    let mut signals: Vec<_> = cc.signals.iter().collect();
    signals.sort_by(|a, b| a.signal.cmp(&b.signal));
    let catalog = design.mcu_catalog_for(&cc.mcu_mpn);
    let mut pkg_pins = std::collections::BTreeMap::new();
    if let Some(inst) = design
        .manifest
        .instances
        .iter()
        .find(|i| !i.dnp && i.mpn == cc.mcu_mpn)
        && let Some(truth) = design.truth_for(inst)
    {
        for pin in &truth.pins {
            pkg_pins.insert(pin.name.as_str(), pin.pin_id.as_str());
        }
    }
    let _ = writeln!(
        s,
        "\n/* Signal-to-pin assignments (sorted by signal name) */"
    );
    let (mut mask, mut count) = (0u32, 0u32);
    for sig in signals {
        let mut details = Vec::new();
        if let Some(net) = sig.net.as_deref() {
            details.push(format!("net={}", comment(net)));
        }
        if let Some(pkg) = pkg_pins
            .iter()
            .find(|(name, _)| {
                name.split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|tok| tok == sig.pin)
            })
            .map(|(_, id)| *id)
        {
            details.push(format!("pkg_pin={pkg}"));
        }
        if let Some(af) = sig.af.as_deref() {
            details.push(format!("af={}", comment(af)));
        }
        details.push(
            if sig.active_low {
                "active-low"
            } else {
                "active-high"
            }
            .to_string(),
        );
        details.push(format!("{:.1} V", sig.io_voltage_v));
        if sig.exti {
            let line = catalog
                .and_then(|c| exti_line(&sig.pin, c))
                .and_then(|l| 1u32.checked_shl(u32::from(l)))
                .ok_or_else(|| format!("signal `{}` has no interrupt line", sig.signal))?;
            mask |= line;
            count += 1;
            if let Some(num) = catalog.and_then(|c| exti_line(&sig.pin, c)) {
                details.push(format!("EXTI{num}"));
            }
        }
        let _ = writeln!(s, "/* {} */", details.join(", "));
        let _ = writeln!(
            s,
            "#define {p}_PIN_{} {}",
            c_ident(&sig.signal),
            c_string(&sig.pin)
        );
    }
    let _ = writeln!(s, "\n/* External interrupt summary */");
    let _ = writeln!(s, "#define {p}_EXTI_COUNT {count}U");
    let _ = writeln!(s, "#define {p}_EXTI_MASK 0x{mask:04X}U");
    if design.manifest.i2c_buses.iter().any(|b| {
        b.timingr_hex.is_some()
            || b.kernel_clock_mhz.is_some()
            || b.peripheral_name == cc.host_i2c_bus
    }) {
        let _ = writeln!(s, "\n/* I2C bus timing and host target address */");
    }
    for bus in &design.manifest.i2c_buses {
        let name = c_ident(&bus.peripheral_name);
        if let Some(t) = bus.timingr_hex.as_deref() {
            let t = hex_literal(&format!("{}.timingr_hex", bus.bus_id), t)?;
            if let Some(mhz) = bus.kernel_clock_mhz
                && let Some(decoded) = decode_i2c_timing_comment(&t, mhz)
            {
                let _ = writeln!(s, "/* {}: {decoded} */", comment(&bus.bus_id));
            }
            let _ = writeln!(s, "#define {p}_{name}_TIMINGR {t}U");
        }
        if let Some(mhz) = bus.kernel_clock_mhz {
            let hz = scaled(
                &format!("{}.kernel_clock_mhz", bus.bus_id),
                mhz,
                1_000_000.0,
            )?;
            let _ = writeln!(s, "#define {p}_{name}_KERNEL_HZ {hz}U");
        }
        if bus.peripheral_name == cc.host_i2c_bus
            && let Some(dev) = bus.devices.first()
        {
            let _ = writeln!(s, "/* Host I2C target device: {} */", comment(&dev.name));
            let _ = writeln!(s, "#define {p}_HOST_I2C_ADDR_7BIT 0x{:02X}U", dev.addr_7bit);
        }
    }
    Ok(())
}

pub fn render_c_header(design: &LoadedDesign) -> Result<String, String> {
    let m = &design.manifest;
    let p = c_ident(&m.fw_header_prefix);
    if !p.starts_with(|c: char| c.is_ascii_uppercase()) {
        return Err(format!(
            "fw_header_prefix `{}` is not a C identifier",
            m.fw_header_prefix
        ));
    }
    let guard = format!("HWC_{p}_BOARD_PINS_H_");
    let mut s = String::new();
    let _ = writeln!(
        s,
        "/* Generated by {GENERATOR} emit. Do not edit; change the design instead. */"
    );
    let _ = writeln!(s, "#ifndef {guard}");
    let _ = writeln!(s, "#define {guard}\n");
    let _ = writeln!(s, "/* Design identity and provenance hash */");
    let _ = writeln!(s, "#define {p}_DESIGN_ID {}", c_string(&m.design_id));
    let _ = writeln!(
        s,
        "#define {p}_DESIGN_SHA256 {}",
        c_string(&design.design_sha256)
    );
    if let Some(b) = design
        .power_safety
        .as_ref()
        .and_then(|ps| ps.battery_charger.as_ref())
    {
        let _ = writeln!(s, "\n/* Battery charger and thermal safety limits */");
        for (name, value, factor) in [
            ("CHARGER_VREG_MV", b.charger_vreg_v, 1000.0),
            ("HW_CUTOFF_DECI_C", b.hw_charge_cutoff_max_degc, 10.0),
            ("DPR_THROTTLE_VBAT_MV", b.dpr_throttle_vbat_v, 1000.0),
            ("DPR_MODEM_CAP_MA", b.dpr_modem_burst_cap_a, 1000.0),
        ] {
            let _ = writeln!(s, "#define {p}_{name} {}U", scaled(name, value, factor)?);
        }
    }
    if let Some(cc) = &m.controller_config {
        define_controller(&mut s, &p, design, cc)?;
    }
    let _ = writeln!(s, "\n#endif /* {guard} */");
    Ok(s)
}

/// Port letter and bit of a GPIO name such as `PC13`.
fn port_bit<'a>(pin: &'a str, prefix: &str) -> Option<(char, &'a str)> {
    let rest = pin.strip_prefix(prefix)?;
    let port = rest.chars().next().filter(char::is_ascii_uppercase)?;
    let bit = &rest[1..];
    bit.parse::<u8>().ok()?;
    Some((port.to_ascii_lowercase(), bit))
}

pub fn render_zephyr_overlay(design: &LoadedDesign) -> String {
    let m = &design.manifest;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "/* Generated by {GENERATOR} emit. Do not edit; change the design instead. */"
    );
    let _ = writeln!(s, "/* design_id: {} */", comment(&m.design_id));
    let _ = writeln!(s, "/* design_sha256: {} */\n", design.design_sha256);
    if let Some(cc) = &m.controller_config {
        let label = c_ident(&m.fw_header_prefix).to_ascii_lowercase();
        let prefix = design
            .mcu_catalog_for(&cc.mcu_mpn)
            .map_or("P", |c| c.exti_prefix.as_str());
        let _ = writeln!(s, "/ {{");
        let _ = writeln!(s, "\t{label}_gpios: {label}-gpios {{");
        let _ = writeln!(s, "\t\tcompatible = \"hwc,board-gpios\";");
        for sig in cc.signals.iter().filter(|s| s.af.is_none()) {
            let Some((port, bit)) = port_bit(&sig.pin, prefix) else {
                continue;
            };
            let flag = if sig.active_low {
                "GPIO_ACTIVE_LOW"
            } else {
                "GPIO_ACTIVE_HIGH"
            };
            let name = c_ident(&sig.signal).to_ascii_lowercase().replace('_', "-");
            let _ = writeln!(s, "\t\t{name}-gpios = <&gpio{port} {bit} {flag}>;");
        }
        let _ = writeln!(s, "\t}};");
        let _ = writeln!(s, "}};");
    }
    for bus in &m.i2c_buses {
        let _ = writeln!(
            s,
            "\n&{} {{",
            c_ident(&bus.peripheral_name).to_ascii_lowercase()
        );
        let _ = writeln!(s, "\tstatus = \"okay\";");
        for dev in &bus.devices {
            let _ = writeln!(
                s,
                "\t/* 0x{:02x}: {} ({}) */",
                dev.addr_7bit,
                comment(&dev.name),
                comment(&dev.domain)
            );
        }
        let _ = writeln!(s, "}};");
    }
    s
}

/// Minimal Cortex-M platform. The memory sizes are defaults: the MCU catalog has no memory map.
pub fn render_renode_repl(design: &LoadedDesign) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// Generated by {GENERATOR} emit. Do not edit; change the design instead."
    );
    let _ = writeln!(s, "// design_sha256: {}", design.design_sha256);
    if let Some(cc) = &design.manifest.controller_config {
        let _ = writeln!(s, "// mcu: {}", cc.mcu_mpn.replace(['\n', '\r'], " "));
    }
    s.push_str(
        "// Memory sizes are generic defaults, not taken from the MCU catalog.\n\
         cpu: CPU.CortexM @ sysbus\n\
         \x20   cpuType: \"cortex-m33\"\n\
         \x20   nvic: nvic\n\n\
         nvic: IRQControllers.NVIC @ sysbus 0xE000E000\n\
         \x20   -> cpu@0\n\n\
         flash: Memory.MappedMemory @ sysbus 0x08000000\n\
         \x20   size: 0x00200000\n\n\
         sram: Memory.MappedMemory @ sysbus 0x20000000\n\
         \x20   size: 0x000C0000\n",
    );
    s
}
