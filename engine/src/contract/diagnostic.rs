//! Exact 25 canonical `DiagnosticCode` variants, 52 registered subcodes,
//! and silent-when-clean `VerifierReport` envelope (`sculta-core` parity).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Process exit codes matching `CONTRACT.md` §1.2.
pub const EXIT_OK: i32 = 0;
pub const EXIT_EVAL_ERROR: i32 = 1;
pub const EXIT_CLI_IO: i32 = 2;
pub const EXIT_L1_FAILURE: i32 = 3;

/// Exact 25 `sculta-lint::DiagnosticCode` variants verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DiagnosticCode {
    Overflow,
    Collision,
    Contrast,
    Clearance,
    NearGap,
    Unconnected,
    ErcError,
    DrcError,
    Clipping,
    Timing,
    Occlusion,
    Phase,
    Loudness,
    SeamDiscontinuity,
    Typography,
    Alignment,
    AssetIntegrity,
    Overconstrained,
    Crossing,
    Legibility,
    Reproducibility,
    ScaleIntegrity,
    EvidenceCompleteness,
    PerceptualEncoding,
    DataInkHygiene,
}

impl DiagnosticCode {
    pub const ALL: [Self; 25] = [
        Self::Overflow,
        Self::Collision,
        Self::Contrast,
        Self::Clearance,
        Self::NearGap,
        Self::Unconnected,
        Self::ErcError,
        Self::DrcError,
        Self::Clipping,
        Self::Timing,
        Self::Occlusion,
        Self::Phase,
        Self::Loudness,
        Self::SeamDiscontinuity,
        Self::Typography,
        Self::Alignment,
        Self::AssetIntegrity,
        Self::Overconstrained,
        Self::Crossing,
        Self::Legibility,
        Self::Reproducibility,
        Self::ScaleIntegrity,
        Self::EvidenceCompleteness,
        Self::PerceptualEncoding,
        Self::DataInkHygiene,
    ];
}

/// Registered domain subcode entry mapping subcode name to default `DiagnosticCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubcodeSpec {
    pub name: &'static str,
    pub default_code: DiagnosticCode,
}

/// All 52 canonical subcodes registered in `CONTRACT.md` §4.
pub const REGISTERED_SUBCODES: [SubcodeSpec; 52] = [
    // 4.1 Catalog, Silicon Truth & Provenance (7)
    SubcodeSpec {
        name: "PINOUT_UNVERIFIED",
        default_code: DiagnosticCode::AssetIntegrity,
    },
    SubcodeSpec {
        name: "ERRATA_UNMITIGATED",
        default_code: DiagnosticCode::EvidenceCompleteness,
    },
    SubcodeSpec {
        name: "SILICON_NDA_LOCKED",
        default_code: DiagnosticCode::AssetIntegrity,
    },
    SubcodeSpec {
        name: "DRIVER_MISSING_MAINLINE",
        default_code: DiagnosticCode::EvidenceCompleteness,
    },
    SubcodeSpec {
        name: "PART_EOL_NRND",
        default_code: DiagnosticCode::AssetIntegrity,
    },
    SubcodeSpec {
        name: "SINGLE_SOURCE_CRITICAL",
        default_code: DiagnosticCode::Reproducibility,
    },
    SubcodeSpec {
        name: "LOCKFILE_DRIFT",
        default_code: DiagnosticCode::Reproducibility,
    },
    // 4.2 Power, Sequencing & Battery (10)
    SubcodeSpec {
        name: "RAIL_OVERCURRENT",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "RAIL_SEQ_CYCLE",
        default_code: DiagnosticCode::Overconstrained,
    },
    SubcodeSpec {
        name: "RAIL_SEQ_ORDER_VIOLATION",
        default_code: DiagnosticCode::Timing,
    },
    SubcodeSpec {
        name: "RAIL_VOLTAGE_MISMATCH",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "BATT_SAFETY_MISSING",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "PD_SINK_UNPROTECTED",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "IR_DROP_EXCEEDED",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "PDN_IMPEDANCE_EXCEEDED",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "SPICE_INSTABILITY",
        default_code: DiagnosticCode::Phase,
    },
    SubcodeSpec {
        name: "SPICE_RIPPLE_EXCEEDED",
        default_code: DiagnosticCode::Clipping,
    },
    // 4.3 PCB Signal Integrity & HDI Physics (9)
    SubcodeSpec {
        name: "RETURN_PATH_SPLIT",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "HOT_LOOP_AREA",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "DECOUPLING_IMPEDANCE",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "DIFF_PAIR_SKEW",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "DIFF_PAIR_UNCOUPLED_LEN",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "CROSSTALK_RUN",
        default_code: DiagnosticCode::Clearance,
    },
    SubcodeSpec {
        name: "KELVIN_TOPOLOGY",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "VIA_AMPACITY",
        default_code: DiagnosticCode::DrcError,
    },
    SubcodeSpec {
        name: "HDI_FAB_CAPABILITY",
        default_code: DiagnosticCode::DrcError,
    },
    // 4.4 RF, Antenna & SAR (6)
    SubcodeSpec {
        name: "RF_S11_OUT_OF_BAND",
        default_code: DiagnosticCode::ScaleIntegrity,
    },
    SubcodeSpec {
        name: "RF_EFFICIENCY_LOW",
        default_code: DiagnosticCode::ScaleIntegrity,
    },
    SubcodeSpec {
        name: "RF_ISOLATION_LOW",
        default_code: DiagnosticCode::Clearance,
    },
    SubcodeSpec {
        name: "RF_HARMONIC_DESENSE",
        default_code: DiagnosticCode::Collision,
    },
    SubcodeSpec {
        name: "RF_SAR_LIMIT_EXCEEDED",
        default_code: DiagnosticCode::Clipping,
    },
    SubcodeSpec {
        name: "ANTENNA_KEEPOUT_VIOLATION",
        default_code: DiagnosticCode::Clearance,
    },
    // 4.5 Mechanical, Assembly & Thermal (7)
    SubcodeSpec {
        name: "Z_STACKUP_OVERFLOW",
        default_code: DiagnosticCode::Overflow,
    },
    SubcodeSpec {
        name: "FPC_BEND_RADIUS_VIOLATION",
        default_code: DiagnosticCode::Clearance,
    },
    SubcodeSpec {
        name: "ASSEMBLY_UNREACHABLE",
        default_code: DiagnosticCode::Occlusion,
    },
    SubcodeSpec {
        name: "THERMAL_SKIN_LIMIT",
        default_code: DiagnosticCode::Overflow,
    },
    SubcodeSpec {
        name: "THERMAL_JUNCTION_LIMIT",
        default_code: DiagnosticCode::Overflow,
    },
    SubcodeSpec {
        name: "THERMAL_BATT_CHARGE_LIMIT",
        default_code: DiagnosticCode::Overflow,
    },
    SubcodeSpec {
        name: "ACOUSTIC_FEEDBACK_LEAK",
        default_code: DiagnosticCode::Clearance,
    },
    // 4.6 Hardware Security & Openness (8)
    SubcodeSpec {
        name: "BASEBAND_DMA_EXPOSED",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "KILLSWITCH_BACKPOWER_PATH",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "KILLSWITCH_BUS_HANG",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "ROT_BOOTCHAIN_BROKEN",
        default_code: DiagnosticCode::Unconnected,
    },
    SubcodeSpec {
        name: "DEBUG_PORT_UNFUSED",
        default_code: DiagnosticCode::AssetIntegrity,
    },
    SubcodeSpec {
        name: "SENSITIVE_TRACE_EXPOSED",
        default_code: DiagnosticCode::Clearance,
    },
    SubcodeSpec {
        name: "USB_BADUSB_UNPROTECTED",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "BLOB_POLICY_VIOLATION",
        default_code: DiagnosticCode::AssetIntegrity,
    },
    // 4.7 Firmware & Pinmux (5)
    SubcodeSpec {
        name: "PINMUX_CONFLICT",
        default_code: DiagnosticCode::Collision,
    },
    SubcodeSpec {
        name: "IO_BANK_VOLTAGE_CONFLICT",
        default_code: DiagnosticCode::ErcError,
    },
    SubcodeSpec {
        name: "BUS_ADDR_COLLISION",
        default_code: DiagnosticCode::Collision,
    },
    SubcodeSpec {
        name: "DTS_NETLIST_DRIFT",
        default_code: DiagnosticCode::Reproducibility,
    },
    SubcodeSpec {
        name: "PRE_SILICON_BOOT_FAIL",
        default_code: DiagnosticCode::Timing,
    },
];

pub fn default_code_for_subcode(subcode: &str) -> Option<DiagnosticCode> {
    REGISTERED_SUBCODES
        .iter()
        .find(|s| s.name == subcode)
        .map(|s| s.default_code)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refdes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bbox_mm: Option<[f64; 6]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuggestedFix {
    pub action: String,
    pub params: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcode: Option<String>,
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_fix: Option<SuggestedFix>,
}

impl Diagnostic {
    pub fn error(subcode: &str, message: impl Into<String>) -> Self {
        let code = default_code_for_subcode(subcode).unwrap_or(DiagnosticCode::AssetIntegrity);
        Self {
            code,
            subcode: Some(subcode.to_string()),
            severity: Severity::Error,
            target: None,
            location: None,
            message: message.into(),
            measured: None,
            limit: None,
            hint: None,
            suggested_fix: None,
        }
    }

    pub fn warning(subcode: &str, message: impl Into<String>) -> Self {
        let code = default_code_for_subcode(subcode).unwrap_or(DiagnosticCode::DataInkHygiene);
        Self {
            code,
            subcode: Some(subcode.to_string()),
            severity: Severity::Warning,
            target: None,
            location: None,
            message: message.into(),
            measured: None,
            limit: None,
            hint: None,
            suggested_fix: None,
        }
    }

    /// Error carrying a canonical top-level code with no domain subcode.
    pub fn coded(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self {
            code,
            subcode: None,
            severity: Severity::Error,
            target: None,
            location: None,
            message: message.into(),
            measured: None,
            limit: None,
            hint: None,
            suggested_fix: None,
        }
    }

    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    pub fn with_measured(mut self, measured: f64, limit: f64) -> Self {
        self.measured = Some(measured);
        self.limit = Some(limit);
        self
    }

    pub fn with_location(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportSummary {
    pub errors: usize,
    pub warnings: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
}

/// Silent-when-clean `VerifierReport` matching `schemas/verifier-report.schema.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifierReport {
    pub ok: bool,
    pub strict_failed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    pub summary: ReportSummary,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<Value>,
}

impl VerifierReport {
    pub fn build(
        tool: &str,
        errors: Vec<Diagnostic>,
        warnings: Vec<Diagnostic>,
        metrics: Option<Value>,
        facts: Option<Value>,
        elapsed_ms: Option<u64>,
    ) -> Self {
        let err_count = errors.len();
        let warn_count = warnings.len();
        let clean = err_count == 0 && warn_count == 0;
        Self {
            ok: err_count == 0,
            strict_failed: err_count > 0,
            // Silent-when-clean invariant (CONTRACT.md §1.2)
            tool: if clean { None } else { Some(tool.to_string()) },
            summary: ReportSummary {
                errors: err_count,
                warnings: warn_count,
                elapsed_ms,
            },
            errors,
            warnings,
            metrics,
            facts,
        }
    }

    pub fn exit_code(&self) -> i32 {
        if self.strict_failed {
            EXIT_L1_FAILURE
        } else {
            EXIT_OK
        }
    }
}
