//! Symbol library generation for components, power rails, and ground ports.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::audit::sexpr::quote;
use crate::contract::denominator::sha256_hex;
use crate::emit::GENERATOR;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;

pub(crate) const GRID: f64 = 1.27;
pub(crate) const PITCH: f64 = 2.0 * GRID;
pub(crate) const PIN_LEN: f64 = 3.0 * GRID;
pub(crate) const STUB: f64 = PITCH;
pub(crate) const LABEL_MM: f64 = 1.0;
pub(crate) const TEXT_MM: f64 = 1.27;
pub(crate) const PWR_TEXT_MM: f64 = 0.90;
/// Parts with more pins get a second pin column on the right.
pub(crate) const SINGLE_COLUMN_MAX: usize = 28;
/// Parts with more pins are split into several units.
pub(crate) const UNIT_MAX_PINS: usize = 160;
/// Horizontal space reserved for an upright power/ground glyph beyond the stub tip.
pub(crate) const GND_REACH_MM: f64 = 2.0 * GRID;
pub(crate) const PWR_BAR_MM: f64 = GRID;

pub(crate) struct Pin<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub direction: &'a str,
    /// `None` for a pin that is deliberately left open.
    pub net: Option<&'a str>,
}

/// Kind of terminal drawn at the end of a pin's wire stub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NetKind {
    Signal,
    Ground,
    Power,
}

pub(crate) fn classify_net(
    net: &str,
    ground_net: Option<&str>,
    power_nets: &BTreeSet<&str>,
) -> NetKind {
    if ground_net == Some(net) {
        NetKind::Ground
    } else if power_nets.contains(net) {
        NetKind::Power
    } else {
        NetKind::Signal
    }
}

pub(crate) fn font(mm: f64) -> String {
    format!("(font (size {mm:.2} {mm:.2}))")
}

/// Library name shared by parts with the same number, pins, and pin names.
pub(crate) fn part_lib_id(inst: &Instance, pins: &[Pin<'_>]) -> String {
    let safe: String = inst
        .mpn
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let drawn: Vec<String> = pins
        .iter()
        .map(|p| format!("{}\t{}", p.id, p.name))
        .collect();
    let digest = sha256_hex(format!("{}\n{}", inst.mpn, drawn.join("\n")).as_bytes());
    format!("{GENERATOR}:{safe}-{}", &digest[..6])
}

/// Library name for a ground or power-rail port symbol.
pub(crate) fn power_lib_id(net: &str) -> String {
    let safe: String = net
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("power:{safe}")
}

fn kicad_pin_type(dir: &str) -> &'static str {
    match dir {
        "input" => "input",
        "output" => "output",
        "bidir" | "bidirectional" => "bidirectional",
        "power_in" => "power_in",
        "power_out" => "power_out",
        "ground" => "power_in",
        "open_drain" | "open_collector" => "open_collector",
        "tristate" => "tri_state",
        _ => "passive",
    }
}

pub(crate) fn bare_lib_name(lib_id: &str) -> &str {
    lib_id.split_once(':').map_or(lib_id, |(_, rest)| rest)
}

/// Write a single unit of a component box symbol.
pub(crate) fn write_box_unit(
    s: &mut String,
    bare: &str,
    unit: usize,
    half_w: f64,
    left: &[&Pin<'_>],
    right: &[&Pin<'_>],
) {
    let rows = left.len().max(1);
    let bottom = -((rows - 1) as f64 * PITCH + PITCH);
    let _ = writeln!(s, "      (symbol {}", quote(&format!("{bare}_{unit}_1")));
    let _ = writeln!(
        s,
        "        (rectangle (start {:.2} {PITCH:.2}) (end {:.2} {bottom:.2}) (stroke (width 0.15) (type default)) (fill (type background)))",
        -half_w, half_w
    );
    for (side, x, angle) in [
        (left, -(half_w + PIN_LEN), 0),
        (right, half_w + PIN_LEN, 180),
    ] {
        for (row, pin) in side.iter().enumerate() {
            let _ = writeln!(
                s,
                "        (pin {} line (at {x:.2} {:.2} {angle}) (length {PIN_LEN:.2}) (name {} (effects {f})) (number {} (effects {f})))",
                kicad_pin_type(pin.direction),
                0.0 - row as f64 * PITCH,
                quote(pin.name),
                quote(pin.id),
                f = font(LABEL_MM)
            );
        }
    }
    let _ = writeln!(s, "      )");
}

/// Write a compact three-bar ground port (height 1.40 mm, clear of adjacent global labels).
pub(crate) fn write_ground_lib_symbol(s: &mut String, lib_id: &str) {
    let bare = bare_lib_name(lib_id);
    let _ = writeln!(
        s,
        "    (symbol {} (power) (pin_names (offset 0)) (exclude_from_sim no) (in_bom no) (on_board no)",
        quote(lib_id)
    );
    let _ = writeln!(
        s,
        "      (property \"Reference\" \"#PWR\" (at 0 -2.40 0) (effects {} (hide yes)))",
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(
        s,
        "      (property \"Value\" {} (at 0 -2.20 0) (effects {} (hide yes)))",
        quote(bare),
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(s, "      (symbol {}", quote(&format!("{bare}_0_1")));
    let _ = writeln!(
        s,
        "        (polyline (pts (xy 0.00 0.00) (xy 0.00 -0.55)) (stroke (width 0.15) (type default)) (fill (type none)))"
    );
    let _ = writeln!(
        s,
        "        (polyline (pts (xy -0.89 -0.55) (xy 0.89 -0.55)) (stroke (width 0.15) (type default)) (fill (type none)))"
    );
    let _ = writeln!(
        s,
        "        (polyline (pts (xy -0.56 -0.98) (xy 0.56 -0.98)) (stroke (width 0.15) (type default)) (fill (type none)))"
    );
    let _ = writeln!(
        s,
        "        (polyline (pts (xy -0.22 -1.40) (xy 0.22 -1.40)) (stroke (width 0.15) (type default)) (fill (type none)))"
    );
    let _ = writeln!(s, "      )");
    let _ = writeln!(s, "      (symbol {}", quote(&format!("{bare}_1_1")));
    let _ = writeln!(
        s,
        "        (pin power_in line (at 0.00 0.00 270) (length 0) (name {} (effects {})) (number \"1\" (effects {})))",
        quote(bare),
        font(PWR_TEXT_MM),
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(s, "      )");
    let _ = writeln!(s, "    )");
}

/// Write a compact T-bar power rail symbol (height 1.52 mm < 2.54 mm row pitch).
pub(crate) fn write_power_lib_symbol(s: &mut String, lib_id: &str, net: &str) {
    let bare = bare_lib_name(lib_id);
    let _ = writeln!(
        s,
        "    (symbol {} (power) (pin_names (offset 0)) (exclude_from_sim no) (in_bom no) (on_board no)",
        quote(lib_id)
    );
    let _ = writeln!(
        s,
        "      (property \"Reference\" \"#PWR\" (at 0 -2.00 0) (effects {} (hide yes)))",
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(
        s,
        "      (property \"Value\" {} (at 0 1.40 0) (effects {}))",
        quote(net),
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(s, "      (symbol {}", quote(&format!("{bare}_0_1")));
    let _ = writeln!(
        s,
        "        (polyline (pts (xy 0.00 0.00) (xy 0.00 0.76)) (stroke (width 0.15) (type default)) (fill (type none)))"
    );
    let _ = writeln!(
        s,
        "        (polyline (pts (xy -0.76 0.76) (xy 0.76 0.76)) (stroke (width 0.25) (type default)) (fill (type none)))"
    );
    let _ = writeln!(s, "      )");
    let _ = writeln!(s, "      (symbol {}", quote(&format!("{bare}_1_1")));
    let _ = writeln!(
        s,
        "        (pin power_in line (at 0.00 0.00 90) (length 0) (name {} (effects {})) (number \"1\" (effects {})))",
        quote(net),
        font(PWR_TEXT_MM),
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(s, "      )");
    let _ = writeln!(s, "    )");
}

/// Emit all component and power/ground symbols referenced by a single page.
pub(crate) fn write_library(
    s: &mut String,
    used_parts: &BTreeSet<&str>,
    used_ground: Option<&str>,
    used_power: &BTreeMap<String, String>,
    all_parts: &BTreeMap<String, Vec<String>>,
) {
    let _ = writeln!(s, "  (lib_symbols");
    for id in used_parts {
        let _ = writeln!(
            s,
            "    (symbol {} (pin_names (offset 0.51)) (exclude_from_sim no) (in_bom yes) (on_board yes)",
            quote(id)
        );
        for (key, y) in [("Reference", 2.0 * PITCH), ("Value", 1.5 * PITCH)] {
            let _ = writeln!(
                s,
                "      (property \"{key}\" \"U\" (at 0 {y:.2} 0) (effects {}))",
                font(TEXT_MM)
            );
        }
        for unit in &all_parts[*id] {
            s.push_str(unit);
        }
        let _ = writeln!(s, "    )");
    }
    if let Some(gnd_id) = used_ground {
        write_ground_lib_symbol(s, gnd_id);
    }
    for (lib_id, net) in used_power {
        write_power_lib_symbol(s, lib_id, net);
    }
    let _ = writeln!(s, "  )");
}

pub(crate) fn pins_of<'a>(design: &'a LoadedDesign, inst: &'a Instance) -> Vec<Pin<'a>> {
    let meta: BTreeMap<&str, (&str, &str)> = design
        .truth_for(inst)
        .map(|t| {
            t.pins
                .iter()
                .map(|p| (p.pin_id.as_str(), (p.name.as_str(), p.direction.as_str())))
                .collect()
        })
        .unwrap_or_default();
    let wired = inst
        .pins
        .iter()
        .map(|(id, net)| (id.as_str(), Some(net.as_str())));
    let open = inst
        .nc_pins
        .iter()
        .filter(|id| !inst.pins.contains_key(*id))
        .map(|id| (id.as_str(), None));
    let mut pins: Vec<Pin<'a>> = wired
        .chain(open)
        .map(|(id, net)| {
            let (name, direction) = meta.get(id).copied().unwrap_or((id, "passive"));
            Pin {
                id,
                name,
                direction,
                net,
            }
        })
        .collect();
    pins.sort_by_cached_key(|p| crate::emit::values::natural_key(p.id));
    pins.dedup_by(|a, b| a.id == b.id);
    pins
}
