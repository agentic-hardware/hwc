//! KiCad file audits and the SPICE deck runner.

#![allow(clippy::unwrap_used)]

mod common;

use common::TempDir;
use hwc_engine::audit::geometry::{RoundRect, arc_points, segment_distance};
use hwc_engine::audit::kicad_net::audit_netlist_str;
use hwc_engine::audit::kicad_pcb::audit_kicad_pcb_str;
use hwc_engine::audit::kicad_sch::audit_kicad_sch_str;
use hwc_engine::audit::sexpr::{parse_sexp, quote};
use hwc_engine::audit::{PcbLimits, audit_by_extension};
use hwc_engine::contract::diagnostic::DiagnosticCode;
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
            format!("(symbol (lib_id \"l:S\") (at {x} {y} 0) (unit 1) (property \"Reference\" \"U{i}\"))")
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
            "(sheet (at 390 20) (size 30 10) (property \"Sheetname\" \"s\"))"
        ),
        [Overflow]
    );
    assert_eq!(
        page(
            a3,
            &one,
            "(sheet (at 52 52) (size 30 10) (property \"Sheetname\" \"s\"))"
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
             (symbol (lib_id \"l:S\") (at 20 100 {deg}) (unit 1) (property \"Reference\" \"U1\")))"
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
    // Prints every `* say:` line whose value matches the current `.param x=` value.
    let sim = "#!/bin/sh\nx=$(sed -n 's/^\\.param x=//p' \"$2\")\nsed -n \"s/^\\* say $x: //p\" \"$2\"\n\
               grep -q \"^\\* rc $x: \" \"$2\" && exit \"$(sed -n \"s/^\\* rc $x: //p\" \"$2\")\"\nexit 0\n";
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
    assert_eq!(run("good", "* say 1: PASS: a\n* say 2: FAIL: a\n"), 0);
    assert_eq!(run("exit_code_control", "* say 1: PASS: a\n* rc 2: 1\n"), 0);
    assert_eq!(run("no_verdict", "* say 2: FAIL: a\n"), 3);
    assert_eq!(
        run(
            "both",
            "* say 1: PASS: a\n* say 1: FAIL: b\n* say 2: FAIL: a\n"
        ),
        3
    );
    assert_eq!(
        run(
            "error",
            "* say 1: PASS: a\n* say 1: Error: x\n* say 2: FAIL: a\n"
        ),
        3
    );
    assert_eq!(
        run(
            "bad_exit",
            "* say 1: PASS: a\n* rc 1: 1\n* say 2: FAIL: a\n"
        ),
        3
    );
    assert_eq!(run("toothless", "* say 1: PASS: a\n* say 2: PASS: a\n"), 3);
    assert_eq!(
        run(
            "crashed_control",
            "* say 1: PASS: a\n* say 2: Error: x\n* rc 2: 1\n"
        ),
        3
    );
    let left = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("hwc-spice-"))
        .count();
    assert_eq!(left, 0, "temporary directories remain");
}
