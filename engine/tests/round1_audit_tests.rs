//! Regression tests for the Round 1 KiCad audit findings: copper on no net, impossible sizes,
//! visible text, sheet pins, and labels on parts.

#![allow(clippy::unwrap_used)]

use hwc_engine::audit::PcbLimits;
use hwc_engine::audit::kicad_pcb::audit_kicad_pcb_str;
use hwc_engine::audit::kicad_sch::audit_kicad_sch_str;
use hwc_engine::contract::diagnostic::DiagnosticCode;

const F: &str = "\"F.Cu\" \"F.Paste\" \"F.Mask\"";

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

fn track(x1: f64, y1: f64, x2: f64, y2: f64, net: u32) -> String {
    format!("(segment (start {x1} {y1}) (end {x2} {y2}) (width 0.2) (layer \"F.Cu\") (net {net}))")
}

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

// ---- Round 1: copper on no net, and impossible sizes ----

#[test]
fn copper_on_no_net_is_never_the_same_net() {
    let nc = |x: f64| footprint("U1", x, 0.0, &pad(1, 0.0, F, ""));
    let via = |x: f64| {
        format!("(via (at {x} 0) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net 0))")
    };
    let zero = track(0.0, 0.0, 2.0, 0.0, 0);
    // Net 0 against net 0: pad and pad, track and pad, via and pad, track and track, two vias.
    assert_eq!(pcb(&(nc(0.0) + &nc(0.5))).0, 3);
    assert_eq!(pcb(&(nc(0.0) + &zero)).0, 3);
    assert_eq!(pcb(&(nc(0.0) + &via(0.0))).0, 3);
    assert_eq!(pcb(&(zero.clone() + &track(1.0, -1.0, 1.0, 1.0, 0))).0, 3);
    assert_eq!(pcb(&(via(0.0) + &via(0.5))).0, 3);
    let two_pads = pad(1, 0.0, F, "") + &pad(2, 0.5, F, "");
    assert_eq!(pcb(&footprint("U1", 0.0, 0.0, &two_pads)).0, 3);
    // The same items apart, one terminal drawn as two pads, and one arc are all fine.
    assert_eq!(pcb(&(nc(0.0) + &nc(5.0) + &via(10.0) + &via(12.0))).0, 0);
    let one_terminal = pad(1, 0.0, F, "") + &pad(1, 0.5, F, "");
    assert_eq!(pcb(&footprint("U1", 0.0, 0.0, &one_terminal)).0, 0);
    let arc = "(arc (start 0 0) (mid 1 1) (end 2 0) (width 0.2) (layer \"F.Cu\") (net 0))";
    assert_eq!(pcb(arc).0, 0);
    let same = pad(1, 0.0, F, "(net 1 \"A\")") + &pad(2, 0.5, F, "(net 1 \"A\")");
    assert_eq!(pcb(&footprint("U1", 0.0, 0.0, &same)).0, 0);
}

#[test]
fn sizes_of_zero_or_less_are_malformed() {
    let audit = |item: &str| {
        audit_kicad_pcb_str(&format!("(kicad_pcb {item})"), PcbLimits::default()).is_ok()
    };
    let segment = |w: &str| {
        audit(&format!(
            "(segment (start 0 0) (end 1 0) (width {w}) (layer \"F.Cu\") (net 1))"
        ))
    };
    let via = |size: &str, drill: &str| {
        audit(&format!(
            "(via (at 0 0) (size {size}) (drill {drill}) (layers \"F.Cu\" \"B.Cu\") (net 1))"
        ))
    };
    let hole = |size: &str, drill: &str| {
        let p = format!(
            "(pad \"1\" thru_hole circle (at 0 0) (size {size}) {drill} (layers \"*.Cu\"))"
        );
        audit(&footprint("J1", 0.0, 0.0, &p))
    };
    assert!(segment("0.2") && via("0.6", "0.3") && hole("1.6 1.6", "(drill 1)"));
    assert!(hole("1.6 1.6", "(drill oval 0.6 1.2)"));
    for bad in ["0", "-0.2", "nan"] {
        assert!(!segment(bad), "track width {bad}");
        assert!(!via(bad, "0.3"), "via size {bad}");
        assert!(!via("0.6", bad), "via drill {bad}");
        assert!(!hole(&format!("1.6 {bad}"), "(drill 1)"), "pad size {bad}");
    }
    assert!(!hole("1.6 1.6", "(drill 0)") && !hole("1.6 1.6", "(drill -1)"));
    assert!(!hole("1.6 1.6", "(drill oval 0.6 0)") && !hole("1.6 1.6", ""));
}

// ---- Round 1: visible text, sheet pins, and labels on parts ----

#[test]
fn visible_properties_and_sheet_pins_stay_on_the_page() {
    use DiagnosticCode::Overflow;
    let a3 = "\"A3\"";
    let audit = |prop: &str| {
        let text = format!(
            "(kicad_sch (paper {a3}) (lib_symbols (symbol \"l:S\" (symbol \"S_1_1\" \
             (rectangle (start -5 5) (end 5 -5))))) (symbol (lib_id \"l:S\") (at 50 50 0) (unit 1) {prop}))"
        );
        let r = audit_kicad_sch_str(&text).unwrap();
        r.errors.iter().map(|e| e.code).collect::<Vec<_>>()
    };
    let prop = |value: &str, at: &str, effects: &str| {
        audit(&format!(
            "(property \"Value\" \"{value}\" (at {at}) (effects (font (size 1 1)) {effects}))"
        ))
    };
    assert_eq!(prop("ABCDEFGHIJ", "50 60 0", ""), []);
    // Centred text of 10 mm starts 5 mm to the left of its position.
    assert_eq!(prop("ABCDEFGHIJ", "16 60 0", ""), [Overflow]);
    assert_eq!(prop("ABCDEFGHIJ", "16 60 0", "(justify left)"), []);
    assert_eq!(prop("ABCDEFGHIJ", "400 60 0", "(justify left)"), [Overflow]);
    assert_eq!(prop("ABCDEFGHIJ", "400 60 0", "(justify right)"), []);
    // Turned text needs the room above and below instead.
    assert_eq!(prop("ABCDEFGHIJ", "16 60 90", ""), []);
    assert_eq!(prop("ABCDEFGHIJ", "50 282 90", ""), [Overflow]);
    // Hidden and empty text draws nothing.
    assert_eq!(prop("ABCDEFGHIJ", "500 60 0", "(hide yes)"), []);
    assert_eq!(prop("ABCDEFGHIJ", "500 60 0", "hide"), []);
    assert_eq!(prop("ABCDEFGHIJ", "500 60 0", "(hide no)"), [Overflow]);
    assert_eq!(prop("", "500 60 0", ""), []);
    let v9 = "(property \"Value\" \"ABC\" (at 500 60 0) (hide yes) (effects (font (size 1 1))))";
    assert_eq!(audit(v9), []);

    let sheet = |items: &str| {
        let one = [(50.0, 50.0)];
        page(
            a3,
            &one,
            &format!("(sheet (at 100 100) (size 30 10) {items})"),
        )
    };
    assert_eq!(sheet("(pin \"CLK\" input (at 100 105 180))"), []);
    assert_eq!(sheet("(pin \"CLK\" input (at 410 105 0))"), [Overflow]);
    assert_eq!(
        sheet("(property \"Sheetname\" \"s\" (at 420 90 0))"),
        [Overflow]
    );
}

#[test]
fn a_label_on_a_part_it_does_not_name_is_caught() {
    use DiagnosticCode::DrcError;
    let a3 = "\"A3\"";
    // Bodies span 45..55 and 95..105; each pin tip is 7.5 mm left of the centre.
    let two = [(50.0, 50.0), (100.0, 50.0)];
    let label = |at: &str| page(a3, &two, &format!("(global_label \"NET\" (at {at}))"));
    assert_eq!(label("70 50 0"), []);
    assert_eq!(label("92 50 0"), [DrcError]);
    assert_eq!(label("100 60 90"), [DrcError]);
    // The outline has height: this one only grazes the lower edge of the body.
    assert_eq!(label("97 55.5 0"), [DrcError]);
    assert_eq!(label("97 57 0"), []);
    // On its own pin, or joined to it by one wire, the label names that part.
    assert_eq!(label("92.5 50 0"), []);
    let wired = "(wire (pts (xy 92.5 50) (xy 90 50))) (global_label \"NET\" (at 90 50 0))";
    assert_eq!(page(a3, &two, wired), []);
    let other = "(wire (pts (xy 42.5 50) (xy 42.5 40) (xy 93 40) (xy 93 50))) \
                 (global_label \"NET\" (at 93 50 0))";
    assert_eq!(page(a3, &two, other), [DrcError]);
}
