//! Loads a declarative TOML design directory, merges subsystem fragments, resolves the shared
//! `catalog/` (`truths/`, `parts/`, `models.toml`, `mcu/*.toml`), and computes `design_sha256`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::contract::denominator::sha256_hex;
use crate::ir::device_model::{DeviceModel, DeviceModelCatalog, McuCatalog};
use crate::ir::model::{
    BudgetSpec, DesignManifest, Instance, MechanicsSpec, PowerSafetySpec, StackupSpec,
    SubsystemFragment,
};
use crate::ir::truth::{ComponentTruth, PartRecord};

#[derive(Debug, Clone)]
pub enum LoadError {
    Io(String),
    Parse(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) | Self::Parse(m) => f.write_str(m),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedDesign {
    pub root_dir: PathBuf,
    pub catalog_dir: PathBuf,
    pub manifest: DesignManifest,
    pub budget: BudgetSpec,
    pub stackup: StackupSpec,
    pub mechanics: Option<MechanicsSpec>,
    pub power_safety: Option<PowerSafetySpec>,
    pub device_models: DeviceModelCatalog,
    pub mcu_catalogs: BTreeMap<String, McuCatalog>,
    pub truths_by_file: BTreeMap<String, ComponentTruth>,
    pub truths_by_mpn: BTreeMap<String, ComponentTruth>,
    pub parts_by_mpn: BTreeMap<String, PartRecord>,
    /// `spice/*.cir` by file name, as read at load time. Emission and checks use this copy, so
    /// one design hash always names one set of decks.
    pub spice_decks: BTreeMap<String, String>,
    pub design_sha256: String,
}

pub fn load_design(dir: &Path) -> Result<LoadedDesign, LoadError> {
    if !dir.is_dir() {
        return Err(LoadError::Io(format!(
            "design directory not found: {}",
            dir.display()
        )));
    }
    let mut hash_entries: Vec<(String, Vec<u8>)> = Vec::new();
    let manifest_bytes = read_tracked(dir, "design.toml", &mut hash_entries)?;
    let manifest_str = std::str::from_utf8(&manifest_bytes)
        .map_err(|e| LoadError::Parse(format!("design.toml UTF-8: {e}")))?;
    let mut manifest: DesignManifest = toml::from_str(manifest_str)
        .map_err(|e| LoadError::Parse(format!("design.toml parse: {e}")))?;

    let mut includes = manifest.includes.clone();
    includes.sort();
    for rel in includes {
        let bytes = read_tracked(dir, &rel, &mut hash_entries)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|e| LoadError::Parse(format!("{rel} UTF-8: {e}")))?;
        let frag: SubsystemFragment =
            toml::from_str(text).map_err(|e| LoadError::Parse(format!("{rel} parse: {e}")))?;
        manifest.instances.extend(frag.instances);
        manifest.rails.extend(frag.rails);
        manifest.sequencing_edges.extend(frag.sequencing_edges);
        manifest.kill_switches.extend(frag.kill_switches);
        manifest.high_speed_buses.extend(frag.high_speed_buses);
        manifest.i2c_buses.extend(frag.i2c_buses);
        manifest.clocks.extend(frag.clocks);
        manifest.rf_chains.extend(frag.rf_chains);
    }

    let budget: BudgetSpec = load_toml(dir, "budget.toml", &mut hash_entries)?;
    let stackup: StackupSpec = load_toml(dir, "stackup.toml", &mut hash_entries)?;
    let mechanics: Option<MechanicsSpec> = if dir.join("mechanics.toml").is_file() {
        Some(load_toml(dir, "mechanics.toml", &mut hash_entries)?)
    } else {
        None
    };
    let power_safety: Option<PowerSafetySpec> = if dir.join("power_safety.toml").is_file() {
        Some(load_toml(dir, "power_safety.toml", &mut hash_entries)?)
    } else {
        None
    };

    let spice_decks = load_spice_decks(dir, &mut hash_entries)?;

    // Resolve shared catalog directory (local `<design>/catalog` overrides if present).
    let local_cat = dir.join("catalog");
    let catalog_dir = if local_cat.is_dir() && local_cat.join("models.toml").is_file() {
        local_cat
    } else {
        let rel_cat = dir.join(&manifest.catalog_dir);
        if rel_cat.is_dir() {
            rel_cat
        } else {
            dir.join("../catalog")
        }
    };

    let mut device_models = DeviceModelCatalog {
        schema_version: "0.1.0".to_string(),
        models: BTreeMap::new(),
    };
    if catalog_dir.join("models.toml").is_file() {
        let bytes = fs::read(catalog_dir.join("models.toml"))
            .map_err(|e| LoadError::Io(format!("read models.toml: {e}")))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|e| LoadError::Parse(format!("models.toml UTF-8: {e}")))?;
        device_models = toml::from_str(text)
            .map_err(|e| LoadError::Parse(format!("models.toml parse: {e}")))?;
        hash_entries.push(("catalog/models.toml".to_string(), bytes));
    }

    let mut mcu_catalogs = BTreeMap::new();
    let mcu_dir = catalog_dir.join("mcu");
    if mcu_dir.is_dir() {
        for path in sorted_files_with_ext(&mcu_dir, "toml")? {
            let bytes = fs::read(&path)
                .map_err(|e| LoadError::Io(format!("read {}: {e}", path.display())))?;
            let text = std::str::from_utf8(&bytes)
                .map_err(|e| LoadError::Parse(format!("{} UTF-8: {e}", path.display())))?;
            let mc: McuCatalog = toml::from_str(text)
                .map_err(|e| LoadError::Parse(format!("{} parse: {e}", path.display())))?;
            let rel = format!(
                "catalog/mcu/{}",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("mcu")
            );
            hash_entries.push((rel, bytes));
            mcu_catalogs.insert(mc.mpn.clone(), mc);
        }
    }

    let mut truths_by_file = BTreeMap::new();
    let mut truths_by_mpn = BTreeMap::new();
    let mut parts_by_mpn = BTreeMap::new();
    let mut cat_roots = vec![catalog_dir.clone()];
    if dir.join("catalog").is_dir() && dir.join("catalog") != catalog_dir {
        cat_roots.push(dir.join("catalog"));
    }
    for root in cat_roots {
        let truths_dir = root.join("truths");
        if truths_dir.is_dir() {
            for path in sorted_files_with_ext(&truths_dir, "json")? {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| LoadError::Io(format!("bad filename: {}", path.display())))?
                    .to_string();
                let bytes = fs::read(&path)
                    .map_err(|e| LoadError::Io(format!("read {}: {e}", path.display())))?;
                let truth: ComponentTruth = serde_json::from_slice(&bytes)
                    .map_err(|e| LoadError::Parse(format!("parse truth {file_name}: {e}")))?;
                hash_entries.push((format!("catalog/truths/{file_name}"), bytes));
                truths_by_mpn
                    .entry(truth.mpn.clone())
                    .or_insert_with(|| truth.clone());
                truths_by_file.insert(file_name, truth);
            }
        }
        let parts_dir = root.join("parts");
        if parts_dir.is_dir() {
            for path in sorted_files_with_ext(&parts_dir, "json")? {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| LoadError::Io(format!("bad filename: {}", path.display())))?
                    .to_string();
                let bytes = fs::read(&path)
                    .map_err(|e| LoadError::Io(format!("read {}: {e}", path.display())))?;
                let part: PartRecord = serde_json::from_slice(&bytes)
                    .map_err(|e| LoadError::Parse(format!("parse part {file_name}: {e}")))?;
                hash_entries.push((format!("catalog/parts/{file_name}"), bytes));
                parts_by_mpn.insert(part.mpn.clone(), part);
            }
        }
    }

    hash_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut canonical = Vec::new();
    for (rel, bytes) in &hash_entries {
        canonical.extend_from_slice(rel.as_bytes());
        canonical.push(0);
        canonical.extend_from_slice(sha256_hex(bytes).as_bytes());
        canonical.push(b'\n');
    }
    let design_sha256 = sha256_hex(&canonical);

    Ok(LoadedDesign {
        root_dir: dir.to_path_buf(),
        catalog_dir,
        manifest,
        budget,
        stackup,
        mechanics,
        power_safety,
        device_models,
        mcu_catalogs,
        truths_by_file,
        truths_by_mpn,
        parts_by_mpn,
        spice_decks,
        design_sha256,
    })
}

impl LoadedDesign {
    pub fn truth_for<'a>(&'a self, inst: &Instance) -> Option<&'a ComponentTruth> {
        if let Some(tf) = inst.truth_file.as_deref() {
            return self.truths_by_file.get(tf);
        }
        self.truths_by_mpn.get(&inst.mpn)
    }

    pub fn model_for<'a>(&'a self, inst: &Instance) -> Option<&'a DeviceModel> {
        self.device_models.get(&inst.mpn)
    }

    pub fn part_for<'a>(&'a self, inst: &Instance) -> Option<&'a PartRecord> {
        self.parts_by_mpn.get(&inst.mpn)
    }

    pub fn mcu_catalog_for<'a>(&'a self, mpn: &str) -> Option<&'a McuCatalog> {
        self.mcu_catalogs.get(mpn)
    }
}

fn read_tracked(
    dir: &Path,
    rel: &str,
    hash_entries: &mut Vec<(String, Vec<u8>)>,
) -> Result<Vec<u8>, LoadError> {
    let path = dir.join(rel);
    let bytes =
        fs::read(&path).map_err(|e| LoadError::Io(format!("read {}: {e}", path.display())))?;
    hash_entries.push((rel.replace('\\', "/"), bytes.clone()));
    Ok(bytes)
}

fn load_spice_decks(
    dir: &Path,
    hash_entries: &mut Vec<(String, Vec<u8>)>,
) -> Result<BTreeMap<String, String>, LoadError> {
    let mut decks = BTreeMap::new();
    let spice_dir = dir.join("spice");
    if !spice_dir.is_dir() {
        return Ok(decks);
    }
    for path in sorted_files_with_ext(&spice_dir, "cir")? {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| LoadError::Io(format!("bad filename: {}", path.display())))?
            .to_string();
        let bytes = read_tracked(dir, &format!("spice/{name}"), hash_entries)?;
        let text = String::from_utf8(bytes)
            .map_err(|e| LoadError::Parse(format!("spice/{name} UTF-8: {e}")))?;
        decks.insert(name, text);
    }
    Ok(decks)
}

fn load_toml<T: serde::de::DeserializeOwned>(
    dir: &Path,
    rel: &str,
    hash_entries: &mut Vec<(String, Vec<u8>)>,
) -> Result<T, LoadError> {
    let bytes = read_tracked(dir, rel, hash_entries)?;
    let text =
        std::str::from_utf8(&bytes).map_err(|e| LoadError::Parse(format!("{rel} UTF-8: {e}")))?;
    toml::from_str(text).map_err(|e| LoadError::Parse(format!("{rel} parse: {e}")))
}

fn sorted_files_with_ext(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, LoadError> {
    let mut out = Vec::new();
    let entries =
        fs::read_dir(dir).map_err(|e| LoadError::Io(format!("read_dir {}: {e}", dir.display())))?;
    for entry in entries {
        let path = entry
            .map_err(|e| LoadError::Io(format!("dir entry {}: {e}", dir.display())))?
            .path();
        if path.extension().and_then(|s| s.to_str()) == Some(ext) {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}
