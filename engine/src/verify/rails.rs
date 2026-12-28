//! Rail declarations, sequencing, liveness, shorts, enable levels, and voltage windows.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::diagnostic::{Diagnostic, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::truth::RailRequirement;
use crate::verify::CheckTracker;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::logic::channel_flow;
use crate::verify::mna::{DcCase, NtcCorner};
use crate::verify::setpoints;
use crate::verify::supplies::{PowerTree, SupplyKind};

/// A thermistor above this hot resistance cannot trip a hot cut-off reliably.
const NTC_HOT_MAX_OHM: f64 = 1500.0;
/// Rated power of the smallest chip resistors in the catalog.
const RESISTOR_MAX_W: f64 = 0.1;
/// Resistances below this across a switch or regulator defeat it.
const BYPASS_MAX_OHM: f64 = 1000.0;

pub(super) fn mismatch(msg: String) -> Diagnostic {
    Diagnostic::error("RAIL_VOLTAGE_MISMATCH", msg)
}

pub(super) fn loc(ckt: &Circuit<'_>, part: Option<usize>, node: Option<Node>) -> Location {
    Location {
        refdes: part.map(|p| ckt.refdes(p).to_string()),
        net: node.map(|n| ckt.label(n).to_string()),
        ..Default::default()
    }
}

/// Declared-rail checks that need no netlist.
pub fn verify_rail_declarations(design: &LoadedDesign, tr: &mut CheckTracker) {
    let rails = &design.manifest.rails;
    if rails.is_empty() {
        tr.mark_unknown(
            "PWR-RAIL-CAPACITY",
            mismatch("design declares no power rails".to_string()),
        );
        return;
    }
    let mut errs = Vec::new();
    let mut ids = BTreeSet::new();
    for r in rails {
        let mut fail = |sub: &str, msg: String| {
            errs.push(Diagnostic::error(sub, format!("rail `{}`: {msg}", r.id)));
        };
        if !ids.insert(r.id.as_str()) {
            fail("RAIL_VOLTAGE_MISMATCH", "declared twice".to_string());
        }
        let numbers = [
            r.v_nom_v,
            r.v_tol_pct,
            r.i_rated_ma,
            r.load_ma_steady,
            r.load_ma_burst,
        ];
        if numbers.iter().any(|v| !v.is_finite())
            || r.v_nom_v == 0.0
            || (r.v_nom_v < 0.0 && !r.allow_negative_v)
            || !(0.0..50.0).contains(&r.v_tol_pct)
            || r.load_ma_steady < 0.0
        {
            fail(
                "RAIL_VOLTAGE_MISMATCH",
                "invalid voltage, tolerance, or load".to_string(),
            );
        }
        let load = r.load_ma_steady.max(r.load_ma_burst);
        if load > r.i_rated_ma + 1e-6 {
            fail(
                "RAIL_OVERCURRENT",
                format!(
                    "load {load:.0} mA is above the {:.0} mA rating",
                    r.i_rated_ma
                ),
            );
        }
        let children: f64 = rails
            .iter()
            .filter(|c| c.parent_rail.as_deref() == Some(r.id.as_str()))
            .map(|c| c.load_ma_steady)
            .sum();
        if children > r.i_rated_ma + 1e-6 {
            fail(
                "RAIL_OVERCURRENT",
                format!(
                    "child rails draw {children:.0} mA steady, above the {:.0} mA rating",
                    r.i_rated_ma
                ),
            );
        }
        if let Some(ohm) = r.path_r_ohm {
            let drop = load * 1e-3 * ohm;
            let window = r.v_nom_v.abs() * r.v_tol_pct / 100.0;
            if ohm < 0.0 || drop > window {
                fail(
                    "IR_DROP_EXCEEDED",
                    format!("path drop {drop:.3} V is above the {window:.3} V window"),
                );
            }
        }
        if let Some(d) = r.source_domain.as_deref()
            && !design.manifest.domains.iter().any(|x| x.id == d)
        {
            fail(
                "RAIL_VOLTAGE_MISMATCH",
                format!("unknown source_domain `{d}`"),
            );
        }
    }
    tr.section("PWR-RAIL-CAPACITY", errs);
    tr.section("PWR-SEQUENCING-DAG", check_sequencing(design));
}

fn check_sequencing(design: &LoadedDesign) -> Vec<Diagnostic> {
    let m = &design.manifest;
    let known: BTreeSet<&str> = m.rails.iter().map(|r| r.id.as_str()).collect();
    let mut errs = Vec::new();
    let mut edges: Vec<(&str, &str)> = Vec::new();
    for e in &m.sequencing_edges {
        if e.min_delay_ms < 0.0 || e.max_delay_ms.is_some_and(|max| max < e.min_delay_ms) {
            errs.push(Diagnostic::error(
                "RAIL_SEQ_ORDER_VIOLATION",
                format!(
                    "sequencing `{}` -> `{}` has an impossible delay window",
                    e.from_rail, e.to_rail
                ),
            ));
        }
        edges.push((&e.from_rail, &e.to_rail));
    }
    for r in &m.rails {
        if let Some(p) = r.parent_rail.as_deref() {
            edges.push((p, &r.id));
        }
    }
    for (a, b) in &edges {
        for id in [a, b] {
            if !known.contains(id) {
                errs.push(Diagnostic::error(
                    "RAIL_SEQ_ORDER_VIOLATION",
                    format!("sequencing `{a}` -> `{b}` names unknown rail `{id}`"),
                ));
            }
        }
    }
    // Remove rails with no remaining predecessor; anything left sits on a cycle.
    let mut left = known;
    loop {
        let blocked: BTreeSet<&str> = edges
            .iter()
            .filter(|(a, b)| left.contains(a) && left.contains(b))
            .map(|(_, b)| *b)
            .collect();
        if blocked.len() == left.len() {
            break;
        }
        left = blocked;
    }
    if !left.is_empty() {
        errs.push(Diagnostic::error(
            "RAIL_SEQ_CYCLE",
            format!("power sequencing has a cycle through {left:?}"),
        ));
    }
    errs
}

/// Netlist-level power checks.
pub fn verify(ckt: &Circuit<'_>, tree: &PowerTree, tr: &mut CheckTracker) {
    tr.section("PWR-MODEL-PHYSICAL", check_models_physical(ckt));
    tr.section("PWR-RAIL-LIVENESS", check_liveness(ckt, tree));
    tr.section("PWR-NO-SHORTS", check_shorts(ckt, tree));
    tr.section("PWR-ENABLE-LEVELS", check_enables(ckt, tree));
    tr.section("PWR-VOLTAGE-WINDOW", check_windows(ckt, tree));
    tr.section("PWR-SETPOINTS", setpoints::check(ckt, tree));
    tr.section("PWR-RESISTOR-FED-SUPPLY", check_resistor_fed(ckt, tree));
}

fn check_models_physical(ckt: &Circuit<'_>) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (i, part) in ckt.parts.iter().enumerate() {
        let problem = match part.model {
            Some(DeviceModel::Resistor { r_ohm, .. }) if !r_ohm.is_finite() || *r_ohm <= 0.0 => {
                format!("resistor value {r_ohm} ohm must be positive")
            }
            Some(DeviceModel::JumperLink { r_ohm, .. }) if !r_ohm.is_finite() || *r_ohm < 0.0 => {
                format!("jumper resistance {r_ohm} ohm must not be negative")
            }
            Some(DeviceModel::NtcThermistor {
                r25_ohm,
                r_hot_ohm,
                r_cold_ohm,
                ..
            }) => {
                let ordered = *r_hot_ohm > 0.0 && r_hot_ohm < r25_ohm && r25_ohm < r_cold_ohm;
                if !ordered {
                    "thermistor corners must satisfy 0 < hot < 25 C < cold".to_string()
                } else if *r_hot_ohm > NTC_HOT_MAX_OHM {
                    format!("thermistor hot corner {r_hot_ohm} ohm is above {NTC_HOT_MAX_OHM} ohm")
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        errs.push(
            mismatch(format!("{}: {problem}", ckt.refdes(i))).with_location(loc(
                ckt,
                Some(i),
                None,
            )),
        );
    }
    errs
}

fn check_liveness(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for r in &ckt.design.manifest.rails {
        match ckt.rail_node(&r.id) {
            None => errs.push(mismatch(format!("rail `{}` has no net", r.id))),
            Some(n) if !tree.live.contains(&n) => errs.push(
                mismatch(format!("rail `{}` can never be energised", r.id)).with_location(loc(
                    ckt,
                    None,
                    Some(n),
                )),
            ),
            _ => {}
        }
    }
    for i in 0..ckt.parts.len() {
        for pin in ckt.parts[i].supply_pins() {
            let Some(node) = ckt.pin_node(i, pin) else {
                continue; // Pin parity already reports an unwired supply pin.
            };
            if tree.live.contains(&node) {
                continue;
            }
            let fed =
                !tree.supply_nodes.contains(&node) && feed_voltage(ckt, tree, node, 0.0).is_some();
            if !fed {
                errs.push(
                    mismatch(format!(
                        "{}.{pin} is a supply pin on unpowered net `{}`",
                        ckt.refdes(i),
                        ckt.label(node)
                    ))
                    .with_location(loc(ckt, Some(i), Some(node))),
                );
            }
        }
    }
    errs
}

/// Lowest DC voltage at `node` with `load_a` drawn from it.
fn feed_voltage(ckt: &Circuit<'_>, tree: &PowerTree, node: Node, load_a: f64) -> Option<f64> {
    let mut case = DcCase::new(tree.fixed(ckt, false), NtcCorner::Hot);
    case.sink_a.push((node, load_a));
    let v = tree.net.solve(&[node], &case)?.volts.get(&node).copied()?;
    (v > 0.05).then_some(v)
}

fn check_shorts(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for (node, rails) in ckt.rails_at.iter().enumerate() {
        if rails.len() > 1 || (!rails.is_empty() && ckt.is_gnd(node)) {
            let ids: Vec<&str> = rails.iter().map(|r| r.id.as_str()).collect();
            let what = if ckt.is_gnd(node) {
                " to ground"
            } else {
                " together"
            };
            errs.push(
                mismatch(format!("rails {ids:?} are shorted{what}")).with_location(loc(
                    ckt,
                    None,
                    Some(node),
                )),
            );
        }
    }
    let mut across: BTreeMap<(Node, Node), (f64, usize)> = BTreeMap::new();
    for (i, part) in ckt.parts.iter().enumerate() {
        if let Some((ohm, a, b)) = part.resistance()
            && let (Some(a), Some(b)) = (ckt.pin_node(i, a), ckt.pin_node(i, b))
        {
            across.insert((a.min(b), a.max(b)), (ohm, i));
            check_dissipation(ckt, tree, i, (a, b, ohm), &mut errs);
        }
        for pole in part.poles() {
            let com = ckt.pin_node(i, &pole.com_pin);
            if com.is_some() && pole.throws.iter().any(|t| ckt.pin_node(i, t) == com) {
                errs.push(
                    mismatch(format!(
                        "{} pole {} is shorted to one of its own throws",
                        ckt.refdes(i),
                        pole.com_pin
                    ))
                    .with_location(loc(ckt, Some(i), com)),
                );
            }
        }
    }
    for s in tree
        .supplies
        .iter()
        .filter(|s| s.kind != SupplyKind::Derived)
    {
        for (&vin, &vout) in s
            .vin
            .iter()
            .flat_map(|a| s.vout.iter().map(move |b| (a, b)))
        {
            let bypass = across.get(&(vin.min(vout), vin.max(vout)));
            if vin == vout || bypass.is_some_and(|(r, _)| *r < BYPASS_MAX_OHM) {
                errs.push(
                    mismatch(format!(
                        "{} is bypassed between `{}` and `{}`",
                        ckt.refdes(s.part),
                        ckt.label(vin),
                        ckt.label(vout)
                    ))
                    .with_location(loc(ckt, Some(s.part), Some(vout))),
                );
            }
        }
    }
    for (node, eps) in ckt.eps.iter().enumerate() {
        if !ckt.is_gnd(node) && !tree.supply_nodes.contains(&node) {
            continue;
        }
        for e in eps {
            if drives_actively(ckt, e.part, e.pin, e.dir) {
                errs.push(
                    mismatch(format!(
                        "output {}.{} ({}) is tied directly to `{}`",
                        ckt.refdes(e.part),
                        e.pin,
                        e.name,
                        ckt.label(node)
                    ))
                    .with_location(loc(ckt, Some(e.part), Some(node))),
                );
            }
        }
    }
    errs
}

/// Whether a pin is a logic output that must never sit on a rail or on ground.
fn drives_actively(ckt: &Circuit<'_>, part: usize, pin: &str, dir: &str) -> bool {
    match ckt.parts[part].model {
        Some(DeviceModel::LogicGate { out_pins, .. }) => out_pins.iter().any(|p| p == pin),
        Some(DeviceModel::Comparator { channels, .. }) => channels.iter().any(|c| c.out == pin),
        Some(DeviceModel::Isolator { channels, .. }) => {
            channels.iter().enumerate().any(|(i, c)| {
                let (ab, ba) = channel_flow(ckt, part, i, c);
                (c.b == pin && ab && !ba) || (c.a == pin && ba && !ab)
            })
        }
        Some(DeviceModel::Ic { .. }) => matches!(dir, "output" | "open_drain"),
        _ => false,
    }
}

fn check_dissipation(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    part: usize,
    (a, b, ohm): (Node, Node, f64),
    errs: &mut Vec<Diagnostic>,
) {
    let fixed = tree.fixed(ckt, true);
    if let (Some(va), Some(vb)) = (fixed.get(&a), fixed.get(&b)) {
        let watts = (va - vb).powi(2) / ohm;
        if watts > RESISTOR_MAX_W {
            errs.push(
                mismatch(format!(
                    "{} dissipates {watts:.2} W between `{}` and `{}`",
                    ckt.refdes(part),
                    ckt.label(a),
                    ckt.label(b)
                ))
                .with_measured(watts, RESISTOR_MAX_W)
                .with_location(loc(ckt, Some(part), Some(a))),
            );
        }
    }
}

fn check_enables(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for s in &tree.supplies {
        let Some(en) = s.en else { continue };
        let Some(node) = en.node else { continue };
        let here = || loc(ckt, Some(s.part), Some(node));
        if !tree.can_enable(ckt, &en) {
            errs.push(
                mismatch(format!(
                    "{} enable net `{}` never reaches its {:.2} V threshold",
                    ckt.refdes(s.part),
                    ckt.label(node),
                    en.vih_v
                ))
                .with_location(here()),
            );
            continue;
        }
        let Some(vil) = en.vil_v else { continue };
        // Two fighting drivers are a contention fault, not a level fault, so allow one.
        let bad = tree.enable_states(ckt, node).into_iter().find_map(|st| {
            let (lo, hi) = st.range?;
            (st.active <= 1 && hi > vil + 1e-6 && lo < en.vih_v - 1e-6).then_some((lo, hi))
        });
        if let Some((lo, hi)) = bad {
            errs.push(
                mismatch(format!(
                    "{} enable net `{}` can sit at {lo:.2}..{hi:.2} V, between V_IL {vil:.2} V and V_IH {:.2} V",
                    ckt.refdes(s.part),
                    ckt.label(node),
                    en.vih_v
                ))
                .with_location(here()),
            );
        }
    }
    errs
}

/// Highest voltage a node can reach: its supply, its released divider level, or a driver's rail.
fn node_max(ckt: &Circuit<'_>, tree: &PowerTree, node: Node) -> Option<f64> {
    if tree.supply_nodes.contains(&node) {
        return tree.volts[node].map(|(_, hi)| hi);
    }
    let fixed = tree.fixed(ckt, true);
    let mut max: Option<f64> = None;
    let mut push = |v: f64| max = Some(max.map_or(v, |m| m.max(v)));
    for ntc in NtcCorner::BOTH {
        let case = DcCase::new(fixed.clone(), ntc);
        if let Some(v) = tree
            .net
            .solve(&[node], &case)
            .and_then(|s| s.volts.get(&node).copied())
        {
            push(v);
        }
    }
    for e in &ckt.eps[node] {
        let drives = match ckt.parts[e.part].model {
            Some(DeviceModel::Mcu { reset_pin, .. }) => {
                e.dir == "bidir" && reset_pin.as_deref() != Some(e.pin)
            }
            Some(DeviceModel::LogicGate { .. } | DeviceModel::Isolator { .. }) => {
                drives_actively(ckt, e.part, e.pin, e.dir)
            }
            _ => false,
        };
        if drives && let Some((_, hi)) = tree.drive_supply(ckt, e.part, e.pin) {
            push(hi);
        }
    }
    max
}

/// Supply requirement that applies to a pin.
fn requirement<'a>(ckt: &Circuit<'a>, part: usize, pin: &str) -> Option<&'a RailRequirement> {
    let truth = ckt.parts[part].truth?;
    let domain = &truth.pins.iter().find(|p| p.pin_id == pin)?.power_domain;
    truth
        .power_rails
        .iter()
        .find(|r| &r.name == domain)
        .or(match truth.power_rails.as_slice() {
            [only] => Some(only),
            _ => None,
        })
}

/// Nodes that swing below ground and therefore need bidirectional clamps.
fn is_bipolar(ckt: &Circuit<'_>, node: Node) -> bool {
    ckt.rails_at[node]
        .iter()
        .any(|r| r.bipolar_signal || r.allow_negative_v)
        || ckt.eps[node].iter().any(|e| {
            matches!(e.dir, "output" | "power_out") && e.abs_min_v.is_some_and(|v| v <= -1.0)
        })
}

fn check_windows(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for node in 0..ckt.node_count() {
        if ckt.is_gnd(node) {
            continue;
        }
        let max = node_max(ckt, tree, node);
        for e in &ckt.eps[node] {
            let here = || loc(ckt, Some(e.part), Some(node));
            let part = ckt.parts[e.part];
            if let Some(DeviceModel::Tvs {
                v_rwm_v,
                bidirectional,
                ..
            }) = part.model
            {
                if is_bipolar(ckt, node) && !bidirectional {
                    errs.push(
                        mismatch(format!(
                            "{} is unidirectional but `{}` swings below ground",
                            ckt.refdes(e.part),
                            ckt.label(node)
                        ))
                        .with_location(here()),
                    );
                }
                if let Some(v) = max.filter(|v| v > v_rwm_v) {
                    errs.push(
                        mismatch(format!(
                            "{} stands off {v_rwm_v:.1} V but `{}` reaches {v:.2} V",
                            ckt.refdes(e.part),
                            ckt.label(node)
                        ))
                        .with_measured(v, *v_rwm_v)
                        .with_location(here()),
                    );
                }
                continue;
            }
            // Some timing pins carry a 0 V placeholder instead of a rating.
            if let Some(v) = max.filter(|v| e.abs_max_v > 0.0 && *v > e.abs_max_v + 1e-6) {
                errs.push(
                    mismatch(format!(
                        "{}.{} ({}) is rated {:.2} V but `{}` reaches {v:.2} V",
                        ckt.refdes(e.part),
                        e.pin,
                        e.name,
                        e.abs_max_v,
                        ckt.label(node)
                    ))
                    .with_measured(v, e.abs_max_v)
                    .with_location(here()),
                );
            }
            if let Some(DeviceModel::Capacitor { v_rated_v, .. }) = part.model
                && let Some(v) = max.filter(|v| v > v_rated_v)
            {
                errs.push(
                    mismatch(format!(
                        "{} is rated {v_rated_v:.1} V but `{}` reaches {v:.2} V",
                        ckt.refdes(e.part),
                        ckt.label(node)
                    ))
                    .with_measured(v, *v_rated_v)
                    .with_location(here()),
                );
            }
            let volts = tree.volts[node].filter(|_| tree.supply_nodes.contains(&node));
            if e.dir == "power_in"
                && !part.is_connector()
                && let (Some((lo, hi)), Some(req)) = (volts, requirement(ckt, e.part, e.pin))
                && (lo < req.v_min_v - 1e-6 || hi > req.v_max_v + 1e-6)
            {
                errs.push(
                    mismatch(format!(
                        "{}.{} ({}) needs {:.2}..{:.2} V but `{}` is {lo:.2}..{hi:.2} V",
                        ckt.refdes(e.part),
                        e.pin,
                        e.name,
                        req.v_min_v,
                        req.v_max_v,
                        ckt.label(node)
                    ))
                    .with_location(here()),
                );
            }
        }
    }
    errs
}

fn check_resistor_fed(ckt: &Circuit<'_>, tree: &PowerTree) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    for i in 0..ckt.parts.len() {
        for pin in ckt.parts[i].supply_pins() {
            let Some(node) = ckt.pin_node(i, pin) else {
                continue;
            };
            if tree.supply_nodes.contains(&node) || ckt.is_gnd(node) {
                continue;
            }
            let Some(req) = requirement(ckt, i, pin) else {
                continue;
            };
            let v = feed_voltage(ckt, tree, node, req.i_max_ma * 1e-3).unwrap_or(0.0);
            if v < req.v_min_v - 1e-6 {
                errs.push(
                    mismatch(format!(
                        "{}.{pin} falls to {v:.2} V at {:.3} mA through its series resistor; it needs {:.2} V",
                        ckt.refdes(i),
                        req.i_max_ma,
                        req.v_min_v
                    ))
                    .with_measured(v, req.v_min_v)
                    .with_location(loc(ckt, Some(i), Some(node))),
                );
            }
        }
    }
    errs
}
