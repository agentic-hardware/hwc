//! Legibility audit of a `.kicad_sch` page: everything sits inside the A3 frame and no two
//! symbols or sheets overlap.

use std::collections::BTreeMap;

use serde_json::json;

use crate::audit::geometry::{Bounds, Point};
use crate::audit::sexpr::{Sexp, parse_sexp};
use crate::audit::{AUDIT_TOOL, finding};
use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location, VerifierReport};

/// Drawable area of a landscape A3 page (420 x 297 mm) with a 12 mm margin.
pub const A3_FRAME: Bounds = Bounds {
    x0: 12.0,
    y0: 12.0,
    x1: 408.0,
    y1: 285.0,
};
const DEFAULT_TEXT_MM: f64 = 1.27;
/// Deepest `(extends ...)` chain followed in the symbol library.
const MAX_EXTENDS: usize = 8;

/// Estimated width of a global label, including its outline.
pub fn label_width_mm(text: &str, size_mm: f64) -> f64 {
    text.chars().count() as f64 * size_mm + 2.0 * size_mm
}

struct Placed {
    name: String,
    body: Bounds,
    is_sheet: bool,
}

/// Symbol pose: position, rotation in quarter turns, and mirroring.
struct Pose {
    at: Point,
    turns: u32,
    mirror_x: bool,
    mirror_y: bool,
}

impl Pose {
    /// Library coordinates point up; page coordinates point down.
    fn apply(&self, (x, y): Point) -> Point {
        let (mut px, mut py) = match self.turns {
            1 => (-y, x),
            2 => (-x, -y),
            3 => (y, -x),
            _ => (x, y),
        };
        if self.mirror_x {
            py = -py;
        }
        if self.mirror_y {
            px = -px;
        }
        (self.at.0 + px, self.at.1 - py)
    }
}

fn need<T>(v: Option<T>, what: &str) -> Result<T, String> {
    v.ok_or_else(|| format!("malformed schematic: {what}"))
}

/// Body and pin points of one unit, in library coordinates.
struct UnitShape {
    body: Vec<Point>,
    pins: Vec<(String, Point)>,
}

fn collect_shape(node: &Sexp, out: &mut UnitShape) -> Result<(), String> {
    for item in node.as_list().unwrap_or(&[]).iter().skip(1) {
        match item.head() {
            Some("rectangle" | "arc") => {
                for key in ["start", "mid", "end"] {
                    out.body.extend(item.child_xy(key));
                }
            }
            Some("polyline" | "bezier") => {
                if let Some(pts) = item.child("pts") {
                    out.body
                        .extend(pts.children("xy").filter_map(|p| p.num(1).zip(p.num(2))));
                }
            }
            Some("circle") => {
                if let (Some((x, y)), Some(r)) = (item.child_xy("center"), item.child_num("radius"))
                {
                    out.body.extend([(x - r, y - r), (x + r, y + r)]);
                }
            }
            Some("pin") => {
                let number = item
                    .child_atom("number")
                    .ok_or("malformed schematic: a library pin has no number")?;
                let at = need(item.child_xy("at"), "a library pin has no position")?;
                out.pins.push((number.to_string(), at));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Shape of `unit` of a library symbol. Sub-symbols are named `<name>_<unit>_<style>`; unit 0 is
/// shared by all units.
fn unit_shape(lib: &BTreeMap<&str, &Sexp>, id: &str, unit: u32) -> Result<UnitShape, String> {
    let mut shape = UnitShape {
        body: Vec::new(),
        pins: Vec::new(),
    };
    let mut sym = *need(lib.get(id), &format!("symbol `{id}` is not in lib_symbols"))?;
    for _ in 0..MAX_EXTENDS {
        let Some(parent) = sym.child_atom("extends") else {
            break;
        };
        sym = *need(
            lib.get(parent).or_else(|| {
                lib.iter()
                    .find(|(k, _)| k.ends_with(&format!(":{parent}")))
                    .map(|(_, v)| v)
            }),
            &format!("symbol `{id}` extends the unknown symbol `{parent}`"),
        )?;
    }
    collect_shape(sym, &mut shape)?;
    for sub in sym.children("symbol") {
        let mut tail = sub.atom(1).unwrap_or("").rsplit('_');
        let style = tail.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
        let sub_unit = tail.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
        if style <= 1 && (sub_unit == 0 || sub_unit == unit) {
            collect_shape(sub, &mut shape)?;
        }
    }
    Ok(shape)
}

fn pose_of(sym: &Sexp, name: &str) -> Result<Pose, String> {
    let at = need(sym.child("at"), &format!("{name} has no position"))?;
    let deg = at.num(3).unwrap_or(0.0).rem_euclid(360.0);
    let turns = (deg / 90.0).round();
    if (deg - turns * 90.0).abs() > 1e-6 {
        return Err(format!(
            "{name} is rotated by {deg} degrees; only quarter turns are valid"
        ));
    }
    let mirror = sym.child("mirror");
    Ok(Pose {
        at: need(
            at.num(1).zip(at.num(2)),
            &format!("{name} has a bad position"),
        )?,
        turns: turns as u32 % 4,
        mirror_x: mirror.is_some_and(|m| m.has_word("x")),
        mirror_y: mirror.is_some_and(|m| m.has_word("y")),
    })
}

/// Collects off-page findings.
struct Frame {
    errors: Vec<Diagnostic>,
}

impl Frame {
    fn require(&mut self, what: &str, b: Bounds, refdes: Option<&str>) {
        if b.inside(&A3_FRAME) {
            return;
        }
        // Report the side that overshoots the most.
        let f = A3_FRAME;
        let (over, value, limit) = [
            (f.x0 - b.x0, b.x0, f.x0),
            (f.y0 - b.y0, b.y0, f.y0),
            (b.x1 - f.x1, b.x1, f.x1),
            (b.y1 - f.y1, b.y1, f.y1),
        ]
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or_default();
        self.errors.push(
            finding(
                DiagnosticCode::Overflow,
                format!("{what} runs {over:.2} mm outside the A3 frame"),
                Location {
                    refdes: refdes.map(ToOwned::to_owned),
                    bbox_mm: Some([b.x0, b.y0, 0.0, b.x1, b.y1, 0.0]),
                    ..Default::default()
                },
            )
            .with_measured(value, limit),
        );
    }

    fn require_point(&mut self, what: &str, p: Point, refdes: Option<&str>) {
        let b = Bounds {
            x0: p.0,
            y0: p.1,
            x1: p.0,
            y1: p.1,
        };
        self.require(what, b, refdes);
    }
}

pub fn audit_kicad_sch_str(text: &str) -> Result<VerifierReport, String> {
    let root = parse_sexp(text)?;
    if root.head() != Some("kicad_sch") {
        return Err("expected a `(kicad_sch ...)` root".to_string());
    }
    let mut frame = Frame { errors: Vec::new() };
    let paper = root.child("paper");
    let size = paper.and_then(|p| p.atom(1)).unwrap_or("missing");
    if size != "A3" || paper.is_some_and(|p| p.has_word("portrait")) {
        frame.errors.push(Diagnostic::coded(
            DiagnosticCode::Overflow,
            format!("paper is `{size}`; pages must be landscape A3"),
        ));
    }

    let lib: BTreeMap<&str, &Sexp> = root
        .child("lib_symbols")
        .into_iter()
        .flat_map(|l| l.children("symbol"))
        .filter_map(|s| Some((s.atom(1)?, s)))
        .collect();
    let mut placed: Vec<Placed> = Vec::new();
    let mut pin_count = 0usize;
    for sym in root.children("symbol") {
        let refdes = sym.property("Reference").unwrap_or("?");
        let id = sym
            .child_atom("lib_name")
            .or_else(|| sym.child_atom("lib_id"));
        let id = need(id, &format!("{refdes} has no lib_id"))?;
        let unit = sym.child_num("unit").unwrap_or(1.0) as u32;
        let shape = unit_shape(&lib, id, unit)?;
        let pose = pose_of(sym, refdes)?;
        for (number, at) in &shape.pins {
            let what = format!("pin {refdes}.{number}");
            frame.require_point(&what, pose.apply(*at), Some(refdes));
        }
        pin_count += shape.pins.len();
        let outline = if shape.body.is_empty() {
            shape.pins.iter().map(|(_, p)| *p).collect()
        } else {
            shape.body
        };
        let body = Bounds::of(outline.into_iter().map(|p| pose.apply(p)));
        let body = need(body, &format!("symbol `{id}` has no body or pins"))?;
        frame.require(&format!("symbol {refdes}"), body, Some(refdes));
        placed.push(Placed {
            name: format!("symbol {refdes} (unit {unit})"),
            body,
            is_sheet: false,
        });
    }
    let symbol_count = placed.len();

    for sheet in root.children("sheet") {
        let name = sheet
            .property("Sheetname")
            .or_else(|| sheet.property("Sheet name"))
            .unwrap_or("?");
        let (x, y) = need(
            sheet.child_xy("at"),
            &format!("sheet `{name}` has no position"),
        )?;
        let (w, h) = need(
            sheet.child_xy("size"),
            &format!("sheet `{name}` has no size"),
        )?;
        let body = Bounds {
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
        };
        frame.require(&format!("sheet `{name}`"), body, None);
        placed.push(Placed {
            name: format!("sheet `{name}`"),
            body,
            is_sheet: true,
        });
    }
    let mut wires = 0usize;
    for wire in ["wire", "bus"].into_iter().flat_map(|k| root.children(k)) {
        wires += 1;
        let pts = need(wire.child("pts"), "a wire has no points")?;
        for p in pts.children("xy") {
            let at = need(p.num(1).zip(p.num(2)), "a wire has a bad point")?;
            frame.require_point("wire endpoint", at, None);
        }
    }
    let mut labels = 0usize;
    for kind in ["global_label", "hierarchical_label", "label"] {
        for label in root.children(kind) {
            labels += 1;
            let text = label.atom(1).unwrap_or("?");
            let what = format!("{kind} `{text}`");
            let bounds = need(
                label_bounds(label, text),
                &format!("{what} has no position"),
            )?;
            frame.require(&what, bounds, None);
        }
    }

    // A blank page would pass every other rule without proving anything.
    if placed.is_empty() && wires == 0 && labels == 0 {
        frame.errors.push(Diagnostic::error(
            "PINOUT_UNVERIFIED",
            "empty schematic: nothing is drawn on the page",
        ));
    }
    check_overlaps(&placed, &mut frame.errors);
    let metrics = json!({
        "symbols": symbol_count,
        "sheets": placed.len() - symbol_count,
        "pins": pin_count,
        "wires": wires,
        "labels": labels,
    });
    Ok(VerifierReport::build(
        AUDIT_TOOL,
        frame.errors,
        Vec::new(),
        Some(metrics),
        None,
        None,
    ))
}

/// Label text runs away from its anchor: right at 0 degrees, up at 90, left at 180, down at 270.
fn label_bounds(label: &Sexp, text: &str) -> Option<Bounds> {
    let at = label.child("at")?;
    let (x, y) = at.num(1).zip(at.num(2))?;
    let size = label
        .child("effects")
        .and_then(|e| e.child("font"))
        .and_then(|f| f.child_xy("size"))
        .map_or(DEFAULT_TEXT_MM, |(h, _)| h);
    let w = label_width_mm(text, size);
    let end = match (at.num(3).unwrap_or(0.0).rem_euclid(360.0) / 90.0).round() as u32 % 4 {
        1 => (x, y - w),
        2 => (x - w, y),
        3 => (x, y + w),
        _ => (x + w, y),
    };
    Bounds::of([(x, y), end])
}

fn check_overlaps(placed: &[Placed], errors: &mut Vec<Diagnostic>) {
    for (i, a) in placed.iter().enumerate() {
        for b in &placed[i + 1..] {
            if a.body.overlaps(&b.body) {
                let kind = if a.is_sheet && b.is_sheet {
                    "sheets"
                } else {
                    "bodies"
                };
                errors.push(finding(
                    DiagnosticCode::DrcError,
                    format!("{kind} overlap: {} and {}", a.name, b.name),
                    Location {
                        bbox_mm: Some([a.body.x0, a.body.y0, 0.0, a.body.x1, a.body.y1, 0.0]),
                        ..Default::default()
                    },
                ));
            }
        }
    }
}
