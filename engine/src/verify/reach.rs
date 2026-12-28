//! Directed influence graph: where a signal can travel, through which resistance, and whether
//! it conducts or merely controls.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::logic::{Level, LogicSim, channel_flow, electronic_control};
use crate::verify::supplies::PowerTree;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Current flows directly.
    Wire,
    /// Current flows through a buffer or switch that blocks when unpowered.
    Isolated,
    /// A low level on a cathode drags the anode low through the junction.
    Pull,
    /// The source node decides the level of the target node (gate, logic input, enable).
    Control,
}

/// Nominal resistance of a pull through a junction. It is not zero, because a signal that sinks
/// current through a diode cannot decide the level of a supply rail.
const PULL_OHM: f64 = 1.0;

#[derive(Debug, Clone, Copy)]
struct Edge {
    to: Node,
    ohm: f64,
    kind: Kind,
}

/// What a search may pass through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Everything, including isolators, gates, and enables.
    Influence,
    /// Metallic and junction conduction only.
    Conduction,
}

pub struct Reach<'c, 'a> {
    ckt: &'c Circuit<'a>,
    tree: &'c PowerTree,
    edges: Vec<Vec<Edge>>,
}

/// Lowest series resistance to each reached node, and the node it was reached from.
pub type ReachMap = BTreeMap<Node, (f64, Option<Node>)>;

impl<'c, 'a> Reach<'c, 'a> {
    pub fn build(ckt: &'c Circuit<'a>, tree: &'c PowerTree) -> Self {
        let mut graph = Self {
            ckt,
            tree,
            edges: vec![Vec::new(); ckt.node_count()],
        };
        let sim = LogicSim::new(ckt, &tree.supply_nodes, tree.live.clone());
        for i in 0..ckt.parts.len() {
            graph.add_part(&sim, i);
        }
        for s in &tree.supplies {
            for &out in &s.vout {
                if let Some(n) = s.en.and_then(|e| e.node) {
                    graph.push(n, out, 0.0, Kind::Control);
                }
                for &vin in &s.vin {
                    graph.push(vin, out, 0.0, Kind::Control);
                }
            }
        }
        graph
    }

    fn push(&mut self, from: Node, to: Node, ohm: f64, kind: Kind) {
        if from != to && !self.ckt.is_gnd(from) && !self.ckt.is_gnd(to) {
            self.edges[from].push(Edge { to, ohm, kind });
        }
    }

    fn link(&mut self, part: usize, from: &[String], to: &[String], kind: Kind) {
        for a in self.ckt.pin_nodes(part, from) {
            for b in self.ckt.pin_nodes(part, to) {
                self.push(a, b, 0.0, kind);
            }
        }
    }

    /// Current flows from anode to cathode; a low level travels the other way.
    fn junction(&mut self, part: usize, anode: &[String], cathode: &[String]) {
        self.link(part, anode, cathode, Kind::Wire);
        for k in self.ckt.pin_nodes(part, cathode) {
            for a in self.ckt.pin_nodes(part, anode) {
                self.push(k, a, PULL_OHM, Kind::Pull);
            }
        }
    }

    fn add_part(&mut self, sim: &LogicSim<'_, '_>, i: usize) {
        let ckt = self.ckt;
        let part = ckt.parts[i];
        if let Some((ohm, a, b)) = part.resistance_min() {
            if let (Some(a), Some(b)) = (ckt.pin_node(i, a), ckt.pin_node(i, b)) {
                self.push(a, b, ohm, Kind::Wire);
                self.push(b, a, ohm, Kind::Wire);
            }
            return;
        }
        let one = std::slice::from_ref::<String>;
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
            ) => self.junction(i, anode_pins, cathode_pins),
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
                    .and_then(|g| ckt.pin_node(i, g))
                    .map_or(Level::Unknown, |g| sim.level(g));
                let off = gate == if pmos { Level::High } else { Level::Low };
                // The body diode is always there; an open channel conducts both ways.
                let (anode, cathode) = if pmos {
                    (drain_pins, source_pins)
                } else {
                    (source_pins, drain_pins)
                };
                self.junction(i, anode, cathode);
                if !off {
                    self.link(i, cathode, anode, Kind::Wire);
                }
                self.link(i, gate_pins, source_pins, Kind::Control);
                self.link(i, gate_pins, drain_pins, Kind::Control);
            }
            Some(DeviceModel::SpdtSwitch { poles }) => {
                let ctrl = electronic_control(ckt, i).map(|c| c.0);
                for p in poles {
                    self.link(i, one(&p.com_pin), &p.throws, Kind::Wire);
                    self.link(i, &p.throws, one(&p.com_pin), Kind::Wire);
                    if let (Some(c), Some(com)) = (ctrl, ckt.pin_node(i, &p.com_pin)) {
                        self.push(c, com, 0.0, Kind::Control);
                    }
                }
            }
            Some(DeviceModel::MomentarySwitch { pin_a, pin_b }) => {
                self.link(i, pin_a, pin_b, Kind::Wire);
                self.link(i, pin_b, pin_a, Kind::Wire);
            }
            Some(DeviceModel::Isolator {
                channels,
                i_off_supported,
                en_pin,
                sel_pin,
                ..
            }) => {
                // Whoever switches a channel decides what both of its ends see.
                let ends: Vec<String> = channels
                    .iter()
                    .flat_map(|c| [c.a.clone(), c.b.clone()])
                    .collect();
                for pin in [en_pin, sel_pin].into_iter().flatten() {
                    self.link(i, one(pin), &ends, Kind::Control);
                }
                let kind = if *i_off_supported {
                    Kind::Isolated
                } else {
                    Kind::Wire
                };
                for (k, c) in channels.iter().enumerate() {
                    let (ab, ba) = channel_flow(ckt, i, k, c);
                    if ab {
                        self.link(i, one(&c.a), one(&c.b), kind);
                    }
                    if ba {
                        self.link(i, one(&c.b), one(&c.a), kind);
                    }
                }
            }
            Some(DeviceModel::LogicGate {
                in_pins, out_pins, ..
            }) => self.link(i, in_pins, out_pins, Kind::Control),
            Some(DeviceModel::Comparator { channels, .. }) => {
                for c in channels {
                    self.link(i, one(&c.inp), one(&c.out), Kind::Control);
                    self.link(i, one(&c.inm), one(&c.out), Kind::Control);
                }
            }
            Some(DeviceModel::ProtectionIc {
                protected_pairs, ..
            }) => {
                for [hv, lv] in protected_pairs {
                    self.link(i, one(hv), one(lv), Kind::Wire);
                    self.link(i, one(lv), one(hv), Kind::Wire);
                }
            }
            // Supervisors and similar simple parts: any input can decide any output.
            Some(DeviceModel::Ic {
                i2c_pins, spi_pins, ..
            }) if i2c_pins.is_empty() && spi_pins.is_empty() => {
                let Some(truth) = part.truth else { return };
                let pins = |dirs: &[&str]| -> Vec<String> {
                    truth
                        .pins
                        .iter()
                        .filter(|p| dirs.contains(&p.direction.as_str()))
                        .map(|p| p.pin_id.clone())
                        .collect()
                };
                self.link(
                    i,
                    &pins(&["input"]),
                    &pins(&["output", "open_drain"]),
                    Kind::Control,
                );
            }
            _ => {}
        }
    }

    /// Everything reachable from `starts`. A supply node stops a search unless the search
    /// started there or gained control of it, because a pull-up does not control its rail.
    pub fn search(&self, starts: impl IntoIterator<Item = Node>, scope: Scope) -> ReachMap {
        let mut best: ReachMap = BTreeMap::new();
        let mut queue: Vec<(Node, bool)> = Vec::new();
        // Supplies that the search started on or gained control of.
        let mut owned_supplies: BTreeSet<Node> = BTreeSet::new();
        for n in starts {
            best.insert(n, (0.0, None));
            owned_supplies.insert(n);
            queue.push((n, true));
        }
        while let Some((node, owned)) = queue.pop() {
            let supply = self.tree.supply_nodes.contains(&node);
            if supply && !owned {
                continue;
            }
            let ohm = best[&node].0;
            for e in &self.edges[node] {
                let control = e.kind == Kind::Control;
                if scope == Scope::Conduction && e.kind != Kind::Wire {
                    continue;
                }
                // Rails pass control downstream; signals do so only through real inputs.
                let total = if control { 0.0 } else { ohm + e.ohm };
                // Control counts even when a wire already reached the supply at zero ohm.
                let gains_supply = control
                    && self.tree.supply_nodes.contains(&e.to)
                    && owned_supplies.insert(e.to);
                let better = best.get(&e.to).is_none_or(|(b, _)| total < *b);
                if better || gains_supply {
                    best.insert(e.to, (total, Some(node)));
                    queue.push((e.to, control));
                }
            }
        }
        best
    }

    /// Net labels from the source of a search to `node`, for diagnostics.
    pub fn path(&self, map: &ReachMap, node: Node) -> String {
        let mut names = vec![self.ckt.label(node)];
        let mut cur = node;
        while let Some((_, Some(prev))) = map.get(&cur) {
            names.push(self.ckt.label(*prev));
            cur = *prev;
            if names.len() > 12 {
                names.push("...");
                break;
            }
        }
        names.reverse();
        names.join(" -> ")
    }
}
