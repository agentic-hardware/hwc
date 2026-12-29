//! `hwc` command line: check, emit, audit, mutate, solve, simulate, and serve.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use serde::Serialize;

use hwc_engine::audit::{PcbLimits, audit_by_extension};
use hwc_engine::contract::checks::describe_check;
use hwc_engine::contract::diagnostic::{
    Diagnostic, EXIT_CLI_IO, EXIT_EVAL_ERROR, EXIT_L1_FAILURE, EXIT_OK,
};
use hwc_engine::emit::{EmitError, emit_all};
use hwc_engine::ir::loader::{LoadError, LoadedDesign, load_design};
use hwc_engine::mcp::run_stdio_server;
use hwc_engine::mutate::run_mutation_suite;
use hwc_engine::spice::{SpiceError, run_spice};
use hwc_engine::verify::domains::solve_pinmux;
use hwc_engine::verify::verify_design;

#[derive(Parser)]
#[command(
    name = "hwc",
    version,
    about = "Hardware compiler, verifier, and MCP engine"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run every check on a design directory.
    Check {
        design_dir: PathBuf,
        /// Print the report as one line of JSON.
        #[arg(long)]
        json: bool,
        /// Also write the denominator manifest to this file.
        #[arg(long)]
        manifest_out: Option<PathBuf>,
        /// Print each required check with its plain-language title and description.
        #[arg(long)]
        explain: bool,
    },
    /// Write the KiCad, firmware, solver, and BOM files of a design.
    Emit {
        design_dir: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Emit even when the design fails its checks.
        #[arg(long)]
        force: bool,
    },
    /// Audit a `.kicad_pcb`, `.kicad_sch`, or `.net` file.
    AuditKicad {
        path: PathBuf,
        #[arg(long, default_value_t = PcbLimits::default().min_clearance_mm)]
        min_clearance_mm: f64,
        #[arg(long, default_value_t = PcbLimits::default().min_annular_ring_mm)]
        min_annular_ring_mm: f64,
        #[arg(long)]
        allow_microvias: bool,
        #[arg(long)]
        json: bool,
    },
    /// Plant 24 defects and check 2 invariances, or 3 with a peer design.
    Mutate {
        design_dir: PathBuf,
        /// A different product that must also pass every check; needed for the third invariance.
        #[arg(long)]
        peer_design: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Check the controller's pin, interrupt, and wake assignments.
    SolvePinmux {
        design_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Run the design's ngspice decks.
    Spice {
        design_dir: PathBuf,
        /// Also prove that each deck fails with its declared fault.
        #[arg(long)]
        verify_controls: bool,
        #[arg(long)]
        json: bool,
    },
    /// Serve the four MCP tools.
    Mcp {
        /// Use standard input and output, the only transport.
        #[arg(long)]
        stdio: bool,
    },
}

/// Exit code to end with, after an error message has been printed.
type Exit = i32;

fn fail(code: Exit, message: impl std::fmt::Display) -> Exit {
    eprintln!("[ERR] {message}");
    code
}

fn load(dir: &Path) -> Result<LoadedDesign, Exit> {
    load_design(dir).map_err(|e| match e {
        LoadError::Io(m) => fail(EXIT_CLI_IO, m),
        LoadError::Parse(m) => fail(EXIT_EVAL_ERROR, m),
    })
}

fn print_json(v: &impl Serialize) -> Result<(), Exit> {
    let text = serde_json::to_string(v).map_err(|e| fail(EXIT_EVAL_ERROR, e))?;
    println!("{text}");
    Ok(())
}

fn print_errors(errors: &[Diagnostic]) {
    for e in errors {
        let code = serde_json::to_value(e.code).unwrap_or_default();
        let code = e.subcode.as_deref().or(code.as_str()).unwrap_or("ERROR");
        println!("  [{code}] {}", e.message);
        if let Some(loc) = &e.location {
            let parts: Vec<String> = [
                loc.refdes.as_ref().map(|r| format!("refdes={r}")),
                loc.net.as_ref().map(|n| format!("net={n}")),
                loc.layer.as_ref().map(|l| format!("layer={l}")),
            ]
            .into_iter()
            .flatten()
            .collect();
            if !parts.is_empty() {
                println!("         location: {}", parts.join(", "));
            }
        }
        if let Some(fix) = &e.suggested_fix {
            let target = fix
                .target_file
                .as_deref()
                .map_or(String::new(), |t| format!(" ({t})"));
            println!("         suggested fix: {}{target}", fix.action);
        }
    }
}

fn verdict(ok: bool) -> &'static str {
    if ok { "PASS" } else { "FAIL" }
}

fn exit_for(ok: bool) -> Exit {
    if ok { EXIT_OK } else { EXIT_L1_FAILURE }
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

fn main() -> ExitCode {
    let code = run(Cli::parse().cmd).unwrap_or_else(|code| code);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn run(cmd: Commands) -> Result<Exit, Exit> {
    match cmd {
        Commands::Check {
            design_dir,
            json,
            manifest_out,
            explain,
        } => check(&design_dir, json, manifest_out.as_deref(), explain),
        Commands::Emit {
            design_dir,
            out,
            force,
        } => emit(&design_dir, &out, force),
        Commands::AuditKicad {
            path,
            min_clearance_mm,
            min_annular_ring_mm,
            allow_microvias,
            json,
        } => {
            let limits = PcbLimits {
                min_clearance_mm,
                min_annular_ring_mm,
                allow_microvias,
            };
            audit(&path, limits, json)
        }
        Commands::Mutate {
            design_dir,
            peer_design,
            json,
        } => mutate(&design_dir, peer_design.as_deref(), json),
        Commands::SolvePinmux { design_dir, json } => pinmux(&design_dir, json),
        Commands::Spice {
            design_dir,
            verify_controls,
            json,
        } => spice(&design_dir, verify_controls, json),
        Commands::Mcp { stdio } => {
            if !stdio {
                return Err(fail(EXIT_CLI_IO, "pass --stdio; it is the only transport"));
            }
            run_stdio_server().map_err(|e| fail(EXIT_CLI_IO, e))?;
            Ok(EXIT_OK)
        }
    }
}

fn check(dir: &Path, json: bool, manifest_out: Option<&Path>, explain: bool) -> Result<Exit, Exit> {
    let design = load(dir)?;
    let out = verify_design(&design);
    let ok = out.report.ok && out.manifest.is_gate_clean();
    if let Some(path) = manifest_out {
        let text =
            serde_json::to_string_pretty(&out.manifest).map_err(|e| fail(EXIT_EVAL_ERROR, e))?;
        std::fs::write(path, text + "\n")
            .map_err(|e| fail(EXIT_CLI_IO, format!("write {}: {e}", path.display())))?;
    }
    if json {
        print_json(&out.report)?;
    } else {
        let s = &out.manifest.summary;
        println!(
            "[{}] check {} gate={} sha256={} checks={}/{} failed={} unknown={}",
            verdict(ok),
            design.manifest.design_id,
            design.manifest.gate_id,
            short(&design.design_sha256),
            s.passed_count,
            s.required_count,
            s.failed_count,
            s.unknown_count
        );
        if explain {
            let failed: std::collections::BTreeSet<&str> = out
                .manifest
                .sets
                .failed
                .iter()
                .map(String::as_str)
                .collect();
            let unknown: std::collections::BTreeSet<&str> = out
                .manifest
                .sets
                .unknown
                .iter()
                .map(String::as_str)
                .collect();
            for id in &out.manifest.sets.required {
                let status = if failed.contains(id.as_str()) {
                    "FAIL"
                } else if unknown.contains(id.as_str()) {
                    "UNKNOWN"
                } else {
                    "PASS"
                };
                match describe_check(id) {
                    Some(doc) => println!(
                        "  [{status}] {id} ({}) — {}: {}",
                        doc.area, doc.title, doc.description
                    ),
                    None => println!("  [{status}] {id}"),
                }
            }
        }
        print_errors(&out.report.errors);
    }
    Ok(exit_for(ok))
}

fn emit(dir: &Path, out: &Path, force: bool) -> Result<Exit, Exit> {
    let design = load(dir)?;
    let checked = verify_design(&design);
    let ok = checked.report.ok && checked.manifest.is_gate_clean();
    if !ok && !force {
        print_errors(&checked.report.errors);
        return Err(fail(
            EXIT_L1_FAILURE,
            format!(
                "{} has {} errors and {} unknown checks; nothing was written (use --force to override)",
                design.manifest.design_id,
                checked.report.summary.errors,
                checked.manifest.summary.unknown_count
            ),
        ));
    }
    let s = emit_all(&design, out).map_err(|e| match e {
        EmitError::Io(m) => fail(EXIT_CLI_IO, m),
        EmitError::Render(m) => fail(EXIT_EVAL_ERROR, m),
    })?;
    println!(
        "[EMIT] {} -> {} ({} files, sha256={})",
        design.manifest.design_id,
        s.out_dir,
        s.files_written.len(),
        short(&s.design_sha256)
    );
    Ok(EXIT_OK)
}

fn audit(path: &Path, limits: PcbLimits, json: bool) -> Result<Exit, Exit> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| fail(EXIT_CLI_IO, format!("read {}: {e}", path.display())))?;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let report =
        audit_by_extension(extension, &text, limits).map_err(|e| fail(EXIT_EVAL_ERROR, e))?;
    if json {
        print_json(&report)?;
    } else {
        println!(
            "[{}] audit-kicad {} errors={} warnings={} {}",
            verdict(report.ok),
            path.display(),
            report.summary.errors,
            report.summary.warnings,
            report.metrics.clone().unwrap_or_default()
        );
        print_errors(&report.errors);
    }
    Ok(report.exit_code())
}

fn mutate(dir: &Path, peer: Option<&Path>, json: bool) -> Result<Exit, Exit> {
    let design = load(dir)?;
    let peer = peer.map(load).transpose()?;
    let r = run_mutation_suite(&design, peer.as_ref());
    if json {
        print_json(&r)?;
    } else {
        println!(
            "[{}] mutate {} mutations={}/{} not_applicable={} invariances={}/{}",
            verdict(r.ok),
            r.design_id,
            r.mutations_caught,
            r.mutations_applicable,
            r.mutations_total - r.mutations_applicable,
            r.invariances_passed,
            r.invariances_total
        );
        if !r.baseline_clean {
            println!("  [FAIL] the unchanged design does not pass its checks");
        }
        for m in r.mutations.iter().filter(|m| !m.caught) {
            if m.applicable {
                println!(
                    "  [MISS] {} expected {} from {}, got {:?} from {:?}",
                    m.id,
                    m.expected_subcode,
                    m.expected_check,
                    m.observed_subcodes,
                    m.failed_checks
                );
            } else {
                println!("  [N/A] {}: nothing in this design to plant it on", m.id);
            }
        }
        for i in &r.invariances {
            println!("  [{}] {}: {}", verdict(i.passed), i.id, i.detail);
        }
        if r.invariances_total < 3 {
            println!("  [N/A] INV-3: needs --peer-design with a different design_id");
        }
    }
    Ok(exit_for(r.ok))
}

fn pinmux(dir: &Path, json: bool) -> Result<Exit, Exit> {
    let design = load(dir)?;
    let s = solve_pinmux(&design).map_err(|e| fail(EXIT_EVAL_ERROR, e))?;
    if json {
        print_json(&s)?;
    } else {
        println!(
            "[{}] pinmux {} signals={} exti={} host_bus={}",
            verdict(s.ok),
            s.mcu,
            s.total_signals,
            s.exti_count,
            s.host_i2c_bus
        );
        for p in &s.problems {
            println!("  {p}");
        }
    }
    Ok(exit_for(s.ok))
}

fn spice(dir: &Path, verify_controls: bool, json: bool) -> Result<Exit, Exit> {
    if !dir.is_dir() {
        return Err(fail(
            EXIT_CLI_IO,
            format!("{} is not a directory", dir.display()),
        ));
    }
    let r = run_spice(dir, verify_controls).map_err(|SpiceError::Io(m)| fail(EXIT_CLI_IO, m))?;
    if json {
        print_json(&r)?;
    } else {
        println!(
            "[{}] spice {} decks={}/{} controls={}/{}",
            verdict(r.ok),
            dir.display(),
            r.decks_passed,
            r.decks_total,
            r.controls_caught,
            r.controls_total
        );
        for d in &r.decks {
            let good = d.passed && d.control.as_ref().is_none_or(|c| c.caught);
            println!(
                "  [{}] {} (corners={})",
                verdict(good),
                d.deck,
                d.measurements.len()
            );
            for m in d
                .measurements
                .iter()
                .filter(|c| c.label.starts_with("SUMMARY"))
            {
                println!("    {}", m.raw);
            }
            for p in &d.problems {
                println!("    {p}");
            }
        }
    }
    Ok(exit_for(r.ok))
}
