"""Metadata enrichment helpers for the web workbench (Python stdlib only)."""

from __future__ import annotations

import re
import tomllib
from pathlib import Path

from evaluate import CATALOG, ROOT, read_json, read_toml

NATURAL_RE = re.compile(r"(\d+)")
AMP_RE = re.compile(r"(?:^|[\s,/;])(\d+(?:\.\d+)?)A(?:$|[\s,/;])")


def natural_key(text: str) -> list:
    return [int(part) if part.isdigit() else part for part in NATURAL_RE.split(text)]


def _trim_num(val: float, decimals: int) -> str:
    s = f"{val:.{decimals}f}"
    return s.rstrip("0").rstrip(".") if "." in s else s


def _fmt_ohms(r_ohm: float) -> str:
    if r_ohm >= 1_000_000.0:
        return f"{_trim_num(r_ohm / 1_000_000.0, 2)} M\u03a9"
    if r_ohm >= 1_000.0:
        return f"{_trim_num(r_ohm / 1_000.0, 2)} k\u03a9"
    if 0.0 < r_ohm < 1.0:
        return f"{_trim_num(r_ohm * 1_000.0, 1)} m\u03a9"
    return f"{_trim_num(r_ohm, 2)} \u03a9"


def _fmt_cap_uf(c_uf: float) -> str:
    if c_uf >= 1.0:
        return f"{_trim_num(c_uf, 2)} \u00b5F"
    if c_uf >= 0.001:
        return f"{_trim_num(c_uf * 1_000.0, 2)} nF"
    return f"{_trim_num(c_uf * 1_000_000.0, 1)} pF"


def load_parts() -> dict[str, dict]:
    """Catalog part records keyed by MPN."""
    parts: dict[str, dict] = {}
    for path in sorted((CATALOG / "parts").glob("*.json")):
        rec = read_json(path)
        mpn = rec.get("mpn")
        if isinstance(mpn, str) and mpn:
            parts[mpn] = rec
    return parts


def load_check_docs() -> dict:
    """Plain-language titles and descriptions from schemas/check-descriptions.json."""
    doc = read_json(ROOT / "schemas/check-descriptions.json")
    return {"checks": doc.get("checks", {}), "prefixes": doc.get("prefixes", {})}


def describe_check(check_id: str, catalog: dict) -> dict:
    entry = catalog.get("checks", {}).get(check_id)
    if entry:
        return {"area": entry.get("area", ""), "title": entry.get("title", check_id),
                "description": entry.get("description", "")}
    for prefix, pentry in catalog.get("prefixes", {}).items():
        if check_id.startswith(prefix):
            target = check_id.removeprefix(prefix)
            return {"area": pentry.get("area", ""),
                    "title": pentry.get("title", check_id).replace("{target}", target),
                    "description": pentry.get("description", "").replace("{target}", target)}
    return {"area": "", "title": check_id, "description": ""}


def format_model_value(mpn: str, model: dict | None, role: str, part: dict | None, desc: str = "") -> str:
    """Concise human electrical value matching engine/src/emit/values.rs."""
    if not model:
        return mpn
    kind = model.get("kind")
    if kind == "resistor":
        base = _fmt_ohms(float(model.get("r_ohm", 0.0)))
        tol = float(model.get("tol_pct", 0.0))
        return f"{base} {_trim_num(tol, 2)}%" if tol > 0 else base
    if kind == "ntc_thermistor":
        return f"{_fmt_ohms(float(model.get('r25_ohm', 0.0)))} NTC (B={_trim_num(float(model.get('beta_k', 0.0)), 0)}K)"
    if kind == "capacitor":
        out = _fmt_cap_uf(float(model.get("c_uf", 0.0)))
        v = float(model.get("v_rated_v", 0.0))
        if v > 0:
            out += f" {_trim_num(v, 0)} V"
        diel = model.get("dielectric")
        if isinstance(diel, str) and diel:
            out += f" {diel}"
        return out
    if kind == "inductor":
        l_uh = _trim_num(float(model.get("l_uh", 0.0)), 2)
        i_sat = float(model.get("i_sat_a", 0.0))
        return f"{l_uh} \u00b5H {_trim_num(i_sat, 1)} A" if i_sat > 0 else f"{l_uh} \u00b5H"
    if kind == "jumper_link":
        r_ohm = float(model.get("r_ohm", 0.0))
        if "fuse" in role:
            src = (part or {}).get("description") or desc
            m = AMP_RE.search(src)
            if m and 0 < float(m.group(1)) <= 100:
                return f"{m.group(1)} A Fuse"
            return "Fuse"
        if "shunt" in role or "sense" in role:
            return f"{_trim_num(r_ohm * 1000.0, 1)} m\u03a9"
        return "0 \u03a9 link" if r_ohm <= 0.05 else _fmt_ohms(r_ohm)
    if kind == "zener":
        return f"{_trim_num(float(model.get('v_zener_v', 0.0)), 1)} V Zener"
    if kind == "tvs":
        suffix = " bi" if model.get("bidirectional") else ""
        return f"{_trim_num(float(model.get('v_rwm_v', 0.0)), 1)} V TVS{suffix}"
    if kind == "mosfet":
        return f"{mpn} ({str(model.get('polarity', '')).upper()})"
    return mpn


def part_metadata(inst: dict, truth: dict | None, part: dict | None, model: dict | None) -> dict:
    pkg_obj = (part or {}).get("package")
    pkg = (truth or {}).get("package") or (pkg_obj.get("name") if isinstance(pkg_obj, dict) else "") or ""
    assets = (part or {}).get("assets")
    url = assets.get("datasheet_url", "") if isinstance(assets, dict) else ""
    mfr = (truth or {}).get("manufacturer") or (part or {}).get("manufacturer") or ""
    return {
        "value": format_model_value(inst["mpn"], model, inst.get("role", ""), part, inst.get("description", "")),
        "package": pkg,
        "manufacturer": mfr,
        "lifecycle": (part or {}).get("lifecycle") or "",
        "datasheet_url": url,
        "part_description": (part or {}).get("description") or "",
        "block": inst.get("block") or "",
    }


def build_bom_grouped(bom: list[dict]) -> list[dict]:
    groups: dict[tuple[str, bool], dict] = {}
    for item in bom:
        key = (item["mpn"], bool(item.get("dnp", False)))
        g = groups.setdefault(key, {
            "mpn": item["mpn"],
            "dnp": bool(item.get("dnp", False)),
            "value": item.get("value", item["mpn"]),
            "package": item.get("package", ""),
            "manufacturer": item.get("manufacturer", ""),
            "lifecycle": item.get("lifecycle", ""),
            "datasheet_url": item.get("datasheet_url", ""),
            "unit_cost_usd": item.get("unit_cost_usd", 0.0),
            "qty_total": 0,
            "ext_cost_usd": 0.0,
            "refdes_list": [],
            "roles": set(),
            "domains": set(),
            "descriptions": set(),
        })
        g["qty_total"] += int(item.get("qty", 1))
        g["ext_cost_usd"] += float(item.get("ext_cost_usd", 0.0))
        g["refdes_list"].append(item["refdes"])
        if item.get("role"):
            g["roles"].add(item["role"])
        if item.get("domain"):
            g["domains"].add(item["domain"])
        if desc := (item.get("description") or "").strip():
            g["descriptions"].add(desc)
    out = []
    for g in groups.values():
        refs = sorted(g["refdes_list"], key=natural_key)
        out.append({
            **g,
            "ext_cost_usd": round(g["ext_cost_usd"], 4),
            "refdes_list": refs,
            "roles": sorted(g["roles"]),
            "domains": sorted(g["domains"]),
            "description": "; ".join(sorted(g["descriptions"])),
            "descriptions": sorted(g["descriptions"]),
        })
    out.sort(key=lambda r: (r["dnp"], natural_key(r["refdes_list"][0])))
    return out


def toolchain_summary() -> dict:
    """Live toolchain, catalog, and diagnostic-contract counts derived from repository files."""
    cargo = read_toml(ROOT / "engine/Cargo.toml")
    pkg = cargo.get("package", {}) if isinstance(cargo.get("package"), dict) else {}
    deps = cargo.get("dependencies", {}) if isinstance(cargo.get("dependencies"), dict) else {}
    models = read_toml(CATALOG / "models.toml").get("models", {})
    models = models if isinstance(models, dict) else {}
    model_kinds = sorted({m.get("kind") for m in models.values() if isinstance(m, dict) and isinstance(m.get("kind"), str)})
    mcu_profiles = []
    for path in sorted((CATALOG / "mcu").glob("*.toml")):
        try:
            doc = tomllib.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        mpn = doc.get("mpn")
        package = doc.get("package")
        if isinstance(mpn, str) and mpn:
            mcu_profiles.append({"mpn": mpn, "package": package if isinstance(package, str) else ""})
    schema = read_json(ROOT / "schemas/verifier-report.schema.json")
    defs = schema.get("$defs", {}) if isinstance(schema.get("$defs"), dict) else {}
    codes = defs.get("diagnostic_code", {}).get("enum", []) if isinstance(defs.get("diagnostic_code"), dict) else []
    subcodes = defs.get("subcode", {}).get("enum", []) if isinstance(defs.get("subcode"), dict) else []
    return {
        "version": pkg.get("version", "") if isinstance(pkg.get("version"), str) else "",
        "license": pkg.get("license", "") if isinstance(pkg.get("license"), str) else "",
        "dependencies": sorted(k for k in deps if isinstance(k, str)),
        "model_count": len(models),
        "model_kinds": model_kinds,
        "truth_count": len(list((CATALOG / "truths").glob("*.json"))),
        "part_record_count": len(list((CATALOG / "parts").glob("*.json"))),
        "mcu_profiles": mcu_profiles,
        "diagnostic_code_count": len(codes) if isinstance(codes, list) else 0,
        "subcode_count": len(subcodes) if isinstance(subcodes, list) else 0,
    }
