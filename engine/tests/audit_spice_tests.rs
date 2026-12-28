//! KiCad file audits and the SPICE deck runner.

#![allow(clippy::unwrap_used)]

mod common;

use common::{TempDir, assert_clean, assert_fails, pd_node, pd_node_dir};
use hwc_engine::audit::geometry::{RoundRect, arc_points, segment_distance};
use hwc_engine::audit::kicad_net::audit_netlist_str;
use hwc_engine::audit::kicad_pcb::audit_kicad_pcb_str;
use hwc_engine::audit::kicad_sch::audit_kicad_sch_str;
use hwc_engine::audit::sexpr::{parse_sexp, quote};
use hwc_engine::audit::{PcbLimits, audit_by_extension};
use hwc_engine::contract::diagnostic::DiagnosticCode;
use hwc_engine::emit::{EmitError, emit_all};
use hwc_engine::ir::loader::load_design;
use hwc_engine::mutate::run_mutation_suite;
use hwc_engine::spice::bind::spice_number;
use hwc_engine::spice::{apply_override, deck_paths, fault_override, run_spice};

// ---- S-expressions ----

#[test]
fn sexpr_round_trips_and_rejects_malformed_text() {
    let text = "quote \" slash \\ tab \t line \n end";
    let parsed = parse_sexp(&format!("(a {} b)", quote(text))).unwrap();
    assert_eq!(parsed.atom(1), Some(text));
    for bad in ["", "(a", "(a))", "(a) (b)", "(a \"b)", ")"] {
        assert!(parse_sexp(bad).is_err(), "`{bad}` was accepted");
    }
    assert!(parse_sexp(&"(".repeat(100_000)).is_err());
}

// ---- Geometry ----

#[test]
fn rotated_shapes_have_exact_distances() {
    let deg = f64::to_radians;
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} != {b}");
    // A 2 x 1 pad turned by 90 degrees reaches 0.5 sideways and 1.0 up.
    let pad = RoundRect::sized((0.0, 0.0), (2.0, 1.0), 0.0, deg(90.0));
    near(pad.to_point((1.5, 0.0)), 1.0);
    near(pad.to_point((0.0, 1.5)), 0.5);
    // A unit square turned by 45 degrees points its corner at its neighbour.
    let square = |x: f64, a: f64| RoundRect::sized((x, 0.0), (1.0, 1.0), 0.0, deg(a));
    near(
        square(0.0, 45.0).to_rect(&square(2.0, 0.0)),
        1.5 - 0.5f64.sqrt(),
    );
    assert!(square(0.0, 0.0).to_rect(&RoundRect::circle((0.1, 0.0), 0.05)) <= 0.0);
    // An oval has round ends: its corner is empty.
    let oval = RoundRect::sized((0.0, 0.0), (2.0, 1.0), 0.5, 0.0);
    near(oval.to_point((1.5, 0.0)), 0.5);
    assert!(oval.to_point((1.0, 0.5)) > 0.2);
    near(
        segment_distance((0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)),
        0.0,
    );
}

#[test]
fn arcs_become_16_chords_on_the_true_circle() {
    // Three quarters of a unit circle, the long way round.
    let s = 0.5f64.sqrt();
    let pts = arc_points((1.0, 0.0), (-s, s), (0.0, -1.0));
    assert_eq!(pts.len(), 17);
    for (x, y) in &pts {
        assert!((x.hypot(*y) - 1.0).abs() < 1e-9);
    }
    assert!(
        pts.iter().any(|(x, _)| *x < -0.95),
        "the arc must pass the far side"
    );
}

// ---- PCB ----

fn footprint(refdes: &str, x: f64, rot: f64, pads: &str) -> String {
    format!(
        "(footprint \"lib:x\" (layer \"F.Cu\") (at {x} 0 {rot}) (property \"Reference\" \"{refdes}\") {pads})"
    )
}

fn pad(n: u32, x: f64, layers: &str, net: &str) -> String {
    format!("(pad \"{n}\" smd rect (at {x} 0) (size 1 1) (layers {layers}) {net})")
}

/// Messages and exit code of a PCB audit.
fn pcb(items: &str) -> (i32, Vec<String>) {
    pcb_with(items, PcbLimits::default())
}

fn pcb_with(items: &str, limits: PcbLimits) -> (i32, Vec<String>) {
    let text =
        format!("(kicad_pcb (version 20240108) (net 0 \"\") (net 1 \"A\") (net 2 \"B\") {items})");
    let r = audit_kicad_pcb_str(&text, limits).unwrap();
    (
        r.exit_code(),
        r.errors.iter().map(|e| e.message.clone()).collect(),
    )
}

const F: &str = "\"F.Cu\" \"F.Paste\" \"F.Mask\"";

fn track(x1: f64, y1: f64, x2: f64, y2: f64, net: u32) -> String {
    format!("(segment (start {x1} {y1}) (end {x2} {y2}) (width 0.2) (layer \"F.Cu\") (net {net}))")
}

#[test]
fn track_over_an_unassigned_pad_is_a_bridge() {
    let part = footprint("U1", 0.0, 0.0, &pad(1, 0.0, F, "(net 1 \"A\")"))
        + &footprint("U2", 5.0, 0.0, &pad(7, 0.0, F, ""));
    let (code, errs) = pcb(&(part.clone() + &track(0.0, 0.0, 6.0, 0.0, 1)));
    assert_eq!((code, errs.len()), (3, 1), "{errs:?}");
    assert!(errs[0].contains("unassigned/NC pad U2.7"), "{errs:?}");
    let around = part
        + &track(0.0, 0.0, 3.0, 0.0, 1)
        + &track(3.0, 0.0, 3.0, 2.0, 1)
        + &track(3.0, 2.0, 7.0, 2.0, 1);
    assert_eq!(pcb(&around), (0, vec![]));
}

#[test]
fn pad_clearance_respects_rotation_and_layers() {
    let long = |rot: f64, layers: &str| {
        let p = format!(
            "(pad \"1\" smd rect (at 0 0 {rot}) (size 3 0.5) (layers {layers}) (net 1 \"A\"))"
        );
        footprint("U1", 0.0, rot, &p) + &footprint("U2", 2.0, 0.0, &pad(1, 0.0, F, "(net 2 \"B\")"))
    };
    // Lying flat it reaches 1.5 mm and touches the pad that starts at 1.5 mm.
    assert_eq!(pcb(&long(0.0, F)).0, 3);
    assert_eq!(pcb(&long(90.0, F)).0, 0);
    assert_eq!(pcb(&long(0.0, "\"B.Cu\" \"B.Mask\"")).0, 0);
    // A through-hole pad meets both sides, whichever pad comes first.
    assert_eq!(pcb(&long(0.0, "\"*.Cu\" \"*.Mask\"")).0, 3);
    let swapped = footprint("U1", 0.0, 0.0, &pad(1, 0.0, F, "(net 1 \"A\")"))
        + &footprint(
            "U2",
            1.0,
            0.0,
            &pad(1, 0.0, "\"*.Cu\" \"*.Mask\"", "(net 2 \"B\")"),
        );
    assert_eq!(pcb(&swapped).0, 3);
    // Mask openings are not copper.
    let mask_only =
        footprint("U1", 0.0, 0.0, &pad(1, 0.0, "\"*.Mask\"", "")) + &track(-1.0, 0.0, 1.0, 0.0, 1);
    assert_eq!(pcb(&mask_only).0, 0);
}

#[test]
fn tracks_arcs_and_vias_are_checked() {
    let cross = track(0.0, 0.0, 2.0, 0.0, 1) + &track(1.0, -1.0, 1.0, 1.0, 2);
    assert_eq!(pcb(&cross).0, 3);
    // Only the bulge of the arc comes near the second track.
    let arc = "(arc (start 0 0) (mid 1 1) (end 2 0) (width 0.2) (layer \"F.Cu\") (net 1))";
    assert_eq!(
        pcb(&(arc.to_string() + &track(0.0, 1.25, 2.0, 1.25, 2))).0,
        3
    );
    assert_eq!(
        pcb(&(arc.to_string() + &track(0.0, 1.35, 2.0, 1.35, 2))).0,
        0
    );

    let via = |x: f64, size: f64, kind: &str, net: u32| {
        format!(
            "(via {kind} (at {x} 0) (size {size}) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net {net}))"
        )
    };
    assert_eq!(pcb(&via(0.0, 0.6, "", 1)).0, 0);
    assert_eq!(pcb(&via(0.0, 0.5, "", 1)).0, 3, "0.1 mm annular ring");
    assert_eq!(pcb(&(via(0.0, 0.6, "", 1) + &via(0.65, 0.6, "", 2))).0, 3);
    assert_eq!(
        pcb(&(via(0.0, 0.6, "", 1) + &track(-1.0, 0.45, 1.0, 0.45, 2))).0,
        3
    );
    assert_eq!(pcb(&via(0.0, 0.6, "micro", 1)).0, 3);
    let relaxed = PcbLimits {
        allow_microvias: true,
        ..PcbLimits::default()
    };
    assert_eq!(pcb_with(&via(0.0, 0.6, "micro", 1), relaxed).0, 0);
}

#[test]
fn empty_and_malformed_boards_are_rejected() {
    assert_eq!(pcb("").0, 3);
    assert_eq!(pcb(&footprint("H1", 0.0, 0.0, "")).0, 3);
    let limits = PcbLimits::default();
    assert!(audit_kicad_pcb_str("(kicad_sch)", limits).is_err());
    assert!(audit_kicad_pcb_str("(kicad_pcb (segment (start 0 0)))", limits).is_err());
    assert!(audit_by_extension("txt", "", limits).is_err());
}

// ---- Netlist ----

fn netlist(nets: &str) -> i32 {
    let text =
        format!("(export (components (comp (ref \"R1\")) (comp (ref \"R2\"))) (nets {nets}))");
    audit_netlist_str(&text).unwrap().exit_code()
}

#[test]
fn netlist_audit_rejects_single_nc_and_empty_nets() {
    let net = |name: &str, pins: &[(&str, u32)]| {
        let nodes: String = pins
            .iter()
            .map(|(r, p)| format!("(node (ref \"{r}\") (pin \"{p}\"))"))
            .collect();
        format!("(net (code \"1\") (name \"{name}\") {nodes})")
    };
    assert_eq!(netlist(&net("A", &[("R1", 1), ("R2", 1)])), 0);
    assert_eq!(netlist(""), 3);
    assert_eq!(netlist(&net("A", &[("R1", 1)])), 3);
    assert_eq!(netlist(&net("NC_7", &[("R1", 1), ("R2", 1)])), 3);
    assert_eq!(netlist(&net("A", &[("R1", 1), ("R9", 1)])), 3);
    let shared = net("A", &[("R1", 1), ("R2", 1)]) + &net("B", &[("R1", 1), ("R2", 2)]);
    assert_eq!(netlist(&shared), 3);
}

// ---- Schematic ----

/// Page with 10 x 10 mm symbols at the given positions, one pin on the left of each.
fn page(paper: &str, at: &[(f64, f64)], extra: &str) -> Vec<DiagnosticCode> {
    let symbols: String = at
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            format!("(symbol (lib_id \"l:S\") (at {x} {y} 0) (unit 1) (property \"Reference\" \"U{i}\" (at {x} {y} 0)))")
        })
        .collect();
    let text = format!(
        "(kicad_sch (paper {paper}) (lib_symbols (symbol \"l:S\" (symbol \"S_1_1\" \
         (rectangle (start -5 5) (end 5 -5)) (pin passive line (at -7.5 0 0) (number \"1\"))))) {symbols} {extra})"
    );
    audit_kicad_sch_str(&text)
        .unwrap()
        .errors
        .iter()
        .map(|e| e.code)
        .collect()
}

#[test]
fn schematic_audit_finds_overlaps_and_off_page_items() {
    use DiagnosticCode::{DrcError, Overflow};
    let a3 = "\"A3\"";
    assert_eq!(page(a3, &[(50.0, 50.0), (61.0, 50.0)], ""), []);
    assert_eq!(page(a3, &[(50.0, 50.0), (59.0, 50.0)], ""), [DrcError]);
    // Body inside, pin outside: only the pin is reported.
    assert_eq!(page(a3, &[(18.0, 50.0)], ""), [Overflow]);
    assert_eq!(page(a3, &[(50.0, 281.0)], ""), [Overflow]);
    assert_eq!(page("\"A4\"", &[(50.0, 50.0)], ""), [Overflow]);
    assert_eq!(page("\"User\" 1000 900", &[(50.0, 50.0)], ""), [Overflow]);
    assert_eq!(page("\"A3\" portrait", &[(50.0, 50.0)], ""), [Overflow]);
    let one = [(50.0, 50.0)];
    assert_eq!(
        page(a3, &one, "(wire (pts (xy 50 60) (xy 409 60)))"),
        [Overflow]
    );
    assert_eq!(
        page(a3, &one, "(global_label \"A\" (at 407 60 0))"),
        [Overflow]
    );
    assert_eq!(page(a3, &one, "(global_label \"A\" (at 400 60 180))"), []);
    assert_eq!(
        page(
            a3,
            &one,
            "(sheet (at 390 20) (size 30 10) (property \"Sheetname\" \"s\" (at 60 70 0)))"
        ),
        [Overflow]
    );
    assert_eq!(
        page(
            a3,
            &one,
            "(sheet (at 52 52) (size 30 10) (property \"Sheetname\" \"s\" (at 60 70 0)))"
        ),
        [DrcError]
    );
}

/// A page that holds only wires and labels is not blank, so only its geometry is judged.
#[test]
fn schematic_audit_judges_a_page_without_symbols_by_its_geometry() {
    let page = |x: f64| {
        let text = format!(
            "(kicad_sch (paper \"A3\") (lib_symbols) (wire (pts (xy {x} 50.8) (xy {} 50.8))) \
             (label \"NET\" (at {x} 50.8 0)))",
            x + 25.4
        );
        audit_kicad_sch_str(&text).unwrap()
    };
    assert_eq!(page(50.8).exit_code(), 0);
    let off = page(500.38);
    assert_eq!(off.exit_code(), 3);
    assert!(
        off.errors
            .iter()
            .all(|e| e.code == DiagnosticCode::Overflow)
    );
}

#[test]
fn schematic_audit_applies_rotation_and_rejects_empty_pages() {
    let rotated = |deg: u32| {
        format!(
            "(kicad_sch (paper \"A3\") (lib_symbols (symbol \"l:S\" (symbol \"S_1_1\" \
             (rectangle (start -20 2) (end 20 -2))))) \
             (symbol (lib_id \"l:S\") (at 20 100 {deg}) (unit 1) (property \"Reference\" \"U1\" (at 20 100 0))))"
        )
    };
    assert_eq!(audit_kicad_sch_str(&rotated(0)).unwrap().exit_code(), 3);
    assert_eq!(audit_kicad_sch_str(&rotated(90)).unwrap().exit_code(), 0);
    assert!(audit_kicad_sch_str(&rotated(45)).is_err());
    assert_eq!(
        audit_kicad_sch_str("(kicad_sch (paper \"A3\"))")
            .unwrap()
            .exit_code(),
        3
    );
    let missing = "(kicad_sch (paper \"A3\") (symbol (lib_id \"l:X\") (at 50 50 0) (unit 1)))";
    assert!(audit_kicad_sch_str(missing).is_err());
}

// ---- SPICE ----

#[test]
fn fault_directive_replaces_exactly_one_parameter() {
    let deck =
        "* title\n* @hwc-fault-override: r1=10k\n.param r1 = 5k\n.param r10=7k\nR1 a 0 {r1}\n";
    let (name, value) = fault_override(deck).unwrap();
    let faulted = apply_override(deck, &name, &value).unwrap();
    assert!(
        faulted.contains("\n.param r1=10k\n.param r10=7k\n"),
        "{faulted}"
    );
    assert_eq!(faulted.lines().count(), deck.lines().count());
    assert!(
        fault_override("* title\n.param r1=5k\n").is_err(),
        "missing directive"
    );
    assert!(fault_override("* @hwc-fault-override: r1\n").is_err());
    assert!(
        apply_override(deck, "r2", "1").is_err(),
        "unknown parameter"
    );
    assert!(
        apply_override(deck, "r10", "7k").is_err(),
        "override that changes nothing"
    );
    assert!(apply_override(".param a=1\n.param a=2\n", "a", "3").is_err());
}

#[test]
fn a_design_without_decks_is_an_error() {
    let dir = TempDir::new();
    assert_eq!(deck_paths(dir.path()).unwrap().len(), 0);
    assert!(run_spice(dir.path(), true).is_err());
}

/// The runner is tested with a stand-in simulator, so this needs no ngspice.
#[cfg(unix)]
#[test]
fn runner_judges_verdicts_controls_and_simulator_errors() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::process::Command;

    let dir = TempDir::new();
    // Prints every `* say:` line whose value matches the current `.param x=` value. The runner
    // must pass `-n -b <deck>`, so the user's start-up file cannot change the result.
    let sim = "#!/bin/sh\n[ \"$1 $2\" = \"-n -b\" ] || exit 9\n\
               x=$(sed -n 's/^\\.param x=//p' \"$3\")\nsed -n \"s/^\\* say $x: //p\" \"$3\"\n\
               grep -q \"^\\* rc $x: \" \"$3\" && exit \"$(sed -n \"s/^\\* rc $x: //p\" \"$3\")\"\nexit 0\n";
    dir.write("sim.sh", sim);
    let sim = dir.path().join("sim.sh");
    std::fs::set_permissions(&sim, std::fs::Permissions::from_mode(0o755)).unwrap();

    let run = |name: &str, body: &str| {
        let deck = format!("* title\n* @hwc-fault-override: x=2\n.param x=1\n{body}");
        dir.write(&format!("{name}/spice/a.cir"), &deck);
        let out = Command::new(env!("CARGO_BIN_EXE_hwc"))
            .args(["spice", "--verify-controls", "--json"])
            .arg(dir.path().join(name))
            .env("NGSPICE_BIN", &sim)
            .env("TMPDIR", dir.path())
            .output()
            .unwrap();
        out.status.code().unwrap()
    };
    let pass = "* say 1: PASS: a\n";
    let fail = "* say 2: FAIL: a\n* rc 2: 1\n";
    assert_eq!(run("good", &format!("{pass}{fail}")), 0);
    let bad = [
        ("no_verdict", fail.to_string()),
        ("both", format!("{pass}* say 1: FAIL: b\n{fail}")),
        ("error", format!("{pass}* say 1: Error: x\n{fail}")),
        ("bad_exit", format!("{pass}* rc 1: 1\n{fail}")),
        ("toothless", format!("{pass}* say 2: PASS: a\n")),
        // A control proves something only when the deck itself reports the failure, exits with
        // 1, passes nothing, and the simulator had no trouble.
        ("silent_control", format!("{pass}* rc 2: 1\n")),
        ("control_exit_0", format!("{pass}* say 2: FAIL: a\n")),
        (
            "control_exit_2",
            format!("{pass}* say 2: FAIL: a\n* rc 2: 2\n"),
        ),
        ("control_partial", format!("{pass}* say 2: PASS: b\n{fail}")),
        (
            "control_crash",
            format!("{pass}* say 2: Error: x\n* rc 2: 1\n"),
        ),
        (
            "control_variable",
            format!("{pass}* say 2: no such variable v\n{fail}"),
        ),
        (
            "control_parser",
            format!("{pass}* say 2: PPerror: x\n{fail}"),
        ),
        (
            "control_syntax",
            format!("{pass}* say 2: Syntax error: x\n{fail}"),
        ),
    ];
    for (name, body) in &bad {
        assert_eq!(run(name, body), 3, "{name}");
    }
    // Next to a design, a deck must also use the values of the fitted parts.
    let design = std::fs::read_to_string(pd_node_dir().path().join("design.toml")).unwrap();
    for (name, value, want) in [("bound", "100k", 0), ("drifted", "90k", 3)] {
        for file in ["budget.toml", "stackup.toml", "power_safety.toml"] {
            let text = std::fs::read_to_string(pd_node_dir().path().join(file)).unwrap();
            dir.write(&format!("{name}/{file}"), &text);
        }
        dir.write(&format!("{name}/design.toml"), &design);
        let bind = format!("* @hwc-bind: rtop=R21.r_ohm\n.param rtop={value}\n");
        assert_eq!(run(name, &format!("{bind}{pass}{fail}")), want, "{name}");
    }
    let left = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("hwc-spice-"))
        .count();
    assert_eq!(left, 0, "temporary directories remain");
}

// ---- Round 1: decks belong to the design ----

fn deck(value: &str, target: &str) -> String {
    format!("* title\n* @hwc-bind: rtop={target}\n.param rtop={value}\n.end\n")
}

#[test]
fn deck_parameters_must_match_the_fitted_parts() {
    let with = |value: &str, target: &str| {
        let mut d = pd_node();
        d.spice_decks
            .insert("a.cir".to_string(), deck(value, target));
        d
    };
    for good in ["100k", "100K", "0.1Meg", "1e5", "100000"] {
        assert_clean(&with(good, "R21.r_ohm"));
    }
    assert_clean(&with("10u", "C21.c_uf"));
    assert_clean(&with("1", "R21.tol_pct"));
    for (value, target) in [
        ("100", "R21.r_ohm"),
        ("100m", "R21.r_ohm"),
        ("101k", "R21.r_ohm"),
        ("10n", "C21.c_uf"),
        ("100k", "R999.r_ohm"),
        ("100k", "R21.volts"),
        ("100k", "C21.r_ohm"),
        ("{x}", "R21.r_ohm"),
        ("100k", "R21"),
    ] {
        assert_fails(
            &with(value, target),
            "SPICE-DECK-BINDINGS",
            "DTS_NETLIST_DRIFT",
        );
    }
}

#[test]
fn spice_numbers_follow_the_scale_suffixes() {
    for (text, want) in [
        ("4.7k", 4_700.0),
        ("4.7K", 4_700.0),
        ("1Meg", 1e6),
        ("1MEG", 1e6),
        ("1m", 1e-3),
        ("1M", 1e-3),
        ("4.7uF", 4.7e-6),
        ("10n", 1e-8),
        ("390p", 3.9e-10),
        ("2f", 2e-15),
        ("1e-6", 1e-6),
        ("-3", -3.0),
    ] {
        let got = spice_number(text).unwrap();
        assert!((got / want - 1.0).abs() < 1e-12, "{text} gave {got}");
    }
    for bad in ["", "k", "{a}", "1.2.3"] {
        assert!(spice_number(bad).is_none(), "`{bad}` was accepted");
    }
}

/// Decks are read once with the design, so the hash, the checks, and the bundle all agree.
#[test]
fn decks_are_hashed_and_emitted_from_the_loaded_design() {
    let dir = pd_node_dir();
    let bare = load_design(dir.path()).unwrap();
    let text = deck("100k", "R21.r_ohm");
    dir.write("spice/a.cir", &text);
    let loaded = load_design(dir.path()).unwrap();
    assert_ne!(bare.design_sha256, loaded.design_sha256);
    assert_eq!(loaded.spice_decks["a.cir"], text);
    // Later edits on disk do not reach a bundle of the loaded design.
    dir.write("spice/a.cir", "* tampered\n");
    dir.write("spice/b.cir", "* added\n");
    let out = TempDir::new();
    let files = emit_all(&loaded, out.path()).unwrap().files_written;
    assert!(files.iter().any(|f| f == "spice/a.cir") && !files.iter().any(|f| f == "spice/b.cir"));
    let emitted = std::fs::read_to_string(out.path().join("spice/a.cir")).unwrap();
    // The bundle adds comment lines but keeps every line of the deck.
    assert!(
        text.lines().all(|l| emitted.lines().any(|e| e == l)),
        "{emitted}"
    );
    assert!(emitted.contains(&loaded.design_sha256) && !emitted.contains("tampered"));
    assert_ne!(
        load_design(dir.path()).unwrap().design_sha256,
        loaded.design_sha256
    );
}

#[test]
fn mutation_suite_renames_parts_in_decks_too() {
    let mut d = pd_node();
    d.spice_decks
        .insert("a.cir".to_string(), deck("100k", "R21.r_ohm"));
    let r = run_mutation_suite(&d, None);
    assert!(r.ok, "{:#?}", r.invariances);
}

#[test]
fn a_file_system_failure_is_an_input_output_error() {
    let dir = pd_node_dir();
    dir.write("blocked", "a file, not a directory");
    let target = dir.path().join("blocked/out");
    let d = load_design(dir.path()).unwrap();
    assert!(matches!(emit_all(&d, &target), Err(EmitError::Io(_))));
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_hwc"))
        .arg("emit")
        .arg(dir.path())
        .arg("--out")
        .arg(&target)
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(2), "{status:?}");
}
