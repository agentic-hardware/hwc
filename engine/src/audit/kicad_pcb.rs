//! Copper clearance audit of a `.kicad_pcb` file: pads (also unassigned ones), tracks, arcs, and
//! vias. Copper zones and drawn copper are left to the stock KiCad rule check at gate `G1`.

use std::collections::BTreeMap;

use serde_json::json;

use crate::audit::geometry::{
    Point, RoundRect, arc_points, point_segment_distance, rotate, segment_distance,
};
use crate::audit::sexpr::{Sexp, parse_sexp};
use crate::audit::{AUDIT_TOOL, PcbLimits, finding};
use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location, VerifierReport};

const EPS_MM: f64 = 1e-6;
/// Position of `B.Cu` in the layer order; inner layers `In1.Cu`.. sit between it and `F.Cu`.
const BACK_RANK: u32 = u32::MAX;

/// Copper layers an item occupies.
#[derive(Debug, Clone, PartialEq)]
enum Copper {
    /// Every layer between two ranks, such as a plated hole.
    Span(u32, u32),
    Layers(Vec<u32>),
}

impl Copper {
    fn shares(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Span(a, b), Self::Span(c, d)) => a <= d && c <= b,
            (Self::Span(a, b), Self::Layers(l)) | (Self::Layers(l), Self::Span(a, b)) => {
                l.iter().any(|x| a <= x && x <= b)
            }
            (Self::Layers(a), Self::Layers(b)) => a.iter().any(|x| b.contains(x)),
        }
    }
}

struct Pad {
    /// Index of the footprint, because a reference can be missing or repeated.
    part: usize,
    refdes: String,
    number: String,
    shape: RoundRect,
    net: Option<String>,
    copper: Copper,
}

struct Track {
    /// Index of the drawn item; an arc gives several pieces that touch each other.
    item: usize,
    a: Point,
    b: Point,
    half_width: f64,
    layer: String,
    copper: Copper,
    net: Option<String>,
}

struct Via {
    at: Point,
    size: f64,
    drill: f64,
    copper: Copper,
    net: Option<String>,
    is_micro: bool,
}

fn layer_rank(layer: &str) -> Option<u32> {
    match layer {
        "F.Cu" => Some(0),
        "B.Cu" => Some(BACK_RANK),
        _ => layer
            .strip_prefix("In")?
            .strip_suffix(".Cu")?
            .parse()
            .ok()
            .filter(|n| *n > 0),
    }
}

/// Copper layers named by a pad. Mask, paste, and silkscreen entries carry no copper.
fn pad_copper(names: &[&str]) -> Option<Copper> {
    if names.contains(&"*.Cu") {
        return Some(Copper::Span(0, BACK_RANK));
    }
    let mut ranks: Vec<u32> = names.iter().filter_map(|n| layer_rank(n)).collect();
    if names.contains(&"F&B.Cu") {
        ranks.extend([0, BACK_RANK]);
    }
    (!ranks.is_empty()).then_some(Copper::Layers(ranks))
}

/// Net name of an item; `None` for net 0. Accepts `(net 3)`, `(net 3 "X")`, and `(net "X")`.
fn net_of(node: &Sexp, names: &BTreeMap<String, String>) -> Option<String> {
    let net = node.child("net")?;
    if let Some(name) = net.atom(2) {
        return (!name.is_empty()).then(|| name.to_string());
    }
    let id = net.atom(1).filter(|id| !id.is_empty() && *id != "0")?;
    Some(names.get(id).cloned().unwrap_or_else(|| id.to_string()))
}

/// Copper on net 0 belongs to no net, so it matches nothing, not even other net 0 copper.
fn same_net(a: &Option<String>, b: &Option<String>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if !a.is_empty() && a == b)
}

/// A dimension that must be a real, positive length.
fn positive(v: Option<f64>, what: &str) -> Result<f64, String> {
    v.filter(|v| v.is_finite() && *v > 0.0)
        .ok_or_else(|| format!("malformed PCB: {what} must be greater than zero"))
}

fn need<T>(v: Option<T>, what: &str) -> Result<T, String> {
    v.ok_or_else(|| format!("malformed PCB: {what}"))
}

fn parse_pads(
    fp: &Sexp,
    part: usize,
    names: &BTreeMap<String, String>,
    pads: &mut Vec<Pad>,
    warnings: &mut Vec<Diagnostic>,
) -> Result<(), String> {
    let origin = need(fp.child_xy("at"), "footprint without a position")?;
    let fp_deg = fp.child("at").and_then(|a| a.num(3)).unwrap_or(0.0);
    let refdes = fp
        .property("Reference")
        .or_else(|| {
            fp.children("fp_text")
                .find(|t| t.atom(1) == Some("reference"))
                .and_then(|t| t.atom(2))
        })
        .unwrap_or("?");
    for pad in fp.children("pad") {
        let number = pad.atom(1).unwrap_or("?");
        let id = format!("pad {refdes}.{number}");
        let layers: Vec<&str> = pad
            .child("layers")
            .and_then(Sexp::as_list)
            .map(|l| l.iter().skip(1).filter_map(Sexp::as_atom).collect())
            .unwrap_or_default();
        let Some(copper) = pad_copper(&layers) else {
            continue;
        };
        let at = need(pad.child("at"), &format!("{id} has no position"))?;
        let local = need(
            at.num(1).zip(at.num(2)),
            &format!("{id} has a bad position"),
        )?;
        // A pad angle in the file is already the board angle, not relative to the footprint.
        let angle = at.num(3).unwrap_or(0.0).to_radians();
        let size = need(pad.child_xy("size"), &format!("{id} has no size"))?;
        for side in [size.0, size.1] {
            positive(Some(side), &format!("{id} size"))?;
        }
        // The hole is `(drill D)` or `(drill oval W H)`; a surface pad may carry only an offset.
        let drill = pad.child("drill");
        let holes: Vec<f64> = (1..=3).filter_map(|i| drill?.num(i)).collect();
        if holes.is_empty() && pad.atom(2).is_some_and(|kind| kind.ends_with("thru_hole")) {
            return Err(format!("malformed PCB: {id} has no drill"));
        }
        for hole in holes {
            positive(Some(hole), &format!("{id} drill"))?;
        }
        let offset = drill
            .and_then(|d| d.child_xy("offset"))
            .unwrap_or((0.0, 0.0));
        let (ox, oy) = rotate(offset, angle);
        let (px, py) = rotate(local, fp_deg.to_radians());
        let center = (origin.0 + px + ox, origin.1 + py + oy);
        let short = size.0.min(size.1);
        let radius = match pad.atom(3).unwrap_or("") {
            "circle" | "oval" => short / 2.0,
            "roundrect" => pad.child_num("roundrect_rratio").unwrap_or(0.0) * short,
            "rect" | "trapezoid" => 0.0,
            other => {
                warnings.push(
                    Diagnostic::warning(
                        "HDI_FAB_CAPABILITY",
                        format!("{id} has shape `{other}`; only its anchor rectangle is audited"),
                    )
                    .with_target(refdes),
                );
                0.0
            }
        };
        pads.push(Pad {
            part,
            refdes: refdes.to_string(),
            number: number.to_string(),
            shape: RoundRect::sized(center, size, radius, angle),
            net: net_of(pad, names),
            copper,
        });
    }
    Ok(())
}

fn parse_track(
    node: &Sexp,
    item: usize,
    names: &BTreeMap<String, String>,
    tracks: &mut Vec<Track>,
) -> Result<(), String> {
    let start = need(node.child_xy("start"), "track without a start")?;
    let end = need(node.child_xy("end"), "track without an end")?;
    let width = positive(node.child_num("width"), "track width")?;
    let layer = need(node.child_atom("layer"), "track without a layer")?;
    let rank = need(
        layer_rank(layer),
        &format!("track on non-copper layer `{layer}`"),
    )?;
    let points = if node.head() == Some("arc") {
        arc_points(
            start,
            need(node.child_xy("mid"), "arc without a midpoint")?,
            end,
        )
    } else {
        vec![start, end]
    };
    let net = net_of(node, names);
    tracks.extend(points.windows(2).map(|w| Track {
        item,
        a: w[0],
        b: w[1],
        half_width: width / 2.0,
        layer: layer.to_string(),
        copper: Copper::Layers(vec![rank]),
        net: net.clone(),
    }));
    Ok(())
}

fn parse_via(node: &Sexp, names: &BTreeMap<String, String>) -> Result<Via, String> {
    let is_micro = node.has_word("micro");
    let partial = is_micro || node.has_word("blind") || node.has_word("buried");
    let ranks: Vec<u32> = node
        .child("layers")
        .and_then(Sexp::as_list)
        .map(|l| {
            l.iter()
                .filter_map(Sexp::as_atom)
                .filter_map(layer_rank)
                .collect()
        })
        .unwrap_or_default();
    let copper = match (partial, ranks.iter().min(), ranks.iter().max()) {
        (true, Some(lo), Some(hi)) => Copper::Span(*lo, *hi),
        _ => Copper::Span(0, BACK_RANK),
    };
    Ok(Via {
        at: need(node.child_xy("at"), "via without a position")?,
        size: positive(node.child_num("size"), "via size")?,
        drill: positive(node.child_num("drill"), "via drill")?,
        copper,
        net: net_of(node, names),
        is_micro,
    })
}

fn net_label(net: &Option<String>) -> &str {
    net.as_deref().unwrap_or("no net")
}

fn pad_label(p: &Pad) -> String {
    let kind = if p.net.is_none() {
        "unassigned/NC pad"
    } else {
        "pad"
    };
    format!("{kind} {}.{} ({})", p.refdes, p.number, net_label(&p.net))
}

/// Collects clearance findings against one limit.
struct Gaps {
    limit: f64,
    errors: Vec<Diagnostic>,
}

impl Gaps {
    fn check(&mut self, gap: f64, what: impl FnOnce() -> (String, Location)) {
        if gap < self.limit - EPS_MM {
            let (msg, location) = what();
            let verb = if gap <= 0.0 {
                "touches"
            } else {
                "is too close to"
            };
            self.errors.push(
                finding(
                    DiagnosticCode::DrcError,
                    format!(
                        "{} (gap {:.3} mm, limit {:.3} mm)",
                        msg.replace("{}", verb),
                        gap.max(0.0),
                        self.limit
                    ),
                    location,
                )
                .with_measured(gap.max(0.0), self.limit),
            );
        }
    }
}

pub fn audit_kicad_pcb_str(text: &str, limits: PcbLimits) -> Result<VerifierReport, String> {
    if !(limits.min_clearance_mm >= 0.0 && limits.min_annular_ring_mm >= 0.0) {
        return Err("clearance and annular ring limits must be zero or more".to_string());
    }
    let root = parse_sexp(text)?;
    if root.head() != Some("kicad_pcb") {
        return Err("expected a `(kicad_pcb ...)` root".to_string());
    }
    let names: BTreeMap<String, String> = root
        .children("net")
        .filter_map(|n| Some((n.atom(1)?.to_string(), n.atom(2)?.to_string())))
        .filter(|(_, name)| !name.is_empty())
        .collect();
    let (mut pads, mut tracks, mut vias, mut warnings) = (vec![], vec![], vec![], vec![]);
    let mut footprints = 0usize;
    for (item, node) in root.as_list().unwrap_or(&[]).iter().enumerate().skip(1) {
        match node.head() {
            Some("footprint" | "module") => {
                footprints += 1;
                parse_pads(node, item, &names, &mut pads, &mut warnings)?;
            }
            Some("segment" | "arc") => parse_track(node, item, &names, &mut tracks)?,
            Some("via") => vias.push(parse_via(node, &names)?),
            _ => {}
        }
    }

    let mut gaps = Gaps {
        limit: limits.min_clearance_mm,
        errors: Vec::new(),
    };
    if pads.is_empty() && tracks.is_empty() && vias.is_empty() {
        gaps.errors.push(Diagnostic::error(
            "PINOUT_UNVERIFIED",
            format!("empty PCB: {footprints} footprints, no pads, tracks, or vias"),
        ));
    }
    check_pads(&pads, &tracks, &mut gaps);
    check_tracks(&tracks, &mut gaps);
    for (i, via) in vias.iter().enumerate() {
        check_via(via, &vias[i + 1..], &pads, &tracks, limits, &mut gaps);
    }
    let metrics = json!({
        "footprints": footprints,
        "pads": pads.len(),
        "track_segments": tracks.len(),
        "vias": vias.len(),
    });
    Ok(VerifierReport::build(
        AUDIT_TOOL,
        gaps.errors,
        warnings,
        Some(metrics),
        None,
        None,
    ))
}

fn check_pads(pads: &[Pad], tracks: &[Track], gaps: &mut Gaps) {
    for (i, a) in pads.iter().enumerate() {
        for b in &pads[i + 1..] {
            // Pads that share a number in one footprint are one terminal.
            let one_terminal =
                a.part == b.part && a.number == b.number && !a.number.is_empty() && a.net == b.net;
            let joined = one_terminal || same_net(&a.net, &b.net);
            if joined || !a.copper.shares(&b.copper) {
                continue;
            }
            gaps.check(a.shape.to_rect(&b.shape), || {
                (
                    format!("{} {{}} {}", pad_label(a), pad_label(b)),
                    Location {
                        refdes: Some(a.refdes.clone()),
                        net: a.net.clone(),
                        ..Default::default()
                    },
                )
            });
        }
        for t in tracks {
            if same_net(&a.net, &t.net) || !a.copper.shares(&t.copper) {
                continue;
            }
            gaps.check(a.shape.to_segment(t.a, t.b) - t.half_width, || {
                (
                    format!(
                        "track `{}` on {} {{}} {}",
                        net_label(&t.net),
                        t.layer,
                        pad_label(a)
                    ),
                    Location {
                        refdes: Some(a.refdes.clone()),
                        layer: Some(t.layer.clone()),
                        net: t.net.clone(),
                        ..Default::default()
                    },
                )
            });
        }
    }
}

fn check_tracks(tracks: &[Track], gaps: &mut Gaps) {
    for (i, a) in tracks.iter().enumerate() {
        for b in &tracks[i + 1..] {
            if a.layer != b.layer || a.item == b.item || same_net(&a.net, &b.net) {
                continue;
            }
            let gap = segment_distance(a.a, a.b, b.a, b.b) - a.half_width - b.half_width;
            gaps.check(gap, || {
                (
                    format!(
                        "track `{}` {{}} track `{}` on {}",
                        net_label(&a.net),
                        net_label(&b.net),
                        a.layer
                    ),
                    Location {
                        layer: Some(a.layer.clone()),
                        net: a.net.clone(),
                        ..Default::default()
                    },
                )
            });
        }
    }
}

fn check_via(
    via: &Via,
    later: &[Via],
    pads: &[Pad],
    tracks: &[Track],
    limits: PcbLimits,
    gaps: &mut Gaps,
) {
    let at = format!(
        "via `{}` at ({:.2}, {:.2})",
        net_label(&via.net),
        via.at.0,
        via.at.1
    );
    let here = || Location {
        net: via.net.clone(),
        ..Default::default()
    };
    if via.is_micro && !limits.allow_microvias {
        gaps.errors.push(
            Diagnostic::error(
                "HDI_FAB_CAPABILITY",
                format!("{at} is a microvia; none are allowed"),
            )
            .with_location(here()),
        );
    }
    let ring = (via.size - via.drill) / 2.0;
    if ring < limits.min_annular_ring_mm - EPS_MM {
        gaps.errors.push(
            Diagnostic::error(
                "HDI_FAB_CAPABILITY",
                format!(
                    "{at} has a {ring:.3} mm annular ring, below {:.3} mm",
                    limits.min_annular_ring_mm
                ),
            )
            .with_location(here())
            .with_measured(ring, limits.min_annular_ring_mm),
        );
    }
    let r = via.size / 2.0;
    for p in pads {
        if !same_net(&p.net, &via.net) && p.copper.shares(&via.copper) {
            gaps.check(p.shape.to_point(via.at) - r, || {
                (format!("{at} {{}} {}", pad_label(p)), here())
            });
        }
    }
    for t in tracks {
        if !same_net(&t.net, &via.net) && t.copper.shares(&via.copper) {
            gaps.check(
                point_segment_distance(via.at, t.a, t.b) - r - t.half_width,
                || {
                    (
                        format!("{at} {{}} track `{}` on {}", net_label(&t.net), t.layer),
                        here(),
                    )
                },
            );
        }
    }
    for o in later {
        if !same_net(&o.net, &via.net) && o.copper.shares(&via.copper) {
            let gap = (via.at.0 - o.at.0).hypot(via.at.1 - o.at.1) - r - o.size / 2.0;
            gaps.check(gap, || {
                (format!("{at} {{}} via `{}`", net_label(&o.net)), here())
            });
        }
    }
}
