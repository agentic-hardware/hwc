//! Human-readable component values, metadata lookups, and natural identifier sorting.

use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;

/// Sort key that orders numeric suffixes naturally (for example, `item2` before `item10`).
pub fn natural_key(s: &str) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let split = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let (text, tail) = rest.split_at(split);
        let end = tail
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(tail.len());
        let (digits, tail) = tail.split_at(end);
        out.push((text.to_string(), digits.parse().unwrap_or(0)));
        rest = tail;
    }
    out
}

fn trim_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn format_ohms(r_ohm: f64) -> String {
    if r_ohm >= 1_000_000.0 {
        format!("{} M\u{03a9}", trim_num(r_ohm / 1_000_000.0, 2))
    } else if r_ohm >= 1_000.0 {
        format!("{} k\u{03a9}", trim_num(r_ohm / 1_000.0, 2))
    } else if r_ohm > 0.0 && r_ohm < 1.0 {
        format!("{} m\u{03a9}", trim_num(r_ohm * 1_000.0, 1))
    } else {
        format!("{} \u{03a9}", trim_num(r_ohm, 2))
    }
}

fn format_cap_uf(c_uf: f64) -> String {
    if c_uf >= 1.0 {
        format!("{} \u{00b5}F", trim_num(c_uf, 2))
    } else if c_uf >= 0.001 {
        format!("{} nF", trim_num(c_uf * 1_000.0, 2))
    } else {
        format!("{} pF", trim_num(c_uf * 1_000_000.0, 1))
    }
}

fn extract_fuse_amp(description: Option<&str>) -> Option<String> {
    let desc = description?;
    for token in desc.split(|c: char| c.is_whitespace() || matches!(c, ',' | '/' | ';')) {
        if let Some(num) = token.strip_suffix('A')
            && !num.is_empty()
            && num.chars().all(|c| c.is_ascii_digit() || c == '.')
            && num.parse::<f64>().is_ok_and(|v| v > 0.0 && v <= 100.0)
        {
            return Some(format!("{num} A"));
        }
    }
    None
}

/// Concise electrical value string derived from the catalog model, falling back to the MPN.
pub fn human_value(design: &LoadedDesign, inst: &Instance) -> String {
    match design.model_for(inst) {
        Some(DeviceModel::Resistor { r_ohm, tol_pct, .. }) => {
            let base = format_ohms(*r_ohm);
            if *tol_pct > 0.0 {
                format!("{base} {}%", trim_num(*tol_pct, 2))
            } else {
                base
            }
        }
        Some(DeviceModel::NtcThermistor {
            r25_ohm, beta_k, ..
        }) => {
            format!(
                "{} NTC (B={}K)",
                format_ohms(*r25_ohm),
                trim_num(*beta_k, 0)
            )
        }
        Some(DeviceModel::Capacitor {
            c_uf,
            v_rated_v,
            dielectric,
            ..
        }) => {
            let mut out = format_cap_uf(*c_uf);
            if *v_rated_v > 0.0 {
                out.push_str(&format!(" {} V", trim_num(*v_rated_v, 0)));
            }
            if let Some(diel) = dielectric.as_deref().filter(|s| !s.is_empty()) {
                out.push(' ');
                out.push_str(diel);
            }
            out
        }
        Some(DeviceModel::Inductor { l_uh, i_sat_a, .. }) => {
            if *i_sat_a > 0.0 {
                format!(
                    "{} \u{00b5}H {} A",
                    trim_num(*l_uh, 2),
                    trim_num(*i_sat_a, 1)
                )
            } else {
                format!("{} \u{00b5}H", trim_num(*l_uh, 2))
            }
        }
        Some(DeviceModel::JumperLink { r_ohm, .. }) => {
            if inst.role.contains("fuse") {
                let desc = design
                    .part_for(inst)
                    .and_then(|p| p.description.as_deref())
                    .or(inst.description.as_deref());
                match extract_fuse_amp(desc) {
                    Some(amp) => format!("{amp} Fuse"),
                    None => "Fuse".to_string(),
                }
            } else if inst.role.contains("shunt") || inst.role.contains("sense") {
                format!("{} m\u{03a9}", trim_num(r_ohm * 1_000.0, 1))
            } else if *r_ohm <= 0.05 {
                "0 \u{03a9} link".to_string()
            } else {
                format_ohms(*r_ohm)
            }
        }
        Some(DeviceModel::Zener { v_zener_v, .. }) => {
            format!("{} V Zener", trim_num(*v_zener_v, 1))
        }
        Some(DeviceModel::Tvs {
            v_rwm_v,
            bidirectional,
            ..
        }) => {
            if *bidirectional {
                format!("{} V TVS bi", trim_num(*v_rwm_v, 1))
            } else {
                format!("{} V TVS", trim_num(*v_rwm_v, 1))
            }
        }
        Some(DeviceModel::Mosfet { polarity, .. }) => {
            format!("{} ({})", inst.mpn, polarity.to_ascii_uppercase())
        }
        _ => inst.mpn.clone(),
    }
}

/// Datasheet URL from the catalog part record, or empty string when absent.
pub fn datasheet_url<'a>(design: &'a LoadedDesign, inst: &Instance) -> &'a str {
    design
        .part_for(inst)
        .and_then(|p| p.assets.as_ref())
        .and_then(|a| a.datasheet_url.as_deref())
        .unwrap_or("")
}

/// Package name from component truth, falling back to the part record.
pub fn package_name<'a>(design: &'a LoadedDesign, inst: &Instance) -> &'a str {
    design
        .truth_for(inst)
        .map(|t| t.package.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            design
                .part_for(inst)
                .and_then(|p| p.package.as_ref())
                .and_then(|pkg| pkg.name.as_deref())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
}

/// Manufacturer name from component truth, falling back to the part record.
pub fn manufacturer_name<'a>(design: &'a LoadedDesign, inst: &Instance) -> &'a str {
    design
        .truth_for(inst)
        .map(|t| t.manufacturer.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            design
                .part_for(inst)
                .and_then(|p| p.manufacturer.as_deref())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
}

/// Lifecycle status from the part record, or empty string when absent.
pub fn lifecycle_status<'a>(design: &'a LoadedDesign, inst: &Instance) -> &'a str {
    design
        .part_for(inst)
        .and_then(|p| p.lifecycle.as_deref())
        .unwrap_or("")
}

/// Convert an identifier such as `usb_ovp_efuse` into `Usb Ovp Efuse` / readable text.
pub fn humanize_slug(raw: &str) -> String {
    raw.split(['_', '-'])
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
