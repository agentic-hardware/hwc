//! Independent audits of KiCad files. They read only the file, never the design that made it.

pub mod geometry;
pub mod kicad_net;
pub mod kicad_pcb;
pub mod kicad_sch;
pub mod sexpr;

use crate::contract::diagnostic::{Diagnostic, DiagnosticCode, Location, VerifierReport};

pub(crate) const AUDIT_TOOL: &str = "hwc-audit-kicad";

/// Layout limits applied to a `.kicad_pcb` audit.
#[derive(Debug, Clone, Copy)]
pub struct PcbLimits {
    pub min_clearance_mm: f64,
    pub min_annular_ring_mm: f64,
    pub allow_microvias: bool,
}

impl Default for PcbLimits {
    fn default() -> Self {
        Self {
            min_clearance_mm: 0.1,
            min_annular_ring_mm: 0.125,
            allow_microvias: false,
        }
    }
}

/// Audit file contents by extension: `kicad_pcb`, `net`, or `kicad_sch`.
pub fn audit_by_extension(
    extension: &str,
    text: &str,
    limits: PcbLimits,
) -> Result<VerifierReport, String> {
    match extension {
        "kicad_pcb" => kicad_pcb::audit_kicad_pcb_str(text, limits),
        "kicad_sch" => kicad_sch::audit_kicad_sch_str(text),
        "net" => kicad_net::audit_netlist_str(text),
        other => Err(format!(
            "unsupported file type `.{other}`; expected .kicad_pcb, .net, or .kicad_sch"
        )),
    }
}

pub(crate) fn finding(code: DiagnosticCode, message: String, location: Location) -> Diagnostic {
    Diagnostic::coded(code, message).with_location(location)
}
