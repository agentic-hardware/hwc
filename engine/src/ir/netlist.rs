//! Compiled pin-level `NetlistGraph` derived from `LoadedDesign` + `ComponentTruth`.

use std::collections::{BTreeMap, BTreeSet};

use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;
use crate::ir::truth::PinTruth;

#[derive(Debug, Clone)]
pub struct PinEndpoint {
    pub refdes: String,
    pub mpn: String,
    pub role: String,
    pub domain: String,
    pub pin_id: String,
    pub pin_name: String,
    pub direction: String,
    pub abs_min_v: Option<f64>,
    pub abs_max_v: f64,
    pub signal_polarity: Option<String>,
    pub esd_clamp_to_rail: bool,
}

#[derive(Debug, Clone)]
pub struct NetlistGraph {
    pub instances_by_ref: BTreeMap<String, Instance>,
    pub refs_by_role: BTreeMap<String, Vec<String>>,
    pub nets: BTreeMap<String, Vec<PinEndpoint>>,
    pub domains_on_net: BTreeMap<String, BTreeSet<String>>,
    pub nets_by_ref: BTreeMap<String, BTreeSet<String>>,
    pub rail_ids: BTreeSet<String>,
    pub compile_errors: Vec<String>,
}

impl NetlistGraph {
    pub fn compile(design: &LoadedDesign) -> Self {
        let mut instances_by_ref = BTreeMap::new();
        let mut refs_by_role: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut nets: BTreeMap<String, Vec<PinEndpoint>> = BTreeMap::new();
        let mut domains_on_net: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut nets_by_ref: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut compile_errors = Vec::new();
        let rail_ids: BTreeSet<String> =
            design.manifest.rails.iter().map(|r| r.id.clone()).collect();

        let mut seen_refs = BTreeSet::new();
        for inst in &design.manifest.instances {
            if !seen_refs.insert(inst.refdes.clone()) {
                compile_errors.push(format!("duplicate refdes `{}`", inst.refdes));
                continue;
            }
            if inst.dnp {
                continue;
            }
            instances_by_ref.insert(inst.refdes.clone(), inst.clone());
            refs_by_role
                .entry(inst.role.clone())
                .or_default()
                .push(inst.refdes.clone());

            let truth_opt = design.truth_for(inst);
            let pin_map: BTreeMap<&str, &PinTruth> = truth_opt
                .map(|t| t.pins.iter().map(|p| (p.pin_id.as_str(), p)).collect())
                .unwrap_or_default();

            for (pin_id, net_name) in &inst.pins {
                let endpoint = if let Some(pt) = pin_map.get(pin_id.as_str()) {
                    PinEndpoint {
                        refdes: inst.refdes.clone(),
                        mpn: inst.mpn.clone(),
                        role: inst.role.clone(),
                        domain: inst.domain.clone(),
                        pin_id: pin_id.clone(),
                        pin_name: pt.name.clone(),
                        direction: pt.direction.clone(),
                        abs_min_v: pt.abs_min_v,
                        abs_max_v: pt.abs_max_v,
                        signal_polarity: pt.signal_polarity.clone(),
                        esd_clamp_to_rail: pt.esd_clamp_to_rail.unwrap_or(false),
                    }
                } else {
                    if truth_opt.is_some() {
                        compile_errors.push(format!(
                            "{} ({}) maps unknown pin_id `{pin_id}` not in ComponentTruth",
                            inst.refdes, inst.mpn
                        ));
                    }
                    PinEndpoint {
                        refdes: inst.refdes.clone(),
                        mpn: inst.mpn.clone(),
                        role: inst.role.clone(),
                        domain: inst.domain.clone(),
                        pin_id: pin_id.clone(),
                        pin_name: pin_id.clone(),
                        direction: "bidir".to_string(),
                        abs_min_v: None,
                        abs_max_v: 5.5,
                        signal_polarity: None,
                        esd_clamp_to_rail: false,
                    }
                };
                nets.entry(net_name.clone()).or_default().push(endpoint);
                domains_on_net
                    .entry(net_name.clone())
                    .or_default()
                    .insert(inst.domain.clone());
                nets_by_ref
                    .entry(inst.refdes.clone())
                    .or_default()
                    .insert(net_name.clone());
            }
        }

        Self {
            instances_by_ref,
            refs_by_role,
            nets,
            domains_on_net,
            nets_by_ref,
            rail_ids,
            compile_errors,
        }
    }

    pub fn instances_with_role(&self, role: &str) -> Vec<&Instance> {
        self.refs_by_role
            .get(role)
            .map(|refs| {
                refs.iter()
                    .filter_map(|r| self.instances_by_ref.get(r))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn endpoints_on_net(&self, net: &str) -> &[PinEndpoint] {
        self.nets.get(net).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn pin_net_by_id<'a>(&'a self, inst: &'a Instance, pin_id: &str) -> Option<&'a str> {
        inst.pins.get(pin_id).map(String::as_str)
    }

    pub fn pin_net_exact<'a>(&'a self, inst: &'a Instance, pin_name: &str) -> Option<&'a str> {
        for (pin_id, net) in &inst.pins {
            if let Some(eps) = self.nets.get(net)
                && eps.iter().any(|e| {
                    e.refdes == inst.refdes
                        && &e.pin_id == pin_id
                        && e.pin_name.eq_ignore_ascii_case(pin_name)
                })
            {
                return Some(net.as_str());
            }
        }
        None
    }

    pub fn pin_net<'a>(&'a self, inst: &'a Instance, pin_name_substr: &str) -> Option<&'a str> {
        let needle = pin_name_substr.to_ascii_uppercase();
        for (pin_id, net) in &inst.pins {
            if let Some(eps) = self.nets.get(net)
                && eps.iter().any(|e| {
                    e.refdes == inst.refdes
                        && &e.pin_id == pin_id
                        && e.pin_name.to_ascii_uppercase().contains(&needle)
                })
            {
                return Some(net.as_str());
            }
        }
        None
    }
}
