//! Cell sizing and shelf pagination for landscape A3 schematic pages.

use std::collections::BTreeSet;

use crate::audit::kicad_sch::label_width_mm;
use crate::emit::schematic::symbols::{
    GND_REACH_MM, GRID, LABEL_MM, NetKind, PIN_LEN, PITCH, PWR_BAR_MM, PWR_TEXT_MM, Pin,
    SINGLE_COLUMN_MAX, STUB, TEXT_MM, UNIT_MAX_PINS, classify_net, part_lib_id,
};
use crate::emit::values::{human_value, natural_key};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;

/// Cells stay inside this area, clear of the frame and of the title block below it.
pub(crate) const PAGE_X0: f64 = 11.0 * GRID;
pub(crate) const PAGE_Y0: f64 = 11.0 * GRID;
pub(crate) const PAGE_X1: f64 = 320.0 * GRID;
pub(crate) const PAGE_Y1: f64 = 196.0 * GRID;
pub(crate) const GUTTER: f64 = PITCH;
/// Room above the first pin row for the box edge and the reference text.
pub(crate) const REACH_TOP: f64 = 2.0 * PITCH;

/// One drawable unit of a component.
pub(crate) struct Cell<'a> {
    pub inst: &'a Instance,
    pub value: String,
    pub unit: usize,
    pub lib_id: String,
    pub left: Vec<&'a Pin<'a>>,
    pub right: Vec<&'a Pin<'a>>,
    pub half_w: f64,
    /// Reach from the origin, which is the box centre at the first pin row.
    pub reach_left: f64,
    pub reach_right: f64,
    /// Origin on the page, set by the packer.
    pub at: (f64, f64),
}

impl Cell<'_> {
    pub fn rows(&self) -> usize {
        self.left.len().max(1)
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

pub(crate) fn snap_up(v: f64, step: f64) -> f64 {
    (v / step - 1e-9).ceil() * step
}

fn stub_reach(net: &str, ground_net: Option<&str>, power_nets: &BTreeSet<&str>) -> f64 {
    match classify_net(net, ground_net, power_nets) {
        NetKind::Ground => STUB + GND_REACH_MM,
        NetKind::Power => STUB + PWR_BAR_MM + net.chars().count() as f64 * PWR_TEXT_MM + GRID,
        NetKind::Signal => STUB + label_width_mm(net, LABEL_MM),
    }
}

pub(crate) fn cells_of<'a>(
    design: &'a LoadedDesign,
    inst: &'a Instance,
    pins: &'a [Pin<'a>],
    ground_net: Option<&str>,
    power_nets: &BTreeSet<&str>,
) -> Vec<Cell<'a>> {
    let id = part_lib_id(inst, pins);
    let value = human_value(design, inst);
    let dual = pins.len() > SINGLE_COLUMN_MAX;
    let text_w = |s: &str, mm: f64| s.chars().count() as f64 * mm;
    let name_w = |side: &[&Pin<'_>]| {
        side.iter()
            .map(|p| text_w(p.name, LABEL_MM))
            .fold(0.0, f64::max)
    };
    let label_w = |side: &[&Pin<'_>]| {
        side.iter()
            .map(|p| {
                p.net
                    .map_or(GRID, |n| stub_reach(n, ground_net, power_nets))
            })
            .fold(0.0, f64::max)
    };
    let caption = text_w(&inst.refdes, TEXT_MM).max(text_w(&value, TEXT_MM)) / 2.0;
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
                value: value.clone(),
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
pub(crate) fn paginate<'a>(
    sheet: &str,
    mut cells: Vec<Cell<'a>>,
) -> Result<Vec<Vec<Cell<'a>>>, String> {
    cells.sort_by(|a, b| {
        b.height()
            .total_cmp(&a.height())
            .then_with(|| natural_key(&a.inst.refdes).cmp(&natural_key(&b.inst.refdes)))
            .then_with(|| a.unit.cmp(&b.unit))
    });
    let mut shelves: Vec<Shelf> = Vec::new();
    let mut pages: Vec<Vec<Cell<'a>>> = Vec::new();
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
