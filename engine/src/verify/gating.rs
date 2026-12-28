//! Default-open gates: shared boot-flash multiplexing and external USB data.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::isolation::{at, is_foreign_pin};
use crate::verify::logic::{Level, LogicSim, channel_flow};
use crate::verify::power_safety::connector_nodes;
use crate::verify::reach::{Reach, ReachMap, Scope};
use crate::verify::supplies::PowerTree;

/// Every SPI line of a shared memory or secure element has at most one possible driver besides
/// the device itself, and untrusted silicon cannot steer the multiplexer.
pub(super) fn check_shared_flash(
    ckt: &Circuit<'_>,
    graph: &Reach<'_, '_>,
    influence: &ReachMap,
) -> Vec<Diagnostic> {
    let broken = |msg: String, part: usize, node: Node| {
        Diagnostic::error("ROT_BOOTCHAIN_BROKEN", msg).with_location(at(ckt, Some(part), node))
    };
    let mut errs = Vec::new();
    let mut muxes: BTreeSet<usize> = BTreeSet::new();
    let mut lines: BTreeSet<Node> = BTreeSet::new();
    for i in 0..ckt.parts.len() {
        if let Some(DeviceModel::Ic { spi_pins, .. }) = ckt.parts[i].model {
            lines.extend(ckt.pin_nodes(i, spi_pins));
        }
    }
    for &node in lines.iter().filter(|n| !ckt.is_gnd(**n)) {
        let mut drivers: BTreeSet<usize> = BTreeSet::new();
        for e in &ckt.eps[node] {
            let drives = match ckt.parts[e.part].model {
                Some(DeviceModel::Isolator { channels, .. }) => {
                    let into = channels.iter().enumerate().any(|(i, c)| {
                        let (ab, ba) = channel_flow(ckt, e.part, i, c);
                        (c.b == e.pin && ab) || (c.a == e.pin && ba)
                    });
                    if into {
                        muxes.insert(e.part);
                    }
                    into
                }
                Some(DeviceModel::Mcu { .. }) => true,
                Some(DeviceModel::LogicGate { out_pins, .. }) => {
                    out_pins.iter().any(|p| p == e.pin)
                }
                Some(DeviceModel::Connector { .. }) => is_foreign_pin(ckt, e.part, e.dir),
                _ => false,
            };
            if drives {
                drivers.insert(e.part);
            }
        }
        if drivers.len() > 1 {
            let names: Vec<&str> = drivers.iter().map(|p| ckt.refdes(*p)).collect();
            let first = drivers.first().copied().unwrap_or_default();
            errs.push(broken(
                format!(
                    "SPI line `{}` has several drivers: {names:?}",
                    ckt.label(node)
                ),
                first,
                node,
            ));
        }
    }
    for mux in muxes {
        let inst = ckt.parts[mux].inst;
        if inst.prop_f64("t_open_bbm_ns").is_some_and(|t| t <= 0.0) {
            errs.push(Diagnostic::error(
                "ROT_BOOTCHAIN_BROKEN",
                format!("{} has no break-before-make time", inst.refdes),
            ));
        }
        let Some(DeviceModel::Isolator {
            en_pin, sel_pin, ..
        }) = ckt.parts[mux].model
        else {
            continue;
        };
        for pin in [en_pin, sel_pin].into_iter().flatten() {
            if let Some(node) = ckt.pin_node(mux, pin).filter(|n| influence.contains_key(n)) {
                errs.push(broken(
                    format!(
                        "untrusted silicon steers {}.{pin}: {}",
                        inst.refdes,
                        graph.path(influence, node)
                    ),
                    mux,
                    node,
                ));
            }
        }
    }
    errs
}

/// USB 2 and SuperSpeed data pins of a connector, such as `DP1`, `DN2`, `D+`, or `SSTXP1`.
fn is_usb_data(name: &str) -> bool {
    let base = name
        .trim_start_matches("USB_")
        .trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "DP" | "DN" | "DM" | "D+" | "D-" | "D_P" | "D_N")
        || ["SSTX", "SSRX", "TX", "RX"]
            .iter()
            .any(|p| base.starts_with(p))
}

/// External USB data must meet a switch that stays open until trusted firmware closes it.
pub(super) fn check_usb_gate(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    graph: &Reach<'_, '_>,
    influence: &ReachMap,
) -> Vec<Diagnostic> {
    let bad = |msg: String, part: usize, node: Node| {
        Diagnostic::error("USB_BADUSB_UNPROTECTED", msg).with_location(at(ckt, Some(part), node))
    };
    let sim = LogicSim {
        ckt,
        supply_nodes: &tree.supply_nodes,
        powered: tree.live.clone(),
        poles: BTreeMap::new(),
        released: true,
    };
    let mut errs = Vec::new();
    let mut gates: BTreeSet<usize> = BTreeSet::new();
    let starts = connector_nodes(ckt, is_usb_data);
    // Protection parts pass data through, so follow conduction before judging what is attached.
    let reached = graph.search(starts, Scope::Conduction);
    for &node in reached.keys() {
        for e in &ckt.eps[node] {
            let part = ckt.parts[e.part];
            match part.model {
                Some(DeviceModel::Isolator { .. }) => {
                    gates.insert(e.part);
                }
                Some(
                    DeviceModel::Connector {
                        is_external: true, ..
                    }
                    | DeviceModel::ProtectionIc { .. },
                ) => {}
                _ if part.is_passive() => {}
                _ => errs.push(bad(
                    format!(
                        "external USB data reaches {}.{} with no data gate",
                        ckt.refdes(e.part),
                        e.pin
                    ),
                    e.part,
                    node,
                )),
            }
        }
    }
    for gate in gates {
        let Some(DeviceModel::Isolator { en_pin, .. }) = ckt.parts[gate].model else {
            continue;
        };
        let Some(node) = en_pin.as_ref().and_then(|p| ckt.pin_node(gate, p)) else {
            errs.push(Diagnostic::error(
                "USB_BADUSB_UNPROTECTED",
                format!("USB data gate {} has no enable pin", ckt.refdes(gate)),
            ));
            continue;
        };
        if sim.isolator_state(gate) != Level::Low {
            errs.push(bad(
                format!("USB data gate {} is not open by default", ckt.refdes(gate)),
                gate,
                node,
            ));
        }
        if influence.contains_key(&node) {
            errs.push(bad(
                format!(
                    "untrusted silicon can close USB data gate {}: {}",
                    ckt.refdes(gate),
                    graph.path(influence, node)
                ),
                gate,
                node,
            ));
        }
    }
    errs
}
