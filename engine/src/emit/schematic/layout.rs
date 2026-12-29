//! Cell sizing, inline local 2-pin wiring, block framing, and A3 pagination.

use std::collections::{BTreeMap, BTreeSet};

use crate::audit::kicad_sch::label_width_mm;
use crate::emit::schematic::symbols::{
    GND_REACH_MM, GRID, GlyphKind, LABEL_MM, NetKind, PASSIVE_HALF_W, PASSIVE_TIP, PIN_LEN, PITCH,
    PWR_BAR_MM, PWR_TEXT_MM, Pin, STUB, TEXT_MM, UNIT_MAX_PINS, classify_net, glyph_for,
    part_lib_id, split_pins,
};
use crate::emit::values::{human_value, humanize_slug, natural_key};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;

/// Cells stay inside this area, clear of the frame and of the title block below it.
pub(crate) const PAGE_X0: f64 = 11.0 * GRID;
pub(crate) const PAGE_Y0: f64 = 11.0 * GRID;
pub(crate) const PAGE_X1: f64 = 320.0 * GRID;
pub(crate) const PAGE_Y1: f64 = 196.0 * GRID;
pub(crate) const GUTTER: f64 = PITCH;
pub(crate) const REACH_TOP: f64 = 2.0 * PITCH;
pub(crate) const DIRECT_WIRE_MIN: f64 = 4.0 * GRID;
pub(crate) const BLOCK_PAD_X: f64 = PITCH;
pub(crate) const BLOCK_PAD_TOP: f64 = 3.0 * PITCH;
pub(crate) const BLOCK_PAD_BOT: f64 = PITCH;
pub(crate) const BLOCK_GAP: f64 = 2.0 * PITCH;

/// A two-pin horizontal part wired directly inline onto a host component pin.
pub(crate) struct AttachedPassive<'a> {
    pub is_left: bool,
    pub row: usize,
    pub wire_len: f64,
    pub local_net: &'a str,
    pub cell: Cell<'a>,
}

/// One drawable unit of a component, optionally owning inline local two-pin parts.
pub(crate) struct Cell<'a> {
    pub inst: &'a Instance,
    pub value: String,
    pub unit: usize,
    pub glyph: GlyphKind,
    pub flip: bool,
    pub lib_id: String,
    pub left: Vec<&'a Pin<'a>>,
    pub right: Vec<&'a Pin<'a>>,
    pub half_w: f64,
    /// Own reach (excluding attached passives) and total cluster reach.
    pub reach_left: f64,
    pub reach_right: f64,
    pub attached: Vec<AttachedPassive<'a>>,
    pub at: (f64, f64),
}

impl Cell<'_> {
    pub fn rows(&self) -> usize {
        self.left.len().max(self.right.len()).max(1)
    }

    pub fn reach_bottom(&self) -> f64 {
        (self.rows() - 1) as f64 * PITCH + REACH_TOP
    }

    pub fn width(&self) -> f64 {
        self.reach_left + self.reach_right
    }

    pub fn height(&self) -> f64 {
        REACH_TOP + self.reach_bottom()
    }
}

pub(crate) struct BlockBox<'a> {
    pub title: String,
    pub rect: (f64, f64, f64, f64),
    pub cells: Vec<Cell<'a>>,
}

pub(crate) fn snap_up(v: f64, step: f64) -> f64 {
    (v / step - 1e-9).ceil() * step
}

pub(crate) fn stub_reach(net: &str, ground_net: Option<&str>, power_nets: &BTreeSet<&str>) -> f64 {
    match classify_net(net, ground_net, power_nets) {
        NetKind::Ground => STUB + GND_REACH_MM,
        NetKind::Power => STUB + PWR_BAR_MM + net.chars().count() as f64 * PWR_TEXT_MM + GRID,
        NetKind::Signal => STUB + label_width_mm(net, LABEL_MM),
    }
}

fn pin_stub_reach(
    pin: Option<&Pin<'_>>,
    ground_net: Option<&str>,
    power_nets: &BTreeSet<&str>,
) -> f64 {
    pin.and_then(|p| p.net)
        .map_or(GRID, |n| stub_reach(n, ground_net, power_nets))
}

pub(crate) fn cells_of<'a>(
    design: &'a LoadedDesign,
    inst: &'a Instance,
    pins: &'a [Pin<'a>],
    ground_net: Option<&str>,
    power_nets: &BTreeSet<&str>,
    flip_two_pin: bool,
) -> Vec<Cell<'a>> {
    let model = design.model_for(inst);
    let glyph = glyph_for(model, pins.len());
    let value = human_value(design, inst);
    let text_w = |s: &str, mm: f64| s.chars().count() as f64 * mm;
    let name_w = |side: &[&Pin<'_>]| {
        if glyph.hide_pin_names() {
            0.0
        } else {
            side.iter()
                .map(|p| text_w(p.name, LABEL_MM))
                .fold(0.0, f64::max)
        }
    };
    let label_w = |side: &[&Pin<'_>]| {
        side.iter()
            .map(|p| pin_stub_reach(Some(p), ground_net, power_nets))
            .fold(0.0, f64::max)
    };
    let caption = text_w(&inst.refdes, TEXT_MM).max(text_w(&value, TEXT_MM)) / 2.0;
    let chunks: Vec<&[Pin<'_>]> = if pins.is_empty() {
        vec![pins]
    } else {
        pins.chunks(UNIT_MAX_PINS).collect()
    };
    chunks
        .into_iter()
        .enumerate()
        .map(|(u, chunk)| {
            let (left, right) = split_pins(model, chunk, flip_two_pin);
            let id = part_lib_id(inst, glyph, &left, &right);
            let half_w = if glyph.is_two_pin_horizontal() {
                PASSIVE_HALF_W
            } else {
                snap_up((name_w(&left) + name_w(&right) + 2.0 * PITCH) / 2.0, GRID).max(
                    if glyph == GlyphKind::Mosfet3 {
                        PASSIVE_HALF_W
                    } else {
                        2.0 * GRID
                    },
                )
            };
            let side = |has: bool, w: f64| {
                if has { half_w + PIN_LEN + w } else { half_w }
            };
            Cell {
                inst,
                value: value.clone(),
                unit: u + 1,
                glyph,
                flip: flip_two_pin,
                lib_id: id,
                reach_left: snap_up(side(!left.is_empty(), label_w(&left)).max(caption), GRID),
                reach_right: snap_up(side(!right.is_empty(), label_w(&right)).max(caption), GRID),
                left,
                right,
                half_w,
                attached: Vec::new(),
                at: (0.0, 0.0),
            }
        })
        .collect()
}

/// Pair eligible local degree-2 passives directly onto host IC pins inside the same block.
pub(crate) fn attach_local_passives<'a>(
    design: &'a LoadedDesign,
    cells: Vec<Cell<'a>>,
    net_degree: &BTreeMap<&'a str, usize>,
    ground_net: Option<&'a str>,
    power_nets: &BTreeSet<&'a str>,
) -> Vec<Cell<'a>> {
    // Only attach passives to multi-pin hosts within the same block.
    let mut hosts: Vec<Cell<'a>> = Vec::new();
    let mut candidates: Vec<Cell<'a>> = Vec::new();
    for cell in cells {
        if cell.glyph.is_two_pin_horizontal() && cell.unit == 1 {
            candidates.push(cell);
        } else {
            hosts.push(cell);
        }
    }
    if hosts.is_empty() {
        hosts.extend(candidates);
        return hosts;
    }

    // Track claimed local degree-2 nets and last attached row per (host_idx, is_left).
    let mut taken_cand: Vec<bool> = vec![false; candidates.len()];
    let mut last_row: BTreeMap<(usize, bool), usize> = BTreeMap::new();
    let mut host_pin_used: BTreeSet<(usize, bool, usize)> = BTreeSet::new();

    for (hi, host) in hosts.iter_mut().enumerate() {
        for is_left in [true, false] {
            let side = if is_left { &host.left } else { &host.right };
            let pin_reach = host.half_w + PIN_LEN;
            for (row, pin) in side.iter().enumerate() {
                let Some(net) = pin.net else { continue };
                if classify_net(net, ground_net, power_nets) != NetKind::Signal {
                    continue;
                }
                if net_degree.get(net).copied().unwrap_or(0) != 2 {
                    continue;
                }
                if let Some(&prev) = last_row.get(&(hi, is_left))
                    && row < prev + 3
                {
                    continue;
                }
                // Find a candidate passive sharing this exact local net.
                let found = candidates.iter().enumerate().find(|(ci, cand)| {
                    !taken_cand[*ci]
                        && (cand.left.first().and_then(|p| p.net) == Some(net)
                            || cand.right.first().and_then(|p| p.net) == Some(net))
                });
                let Some((ci, _)) = found else { continue };
                let cand = &candidates[ci];
                let shared_on_left = cand.left.first().and_then(|p| p.net) == Some(net);
                // Orient so the shared pin faces the host (on right when host is left, etc.).
                let want_flip = if is_left {
                    shared_on_left
                } else {
                    !shared_on_left
                };
                let (p_left, p_right) = if want_flip {
                    (cand.right.clone(), cand.left.clone())
                } else {
                    (cand.left.clone(), cand.right.clone())
                };
                let new_lib = part_lib_id(cand.inst, cand.glyph, &p_left, &p_right);
                let far_pin = if is_left {
                    p_left.first().copied()
                } else {
                    p_right.first().copied()
                };
                let far_reach = pin_stub_reach(far_pin, ground_net, power_nets);
                let label_w = net.chars().count() as f64 * 0.90 + GRID;
                // Keep passive clear of neighboring unattached labels/power ports on rows r-1, r+1.
                let mut neigh_w = 0.0f64;
                for nr in [row.checked_sub(1), row.checked_add(1)]
                    .into_iter()
                    .flatten()
                {
                    if let Some(np) = side.get(nr)
                        && !host_pin_used.contains(&(hi, is_left, nr))
                    {
                        neigh_w = neigh_w.max(pin_stub_reach(Some(np), ground_net, power_nets));
                    }
                }
                let wire_len = snap_up(neigh_w.max(label_w).max(DIRECT_WIRE_MIN), GRID);
                let ext = wire_len + 2.0 * PASSIVE_TIP + far_reach;
                let cur_reach = if is_left {
                    host.reach_left
                } else {
                    host.reach_right
                };
                let proposed_total = pin_reach
                    + ext
                    + if is_left {
                        host.reach_right
                    } else {
                        host.reach_left
                    };
                if proposed_total > (PAGE_X1 - PAGE_X0) - 2.0 * BLOCK_PAD_X {
                    continue;
                }
                let p_cell = Cell {
                    inst: cand.inst,
                    value: cand.value.clone(),
                    unit: 1,
                    glyph: cand.glyph,
                    flip: want_flip,
                    lib_id: new_lib,
                    left: p_left,
                    right: p_right,
                    half_w: PASSIVE_HALF_W,
                    reach_left: PASSIVE_TIP,
                    reach_right: PASSIVE_TIP,
                    attached: Vec::new(),
                    at: (0.0, 0.0),
                };
                // Recompute passive reach cleanly if caption is wider than body.
                let _ = design;
                let _ = cur_reach;
                taken_cand[ci] = true;
                host_pin_used.insert((hi, is_left, row));
                last_row.insert((hi, is_left), row);
                if is_left {
                    host.reach_left = host.reach_left.max(snap_up(pin_reach + ext, GRID));
                } else {
                    host.reach_right = host.reach_right.max(snap_up(pin_reach + ext, GRID));
                }
                host.attached.push(AttachedPassive {
                    is_left,
                    row,
                    wire_len,
                    local_net: net,
                    cell: p_cell,
                });
            }
        }
    }

    for (ci, cand) in candidates.into_iter().enumerate() {
        if !taken_cand[ci] {
            hosts.push(cand);
        }
    }
    hosts
}

struct Shelf {
    y: f64,
    height: f64,
    next_x: f64,
}

/// Pack cells within one or more bounded blocks, emitting framed `BlockBox` groups per A3 page.
pub(crate) fn paginate_blocks<'a>(
    sheet: &str,
    mut blocks: Vec<(String, Vec<Cell<'a>>)>,
) -> Result<Vec<Vec<BlockBox<'a>>>, String> {
    let inner_max_w = (PAGE_X1 - PAGE_X0) - 2.0 * BLOCK_PAD_X;
    let inner_max_h = (PAGE_Y1 - PAGE_Y0) - BLOCK_PAD_TOP - BLOCK_PAD_BOT;

    // Sort blocks by largest cluster height descending, then name.
    blocks.sort_by(|a, b| {
        let ha = a.1.iter().map(Cell::height).fold(0.0, f64::max);
        let hb = b.1.iter().map(Cell::height).fold(0.0, f64::max);
        hb.total_cmp(&ha).then_with(|| a.0.cmp(&b.0))
    });

    // Build block chunks that fit cleanly inside a single page.
    let mut ready_blocks: Vec<(String, Vec<Cell<'a>>, f64, f64)> = Vec::new();
    for (raw_name, mut cells) in blocks {
        cells.sort_by(|a, b| {
            b.height()
                .total_cmp(&a.height())
                .then_with(|| natural_key(&a.inst.refdes).cmp(&natural_key(&b.inst.refdes)))
                .then_with(|| a.unit.cmp(&b.unit))
        });
        let label = humanize_slug(&raw_name);
        let min_title_w = label.chars().count() as f64 * TEXT_MM + PITCH;
        let mut part_idx = 0usize;
        let mut cur: Vec<Cell<'a>> = Vec::new();
        let mut shelves: Vec<Shelf> = Vec::new();
        let mut next_y = 0.0f64;
        let mut max_w = min_title_w;

        let flush = |cur: &mut Vec<Cell<'a>>,
                     shelves: &mut Vec<Shelf>,
                     next_y: &mut f64,
                     max_w: &mut f64,
                     part_idx: &mut usize,
                     ready: &mut Vec<(String, Vec<Cell<'a>>, f64, f64)>| {
            if cur.is_empty() {
                return;
            }
            let h = (*next_y - GUTTER).max(0.0);
            let title = if *part_idx == 0 {
                label.clone()
            } else {
                format!("{label} (cont. {})", *part_idx + 1)
            };
            let w = (*max_w).max(title.chars().count() as f64 * TEXT_MM + PITCH);
            ready.push((
                title,
                std::mem::take(cur),
                w + 2.0 * BLOCK_PAD_X,
                h + BLOCK_PAD_TOP + BLOCK_PAD_BOT,
            ));
            shelves.clear();
            *next_y = 0.0;
            *max_w = min_title_w;
            *part_idx += 1;
        };

        for mut cell in cells {
            let (w, h) = (cell.width(), cell.height());
            if w > inner_max_w || h > inner_max_h {
                return Err(format!(
                    "{} on sheet `{sheet}` needs {w:.0} x {h:.0} mm, more than one A3 page",
                    cell.inst.refdes
                ));
            }
            let fit = shelves
                .iter()
                .position(|s| s.height >= h - 1e-6 && s.next_x + w <= inner_max_w + 1e-6);
            let idx = match fit {
                Some(i) => i,
                None => {
                    if !cur.is_empty() && next_y + h > inner_max_h + 1e-6 {
                        flush(
                            &mut cur,
                            &mut shelves,
                            &mut next_y,
                            &mut max_w,
                            &mut part_idx,
                            &mut ready_blocks,
                        );
                    }
                    shelves.push(Shelf {
                        y: next_y,
                        height: h,
                        next_x: 0.0,
                    });
                    next_y += h + GUTTER;
                    shelves.len() - 1
                }
            };
            let shelf = &mut shelves[idx];
            cell.at = (shelf.next_x + cell.reach_left, shelf.y + REACH_TOP);
            shelf.next_x += w + GUTTER;
            max_w = max_w.max(shelf.next_x - GUTTER);
            cur.push(cell);
        }
        flush(
            &mut cur,
            &mut shelves,
            &mut next_y,
            &mut max_w,
            &mut part_idx,
            &mut ready_blocks,
        );
    }

    // Place ready blocks onto A3 pages using shelf packing.
    let mut pages: Vec<Vec<BlockBox<'a>>> = Vec::new();
    let mut shelves: Vec<(usize, Shelf)> = Vec::new();
    let mut next_y = PAGE_Y1;
    for (title, mut cells, bw, bh) in ready_blocks {
        let fit = shelves
            .iter()
            .position(|(_, s)| s.height >= bh - 1e-6 && s.next_x + bw <= PAGE_X1 + 1e-6);
        let idx = match fit {
            Some(i) => i,
            None => {
                if pages.is_empty() || next_y + bh > PAGE_Y1 + 1e-6 {
                    pages.push(Vec::new());
                    next_y = PAGE_Y0;
                }
                shelves.push((
                    pages.len() - 1,
                    Shelf {
                        y: next_y,
                        height: bh,
                        next_x: PAGE_X0,
                    },
                ));
                next_y += bh + BLOCK_GAP;
                shelves.len() - 1
            }
        };
        let (page_idx, shelf) = &mut shelves[idx];
        let (bx, by) = (shelf.next_x, shelf.y);
        shelf.next_x += bw + BLOCK_GAP;
        for c in &mut cells {
            c.at.0 += bx + BLOCK_PAD_X;
            c.at.1 += by + BLOCK_PAD_TOP;
        }
        pages[*page_idx].push(BlockBox {
            title,
            rect: (bx, by, bx + bw, by + bh),
            cells,
        });
    }
    Ok(pages)
}
