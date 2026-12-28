//! Exact modified-nodal analysis over the contracted circuit.
//!
//! Resistors, thermistors, diode junctions, Zener clamps, and MOSFET channels form an active-set
//! linear network that is solved with dense Gaussian elimination. Multi-corner transient physics
//! stays in SPICE; this module only answers DC threshold, divider, and leakage questions.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::device_model::DeviceModel;
use crate::verify::circuit::{Circuit, Node};

/// Series resistance used for conducting junctions and closed switches.
const R_ON_OHM: f64 = 0.01;
/// Keeps nodes that are momentarily isolated during active-set iteration solvable.
const G_MIN_S: f64 = 1e-13;
/// Default silicon junction drop for MOSFET body diodes.
const BODY_DIODE_V: f64 = 0.6;

/// Solve `a * x = b` by Gaussian elimination with partial pivoting.
/// Returns `None` for a non-square, singular, or non-finite system.
pub fn solve_linear_system(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    if a.len() != n || a.iter().any(|row| row.len() != n) {
        return None;
    }
    let scale = a
        .iter()
        .flatten()
        .fold(0.0f64, |m, v| m.max(v.abs()))
        .max(f64::MIN_POSITIVE);
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if !a[pivot][col].is_finite() || a[pivot][col].abs() <= scale * 1e-18 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in (col + 1)..n {
            let factor = a[row][col] / a[col][col];
            if factor == 0.0 {
                continue;
            }
            let (upper, lower) = a.split_at_mut(row);
            for (dst, src) in lower[0][col..].iter_mut().zip(&upper[col][col..]) {
                *dst -= factor * src;
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let tail: f64 = ((row + 1)..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - tail) / a[row][row];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// Voltages of a network of resistors alone. `links` are `(a, b, ohm)`, `fixed` nodes are ideal
/// sources, and only free nodes that connect to a node in `near` take part. The result also
/// holds the fixed nodes. `None` means that the network has no unique solution.
pub fn solve_resistors(
    links: &[(Node, Node, f64)],
    fixed: &BTreeMap<Node, f64>,
    near: &BTreeSet<Node>,
) -> Option<BTreeMap<Node, f64>> {
    let mut index: BTreeMap<Node, usize> = BTreeMap::new();
    loop {
        let before = index.len();
        for &(a, b, _) in links {
            for (this, other) in [(a, b), (b, a)] {
                let next = index.len();
                let reached = near.contains(&this) || index.contains_key(&this);
                if reached && !fixed.contains_key(&other) {
                    index.entry(other).or_insert(next);
                }
            }
        }
        if index.len() == before {
            break;
        }
    }
    let n = index.len();
    let (mut g, mut rhs) = (vec![vec![0.0; n]; n], vec![0.0; n]);
    for &(a, b, ohm) in links.iter().filter(|(a, b, _)| a != b) {
        for (this, other) in [(a, b), (b, a)] {
            let Some(&i) = index.get(&this) else { continue };
            g[i][i] += 1.0 / ohm;
            match index.get(&other) {
                Some(&j) => g[i][j] -= 1.0 / ohm,
                None => rhs[i] += fixed.get(&other)? / ohm,
            }
        }
    }
    let x = solve_linear_system(g, rhs)?;
    let mut volts = fixed.clone();
    volts.extend(index.into_iter().map(|(node, i)| (node, x[i])));
    Some(volts)
}

/// Thermistor corner: both extremes are always evaluated by safety checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NtcCorner {
    Hot,
    Cold,
}

impl NtcCorner {
    pub const BOTH: [Self; 2] = [Self::Hot, Self::Cold];
}

/// Which end of the gate-threshold window decides that a channel conducts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VthCorner {
    Min,
    Max,
}

#[derive(Debug, Clone, Copy)]
enum Element {
    Resistor {
        a: Node,
        b: Node,
        ohm: f64,
    },
    Junction {
        a: Node,
        k: Node,
        vf: f64,
    },
    Zener {
        a: Node,
        k: Node,
        vz: f64,
    },
    Channel {
        g: Node,
        d: Node,
        s: Node,
        pmos: bool,
        vth: f64,
        ohm: f64,
    },
}

impl Element {
    fn ends(&self) -> (Node, Node) {
        match *self {
            Self::Resistor { a, b, .. } => (a, b),
            Self::Junction { a, k, .. } | Self::Zener { a, k, .. } => (a, k),
            Self::Channel { d, s, .. } => (d, s),
        }
    }
}

/// Conditions for one DC operating point.
#[derive(Debug, Clone)]
pub struct DcCase {
    /// Nodes held by an ideal source.
    pub fixed: BTreeMap<Node, f64>,
    /// Extra closed connections (switch poles in their selected position).
    pub closed: Vec<(Node, Node)>,
    /// Current drawn out of a node, in amps.
    pub sink_a: Vec<(Node, f64)>,
    pub ntc: NtcCorner,
    pub vth: VthCorner,
    /// Overrides the thermistor resistance of one part (index, ohms).
    pub ntc_override: Option<(usize, f64)>,
    /// Parts left out of the network.
    pub skip: BTreeSet<usize>,
    /// Resistance factors of single parts, for tolerance corners.
    pub scale: BTreeMap<usize, f64>,
}

impl DcCase {
    pub fn new(fixed: BTreeMap<Node, f64>, ntc: NtcCorner) -> Self {
        Self {
            fixed,
            closed: Vec::new(),
            sink_a: Vec::new(),
            ntc,
            vth: VthCorner::Max,
            ntc_override: None,
            skip: BTreeSet::new(),
            scale: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DcSolution {
    pub volts: BTreeMap<Node, f64>,
    /// Current leaving each fixed node into the network, in amps.
    pub source_a: BTreeMap<Node, f64>,
}

/// Per-node element index of a circuit.
pub struct DcNetwork {
    elements: Vec<(usize, Element, Element)>,
    by_node: Vec<Vec<usize>>,
    ntc_parts: BTreeMap<usize, (Node, Node, f64, f64)>,
}

impl DcNetwork {
    pub fn build(ckt: &Circuit<'_>) -> Self {
        let mut net = Self {
            elements: Vec::new(),
            by_node: vec![Vec::new(); ckt.node_count()],
            ntc_parts: BTreeMap::new(),
        };
        for idx in 0..ckt.parts.len() {
            net.add_part(ckt, idx);
        }
        net
    }

    /// Store an element whose value may differ between the two corners.
    fn push(&mut self, part: usize, lo: Element, hi: Element) {
        let (a, b) = lo.ends();
        if a == b {
            return;
        }
        let id = self.elements.len();
        self.elements.push((part, lo, hi));
        self.by_node[a].push(id);
        self.by_node[b].push(id);
    }

    fn add_part(&mut self, ckt: &Circuit<'_>, idx: usize) {
        let part = ckt.parts[idx];
        let pin = |p: &str| ckt.pin_node(idx, p);
        if let Some((ohm, a, b)) = part.resistance() {
            if let (Some(a), Some(b)) = (pin(a), pin(b)) {
                let r = Element::Resistor { a, b, ohm };
                self.push(idx, r, r);
            }
            return;
        }
        match part.model {
            Some(DeviceModel::NtcThermistor {
                r_hot_ohm,
                r_cold_ohm,
                pin_a,
                pin_b,
                ..
            }) => {
                if let (Some(a), Some(b)) = (pin(pin_a), pin(pin_b)) {
                    self.ntc_parts.insert(idx, (a, b, *r_hot_ohm, *r_cold_ohm));
                    self.push(
                        idx,
                        Element::Resistor {
                            a,
                            b,
                            ohm: *r_hot_ohm,
                        },
                        Element::Resistor {
                            a,
                            b,
                            ohm: *r_cold_ohm,
                        },
                    );
                }
            }
            Some(DeviceModel::Diode {
                anode_pins,
                cathode_pins,
                v_fwd_v,
                ..
            }) => {
                for a in ckt.pin_nodes(idx, anode_pins) {
                    for k in ckt.pin_nodes(idx, cathode_pins) {
                        let j = Element::Junction { a, k, vf: *v_fwd_v };
                        self.push(idx, j, j);
                    }
                }
            }
            Some(DeviceModel::Zener {
                anode_pins,
                cathode_pins,
                v_fwd_v,
                v_zener_max_v,
                ..
            }) => {
                for a in ckt.pin_nodes(idx, anode_pins) {
                    for k in ckt.pin_nodes(idx, cathode_pins) {
                        let j = Element::Junction { a, k, vf: *v_fwd_v };
                        self.push(idx, j, j);
                        let z = Element::Zener {
                            a,
                            k,
                            vz: *v_zener_max_v,
                        };
                        self.push(idx, z, z);
                    }
                }
            }
            Some(DeviceModel::Mosfet {
                polarity,
                gate_pins,
                source_pins,
                drain_pins,
                v_th_min_v,
                v_th_max_v,
                r_ds_on_mohm,
                ..
            }) => {
                let pmos = polarity == "pmos";
                for s in ckt.pin_nodes(idx, source_pins) {
                    for d in ckt.pin_nodes(idx, drain_pins) {
                        let (a, k) = if pmos { (d, s) } else { (s, d) };
                        let j = Element::Junction {
                            a,
                            k,
                            vf: BODY_DIODE_V,
                        };
                        self.push(idx, j, j);
                        for g in ckt.pin_nodes(idx, gate_pins) {
                            let ohm = (r_ds_on_mohm * 1e-3).max(R_ON_OHM);
                            let ch = |vth: f64| Element::Channel {
                                g,
                                d,
                                s,
                                pmos,
                                vth: vth.abs(),
                                ohm,
                            };
                            self.push(idx, ch(*v_th_min_v), ch(*v_th_max_v));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn ntc_nodes(&self, part: usize) -> Option<(Node, Node)> {
        self.ntc_parts.get(&part).map(|&(a, b, ..)| (a, b))
    }

    fn resolve(&self, id: usize, case: &DcCase) -> Element {
        let (part, lo, hi) = &self.elements[id];
        if let (Element::Resistor { a, b, ohm }, Some(k)) = (lo, case.scale.get(part)) {
            return Element::Resistor {
                a: *a,
                b: *b,
                ohm: ohm * k,
            };
        }
        match lo {
            Element::Resistor { a, b, .. } => match case.ntc_override {
                Some((p, ohm)) if p == *part => Element::Resistor { a: *a, b: *b, ohm },
                _ if case.ntc == NtcCorner::Cold => *hi,
                _ => *lo,
            },
            _ if case.vth == VthCorner::Max => *hi,
            _ => *lo,
        }
    }

    /// Parts that own the given elements.
    pub fn parts_of(&self, elements: &BTreeSet<usize>) -> BTreeSet<usize> {
        elements.iter().map(|&id| self.elements[id].0).collect()
    }

    /// Nodes electrically coupled to `starts` (stopping at fixed nodes) and the elements used.
    pub fn component(&self, starts: &[Node], case: &DcCase) -> (BTreeSet<Node>, BTreeSet<usize>) {
        let mut nodes: BTreeSet<Node> = starts.iter().copied().collect();
        let mut stack: Vec<Node> = starts.to_vec();
        let mut used = BTreeSet::new();
        while let Some(n) = stack.pop() {
            if case.fixed.contains_key(&n) {
                continue;
            }
            let mut visit = |m: Node| {
                if nodes.insert(m) {
                    stack.push(m);
                }
            };
            for &id in &self.by_node[n] {
                if case.skip.contains(&self.elements[id].0) || !used.insert(id) {
                    continue;
                }
                let (a, b) = self.elements[id].1.ends();
                visit(a);
                visit(b);
                if let Element::Channel { g, .. } = self.elements[id].1 {
                    visit(g);
                }
            }
            for &(a, b) in &case.closed {
                if a == n || b == n {
                    visit(a);
                    visit(b);
                }
            }
        }
        (nodes, used)
    }

    /// Solve the component containing `starts`. Nodes with no conducting path to any source are
    /// omitted from the result (floating). `None` means the active set did not converge.
    pub fn solve(&self, starts: &[Node], case: &DcCase) -> Option<DcSolution> {
        let (nodes, used) = self.component(starts, case);
        let mut elems: Vec<Element> = used.iter().map(|&id| self.resolve(id, case)).collect();
        for &(a, b) in &case.closed {
            if a != b && nodes.contains(&a) && nodes.contains(&b) {
                elems.push(Element::Resistor {
                    a,
                    b,
                    ohm: R_ON_OHM,
                });
            }
        }
        let free: Vec<Node> = nodes
            .iter()
            .copied()
            .filter(|n| !case.fixed.contains_key(n))
            .collect();
        let index: BTreeMap<Node, usize> = free.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let mut on: Vec<bool> = elems
            .iter()
            .map(|e| matches!(e, Element::Resistor { .. }))
            .collect();
        let mut seen: BTreeSet<Vec<bool>> = BTreeSet::new();

        loop {
            if !seen.insert(on.clone()) {
                return None;
            }
            let volts = self.linear_pass(&elems, &on, case, &free, &index)?;
            let live = grounded_nodes(&elems, &on, case, &nodes);
            let flip = elems
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let excess = violation(e, on[i], &volts, &live);
                    (excess > 1e-7).then_some((i, excess))
                })
                .max_by(|x, y| x.1.total_cmp(&y.1));
            if let Some((i, _)) = flip {
                on[i] = !on[i];
                continue;
            }
            let mut source_a: BTreeMap<Node, f64> = BTreeMap::new();
            for (e, _) in elems.iter().zip(&on).filter(|(_, on)| **on) {
                let (a, b) = e.ends();
                let i = branch_current(e, &volts);
                if case.fixed.contains_key(&a) {
                    *source_a.entry(a).or_default() += i;
                }
                if case.fixed.contains_key(&b) {
                    *source_a.entry(b).or_default() -= i;
                }
            }
            let volts = volts
                .into_iter()
                .filter(|(n, _)| live.contains(n))
                .collect();
            return Some(DcSolution { volts, source_a });
        }
    }

    fn linear_pass(
        &self,
        elems: &[Element],
        on: &[bool],
        case: &DcCase,
        free: &[Node],
        index: &BTreeMap<Node, usize>,
    ) -> Option<BTreeMap<Node, f64>> {
        let n = free.len();
        let mut g = vec![vec![0.0; n]; n];
        let mut rhs = vec![0.0; n];
        for (i, row) in g.iter_mut().enumerate() {
            row[i] = G_MIN_S;
        }
        for (node, amps) in &case.sink_a {
            if let Some(&i) = index.get(node) {
                rhs[i] -= amps;
            }
        }
        for (e, _) in elems.iter().zip(on).filter(|(_, on)| **on) {
            let (a, b) = e.ends();
            let (ohm, drop) = stamp(e);
            let y = 1.0 / ohm;
            for (this, other, offset) in [(a, b, drop), (b, a, -drop)] {
                let Some(&i) = index.get(&this) else { continue };
                g[i][i] += y;
                rhs[i] += y * offset;
                match index.get(&other) {
                    Some(&j) => g[i][j] -= y,
                    None => rhs[i] += y * case.fixed.get(&other).copied().unwrap_or(0.0),
                }
            }
        }
        let x = solve_linear_system(g, rhs)?;
        let mut volts = case.fixed.clone();
        volts.extend(free.iter().copied().zip(x));
        Some(volts)
    }
}

/// Series resistance and forward offset (`V_a - V_b` at zero current) of a conducting element.
fn stamp(e: &Element) -> (f64, f64) {
    match *e {
        Element::Resistor { ohm, .. } | Element::Channel { ohm, .. } => (ohm, 0.0),
        Element::Junction { vf, .. } => (R_ON_OHM, vf),
        Element::Zener { vz, .. } => (R_ON_OHM, -vz),
    }
}

fn branch_current(e: &Element, volts: &BTreeMap<Node, f64>) -> f64 {
    let (a, b) = e.ends();
    let v = |n: &Node| volts.get(n).copied().unwrap_or(0.0);
    let (ohm, drop) = stamp(e);
    (v(&a) - v(&b) - drop) / ohm
}

/// How strongly an element contradicts its assumed state (`<= 0` means consistent).
fn violation(e: &Element, on: bool, volts: &BTreeMap<Node, f64>, live: &BTreeSet<Node>) -> f64 {
    let v = |n: Node| volts.get(&n).copied().unwrap_or(0.0);
    match *e {
        Element::Resistor { .. } => 0.0,
        Element::Junction { a, k, vf } => {
            if on {
                -branch_current(e, volts) * R_ON_OHM
            } else if live.contains(&a) {
                v(a) - v(k) - vf
            } else {
                0.0
            }
        }
        Element::Zener { a, k, vz } => {
            if on {
                branch_current(e, volts) * R_ON_OHM
            } else if live.contains(&k) {
                v(k) - v(a) - vz
            } else {
                0.0
            }
        }
        Element::Channel {
            g, d, s, pmos, vth, ..
        } => {
            // The channel is symmetric: the lower (NMOS) or higher (PMOS) end acts as source.
            // A floating end has no voltage of its own, so only the driven ends count.
            let ends = [d, s].into_iter().filter(|n| live.contains(n)).map(v);
            let drive = if !live.contains(&g) {
                -1.0
            } else if pmos {
                ends.reduce(f64::max).map_or(-1.0, |src| src - v(g) - vth)
            } else {
                ends.reduce(f64::min).map_or(-1.0, |src| v(g) - src - vth)
            };
            if on { -drive } else { drive }
        }
    }
}

/// Nodes with a conducting path to a fixed node under the present active set.
fn grounded_nodes(
    elems: &[Element],
    on: &[bool],
    case: &DcCase,
    nodes: &BTreeSet<Node>,
) -> BTreeSet<Node> {
    let mut live: BTreeSet<Node> = nodes
        .iter()
        .copied()
        .filter(|n| case.fixed.contains_key(n))
        .collect();
    loop {
        let before = live.len();
        for (e, _) in elems.iter().zip(on).filter(|(_, on)| **on) {
            let (a, b) = e.ends();
            if live.contains(&a) || live.contains(&b) {
                live.insert(a);
                live.insert(b);
            }
        }
        if live.len() == before {
            return live;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::solve_linear_system;

    #[test]
    fn solves_with_pivoting_and_rejects_singular() {
        let x = solve_linear_system(vec![vec![0.0, 2.0], vec![1.0, 1.0]], vec![4.0, 3.0])
            .expect("regular system");
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
        assert!(
            solve_linear_system(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none()
        );
        assert!(solve_linear_system(vec![vec![1.0]], vec![1.0, 2.0]).is_none());
    }
}
