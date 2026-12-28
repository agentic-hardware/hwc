//! Contracted circuit view shared by every electrical verifier.
//!
//! Closed links (`r <= 0.05 ohm` jumpers, shunts, two-pin power links) and inductors are merged
//! with an exact Union-Find **before** any conductance matrix is built, so a zero-ohm part can
//! never be dropped or turned into an infinite conductance.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::device_model::{DeviceModel, SpdtPole};
use crate::ir::loader::LoadedDesign;
use crate::ir::model::{Instance, RailSpec};
use crate::ir::netlist::NetlistGraph;
use crate::ir::truth::ComponentTruth;

pub type Node = usize;

/// Links at or below this resistance are contracted into one node.
pub const LINK_MAX_OHM: f64 = 0.05;

#[derive(Debug, Clone, Copy)]
pub struct Part<'a> {
    pub inst: &'a Instance,
    pub model: Option<&'a DeviceModel>,
    pub truth: Option<&'a ComponentTruth>,
}

#[derive(Debug, Clone, Copy)]
pub struct Endpoint<'a> {
    pub part: usize,
    pub pin: &'a str,
    pub name: &'a str,
    pub dir: &'a str,
    pub abs_min_v: Option<f64>,
    pub abs_max_v: f64,
}

pub struct Circuit<'a> {
    pub design: &'a LoadedDesign,
    pub netlist: &'a NetlistGraph,
    pub parts: Vec<Part<'a>>,
    pub gnd: Option<Node>,
    pub eps: Vec<Vec<Endpoint<'a>>>,
    pub nets_in: Vec<Vec<&'a str>>,
    /// Declared rails attached to each node.
    pub rails_at: Vec<Vec<&'a RailSpec>>,
    node_of: BTreeMap<&'a str, Node>,
    rail_node: BTreeMap<&'a str, Node>,
}

struct UnionFind(Vec<usize>);

impl UnionFind {
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            self.0[hi] = lo;
        }
    }
}

/// Net names that denote a system ground on their own.
pub fn is_ground_name(net: &str) -> bool {
    matches!(
        net.to_ascii_uppercase().as_str(),
        "GND" | "AGND" | "DGND" | "PGND" | "VSS" | "VSSA" | "0"
    )
}

/// Canonical system ground: the net carrying the most `ground`-direction pins (`GND` wins ties).
pub fn canonical_ground(netlist: &NetlistGraph) -> Option<&str> {
    netlist
        .nets
        .iter()
        .map(|(net, eps)| {
            let count = eps.iter().filter(|e| e.direction == "ground").count();
            (count, is_ground_name(net), net.as_str())
        })
        .filter(|(count, named, _)| *count > 0 || *named)
        .max_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(b.2.cmp(a.2)))
        .map(|(_, _, net)| net)
}

impl<'a> Part<'a> {
    pub fn is_connector(&self) -> bool {
        matches!(self.model, Some(DeviceModel::Connector { .. }))
    }

    /// Two-terminal and purely passive parts that can never originate a signal.
    pub fn is_passive(&self) -> bool {
        matches!(
            self.model,
            Some(
                DeviceModel::Resistor { .. }
                    | DeviceModel::NtcThermistor { .. }
                    | DeviceModel::Capacitor { .. }
                    | DeviceModel::Inductor { .. }
                    | DeviceModel::JumperLink { .. }
                    | DeviceModel::Diode { .. }
                    | DeviceModel::Zener { .. }
                    | DeviceModel::Tvs { .. }
                    | DeviceModel::Mosfet { .. }
                    | DeviceModel::SpdtSwitch { .. }
                    | DeviceModel::MomentarySwitch { .. }
            )
        ) || self.inst.role == "power_link"
    }

    /// The pin pair of a part that conducts DC with (near-)zero resistance, if any.
    fn link_pins(&self) -> Option<(&'a str, &'a str)> {
        match self.model? {
            DeviceModel::JumperLink {
                r_ohm,
                closed: true,
                pin_a,
                pin_b,
            } if *r_ohm <= LINK_MAX_OHM => Some((pin_a, pin_b)),
            DeviceModel::Resistor {
                r_ohm,
                pin_a,
                pin_b,
                ..
            } if *r_ohm <= LINK_MAX_OHM => Some((pin_a, pin_b)),
            DeviceModel::Inductor { pin_a, pin_b, .. } => Some((pin_a, pin_b)),
            DeviceModel::Connector { .. } if self.inst.role == "power_link" => {
                let mut it = self.inst.pins.keys();
                match (it.next(), it.next(), it.next()) {
                    (Some(a), Some(b), None) => Some((a, b)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Finite series resistance (`> LINK_MAX_OHM`) and its pins.
    pub fn resistance(&self) -> Option<(f64, &'a str, &'a str)> {
        match self.model? {
            DeviceModel::Resistor {
                r_ohm,
                pin_a,
                pin_b,
                ..
            } if *r_ohm > LINK_MAX_OHM => Some((*r_ohm, pin_a, pin_b)),
            DeviceModel::JumperLink {
                r_ohm,
                closed: true,
                pin_a,
                pin_b,
            } if *r_ohm > LINK_MAX_OHM => Some((*r_ohm, pin_a, pin_b)),
            _ => None,
        }
    }

    /// Lowest series resistance at any temperature. A thermistor counts at its hot corner, so
    /// that paths, pulls, and leakage are judged at their strongest.
    pub fn resistance_min(&self) -> Option<(f64, &'a str, &'a str)> {
        match self.model? {
            DeviceModel::NtcThermistor {
                r_hot_ohm,
                pin_a,
                pin_b,
                ..
            } => Some((*r_hot_ohm, pin_a, pin_b)),
            _ => self.resistance(),
        }
    }

    pub fn poles(&self) -> &'a [SpdtPole] {
        match self.model {
            Some(DeviceModel::SpdtSwitch { poles }) => poles,
            _ => &[],
        }
    }

    /// Supply pins declared by the device model.
    pub fn supply_pins(&self) -> Vec<&'a str> {
        let list = |v: &'a [String]| v.iter().map(String::as_str).collect::<Vec<_>>();
        match self.model {
            Some(DeviceModel::Ic { vcc_pins, .. }) => list(vcc_pins),
            Some(DeviceModel::Mcu { vdd_pins, .. }) => list(vdd_pins),
            Some(
                DeviceModel::LogicGate { vcc_pin, .. } | DeviceModel::Comparator { vcc_pin, .. },
            ) => {
                vec![vcc_pin.as_str()]
            }
            Some(DeviceModel::Isolator {
                vcca_pins,
                vccb_pins,
                ..
            }) => vcca_pins
                .iter()
                .chain(vccb_pins)
                .map(String::as_str)
                .collect(),
            Some(DeviceModel::ProtectionIc { vpwr_pins, .. }) => list(vpwr_pins),
            _ => Vec::new(),
        }
    }
}

impl<'a> Circuit<'a> {
    pub fn build(design: &'a LoadedDesign, netlist: &'a NetlistGraph) -> Self {
        let parts: Vec<Part<'a>> = netlist
            .instances_by_ref
            .values()
            .map(|inst| Part {
                inst,
                model: design.model_for(inst),
                truth: design.truth_for(inst),
            })
            .collect();
        let index_of: BTreeMap<&str, usize> = parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.inst.refdes.as_str(), i))
            .collect();

        let names: Vec<&'a str> = netlist.nets.keys().map(String::as_str).collect();
        let net_index: BTreeMap<&str, usize> =
            names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let mut uf = UnionFind((0..names.len()).collect());
        for part in &parts {
            if let Some((a, b)) = part.link_pins()
                && let (Some(na), Some(nb)) = (part.inst.pins.get(a), part.inst.pins.get(b))
            {
                uf.union(net_index[na.as_str()], net_index[nb.as_str()]);
            }
        }

        let mut compact: BTreeMap<usize, Node> = BTreeMap::new();
        let mut node_of = BTreeMap::new();
        let mut nets_in: Vec<Vec<&'a str>> = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let next = nets_in.len();
            let node = *compact.entry(uf.find(i)).or_insert(next);
            if node == nets_in.len() {
                nets_in.push(Vec::new());
            }
            nets_in[node].push(name);
            node_of.insert(*name, node);
        }

        let mut eps: Vec<Vec<Endpoint<'a>>> = vec![Vec::new(); nets_in.len()];
        for (net, list) in &netlist.nets {
            let node = node_of[net.as_str()];
            for e in list {
                eps[node].push(Endpoint {
                    part: index_of[e.refdes.as_str()],
                    pin: &e.pin_id,
                    name: &e.pin_name,
                    dir: &e.direction,
                    abs_min_v: e.abs_min_v,
                    abs_max_v: e.abs_max_v,
                });
            }
        }

        let mut rails_at: Vec<Vec<&'a RailSpec>> = vec![Vec::new(); nets_in.len()];
        let mut rail_node = BTreeMap::new();
        for rail in &design.manifest.rails {
            let node = node_of
                .get(rail.id.as_str())
                .or_else(|| rail.source_net.as_deref().and_then(|net| node_of.get(net)));
            if let Some(&node) = node {
                rails_at[node].push(rail);
                rail_node.insert(rail.id.as_str(), node);
            }
        }
        let gnd = canonical_ground(netlist).and_then(|g| node_of.get(g).copied());

        Self {
            design,
            netlist,
            parts,
            gnd,
            eps,
            nets_in,
            rails_at,
            node_of,
            rail_node,
        }
    }

    pub fn node_count(&self) -> usize {
        self.nets_in.len()
    }

    pub fn node(&self, net: &str) -> Option<Node> {
        self.node_of.get(net).copied()
    }

    pub fn rail_node(&self, rail_id: &str) -> Option<Node> {
        self.rail_node.get(rail_id).copied()
    }

    pub fn pin_node(&self, part: usize, pin: &str) -> Option<Node> {
        self.node(self.parts[part].inst.pins.get(pin)?)
    }

    pub fn pin_nodes(&self, part: usize, pins: &[String]) -> BTreeSet<Node> {
        pins.iter().filter_map(|p| self.pin_node(part, p)).collect()
    }

    pub fn is_gnd(&self, node: Node) -> bool {
        self.gnd == Some(node)
    }

    /// Human-readable node label (shortest net name, then alphabetical).
    pub fn label(&self, node: Node) -> &'a str {
        self.nets_in[node]
            .iter()
            .min_by_key(|n| (n.len(), **n))
            .copied()
            .unwrap_or("?")
    }

    pub fn refdes(&self, part: usize) -> &'a str {
        &self.parts[part].inst.refdes
    }

    pub fn parts_with_role(&self, role: &str) -> Vec<usize> {
        (0..self.parts.len())
            .filter(|&i| self.parts[i].inst.role == role)
            .collect()
    }

    /// Nodes of every wired pin of `part` whose truth name satisfies `pred`.
    pub fn nodes_by_pin_name(&self, part: usize, pred: impl Fn(&str) -> bool) -> BTreeSet<Node> {
        self.parts[part]
            .truth
            .map(|t| {
                t.pins
                    .iter()
                    .filter(|p| pred(&p.name))
                    .filter_map(|p| self.pin_node(part, &p.pin_id))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn domain_class(&self, domain: &str) -> &'a str {
        self.design
            .manifest
            .domains
            .iter()
            .find(|d| d.id == domain)
            .map(|d| d.class.as_str())
            .unwrap_or("")
    }

    pub fn domain_untrusted(&self, domain: &str) -> bool {
        self.design
            .manifest
            .domains
            .iter()
            .any(|d| d.id == domain && d.untrusted)
    }
}
