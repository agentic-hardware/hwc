//! Paginated A3 `.kicad_sch` pages plus a block-diagram root page.
//!
//! Components show IEC/IEEE glyphs, human electrical values, datasheet links, power/ground ports,
//! inline direct horizontal wiring for local degree-2 nets, and titled functional block frames.

mod layout;
mod symbols;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::audit::sexpr::quote;
use crate::emit::schematic::layout::{
    BlockBox, Cell, PAGE_X0, PAGE_X1, PAGE_Y0, PAGE_Y1, REACH_TOP, attach_local_passives, cells_of,
    paginate_blocks, snap_up,
};
use crate::emit::schematic::symbols::{
    GRID, LABEL_MM, LibEntry, NetKind, PASSIVE_TIP, PIN_LEN, PITCH, PWR_BAR_MM, PWR_TEXT_MM, Pin,
    STUB, TEXT_MM, UnitSpec, bare_lib_name, classify_net, font, pins_of, power_lib_id,
    write_component_unit, write_library,
};
use crate::emit::values::{datasheet_url, humanize_slug, package_name};
use crate::emit::{Artifact, GENERATOR, deterministic_uuid};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;
use crate::ir::netlist::NetlistGraph;
use crate::verify::circuit::canonical_ground;

const SHEET_W: f64 = 58.0 * GRID;
const SHEET_H: f64 = 16.0 * GRID;
const SHEET_PITCH_X: f64 = 66.0 * GRID;
const SHEET_EXT: &str = ".kicad_sch";
const SHEET_PITCH_Y: f64 = 26.0 * GRID;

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
    path: String,
}

struct PowerCtx<'a> {
    ground_net: Option<&'a str>,
    power_nets: &'a BTreeSet<&'a str>,
    pwr_seq: usize,
    used_ground: Option<String>,
    used_power: BTreeMap<String, String>,
    used_parts: BTreeSet<String>,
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
        (lx, py + 2.20, " (hide yes)")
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
        py + 2.40,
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

fn emit_stub(
    s: &mut String,
    ids: &PageIds<'_>,
    pctx: &mut PowerCtx<'_>,
    tag: &str,
    pin: &Pin<'_>,
    (px, py): (f64, f64),
    dir: f64,
) {
    let Some(net) = pin.net else {
        let _ = writeln!(
            s,
            "  (no_connect (at {px:.2} {py:.2}) (uuid \"{}\"))",
            deterministic_uuid(&format!("nc:{tag}:{}", pin.id))
        );
        return;
    };
    let lx = px + dir * STUB;
    let angle = if dir < 0.0 { 180 } else { 0 };
    let justify = if dir < 0.0 { "right" } else { "left" };
    let _ = writeln!(
        s,
        "  (wire (pts (xy {px:.2} {py:.2}) (xy {lx:.2} {py:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
        deterministic_uuid(&format!("wire:{tag}:{}", pin.id))
    );
    match classify_net(net, pctx.ground_net, pctx.power_nets) {
        NetKind::Ground => write_power_port(s, ids, pctx, net, true, (lx, py), dir),
        NetKind::Power => write_power_port(s, ids, pctx, net, false, (lx, py), dir),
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

fn write_symbol_instance(
    s: &mut String,
    design: &LoadedDesign,
    ids: &PageIds<'_>,
    pctx: &mut PowerCtx<'_>,
    cell: &Cell<'_>,
    (x, y): (f64, f64),
    compact_captions: bool,
) {
    let inst = cell.inst;
    let tag = format!("{}:{}:{}", ids.design_id, inst.refdes, cell.unit);
    pctx.used_parts.insert(cell.lib_id.clone());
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
    let (ref_y, val_y, cap_mm) = if compact_captions {
        (y - 2.90, y + 2.90, 0.90)
    } else {
        (
            y - REACH_TOP + GRID,
            y + cell.reach_bottom() - GRID,
            TEXT_MM,
        )
    };
    for (key, value, py, hide) in [
        ("Reference", inst.refdes.as_str(), ref_y, ""),
        ("Value", cell.value.as_str(), val_y, ""),
        ("Footprint", package_name(design, inst), y, " (hide yes)"),
        ("Datasheet", datasheet_url(design, inst), y, " (hide yes)"),
        ("MPN", inst.mpn.as_str(), y, " (hide yes)"),
        ("Role", inst.role.as_str(), y, " (hide yes)"),
        ("Domain", inst.domain.as_str(), y, " (hide yes)"),
        (
            "Block",
            inst.block.as_deref().unwrap_or(""),
            y,
            " (hide yes)",
        ),
        (
            "Description",
            inst.description.as_deref().unwrap_or(""),
            y,
            " (hide yes)",
        ),
    ] {
        let _ = writeln!(
            s,
            "    (property \"{key}\" {} (at {x:.2} {py:.2} 0) (effects {}{hide}))",
            quote(value),
            font(cap_mm)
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
}

fn ensure_cell_library(library: &mut BTreeMap<String, LibEntry>, cell: &Cell<'_>) {
    if library.contains_key(&cell.lib_id) {
        return;
    }
    let bare = bare_lib_name(&cell.lib_id);
    let mut unit_s = String::new();
    write_component_unit(
        &mut unit_s,
        &UnitSpec {
            bare,
            unit: cell.unit,
            glyph: cell.glyph,
            half_w: cell.half_w,
            left: &cell.left,
            right: &cell.right,
            flip: cell.flip,
        },
    );
    library.insert(
        cell.lib_id.clone(),
        LibEntry {
            hide_names: cell.glyph.hide_pin_names(),
            units: vec![unit_s],
        },
    );
}

fn write_cell(
    s: &mut String,
    design: &LoadedDesign,
    ids: &PageIds<'_>,
    pctx: &mut PowerCtx<'_>,
    library: &mut BTreeMap<String, LibEntry>,
    cell: &Cell<'_>,
) {
    let (x, y) = cell.at;
    let tag = format!("{}:{}:{}", ids.design_id, cell.inst.refdes, cell.unit);
    write_symbol_instance(s, design, ids, pctx, cell, (x, y), false);
    let reach = cell.half_w + PIN_LEN;
    for (side, is_left, dir) in [(&cell.left, true, -1.0), (&cell.right, false, 1.0)] {
        for (row, pin) in side.iter().enumerate() {
            let py = y + row as f64 * PITCH;
            let px = x + dir * reach;
            if let Some(att) = cell
                .attached
                .iter()
                .find(|a| a.is_left == is_left && a.row == row)
            {
                let near_x = px + dir * att.wire_len;
                let mid_x = (px + near_x) / 2.0;
                let p_x = near_x + dir * PASSIVE_TIP;
                // Two segments meet at the label anchor so endpoint-based net readers join them.
                let _ = writeln!(
                    s,
                    "  (wire (pts (xy {px:.2} {py:.2}) (xy {mid_x:.2} {py:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
                    deterministic_uuid(&format!("dwire1:{tag}:{}", pin.id))
                );
                let _ = writeln!(
                    s,
                    "  (wire (pts (xy {mid_x:.2} {py:.2}) (xy {near_x:.2} {py:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
                    deterministic_uuid(&format!("dwire2:{tag}:{}", pin.id))
                );
                let _ = writeln!(
                    s,
                    "  (label {} (at {mid_x:.2} {py:.2} 0) (effects {} (justify center bottom)) (uuid \"{}\"))",
                    quote(att.local_net),
                    font(0.85),
                    deterministic_uuid(&format!("ilabel:{tag}:{}", pin.id))
                );
                ensure_cell_library(library, &att.cell);
                write_symbol_instance(s, design, ids, pctx, &att.cell, (p_x, py), true);
                let far_pin = if is_left {
                    att.cell.left.first()
                } else {
                    att.cell.right.first()
                };
                if let Some(fp) = far_pin {
                    let far_x = p_x + dir * PASSIVE_TIP;
                    let ptag = format!("{}:{}:1", ids.design_id, att.cell.inst.refdes);
                    emit_stub(s, ids, pctx, &ptag, fp, (far_x, py), dir);
                }
            } else {
                emit_stub(s, ids, pctx, &tag, pin, (px, py), dir);
            }
        }
    }
}

fn write_block_frame(s: &mut String, design_id: &str, blk: &BlockBox<'_>) {
    let (x0, y0, x1, y1) = blk.rect;
    let _ = writeln!(
        s,
        "  (rectangle (start {x0:.2} {y0:.2}) (end {x1:.2} {y1:.2}) (stroke (width 0.25) (type dash) (color 120 128 140 1.0)) (fill (type none)) (uuid \"{}\"))",
        deterministic_uuid(&format!("blk:{design_id}:{}:{x0:.1}:{y0:.1}", blk.title))
    );
    let _ = writeln!(
        s,
        "  (text {} (at {:.2} {:.2} 0) (effects {} (justify left top)) (uuid \"{}\"))",
        quote(&blk.title),
        x0 + GRID,
        y0 + GRID,
        font(1.80),
        deterministic_uuid(&format!("blkt:{design_id}:{}:{x0:.1}:{y0:.1}", blk.title))
    );
}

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

struct RootSheetInfo {
    stem: String,
    uuid: String,
    parts: usize,
    blocks: usize,
    rails_note: String,
}

fn render_root(
    design: &LoadedDesign,
    root_uuid: &str,
    pages: &[RootSheetInfo],
) -> Result<String, String> {
    let widest = pages
        .iter()
        .map(|p| {
            let file = p.stem.chars().count() + SHEET_EXT.len();
            (p.stem.chars().count() as f64 * TEXT_MM).max(file as f64 * LABEL_MM)
        })
        .fold(SHEET_W, f64::max);
    let pitch_x = snap_up(widest + 4.0 * GRID, GRID).max(SHEET_PITCH_X);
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
    for (i, info) in pages.iter().enumerate() {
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
        let _ = writeln!(s, "    (uuid \"{}\")", info.uuid);
        let _ = writeln!(
            s,
            "    (property \"Sheetname\" {} (at {x:.2} {:.2} 0) (effects {} (justify left bottom)))",
            quote(&info.stem),
            y - 0.7,
            font(TEXT_MM)
        );
        let _ = writeln!(
            s,
            "    (property \"Sheetfile\" {} (at {x:.2} {:.2} 0) (effects {} (justify left top)))",
            quote(&format!("{}{SHEET_EXT}", info.stem)),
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
        let part_word = if info.parts == 1 { "part" } else { "parts" };
        let block_word = if info.blocks == 1 { "block" } else { "blocks" };
        let summary = format!(
            "{} ({} {part_word}, {} {block_word})",
            humanize_slug(&info.stem),
            info.parts,
            info.blocks
        );
        let _ = writeln!(
            s,
            "  (text {} (at {:.2} {:.2} 0) (effects {} (justify left top)) (uuid \"{}\"))",
            quote(&summary),
            x + 1.5,
            y + 2.0,
            font(1.10),
            deterministic_uuid(&format!("rootsum:{project}:{}", info.stem))
        );
        if !info.rails_note.is_empty() {
            let _ = writeln!(
                s,
                "  (text {} (at {:.2} {:.2} 0) (effects {} (justify left top)) (uuid \"{}\"))",
                quote(&info.rails_note),
                x + 1.5,
                y + 6.5,
                font(0.95),
                deterministic_uuid(&format!("rootrails:{project}:{}", info.stem))
            );
        }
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
    let net_degree: BTreeMap<&str, usize> = netlist
        .nets
        .iter()
        .map(|(n, eps)| (n.as_str(), eps.len()))
        .collect();

    let pins: Vec<Vec<Pin<'_>>> = fitted.iter().map(|i| pins_of(design, i)).collect();
    let mut sheets: BTreeMap<&str, BTreeMap<String, Vec<Cell<'_>>>> = BTreeMap::new();
    let mut library: BTreeMap<String, LibEntry> = BTreeMap::new();
    for (inst, pins) in fitted.iter().zip(&pins) {
        let cells = cells_of(design, inst, pins, ground_net, &power_nets, false);
        if let Some(first) = cells.first()
            && !library.contains_key(&first.lib_id)
        {
            let bare = bare_lib_name(&first.lib_id);
            let units = cells
                .iter()
                .map(|c| {
                    let mut u = String::new();
                    write_component_unit(
                        &mut u,
                        &UnitSpec {
                            bare,
                            unit: c.unit,
                            glyph: c.glyph,
                            half_w: c.half_w,
                            left: &c.left,
                            right: &c.right,
                            flip: false,
                        },
                    );
                    u
                })
                .collect();
            library.insert(
                first.lib_id.clone(),
                LibEntry {
                    hide_names: first.glyph.hide_pin_names(),
                    units,
                },
            );
        }
        let sheet_name = inst.sheet.as_deref().unwrap_or("main");
        let block_name = inst
            .block
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(sheet_name)
            .to_string();
        sheets
            .entry(sheet_name)
            .or_default()
            .entry(block_name)
            .or_default()
            .extend(cells);
    }

    let root_uuid = deterministic_uuid(&format!("sch:{project}"));
    let mut used = BTreeSet::from(["root".to_string()]);
    let mut index: Vec<RootSheetInfo> = Vec::new();
    let mut files: Vec<Artifact> = Vec::new();
    for (sheet, block_map) in sheets {
        let clustered: Vec<(String, Vec<Cell<'_>>)> = block_map
            .into_iter()
            .map(|(bname, cells)| {
                let c = attach_local_passives(design, cells, &net_degree, ground_net, &power_nets);
                (bname, c)
            })
            .collect();
        for (n, page) in paginate_blocks(sheet, clustered)?.iter().enumerate() {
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
                used_parts: BTreeSet::new(),
            };
            let mut body = String::new();
            let mut parts_on_page = 0usize;
            for blk in page {
                write_block_frame(&mut body, project, blk);
                for cell in &blk.cells {
                    parts_on_page += 1 + cell.attached.len();
                    write_cell(&mut body, design, &ids, &mut pctx, &mut library, cell);
                }
            }
            let used_refs: BTreeSet<&str> = pctx.used_parts.iter().map(String::as_str).collect();
            let mut s = page_header(design, &page_uuid, &format!("{project}: {stem}"));
            write_library(
                &mut s,
                &used_refs,
                pctx.used_ground.as_deref(),
                &pctx.used_power,
                &library,
            );
            s.push_str(&body);
            let _ = writeln!(s, ")");
            files.push(Artifact::new(format!("schematic/{stem}{SHEET_EXT}"), s));
            let rails: Vec<&str> = pctx
                .used_power
                .values()
                .map(String::as_str)
                .take(3)
                .collect();
            let rails_note = if rails.is_empty() {
                String::new()
            } else {
                format!("Rails: {}", rails.join(", "))
            };
            index.push(RootSheetInfo {
                stem,
                uuid: sheet_uuid,
                parts: parts_on_page,
                blocks: page.len(),
                rails_note,
            });
        }
    }
    let root = render_root(design, &root_uuid, &index)?;
    files.insert(0, Artifact::new("schematic/root.kicad_sch", root));
    Ok(files)
}
