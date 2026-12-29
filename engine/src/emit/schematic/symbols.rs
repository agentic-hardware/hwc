//! Symbol library generation for IEC/IEEE components, semantic pin sides, power rails, and
//! ground ports.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::audit::sexpr::quote;
use crate::contract::denominator::sha256_hex;
use crate::emit::GENERATOR;
use crate::emit::values::natural_key;
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;

pub(crate) const GRID: f64 = 1.27;
pub(crate) const PITCH: f64 = 2.0 * GRID;
pub(crate) const PIN_LEN: f64 = 3.0 * GRID;
pub(crate) const STUB: f64 = PITCH;
pub(crate) const LABEL_MM: f64 = 1.0;
pub(crate) const TEXT_MM: f64 = 1.27;
pub(crate) const PWR_TEXT_MM: f64 = 0.90;
pub(crate) const PASSIVE_HALF_W: f64 = 3.0 * GRID;
pub(crate) const PASSIVE_TIP: f64 = PASSIVE_HALF_W + PIN_LEN;
/// Parts with more pins get a second pin column on the right.
pub(crate) const SINGLE_COLUMN_MAX: usize = 28;
/// Parts with more pins are split into several units.
pub(crate) const UNIT_MAX_PINS: usize = 160;
/// Horizontal space reserved for an upright power/ground glyph beyond the stub tip.
pub(crate) const GND_REACH_MM: f64 = 2.0 * GRID;
pub(crate) const PWR_BAR_MM: f64 = GRID;

#[derive(Clone)]
pub(crate) struct Pin<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub direction: &'a str,
    /// `None` for a pin that is deliberately left open.
    pub net: Option<&'a str>,
}

/// Visual glyph family selected from the catalog `DeviceModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlyphKind {
    Box,
    Resistor,
    Thermistor,
    Capacitor { polarized: bool },
    Inductor,
    FuseLink,
    Diode { zener: bool, bidir: bool },
    Mosfet3,
    Switch,
    Logic { invert: bool },
}

impl GlyphKind {
    pub fn is_two_pin_horizontal(self) -> bool {
        matches!(
            self,
            Self::Resistor
                | Self::Thermistor
                | Self::Capacitor { .. }
                | Self::Inductor
                | Self::FuseLink
                | Self::Diode { .. }
        )
    }

    pub fn hide_pin_names(self) -> bool {
        self.is_two_pin_horizontal() || matches!(self, Self::Mosfet3)
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Resistor => "res",
            Self::Thermistor => "ntc",
            Self::Capacitor { polarized: true } => "capp",
            Self::Capacitor { polarized: false } => "cap",
            Self::Inductor => "ind",
            Self::FuseLink => "link",
            Self::Diode {
                zener: true,
                bidir: _,
            } => "zen",
            Self::Diode {
                zener: false,
                bidir: true,
            } => "tvsb",
            Self::Diode {
                zener: false,
                bidir: false,
            } => "dio",
            Self::Mosfet3 => "fet",
            Self::Switch => "sw",
            Self::Logic { invert: true } => "not",
            Self::Logic { invert: false } => "log",
        }
    }
}

pub(crate) fn glyph_for(model: Option<&DeviceModel>, pin_count: usize) -> GlyphKind {
    match model {
        Some(DeviceModel::Resistor { .. }) if pin_count == 2 => GlyphKind::Resistor,
        Some(DeviceModel::NtcThermistor { .. }) if pin_count == 2 => GlyphKind::Thermistor,
        Some(DeviceModel::Capacitor { c_uf, .. }) if pin_count == 2 => GlyphKind::Capacitor {
            polarized: *c_uf >= 100.0,
        },
        Some(DeviceModel::Inductor { .. }) if pin_count == 2 => GlyphKind::Inductor,
        Some(DeviceModel::JumperLink { .. }) if pin_count == 2 => GlyphKind::FuseLink,
        Some(DeviceModel::Diode { .. }) if pin_count == 2 => GlyphKind::Diode {
            zener: false,
            bidir: false,
        },
        Some(DeviceModel::Zener { .. }) if pin_count == 2 => GlyphKind::Diode {
            zener: true,
            bidir: false,
        },
        Some(DeviceModel::Tvs { bidirectional, .. }) if pin_count == 2 => GlyphKind::Diode {
            zener: false,
            bidir: *bidirectional,
        },
        Some(DeviceModel::Mosfet { .. }) if pin_count == 3 => GlyphKind::Mosfet3,
        Some(DeviceModel::SpdtSwitch { .. } | DeviceModel::MomentarySwitch { .. })
            if pin_count <= 4 =>
        {
            GlyphKind::Switch
        }
        Some(DeviceModel::LogicGate { op, .. }) => GlyphKind::Logic {
            invert: op.eq_ignore_ascii_case("not"),
        },
        _ => GlyphKind::Box,
    }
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

/// Library name shared by parts with the same number, glyph, pin ordering, and pin names.
pub(crate) fn part_lib_id(
    inst: &Instance,
    glyph: GlyphKind,
    left: &[&Pin<'_>],
    right: &[&Pin<'_>],
) -> String {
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
    let drawn: Vec<String> = left
        .iter()
        .map(|p| format!("L\t{}\t{}", p.id, p.name))
        .chain(right.iter().map(|p| format!("R\t{}\t{}", p.id, p.name)))
        .collect();
    let digest =
        sha256_hex(format!("{}\n{}\n{}", inst.mpn, glyph.tag(), drawn.join("\n")).as_bytes());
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

pub(crate) fn bare_lib_name(lib_id: &str) -> &str {
    lib_id.split_once(':').map_or(lib_id, |(_, rest)| rest)
}

fn kicad_pin_type(dir: &str) -> &'static str {
    match dir {
        "input" => "input",
        "output" => "output",
        "bidir" | "bidirectional" => "bidirectional",
        "power_in" | "ground" => "power_in",
        "power_out" => "power_out",
        "open_drain" | "open_collector" => "open_collector",
        "tristate" => "tri_state",
        _ => "passive",
    }
}

/// Split a component's pins into left and right columns using semantic roles when available.
pub(crate) fn split_pins<'a>(
    model: Option<&DeviceModel>,
    chunk: &'a [Pin<'a>],
    flip_two_pin: bool,
) -> (Vec<&'a Pin<'a>>, Vec<&'a Pin<'a>>) {
    let is_connector = matches!(model, Some(DeviceModel::Connector { .. }) | None);
    if is_connector && chunk.len() > SINGLE_COLUMN_MAX {
        let split = chunk.len().div_ceil(2);
        return (
            chunk[..split].iter().collect(),
            chunk[split..].iter().collect(),
        );
    }
    if chunk.len() == 2 {
        let ordered: (Vec<&Pin<'_>>, Vec<&Pin<'_>>) = match model {
            Some(
                DeviceModel::Diode { anode_pins, .. }
                | DeviceModel::Zener { anode_pins, .. }
                | DeviceModel::Tvs { anode_pins, .. },
            ) => {
                let (mut l, mut r) = (Vec::new(), Vec::new());
                for p in chunk {
                    if anode_pins.iter().any(|a| a == p.id) {
                        l.push(p);
                    } else {
                        r.push(p);
                    }
                }
                if l.len() == 1 && r.len() == 1 {
                    (l, r)
                } else {
                    (vec![&chunk[0]], vec![&chunk[1]])
                }
            }
            Some(m) if glyph_for(Some(m), 2).is_two_pin_horizontal() => {
                (vec![&chunk[0]], vec![&chunk[1]])
            }
            _ => (chunk.iter().collect(), Vec::new()),
        };
        return if flip_two_pin && ordered.0.len() == 1 && ordered.1.len() == 1 {
            (ordered.1, ordered.0)
        } else {
            ordered
        };
    }
    if chunk.len() == 1 {
        return (chunk.iter().collect(), Vec::new());
    }
    let (mut left, mut right, mut gnds, mut passives) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for p in chunk {
        if p.direction == "ground" {
            gnds.push(p);
            continue;
        }
        match model {
            Some(DeviceModel::Mosfet {
                gate_pins,
                drain_pins,
                source_pins,
                ..
            }) => {
                if gate_pins.iter().any(|g| g == p.id) {
                    left.push(p);
                } else if drain_pins.iter().any(|d| d == p.id)
                    || source_pins.iter().any(|s| s == p.id)
                {
                    right.push(p);
                } else {
                    passives.push(p);
                }
            }
            Some(DeviceModel::LogicGate {
                in_pins, out_pins, ..
            }) => {
                if in_pins.iter().any(|i| i == p.id) {
                    left.push(p);
                } else if out_pins.iter().any(|o| o == p.id) {
                    right.push(p);
                } else {
                    gnds.push(p);
                }
            }
            Some(DeviceModel::SpdtSwitch { poles }) => {
                if poles.iter().any(|pl| pl.com_pin == p.id) {
                    left.push(p);
                } else if poles.iter().any(|pl| pl.throws.iter().any(|t| t == p.id)) {
                    right.push(p);
                } else {
                    gnds.push(p);
                }
            }
            Some(DeviceModel::MomentarySwitch { pin_a, pin_b }) => {
                if pin_a.iter().any(|a| a == p.id) {
                    left.push(p);
                } else if pin_b.iter().any(|b| b == p.id) {
                    right.push(p);
                } else {
                    gnds.push(p);
                }
            }
            _ => match p.direction {
                "input" | "power_in" => left.push(p),
                "output" | "power_out" | "bidir" | "bidirectional" | "open_drain"
                | "open_collector" | "tristate" => right.push(p),
                _ => passives.push(p),
            },
        }
    }
    for p in passives {
        if left.len() <= right.len() {
            left.push(p);
        } else {
            right.push(p);
        }
    }
    for g in gnds {
        if left.len() <= right.len() {
            left.push(g);
        } else {
            right.push(g);
        }
    }
    if left.is_empty() && right.len() > 1 {
        let mid = right.len().div_ceil(2);
        let moved = right.drain(0..mid).collect();
        left = moved;
    }
    (left, right)
}

fn poly(s: &mut String, pts: &[(f64, f64)], width: f64) {
    let coords: String = pts
        .iter()
        .map(|(x, y)| format!(" (xy {x:.2} {y:.2})"))
        .collect();
    let _ = writeln!(
        s,
        "        (polyline (pts{coords}) (stroke (width {width:.2}) (type default)) (fill (type none)))"
    );
}

fn write_glyph_body(s: &mut String, glyph: GlyphKind, half_w: f64, rows: usize, flip: bool) {
    let bottom = -((rows - 1) as f64 * PITCH + PITCH);
    match glyph {
        GlyphKind::Box | GlyphKind::Logic { .. } => {
            let _ = writeln!(
                s,
                "        (rectangle (start {:.2} {PITCH:.2}) (end {:.2} {bottom:.2}) (stroke (width 0.15) (type default)) (fill (type background)))",
                -half_w, half_w
            );
            if matches!(glyph, GlyphKind::Logic { invert: true }) {
                let _ = writeln!(
                    s,
                    "        (circle (center {:.2} 0.00) (radius 0.65) (stroke (width 0.15) (type default)) (fill (type background)))",
                    half_w + 0.65
                );
            }
        }
        GlyphKind::Resistor => {
            let _ = writeln!(
                s,
                "        (rectangle (start -3.81 1.27) (end 3.81 -1.27) (stroke (width 0.18) (type default)) (fill (type background)))"
            );
        }
        GlyphKind::Thermistor => {
            let _ = writeln!(
                s,
                "        (rectangle (start -3.81 1.27) (end 3.81 -1.27) (stroke (width 0.18) (type default)) (fill (type background)))"
            );
            poly(s, &[(-2.54, -2.03), (2.03, 2.03), (3.30, 2.03)], 0.15);
        }
        GlyphKind::Capacitor { polarized } => {
            poly(s, &[(-3.81, 0.0), (-0.76, 0.0)], 0.16);
            poly(s, &[(0.76, 0.0), (3.81, 0.0)], 0.16);
            poly(s, &[(-0.76, 1.90), (-0.76, -1.90)], 0.25);
            poly(s, &[(0.76, 1.90), (0.76, -1.90)], 0.25);
            if polarized {
                let px = if flip { 2.03 } else { -2.03 };
                poly(s, &[(px - 0.50, 1.10), (px + 0.50, 1.10)], 0.14);
                poly(s, &[(px, 0.60), (px, 1.60)], 0.14);
            }
        }
        GlyphKind::Inductor => {
            for i in 0..3 {
                let x0 = -3.81 + i as f64 * 2.54;
                let xm = x0 + 1.27;
                let x1 = x0 + 2.54;
                let _ = writeln!(
                    s,
                    "        (arc (start {x0:.2} 0.00) (mid {xm:.2} 1.27) (end {x1:.2} 0.00) (stroke (width 0.18) (type default)) (fill (type none)))"
                );
            }
        }
        GlyphKind::FuseLink => {
            let _ = writeln!(
                s,
                "        (rectangle (start -3.81 1.27) (end 3.81 -1.27) (stroke (width 0.18) (type default)) (fill (type background)))"
            );
            poly(s, &[(-3.81, 0.0), (3.81, 0.0)], 0.16);
        }
        GlyphKind::Diode { zener, bidir } => {
            let dir = if flip { -1.0 } else { 1.0 };
            poly(s, &[(-3.81, 0.0), (3.81, 0.0)], 0.15);
            if bidir {
                poly(
                    s,
                    &[(-2.20, 1.27), (-2.20, -1.27), (0.0, 0.0), (-2.20, 1.27)],
                    0.18,
                );
                poly(
                    s,
                    &[(2.20, 1.27), (2.20, -1.27), (0.0, 0.0), (2.20, 1.27)],
                    0.18,
                );
                poly(s, &[(0.0, 1.35), (0.0, -1.35)], 0.22);
            } else {
                let a = -1.27 * dir;
                let k = 1.27 * dir;
                poly(s, &[(a, 1.27), (a, -1.27), (k, 0.0), (a, 1.27)], 0.18);
                if zener {
                    poly(
                        s,
                        &[
                            (k - 0.55 * dir, 1.65),
                            (k, 1.27),
                            (k, -1.27),
                            (k + 0.55 * dir, -1.65),
                        ],
                        0.22,
                    );
                } else {
                    poly(s, &[(k, 1.27), (k, -1.27)], 0.22);
                }
            }
        }
        GlyphKind::Mosfet3 => {
            let _ = writeln!(
                s,
                "        (circle (center 0.00 -1.27) (radius 3.20) (stroke (width 0.15) (type default)) (fill (type background)))"
            );
            poly(s, &[(-3.81, 0.0), (-1.40, 0.0)], 0.16);
            poly(s, &[(-1.40, 0.90), (-1.40, -3.20)], 0.22);
            poly(s, &[(-0.50, 0.90), (-0.50, -3.20)], 0.18);
            poly(s, &[(-0.50, 0.0), (3.81, 0.0)], 0.16);
            poly(s, &[(-0.50, -2.54), (3.81, -2.54)], 0.16);
        }
        GlyphKind::Switch => {
            let _ = writeln!(
                s,
                "        (rectangle (start {:.2} {PITCH:.2}) (end {:.2} {bottom:.2}) (stroke (width 0.15) (type default)) (fill (type background)))",
                -half_w, half_w
            );
            poly(s, &[(-1.90, -1.27), (1.40, 0.25)], 0.18);
            let _ = writeln!(
                s,
                "        (circle (center -2.20 -1.27) (radius 0.38) (stroke (width 0.15) (type default)) (fill (type none)))"
            );
            let _ = writeln!(
                s,
                "        (circle (center 1.90 0.25) (radius 0.38) (stroke (width 0.15) (type default)) (fill (type none)))"
            );
        }
    }
}

/// Geometry and pin lists needed to emit one symbol unit.
pub(crate) struct UnitSpec<'a> {
    pub bare: &'a str,
    pub unit: usize,
    pub glyph: GlyphKind,
    pub half_w: f64,
    pub left: &'a [&'a Pin<'a>],
    pub right: &'a [&'a Pin<'a>],
    pub flip: bool,
}

/// Write a single unit of a component symbol.
pub(crate) fn write_component_unit(s: &mut String, spec: &UnitSpec<'_>) {
    let rows = spec.left.len().max(spec.right.len()).max(1);
    let _ = writeln!(
        s,
        "      (symbol {}",
        quote(&format!("{}_{}_1", spec.bare, spec.unit))
    );
    write_glyph_body(s, spec.glyph, spec.half_w, rows, spec.flip);
    for (side, x, angle) in [
        (spec.left, -(spec.half_w + PIN_LEN), 0),
        (spec.right, spec.half_w + PIN_LEN, 180),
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
    poly(s, &[(0.0, 0.0), (0.0, -0.55)], 0.15);
    poly(s, &[(-0.89, -0.55), (0.89, -0.55)], 0.15);
    poly(s, &[(-0.56, -0.98), (0.56, -0.98)], 0.15);
    poly(s, &[(-0.22, -1.40), (0.22, -1.40)], 0.15);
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
    poly(s, &[(0.0, 0.0), (0.0, 0.76)], 0.15);
    poly(s, &[(-0.76, 0.76), (0.76, 0.76)], 0.25);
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

pub(crate) struct LibEntry {
    pub hide_names: bool,
    pub units: Vec<String>,
}

/// Emit all component and power/ground symbols referenced by a single page.
pub(crate) fn write_library(
    s: &mut String,
    used_parts: &BTreeSet<&str>,
    used_ground: Option<&str>,
    used_power: &BTreeMap<String, String>,
    all_parts: &BTreeMap<String, LibEntry>,
) {
    let _ = writeln!(s, "  (lib_symbols");
    for id in used_parts {
        let entry = &all_parts[*id];
        let hide = if entry.hide_names { " hide" } else { "" };
        let _ = writeln!(
            s,
            "    (symbol {} (pin_names (offset 0.51){hide}) (exclude_from_sim no) (in_bom yes) (on_board yes)",
            quote(id)
        );
        for (key, y) in [("Reference", 2.0 * PITCH), ("Value", 1.5 * PITCH)] {
            let _ = writeln!(
                s,
                "      (property \"{key}\" \"U\" (at 0 {y:.2} 0) (effects {}))",
                font(TEXT_MM)
            );
        }
        for unit in &entry.units {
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
    pins.sort_by_cached_key(|p| natural_key(p.id));
    pins.dedup_by(|a, b| a.id == b.id);
    pins
}
