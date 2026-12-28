//! Paginated A3 `.kicad_sch` pages plus a root page that links them.
//!
//! Each part is drawn as a box with global labels on its pins. A cell covers the box, the wire
//! stubs, and the label text, so cells that do not overlap give pages that do not overlap.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::audit::kicad_sch::label_width_mm;
use crate::audit::sexpr::quote;
use crate::contract::denominator::sha256_hex;
use crate::emit::{Artifact, GENERATOR, deterministic_uuid};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;

/// KiCad connection grid.
const GRID: f64 = 1.27;
const PITCH: f64 = 2.0 * GRID;
const PIN_LEN: f64 = 3.0 * GRID;
const STUB: f64 = PITCH;
const LABEL_MM: f64 = 1.0;
const TEXT_MM: f64 = 1.27;
/// Cells stay inside this area, clear of the frame and of the title block below it.
const PAGE_X0: f64 = 11.0 * GRID;
const PAGE_Y0: f64 = 11.0 * GRID;
const PAGE_X1: f64 = 320.0 * GRID;
const PAGE_Y1: f64 = 196.0 * GRID;
const GUTTER: f64 = PITCH;
/// Parts with more pins get a second pin column on the right.
const SINGLE_COLUMN_MAX: usize = 28;
/// Parts with more pins are split into several units.
const UNIT_MAX_PINS: usize = 160;

/// Root page grid of sheet boxes.
const SHEET_W: f64 = 36.0 * GRID;
const SHEET_H: f64 = 6.0 * GRID;
const SHEET_PITCH_X: f64 = 42.0 * GRID;
const SHEET_EXT: &str = ".kicad_sch";
const SHEET_PITCH_Y: f64 = 14.0 * GRID;

pub(crate) fn generator_mark() -> String {
    format!("(generator \"{GENERATOR}\")")
}

struct Pin<'a> {
    id: &'a str,
    name: &'a str,
    /// `None` for a pin that is deliberately left open.
    net: Option<&'a str>,
}

/// One drawable unit of a part.
struct Cell<'a> {
    inst: &'a Instance,
    unit: usize,
    lib_id: String,
    left: Vec<&'a Pin<'a>>,
    right: Vec<&'a Pin<'a>>,
    half_w: f64,
    /// Reach from the origin, which is the box centre at the first pin row.
    reach_left: f64,
    reach_right: f64,
    /// Origin on the page, set by the packer.
    at: (f64, f64),
}

/// Room above the first pin row for the box edge and the reference text.
const REACH_TOP: f64 = 2.0 * PITCH;

impl Cell<'_> {
    fn rows(&self) -> usize {
        self.left.len().max(1)
    }

    fn reach_bottom(&self) -> f64 {
        (self.rows() - 1) as f64 * PITCH + REACH_TOP
    }

    fn width(&self) -> f64 {
        self.reach_left + self.reach_right
    }

    fn height(&self) -> f64 {
        REACH_TOP + self.reach_bottom()
    }
}

fn snap_up(v: f64, step: f64) -> f64 {
    (v / step - 1e-9).ceil() * step
}

/// Sort key that puts `R2` before `R10`.
fn natural_key(s: &str) -> Vec<(String, u64)> {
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

fn pins_of<'a>(design: &'a LoadedDesign, inst: &'a Instance) -> Vec<Pin<'a>> {
    let names: BTreeMap<&str, &str> = design
        .truth_for(inst)
        .map(|t| {
            t.pins
                .iter()
                .map(|p| (p.pin_id.as_str(), p.name.as_str()))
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
        .map(|(id, net)| Pin {
            id,
            name: names.get(id).copied().unwrap_or(id),
            net,
        })
        .collect();
    pins.sort_by_cached_key(|p| natural_key(p.id));
    pins.dedup_by(|a, b| a.id == b.id);
    pins
}

/// Library name shared by parts with the same number, pins, and pin names. One part number can
/// have several pin maps, for example the two halves of a module connector.
fn lib_id(inst: &Instance, pins: &[Pin<'_>]) -> String {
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
        .map(|p| format!("{}	{}", p.id, p.name))
        .collect();
    let digest = sha256_hex(format!("{}\n{}", inst.mpn, drawn.join("\n")).as_bytes());
    format!("{GENERATOR}:{safe}-{}", &digest[..6])
}

fn cells_of<'a>(inst: &'a Instance, pins: &'a [Pin<'a>]) -> Vec<Cell<'a>> {
    let id = lib_id(inst, pins);
    let dual = pins.len() > SINGLE_COLUMN_MAX;
    let text_w = |s: &str, mm: f64| s.chars().count() as f64 * mm;
    let name_w = |side: &[&Pin<'_>]| {
        side.iter()
            .map(|p| text_w(p.name, LABEL_MM))
            .fold(0.0, f64::max)
    };
    let label_w = |side: &[&Pin<'_>]| {
        side.iter()
            .map(|p| p.net.map_or(GRID, |n| STUB + label_width_mm(n, LABEL_MM)))
            .fold(0.0, f64::max)
    };
    let caption = text_w(&inst.refdes, TEXT_MM).max(text_w(&inst.mpn, TEXT_MM)) / 2.0;
    // A part without a pin map still gets a box.
    let chunks: Vec<&[Pin<'_>]> = if pins.is_empty() {
        vec![pins]
    } else {
        pins.chunks(UNIT_MAX_PINS).collect()
    };
    chunks
        .into_iter()
        .enumerate()
        .map(|(u, chunk)| {
            let split = if dual {
                chunk.len().div_ceil(2)
            } else {
                chunk.len()
            };
            let (l, r) = chunk.split_at(split);
            let (left, right): (Vec<_>, Vec<_>) = (l.iter().collect(), r.iter().collect());
            let half_w = snap_up((name_w(&left) + name_w(&right) + 2.0 * PITCH) / 2.0, GRID);
            let side = |w: f64| {
                if w > 0.0 {
                    half_w + PIN_LEN + w
                } else {
                    half_w
                }
            };
            Cell {
                inst,
                unit: u + 1,
                lib_id: id.clone(),
                reach_left: snap_up(side(label_w(&left)).max(caption), GRID),
                reach_right: snap_up(side(label_w(&right)).max(caption), GRID),
                left,
                right,
                half_w,
                at: (0.0, 0.0),
            }
        })
        .collect()
}

struct Shelf {
    page: usize,
    y: f64,
    height: f64,
    next_x: f64,
}

/// First-fit shelf packing, tallest cells first. Returns cells grouped by page.
fn paginate<'a>(sheet: &str, mut cells: Vec<Cell<'a>>) -> Result<Vec<Vec<Cell<'a>>>, String> {
    cells.sort_by(|a, b| {
        b.height()
            .total_cmp(&a.height())
            .then_with(|| natural_key(&a.inst.refdes).cmp(&natural_key(&b.inst.refdes)))
            .then_with(|| a.unit.cmp(&b.unit))
    });
    let mut shelves: Vec<Shelf> = Vec::new();
    let mut pages: Vec<Vec<Cell<'a>>> = Vec::new();
    // Next free Y on the last page.
    let mut next_y = PAGE_Y1;
    for mut cell in cells {
        let (w, h) = (cell.width(), cell.height());
        if w > PAGE_X1 - PAGE_X0 || h > PAGE_Y1 - PAGE_Y0 {
            return Err(format!(
                "{} on sheet `{sheet}` needs {w:.0} x {h:.0} mm, more than one A3 page",
                cell.inst.refdes
            ));
        }
        let fit = shelves
            .iter()
            .position(|s| s.height >= h - 1e-6 && s.next_x + w <= PAGE_X1 + 1e-6);
        let idx = match fit {
            Some(i) => i,
            None => {
                if pages.is_empty() || next_y + h > PAGE_Y1 + 1e-6 {
                    pages.push(Vec::new());
                    next_y = PAGE_Y0;
                }
                shelves.push(Shelf {
                    page: pages.len() - 1,
                    y: next_y,
                    height: h,
                    next_x: PAGE_X0,
                });
                next_y += h + GUTTER;
                shelves.len() - 1
            }
        };
        let shelf = &mut shelves[idx];
        cell.at = (shelf.next_x + cell.reach_left, shelf.y + REACH_TOP);
        shelf.next_x += w + GUTTER;
        pages[shelf.page].push(cell);
    }
    Ok(pages)
}

fn font(mm: f64) -> String {
    format!("(font (size {mm:.2} {mm:.2}))")
}

fn page_header(design: &LoadedDesign, uuid: &str, title: &str) -> String {
    let m = &design.manifest;
    let mut s = String::new();
    let _ = writeln!(s, "(kicad_sch (version 20231120) {}", generator_mark());
    let _ = writeln!(s, "  (generator_version \"{}\")", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(s, "  (uuid \"{uuid}\")");
    let _ = writeln!(s, "  (paper \"A3\")");
    let _ = writeln!(s, "  (title_block");
    let _ = writeln!(s, "    (title {})", quote(title));
    let _ = writeln!(s, "    (rev {})", quote(&m.revision));
    let _ = writeln!(
        s,
        "    (comment 1 \"design_sha256: {}\")",
        design.design_sha256
    );
    let _ = writeln!(
        s,
        "    (comment 2 {})",
        quote(&format!("trust_scope: {}", m.trust_scope))
    );
    let _ = writeln!(s, "  )");
    s
}

fn write_lib_unit(s: &mut String, bare: &str, cell: &Cell<'_>) {
    let bottom = -((cell.rows() - 1) as f64 * PITCH + PITCH);
    let _ = writeln!(
        s,
        "      (symbol {}",
        quote(&format!("{bare}_{}_1", cell.unit))
    );
    let _ = writeln!(
        s,
        "        (rectangle (start {:.2} {PITCH:.2}) (end {:.2} {bottom:.2}) (stroke (width 0.15) (type default)) (fill (type background)))",
        -cell.half_w, cell.half_w
    );
    for (side, x, angle) in [
        (&cell.left, -(cell.half_w + PIN_LEN), 0),
        (&cell.right, cell.half_w + PIN_LEN, 180),
    ] {
        for (row, pin) in side.iter().enumerate() {
            let _ = writeln!(
                s,
                "        (pin passive line (at {x:.2} {:.2} {angle}) (length {PIN_LEN:.2}) (name {} (effects {f})) (number {} (effects {f})))",
                0.0 - row as f64 * PITCH,
                quote(pin.name),
                quote(pin.id),
                f = font(LABEL_MM)
            );
        }
    }
    let _ = writeln!(s, "      )");
}

/// Symbols of the parts on a page. All units are listed, also those drawn on other pages.
fn write_library(s: &mut String, page: &[Cell<'_>], all: &BTreeMap<String, Vec<String>>) {
    let used: BTreeSet<&str> = page.iter().map(|c| c.lib_id.as_str()).collect();
    let _ = writeln!(s, "  (lib_symbols");
    for id in used {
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
        for unit in &all[id] {
            s.push_str(unit);
        }
        let _ = writeln!(s, "    )");
    }
    let _ = writeln!(s, "  )");
}

struct PageIds<'a> {
    design_id: &'a str,
    /// Hierarchical path of the page: `/<root>/<sheet>`.
    path: String,
}

fn write_cell(s: &mut String, design: &LoadedDesign, ids: &PageIds<'_>, cell: &Cell<'_>) {
    let (x, y) = cell.at;
    let inst = cell.inst;
    let tag = format!("{}:{}:{}", ids.design_id, inst.refdes, cell.unit);
    let _ = writeln!(
        s,
        "  (symbol (lib_id {}) (at {x:.2} {y:.2} 0) (unit {})",
        quote(&cell.lib_id),
        cell.unit
    );
    let _ = writeln!(
        s,
        "    (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no) (uuid \"{}\")",
        deterministic_uuid(&format!("sym:{tag}"))
    );
    let package = design.truth_for(inst).map_or("", |t| t.package.as_str());
    let below = y + cell.reach_bottom() - GRID;
    for (key, value, py, hide) in [
        ("Reference", inst.refdes.as_str(), y - REACH_TOP + GRID, ""),
        ("Value", inst.mpn.as_str(), below, ""),
        ("Footprint", package, y, " (hide yes)"),
        ("Datasheet", "", y, " (hide yes)"),
        ("Role", inst.role.as_str(), y, " (hide yes)"),
        ("Domain", inst.domain.as_str(), y, " (hide yes)"),
    ] {
        let _ = writeln!(
            s,
            "    (property \"{key}\" {} (at {x:.2} {py:.2} 0) (effects {}{hide}))",
            quote(value),
            font(TEXT_MM)
        );
    }
    for pin in cell.left.iter().chain(&cell.right) {
        let _ = writeln!(
            s,
            "    (pin {} (uuid \"{}\"))",
            quote(pin.id),
            deterministic_uuid(&format!("pin:{tag}:{}", pin.id))
        );
    }
    let _ = writeln!(
        s,
        "    (instances (project {} (path \"{}\" (reference {}) (unit {}))))",
        quote(ids.design_id),
        ids.path,
        quote(&inst.refdes),
        cell.unit
    );
    let _ = writeln!(s, "  )");
    let reach = cell.half_w + PIN_LEN;
    for (side, dir, angle, justify) in [
        (&cell.left, -1.0, 180, "right"),
        (&cell.right, 1.0, 0, "left"),
    ] {
        for (row, pin) in side.iter().enumerate() {
            let py = y + row as f64 * PITCH;
            let px = x + dir * reach;
            let Some(net) = pin.net else {
                let _ = writeln!(
                    s,
                    "  (no_connect (at {px:.2} {py:.2}) (uuid \"{}\"))",
                    deterministic_uuid(&format!("nc:{tag}:{}", pin.id))
                );
                continue;
            };
            let lx = px + dir * STUB;
            let _ = writeln!(
                s,
                "  (wire (pts (xy {px:.2} {py:.2}) (xy {lx:.2} {py:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
                deterministic_uuid(&format!("wire:{tag}:{}", pin.id))
            );
            let _ = writeln!(
                s,
                "  (global_label {} (shape passive) (at {lx:.2} {py:.2} {angle}) (effects {} (justify {justify})) (uuid \"{}\"))",
                quote(net),
                font(LABEL_MM),
                deterministic_uuid(&format!("label:{tag}:{}", pin.id))
            );
        }
    }
}

/// Lower-case file stem that no other page uses yet.
fn unique_stem(raw: &str, used: &mut BTreeSet<String>) -> String {
    let mut base: String = raw
        .chars()
        .take(40)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if base.is_empty() {
        base.push_str("sheet");
    }
    let mut stem = base.clone();
    let mut n = 1;
    while !used.insert(stem.clone()) {
        n += 1;
        stem = format!("{base}_v{n}");
    }
    stem
}

fn render_root(
    design: &LoadedDesign,
    root_uuid: &str,
    pages: &[(String, String)],
) -> Result<String, String> {
    // Names can be wider than the box.
    let widest = pages
        .iter()
        .map(|(stem, _)| {
            let file = stem.chars().count() + SHEET_EXT.len();
            (stem.chars().count() as f64 * TEXT_MM).max(file as f64 * LABEL_MM)
        })
        .fold(SHEET_W, f64::max);
    let pitch_x = snap_up(widest + PITCH, GRID).max(SHEET_PITCH_X);
    let columns = ((PAGE_X1 - PAGE_X0 - widest) / pitch_x) as usize + 1;
    let rows = ((PAGE_Y1 - PAGE_Y0 - SHEET_H) / SHEET_PITCH_Y) as usize + 1;
    if pages.len() > columns * rows {
        return Err(format!(
            "{} schematic pages do not fit on one root page of {}",
            pages.len(),
            columns * rows
        ));
    }
    let project = &design.manifest.design_id;
    let mut s = page_header(design, root_uuid, project);
    let _ = writeln!(s, "  (lib_symbols)");
    for (i, (stem, uuid)) in pages.iter().enumerate() {
        let x = PAGE_X0 + (i % columns) as f64 * pitch_x;
        let y = PAGE_Y0 + 2.0 * GRID + (i / columns) as f64 * SHEET_PITCH_Y;
        let _ = writeln!(
            s,
            "  (sheet (at {x:.2} {y:.2}) (size {SHEET_W:.2} {SHEET_H:.2})"
        );
        let _ = writeln!(
            s,
            "    (stroke (width 0.15) (type solid)) (fill (color 0 0 0 0.0))"
        );
        let _ = writeln!(s, "    (uuid \"{uuid}\")");
        let _ = writeln!(
            s,
            "    (property \"Sheetname\" {} (at {x:.2} {:.2} 0) (effects {} (justify left bottom)))",
            quote(stem),
            y - 0.7,
            font(TEXT_MM)
        );
        let _ = writeln!(
            s,
            "    (property \"Sheetfile\" {} (at {x:.2} {:.2} 0) (effects {} (justify left top)))",
            quote(&format!("{stem}{SHEET_EXT}")),
            y + SHEET_H + 0.6,
            font(LABEL_MM)
        );
        let _ = writeln!(
            s,
            "    (instances (project {} (path \"/{root_uuid}\" (page \"{}\"))))",
            quote(project),
            i + 2
        );
        let _ = writeln!(s, "  )");
    }
    let _ = writeln!(s, "  (sheet_instances (path \"/\" (page \"1\")))");
    let _ = writeln!(s, ")");
    Ok(s)
}

/// Every schematic page, root first. DNP parts are left out, as in the netlist.
pub(crate) fn render_pages(design: &LoadedDesign) -> Result<Vec<Artifact>, String> {
    let project = &design.manifest.design_id;
    let fitted: Vec<&Instance> = design
        .manifest
        .instances
        .iter()
        .filter(|i| !i.dnp)
        .collect();
    if fitted.is_empty() {
        return Ok(Vec::new());
    }
    let pins: Vec<Vec<Pin<'_>>> = fitted.iter().map(|i| pins_of(design, i)).collect();
    let mut sheets: BTreeMap<&str, Vec<Cell<'_>>> = BTreeMap::new();
    let mut library: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (inst, pins) in fitted.iter().zip(&pins) {
        let cells = cells_of(inst, pins);
        if let Some(first) = cells.first()
            && !library.contains_key(&first.lib_id)
        {
            let bare = first
                .lib_id
                .trim_start_matches(&format!("{GENERATOR}:"))
                .to_string();
            let units = cells
                .iter()
                .map(|c| {
                    let mut s = String::new();
                    write_lib_unit(&mut s, &bare, c);
                    s
                })
                .collect();
            library.insert(first.lib_id.clone(), units);
        }
        sheets
            .entry(inst.sheet.as_deref().unwrap_or("main"))
            .or_default()
            .extend(cells);
    }

    let root_uuid = deterministic_uuid(&format!("sch:{project}"));
    let mut used = BTreeSet::from(["root".to_string()]);
    let mut index: Vec<(String, String)> = Vec::new();
    let mut files: Vec<Artifact> = Vec::new();
    for (sheet, cells) in sheets {
        for (n, page) in paginate(sheet, cells)?.iter().enumerate() {
            let raw = if n == 0 {
                sheet.to_string()
            } else {
                format!("{sheet}_p{}", n + 1)
            };
            let stem = unique_stem(&raw, &mut used);
            let sheet_uuid = deterministic_uuid(&format!("sheet:{project}:{stem}"));
            let page_uuid = deterministic_uuid(&format!("page:{project}:{stem}"));
            let ids = PageIds {
                design_id: project,
                path: format!("/{root_uuid}/{sheet_uuid}"),
            };
            let mut s = page_header(design, &page_uuid, &format!("{project}: {stem}"));
            write_library(&mut s, page, &library);
            for cell in page {
                write_cell(&mut s, design, &ids, cell);
            }
            let _ = writeln!(s, ")");
            files.push(Artifact::new(format!("schematic/{stem}{SHEET_EXT}"), s));
            index.push((stem, sheet_uuid));
        }
    }
    let root = render_root(design, &root_uuid, &index)?;
    files.insert(0, Artifact::new("schematic/root.kicad_sch", root));
    Ok(files)
}
