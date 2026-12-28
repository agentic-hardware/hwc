//! Ties deck parameters to the fitted parts they describe.
//!
//! `* @hwc-bind: <param>=<refdes>.<field>` says that `.param <param>=...` models one catalog
//! value of one part. The fields are `r_ohm`, `c_uf` (the parameter itself is in farads), and
//! `tol_pct`. A parameter may be bound to several parts, and must then match all of them.

use std::collections::BTreeMap;

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;

const BIND_TAG: &str = "@hwc-bind:";
/// Relative difference that rounding in a deck may cause.
const MATCH_TOL: f64 = 1e-4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub param: String,
    pub refdes: String,
    pub field: String,
}

/// The text after the tag, when the line is a binding comment.
fn directive(line: &str) -> Option<&str> {
    line.trim_start()
        .strip_prefix('*')?
        .trim_start()
        .strip_prefix(BIND_TAG)
        .map(str::trim)
}

fn parse(text: &str) -> Result<Binding, String> {
    text.split_once('=')
        .and_then(|(param, target)| {
            let (refdes, field) = target.trim().rsplit_once('.')?;
            Some((param.trim(), refdes, field))
        })
        .filter(|(p, r, f)| {
            [p, r, f]
                .iter()
                .all(|s| !s.is_empty() && !s.contains(char::is_whitespace))
        })
        .map(|(p, r, f)| Binding {
            param: p.to_string(),
            refdes: r.to_string(),
            field: f.to_string(),
        })
        .ok_or_else(|| format!("`{BIND_TAG} {text}` is not `<param>=<refdes>.<field>`"))
}

/// Every binding of a deck, in file order.
pub fn bindings(deck: &str) -> Vec<Result<Binding, String>> {
    deck.lines().filter_map(directive).map(parse).collect()
}

/// Number with an optional SPICE scale suffix. As in SPICE, letter case does not matter, `m` is
/// milli, `meg` is mega, and letters after the suffix are a unit.
pub fn spice_number(text: &str) -> Option<f64> {
    let text = text.trim();
    // Longest prefix that is a number, so that the `e` of an exponent is not taken for a unit.
    let (value, rest) = (1..=text.len())
        .rev()
        .filter(|&i| text.is_char_boundary(i))
        .find_map(|i| {
            let (num, rest) = text.split_at(i);
            let digits = num.ends_with(|c: char| c.is_ascii_digit() || c == '.');
            let value = num.parse::<f64>().ok().filter(|_| digits)?;
            Some((value, rest.to_ascii_lowercase()))
        })?;
    if !rest.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let scale = match rest.as_bytes() {
        [b'm', b'e', b'g', ..] => 1e6,
        [b'm', b'i', b'l', ..] => 25.4e-6,
        [b't', ..] => 1e12,
        [b'g', ..] => 1e9,
        [b'k', ..] => 1e3,
        [b'm', ..] => 1e-3,
        [b'u', ..] => 1e-6,
        [b'n', ..] => 1e-9,
        [b'p', ..] => 1e-12,
        [b'f', ..] => 1e-15,
        _ => 1.0,
    };
    Some(value * scale).filter(|v| v.is_finite())
}

/// `name = value` pairs of one `.param` line.
fn assignments(line: &str) -> Vec<(String, String)> {
    let line = line.split([';', '$']).next().unwrap_or("").trim_start();
    let Some((keyword, rest)) = line.split_once(char::is_whitespace) else {
        return Vec::new();
    };
    if !keyword.eq_ignore_ascii_case(".param") {
        return Vec::new();
    }
    let parts: Vec<&str> = rest.split('=').map(str::trim).collect();
    let mut out = Vec::new();
    for (i, pair) in parts.windows(2).enumerate() {
        let name = pair[0].split_whitespace().last().unwrap_or("");
        let mut value = pair[1];
        if i + 2 < parts.len() {
            // The last word before the next `=` is the next name.
            value = value
                .rsplit_once(char::is_whitespace)
                .map_or("", |(v, _)| v.trim());
        }
        out.push((name.to_ascii_lowercase(), value.to_string()));
    }
    out
}

/// Value of a parameter that the deck defines exactly once.
fn param_value(deck: &str, name: &str) -> Result<f64, String> {
    let wanted = name.to_ascii_lowercase();
    let found: Vec<String> = deck
        .lines()
        .flat_map(assignments)
        .filter(|(n, _)| *n == wanted)
        .map(|(_, v)| v)
        .collect();
    match found.as_slice() {
        [v] => spice_number(v).ok_or_else(|| format!("`.param {name}={v}` is not a plain number")),
        [] => Err(format!("the deck has no `.param {name}=...` line")),
        many => Err(format!("`.param {name}` is defined {} times", many.len())),
    }
}

/// Catalog value of a fitted part, in the unit that the deck uses.
fn fitted_value(design: &LoadedDesign, b: &Binding) -> Result<f64, String> {
    let inst = design
        .manifest
        .instances
        .iter()
        .find(|i| i.refdes == b.refdes && !i.dnp)
        .ok_or_else(|| format!("{} is not fitted", b.refdes))?;
    let value = match (design.model_for(inst), b.field.as_str()) {
        (
            Some(DeviceModel::Resistor { r_ohm, .. } | DeviceModel::JumperLink { r_ohm, .. }),
            "r_ohm",
        ) => Some(*r_ohm),
        (Some(DeviceModel::NtcThermistor { r25_ohm, .. }), "r_ohm") => Some(*r25_ohm),
        (
            Some(
                DeviceModel::Resistor { tol_pct, .. } | DeviceModel::NtcThermistor { tol_pct, .. },
            ),
            "tol_pct",
        ) => Some(*tol_pct),
        (Some(DeviceModel::Capacitor { c_uf, .. }), "c_uf") => Some(c_uf * 1e-6),
        _ => None,
    };
    value.ok_or_else(|| format!("{} has no catalog value `{}`", b.refdes, b.field))
}

/// Every binding of `deck` that does not match the design. A deck without bindings needs none.
pub fn problems(deck: &str, design: Option<&LoadedDesign>) -> Vec<String> {
    let mut out = Vec::new();
    for binding in bindings(deck) {
        let checked = binding.and_then(|b| {
            let design =
                design.ok_or_else(|| format!("no design to check `{}` against", b.param))?;
            let (modelled, fitted) = (param_value(deck, &b.param)?, fitted_value(design, &b)?);
            let scale = modelled.abs().max(fitted.abs());
            if (modelled - fitted).abs() <= MATCH_TOL * scale {
                Ok(())
            } else {
                Err(format!(
                    "the deck uses {}={modelled:.6e} but {}.{} is {fitted:.6e}",
                    b.param, b.refdes, b.field
                ))
            }
        });
        out.extend(checked.err());
    }
    out
}

/// Check the decks that were loaded with a design.
pub fn check(design: &LoadedDesign) -> Vec<Diagnostic> {
    design
        .spice_decks
        .iter()
        .flat_map(|(name, deck)| {
            problems(deck, Some(design))
                .into_iter()
                .map(move |p| Diagnostic::error("DTS_NETLIST_DRIFT", format!("spice/{name}: {p}")))
        })
        .collect()
}

/// The deck with every bound reference designator renamed.
pub fn rename(deck: &str, names: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(deck.len());
    for line in deck.split_inclusive('\n') {
        let renamed = directive(line)
            .and_then(|d| parse(d).ok())
            .and_then(|b| Some((names.get(&b.refdes)?, b)));
        match renamed {
            Some((new, b)) => {
                out.push_str(&format!("* {BIND_TAG} {}={new}.{}", b.param, b.field));
                out.push_str(&line[line.trim_end_matches(['\n', '\r']).len()..]);
            }
            None => out.push_str(line),
        }
    }
    out
}
