//! Finds and edits parts of a loaded design without naming any product, part, or designator.

use std::collections::BTreeSet;

use crate::ir::device_model::DeviceModel;
use crate::ir::loader::LoadedDesign;
use crate::ir::model::Instance;
use crate::ir::netlist::NetlistGraph;
use crate::ir::truth::ComponentTruth;
use crate::verify::circuit::{Circuit, canonical_ground};

pub(super) fn find(
    d: &LoadedDesign,
    pred: impl Fn(&Instance, &DeviceModel) -> bool,
) -> Option<usize> {
    d.manifest
        .instances
        .iter()
        .position(|i| !i.dnp && d.model_for(i).is_some_and(|m| pred(i, m)))
}

pub(super) fn controller(d: &LoadedDesign) -> Option<usize> {
    find(d, |_, m| matches!(m, DeviceModel::Mcu { .. }))
}

pub(super) fn net_at(d: &LoadedDesign, part: usize, pin: &str) -> Option<String> {
    d.manifest.instances[part].pins.get(pin).cloned()
}

/// Always-on supply net of the controller.
pub(super) fn controller_supply(d: &LoadedDesign) -> Option<String> {
    let mcu = controller(d)?;
    match d.model_for(&d.manifest.instances[mcu])? {
        DeviceModel::Mcu { vdd_pins, .. } => vdd_pins.iter().find_map(|p| net_at(d, mcu, p)),
        _ => None,
    }
}

pub(super) fn ground(d: &LoadedDesign) -> Option<String> {
    canonical_ground(&NetlistGraph::compile(d)).map(ToOwned::to_owned)
}

pub(super) fn with_circuit<T>(d: &LoadedDesign, f: impl FnOnce(&Circuit<'_>) -> T) -> T {
    let netlist = NetlistGraph::compile(d);
    f(&Circuit::build(d, &netlist))
}

/// Net of the first rail that a kill switch cuts.
pub(super) fn cut_rail(d: &LoadedDesign) -> Option<String> {
    let ks = d.manifest.kill_switches.first()?;
    with_circuit(d, |c| {
        ks.cut_rails
            .iter()
            .find_map(|r| c.rail_node(r))
            .map(|n| c.label(n).to_string())
    })
}

/// Give one part its own part number, so that editing its model or truth changes nothing else.
pub(super) fn fork_part(
    d: &mut LoadedDesign,
    part: usize,
    edit: impl FnOnce(&mut DeviceModel, &mut ComponentTruth),
) -> bool {
    let inst = &d.manifest.instances[part];
    let (Some(mut model), Some(mut truth)) =
        (d.model_for(inst).cloned(), d.truth_for(inst).cloned())
    else {
        return false;
    };
    let mpn = format!("{}-FORK{part}", inst.mpn);
    truth.mpn.clone_from(&mpn);
    edit(&mut model, &mut truth);
    d.device_models.models.insert(mpn.clone(), model);
    d.truths_by_mpn.insert(mpn.clone(), truth);
    let inst = &mut d.manifest.instances[part];
    inst.mpn = mpn;
    inst.truth_file = None;
    true
}

/// Add a two-pin part between two nets, with the model that `make` builds for its pins.
pub(super) fn add_two_pin(
    d: &mut LoadedDesign,
    a: String,
    b: String,
    make: impl FnOnce(String, String) -> DeviceModel,
) -> bool {
    let Some(donor) = find(d, |_, m| matches!(m, DeviceModel::Resistor { .. })) else {
        return false;
    };
    let mut inst = d.manifest.instances[donor].clone();
    let Some(DeviceModel::Resistor { pin_a, pin_b, .. }) = d.model_for(&inst).cloned() else {
        return false;
    };
    inst.refdes = unused_refdes(d);
    inst.role = "passive".to_string();
    inst.props.clear();
    inst.pins = [(pin_a.clone(), a), (pin_b.clone(), b)].into();
    d.manifest.instances.push(inst);
    let part = d.manifest.instances.len() - 1;
    fork_part(d, part, |m, _| *m = make(pin_a, pin_b))
}

pub(super) fn unused_refdes(d: &LoadedDesign) -> String {
    let used: BTreeSet<&str> = d
        .manifest
        .instances
        .iter()
        .map(|i| i.refdes.as_str())
        .collect();
    (1..)
        .map(|n| format!("ZZ{n}"))
        .find(|r| !used.contains(r.as_str()))
        .unwrap_or_default()
}
