//! Legibility audit of a `.kicad_sch` page: everything visible sits inside the A3 frame, no two
//! symbols or sheets overlap, and no net label lies on a part that it does not belong to.

use std::collections::BTreeMap;

use serde_json::json;

use crate::audit::geometry::{Bounds, Point, point_segment_distance};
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
/// Height of a global label with its outline, in text heights.
const LABEL_HEIGHT: f64 = 1.75;
/// Points closer than this are connected.
const SNAP_MM: f64 = 0.01;
/// Deepest `(extends ...)` chain followed in the symbol library.
const MAX_EXTENDS: usize = 8;

/// Estimated width of a global label, including its outline.
pub fn label_width_mm(text: &str, size_mm: f64) -> f64 {
    text.chars().count() as f64 * size_mm + 2.0 * size_mm
}

struct Placed {
    name: String,
    body: Bounds,
    pins: Vec<Point>,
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

    /// Pose of a sheet, whose properties turn with nothing but their own angle.
    fn upright() -> Self {
        Self {
            at: (0.0, 0.0),
            turns: 0,
            mirror_x: false,
            mirror_y: false,
        }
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

    /// Every property that is drawn. Its position is on the page, but the text turns with its
    /// symbol.
    fn require_properties(&mut self, node: &Sexp, owner: &str, pose: &Pose) -> Result<(), String> {
        for prop in node.children("property") {
            let (key, text) = (prop.atom(1).unwrap_or("?"), prop.atom(2).unwrap_or(""));
            if text.is_empty() || is_hidden(prop) {
                continue;
            }
            let what = format!("property `{key}` of {owner}");
            let bounds = need(
                property_bounds(prop, text, pose),
                &format!("{what} has no position"),
            )?;
            self.require(&what, bounds, None);
        }
        Ok(())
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
        frame.require_properties(sym, &format!("symbol {refdes}"), &pose)?;
        pin_count += shape.pins.len();
        let pins = shape.pins.iter().map(|(_, p)| pose.apply(*p)).collect();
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
            pins,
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
        let owner = format!("sheet `{name}`");
        frame.require(&owner, body, None);
        frame.require_properties(sheet, &owner, &Pose::upright())?;
        let mut pins = Vec::new();
        for pin in sheet.children("pin") {
            let text = pin.atom(1).unwrap_or("?");
            let what = format!("pin `{text}` of {owner}");
            // The angle of a sheet pin points out of the sheet, and its text runs inwards.
            let bounds = label_bounds(pin, text, 180.0);
            frame.require(
                &what,
                need(bounds, &format!("{what} has no position"))?,
                None,
            );
            pins.extend(pin.child_xy("at"));
        }
        placed.push(Placed {
            name: format!("sheet `{name}`"),
            body,
            pins,
            is_sheet: true,
        });
    }
    let mut wires: Vec<Vec<Point>> = Vec::new();
    for wire in ["wire", "bus"].into_iter().flat_map(|k| root.children(k)) {
        let pts = need(wire.child("pts"), "a wire has no points")?;
        let mut points = Vec::new();
        for p in pts.children("xy") {
            let at = need(p.num(1).zip(p.num(2)), "a wire has a bad point")?;
            frame.require_point("wire endpoint", at, None);
            points.push(at);
        }
        wires.push(points);
    }
    let mut labels = 0usize;
    for kind in ["global_label", "hierarchical_label", "label"] {
        for label in root.children(kind) {
            labels += 1;
            let text = label.atom(1).unwrap_or("?");
            let what = format!("{kind} `{text}`");
            let bounds = need(
                label_bounds(label, text, 0.0),
                &format!("{what} has no position"),
            )?;
            frame.require(&what, bounds, None);
            // Plain labels lie on wires; the other kinds are boxes that hide what is below.
            if kind != "label" {
                let anchor = need(label.child_xy("at"), &format!("{what} has no position"))?;
                check_label(&what, bounds, anchor, &placed, &wires, &mut frame.errors);
            }
        }
    }

    for rect in root.children("rectangle") {
        let (Some(a), Some(b)) = (rect.child_xy("start"), rect.child_xy("end")) else {
            continue;
        };
        if let Some(bounds) = Bounds::of([a, b]) {
            frame.require("block rectangle", bounds, None);
        }
    }
    for text_node in root.children("text") {
        let text = text_node.atom(1).unwrap_or("");
        if text.is_empty() {
            continue;
        }
        if let Some(bounds) = property_bounds(text_node, text, &Pose::upright()) {
            frame.require("page text", bounds, None);
        }
    }

    // A blank page would pass every other rule without proving anything.
    if placed.is_empty() && wires.is_empty() && labels == 0 {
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
        "wires": wires.len(),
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

fn text_size(node: &Sexp) -> f64 {
    node.child("effects")
        .and_then(|e| e.child("font"))
        .and_then(|f| f.child_xy("size"))
        .map_or(DEFAULT_TEXT_MM, |(h, _)| h)
}

/// KiCad writes `hide` or `(hide yes)`, in the property itself or in its effects.
fn is_hidden(prop: &Sexp) -> bool {
    [Some(prop), prop.child("effects")]
        .into_iter()
        .flatten()
        .any(|n| {
            // The first two words of a property are its name and value.
            let words = n.as_list().unwrap_or(&[]).iter().filter_map(Sexp::as_atom);
            let skip = if n.head() == Some("property") { 3 } else { 1 };
            words.skip(skip).any(|w| w == "hide")
                || n.child_atom("hide").is_some_and(|v| v == "yes")
        })
}

fn property_bounds(prop: &Sexp, text: &str, pose: &Pose) -> Option<Bounds> {
    let at = prop.child("at")?;
    let anchor = at.num(1).zip(at.num(2))?;
    let size = text_size(prop);
    let w = text.chars().count() as f64 * size;
    let justify = prop.child("effects").and_then(|e| e.child("justify"));
    let has = |word: &str| justify.is_some_and(|j| j.has_word(word));
    let span = |low: bool, high: bool, len: f64| match (low, high) {
        (true, _) => (0.0, len),
        (_, true) => (-len, 0.0),
        _ => (-len / 2.0, len / 2.0),
    };
    let (x0, x1) = span(has("left"), has("right"), w);
    let (y0, y1) = span(has("bottom"), has("top"), size);
    let own = Pose {
        turns: (at.num(3).unwrap_or(0.0).rem_euclid(360.0) / 90.0).round() as u32 % 4,
        ..Pose::upright()
    };
    let turn = Pose {
        at: anchor,
        ..*pose
    };
    // `apply` flips Y for the page, so flip back between the two turns.
    Bounds::of([(x0, y0), (x1, y1)].into_iter().map(|p| {
        let (x, y) = own.apply(p);
        turn.apply((x, -y))
    }))
}

/// Label text runs away from its anchor: right at 0 degrees, up at 90, left at 180, down at 270.
fn label_bounds(label: &Sexp, text: &str, turn_deg: f64) -> Option<Bounds> {
    let at = label.child("at")?;
    let (x, y) = at.num(1).zip(at.num(2))?;
    let size = text_size(label);
    let (w, h) = (label_width_mm(text, size), LABEL_HEIGHT * size / 2.0);
    let deg = (at.num(3).unwrap_or(0.0) + turn_deg).rem_euclid(360.0);
    let corners = match (deg / 90.0).round() as u32 % 4 {
        1 => [(x - h, y - w), (x + h, y)],
        2 => [(x - w, y - h), (x, y + h)],
        3 => [(x - h, y), (x + h, y + w)],
        _ => [(x, y - h), (x + w, y + h)],
    };
    Bounds::of(corners)
}

/// A label may touch only the part it names a pin of, directly or through connected wires.
fn check_label(
    what: &str,
    bounds: Bounds,
    anchor: Point,
    placed: &[Placed],
    wires: &[Vec<Point>],
    errors: &mut Vec<Diagnostic>,
) {
    // Union-Find over wire vertices so multi-hop local wires resolve cleanly.
    let mut parent: Vec<usize> = (0..wires.len()).collect();
    let find = |p: &mut [usize], mut i: usize| -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    };
    let near = |a: Point, b: Point| (a.0 - b.0).hypot(a.1 - b.1) < SNAP_MM;
    let touches = |a: &[Point], b: &[Point]| {
        a.iter().any(|pa| {
            b.windows(2)
                .any(|w| point_segment_distance(*pa, w[0], w[1]) < SNAP_MM)
        })
    };
    for i in 0..wires.len() {
        for j in (i + 1)..wires.len() {
            if touches(&wires[i], &wires[j]) || touches(&wires[j], &wires[i]) {
                let (ra, rb) = (find(&mut parent, i), find(&mut parent, j));
                if ra != rb {
                    parent[rb] = ra;
                }
            }
        }
    }
    let mut roots = std::collections::BTreeSet::new();
    for (i, wire) in wires.iter().enumerate() {
        if wire
            .windows(2)
            .any(|w| point_segment_distance(anchor, w[0], w[1]) < SNAP_MM)
        {
            roots.insert(find(&mut parent, i));
        }
    }
    let mut reach = vec![anchor];
    for (i, wire) in wires.iter().enumerate() {
        if roots.contains(&find(&mut parent, i)) {
            reach.extend(wire);
        }
    }
    for part in placed {
        let owns = part.pins.iter().any(|p| reach.iter().any(|r| near(*p, *r)));
        if !owns && part.body.overlaps(&bounds) {
            errors.push(finding(
                DiagnosticCode::DrcError,
                format!("{what} lies on {}, which it does not belong to", part.name),
                Location {
                    bbox_mm: Some([bounds.x0, bounds.y0, 0.0, bounds.x1, bounds.y1, 0.0]),
                    ..Default::default()
                },
            ));
        }
    }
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
