//! Paginated A3 `.kicad_sch` pages plus a root page that links them.
//!
//! Components show human electrical values from the catalog, link to datasheet URLs when
//! recorded, and terminate ground and declared power-rail nets with KiCad power symbols.

mod layout;
mod symbols;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::audit::sexpr::quote;
use crate::emit::schematic::layout::{
    Cell, PAGE_X0, PAGE_X1, PAGE_Y0, PAGE_Y1, REACH_TOP, cells_of, paginate, snap_up,
};
use crate::emit::schematic::symbols::{
    GRID, LABEL_MM, NetKind, PIN_LEN, PITCH, PWR_BAR_MM, PWR_TEXT_MM, Pin, STUB, TEXT_MM,
    bare_lib_name, classify_net, font, pins_of, power_lib_id, write_box_unit, write_library,
};
use crate::emit::values::{datasheet_url, package_name};
use crate::emit::{Artifact, GENERATOR, deterministic_uuid};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;
use crate::ir::netlist::NetlistGraph;
use crate::verify::circuit::canonical_ground;

/// Root page grid of sheet boxes.
const SHEET_W: f64 = 36.0 * GRID;
const SHEET_H: f64 = 6.0 * GRID;
const SHEET_PITCH_X: f64 = 42.0 * GRID;
const SHEET_EXT: &str = ".kicad_sch";
const SHEET_PITCH_Y: f64 = 14.0 * GRID;

pub(crate) fn generator_mark() -> String {
    format!("(generator \"{GENERATOR}\")")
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

struct PageIds<'a> {
    design_id: &'a str,
    /// Hierarchical path of the page: `/<root>/<sheet>`.
    path: String,
}

struct PowerCtx<'a> {
    ground_net: Option<&'a str>,
    power_nets: &'a BTreeSet<&'a str>,
    pwr_seq: usize,
    used_ground: Option<String>,
    used_power: BTreeMap<String, String>,
}

fn write_power_port(
    s: &mut String,
    ids: &PageIds<'_>,
    pctx: &mut PowerCtx<'_>,
    net: &str,
    is_ground: bool,
    (lx, py): (f64, f64),
    dir: f64,
) {
    let justify = if dir < 0.0 { "right" } else { "left" };
    pctx.pwr_seq += 1;
    let pwr_ref = format!("#PWR{:04}", pctx.pwr_seq);
    let lib_id = power_lib_id(net);
    if is_ground {
        pctx.used_ground = Some(lib_id.clone());
    } else {
        pctx.used_power
            .entry(lib_id.clone())
            .or_insert_with(|| net.to_string());
    }
    let tag = format!("{}:{pwr_ref}", ids.design_id);
    let (val_x, val_y, val_hide) = if is_ground {
        (lx, py + 2.60, " (hide yes)")
    } else {
        (lx + dir * PWR_BAR_MM, py, "")
    };
    let _ = writeln!(
        s,
        "  (symbol (lib_id {}) (at {lx:.2} {py:.2} 0) (unit 1)",
        quote(&lib_id)
    );
    let _ = writeln!(
        s,
        "    (exclude_from_sim no) (in_bom no) (on_board no) (dnp no) (uuid \"{}\")",
        deterministic_uuid(&format!("pwr:{tag}:{net}"))
    );
    let _ = writeln!(
        s,
        "    (property \"Reference\" {} (at {lx:.2} {:.2} 0) (effects {} (hide yes)))",
        quote(&pwr_ref),
        py + 2.60,
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(
        s,
        "    (property \"Value\" {} (at {val_x:.2} {val_y:.2} 0) (effects {} (justify {justify}){val_hide}))",
        quote(net),
        font(PWR_TEXT_MM)
    );
    let _ = writeln!(
        s,
        "    (pin \"1\" (uuid \"{}\"))",
        deterministic_uuid(&format!("pwrpin:{tag}:1"))
    );
    let _ = writeln!(
        s,
        "    (instances (project {} (path \"{}\" (reference {}) (unit 1))))",
        quote(ids.design_id),
        ids.path,
        quote(&pwr_ref)
    );
    let _ = writeln!(s, "  )");
}

fn write_cell(
    s: &mut String,
    design: &LoadedDesign,
    ids: &PageIds<'_>,
    pctx: &mut PowerCtx<'_>,
    cell: &Cell<'_>,
) {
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
    let package = package_name(design, inst);
    let datasheet = datasheet_url(design, inst);
    let desc = inst.description.as_deref().unwrap_or("");
    let blk = inst.block.as_deref().unwrap_or("");
    let below = y + cell.reach_bottom() - GRID;
    for (key, value, py, hide) in [
        ("Reference", inst.refdes.as_str(), y - REACH_TOP + GRID, ""),
        ("Value", cell.value.as_str(), below, ""),
        ("Footprint", package, y, " (hide yes)"),
        ("Datasheet", datasheet, y, " (hide yes)"),
        ("MPN", inst.mpn.as_str(), y, " (hide yes)"),
        ("Role", inst.role.as_str(), y, " (hide yes)"),
        ("Domain", inst.domain.as_str(), y, " (hide yes)"),
        ("Block", blk, y, " (hide yes)"),
        ("Description", desc, y, " (hide yes)"),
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
            match classify_net(net, pctx.ground_net, pctx.power_nets) {
                NetKind::Ground => {
                    write_power_port(s, ids, pctx, net, true, (lx, py), dir);
                }
                NetKind::Power => {
                    write_power_port(s, ids, pctx, net, false, (lx, py), dir);
                }
                NetKind::Signal => {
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
    let netlist = NetlistGraph::compile(design);
    let ground_net = canonical_ground(&netlist);
    let power_nets: BTreeSet<&str> = design
        .manifest
        .rails
        .iter()
        .map(|r| r.id.as_str())
        .filter(|n| Some(*n) != ground_net)
        .collect();

    let pins: Vec<Vec<Pin<'_>>> = fitted.iter().map(|i| pins_of(design, i)).collect();
    let mut sheets: BTreeMap<&str, Vec<Cell<'_>>> = BTreeMap::new();
    let mut library: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (inst, pins) in fitted.iter().zip(&pins) {
        let cells = cells_of(design, inst, pins, ground_net, &power_nets);
        if let Some(first) = cells.first()
            && !library.contains_key(&first.lib_id)
        {
            let bare = bare_lib_name(&first.lib_id);
            let units = cells
                .iter()
                .map(|c| {
                    let mut s = String::new();
                    write_box_unit(&mut s, bare, c.unit, c.half_w, &c.left, &c.right);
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
            let mut pctx = PowerCtx {
                ground_net,
                power_nets: &power_nets,
                pwr_seq: 0,
                used_ground: None,
                used_power: BTreeMap::new(),
            };
            let mut body = String::new();
            for cell in page {
                write_cell(&mut body, design, &ids, &mut pctx, cell);
            }
            let used_parts: BTreeSet<&str> = page.iter().map(|c| c.lib_id.as_str()).collect();
            let mut s = page_header(design, &page_uuid, &format!("{project}: {stem}"));
            write_library(
                &mut s,
                &used_parts,
                pctx.used_ground.as_deref(),
                &pctx.used_power,
                &library,
            );
            s.push_str(&body);
            let _ = writeln!(s, ")");
            files.push(Artifact::new(format!("schematic/{stem}{SHEET_EXT}"), s));
            index.push((stem, sheet_uuid));
        }
    }
    let root = render_root(design, &root_uuid, &index)?;
    files.insert(0, Artifact::new("schematic/root.kicad_sch", root));
    Ok(files)
}
