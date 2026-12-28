//! Hardware charge cut-off: worst-case thermistor window comparator maths and the matching
//! check of the fitted netlist.

use std::collections::BTreeSet;

use crate::contract::diagnostic::Diagnostic;
use crate::ir::device_model::DeviceModel;
use crate::ir::model::{BatteryChargerSafetySpec, NtcNetworkSpec};
use crate::verify::circuit::{Circuit, Node};
use crate::verify::mna::{DcCase, NtcCorner};
use crate::verify::supplies::PowerTree;

const NTC_T0_K: f64 = 298.15;
/// Chargers treat the enable pin as inhibited above this level.
const CE_INHIBIT_MIN_V: f64 = 1.3;
const CE_ENABLE_MAX_V: f64 = 0.4;

#[derive(Debug, Clone, Copy)]
pub struct NtcStats {
    pub trip_min_c: f64,
    pub trip_max_c: f64,
    pub hysteresis_min_c: f64,
    pub short_ntc_safe: bool,
}

pub fn ntc_ohm(temp_c: f64, r25: f64, beta: f64) -> f64 {
    r25 * (beta * (1.0 / (temp_c + 273.15) - 1.0 / NTC_T0_K)).exp()
}

fn ntc_degc(ohm: f64, r25: f64, beta: f64) -> Option<f64> {
    (ohm.is_finite() && ohm > 0.0)
        .then(|| 1.0 / (1.0 / NTC_T0_K + (ohm / r25).ln() / beta) - 273.15)
}

/// Trip and recovery temperature over 2,048 tolerance corners at four supply voltages.
pub fn solve_corners(n: &NtcNetworkSpec, v_min: f64, v_max: f64) -> Option<NtcStats> {
    let mut stats = NtcStats {
        trip_min_c: f64::INFINITY,
        trip_max_c: f64::NEG_INFINITY,
        hysteresis_min_c: f64::INFINITY,
        short_ntc_safe: false,
    };
    let span = v_max - v_min;
    for v in [v_min, v_min + span / 3.0, v_min + 2.0 * span / 3.0, v_max] {
        for mask in 0u32..(1 << 11) {
            let sg = |bit: u32| if (mask >> bit) & 1 == 1 { 1.0 } else { -1.0 };
            let tol = |ohm: f64, bit: u32| ohm * (1.0 + n.r_tol_frac * sg(bit));
            let (r1, r2, r3) = (tol(n.r1_ohm, 0), tol(n.r2_ohm, 1), tol(n.r3_ohm, 2));
            let (r_pu, r_s) = (tol(n.r_pu_ntc_ohm, 3), tol(n.r_s_ohm, 4));
            let (r_hys, r_out) = (tol(n.r_hys_ohm, 5), tol(n.r_pu_out_ohm, 5));
            let r25 = n.ntc_r25_ohm * (1.0 + n.ntc_tol_frac * sg(6));
            let beta = n.ntc_beta_k * (1.0 + n.ntc_tol_frac * sg(7));
            let vos = n.comp_vos_max_v * sg(8);
            let (ib_ref, ib_ntc) = (n.comp_ib_max_a * sg(9), n.comp_ib_max_a * sg(10));

            let ladder = r1 + r2 + r3;
            let x = v * r3 / ladder + ib_ref * r3 * (r1 + r2) / ladder + vos;
            let load = n.r_ser_ohm + n.r_pd_ohm;
            let r_hi = r_out * load / (r_out + load);
            let v_hi = (v / r_out - n.comp_ioh_max_a) * r_hi;
            let temp_at = |i_s: f64| {
                let v_ntc = x + r_s * i_s;
                ntc_degc(v_ntc / ((v - v_ntc) / r_pu - i_s), r25, beta)
            };
            let trip = temp_at((x - v_hi) / (r_hys + r_hi) + ib_ntc)?;
            let recover = temp_at((x - n.comp_vol_max_v) / r_hys + ib_ntc)?;
            stats.trip_max_c = stats.trip_max_c.max(trip);
            stats.trip_min_c = stats.trip_min_c.min(trip);
            stats.hysteresis_min_c = stats.hysteresis_min_c.min(trip - recover);
        }
    }
    let (up, dn) = (1.0 + n.r_tol_frac, 1.0 - n.r_tol_frac);
    let v_short = v_max * n.r_s_ohm * up / (n.r_hys_ohm * dn + n.r_s_ohm * up);
    let v_ref = v_min * n.r3_ohm * dn / ((n.r1_ohm + n.r2_ohm) * up + n.r3_ohm * dn);
    stats.short_ntc_safe = v_short < v_ref - n.comp_vos_max_v;
    Some(stats)
}

fn missing(msg: String) -> Diagnostic {
    Diagnostic::error("BATT_SAFETY_MISSING", msg)
}

/// Compare every declared network value with the part that is actually fitted.
pub fn check_fitted_values(ckt: &Circuit<'_>, n: &NtcNetworkSpec) -> Vec<Diagnostic> {
    let expected = [
        ("r_pu_ntc", n.r_pu_ntc_ohm),
        ("r1", n.r1_ohm),
        ("r2", n.r2_ohm),
        ("r3", n.r3_ohm),
        ("r_s", n.r_s_ohm),
        ("r_hys", n.r_hys_ohm),
        ("r_pu_out", n.r_pu_out_ohm),
        ("r_ser", n.r_ser_ohm),
        ("r_pd", n.r_pd_ohm),
        ("r_ce_pu", n.r_ce_pu_ohm),
    ];
    let mut errs = Vec::new();
    for (name, declared) in expected {
        let fitted: Vec<(usize, f64)> = ckt
            .parts_with_role("ntc_resistor")
            .into_iter()
            .filter(|&i| ckt.parts[i].inst.prop_str("ntc_param") == Some(name))
            .filter_map(|i| ckt.parts[i].resistance().map(|(ohm, ..)| (i, ohm)))
            .collect();
        match fitted[..] {
            [(i, ohm)] if (ohm - declared).abs() > 0.005 * declared => {
                errs.push(missing(format!(
                    "{} (`{name}`) is {ohm:.0} ohm but power_safety.toml declares {declared:.0} ohm",
                    ckt.refdes(i)
                )));
            }
            [_] => {}
            _ => errs.push(missing(format!(
                "the cut-off network needs exactly one `{name}` resistor, found {}",
                fitted.len()
            ))),
        }
    }
    errs
}

/// One comparator plus the thermistor it senses.
struct Cutoff<'c, 'a> {
    ckt: &'c Circuit<'a>,
    tree: &'c PowerTree,
    comparator: usize,
    supply: Node,
    ntc: usize,
}

impl Cutoff<'_, '_> {
    /// Output nodes pulled low for a thermistor value, starting with every output released.
    fn low_outputs(&self, r_ntc: f64, v_supply: f64) -> Option<BTreeSet<Node>> {
        let Some(DeviceModel::Comparator { channels, .. }) = self.ckt.parts[self.comparator].model
        else {
            return None;
        };
        let pin = |p: &str| self.ckt.pin_node(self.comparator, p);
        let mut low: BTreeSet<Node> = BTreeSet::new();
        for _ in 0..=channels.len() {
            let mut case = DcCase::new(self.tree.fixed(self.ckt, false), NtcCorner::Hot);
            case.fixed.insert(self.supply, v_supply);
            case.fixed.extend(low.iter().map(|n| (*n, 0.0)));
            case.ntc_override = Some((self.ntc, r_ntc));
            let mut next = low.clone();
            for ch in channels {
                let (p, m, o) = (pin(&ch.inp)?, pin(&ch.inm)?, pin(&ch.out)?);
                let v = self.tree.net.solve(&[p, m], &case)?.volts;
                if v.get(&p)? < v.get(&m)? {
                    next.insert(o);
                }
            }
            if next == low {
                break;
            }
            low = next;
        }
        Some(low)
    }

    fn trips(&self, r_ntc: f64, v: f64) -> Option<bool> {
        self.low_outputs(r_ntc, v).map(|l| !l.is_empty())
    }
}

/// Solve the fitted network and confirm that it trips where the declared maths says, that open
/// and shorted thermistors inhibit charging, and that firmware cannot override the inhibit.
pub fn check_fitted_cutoff(
    ckt: &Circuit<'_>,
    tree: &PowerTree,
    spec: &BatteryChargerSafetySpec,
    stats: &NtcStats,
    ce_node: Node,
) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let idle = DcCase::new(tree.fixed(ckt, false), NtcCorner::Hot);
    let (reach, _) = tree.net.component(&[ce_node], &idle);
    let found = (0..ckt.parts.len()).find_map(|i| {
        let Some(DeviceModel::Comparator {
            channels, vcc_pin, ..
        }) = ckt.parts[i].model
        else {
            return None;
        };
        let drives_ce = channels
            .iter()
            .any(|c| ckt.pin_node(i, &c.out).is_some_and(|n| reach.contains(&n)));
        let senses: BTreeSet<Node> = channels
            .iter()
            .flat_map(|c| [ckt.pin_node(i, &c.inp), ckt.pin_node(i, &c.inm)])
            .flatten()
            .collect();
        let ntc = (0..ckt.parts.len()).find(|&t| {
            tree.net
                .ntc_nodes(t)
                .is_some_and(|(a, b)| senses.contains(&a) || senses.contains(&b))
        })?;
        drives_ce.then_some((i, ckt.pin_node(i, vcc_pin)?, ntc))
    });
    let Some((comparator, supply, ntc)) = found else {
        return vec![missing(
            "no thermistor comparator can switch the charger enable pin".to_string(),
        )];
    };
    let cut = Cutoff {
        ckt,
        tree,
        comparator,
        supply,
        ntc,
    };
    let n = &spec.ntc_network;
    for v in [spec.regn_min_v, spec.regn_max_v] {
        let at = |t: f64| cut.trips(ntc_ohm(t, n.ntc_r25_ohm, n.ntc_beta_k), v);
        let (mut lo, mut hi) = (25.0, 90.0);
        if at(lo) != Some(false) || at(hi) != Some(true) {
            errs.push(missing(format!(
                "the fitted cut-off does not allow charging at 25 degC and block it at 90 degC ({v:.2} V supply)"
            )));
            continue;
        }
        while hi - lo > 0.01 {
            let mid = 0.5 * (lo + hi);
            if at(mid) == Some(true) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        if hi < stats.trip_min_c - 0.5 || hi > stats.trip_max_c + 0.5 {
            errs.push(
                missing(format!(
                    "the fitted cut-off trips at {hi:.2} degC, outside the declared {:.2}..{:.2} degC",
                    stats.trip_min_c, stats.trip_max_c
                ))
                .with_measured(hi, stats.trip_max_c),
            );
        }
        for (fault, ohm) in [("open", 1e9), ("shorted", 1.0)] {
            if cut.trips(ohm, v) != Some(true) {
                errs.push(missing(format!(
                    "an {fault} thermistor does not inhibit charging at {v:.2} V supply"
                )));
            }
        }
    }
    errs.extend(check_enable_chain(&cut, &reach, ce_node));
    errs
}

/// The enable pin must be inhibited whenever the comparator trips or firmware is silent, and
/// must be reachable when both allow charging.
fn check_enable_chain(
    cut: &Cutoff<'_, '_>,
    reach: &BTreeSet<Node>,
    ce_node: Node,
) -> Vec<Diagnostic> {
    let (ckt, tree) = (cut.ckt, cut.tree);
    let firmware: BTreeSet<Node> = reach
        .iter()
        .copied()
        .filter(|n| !ckt.is_gnd(*n) && !tree.supply_nodes.contains(n))
        .filter(|n| {
            ckt.eps[*n]
                .iter()
                .any(|e| matches!(ckt.parts[e.part].model, Some(DeviceModel::Mcu { .. })))
        })
        .collect();
    let drive = firmware
        .iter()
        .flat_map(|n| ckt.eps[*n].iter())
        .find_map(|e| match ckt.parts[e.part].model {
            Some(DeviceModel::Mcu { .. }) => tree.drive_supply(ckt, e.part, e.pin),
            _ => None,
        })
        .map_or(0.0, |(lo, _)| lo);
    let Some(tripped) = cut.low_outputs(1.0, tree.volts[cut.supply].map_or(5.0, |v| v.0)) else {
        return vec![missing(
            "the comparator network cannot be solved".to_string(),
        )];
    };
    let ce = |low: &BTreeSet<Node>, fw: Option<f64>| {
        let mut case = DcCase::new(tree.fixed(ckt, false), NtcCorner::Hot);
        case.fixed.extend(low.iter().map(|n| (*n, 0.0)));
        if let Some(v) = fw {
            case.fixed.extend(firmware.iter().map(|n| (*n, v)));
        }
        tree.net
            .solve(&[ce_node], &case)
            .and_then(|s| s.volts.get(&ce_node).copied())
    };
    let none = BTreeSet::new();
    let mut errs = Vec::new();
    for (what, low, fw) in [
        (
            "the comparator trips and firmware asks to charge",
            &tripped,
            Some(drive),
        ),
        (
            "the comparator trips and firmware is in reset",
            &tripped,
            None,
        ),
        ("firmware is in reset", &none, None),
    ] {
        let v = ce(low, fw);
        if v.is_none_or(|v| v < CE_INHIBIT_MIN_V) {
            errs.push(missing(format!(
                "charging is not inhibited when {what} (enable pin at {v:?} V)"
            )));
        }
    }
    let on = ce(&none, Some(drive));
    if on.is_none_or(|v| v > CE_ENABLE_MAX_V) {
        errs.push(missing(format!(
            "charging can never be enabled (enable pin at {on:?} V)"
        )));
    }
    errs
}
