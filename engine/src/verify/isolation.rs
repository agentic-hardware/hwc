//! Trust-domain isolation: controller reset, boot, debug, and power stay out of reach of
//! untrusted silicon; shared buses have one driver; external USB data is gated by default.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::{Diagnostic, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::verify::CheckTracker;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::gating::{check_shared_flash, check_usb_gate};
use crate::verify::kill_switch::{HIGH_Z_MIN_OHM, is_i2c};
use crate::verify::logic::channel_flow;
use crate::verify::reach::{Reach, ReachMap, Scope};
use crate::verify::supplies::PowerTree;

/// Series resistance below which two I2C segments count as one bus.
const BUS_JOIN_MAX_OHM: f64 = 1_000.0;
/// Highest pull-up that still gives usable I2C edges.
const PULL_UP_MAX_OHM: f64 = 22_000.0;

pub(super) fn at(ckt: &Circuit<'_>, part: Option<usize>, node: Node) -> Location {
    Location {
        refdes: part.map(|p| ckt.refdes(p).to_string()),
        net: Some(ckt.label(node).to_string()),
        ..Default::default()
    }
}

/// Checks that need no netlist.
pub fn verify_declared(design: &LoadedDesign, tr: &mut CheckTracker) {
    let m = &design.manifest;
    if !m.high_speed_buses.is_empty() {
        tr.section("SEC-DMA-ISOLATION", check_dma(design));
    } else if m.domains.iter().any(|d| d.class == "baseband") {
        tr.mark_unknown(
            "SEC-DMA-ISOLATION",
            Diagnostic::error(
                "BASEBAND_DMA_EXPOSED",
                "a baseband domain exists but no high_speed_buses are declared",
            ),
        );
    }
    let sensitive = m
        .domains
        .iter()
        .any(|d| matches!(d.class.as_str(), "ap_rich_os" | "root_of_trust"));
    match &m.boot_policy {
        Some(_) => tr.section("SEC-BOOT-POLICY", check_boot_policy(design)),
        None if sensitive => tr.mark_unknown(
            "SEC-BOOT-POLICY",
            Diagnostic::error("ROT_BOOTCHAIN_BROKEN", "[boot_policy] is missing"),
        ),
        None => {}
    }
    let debug_fitted = m.instances.iter().any(|i| {
        !i.dnp
            && matches!(
                design.model_for(i),
                Some(DeviceModel::Connector { is_debug: true, .. })
            )
    });
    match &m.debug_policy {
        Some(_) => tr.section("SEC-DEBUG-POLICY", check_debug_policy(design)),
        None if sensitive || debug_fitted => tr.mark_unknown(
            "SEC-DEBUG-POLICY",
            Diagnostic::error("DEBUG_PORT_UNFUSED", "[debug_policy] is missing"),
        ),
        None => {}
    }
}

fn check_dma(design: &LoadedDesign) -> Vec<Diagnostic> {
    let m = &design.manifest;
    let mut errs = Vec::new();
    for bus in &m.high_speed_buses {
        let ends = [&bus.from_domain, &bus.to_domain];
        for id in ends {
            if !m.domains.iter().any(|d| &d.id == id) {
                errs.push(Diagnostic::error(
                    "BASEBAND_DMA_EXPOSED",
                    format!("bus `{}` names unknown domain `{id}`", bus.id),
                ));
            }
        }
        let proto = bus.protocol.to_ascii_lowercase();
        let dma = bus.dma_capable
            || ["pci", "thunderbolt", "usb4", "cxl"]
                .iter()
                .any(|p| proto.contains(p));
        let untrusted = m
            .domains
            .iter()
            .any(|d| d.untrusted && ends.contains(&&d.id));
        if dma && untrusted {
            errs.push(Diagnostic::error(
                "BASEBAND_DMA_EXPOSED",
                format!(
                    "bus `{}` ({}) gives an untrusted domain direct memory access",
                    bus.id, bus.protocol
                ),
            ));
        }
    }
    errs
}

fn check_boot_policy(design: &LoadedDesign) -> Vec<Diagnostic> {
    let Some(b) = &design.manifest.boot_policy else {
        return Vec::new();
    };
    let mut errs = Vec::new();
    let mut fail = |sub: &str, msg: String| errs.push(Diagnostic::error(sub, msg));
    if !b.measured_boot || !b.anti_rollback_counters {
        fail(
            "ROT_BOOTCHAIN_BROKEN",
            "boot_policy must enable measured_boot and anti_rollback_counters".to_string(),
        );
    }
    if !matches!(
        b.boot_flash_layer.as_str(),
        "buried_shielded" | "inner_shielded"
    ) {
        fail(
            "SENSITIVE_TRACE_EXPOSED",
            format!("boot flash layer `{}` is exposed", b.boot_flash_layer),
        );
    }
    if b.nor_qe_bit != 0 {
        fail(
            "ROT_BOOTCHAIN_BROKEN",
            "boot flash quad-enable must stay 0 so its write-protect pin works".to_string(),
        );
    }
    if b.nor_bp_relock
        .trim_end_matches('b')
        .chars()
        .all(|c| c == '0')
    {
        fail(
            "ROT_BOOTCHAIN_BROKEN",
            "boot flash block-protect bits are never re-locked".to_string(),
        );
    }
    errs
}

fn check_debug_policy(design: &LoadedDesign) -> Vec<Diagnostic> {
    let Some(d) = &design.manifest.debug_policy else {
        return Vec::new();
    };
    let mut errs = Vec::new();
    if !d.undeclared_debug_headers.is_empty() {
        errs.push(Diagnostic::error(
            "DEBUG_PORT_UNFUSED",
            format!("undeclared debug headers: {:?}", d.undeclared_debug_headers),
        ));
    }
    if !d.production_fuse_locked && !d.swd_gated_or_removable {
        errs.push(Diagnostic::error(
            "DEBUG_PORT_UNFUSED",
            "the debug port is neither fuse-locked nor gated or removable",
        ));
    }
    errs
}

/// Netlist-level isolation checks.
pub fn verify(ckt: &Circuit<'_>, tree: &PowerTree, tr: &mut CheckTracker) {
    verify_declared(ckt.design, tr);
    let graph = Reach::build(ckt, tree);
    let foreign = foreign_nodes(ckt);
    let influence = graph.search(foreign.iter().copied(), Scope::Influence);
    let mcus: Vec<usize> = (0..ckt.parts.len())
        .filter(|&i| matches!(ckt.parts[i].model, Some(DeviceModel::Mcu { .. })))
        .collect();
    if !mcus.is_empty() {
        let conduction = graph.search(foreign.iter().copied(), Scope::Conduction);
        let mut pins = Vec::new();
        let mut power = Vec::new();
        for &mcu in &mcus {
            pins.extend(check_controller_pins(
                ckt,
                &graph,
                mcu,
                &influence,
                &conduction,
            ));
            pins.extend(check_reverse(ckt, tree, &graph, mcu, &foreign));
            power.extend(check_controller_power(
                ckt,
                &graph,
                mcu,
                &influence,
                &conduction,
            ));
        }
        tr.section("SEC-CONTROLLER-ISOLATION", pins);
        tr.section("SEC-CONTROLLER-POWER", power);
    }
    tr.section("SEC-I2C-CONTENTION", check_i2c(ckt, tree));
    tr.section(
        "SEC-SHARED-FLASH",
        check_shared_flash(ckt, &graph, &influence),
    );
    let gate_required = ckt
        .design
        .power_safety
        .as_ref()
        .and_then(|p| p.pd_sink.as_ref())
        .is_some_and(|p| p.usb_data_gate_required);
    if gate_required {
        tr.section(
            "SEC-USB-DATA-GATE",
            check_usb_gate(ckt, tree, &graph, &influence),
        );
    }
}

fn is_foreign_domain(ckt: &Circuit<'_>, domain: &str) -> bool {
    match ckt.domain_class(domain) {
        "debug" => false,
        "ap_rich_os" => true,
        _ => ckt.domain_untrusted(domain),
    }
}

/// Signal nodes driven by untrusted or rich-OS silicon, plus the rails those domains source.
/// External power entry is not a signal source, because every product must be powered by it.
pub(crate) fn foreign_nodes(ckt: &Circuit<'_>) -> BTreeSet<Node> {
    let mut out = BTreeSet::new();
    for node in 0..ckt.node_count() {
        if ckt.is_gnd(node) {
            continue;
        }
        let rail = ckt.rails_at[node].iter().any(|r| {
            r.source_domain
                .as_deref()
                .is_some_and(|d| is_foreign_domain(ckt, d) && ckt.domain_class(d) != "external_io")
        });
        let signal = ckt.rails_at[node].is_empty()
            && ckt.eps[node]
                .iter()
                .any(|e| is_foreign_pin(ckt, e.part, e.dir));
        if rail || signal {
            out.insert(node);
        }
    }
    out
}

pub(super) fn is_foreign_pin(ckt: &Circuit<'_>, part: usize, dir: &str) -> bool {
    let p = ckt.parts[part];
    if p.is_passive() || !is_foreign_domain(ckt, &p.inst.domain) {
        return false;
    }
    match p.model {
        Some(DeviceModel::Connector { is_debug: true, .. }) => false,
        Some(DeviceModel::Connector { .. }) => {
            matches!(dir, "output" | "bidir" | "open_drain" | "passive")
        }
        _ => matches!(dir, "output" | "bidir" | "open_drain"),
    }
}

/// Reset, debug, and boot-select nodes of a controller, with a label for each.
fn critical_nodes(ckt: &Circuit<'_>, mcu: usize) -> Vec<(Node, &'static str, &'static str)> {
    let Some(DeviceModel::Mcu {
        reset_pin,
        swd_pins,
        ..
    }) = ckt.parts[mcu].model
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for n in reset_pin.iter().filter_map(|p| ckt.pin_node(mcu, p)) {
        out.push((n, "reset", "ROT_BOOTCHAIN_BROKEN"));
    }
    for n in ckt.pin_nodes(mcu, swd_pins) {
        out.push((n, "debug", "DEBUG_PORT_UNFUSED"));
    }
    for n in ckt.nodes_by_pin_name(mcu, |n| n.to_ascii_uppercase().contains("BOOT")) {
        out.push((n, "boot-select", "ROT_BOOTCHAIN_BROKEN"));
    }
    out.retain(|(n, ..)| !ckt.is_gnd(*n));
    out
}

/// GPIO nodes of a controller (everything that is not supply, ground, reset, debug, or boot).
fn gpio_nodes(ckt: &Circuit<'_>, mcu: usize) -> BTreeSet<Node> {
    let critical: BTreeSet<Node> = critical_nodes(ckt, mcu).iter().map(|c| c.0).collect();
    (0..ckt.node_count())
        .filter(|n| !ckt.is_gnd(*n) && ckt.rails_at[*n].is_empty() && !critical.contains(n))
        .filter(|n| {
            ckt.eps[*n]
                .iter()
                .any(|e| e.part == mcu && !matches!(e.dir, "power_in" | "power_out" | "ground"))
        })
        .collect()
}

fn check_controller_pins(
    ckt: &Circuit<'_>,
    graph: &Reach<'_, '_>,
    mcu: usize,
    influence: &ReachMap,
    conduction: &ReachMap,
) -> Vec<Diagnostic> {
    let who = ckt.refdes(mcu);
    let mut errs = Vec::new();
    for (node, what, sub) in critical_nodes(ckt, mcu) {
        if influence.contains_key(&node) {
            errs.push(
                Diagnostic::error(
                    sub,
                    format!(
                        "untrusted silicon can reach the {what} pin of {who}: {}",
                        graph.path(influence, node)
                    ),
                )
                .with_location(at(ckt, Some(mcu), node)),
            );
        }
    }
    for node in gpio_nodes(ckt, mcu) {
        if let Some((ohm, _)) = conduction.get(&node)
            && *ohm < HIGH_Z_MIN_OHM
        {
            errs.push(
                Diagnostic::error(
                    "KILLSWITCH_BACKPOWER_PATH",
                    format!(
                        "untrusted silicon conducts into {who} without isolation ({ohm:.0} ohm): {}",
                        graph.path(conduction, node)
                    ),
                )
                .with_measured(*ohm, HIGH_Z_MIN_OHM)
                .with_location(at(ckt, Some(mcu), node)),
            );
        }
    }
    errs
}

/// The opposite direction: controller outputs must not feed foreign silicon that may be off.
fn check_reverse(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    graph: &Reach<'_, '_>,
    mcu: usize,
    foreign: &BTreeSet<Node>,
) -> Vec<Diagnostic> {
    let map = graph.search(gpio_nodes(ckt, mcu), Scope::Conduction);
    foreign
        .iter()
        .filter(|n| !tree.supply_nodes.contains(n))
        .filter_map(|n| map.get(n).map(|(ohm, _)| (*n, *ohm)))
        .filter(|(_, ohm)| *ohm < HIGH_Z_MIN_OHM)
        .map(|(n, ohm)| {
            Diagnostic::error(
                "KILLSWITCH_BACKPOWER_PATH",
                format!(
                    "{} conducts into untrusted silicon without isolation ({ohm:.0} ohm): {}",
                    ckt.refdes(mcu),
                    graph.path(&map, n)
                ),
            )
            .with_measured(ohm, HIGH_Z_MIN_OHM)
            .with_location(at(ckt, Some(mcu), n))
        })
        .collect()
}

fn check_controller_power(
    ckt: &Circuit<'_>,
    graph: &Reach<'_, '_>,
    mcu: usize,
    influence: &ReachMap,
    conduction: &ReachMap,
) -> Vec<Diagnostic> {
    let who = ckt.refdes(mcu);
    let pins: BTreeSet<Node> = ckt.parts[mcu]
        .supply_pins()
        .into_iter()
        .filter_map(|p| ckt.pin_node(mcu, p))
        .collect();
    let mut errs = Vec::new();
    for node in pins {
        // Zero resistance through an enable or a parent rail means outright control. A finite
        // resistance through a bus isolator is only its pull-up, which cannot move the rail.
        let controlled = influence.get(&node).is_some_and(|(ohm, _)| *ohm == 0.0);
        let conducted = conduction
            .get(&node)
            .is_some_and(|(ohm, _)| *ohm < HIGH_Z_MIN_OHM);
        let map = if controlled { influence } else { conduction };
        if controlled || conducted {
            errs.push(
                Diagnostic::error(
                    "ROT_BOOTCHAIN_BROKEN",
                    format!(
                        "untrusted silicon controls the supply of {who}: {}",
                        graph.path(map, node)
                    ),
                )
                .with_location(at(ckt, Some(mcu), node)),
            );
        }
    }
    errs
}

/// I2C nodes joined by small resistors. With `across`, isolators join their two sides as well;
/// without it, each segment is one electrical net that needs its own pull-up.
fn i2c_segments(ckt: &Circuit<'_>, across: bool) -> Vec<BTreeSet<Node>> {
    let mut joined: BTreeMap<Node, BTreeSet<Node>> = BTreeMap::new();
    let mut join = |a: Node, b: Node| {
        joined.entry(a).or_default().insert(b);
        joined.entry(b).or_default().insert(a);
    };
    for i in 0..ckt.parts.len() {
        if let Some((ohm, a, b)) = ckt.parts[i].resistance_min()
            && ohm <= BUS_JOIN_MAX_OHM
            && let (Some(a), Some(b)) = (ckt.pin_node(i, a), ckt.pin_node(i, b))
        {
            join(a, b);
        }
        if let Some(DeviceModel::Isolator { channels, .. }) = ckt.parts[i].model
            && across
        {
            for c in channels {
                if let (Some(a), Some(b)) = (ckt.pin_node(i, &c.a), ckt.pin_node(i, &c.b))
                    && (is_i2c(ckt, a) || is_i2c(ckt, b))
                {
                    join(a, b);
                }
            }
        }
    }
    let mut seen: BTreeSet<Node> = BTreeSet::new();
    let mut out = Vec::new();
    for start in (0..ckt.node_count()).filter(|n| is_i2c(ckt, *n)) {
        if seen.contains(&start) {
            continue;
        }
        let mut segment = BTreeSet::from([start]);
        let mut stack = vec![start];
        while let Some(n) = stack.pop() {
            if ckt.is_gnd(n) || !ckt.rails_at[n].is_empty() {
                continue;
            }
            for &m in joined.get(&n).into_iter().flatten() {
                if segment.insert(m) {
                    stack.push(m);
                }
            }
        }
        seen.extend(&segment);
        out.push(segment);
    }
    out
}

fn check_i2c(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let hang = |msg: String, part: Option<usize>, node: Node| {
        Diagnostic::error("KILLSWITCH_BUS_HANG", msg).with_location(at(ckt, part, node))
    };
    let mut errs = Vec::new();
    for segment in i2c_segments(ckt, true) {
        for &node in &segment {
            if ckt.is_gnd(node) || tree.supply_nodes.contains(&node) {
                errs.push(hang(
                    format!("an I2C line is tied to `{}`", ckt.label(node)),
                    None,
                    node,
                ));
                continue;
            }
            for e in ckt.eps[node]
                .iter()
                .filter(|e| push_pull(ckt, e.part, e.pin, e.dir))
            {
                errs.push(hang(
                    format!(
                        "push-pull output {}.{} ({}) drives I2C line `{}`",
                        ckt.refdes(e.part),
                        e.pin,
                        e.name,
                        ckt.label(node)
                    ),
                    Some(e.part),
                    node,
                ));
            }
        }
        let find = |line: Line| {
            segment
                .iter()
                .copied()
                .filter(|n| !ckt.is_gnd(*n) && !tree.supply_nodes.contains(n))
                .find(|n| ckt.eps[*n].iter().any(|e| i2c_line(e.name) == Some(line)))
        };
        if let (Some(scl), Some(sda)) = (find(Line::Clock), find(Line::Data)) {
            errs.push(hang(
                format!(
                    "I2C clock `{}` is shorted to data `{}`",
                    ckt.label(scl),
                    ckt.label(sda)
                ),
                None,
                scl,
            ));
        }
    }
    for segment in i2c_segments(ckt, false) {
        errs.extend(check_pull_ups(ckt, tree, &segment).map(|(m, part, n)| hang(m, part, n)));
    }
    errs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Clock,
    Data,
}

/// Which I2C line a pin name denotes. `SCLK` is an SPI clock.
fn i2c_line(name: &str) -> Option<Line> {
    let up = name.to_ascii_uppercase();
    match (
        up.contains("SCL") && !up.contains("SCLK"),
        up.contains("SDA"),
    ) {
        (true, false) => Some(Line::Clock),
        (false, true) => Some(Line::Data),
        _ => None,
    }
}

/// A segment needs a pull-up of its own, except on an isolator side that sources the current
/// itself: there an external pull-up breaks the isolator's low-level detection.
fn check_pull_ups(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    segment: &BTreeSet<Node>,
) -> Option<(String, Option<usize>, Node)> {
    let signals = || {
        segment
            .iter()
            .copied()
            .filter(|n| !ckt.is_gnd(*n) && !tree.supply_nodes.contains(n))
    };
    let pulls: Vec<(usize, f64, Node)> = signals()
        .flat_map(|n| ckt.eps[n].iter().map(move |e| (n, e)))
        .filter_map(|(n, e)| {
            let (ohm, a, b) = ckt.parts[e.part].resistance_min()?;
            let other = ckt.pin_node(e.part, if a == e.pin { b } else { a })?;
            tree.supply_nodes
                .contains(&other)
                .then_some((e.part, ohm, n))
        })
        .collect();
    let sourced = signals().find_map(|n| {
        let e = ckt.eps[n].iter().find(|e| {
            matches!(ckt.parts[e.part].model, Some(DeviceModel::Isolator {
                b_side_forbids_pullup: true,
                channels,
                ..
            }) if channels.iter().any(|c| c.b == e.pin))
        })?;
        Some(e.part)
    });
    if let Some(iso) = sourced {
        let &(part, ohm, node) = pulls.first()?;
        return Some((
            format!(
                "{} ({ohm:.0} ohm) pulls up `{}`, but {} drives that side with its own current source",
                ckt.refdes(part),
                ckt.label(node),
                ckt.refdes(iso)
            ),
            Some(part),
            node,
        ));
    }
    if pulls.iter().any(|(_, ohm, _)| *ohm <= PULL_UP_MAX_OHM) {
        return None;
    }
    let node = signals().next()?;
    Some((
        format!("I2C line `{}` has no pull-up", ckt.label(node)),
        None,
        node,
    ))
}

/// Whether a pin drives both high and low. Controller pins are open-drain in I2C mode.
fn push_pull(ckt: &Circuit<'_>, part: usize, pin: &str, dir: &str) -> bool {
    match ckt.parts[part].model {
        Some(DeviceModel::LogicGate { out_pins, .. }) => out_pins.iter().any(|p| p == pin),
        Some(DeviceModel::Isolator {
            open_drain_safe: false,
            channels,
            ..
        }) => channels.iter().enumerate().any(|(i, c)| {
            let (ab, ba) = channel_flow(ckt, part, i, c);
            (c.b == pin && ab) || (c.a == pin && ba)
        }),
        Some(DeviceModel::Comparator {
            open_drain: false,
            channels,
            ..
        }) => channels.iter().any(|c| c.out == pin),
        // A bare pin header drives nothing itself; a socket with a named role hosts a fixed card.
        Some(DeviceModel::Connector { .. }) => {
            dir == "output" && ckt.parts[part].inst.role != "connector"
        }
        Some(DeviceModel::Ic { .. }) => dir == "output",
        _ => false,
    }
}
