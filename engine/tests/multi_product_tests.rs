//! Product generality: checks, mutations, emitted files, and the MCP session on synthetic
//! products that share nothing but the catalog.

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;

use common::{
    TempDir, assert_clean, assert_fails, findings, part, parts_only, pd_node, pd_node_dir,
};
use hwc_engine::audit::kicad_net::audit_netlist_str;
use hwc_engine::audit::kicad_sch::audit_kicad_sch_str;
use hwc_engine::audit::sexpr::{Sexp, parse_sexp};
use hwc_engine::emit::emit_all;
use hwc_engine::ir::loader::{LoadedDesign, load_design};
use hwc_engine::mcp::{McpSession, tool_definitions};
use hwc_engine::mutate::run_mutation_suite;
use hwc_engine::verify::domains::solve_pinmux;
use hwc_engine::verify::verify_design;
use serde_json::{Value, json};

// ---- Products ----

#[test]
fn product_without_battery_or_radio_is_clean_and_silent() {
    let d = pd_node();
    let out = verify_design(&d);
    assert_clean(&d);
    let ids: BTreeSet<&str> = out
        .manifest
        .sets
        .passed
        .iter()
        .map(String::as_str)
        .collect();
    assert!(ids.len() >= 35, "only {} checks ran", ids.len());
    for id in [
        "PD-SINK-PROTECTION",
        "SEC-USB-DATA-GATE",
        "KS-LEAKAGE/port_off",
        "FW-PINMUX",
    ] {
        assert!(ids.contains(id), "{id} did not run");
    }
    for absent in [
        "BATT-SAFETY-BARRIERS",
        "RF-BAND-PERFORMANCE",
        "MEC-Z-STACKUP",
    ] {
        assert!(
            !ids.contains(absent),
            "{absent} ran on a product without that hardware"
        );
    }
    assert_eq!(
        serde_json::to_string(&out.report).unwrap(),
        r#"{"ok":true,"strict_failed":false,"summary":{"errors":0,"warnings":0}}"#
    );
}

#[test]
fn missing_sections_become_unknown_when_the_product_needs_them() {
    let mut d = pd_node();
    d.budget.required_rf_bands = vec!["n78".to_string()];
    let out = verify_design(&d);
    assert!(
        out.manifest
            .sets
            .unknown
            .iter()
            .any(|u| u.starts_with("RF-"))
    );
    assert!(!out.manifest.is_gate_clean());

    let mut d = pd_node();
    d.power_safety = None;
    let out = verify_design(&d);
    assert!(
        out.manifest
            .sets
            .unknown
            .contains(&"PD-SINK-PROTECTION".to_string())
    );
}

#[test]
fn structural_defects_are_caught() {
    let edit = |f: &dyn Fn(&mut LoadedDesign)| {
        let mut d = pd_node();
        f(&mut d);
        d
    };
    let nc_power = edit(&|d| {
        let u6 = part(d, "U6");
        u6.pins.remove("5");
        u6.nc_pins.push("5".to_string());
    });
    assert_fails(&nc_power, "NET-PIN-PARITY", "PINOUT_UNVERIFIED");
    let floating_ground = edit(&|d| {
        part(d, "U6")
            .pins
            .insert("2".to_string(), "MCU_BOOT0".to_string());
    });
    assert_fails(
        &floating_ground,
        "NET-GROUND-CONTINUITY",
        "PINOUT_UNVERIFIED",
    );
    let duplicate = edit(&|d| {
        let copy = part(d, "R1").clone();
        d.manifest.instances.push(copy);
    });
    assert_fails(&duplicate, "NET-COMPILE", "PINOUT_UNVERIFIED");
    let unmodelled = edit(&|d| {
        let mpn = part(d, "U6").mpn.clone();
        d.device_models.models.remove(&mpn);
    });
    assert_fails(&unmodelled, "CAT-DEVICE-MODELS", "PINOUT_UNVERIFIED");
    let too_closed = edit(&|d| {
        for t in &mut d.manifest.domains {
            t.max_openness = "O0".to_string();
        }
    });
    assert_fails(&too_closed, "STR-OPENNESS-POLICY", "BLOB_POLICY_VIOLATION");
}

#[test]
fn single_pin_net_is_caught() {
    let mut d = pd_node();
    part(&mut d, "R32")
        .pins
        .insert("1".to_string(), "LONELY".to_string());
    let out = verify_design(&d);
    assert!(
        out.manifest
            .sets
            .failed
            .contains(&"NET-NO-DANGLING".to_string()),
        "{:?}",
        findings(&out)
    );
}

#[test]
fn pinmux_solver_counts_and_rejects() {
    let mut d = pd_node();
    let s = solve_pinmux(&d).unwrap();
    assert!(s.ok, "{:?}", s.problems);
    assert_eq!((s.total_signals, s.exti_count), (16, 3));
    // PB4 shares interrupt line 4 with PC4.
    d.manifest.controller_config.as_mut().unwrap().signals[0].pin = "PB4".to_string();
    assert!(!solve_pinmux(&d).unwrap().ok);
}

#[test]
fn mutation_suite_passes_with_and_without_a_peer() {
    let d = pd_node();
    let r = run_mutation_suite(&d, None);
    let missed: Vec<&str> = r
        .mutations
        .iter()
        .filter(|m| m.applicable && !m.caught)
        .map(|m| m.id.as_str())
        .collect();
    assert!(missed.is_empty(), "missed {missed:?}");
    assert_eq!((r.mutations_total, r.invariances_total), (24, 2));
    assert!(r.mutations_applicable >= 17, "{}", r.mutations_applicable);
    // This product has no mechanics file, so the thermal defect cannot apply.
    let by_id = |id: &str| r.mutations.iter().find(|m| m.id.starts_with(id)).unwrap();
    assert!(!by_id("M20").applicable && !by_id("M08").applicable);
    assert!(r.ok, "{:#?}", r.invariances);

    // Deleting the only kill switch of a domain that requires one is one of the completeness probes.
    let probed = r.invariances.iter().any(|i| {
        i.id.starts_with("INV-2") && i.detail.contains("kill_switches.port_off") && i.passed
    });
    assert!(probed, "{:#?}", r.invariances);

    // A product is no proof of generality for itself, so that invariance is not counted.
    let mut peer = pd_node();
    let own = run_mutation_suite(&d, Some(&peer));
    assert!(own.ok && own.invariances_total == 2);
    peer.manifest.design_id = "other-product".to_string();
    peer.design_sha256 = "0".repeat(64);
    let other = run_mutation_suite(&d, Some(&peer));
    assert!(other.ok && other.invariances_total == 3);
    // A broken peer fails the suite.
    part(&mut peer, "C1").pins.remove("2");
    assert!(!run_mutation_suite(&d, Some(&peer)).ok);
}

// ---- Emitter ----

/// Two 100-pin connectors mated pin to pin, plus enough resistors to need several pages.
fn big_board() -> LoadedDesign {
    let mut t = String::new();
    for r in ["J1", "J2"] {
        let _ = write!(t, "{r} DF40HC(3.0)-100DS-0.4V(51) connector d");
        for pin in 1..=100 {
            let _ = write!(t, " {pin}=LONG_SIGNAL_NAME_{pin}");
        }
        t.push('\n');
    }
    for n in 1..=400 {
        let _ = writeln!(
            t,
            "R{n} CRCW0402100KFKED passive d 1=LONG_SIGNAL_NAME_{} 2=GND",
            n % 100 + 1
        );
    }
    parts_only("synthetic-big-board", &t)
}

fn numbers(node: &Sexp, name: &str) -> (f64, f64) {
    node.child_xy(name).unwrap()
}

/// Coordinates in hundredths of a millimetre, so that they compare exactly.
fn key((x, y): (f64, f64)) -> (i64, i64) {
    ((x * 100.0).round() as i64, (y * 100.0).round() as i64)
}

type Nets = BTreeMap<String, BTreeSet<(String, String)>>;

/// Rebuild the netlist from what is drawn: Union-Find over wires, labels, and power ports.
fn drawn_nets(sch: &str, nets: &mut Nets) {
    let root = parse_sexp(sch).unwrap();
    let mut parent: BTreeMap<(i64, i64), (i64, i64)> = BTreeMap::new();
    let find = |p: &mut BTreeMap<(i64, i64), (i64, i64)>, mut k: (i64, i64)| -> (i64, i64) {
        p.entry(k).or_insert(k);
        while p[&k] != k {
            let next = p[&k];
            let grand = *p.entry(next).or_insert(next);
            p.insert(k, grand);
            k = grand;
        }
        k
    };
    let join = |p: &mut BTreeMap<(i64, i64), (i64, i64)>, a: (i64, i64), b: (i64, i64)| {
        let (ra, rb) = (find(p, a), find(p, b));
        if ra != rb {
            p.insert(rb, ra);
        }
    };
    for w in root.children("wire") {
        let pts: Vec<_> = w
            .child("pts")
            .unwrap()
            .children("xy")
            .map(|xy| key((xy.num(1).unwrap(), xy.num(2).unwrap())))
            .collect();
        for pair in pts.windows(2) {
            join(&mut parent, pair[0], pair[1]);
        }
    }
    let mut names: BTreeMap<(i64, i64), String> = BTreeMap::new();
    for kind in ["global_label", "label", "hierarchical_label"] {
        for l in root.children(kind) {
            let r = find(&mut parent, key(numbers(l, "at")));
            names
                .entry(r)
                .or_insert_with(|| l.atom(1).unwrap().to_string());
        }
    }
    let open: BTreeSet<_> = root
        .children("no_connect")
        .map(|n| key(numbers(n, "at")))
        .collect();
    let lib = root.child("lib_symbols").unwrap();
    let mut comp_pins: Vec<(String, String, (i64, i64))> = Vec::new();
    for sym in root.children("symbol") {
        let (x, y) = numbers(sym, "at");
        let id = sym.child_atom("lib_id").unwrap();
        let unit = format!("_{}_1", sym.child_atom("unit").unwrap());
        let def = lib
            .children("symbol")
            .find(|s| s.atom(1) == Some(id))
            .unwrap();
        let is_power = def.child("power").is_some();
        let refdes = sym.property("Reference").unwrap();
        for pin in def
            .children("symbol")
            .filter(|u| u.atom(1).unwrap().ends_with(&unit))
            .flat_map(|u| u.children("pin"))
        {
            let (px, py) = numbers(pin, "at");
            let tip = key((x + px, y - py));
            if is_power {
                let r = find(&mut parent, tip);
                let net = sym.property("Value").unwrap().to_string();
                names.entry(r).or_insert(net);
                continue;
            }
            if open.contains(&tip) {
                continue;
            }
            let number = pin.child_atom("number").unwrap();
            comp_pins.push((refdes.to_string(), number.to_string(), tip));
        }
    }
    for (refdes, number, tip) in comp_pins {
        let r = find(&mut parent, tip);
        let net = names
            .get(&r)
            .unwrap_or_else(|| panic!("{refdes}.{number} has no label or power symbol"));
        nets.entry(net.clone())
            .or_default()
            .insert((refdes, number));
    }
}

fn file_nets(text: &str) -> Nets {
    let root = parse_sexp(text).unwrap();
    root.child("nets")
        .unwrap()
        .children("net")
        .map(|n| {
            let nodes = n
                .children("node")
                .map(|p| {
                    (
                        p.child_atom("ref").unwrap().into(),
                        p.child_atom("pin").unwrap().into(),
                    )
                })
                .collect();
            (n.child_atom("name").unwrap().to_string(), nodes)
        })
        .collect()
}

/// Emit, audit every page, and compare the drawing with the netlist. Returns the page count.
fn emit_and_compare(d: &LoadedDesign) -> usize {
    let out = TempDir::new();
    let summary = emit_all(d, out.path()).unwrap();
    let mut nets = Nets::new();
    let mut pages = 0;
    for f in summary
        .files_written
        .iter()
        .filter(|f| f.ends_with(".kicad_sch"))
    {
        let text = fs::read_to_string(out.path().join(f)).unwrap();
        let report = audit_kicad_sch_str(&text).unwrap();
        assert_eq!(report.exit_code(), 0, "{f}: {:?}", report.errors);
        drawn_nets(&text, &mut nets);
        pages += 1;
    }
    let net_text = fs::read_to_string(out.path().join("netlist.net")).unwrap();
    assert_eq!(audit_netlist_str(&net_text).unwrap().exit_code(), 0);
    assert_eq!(nets, file_nets(&net_text));
    pages
}

#[test]
fn emitted_pages_fit_a3_and_match_the_netlist() {
    assert!(emit_and_compare(&pd_node()) >= 2);
    assert!(
        emit_and_compare(&big_board()) >= 4,
        "root plus at least three pages"
    );
}

#[test]
fn real_designs_emit_readable_schematics_matching_netlists() {
    for rel in [
        "../designs/openphone-track-b",
        "../designs/reference-usb-pd-sensor-hub",
    ] {
        let d = load_design(std::path::Path::new(rel)).unwrap();
        let out = TempDir::new();
        let summary = emit_all(&d, out.path()).unwrap();
        let mut nets = Nets::new();
        let mut direct_wires = 0usize;
        let mut gnd_labels = 0usize;
        let mut block_frames = 0usize;
        let mut human_vals = 0usize;
        let mut datasheets = 0usize;
        for f in summary
            .files_written
            .iter()
            .filter(|f| f.ends_with(".kicad_sch"))
        {
            let text = fs::read_to_string(out.path().join(f)).unwrap();
            let report = audit_kicad_sch_str(&text).unwrap();
            assert_eq!(report.exit_code(), 0, "{rel}/{f}: {:?}", report.errors);
            drawn_nets(&text, &mut nets);
            let root = parse_sexp(&text).unwrap();
            gnd_labels += root
                .children("global_label")
                .filter(|l| l.atom(1) == Some("GND"))
                .count();
            block_frames += root.children("rectangle").count();
            for w in root.children("wire") {
                let pts: Vec<_> = w
                    .child("pts")
                    .unwrap()
                    .children("xy")
                    .map(|xy| (xy.num(1).unwrap(), xy.num(2).unwrap()))
                    .collect();
                if pts.len() >= 2 && (pts[1].0 - pts[0].0).hypot(pts[1].1 - pts[0].1) > 3.0 {
                    direct_wires += 1;
                }
            }
            for sym in root.children("symbol") {
                if let Some(v) = sym.property("Value")
                    && (v.contains('\u{03a9}') || v.contains("nF") || v.contains("\u{00b5}F"))
                {
                    human_vals += 1;
                }
                if let Some(ds) = sym.property("Datasheet")
                    && ds.starts_with("http")
                {
                    datasheets += 1;
                }
            }
        }
        let net_text = fs::read_to_string(out.path().join("netlist.net")).unwrap();
        assert_eq!(nets, file_nets(&net_text), "{rel}: schematic != netlist");
        assert_eq!(gnd_labels, 0, "{rel}: expected 0 global_label GND");
        assert!(direct_wires > 0, "{rel}: expected direct local 2-pin wires");
        assert!(block_frames > 0, "{rel}: expected titled block frames");
        assert!(human_vals > 0, "{rel}: expected human passive values");
        assert!(datasheets > 0, "{rel}: expected populated Datasheet URLs");
    }
}

#[test]
fn hundred_pin_connector_uses_two_columns() {
    let out = TempDir::new();
    emit_all(&big_board(), out.path()).unwrap();
    let text = fs::read_to_string(out.path().join("schematic/main.kicad_sch")).unwrap();
    let root = parse_sexp(&text).unwrap();
    let connector = root
        .child("lib_symbols")
        .unwrap()
        .children("symbol")
        .find(|s| s.atom(1).unwrap().contains("DF40"))
        .unwrap();
    let unit = connector.child("symbol").unwrap();
    let mut columns: BTreeMap<i64, usize> = BTreeMap::new();
    for pin in unit.children("pin") {
        *columns.entry(key(numbers(pin, "at")).0).or_default() += 1;
    }
    assert_eq!(columns.values().copied().collect::<Vec<_>>(), [50, 50]);
    let body = unit.child("rectangle").unwrap();
    let height = numbers(body, "start").1 - numbers(body, "end").1;
    assert!((120.0..=135.0).contains(&height), "{height} mm");
}

/// One part number may have two pin maps with names of different length.
#[test]
fn same_part_number_with_other_pin_names_gets_its_own_symbol() {
    let table = "J1 PZ254V-11-02P connector d 1=A 2=B\nJ2 PZ254V-11-02P connector d 1=A 2=B\n";
    let mut d = parts_only("synthetic-twins", table);
    let mut truth = d.truths_by_mpn["PZ254V-11-02P"].clone();
    truth.pins[0].name = "A_MUCH_LONGER_PIN_NAME_THAN_BEFORE".to_string();
    d.truths_by_file.insert("other.json".to_string(), truth);
    part(&mut d, "J2").truth_file = Some("other.json".to_string());
    emit_and_compare(&d);
}

#[test]
fn emit_is_deterministic_and_replaces_only_its_own_files() {
    let d = pd_node();
    let (a, b) = (TempDir::new(), TempDir::new());
    a.write("schematic/old.kicad_sch", "(kicad_sch (generator \"hwc\"))");
    a.write(
        "schematic/mine.kicad_sch",
        "(kicad_sch (generator \"eeschema\"))",
    );
    let files = emit_all(&d, a.path()).unwrap().files_written;
    assert_eq!(files, emit_all(&d, b.path()).unwrap().files_written);
    for f in &files {
        assert_eq!(
            fs::read(a.path().join(f)).unwrap(),
            fs::read(b.path().join(f)).unwrap(),
            "{f}"
        );
    }
    assert!(!a.path().join("schematic/old.kicad_sch").exists());
    assert!(a.path().join("schematic/mine.kicad_sch").exists());
    assert!(
        !files.iter().any(|f| f == "thermal.sif"),
        "no mechanics, no thermal deck"
    );
}

#[test]
fn emitted_header_bom_and_sidecar_follow_the_contract() {
    let d = pd_node();
    let out = TempDir::new();
    emit_all(&d, out.path()).unwrap();
    let read = |f: &str| fs::read_to_string(out.path().join(f)).unwrap();
    let header = read("board_pins.h");
    for line in [
        "#ifndef HWC_NODE_BOARD_PINS_H_",
        "#define NODE_DESIGN_ID \"synthetic-pd-node\"",
        "#define NODE_HOST_I2C_BUS \"i2c3\"",
        "#define NODE_IWDG_TIMEOUT_MS 1500U",
        "#define NODE_SIGNAL_COUNT 16U",
        "#define NODE_PIN_PD_INT_N \"PC4\"",
        "#define NODE_EXTI_COUNT 3U",
        "#define NODE_EXTI_MASK 0x001CU",
        "#define NODE_HOST_I2C_ADDR_7BIT 0x38U",
    ] {
        assert!(
            header.lines().any(|l| l == line),
            "missing `{line}` in\n{header}"
        );
    }
    assert!(
        !header.contains("CHARGER") && !header.contains("DPR"),
        "no battery, no macros"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&read(".sculta-meta.json")).unwrap(),
        json!({ "schema_version": "1.0", "keepouts_3d": [] })
    );
    for f in [
        "netlist.net",
        "rules.kicad_dru",
        "controller.overlay",
        "bom.csv",
        "schematic/root.kicad_sch",
    ] {
        assert!(
            read(f).contains(&d.design_sha256),
            "{f} lacks the design hash"
        );
    }
}

#[test]
fn bom_quotes_part_numbers_with_commas() {
    let d = parts_only(
        "synthetic-bom",
        "D1 BAT54C,215 diode_or d 1=A 2=B 3=C\nD2 BAT54C,215 diode_or d 1=A 2=B 3=C\n",
    );
    let out = TempDir::new();
    emit_all(&d, out.path()).unwrap();
    let csv = fs::read_to_string(out.path().join("bom.csv")).unwrap();
    assert!(csv.contains("D1,\"BAT54C,215\",diode_or,"), "{csv}");
}

// ---- MCP ----

fn call(s: &mut McpSession, tool: &str, args: Value) -> Value {
    let req = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": tool, "arguments": args }
    });
    let resp = s.handle(&req).unwrap();
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{resp}"));
    serde_json::from_str(text).unwrap()
}

#[test]
fn mcp_eval_rolls_back_a_strict_failure() {
    let good = pd_node_dir();
    let bad = pd_node_dir();
    let text = fs::read_to_string(bad.path().join("design.toml")).unwrap();
    bad.write(
        "design.toml",
        &text
            .replace("synthetic-pd-node", "broken")
            .replace("0466005.NRHF", "TBD"),
    );
    let dir = |d: &TempDir| d.path().to_str().unwrap().to_string();
    let mut s = McpSession::default();
    let status = |s: &mut McpSession| call(s, "inspect", json!({ "topic": "status" }));

    assert_eq!(
        call(&mut s, "eval", json!({ "design_dir": dir(&good) }))["ok"],
        true
    );
    assert_eq!(status(&mut s)["design_id"], "synthetic-pd-node");

    // Strict failure: reported, and the session keeps the good design.
    let r = call(
        &mut s,
        "eval",
        json!({ "design_dir": dir(&bad), "strict": true }),
    );
    assert_eq!(
        (&r["ok"], &r["strict_failed"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(status(&mut s)["design_id"], "synthetic-pd-node");
    let r = call(&mut s, "eval", json!({ "design_dir": "/does/not/exist" }));
    assert_eq!(r["ok"], false);
    assert_eq!(status(&mut s)["design_id"], "synthetic-pd-node");

    // Without strict the failing design is kept; a checkpoint brings the good one back.
    assert_eq!(
        call(&mut s, "tx", json!({ "action": "checkpoint" }))["depth"],
        1
    );
    call(
        &mut s,
        "eval",
        json!({ "design_dir": dir(&bad), "strict": false }),
    );
    assert_eq!(status(&mut s)["design_id"], "broken");
    let out = TempDir::new();
    let target = out.path().join("bundle");
    let export = json!({ "out_dir": target.to_str().unwrap() });
    assert_eq!(call(&mut s, "export", export.clone())["ok"], false);
    assert!(!target.exists(), "a refused export must write nothing");
    assert_eq!(
        call(&mut s, "tx", json!({ "action": "rollback" }))["ok"],
        true
    );
    assert_eq!(status(&mut s)["design_id"], "synthetic-pd-node");
    assert_eq!(call(&mut s, "export", export)["ok"], true);
    assert!(target.join("netlist.net").is_file());
    assert_eq!(call(&mut s, "tx", json!({ "action": "undo" }))["ok"], false);
}

#[test]
fn mcp_protocol_and_schemas() {
    let mut s = McpSession::default();
    let subcodes = call(&mut s, "inspect", json!({ "topic": "subcodes" }));
    assert_eq!(subcodes["count"], 52);
    let names: BTreeSet<&str> = subcodes["subcodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 52);

    let tools = tool_definitions();
    let tools = tools.as_array().unwrap();
    let verbs: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(verbs, ["eval", "inspect", "tx", "export"]);
    for t in tools {
        // One token covers at least one byte, so this bounds the token count from above.
        assert!(
            t.to_string().len() < 1_000,
            "{} schema is too long",
            t["name"]
        );
    }

    let code = |r: Option<Value>| r.unwrap()["error"]["code"].as_i64().unwrap();
    assert_eq!(code(s.handle_line("{not json")), -32700);
    assert_eq!(
        code(s.handle(&json!({ "jsonrpc": "2.0", "id": 1 }))),
        -32600
    );
    assert_eq!(
        code(s.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "nope" }))),
        -32601
    );
    let bad = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "eval", "arguments": { "design_dir": "x", "strict": "no" } }
    });
    assert_eq!(code(s.handle(&bad)), -32602);
    let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert!(s.handle(&note).is_none(), "notifications get no answer");
}
