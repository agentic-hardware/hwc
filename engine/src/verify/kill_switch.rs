//! Hardware kill switches: each must cut its rails through a physical switch pole, whatever
//! firmware does, and leave nothing that back-powers or hangs the dead side.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::contract::diagnostic::{Diagnostic, Location};
use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::{KillSwitchSpec, TrustDomain};
use crate::verify::circuit::{Circuit, Node};
use crate::verify::leakage;
use crate::verify::logic::{Level, LogicSim, PoleKey, channel_flow, electronic_control};
use crate::verify::supplies::{Enable, PowerTree, SupplyKind};
use crate::verify::{CheckTracker, round_to};

/// Series resistance that limits back-power to a harmless trickle.
pub const HIGH_Z_MIN_OHM: f64 = 9_900.0;

fn backpower(msg: String) -> Diagnostic {
    Diagnostic::error("KILLSWITCH_BACKPOWER_PATH", msg)
}

fn on(ckt: &Circuit<'_>, node: Node) -> Location {
    Location {
        net: Some(ckt.label(node).to_string()),
        ..Default::default()
    }
}

/// Whether a domain must have a kill switch, whatever the `[[kill_switches]]` list says. Only the
/// product decides: its budget can demand one, and the domain can ask for one itself.
pub(crate) fn needs_kill_switch(design: &LoadedDesign, dom: &TrustDomain) -> bool {
    design.budget.required_kill_switch_domains.contains(&dom.id)
        || dom.requires_kill_switch == Some(true)
}

/// Declaration checks shared by both modes. The required switches come from the budget and
/// the trust domains, so deleting a declaration leaves a visible gap in the denominator.
pub fn verify_declared(design: &LoadedDesign, tr: &mut CheckTracker) {
    let m = &design.manifest;
    for dom_id in &design.budget.required_kill_switch_domains {
        if !m.domains.iter().any(|d| &d.id == dom_id) {
            tr.mark_unknown(
                &format!("KS-DECL-{dom_id}"),
                backpower(format!(
                    "budget requires a kill switch for undeclared domain `{dom_id}`"
                )),
            );
        }
    }
    for dom in m.domains.iter().filter(|d| needs_kill_switch(design, d)) {
        let id = format!("KS-DECL-{}", dom.id);
        if m.kill_switches.iter().any(|ks| ks.target_domain == dom.id) {
            tr.section(&id, Vec::new());
        } else {
            tr.mark_unknown(
                &id,
                backpower(format!(
                    "domain `{}` ({}) needs a kill switch but none is declared for it",
                    dom.id, dom.class
                )),
            );
        }
    }
    if m.kill_switches.is_empty() {
        return;
    }
    let mut errs = Vec::new();
    let mut seen = BTreeSet::new();
    for ks in &m.kill_switches {
        let mut fail = |msg: String| {
            errs.push(backpower(format!("kill switch `{}`: {msg}", ks.id)));
        };
        if !seen.insert(ks.id.as_str()) {
            fail("declared twice".to_string());
        }
        if !m.domains.iter().any(|d| d.id == ks.target_domain) {
            fail(format!("unknown target domain `{}`", ks.target_domain));
        }
        if ks.cut_rails.is_empty() {
            fail("cuts no rail".to_string());
        }
        for r in &ks.cut_rails {
            if !m.rails.iter().any(|x| &x.id == r) {
                fail(format!("cuts undeclared rail `{r}`"));
            }
        }
        if !(ks.max_leakage_ua > 0.0 && ks.max_leakage_ua.is_finite()) {
            fail("needs a positive max_leakage_ua".to_string());
        }
    }
    tr.section("KS-DECLARATIONS", errs);
}

/// A settled off-state: which supplies are energised and which switch positions caused it.
pub struct OffState<'c, 'a> {
    pub sim: LogicSim<'c, 'a>,
    pub dead: BTreeSet<Node>,
}

fn certainly_disabled(sim: &LogicSim<'_, '_>, kind: SupplyKind, en: &Enable) -> bool {
    let Some(node) = en.node else { return true };
    if kind == SupplyKind::Efuse {
        // An analog lock-out divider is not a logic level; only a hard ground disables it.
        return sim.ckt.is_gnd(node);
    }
    sim.level(node)
        == if en.active_low {
            Level::High
        } else {
            Level::Low
        }
}

/// Energised supplies for a set of switch positions, with `forced` nodes held dead.
fn settle<'c, 'a>(
    ckt: &'c Circuit<'a>,
    tree: &'c PowerTree,
    poles: &BTreeMap<PoleKey, usize>,
    forced: &BTreeSet<Node>,
) -> OffState<'c, 'a> {
    let powered = tree.live.difference(forced).copied().collect();
    let mut sim = LogicSim::new(ckt, &tree.supply_nodes, powered);
    sim.poles.clone_from(poles);
    loop {
        let fed: BTreeSet<Node> = tree
            .supplies
            .iter()
            .filter(|s| !s.vin.is_disjoint(&sim.powered))
            .filter(|s| !s.en.is_some_and(|en| certainly_disabled(&sim, s.kind, &en)))
            .flat_map(|s| s.vout.iter().copied())
            .collect();
        let next: BTreeSet<Node> = sim
            .powered
            .iter()
            .copied()
            .filter(|n| tree.roots.contains(n) || fed.contains(n))
            .collect();
        if next.len() == sim.powered.len() {
            let dead = tree.live.difference(&sim.powered).copied().collect();
            return OffState { sim, dead };
        }
        sim.powered = next;
    }
}

/// Hand-operated poles and their number of throws.
pub(super) fn mechanical_poles(ckt: &Circuit<'_>) -> Vec<(PoleKey, usize)> {
    (0..ckt.parts.len())
        .filter(|&i| electronic_control(ckt, i).is_none())
        .flat_map(|i| {
            ckt.parts[i]
                .poles()
                .iter()
                .map(move |p| ((i, p.com_pin.clone()), p.throws.len()))
        })
        .collect()
}

pub fn verify(ckt: &Circuit<'_>, tree: &PowerTree, tr: &mut CheckTracker) -> Value {
    verify_declared(ckt.design, tr);
    let poles = mechanical_poles(ckt);
    let mut metrics = Map::new();
    for ks in &ckt.design.manifest.kill_switches {
        let rails: BTreeSet<Node> = ks
            .cut_rails
            .iter()
            .filter_map(|r| ckt.rail_node(r))
            .collect();
        let cut = find_pole(ckt, tree, &poles, &rails);
        let (cut_id, back_id, leak_id) = (
            format!("KS-PHYSICAL-CUT/{}", ks.id),
            format!("KS-NO-BACKPOWER/{}", ks.id),
            format!("KS-LEAKAGE/{}", ks.id),
        );
        let Some((key, throw)) = cut else {
            let msg = format!(
                "kill switch `{}` has no physical switch pole that cuts {:?} regardless of firmware",
                ks.id, ks.cut_rails
            );
            tr.section(&cut_id, vec![backpower(msg.clone())]);
            tr.mark_unknown(&back_id, backpower(msg.clone()));
            tr.mark_unknown(&leak_id, backpower(msg));
            continue;
        };
        tr.section(
            &cut_id,
            check_other_poles(ckt, tree, &poles, ks, (&key, throw), &rails),
        );

        let off_pos = BTreeMap::from([(key.clone(), throw)]);
        let off = settle(ckt, tree, &off_pos, &BTreeSet::new());
        let mut errs = check_dead_side(ckt, &off, ks, true);
        // Second state: switch on, but the cut rail itself has not come up (or has failed).
        let throws = poles.iter().find(|(k, _)| *k == key).map_or(2, |p| p.1);
        for t in (0..throws).filter(|t| *t != throw) {
            let on_pos = BTreeMap::from([(key.clone(), t)]);
            let failed = settle(ckt, tree, &on_pos, &rails);
            errs.extend(check_dead_side(ckt, &failed, ks, false));
        }
        dedup(&mut errs);
        tr.section(&back_id, errs);

        let sum = leakage::sum(ckt, tree, &off, &dead_signal_nodes(ckt, &off, ks, true));
        let mut errs = Vec::new();
        let worst = sum.ua_85c.max(sum.ua_25c);
        if worst > ks.max_leakage_ua + 1e-9 {
            errs.push(
                backpower(format!(
                    "kill switch `{}` leaks {worst:.1} uA when off, above {:.1} uA ({})",
                    ks.id,
                    ks.max_leakage_ua,
                    sum.largest()
                ))
                .with_measured(worst, ks.max_leakage_ua),
            );
        }
        tr.section(&leak_id, errs);
        metrics.insert(
            ks.id.clone(),
            json!({
                "pole": format!("{}.{}", ckt.refdes(key.0), key.1),
                "leakage_ua_25c": round_to(sum.ua_25c, 3),
                "leakage_ua_85c": round_to(sum.ua_85c, 3),
                "limit_ua": ks.max_leakage_ua,
            }),
        );
    }
    Value::Object(metrics)
}

fn dedup(errs: &mut Vec<Diagnostic>) {
    let mut seen = BTreeSet::new();
    errs.retain(|d| seen.insert(d.message.clone()));
}

/// First physical pole position that kills every cut rail while another position allows them.
fn find_pole(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    poles: &[(PoleKey, usize)],
    rails: &BTreeSet<Node>,
) -> Option<(PoleKey, usize)> {
    if rails.is_empty() || !rails.is_subset(&tree.live) {
        return None;
    }
    let none = BTreeSet::new();
    for (key, throws) in poles {
        let kills: Vec<bool> = (0..*throws)
            .map(|t| {
                let pos = BTreeMap::from([(key.clone(), t)]);
                rails.is_subset(&settle(ckt, tree, &pos, &none).dead)
            })
            .collect();
        if let Some(t) = kills.iter().position(|k| *k)
            && kills.contains(&false)
        {
            return Some((key.clone(), t));
        }
    }
    None
}

/// Poles that a control signal operates, with their number of throws.
fn electronic_poles(ckt: &Circuit<'_>) -> Vec<(PoleKey, usize)> {
    let hand = mechanical_poles(ckt);
    (0..ckt.parts.len())
        .flat_map(|i| {
            let poles = ckt.parts[i].poles().iter();
            poles.map(move |p| ((i, p.com_pin.clone()), p.throws.len()))
        })
        .filter(|p| !hand.contains(p))
        .collect()
}

/// No other pole may defeat the cut: not a second pole on the same common net, and not an analog
/// switch whose control signal is free to choose either throw.
fn check_other_poles(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    poles: &[(PoleKey, usize)],
    ks: &KillSwitchSpec,
    (key, throw): (&PoleKey, usize),
    rails: &BTreeSet<Node>,
) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let off = settle(
        ckt,
        tree,
        &BTreeMap::from([(key.clone(), throw)]),
        &BTreeSet::new(),
    );
    let steered = electronic_poles(ckt)
        .into_iter()
        .filter(|((part, com), _)| off.sim.pole_throw(*part, com).is_none());
    let others: Vec<(PoleKey, usize)> = poles
        .iter()
        .filter(|(k, _)| k != key)
        .cloned()
        .chain(steered)
        .collect();
    for (other, throws) in &others {
        for t in 0..*throws {
            let pos = BTreeMap::from([(key.clone(), throw), (other.clone(), t)]);
            let state = settle(ckt, tree, &pos, &BTreeSet::new());
            if let Some(n) = rails.difference(&state.dead).next() {
                errs.push(
                    backpower(format!(
                        "kill switch `{}`: pole {}.{} can keep `{}` on while {}.{} is off",
                        ks.id,
                        ckt.refdes(other.0),
                        other.1,
                        ckt.label(*n),
                        ckt.refdes(key.0),
                        key.1
                    ))
                    .with_location(on(ckt, *n)),
                );
                break;
            }
        }
    }
    errs
}

/// Parts with no working supply. `by_domain` also counts supply-less connectors in the target
/// domain, which carry the dead module's own signals.
fn dead_parts(
    ckt: &Circuit<'_>,
    state: &OffState<'_, '_>,
    ks: &KillSwitchSpec,
    by_domain: bool,
) -> BTreeSet<usize> {
    let on_dead_rail = |i: usize| {
        ckt.parts[i]
            .inst
            .pins
            .values()
            .filter_map(|n| ckt.node(n))
            .any(|n| state.dead.contains(&n))
    };
    (0..ckt.parts.len())
        .filter(|&i| {
            let part = ckt.parts[i];
            if part.is_connector() {
                part.inst.role != "power_link"
                    && (on_dead_rail(i) || (by_domain && part.inst.domain == ks.target_domain))
            } else {
                !part.supply_pins().is_empty() && !state.sim.part_powered(i)
            }
        })
        .collect()
}

/// Whether the part keeps its pins high-impedance while unpowered.
fn off_safe(model: Option<&DeviceModel>) -> bool {
    matches!(
        model,
        Some(
            DeviceModel::Isolator {
                i_off_supported: true,
                ..
            } | DeviceModel::LogicGate {
                i_off_supported: true,
                ..
            } | DeviceModel::Ic {
                i_off_supported: true,
                ..
            }
        )
    )
}

/// Signal nodes that belong to the dead side.
fn dead_signal_nodes(
    ckt: &Circuit<'_>,
    state: &OffState<'_, '_>,
    ks: &KillSwitchSpec,
    by_domain: bool,
) -> BTreeSet<Node> {
    let dead = dead_parts(ckt, state, ks, by_domain);
    let mut nodes: BTreeSet<Node> = BTreeSet::new();
    for (node, eps) in ckt.eps.iter().enumerate() {
        let touched = eps.iter().any(|e| {
            dead.contains(&e.part)
                && !off_safe(ckt.parts[e.part].model)
                && !matches!(e.dir, "ground" | "power_in" | "power_out" | "nc")
        });
        if touched && !ckt.is_gnd(node) && !state.sim.supply_nodes.contains(&node) {
            nodes.insert(node);
        }
    }
    if by_domain {
        nodes.extend(
            ks.crossing_nets
                .iter()
                .filter_map(|n| ckt.node(n))
                .filter(|n| !ckt.is_gnd(*n)),
        );
    }
    nodes
}

fn check_dead_side(
    ckt: &Circuit<'_>,
    state: &OffState<'_, '_>,
    ks: &KillSwitchSpec,
    switch_off: bool,
) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    if switch_off {
        for net in &ks.crossing_nets {
            if ckt.node(net).is_none() {
                errs.push(backpower(format!(
                    "kill switch `{}` lists unknown crossing net `{net}`",
                    ks.id
                )));
            }
        }
    }
    let when = if switch_off {
        "off"
    } else {
        "on but its rail is down"
    };
    let dead = dead_parts(ckt, state, ks, switch_off);
    for start in dead_signal_nodes(ckt, state, ks, switch_off) {
        let bus = is_i2c(ckt, start);
        for (source, ohm, why) in live_sources(ckt, state, &dead, start) {
            if ohm >= HIGH_Z_MIN_OHM && !bus {
                continue;
            }
            let sub = if bus {
                "KILLSWITCH_BUS_HANG"
            } else {
                "KILLSWITCH_BACKPOWER_PATH"
            };
            errs.push(
                Diagnostic::error(
                    sub,
                    format!(
                        "kill switch `{}` is {when}: {why} on `{}` still reaches dead net `{}` through {ohm:.0} ohm",
                        ks.id,
                        ckt.label(source),
                        ckt.label(start)
                    ),
                )
                .with_measured(ohm, HIGH_Z_MIN_OHM)
                .with_location(on(ckt, start)),
            );
        }
    }
    errs
}

/// Whether a node is an I2C line, by device model or by controller pin function.
pub fn is_i2c(ckt: &Circuit<'_>, node: Node) -> bool {
    ckt.eps[node].iter().any(|e| match ckt.parts[e.part].model {
        Some(DeviceModel::Ic { i2c_pins, .. }) => i2c_pins.iter().any(|p| p == e.pin),
        Some(DeviceModel::Isolator {
            open_drain_safe: true,
            channels,
            ..
        }) => channels.iter().any(|c| c.a == e.pin || c.b == e.pin),
        _ => false,
    })
}

/// Live drivers and supplies that can push current into `start`, with their series resistance.
fn live_sources(
    ckt: &Circuit<'_>,
    state: &OffState<'_, '_>,
    dead: &BTreeSet<usize>,
    start: Node,
) -> Vec<(Node, f64, String)> {
    let sim = &state.sim;
    let mut best: BTreeMap<Node, f64> = BTreeMap::from([(start, 0.0)]);
    let mut queue = vec![start];
    let mut out: Vec<(Node, f64, String)> = Vec::new();
    while let Some(node) = queue.pop() {
        let ohm = best[&node];
        if ckt.is_gnd(node) {
            continue;
        }
        if sim.supply_nodes.contains(&node) {
            if sim.powered.contains(&node) {
                out.push((node, ohm, "a live supply".to_string()));
            }
            continue;
        }
        for e in &ckt.eps[node] {
            if let Some(who) = live_driver(ckt, sim, dead, e.part, e.pin, e.dir) {
                out.push((node, ohm, who));
            }
        }
        for (next, add) in inflow_edges(ckt, sim, node) {
            let total = ohm + add;
            if best.get(&next).is_none_or(|b| total < *b) {
                best.insert(next, total);
                queue.push(next);
            }
        }
    }
    out
}

/// Description of an energised push-pull driver on a pin, if it is one.
pub(super) fn live_driver(
    ckt: &Circuit<'_>,
    sim: &LogicSim<'_, '_>,
    dead: &BTreeSet<usize>,
    part: usize,
    pin: &str,
    dir: &str,
) -> Option<String> {
    let p = ckt.parts[part];
    if dead.contains(&part) || p.is_passive() || !sim.part_powered(part) {
        return None;
    }
    let drives = match p.model {
        Some(DeviceModel::Isolator { .. } | DeviceModel::Comparator { .. }) => false,
        Some(DeviceModel::Connector { .. }) => matches!(dir, "output" | "bidir" | "passive"),
        Some(DeviceModel::Ic { i2c_pins, .. }) => {
            matches!(dir, "output" | "bidir") && !i2c_pins.iter().any(|x| x == pin)
        }
        _ => matches!(dir, "output" | "bidir"),
    };
    drives.then(|| format!("live driver {}.{pin}", ckt.refdes(part)))
}

/// Nodes that can feed current into `node`, with the added series resistance.
fn inflow_edges(ckt: &Circuit<'_>, sim: &LogicSim<'_, '_>, node: Node) -> Vec<(Node, f64)> {
    let mut out: Vec<(Node, f64)> = Vec::new();
    for e in &ckt.eps[node] {
        let part = ckt.parts[e.part];
        let mut add = |pin: &str, ohm: f64| {
            if let Some(n) = ckt.pin_node(e.part, pin).filter(|n| *n != node) {
                out.push((n, ohm));
            }
        };
        if let Some((ohm, a, b)) = part.resistance_min() {
            add(if a == e.pin { b } else { a }, ohm);
            continue;
        }
        let has = |pins: &[String]| pins.iter().any(|p| p == e.pin);
        match part.model {
            Some(
                DeviceModel::Diode {
                    anode_pins,
                    cathode_pins,
                    ..
                }
                | DeviceModel::Zener {
                    anode_pins,
                    cathode_pins,
                    ..
                },
            ) if has(cathode_pins) => anode_pins.iter().for_each(|a| add(a, 0.0)),
            Some(DeviceModel::Mosfet {
                polarity,
                gate_pins,
                source_pins,
                drain_pins,
                ..
            }) => {
                let pmos = polarity == "pmos";
                let gate = gate_pins
                    .first()
                    .and_then(|g| ckt.pin_node(e.part, g))
                    .map_or(Level::Unknown, |g| sim.level(g));
                let off = gate == if pmos { Level::High } else { Level::Low };
                // The body diode feeds the drain (NMOS) or the source (PMOS) even when off.
                if has(drain_pins) && (!off || !pmos) {
                    source_pins.iter().for_each(|s| add(s, 0.0));
                }
                if has(source_pins) && (!off || pmos) {
                    drain_pins.iter().for_each(|d| add(d, 0.0));
                }
            }
            Some(DeviceModel::SpdtSwitch { poles }) => {
                for pole in poles {
                    let sel = sim.pole_throw(e.part, &pole.com_pin);
                    for (t, throw) in pole.throws.iter().enumerate() {
                        if sel.is_some_and(|s| s != t) {
                            continue;
                        }
                        if pole.com_pin == e.pin {
                            add(throw, 0.0);
                        } else if throw == e.pin {
                            add(&pole.com_pin, 0.0);
                        }
                    }
                }
            }
            Some(DeviceModel::Isolator {
                channels,
                i_off_supported,
                ..
            }) => {
                let leaks_unpowered = !i_off_supported && !sim.part_powered(e.part);
                if sim.isolator_state(e.part) == Level::Low && !leaks_unpowered {
                    continue;
                }
                for (i, c) in channels.iter().enumerate() {
                    let (ab, ba) = channel_flow(ckt, e.part, i, c);
                    if c.b == e.pin && ab {
                        add(&c.a, 0.0);
                    }
                    if c.a == e.pin && ba {
                        add(&c.b, 0.0);
                    }
                }
            }
            _ => {}
        }
    }
    out
}
