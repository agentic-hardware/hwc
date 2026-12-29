//! Artifact compiler: every file in the bundle comes from one design hash.

pub mod firmware;
pub mod kicad;
pub mod schematic;
pub mod solvers;
pub mod summary;
pub mod values;

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::audit::kicad_net::audit_netlist_str;
use crate::audit::kicad_sch::audit_kicad_sch_str;
use crate::contract::denominator::sha256_hex;
use crate::ir::loader::LoadedDesign;
use crate::ir::netlist::NetlistGraph;
use crate::verify::verify_design;

/// Marker written into every generated schematic page and SPICE deck.
pub const GENERATOR: &str = "hwc";
pub(crate) const DECK_STAMP: &str = "* hwc design_sha256:";

/// Why a bundle was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    /// The output directory could not be read or written.
    Io(String),
    /// The design cannot be turned into a valid bundle.
    Render(String),
}

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) | Self::Render(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for EmitError {}

#[derive(Debug, Clone, Serialize)]
pub struct EmitSummary {
    pub out_dir: String,
    pub design_sha256: String,
    pub files_written: Vec<String>,
}

pub(crate) struct Artifact {
    pub path: String,
    pub content: String,
}

impl Artifact {
    pub(crate) fn new(path: impl Into<String>, content: String) -> Self {
        Self {
            path: path.into(),
            content,
        }
    }
}

/// Stable identifier derived from a tag, so regenerating a design never churns KiCad objects.
pub fn deterministic_uuid(tag: &str) -> String {
    let h = sha256_hex(tag.as_bytes());
    // Version 5 and variant bits keep strict UUID parsers happy.
    format!(
        "{}-{}-5{}-a{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

fn pretty<T: Serialize>(name: &str, v: &T) -> Result<Artifact, String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| format!("serialize {name}: {e}"))?;
    Ok(Artifact::new(name, text + "\n"))
}

/// Render the whole bundle in memory. Same design, same bytes.
fn render_bundle(design: &LoadedDesign) -> Result<Vec<Artifact>, String> {
    let netlist = NetlistGraph::compile(design);
    let verified = verify_design(design);
    let mut files = vec![
        Artifact::new("netlist.net", kicad::render_netlist(design, &netlist)),
        Artifact::new("rules.kicad_dru", kicad::render_dru(design)),
        Artifact::new("board_pins.h", firmware::render_c_header(design)?),
        Artifact::new(
            "controller.overlay",
            firmware::render_zephyr_overlay(design),
        ),
        Artifact::new("platform.repl", firmware::render_renode_repl(design)),
        Artifact::new("bom.csv", solvers::render_bom_csv(design)),
        Artifact::new("bom_grouped.csv", solvers::render_bom_grouped_csv(design)),
        pretty("bom.json", &solvers::render_bom_json(design))?,
        pretty("denominator-manifest.json", &verified.manifest)?,
        pretty(".sculta-meta.json", &solvers::render_sculta_meta(design))?,
        Artifact::new(
            "DESIGN_SUMMARY.md",
            summary::render_design_summary(design, &netlist, &verified),
        ),
    ];
    if let Some(mechanics) = &design.mechanics {
        files.push(Artifact::new(
            "thermal.sif",
            solvers::render_elmer_sif(design, mechanics),
        ));
    }
    files.extend(solvers::render_spice_decks(design));
    files.extend(schematic::render_pages(design)?);

    // The bundle must survive the same audits that a third-party file would face.
    for f in files.iter().filter(|f| f.path.ends_with(".kicad_sch")) {
        let report = audit_kicad_sch_str(&f.content)?;
        if let Some(e) = report.errors.first() {
            return Err(format!("{} fails its own audit: {}", f.path, e.message));
        }
    }
    if verified.report.ok && !netlist.nets.is_empty() {
        let report = audit_netlist_str(&files[0].content)?;
        if let Some(e) = report.errors.first() {
            return Err(format!("netlist.net fails its own audit: {}", e.message));
        }
    }
    Ok(files)
}

/// Render the bundle, then write it. Nothing is written when rendering fails.
pub fn emit_all(design: &LoadedDesign, out_dir: &Path) -> Result<EmitSummary, EmitError> {
    let files = render_bundle(design).map_err(EmitError::Render)?;
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::from([out_dir.to_path_buf()]);
    dirs.extend(
        files
            .iter()
            .filter_map(|f| out_dir.join(&f.path).parent().map(Path::to_path_buf)),
    );
    for dir in &dirs {
        fs::create_dir_all(dir)
            .map_err(|e| EmitError::Io(format!("create {}: {e}", dir.display())))?;
    }
    for f in &files {
        let p = out_dir.join(&f.path);
        fs::write(&p, &f.content)
            .map_err(|e| EmitError::Io(format!("write {}: {e}", p.display())))?;
    }
    let written: BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    remove_stale(
        out_dir,
        "schematic",
        "kicad_sch",
        &schematic::generator_mark(),
        &written,
    )
    .map_err(EmitError::Io)?;
    remove_stale(out_dir, "spice", "cir", DECK_STAMP, &written).map_err(EmitError::Io)?;
    Ok(EmitSummary {
        out_dir: out_dir.display().to_string(),
        design_sha256: design.design_sha256.clone(),
        files_written: files.into_iter().map(|f| f.path).collect(),
    })
}

/// Delete pages and decks that an earlier run generated and this run did not. Files without the
/// generator's mark belong to someone else and stay.
fn remove_stale(
    out_dir: &Path,
    sub: &str,
    extension: &str,
    mark: &str,
    written: &BTreeSet<&str>,
) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(out_dir.join(sub)) else {
        return Ok(());
    };
    for entry in entries {
        let path = entry.map_err(|e| format!("list {sub}: {e}"))?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let ours = path.extension().is_some_and(|e| e == extension)
            && !written.contains(format!("{sub}/{name}").as_str())
            && fs::read_to_string(&path).is_ok_and(|t| t.contains(mark));
        if ours {
            fs::remove_file(&path).map_err(|e| format!("remove {}: {e}", path.display()))?;
        }
    }
    Ok(())
}
