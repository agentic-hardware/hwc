//! Power tree: which nodes are supplies, how they are enabled, and which can ever be energised.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::device_model::DeviceModel;
use crate::ir::model::RailSpec;
use crate::verify::circuit::{Circuit, Node};
use crate::verify::logic::{Level, LogicSim, channel_flow};
use crate::verify::mna::{DcCase, DcNetwork, NtcCorner};

/// Output accuracy assumed for regulators that feed undeclared nodes.
const UNDECLARED_OUT_TOL: f64 = 0.03;
/// Guaranteed fraction of the supply at a CMOS output driving high.
pub(super) const VOH_FRACTION: f64 = 0.9;
/// Enable threshold assumed when the catalog gives none.
const DEFAULT_VIH_V: f64 = 1.2;
/// Above this many combinations, driver states are explored one at a time.
const MAX_STATES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyKind {
    Regulator,
    LoadSwitch,
    Efuse,
    Charger,
    Junction,
    /// Output pin of a module or IC that is fed from the same part's supply input.
    Derived,
}

#[derive(Debug, Clone, Copy)]
pub struct Enable {
    pub node: Option<Node>,
    pub active_low: bool,
    pub vil_v: Option<f64>,
    pub vih_v: f64,
}

#[derive(Debug, Clone)]
pub struct Supply {
    pub part: usize,
    pub kind: SupplyKind,
    pub vin: BTreeSet<Node>,
    pub vout: BTreeSet<Node>,
    pub en: Option<Enable>,
}

/// Voltage seen at an enable pin for one combination of switch and driver states.
#[derive(Debug, Clone, Copy)]
pub struct EnableState {
    /// `(min, max)` over rail and thermistor corners; `None` when the pin floats.
    pub range: Option<(f64, f64)>,
    /// Number of releasable (three-state or open-drain) drivers that are active.
    pub active: usize,
    pub has_drivers: bool,
}

pub struct PowerTree {
    pub supplies: Vec<Supply>,
    pub net: DcNetwork,
    pub volts: Vec<Option<(f64, f64)>>,
    pub supply_nodes: BTreeSet<Node>,
    /// Nodes energised from outside the board (connectors, cells).
    pub roots: BTreeSet<Node>,
    pub live: BTreeSet<Node>,
}

struct Driver {
    node: Node,
    /// Voltage range for each selectable state; `None` is high impedance.
    states: Vec<Option<(f64, f64)>>,
    releasable: bool,
}

pub fn rail_range(rail: &RailSpec) -> (f64, f64) {
    let tol = rail.v_nom_v.abs() * rail.v_tol_pct / 100.0;
    (rail.v_nom_v - tol, rail.v_nom_v + tol)
}

fn supplies_of(ckt: &Circuit<'_>, idx: usize) -> Vec<Supply> {
    let part = ckt.parts[idx];
    let nodes = |pins: &[String]| ckt.pin_nodes(idx, pins);
    let make = |kind, vin, vout, en| Supply {
        part: idx,
        kind,
        vin,
        vout,
        en,
    };
    match part.model {
        Some(DeviceModel::Regulator {
            vin_pins,
            vout_pins,
            en_pin,
            en_active_low,
            en_vil_max_v,
            en_vih_min_v,
            ..
        }) => {
            let en = en_pin.as_ref().map(|p| Enable {
                node: ckt.pin_node(idx, p),
                active_low: *en_active_low,
                vil_v: *en_vil_max_v,
                vih_v: en_vih_min_v.unwrap_or(DEFAULT_VIH_V),
            });
            vec![make(
                SupplyKind::Regulator,
                nodes(vin_pins),
                nodes(vout_pins),
                en,
            )]
        }
        Some(DeviceModel::LoadSwitch {
            vin_pins,
            vout_pins,
            en_pin,
            en_active_low,
            en_vil_max_v,
            en_vih_min_v,
            ..
        }) => {
            let en = Enable {
                node: ckt.pin_node(idx, en_pin),
                active_low: *en_active_low,
                vil_v: (*en_vil_max_v > 0.0).then_some(*en_vil_max_v),
                vih_v: *en_vih_min_v,
            };
            vec![make(
                SupplyKind::LoadSwitch,
                nodes(vin_pins),
                nodes(vout_pins),
                Some(en),
            )]
        }
        Some(DeviceModel::Efuse {
            vin_pins,
            vout_pins,
            en_uvlo_pin,
            v_ref_v,
            ..
        }) => {
            let en = Enable {
                node: ckt.pin_node(idx, en_uvlo_pin),
                active_low: false,
                vil_v: None,
                vih_v: *v_ref_v,
            };
            vec![make(
                SupplyKind::Efuse,
                nodes(vin_pins),
                nodes(vout_pins),
                Some(en),
            )]
        }
        Some(DeviceModel::Charger {
            vbus_pins,
            bat_pins,
            sys_pins,
            regn_pin,
            ..
        }) => {
            let vbus = nodes(vbus_pins);
            let input = vbus.union(&nodes(bat_pins)).copied().collect();
            let mut out = vec![make(SupplyKind::Charger, input, nodes(sys_pins), None)];
            if let Some(p) = regn_pin {
                let regn = nodes(std::slice::from_ref(p));
                out.push(make(SupplyKind::Charger, vbus, regn, None));
            }
            out
        }
        Some(DeviceModel::Diode {
            anode_pins,
            cathode_pins,
            ..
        }) => {
            let rails = nodes(cathode_pins)
                .into_iter()
                .filter(|n| !ckt.rails_at[*n].is_empty())
                .collect();
            vec![make(SupplyKind::Junction, nodes(anode_pins), rails, None)]
        }
        Some(
            DeviceModel::Connector { .. }
            | DeviceModel::Ic { .. }
            | DeviceModel::ProtectionIc { .. },
        ) => {
            let by_dir = |dir: &str| -> BTreeSet<Node> {
                ckt.parts[idx]
                    .truth
                    .map(|t| {
                        t.pins
                            .iter()
                            .filter(|p| p.direction == dir)
                            .filter_map(|p| ckt.pin_node(idx, &p.pin_id))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let vin = by_dir("power_in");
            if vin.is_empty() {
                return Vec::new();
            }
            vec![make(SupplyKind::Derived, vin, by_dir("power_out"), None)]
        }
        _ => Vec::new(),
    }
}

/// Connector pins that bring energy onto the board from outside.
fn is_root(ckt: &Circuit<'_>, node: Node) -> bool {
    ckt.eps[node].iter().any(|e| {
        let part = ckt.parts[e.part];
        let external = matches!(
            part.model,
            Some(DeviceModel::Connector {
                is_external: true,
                ..
            })
        );
        let source = external
            || !ckt.rails_at[node].is_empty()
            || matches!(part.inst.role.as_str(), "battery_connector" | "coin_cell");
        part.is_connector() && matches!(e.dir, "power_in" | "power_out") && source
    })
}

impl PowerTree {
    pub fn solve(ckt: &Circuit<'_>) -> Self {
        let mut supplies: Vec<Supply> = Vec::new();
        for idx in 0..ckt.parts.len() {
            for mut s in supplies_of(ckt, idx) {
                s.vout.retain(|n| !ckt.is_gnd(*n));
                if !s.vout.is_empty() {
                    supplies.push(s);
                }
            }
        }
        let driven: BTreeSet<Node> = supplies.iter().flat_map(|s| s.vout.clone()).collect();
        let mut supply_nodes = driven.clone();
        let mut volts: Vec<Option<(f64, f64)>> = vec![None; ckt.node_count()];
        for (node, rails) in ckt.rails_at.iter().enumerate() {
            if let Some(rail) = rails.first() {
                volts[node] = Some(rail_range(rail));
                supply_nodes.insert(node);
            }
        }
        let live: BTreeSet<Node> = (0..ckt.node_count())
            .filter(|n| !ckt.is_gnd(*n) && !driven.contains(n) && is_root(ckt, *n))
            .collect();
        supply_nodes.extend(&live);
        let mut tree = Self {
            supplies,
            net: DcNetwork::build(ckt),
            volts,
            supply_nodes,
            roots: live.clone(),
            live,
        };
        loop {
            let mut grew = false;
            for i in 0..tree.supplies.len() {
                let s = tree.supplies[i].clone();
                let feeding = s.vin.iter().any(|n| tree.live.contains(n));
                if !feeding
                    || s.vout.iter().all(|n| tree.live.contains(n))
                    || s.en.is_some_and(|en| !tree.can_enable(ckt, &en))
                {
                    continue;
                }
                for &n in &s.vout {
                    if tree.volts[n].is_none() {
                        tree.volts[n] = tree.output_range(ckt, &s);
                    }
                    grew |= tree.live.insert(n);
                }
            }
            if !grew {
                return tree;
            }
        }
    }

    fn output_range(&self, ckt: &Circuit<'_>, s: &Supply) -> Option<(f64, f64)> {
        let nominal = match (s.kind, ckt.parts[s.part].model) {
            (
                SupplyKind::Regulator,
                Some(DeviceModel::Regulator {
                    v_out_fixed_v: Some(v),
                    ..
                }),
            ) => *v,
            (SupplyKind::Regulator, _) => self.feedback_setpoint(ckt, s.part)?,
            (SupplyKind::LoadSwitch | SupplyKind::Efuse, _) => {
                return s.vin.iter().find_map(|n| self.volts[*n]);
            }
            _ => return None,
        };
        Some((
            nominal * (1.0 - UNDECLARED_OUT_TOL),
            nominal * (1.0 + UNDECLARED_OUT_TOL),
        ))
    }

    pub fn can_enable(&self, ckt: &Circuit<'_>, en: &Enable) -> bool {
        let Some(node) = en.node else { return false };
        self.enable_states(ckt, node).iter().any(|s| {
            s.range.is_some_and(|(lo, hi)| {
                if en.active_low {
                    hi <= en.vil_v.unwrap_or(0.4)
                } else {
                    lo >= en.vih_v - 1e-9
                }
            })
        })
    }

    /// Ideal-source voltages for a corner: live supplies at `min`/`max`, dead ones at 0 V.
    pub fn fixed(&self, ckt: &Circuit<'_>, max: bool) -> BTreeMap<Node, f64> {
        let mut fixed = BTreeMap::new();
        for &n in &self.supply_nodes {
            match (self.live.contains(&n), self.volts[n]) {
                (true, Some((lo, hi))) => {
                    fixed.insert(n, if max { hi } else { lo });
                }
                (false, _) => {
                    fixed.insert(n, 0.0);
                }
                (true, None) => {}
            }
        }
        if let Some(g) = ckt.gnd {
            fixed.insert(g, 0.0);
        }
        fixed
    }

    /// Supply voltage of the side of `part` that drives `pin`, if it is live.
    pub fn drive_supply(&self, ckt: &Circuit<'_>, part: usize, pin: &str) -> Option<(f64, f64)> {
        let node = match ckt.parts[part].model? {
            DeviceModel::Isolator {
                vcca_pins,
                vccb_pins,
                channels,
                ..
            } => {
                let side_b = !vccb_pins.is_empty() && channels.iter().any(|c| c.b == pin);
                let pins = if side_b { vccb_pins } else { vcca_pins };
                ckt.pin_node(part, pins.first()?)?
            }
            _ => ckt.pin_node(part, ckt.parts[part].supply_pins().first()?)?,
        };
        if self.live.contains(&node) {
            self.volts[node]
        } else {
            None
        }
    }

    fn drivers(
        &self,
        ckt: &Circuit<'_>,
        nodes: &BTreeSet<Node>,
        fixed: &BTreeMap<Node, f64>,
    ) -> Vec<Driver> {
        let sim = LogicSim::new(ckt, &self.supply_nodes, self.live.clone());
        let mut out = Vec::new();
        for &node in nodes.iter().filter(|n| !fixed.contains_key(n)) {
            for ep in &ckt.eps[node] {
                let high = self
                    .drive_supply(ckt, ep.part, ep.pin)
                    .map(|(lo, hi)| (lo * VOH_FRACTION, hi));
                let low = Some((0.0, 0.0));
                let (states, releasable) = match ckt.parts[ep.part].model {
                    Some(DeviceModel::Mcu { reset_pin, .. }) => {
                        if reset_pin.as_deref() == Some(ep.pin) || high.is_none() {
                            (vec![None, low], true)
                        } else {
                            (vec![None, low, high], true)
                        }
                    }
                    Some(DeviceModel::LogicGate { out_pins, .. })
                        if out_pins.iter().any(|p| p == ep.pin) =>
                    {
                        match (high, sim.level(node)) {
                            (None, _) => (vec![None], false),
                            (_, Level::Low) => (vec![low], false),
                            (_, Level::High) => (vec![high], false),
                            _ => (vec![low, high], false),
                        }
                    }
                    Some(DeviceModel::Isolator { channels, .. })
                        if channels.iter().enumerate().any(|(i, c)| {
                            let (ab, ba) = channel_flow(ckt, ep.part, i, c);
                            (c.b == ep.pin && ab) || (c.a == ep.pin && ba)
                        }) =>
                    {
                        (vec![None, low, high], true)
                    }
                    Some(DeviceModel::Comparator { channels, .. })
                        if channels.iter().any(|c| c.out == ep.pin) =>
                    {
                        (vec![None, low], true)
                    }
                    Some(_) if ckt.parts[ep.part].is_passive() => continue,
                    Some(_) if ep.dir == "open_drain" => (vec![None, low], true),
                    Some(DeviceModel::Ic { .. }) if ep.dir == "output" => (vec![low, high], false),
                    _ => continue,
                };
                out.push(Driver {
                    node,
                    states,
                    releasable,
                });
            }
        }
        out
    }

    /// Every reachable voltage range at `node` over switch positions and driver states.
    pub fn enable_states(&self, ckt: &Circuit<'_>, node: Node) -> Vec<EnableState> {
        let fixed = [self.fixed(ckt, false), self.fixed(ckt, true)];
        if let (Some(lo), Some(hi)) = (fixed[0].get(&node), fixed[1].get(&node)) {
            return vec![EnableState {
                range: Some((*lo, *hi)),
                active: 0,
                has_drivers: false,
            }];
        }
        // The component with every switch position closed bounds the relevant poles and drivers.
        let mut all_poles: Vec<Vec<(Node, Node)>> = Vec::new();
        for i in 0..ckt.parts.len() {
            for pole in ckt.parts[i].poles() {
                if let Some(com) = ckt.pin_node(i, &pole.com_pin) {
                    let ends = pole
                        .throws
                        .iter()
                        .map(|t| (com, ckt.pin_node(i, t).unwrap_or(com)));
                    all_poles.push(ends.collect());
                }
            }
        }
        let mut wide = DcCase::new(fixed[0].clone(), NtcCorner::Hot);
        wide.closed = all_poles.iter().flatten().copied().collect();
        let (nodes, _) = self.net.component(&[node], &wide);
        let free = |n: &Node| nodes.contains(n) && !fixed[0].contains_key(n);
        all_poles.retain(|p| p.iter().any(|(a, b)| free(a) || free(b)));
        let poles = all_poles;
        let drivers = self.drivers(ckt, &nodes, &fixed[0]);

        let radix: Vec<usize> = poles
            .iter()
            .map(Vec::len)
            .chain(drivers.iter().map(|d| d.states.len()))
            .collect();
        let mut out = Vec::new();
        for pick in combinations(&radix) {
            let (pole_pick, drv_pick) = pick.split_at(poles.len());
            let closed: Vec<(Node, Node)> =
                poles.iter().zip(pole_pick).map(|(p, i)| p[*i]).collect();
            let active = drivers
                .iter()
                .zip(drv_pick)
                .filter(|(d, i)| d.releasable && d.states[**i].is_some())
                .count();
            let mut range: Option<(f64, f64)> = None;
            let mut floating = false;
            for (corner, base) in fixed.iter().enumerate() {
                for ntc in NtcCorner::BOTH {
                    let mut case = DcCase::new(base.clone(), ntc);
                    case.closed.clone_from(&closed);
                    for (d, i) in drivers.iter().zip(drv_pick) {
                        if let Some((lo, hi)) = d.states[*i] {
                            case.fixed.insert(d.node, if corner == 1 { hi } else { lo });
                        }
                    }
                    let solved = self.net.solve(&[node], &case);
                    match solved.and_then(|s| s.volts.get(&node).copied()) {
                        Some(v) => {
                            range = Some(range.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))));
                        }
                        None => floating = true,
                    }
                }
            }
            out.push(EnableState {
                range: if floating { None } else { range },
                active,
                has_drivers: !drivers.is_empty() || !poles.is_empty(),
            });
        }
        out
    }

    /// Output voltage at which the feedback pin equals the reference, or `None` when the divider
    /// does not define one.
    pub fn feedback_setpoint(&self, ckt: &Circuit<'_>, part: usize) -> Option<f64> {
        let Some(DeviceModel::Regulator {
            vout_pins,
            fb_pin: Some(fb),
            v_ref_v: Some(v_ref),
            ..
        }) = ckt.parts[part].model
        else {
            return None;
        };
        let fb = ckt.pin_node(part, fb)?;
        let vout = *ckt.pin_nodes(part, vout_pins).first()?;
        self.trip_voltage(ckt, fb, vout, *v_ref)
    }

    /// Voltage on `source` that puts `sense` at `target`.
    pub fn trip_voltage(
        &self,
        ckt: &Circuit<'_>,
        sense: Node,
        source: Node,
        target: f64,
    ) -> Option<f64> {
        let case = DcCase::new(self.fixed(ckt, false), NtcCorner::Hot);
        self.trip_in(&case, sense, source, target)
    }

    /// The divider is linear below any clamp, so two operating points determine it exactly.
    fn trip_in(&self, base: &DcCase, sense: Node, source: Node, target: f64) -> Option<f64> {
        if sense == source {
            return Some(target);
        }
        let at = |v: f64| {
            let mut case = base.clone();
            case.fixed.insert(source, v);
            let solved = self.net.solve(&[sense], &case)?;
            solved.volts.get(&sense).copied()
        };
        let (v1, v2) = (at(target)?, at(2.0 * target)?);
        let slope = (v2 - v1) / target;
        (slope > 1e-6).then(|| target + (target - v1) / slope)
    }

    /// Lowest and highest trip voltage over resistor tolerance, reference tolerance (percent),
    /// and bias current (amps, either direction) at the sense pin. The trip voltage of a divider
    /// moves in one direction with each resistor, so the two extremes follow from the signs.
    pub fn trip_range(
        &self,
        ckt: &Circuit<'_>,
        (sense, source): (Node, Node),
        (target, target_tol_pct): (f64, f64),
        bias_a: f64,
    ) -> Option<(f64, f64)> {
        let mut base = DcCase::new(self.fixed(ckt, false), NtcCorner::Hot);
        base.fixed.insert(source, target);
        let (_, used) = self.net.component(&[sense], &base);
        base.fixed.remove(&source);
        let nominal = self.trip_in(&base, sense, source, target)?;
        let mut up: Vec<(usize, f64)> = Vec::new();
        for part in self.net.parts_of(&used) {
            let Some(DeviceModel::Resistor { tol_pct, .. }) = ckt.parts[part].model else {
                continue;
            };
            let tol = tol_pct / 100.0;
            if tol <= 0.0 {
                continue;
            }
            let mut case = base.clone();
            case.scale.insert(part, 1.0 + tol);
            let moved = self.trip_in(&case, sense, source, target)?;
            up.push((part, if moved >= nominal { tol } else { -tol }));
        }
        let corner = |sign: f64| {
            let mut case = base.clone();
            case.scale = up.iter().map(|(p, t)| (*p, 1.0 + sign * t)).collect();
            // Current into the pin raises the source voltage; it flows through the top resistor.
            case.sink_a.push((sense, sign * bias_a));
            let target = target * (1.0 + sign * target_tol_pct / 100.0);
            self.trip_in(&case, sense, source, target)
        };
        Some((corner(-1.0)?, corner(1.0)?))
    }
}

/// Mixed-radix product, or a one-factor-at-a-time sweep when the product is too large.
fn combinations(radix: &[usize]) -> Vec<Vec<usize>> {
    let total = radix
        .iter()
        .try_fold(1usize, |acc, r| acc.checked_mul(*r))
        .filter(|t| *t <= MAX_STATES);
    let base = vec![0; radix.len()];
    let mut out = vec![base.clone()];
    if total.is_none() {
        for (i, r) in radix.iter().enumerate() {
            for v in 1..*r {
                let mut pick = base.clone();
                pick[i] = v;
                out.push(pick);
            }
        }
        return out;
    }
    for (i, r) in radix.iter().enumerate() {
        for k in 0..out.len() {
            for v in 1..*r {
                let mut pick = out[k].clone();
                pick[i] = v;
                out.push(pick);
            }
        }
    }
    out
}
