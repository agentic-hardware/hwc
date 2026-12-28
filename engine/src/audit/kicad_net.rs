//! KiCad `.net` audit: components and nets exist, every net joins at least two pins, no
//! synthetic `NC*` nets, and no pin sits on two nets.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::audit::sexpr::parse_sexp;
use crate::audit::{AUDIT_TOOL, finding};
use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location, VerifierReport};
use crate::verify::structural::is_synthetic_nc;

pub fn audit_netlist_str(text: &str) -> Result<VerifierReport, String> {
    let root = parse_sexp(text)?;
    if root.head() != Some("export") {
        return Err("expected an `(export ...)` root in the KiCad netlist".to_string());
    }
    let mut errors = Vec::new();
    let mut comps: BTreeSet<&str> = BTreeSet::new();
    for comp in root
        .child("components")
        .into_iter()
        .flat_map(|c| c.children("comp"))
    {
        let r = comp
            .child_atom("ref")
            .ok_or("a component has no `(ref ...)`")?;
        if !comps.insert(r) {
            errors.push(finding(
                DiagnosticCode::Collision,
                format!("component `{r}` is listed twice"),
                Location {
                    refdes: Some(r.to_string()),
                    ..Default::default()
                },
            ));
        }
    }
    let nets: Vec<_> = root
        .child("nets")
        .into_iter()
        .flat_map(|n| n.children("net"))
        .collect();
    if comps.is_empty() || nets.is_empty() {
        errors.push(Diagnostic::error(
            "PINOUT_UNVERIFIED",
            format!(
                "empty netlist: {} components, {} nets",
                comps.len(),
                nets.len()
            ),
        ));
    }

    let mut owner: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let mut node_count = 0usize;
    for net in &nets {
        let name = net.child_atom("name").ok_or("a net has no `(name ...)`")?;
        let at = |refdes: Option<&str>| Location {
            net: Some(name.to_string()),
            refdes: refdes.map(ToOwned::to_owned),
            ..Default::default()
        };
        if !names.insert(name) {
            errors.push(finding(
                DiagnosticCode::Collision,
                format!("net `{name}` is listed twice"),
                at(None),
            ));
        }
        if name.is_empty() || is_synthetic_nc(name) {
            errors.push(
                Diagnostic::error("PINOUT_UNVERIFIED", format!("synthetic net name `{name}`"))
                    .with_location(at(None)),
            );
        }
        let mut pins = 0usize;
        for node in net.children("node") {
            let (Some(r), Some(p)) = (node.child_atom("ref"), node.child_atom("pin")) else {
                return Err(format!("net `{name}` has a node without a ref or pin"));
            };
            if !comps.contains(r) {
                errors.push(finding(
                    DiagnosticCode::Unconnected,
                    format!("net `{name}` names the unlisted component `{r}`"),
                    at(Some(r)),
                ));
            }
            match owner.insert((r, p), name) {
                Some(other) => errors.push(finding(
                    DiagnosticCode::ErcError,
                    format!("pin {r}.{p} is on both `{other}` and `{name}`"),
                    at(Some(r)),
                )),
                None => pins += 1,
            }
        }
        node_count += pins;
        if pins < 2 {
            errors.push(
                finding(
                    DiagnosticCode::Unconnected,
                    format!("net `{name}` joins {pins} pin(s); at least 2 are needed"),
                    at(None),
                )
                .with_measured(pins as f64, 2.0),
            );
        }
    }
    let metrics = json!({ "components": comps.len(), "nets": nets.len(), "nodes": node_count });
    Ok(VerifierReport::build(
        AUDIT_TOOL,
        errors,
        Vec::new(),
        Some(metrics),
        None,
        None,
    ))
}
