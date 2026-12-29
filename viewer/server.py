"""Local web workbench for the designs in this repository. Python standard library only.

    python3 viewer/server.py --host 127.0.0.1 --port 8765

Every design table is optional here. The page shows what a design declares and never assumes that a
product has kill switches, a battery, radios, or an enclosure.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import math
import re
import sys
import tempfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, quote, unquote, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
from evaluate import (  # noqa: E402
    BUILD, CATALOG, DESIGNS, HWC, MCAD_ASSETS, MCAD_DIR, POCKET, ROOT, ViewerError, contained, ensure_emitted, ensure_mcad,
    evaluate, expected_bundle_files, gate_clean, is_stale, load_manifest, mcad_payload, read_json, read_toml, run,
    signature, tracked_design_files, tracked_spice_decks)
from g0_evidence import collect_g0_evidence  # noqa: E402
from helpers import (  # noqa: E402
    build_bom_grouped, describe_check, load_check_docs, load_parts, natural_key, part_metadata, toolchain_summary)
from kicad_svg import extract_sheet_index, render_svg  # noqa: E402

STATIC = ROOT / "viewer" / "static"
SLUGS = ("openphone-track-b", "openphone-pocket-evt1", "reference-usb-pd-sensor-hub")
STATIC_TYPES = {
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".webp": "image/webp",
    ".woff2": "font/woff2",
    ".txt": "text/plain; charset=utf-8",
}
SDA_HOLD_MIN_NS = 100.0  # Same floor as engine/src/verify/domains.rs.
SPICE_SCALE = {"t": 1e12, "g": 1e9, "k": 1e3, "m": 1e-3, "u": 1e-6, "n": 1e-9, "p": 1e-12, "f": 1e-15}
NUMBER_RE = re.compile(r"([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)([A-Za-z]*)")
CHECK_CACHE: dict[str, tuple[tuple, dict]] = {}
CSP = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; frame-ancestors 'none'"


def check_slug(slug: str) -> str:
    if slug not in SLUGS or not (DESIGNS / slug / "design.toml").is_file():
        raise ViewerError(404, "Unknown design.")
    return slug


def load_truths() -> tuple[dict[str, dict], dict[str, dict]]:
    """Component truth by file name and by part number. The first file wins a shared part number, as in the compiler."""
    by_file, by_mpn = {}, {}
    for path in sorted((CATALOG / "truths").glob("*.json")):
        truth = read_json(path) | {"file": path.relative_to(ROOT).as_posix()}
        by_file[path.name] = truth
        if truth.get("mpn"):
            by_mpn.setdefault(truth["mpn"], truth)
    return by_file, by_mpn


def truth_for(inst: dict, by_file: dict[str, dict], by_mpn: dict[str, dict]) -> dict:
    """The truth file that the part names, or else the one for its part number. See `truth_for` in ir/loader.rs."""
    if inst.get("truth_file"):
        return by_file.get(Path(inst["truth_file"]).name, {})
    return by_mpn.get(inst["mpn"], {})


def truth_key(inst: dict) -> str:
    return inst.get("truth_file") or inst["mpn"]


def fitted_cost(instances: list[dict]) -> float:
    return round(sum(i.get("unit_cost_usd", 0.0) * i.get("qty", 1) for i in instances if not i.get("dnp")), 4)


def denominator(slug: str) -> dict:
    """Always run live `hwc check` (cached by input signature) so emitted manifests cannot spoof results."""
    key = signature(slug)
    if slug in CHECK_CACHE and CHECK_CACHE[slug][0] == key:
        return CHECK_CACHE[slug][1]
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "manifest.json"
        result = run([HWC, "check", f"designs/{slug}", "--json", "--manifest-out", str(out)])
        data, source = read_json(out), "live hwc check"
    if not data:
        return {"ok": False, "source": source, "error": result["stderr"] or "hwc check wrote no manifest.",
                "summary": {}, "checks": []}
    sets, summary = data.get("sets", {}), data.get("summary", {})
    status = {i["id"] if isinstance(i, dict) else i: name
              for name in ("passed", "failed", "waived", "unknown") for i in sets.get(name, [])}
    check_docs = load_check_docs()
    checks = []
    for i in sets.get("required", []):
        meta = describe_check(i, check_docs)
        checks.append({"id": i, "group": i.split("-")[0], "status": status.get(i, "unknown"),
                       "title": meta["title"], "area": meta["area"], "description": meta["description"]})
    view = {"ok": gate_clean(data), "source": source, "gate_id": data.get("gate_id"),
            "artifact_sha256": data.get("artifact_sha256"), "summary": summary,
            "checks": checks}
    CHECK_CACHE[slug] = (key, view)
    return view


def i2c_timing(bus: dict) -> dict | None:
    """Decode an STM32 TIMINGR value. Every field counts prescaled kernel clock periods."""
    raw, mhz = bus.get("timingr_hex"), bus.get("kernel_clock_mhz")
    try:
        value = int(raw, 16)
        tick_ns = ((value >> 28) + 1) * 1000.0 / mhz
    except (TypeError, ValueError, ZeroDivisionError):
        return None
    f = {"scldel": value >> 20 & 15, "sdadel": value >> 16 & 15, "sclh": value >> 8 & 255, "scll": value & 255}
    hold = tick_ns * f["sdadel"]
    declared = float(bus.get("sda_hold_ns") or 0)
    need = max(SDA_HOLD_MIN_NS, declared * 0.5)
    period = tick_ns * (f["sclh"] + 1 + f["scll"] + 1)
    return {"kernel_hz": round(mhz * 1e6), "presc": value >> 28, **f, "tick_ns": round(tick_ns, 3),
            "sda_hold_ns": round(hold, 2), "declared_hold_ns": declared or None, "required_hold_ns": need,
            "setup_ns": round(tick_ns * (f["scldel"] + 1), 2), "scl_khz": round(1e6 / period, 1), "ok": hold >= need}


def controller_view(manifest: dict, truths: dict[str, dict], on_net: dict[str, list[dict]]) -> dict | None:
    cfg = manifest.get("controller_config")
    if not cfg:
        return None
    mpn = cfg.get("mcu_mpn", "")
    mcu = read_toml(CATALOG / "mcu" / f"{mpn.lower()}.toml") if re.fullmatch(r"[\w.-]+", mpn) else {}
    placed = sorted((i for i in manifest.get("instances", []) if i["mpn"] == mpn), key=lambda i: bool(i.get("dnp")))
    pads = {port: p["pin_id"] for p in truths.get(truth_key(placed[0]) if placed else mpn, {}).get("pins", [])
            for port in re.findall(r"\bP[A-K]\d{1,2}\b", p.get("name", ""))}
    refs = {i["refdes"] for i in placed}
    signals = []
    for s in cfg.get("signals", []):
        line = re.search(r"\d+$", s["pin"])
        af_pin = mcu.get("valid_afs", {}).get(s.get("af", ""))
        signals.append(s | {
            "package_pin": pads.get(s["pin"]), "exti_line": int(line[0]) if s.get("exti") and line else None,
            "af_ok": None if not s.get("af") else af_pin == s["pin"],
            "loads": sorted({p["refdes"] for p in on_net.get(s.get("net", ""), []) if p["refdes"] not in refs}),
        })
    buses = [b | {"timing": i2c_timing(b)} for b in manifest.get("i2c_buses", [])]
    lines = sorted(s["exti_line"] for s in signals if s["exti_line"] is not None)
    return {k: v for k, v in cfg.items() if k != "signals"} | {
        "refdes": sorted(refs), "mcu": mcu, "signals": signals, "i2c_buses": buses, "exti_lines": lines,
        "exti_conflicts": sorted({n for n in lines if lines.count(n) > 1})}


def spice_number(text: str) -> float | None:
    m = NUMBER_RE.fullmatch(text.strip())
    if not m:
        return None
    unit = m[2].lower()
    scale = 1e6 if unit.startswith("meg") else 25.4e-6 if unit.startswith("mil") else SPICE_SCALE.get(unit[:1], 1.0)
    return float(m[1]) * scale


def spice_view(slug: str, fitted: dict[str, dict], models: dict) -> list[dict]:
    decks = []
    for path in tracked_spice_decks(slug):
        text = path.read_text(encoding="utf-8")
        params: dict[str, list[str]] = {}
        for line in re.findall(r"^\s*\.param\s+(.*)$", text, re.I | re.M):
            for name, value in re.findall(r"(\w+)\s*=\s*(.*?)(?=\s+\w+\s*=|$)", re.split(r"[;$]", line)[0].strip()):
                params.setdefault(name.lower(), []).append(value.strip())
        rows = []
        for param, ref, fld in re.findall(r"^\s*\*\s*@hwc-bind:\s*(\S+?)\s*=\s*(\S+)\.(\w+)\s*$", text, re.M):
            model = models.get(fitted.get(ref, {}).get("mpn"), {})
            have = model.get("r25_ohm") if fld == "r_ohm" and model.get("kind") == "ntc_thermistor" else model.get(fld)
            have = have * 1e-6 if fld == "c_uf" and have is not None else have
            values = params.get(param.lower(), [])
            used = spice_number(values[0]) if len(values) == 1 else None
            same = have is not None and used is not None and math.isclose(have, used, rel_tol=1e-4)
            rows.append({"param": param, "refdes": ref, "field": fld, "mpn": fitted.get(ref, {}).get("mpn"),
                         "modelled": used, "fitted": have, "match": same})
        title = re.sub(r"^(\.title|\*)\s*", "", text.partition("\n")[0], flags=re.I)
        decks.append({"name": path.name, "title": title, "source": text, "bindings": rows,
                      "lines": text.count("\n"), "path": f"spice/{path.name}",
                      "fault_overrides": re.findall(r"@hwc-fault-override:\s*(.+)", text),
                      "unresolved": re.findall(r"@hwc-unresolved-\w+:\s*(.+)", text)})
    return decks


def mechanics_view(mech: dict, budget: dict) -> dict | None:
    """Stack height and temperatures from the same formulas as `hwc check`."""
    if not mech:
        return None
    columns = []
    for col in mech.get("z_columns", []):
        parts = col.get("slices", [])
        nominal, tol = sum(p["nominal_mm"] for p in parts), sum(p["tol_mm"] for p in parts)
        rss = math.sqrt(sum(p["tol_mm"] ** 2 for p in parts))
        columns.append(col | {"nominal_mm": round(nominal, 3), "rss_mm": round(nominal + rss, 3),
                              "worst_mm": round(nominal + tol, 3), "limit_mm": budget.get("z_max_mm")})
    t, thermal = mech.get("thermal_model"), None
    if t:
        stack = sum(x["thickness_mm"] * 1e3 / (x["k_w_per_mk"] * x["area_mm2"]) for x in t.get("layers", []))
        power, loss = t["steady_power_w"], t.get("batt_charge_loss_w", 0.0)
        rise = max(power, 0.8 * power + loss) * t["r_theta_skin_to_amb_degc_per_w"]
        skin = t["ambient_degc"] + rise
        junction = skin + power * (t["r_theta_jc_degc_per_w"] + stack)
        rows = [("Steady power", power, budget.get("max_steady_power_w"), "W"),
                ("Skin temperature", skin, budget.get("max_skin_temp_degc"), "degC"),
                ("Junction temperature", junction, budget.get("max_junction_temp_degc"), "degC")]
        if budget.get("max_batt_charge_temp_degc") is not None and "r_theta_batt_break_degc_per_w" in t:
            battery = t["ambient_degc"] + 4.0 * loss + rise * 12.0 / (12.0 + t["r_theta_batt_break_degc_per_w"])
            rows.append(("Battery temperature while charging", battery, budget["max_batt_charge_temp_degc"], "degC"))
        thermal = {"ambient_degc": t["ambient_degc"], "layers": t.get("layers", []),
                   "rows": [{"label": a, "value": round(b, 2), "limit": c, "unit": d} for a, b, c, d in rows]}
    return mech | {"z_columns": columns, "thermal": thermal}


def file_entries(base: Path, paths: list[Path]) -> list[dict]:
    return [{"path": p.relative_to(base).as_posix(), "size": p.stat().st_size}
            for p in paths if p.is_file() and not p.is_symlink()]


def design_payload(slug: str) -> dict:
    manifest = load_manifest(slug)
    full = manifest.get("mode") == "full_netlist"
    if full:
        ensure_emitted(slug)
    budget = read_toml(DESIGNS / slug / "budget.toml")
    instances = manifest.get("instances", [])
    mpns = {i["mpn"] for i in instances}
    models = read_toml(CATALOG / "models.toml").get("models", {})
    by_file, by_mpn = load_truths()
    parts_map = load_parts()
    truths = {truth_key(i): t for i in instances if (t := truth_for(i, by_file, by_mpn))}
    checks = denominator(slug)
    sheets = (extract_sheet_index(BUILD / slug / "schematic") if full
              else {"sheets": [], "net_map": {}, "net_pins": {}, "part_sheets": {}})
    bom, on_net = [], {}
    for inst in sorted(instances, key=lambda x: natural_key(x["refdes"])):
        truth = truths.get(truth_key(inst))
        names = {p["pin_id"]: p for p in (truth or {}).get("pins", [])}
        wiring, nc = inst.get("pins", {}), inst.get("nc_pins", [])
        ids = [*names, *(p for p in [*wiring, *nc] if p not in names)]
        rows = [{"pin": p, "name": names.get(p, {}).get("name", ""), "net": wiring.get(p), "nc": p in nc,
                 "direction": names.get(p, {}).get("direction", "")} for p in ids]
        for row in rows:
            if row["net"]:
                on_net.setdefault(row["net"], []).append({"refdes": inst["refdes"], "pin": row["pin"], "name": row["name"]})
        qty, unit = inst.get("qty", 1), inst.get("unit_cost_usd", 0.0)
        pmeta = part_metadata(inst, truth, parts_map.get(inst["mpn"]), models.get(inst["mpn"]))
        bom.append(inst | pmeta | {
            "truth_key": truth_key(inst), "qty": qty, "dnp": inst.get("dnp", False), "unit_cost_usd": unit,
            "ext_cost_usd": round(qty * unit, 4), "pins": rows, "sheets": sheets["part_sheets"].get(inst["refdes"], [])})
    bom_grouped = build_bom_grouped(bom)
    fitted = {i["refdes"]: i for i in instances if not i.get("dnp")}
    required = ({c["id"].removeprefix("KS-DECL-") for c in checks["checks"] if c["id"].startswith("KS-DECL-")}
                | {*budget.get("required_kill_switch_domains", [])}
                | {d["id"] for d in manifest.get("domains", []) if d.get("requires_kill_switch")})
    switches = [k | {"crossings": [{"net": n, "parts": sorted({p["refdes"] for p in on_net.get(n, [])})}
                                   for n in k.get("crossing_nets", [])]} for k in manifest.get("kill_switches", [])]
    switched = {k["target_domain"] for k in switches}
    domains = [d | {"switch_required": d["id"] in required,
                    "has_switch": d["id"] in switched}
               for d in manifest.get("domains", [])]
    header = {k: v for k, v in manifest.items() if not isinstance(v, (list, dict)) or k in ("boot_policy", "debug_policy", "brief")}
    return {
        "slug": slug, "manifest": header, "budget": budget, "denominator": checks,
        "title": manifest.get("title") or manifest.get("design_id") or slug,
        "summary": manifest.get("summary") or "",
        "brief": manifest.get("brief") or None,
        "stackup": read_toml(DESIGNS / slug / "stackup.toml") or None,
        "mechanics": mechanics_view(read_toml(DESIGNS / slug / "mechanics.toml"), budget),
        "power_safety": read_toml(DESIGNS / slug / "power_safety.toml") or None,
        "bom": bom, "bom_grouped": bom_grouped, "bom_total_usd": fitted_cost(instances), "net_count": len(on_net),
        "models": {m: models[m] for m in mpns if m in models},
        "truths": {m: {k: v for k, v in t.items() if k != "pins"} for m, t in truths.items()},
        "rails": manifest.get("rails", []), "sequencing_edges": manifest.get("sequencing_edges", []),
        "domains": domains, "kill_switches": switches,
        "missing_kill_switch_domains": sorted(required - switched),
        "controller": controller_view(manifest, truths, on_net),
        "high_speed_buses": manifest.get("high_speed_buses", []), "rf_chains": manifest.get("rf_chains", []),
        "clocks": manifest.get("clocks", []), "spice_decks": spice_view(slug, fitted, models),
        "artifacts": file_entries(BUILD / slug, expected_bundle_files(slug)),
        "sources": file_entries(DESIGNS / slug, tracked_design_files(slug)),
        "artifacts_stale": manifest.get("mode") == "full_netlist" and is_stale(slug),
        "schematic": sheets, "has_mcad": slug == POCKET,
    }


TRUST_SCOPE_LABELS = {
    "BSP_POWER_THERMAL_ONLY": "Bench bring-up: power, thermal & OS (boot flash stays on CM5 module)",
    "FULL_SUB6_5G_CHIP_DOWN_TARGET": "Pocket handset target: full verified boot (planned 10L chip-down board)",
    "REFERENCE_DESIGN_NON_PHONE": "Non-phone example board (proves cross-product generality)",
}
DOMAIN_LABELS = {
    "dom_baseband": "Cellular modem",
    "dom_wifi": "Wi-Fi & Bluetooth",
    "dom_mic": "Microphone",
    "dom_cam": "Camera",
    "dom_gnss": "GNSS (GPS)",
}


def compare_rows(designs: dict[str, dict]) -> list[dict]:
    def mode_label(d: dict) -> str:
        raw = d["manifest"].get("mode", "")
        return {"full_netlist": "Full circuit netlist", "envelope": "Mechanical & budget envelope"}.get(
            raw, raw.replace("_", " "))

    def gate_label(d: dict) -> str | None:
        gate = d["manifest"].get("gate_id")
        return f"Stage {gate}" if gate else None

    def po_label(d: dict) -> str:
        raw = d["manifest"].get("po_status", "")
        if raw == "ZERO_POS_PLACED":
            return "None placed (locked until stage G4)"
        return raw.replace("_", " ").replace("POS", "POs")

    def trust_label(d: dict) -> str:
        raw = d["manifest"].get("trust_scope", "")
        return TRUST_SCOPE_LABELS.get(raw, raw.replace("_", " "))

    def ks_domains(d: dict) -> list[str]:
        return [DOMAIN_LABELS.get(x, x.removeprefix("dom_").replace("_", " "))
                for x in d["budget"].get("required_kill_switch_domains", [])]

    def controller(d: dict) -> str | None:
        c = d["controller"]
        return c and f"{c['mcu_mpn']}, {len(c['signals'])} signals, {len(c['exti_lines'])} EXTI"

    def battery(d: dict) -> list[str]:
        mah, chg = d["budget"].get("battery_capacity_mah_nominal"), (d["power_safety"] or {}).get("battery_charger", {})
        volts = chg.get("charger_vreg_v")
        return ([f"{mah:,.0f} mAh nominal"] if mah else []) + ([f"Charge limit {volts} V"] if volts else [])

    def size(d: dict) -> list[str]:
        board = (d["mechanics"] or {}).get("board_size_mm", [])
        return [" x ".join(f"{v:g}" for v in board) + " mm board"] * bool(board) + [f"{d['budget']['z_max_mm']:g} mm height limit"]

    def checks(d: dict) -> str | None:
        s = d["denominator"]["summary"]
        return s and f"{s.get('passed_count', 0)} of {s.get('required_count', 0)} passed"

    spec = [
        ("Status", "Design mode", mode_label),
        ("Status", "Current gate", gate_label),
        ("Status", "Purchase orders", po_label),
        ("Status", "Trust scope", trust_label),
        ("Status", "Required checks passed", checks),
        ("Board", "PCB layers", lambda d: d["stackup"] and f"{d['stackup']['layer_count']} ({d['stackup']['stackup_code']})"),
        ("Board", "Size", size),
        ("Board", "Parts", lambda d: len(d["bom"])),
        ("Board", "Nets", lambda d: d["net_count"] or None),
        ("Board", "Schematic pages", lambda d: sum(not s["is_root"] for s in d["schematic"]["sheets"]) or None),
        ("Power", "Power rails", lambda d: len(d["rails"])),
        ("Power", "Battery and charger", battery),
        ("Security", "Trust domains", lambda d: len(d["domains"])),
        ("Security", "Hardware kill switches", lambda d: len(d["kill_switches"])),
        ("Security", "Domains requiring a physical kill switch", ks_domains),
        ("Function", "Controller", controller),
        ("Function", "RF bands", lambda d: [b["name"] for c in d["rf_chains"] for b in c.get("bands", [])]),
        ("Function", "SPICE decks", lambda d: len(d["spice_decks"]) or None),
        ("Cost", "Listed parts total", lambda d: f"${d['bom_total_usd']:,.2f}"),
        ("Cost", "Quantity-100 target / maximum",
         lambda d: f"${d['budget']['bom_qty100_target_usd']:,.0f} / ${d['budget']['bom_qty100_max_usd']:,.0f}"),
    ]
    return [{"section": sec, "label": label, "values": {s: fn(d) or (0 if fn(d) == 0 else None) for s, d in designs.items()}}
            for sec, label, fn in spec]


def designs_payload() -> dict:
    designs = {s: design_payload(s) for s in SLUGS if (DESIGNS / s / "design.toml").is_file()}
    # `KS-LEAKAGE/kill_sw_cam` and `KS-DECL-dom_cam` are instances of one check family.
    families = {s: {re.sub(r"(/.*|(?<=KS-DECL)-dom_.*)$", "", c["id"]) for c in d["denominator"]["checks"]}
                for s, d in designs.items()}
    every = set().union(*families.values())
    summary = [{"slug": s, "design_id": d["manifest"].get("design_id"), "gate": d["manifest"].get("gate_id"),
                "title": d["title"], "summary": d["summary"], "brief": d["brief"],
                "mode": d["manifest"].get("mode"), "po_status": d["manifest"].get("po_status"),
                "trust_scope": d["manifest"].get("trust_scope"),
                "denominator_ok": d["denominator"]["ok"], "denominator_summary": d["denominator"]["summary"],
                "kill_switches": len(d["kill_switches"]), "artifacts_stale": d["artifacts_stale"],
                "layer_count": (d["stackup"] or {}).get("layer_count"),
                "part_count": len(d["bom"]), "net_count": d["net_count"], "rail_count": len(d["rails"]),
                "sheet_count": sum(not x["is_root"] for x in d["schematic"]["sheets"]),
                "bom_total_usd": d["bom_total_usd"], "has_mcad": d["has_mcad"],
                "spice_count": len(d["spice_decks"])} for s, d in designs.items()]
    return {"designs": summary, "matrix": compare_rows(designs),
            "families": [{"id": f, "in": [s for s in designs if f in families[s]]} for f in sorted(every)],
            "track_a": read_toml(DESIGNS / "track-a-som.toml") or None,
            "toolchain": toolchain_summary()}


class Handler(BaseHTTPRequestHandler):
    server_version = "hwc-viewer"
    sys_version = ""
    protocol_version = "HTTP/1.1"
    allowed_hosts: frozenset[str] = frozenset({"127.0.0.1", "localhost", "[::1]"})

    def send(self, body: bytes, mime: str, status: int = 200, extra: dict | None = None) -> None:
        self.send_response(status)
        headers = {"Content-Type": mime, "Content-Length": str(len(body)), "Cache-Control": "no-store",
                   "X-Content-Type-Options": "nosniff", "Content-Security-Policy": CSP, **(extra or {})}
        for key, value in headers.items():
            self.send_header(key, value)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def send_json(self, data: object, status: int = 200) -> None:
        self.send(json.dumps(data, separators=(",", ":")).encode(), "application/json; charset=utf-8", status)

    def handle_request(self, routes: tuple) -> None:
        try:
            # A foreign Host or Origin means that another web page is trying to use this server.
            host = re.sub(r":\d+$", "", self.headers.get("Host", ""))
            origin = self.headers.get("Origin")
            if host not in self.allowed_hosts or (origin and urlsplit(origin).netloc != self.headers.get("Host")):
                raise ViewerError(403, "This server only answers its own page.")
            path = unquote(urlsplit(self.path).path)
            if "\\" in path or "\x00" in path or ".." in path.split("/"):
                raise ViewerError(400, "That path is not allowed.")
            for pattern, action in routes:
                if m := re.fullmatch(pattern, path):
                    return action(self, *m.groups())
            raise ViewerError(404, "There is nothing at this address.")
        except ViewerError as exc:
            self.send_json({"error": str(exc)}, exc.status)
        except (BrokenPipeError, ConnectionResetError):
            self.close_connection = True
        except (KeyError, TypeError, ValueError, OSError) as exc:
            self.log_message("error: %r", exc)
            self.send_json({"error": f"The design could not be read ({exc.__class__.__name__}: {exc})."}, 500)

    def do_GET(self) -> None:
        self.handle_request(GET_ROUTES)

    do_HEAD = do_GET

    def do_POST(self) -> None:
        # No route reads a body, and an unread one would corrupt the next request.
        self.close_connection = self.headers.get("Content-Length", "0") != "0" or "Transfer-Encoding" in self.headers
        self.handle_request(POST_ROUTES)

    def static(self, name: str = "index.html") -> None:
        ext = Path(name).suffix.lower()
        mime = STATIC_TYPES.get(ext)
        if not mime:
            raise ViewerError(404, "There is nothing at this address.")
        self.send(contained(STATIC, name).read_bytes(), mime)

    def schematic(self, slug: str, sheet: str) -> None:
        slug = check_slug(slug)
        if load_manifest(slug).get("mode") != "full_netlist":
            raise ViewerError(404, "This design has no schematic.")
        path = contained(BUILD / slug / "schematic", f"{sheet}.kicad_sch")
        self.send(render_svg(path).encode(), "image/svg+xml")

    def artifact(self, slug: str, rel: str) -> None:
        query = parse_qs(urlsplit(self.path).query, keep_blank_values=True)
        base = DESIGNS if query.get("src") == ["design"] else BUILD
        path = contained(base / check_slug(slug), rel)
        mime = "application/json" if path.suffix == ".json" else "text/plain"
        extra = {"Content-Disposition": f"attachment; filename*=UTF-8''{quote(path.name)}"} if "download" in query else None
        self.send(path.read_bytes(), f"{mime}; charset=utf-8", extra=extra)

    def mcad_asset(self, name: str) -> None:
        if name not in MCAD_ASSETS:
            raise ViewerError(404, "There is nothing at this address.")
        ensure_mcad()
        self.send(contained(MCAD_DIR, name).read_bytes(), MCAD_ASSETS[name])


GET_ROUTES = (
    (r"/", Handler.static),
    (r"/static/((?:(?:assets|fonts)/)?[\w.-]+)", Handler.static),
    (r"/api/designs", lambda h: h.send_json(designs_payload())),
    (r"/api/g0_evidence", lambda h: h.send_json(collect_g0_evidence(SLUGS))),
    (r"/api/design/([\w-]+)", lambda h, s: h.send_json(design_payload(check_slug(s)))),
    (r"/api/design/([\w-]+)/schematic/([\w.-]+)\.svg", Handler.schematic),
    (r"/api/design/([\w-]+)/artifact/(.+)", Handler.artifact),
    (r"/api/mcad/pocket", lambda h: h.send_json(mcad_payload())),
    (r"/api/mcad/pocket/([\w.-]+)", Handler.mcad_asset),
)
POST_ROUTES = ((r"/api/design/([\w-]+)/evaluate", lambda h, s: h.send_json(evaluate(check_slug(s)))),)


def main() -> int:
    parser = argparse.ArgumentParser(description="Browse and evaluate the hardware designs.")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", default=8765, type=int)
    args = parser.parse_args()
    Handler.allowed_hosts |= {args.host}
    try:
        server = ThreadingHTTPServer((args.host, args.port), Handler)
    except OSError as exc:
        print(f"Cannot listen on {args.host}:{args.port}: {exc.strerror}. Try another --port.", file=sys.stderr)
        return 1
    server.daemon_threads = True
    print(f"Design workbench: http://{args.host}:{args.port}", flush=True)
    with server, contextlib.suppress(KeyboardInterrupt):
        server.serve_forever()
    return 0


if __name__ == "__main__":
    sys.exit(main())
