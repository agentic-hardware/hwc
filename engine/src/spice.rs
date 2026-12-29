//! Runs a design's ngspice decks, and proves that each deck can fail.
//!
//! Every deck prints `PASS:` or `FAIL:`. A deck also names one bad parameter value in a
//! `* @hwc-fault-override: <param>=<value>` comment; with that value the deck must fail. A
//! `* @hwc-bind: <param>=<refdes>.<field>` comment ties a parameter to a fitted part.

pub mod bind;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::ir::loader::{LoadedDesign, load_design};

const FAULT_TAG: &str = "@hwc-fault-override:";
/// Longest run of one deck.
const DECK_TIMEOUT: Duration = Duration::from_secs(600);
/// Text that means the simulator did not do what the deck asked, whatever its exit code.
/// Compared without regard to letter case.
const FATAL_TEXT: [&str; 5] = [
    "error:",
    "pperror",
    "syntax error",
    "no such variable",
    "timestep too small",
];
/// Exit code with which a deck reports that a limit was broken.
const DECK_FAIL_CODE: i32 = 1;

#[derive(Debug, Clone, Serialize)]
pub struct SpiceCorner {
    pub label: String,
    pub metrics: BTreeMap<String, String>,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeckResult {
    pub deck: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measurements: Vec<SpiceCorner>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ControlResult {
    pub fault_override: String,
    /// Whether the deck failed, as it must, with the fault in place.
    pub caught: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpiceReport {
    pub ok: bool,
    pub decks_total: usize,
    pub decks_passed: usize,
    pub controls_total: usize,
    pub controls_caught: usize,
    pub decks: Vec<DeckResult>,
}

#[derive(Debug)]
pub enum SpiceError {
    /// No decks, no simulator, or a file system problem.
    Io(String),
}

impl std::fmt::Display for SpiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self::Io(m) = self;
        f.write_str(m)
    }
}

/// `<design_dir>/spice/*.cir` in name order; empty when the directory does not exist.
pub fn deck_paths(design_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = design_dir.join("spice");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("list {}: {e}", dir.display()))? {
        let path = entry
            .map_err(|e| format!("list {}: {e}", dir.display()))?
            .path();
        if path.extension().is_some_and(|e| e == "cir") {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// Find the simulator: `NGSPICE_BIN`, then `PATH`, then the local Nix store.
pub fn resolve_ngspice() -> Result<PathBuf, String> {
    if let Some(bin) = env::var_os("NGSPICE_BIN").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(bin);
        return if is_executable(&p) {
            Ok(p)
        } else {
            Err("NGSPICE_BIN does not name an executable file".to_string())
        };
    }
    let on_path = env::var_os("PATH")
        .into_iter()
        .flat_map(|p| env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join("ngspice"))
        .find(|p| is_executable(p));
    if let Some(p) = on_path {
        return Ok(p);
    }
    let mut stored: Vec<PathBuf> = fs::read_dir("/nix/store")
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().contains("-ngspice-"))
                .map(|e| e.path().join("bin/ngspice"))
                .filter(|p| is_executable(p))
                .collect()
        })
        .unwrap_or_default();
    stored.sort();
    stored
        .into_iter()
        .next()
        .ok_or_else(|| "ngspice not found in NGSPICE_BIN, PATH, or /nix/store".to_string())
}

/// Temporary directory that is removed when dropped, also after a panic.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let n = SEQ.fetch_add(1, Ordering::Relaxed);
            let p = env::temp_dir().join(format!("hwc-spice-{}-{n}", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("create a temporary directory: {e}")),
            }
        }
        Err("no free temporary directory name".to_string())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Parameter name and bad value from the deck's fault directive.
pub fn fault_override(deck: &str) -> Result<(String, String), String> {
    let mut found = deck.lines().filter_map(|l| {
        l.trim_start()
            .strip_prefix('*')?
            .trim_start()
            .strip_prefix(FAULT_TAG)
    });
    let first = found
        .next()
        .ok_or_else(|| format!("no `* {FAULT_TAG}` directive"))?;
    if found.next().is_some() {
        return Err(format!("more than one `{FAULT_TAG}` directive"));
    }
    let (name, value) = first
        .split_once('=')
        .map(|(n, v)| (n.trim(), v.trim()))
        .filter(|(n, v)| {
            !n.is_empty()
                && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !v.is_empty()
                && !v.contains(char::is_whitespace)
        })
        .ok_or_else(|| format!("`{FAULT_TAG}{first}` is not `<param>=<value>`"))?;
    Ok((name.to_string(), value.to_string()))
}

/// Replace the value of `.param <name>=...`. The parameter must be defined exactly once.
pub fn apply_override(deck: &str, name: &str, value: &str) -> Result<String, String> {
    let mut hits = 0usize;
    let mut out = String::with_capacity(deck.len() + value.len());
    for line in deck.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let assigned = body
            .trim_start()
            .split_once(char::is_whitespace)
            .filter(|(kw, _)| kw.eq_ignore_ascii_case(".param"))
            .and_then(|(_, rest)| rest.split_once('='))
            .filter(|(n, _)| n.trim().eq_ignore_ascii_case(name));
        let Some((_, old)) = assigned else {
            out.push_str(line);
            continue;
        };
        if old.contains('=') {
            return Err(format!(
                "`.param {name}` shares its line with another parameter"
            ));
        }
        if old.split_whitespace().next() == Some(value) {
            return Err(format!("the override leaves `{name}` at {value}"));
        }
        hits += 1;
        out.push_str(&format!(".param {name}={value}"));
        out.push_str(&line[body.len()..]);
    }
    match hits {
        1 => Ok(out),
        0 => Err(format!("the deck has no `.param {name}=...` line")),
        n => Err(format!("`.param {name}` is defined {n} times")),
    }
}

struct RunOutput {
    exit_code: Option<i32>,
    text: String,
}

/// Wait for the simulator; `None` when it ran too long and was stopped.
fn wait_limited(child: &mut Child) -> Result<Option<Option<i32>>, String> {
    let start = Instant::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| format!("wait for ngspice: {e}"))?
        {
            return Ok(Some(status.code()));
        }
        if start.elapsed() > DECK_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn run_deck(bin: &Path, deck_text: &str, source_dir: &Path) -> Result<RunOutput, String> {
    let tmp = TempDir::new()?;
    let deck = tmp.0.join("deck.cir");
    fs::write(&deck, deck_text).map_err(|e| format!("write a temporary deck: {e}"))?;
    let log_path = tmp.0.join("output.txt");
    let mut log = fs::File::options()
        .create(true)
        .read(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("create a temporary log: {e}"))?;
    let clone = |f: &fs::File| f.try_clone().map_err(|e| format!("share a log: {e}"));
    // Output goes to a file, so a chatty deck cannot fill a pipe and hang.
    // `-n` ignores the user's start-up file, so every machine runs the same simulation.
    let mut child = Command::new(bin)
        .arg("-n")
        .arg("-b")
        .arg("deck.cir")
        .current_dir(&tmp.0)
        // Lets `.include` find files that sit beside the original deck.
        .env("NGSPICE_INPUT_DIR", source_dir)
        .stdin(Stdio::null())
        .stdout(clone(&log)?)
        .stderr(clone(&log)?)
        .spawn()
        .map_err(|e| format!("start ngspice: {e}"))?;
    let status = wait_limited(&mut child)?;
    let mut bytes = Vec::new();
    log.seek(SeekFrom::Start(0))
        .and_then(|_| log.read_to_end(&mut bytes))
        .map_err(|e| format!("read ngspice output: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    match status {
        Some(exit_code) => Ok(RunOutput { exit_code, text }),
        None => Err(format!(
            "ngspice ran longer than {} s",
            DECK_TIMEOUT.as_secs()
        )),
    }
}

/// Lines that start with `tag`, ignoring indentation.
fn has_verdict(text: &str, tag: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with(tag))
}

/// Reasons why a run is not a clean pass; empty for a pass.
fn run_problems(run: &RunOutput) -> Vec<String> {
    let mut out = Vec::new();
    if run.exit_code != Some(0) {
        let code = run
            .exit_code
            .map_or("a signal".to_string(), |c| format!("code {c}"));
        out.push(format!("ngspice ended with {code}"));
    }
    if run.text.contains("FAIL:") {
        let line = run
            .text
            .lines()
            .find(|l| l.contains("FAIL:"))
            .unwrap_or("")
            .trim();
        out.push(format!("the deck reported `{line}`"));
    }
    if !has_verdict(&run.text, "PASS:") {
        out.push("the deck printed no `PASS:` line".to_string());
    }
    out.extend(simulator_error(&run.text).map(|l| format!("simulator message: `{l}`")));
    out
}

/// First line that reports a simulator problem. A deck's own verdict lines do not count.
fn simulator_error(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| {
        let lower = l.to_ascii_lowercase();
        !l.starts_with("FAIL:") && FATAL_TEXT.iter().any(|t| lower.contains(t))
    })
}

/// The control counts only if the deck itself rejected the fault: a `FAIL:` line, no `PASS:`
/// line, its own failure exit code, and no simulator problem that could explain the result.
fn control_verdict(run: &RunOutput) -> Result<(), String> {
    if let Some(line) = simulator_error(&run.text) {
        return Err(format!("the faulted deck broke the simulator: `{line}`"));
    }
    if run.text.contains("PASS:") {
        return Err("the deck still prints `PASS:` with the fault in place".to_string());
    }
    if !has_verdict(&run.text, "FAIL:") {
        return Err("the faulted deck printed no `FAIL:` line".to_string());
    }
    if run.exit_code != Some(DECK_FAIL_CODE) {
        let code = run
            .exit_code
            .map_or("a signal".to_string(), |c| format!("code {c}"));
        return Err(format!(
            "the faulted deck ended with {code}, not code {DECK_FAIL_CODE}"
        ));
    }
    Ok(())
}

/// Extract structured `label: key=value` corner and summary lines printed by a deck.
fn parse_measurements(text: &str) -> Vec<SpiceCorner> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("PASS:")
            || trimmed.starts_with("FAIL:")
            || trimmed.starts_with("Note:")
            || trimmed.starts_with("Warning:")
            || trimmed.starts_with("Using ")
            || trimmed.starts_with("Doing ")
        {
            continue;
        }
        let Some((raw_label, body)) = trimmed.split_once(':') else {
            continue;
        };
        if !body.contains('=') {
            continue;
        }
        let label = raw_label.trim();
        if label.is_empty() || label.len() > 80 {
            continue;
        }
        let mut metrics = BTreeMap::new();
        let tokens: Vec<&str> = body.split_whitespace().collect();
        let mut i = 0;
        while i < tokens.len() {
            if let Some((k, v)) = tokens[i].split_once('=')
                && !k.is_empty()
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !v.is_empty()
            {
                let mut val = v.to_string();
                if i + 1 < tokens.len() {
                    let next = tokens[i + 1];
                    if !next.contains('=')
                        && matches!(
                            next,
                            "V" | "A"
                                | "mA"
                                | "uA"
                                | "s"
                                | "ms"
                                | "us"
                                | "Hz"
                                | "kHz"
                                | "deg"
                                | "dB"
                                | "C"
                                | "Ohm"
                                | "mOhm"
                        )
                    {
                        val.push(' ');
                        val.push_str(next);
                        i += 1;
                    }
                }
                metrics.insert(k.to_string(), val);
            }
            i += 1;
        }
        if !metrics.is_empty() {
            out.push(SpiceCorner {
                label: label.to_string(),
                metrics,
                raw: trimmed.to_string(),
            });
        }
    }
    out
}

fn check_deck(
    bin: &Path,
    path: &Path,
    design: Option<&LoadedDesign>,
    verify_controls: bool,
) -> DeckResult {
    let deck = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("?")
        .to_string();
    let source_dir = path.parent().unwrap_or(Path::new("."));
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            return DeckResult {
                deck,
                passed: false,
                control: None,
                measurements: Vec::new(),
                problems: vec![format!("cannot read the deck: {e}")],
            };
        }
    };
    let control = |problems: &mut Vec<String>| -> Option<ControlResult> {
        let faulted = fault_override(&text)
            .and_then(|(n, v)| Ok((format!("{n}={v}"), apply_override(&text, &n, &v)?)));
        let (label, faulted) = match faulted {
            Ok(v) => v,
            Err(e) => {
                problems.push(format!("negative control: {e}"));
                return Some(ControlResult {
                    fault_override: String::new(),
                    caught: false,
                });
            }
        };
        let verdict = run_deck(bin, &faulted, source_dir).and_then(|r| control_verdict(&r));
        if let Err(e) = &verdict {
            problems.push(format!("negative control {label}: {e}"));
        }
        Some(ControlResult {
            fault_override: label,
            caught: verdict.is_ok(),
        })
    };
    let mut control_problems = Vec::new();
    let ((nominal, measurements), control) = thread::scope(|s| {
        let c = verify_controls.then(|| s.spawn(|| control(&mut control_problems)));
        let (mut nominal, measurements) = match run_deck(bin, &text, source_dir) {
            Ok(run) => (run_problems(&run), parse_measurements(&run.text)),
            Err(e) => (vec![e], Vec::new()),
        };
        nominal.extend(
            bind::problems(&text, design)
                .into_iter()
                .map(|p| format!("DTS_NETLIST_DRIFT: {p}")),
        );
        (
            (nominal, measurements),
            c.and_then(|h| h.join().ok().flatten()),
        )
    });
    let passed = nominal.is_empty();
    let mut problems = nominal;
    problems.extend(control_problems);
    DeckResult {
        deck,
        passed,
        control,
        measurements,
        problems,
    }
}

/// Run every deck of a design, several at a time.
pub fn run_spice(design_dir: &Path, verify_controls: bool) -> Result<SpiceReport, SpiceError> {
    let paths = deck_paths(design_dir).map_err(SpiceError::Io)?;
    if paths.is_empty() {
        return Err(SpiceError::Io(format!(
            "no SPICE decks in {}",
            design_dir.join("spice").display()
        )));
    }
    let bin = resolve_ngspice().map_err(SpiceError::Io)?;
    // Decks can be run on their own, so a missing design only matters to decks that bind to it.
    let design = load_design(design_dir).ok();
    // Each deck uses up to two simulator processes.
    let cores = thread::available_parallelism().map_or(2, usize::from);
    let workers = cores.div_ceil(2).min(paths.len());
    let next = AtomicUsize::new(0);
    let mut decks: Vec<DeckResult> = thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut done = Vec::new();
                    while let Some(p) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                        done.push(check_deck(&bin, p, design.as_ref(), verify_controls));
                    }
                    done
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    decks.sort_by(|a, b| a.deck.cmp(&b.deck));
    let decks_passed = decks.iter().filter(|d| d.passed).count();
    let controls_total = decks.iter().filter(|d| d.control.is_some()).count();
    let controls_caught = decks
        .iter()
        .filter(|d| d.control.as_ref().is_some_and(|c| c.caught))
        .count();
    let controls_ok = !verify_controls || controls_caught == paths.len();
    Ok(SpiceReport {
        // A worker that died would lose decks, so compare with the number found on disk.
        ok: decks_passed == paths.len() && controls_ok,
        decks_total: paths.len(),
        decks_passed,
        controls_total,
        controls_caught,
        decks,
    })
}
