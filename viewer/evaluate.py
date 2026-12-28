"""Live checks for the workbench: tool runs, emitted-file integrity, gate rules, and enclosure geometry."""

from __future__ import annotations

import contextlib
import json
import re
import shutil
import subprocess
import tempfile
import threading
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from kicad_svg import read_schematic

ROOT = Path(__file__).resolve().parent.parent
BUILD, DESIGNS, CATALOG = ROOT / "build", ROOT / "designs", ROOT / "catalog"
HWC = "./engine/target/debug/hwc"
POCKET = "openphone-pocket-evt1"
POCKET_SOURCE = f"designs/{POCKET}/enclosure.sculta"
MCAD_DIR = BUILD / "pocket-mcad"
MCAD_ASSETS = {"iso.png": "image/png", "quad.png": "image/png", "blueprint.svg": "image/svg+xml",
               "enclosure.glb": "model/gltf-binary"}
# The same limits and part map as `make cad`.
CLEARANCE_MIN_MM, CLEARANCE_MIN_COUNT, FIT_TOL_MM = 0.15, 9, 0.05
KEEPOUT_PARTS = {"U1": "ap_pmic_shield_can", "U2": "rot_ec_block", "U4": "baseband_lga_5g", "CAM1": "rear_camera_module"}
CLEARANCE_RE = re.compile(r"query:\s*clearance\(([^,()]+),\s*([^()]+)\):\s*(\S+)\s+min_dist=([0-9.-]+)")
BUILD_LOCK = threading.Lock()


class ViewerError(Exception):
    def __init__(self, status: int, message: str) -> None:
        super().__init__(message)
        self.status = status


def run(cmd: list[str], timeout: float = 120.0) -> dict:
    """Run a tool from the repository root. A missing tool is a result, not a crash."""
    start = time.monotonic()
    try:
        done = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=timeout, check=False)
        code, out, err = done.returncode, done.stdout, done.stderr
    except (OSError, subprocess.TimeoutExpired) as exc:
        code, out, err = None, "", f"{Path(cmd[0]).name} did not run: {exc.__class__.__name__}"
    out, err = (t.replace(f"{ROOT}/", "").replace(str(Path.home()), "~") for t in (out, err))
    return {"command": " ".join(cmd), "exit_code": code, "elapsed_ms": round((time.monotonic() - start) * 1e3, 1),
            "stdout": out, "stderr": err.strip()}


def sculta() -> str:
    return shutil.which("sculta") or str(Path.home() / ".local/bin/sculta")


def read_toml(path: Path) -> dict:
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return {}
    except (OSError, ValueError) as exc:
        raise ViewerError(500, f"{path.relative_to(ROOT)} could not be read: {exc}") from exc


def read_json(path: Path) -> dict:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def contained(base: Path, rel: str) -> Path:
    """Resolve `rel` inside `base`, following links, or refuse."""
    base = base.resolve()
    target = (base / rel).resolve()
    if not target.is_relative_to(base) or target == base:
        raise ViewerError(403, "That path is outside the design folder.")
    if not target.is_file():
        raise ViewerError(404, "That file does not exist.")
    return target


def signature(slug: str) -> tuple:
    """Changes with any design file, catalog file, or the compiler. A folder's own time shows a deleted file."""
    files = [p for base in (DESIGNS / slug, CATALOG) for p in (base, *base.rglob("*")) if p.name != ".DS_Store"]
    files += [p for p in [ROOT / HWC] if p.is_file()]
    return len(files), max((p.stat().st_mtime_ns for p in files), default=0)


def expected_kicad_files(slug: str) -> list[Path]:
    """Every KiCad file that must exist: the netlist, the root page, each page the root links, and any extra page."""
    base = BUILD / slug / "schematic"
    root = base / "root.kicad_sch"
    linked = []
    if root.is_file():
        with contextlib.suppress(OSError, ValueError):  # `missing_kicad_files` reports an unreadable root page.
            linked = [base / s.file for s in read_schematic(root).sheets if s.file]
    return list(dict.fromkeys([BUILD / slug / "netlist.net", root, *linked, *sorted(base.glob("*.kicad_sch"))]))


def missing_kicad_files(slug: str) -> list[str]:
    """One message per expected file that is absent, or for a root page that cannot name its child pages."""
    problems = [f"{p.relative_to(BUILD.parent).as_posix()} is missing" for p in expected_kicad_files(slug) if not p.is_file()]
    root = BUILD / slug / "schematic" / "root.kicad_sch"
    if root.is_file():
        try:
            if not read_schematic(root).sheets:
                problems.append("root.kicad_sch links no child sheets, so the set of missing sheets is unknown")
        except (OSError, ValueError) as exc:
            problems.append(f"root.kicad_sch could not be read, so the set of missing sheets is unknown: {exc}")
    return problems


def is_stale(slug: str) -> bool:
    """True when an emitted file is absent, or older than the design, the catalog, or the compiler."""
    files, newest = [BUILD / slug / "denominator-manifest.json"], signature(slug)[1]
    if load_manifest(slug).get("mode") == "full_netlist":
        if missing_kicad_files(slug):
            return True
        files += expected_kicad_files(slug)
    return any(not p.is_file() or p.stat().st_mtime_ns < newest for p in files)


def ensure_emitted(slug: str) -> None:
    with BUILD_LOCK:
        if missing_kicad_files(slug):
            run([HWC, "emit", f"designs/{slug}", "--out", f"build/{slug}"])


def ensure_mcad() -> dict:
    """Render the enclosure when an output is missing or older than its source."""
    names = [*MCAD_ASSETS, "critique.json"]
    with BUILD_LOCK:
        newest = (ROOT / POCKET_SOURCE).stat().st_mtime_ns
        if all((p := MCAD_DIR / n).is_file() and p.stat().st_mtime_ns >= newest for n in names):
            return {"ok": True}
        MCAD_DIR.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=MCAD_DIR) as tmp:
            base = [sculta(), "eval", "--scene", "--strict", "--size", "960"]
            main = run([*base, "--critique", "--json", "--out", f"{tmp}/enclosure.glb", "--render", f"{tmp}/iso.png",
                        "--view", "iso", "--draw", f"{tmp}/blueprint.svg", POCKET_SOURCE])
            quad = run([*base, "--render", f"{tmp}/quad.png", "--view", "quad", POCKET_SOURCE])
            if main["exit_code"] != 0 or quad["exit_code"] != 0:
                return {"ok": False, "error": main["stderr"] or quad["stderr"] or main["stdout"][:400]}
            (Path(tmp) / "critique.json").write_text(main["stdout"], encoding="utf-8")
            for name in names:
                (Path(tmp) / name).replace(MCAD_DIR / name)
    return {"ok": True}


def load_manifest(slug: str) -> dict:
    """`design.toml` merged with its includes, in the order that the compiler uses."""
    base = DESIGNS / slug
    manifest = read_toml(base / "design.toml")
    for rel in sorted(manifest.get("includes", [])):
        for key, value in read_toml(contained(base, rel)).items():
            if isinstance(value, list):
                manifest.setdefault(key, []).extend(value)
            else:
                manifest.setdefault(key, value)
    return manifest


def mcad_payload() -> dict:
    state = ensure_mcad()
    data = read_json(MCAD_DIR / "critique.json")
    mech = read_toml(DESIGNS / POCKET / "mechanics.toml")
    keepouts, errors = mech.get("keepouts_3d", []), enclosure_errors(data, mech)
    parts = [{"name": name} | {k: p.get(k) for k in ("bbox_min", "bbox_max", "size", "volume", "tris", "watertight",
                                                    "non_manifold_edges", "components")}
             for name, p in data.get("parts", {}).items()]
    for ko in keepouts:
        ko["part"] = keepout_part(ko, data.get("parts", {}))
    clearances = [{"a": a, "b": b, "status": st, "min_mm": float(d), "ok": st == "CLEAR" and float(d) >= CLEARANCE_MIN_MM}
                  for a, b, st, d in CLEARANCE_RE.findall(data.get("text", ""))]
    lint = data.get("lint", {})
    return {"ok": state["ok"] and data.get("ok") is True and not errors, "error": state.get("error"),
            "geometry_errors": errors, "source": POCKET_SOURCE,
            "boolean_approximate": data.get("boolean_approximate"), "parts": parts, "clearances": clearances,
            "clearance_min_mm": CLEARANCE_MIN_MM, "keepouts": keepouts, "lint_findings": lint.get("findings", []),
            "assets": {n: f"/api/mcad/pocket/{n}" for n in MCAD_ASSETS if (MCAD_DIR / n).is_file()}}


def step(name: str, cmd: list[str]) -> dict:
    """One evaluation step, with the tool's own JSON report when it printed one."""
    r, report = run(cmd), None
    with contextlib.suppress(ValueError):
        report = json.loads(r.pop("stdout"))
    report = report if isinstance(report, dict) else {}
    summary, ok = report.get("summary", {}), r["exit_code"] == 0 and report.get("ok") is True
    # A failed step always counts at least one error, even when the tool printed no report.
    return r | {"name": name, "ok": ok, "report": report, "errors": max(summary.get("errors", 0), int(not ok)),
                "warnings": summary.get("warnings", 0)}


def missing_file_step(message: str) -> dict:
    return {"name": "KiCad file set", "command": "check that every schematic file exists", "exit_code": None, "elapsed_ms": 0,
            "stderr": "", "ok": False, "errors": 1, "warnings": 0,
            "report": {"errors": [{"code": "ASSET_INTEGRITY", "message": message}]}}


def keepout_part(ko: dict, parts: dict[str, dict]) -> str | None:
    """The modelled part that fills a keepout: the mapped part, a part named after it, or an exact fit."""
    name = KEEPOUT_PARTS.get(ko["refdes"], ko["refdes"])
    names = [name] if ko["refdes"] in KEEPOUT_PARTS or name in parts else list(parts)
    want = ko["bbox_mm"]
    for n in names:
        have = [*parts.get(n, {}).get("bbox_min", []), *parts.get(n, {}).get("bbox_max", [])]
        if len(have) == len(want) == 6 and all(abs(a - b) <= FIT_TOL_MM for a, b in zip(have, want)):
            return n
    return None


def enclosure_errors(data: dict, mech: dict) -> list[str]:
    """Everything that `make cad` rejects, as one message for each problem."""
    parts, gaps = data.get("parts", {}), CLEARANCE_RE.findall(data.get("text", ""))
    errors = [] if parts else ["sculta returned no parts"]
    errors += [f"{n} is not a closed solid with valid edges" for n, p in parts.items()
               if p.get("watertight") is not True or p.get("non_manifold_edges") != 0]
    if data.get("boolean_approximate") is not False:
        errors.append("sculta did not confirm exact boolean geometry")
    if len(gaps) < CLEARANCE_MIN_COUNT:
        errors.append(f"expected >= {CLEARANCE_MIN_COUNT} clearance checks, got {len(gaps)}")
    errors += [f"clearance from {a} to {b} is {st} at {d} mm, below {CLEARANCE_MIN_MM} mm or not clear"
               for a, b, st, d in gaps if st != "CLEAR" or float(d) < CLEARANCE_MIN_MM]
    keepouts = mech.get("keepouts_3d", [])
    errors += [f"keepout {k['refdes']} does not match its modelled part within {FIT_TOL_MM} mm"
               for k in keepouts if not keepout_part(k, parts)]
    errors += [f"keepout {ref} is missing from mechanics.toml" for ref in KEEPOUT_PARTS
               if ref not in {k["refdes"] for k in keepouts}]
    cell, nominal = parts.get("battery_pack"), mech.get("battery_cavity", {}).get("cell_nominal_z_mm")
    if not cell or nominal is None:
        errors.append("the battery thickness cannot be checked: battery_pack or cell_nominal_z_mm is missing")
    elif abs((z := cell["bbox_max"][2] - cell["bbox_min"][2]) - nominal) > FIT_TOL_MM:
        errors.append(f"battery_pack is {z:.3f} mm thick, but the design states {nominal} mm")
    return errors


def sculta_step() -> dict:
    s = step("Enclosure geometry", [sculta(), "eval", "--scene", "--strict", "--critique", "--json", POCKET_SOURCE])
    s["command"] = s["command"].replace(sculta(), "sculta")
    data = s.pop("report")
    parts, lint = data.get("parts", {}), data.get("lint", {}).get("findings", [])
    errors = []
    if not s["ok"]:
        reason = ("did not run or timed out" if s["exit_code"] is None else f"exited with code {s['exit_code']}"
                  if s["exit_code"] else "reported a failure" if data else "printed no readable JSON report")
        errors.append({"code": "TOOL", "message": f"sculta {reason}"})
    if data:
        mech = read_toml(DESIGNS / POCKET / "mechanics.toml")
        errors += [{"code": "GEOMETRY", "message": m} for m in enclosure_errors(data, mech)]
    solid = sum(p.get("watertight") is True for p in parts.values())
    return s | {"ok": not errors, "errors": len(errors), "warnings": len(lint), "report": {
        "metrics": {"parts": len(parts), "watertight": solid, "clearances": len(CLEARANCE_RE.findall(data.get("text", "")))},
        "errors": errors, "warnings": lint}}


def evaluate(slug: str) -> dict:
    """Run the live checks side by side. Each one is a short, read-only process."""
    start = time.monotonic()
    manifest = load_manifest(slug)
    full, missing = manifest.get("mode") == "full_netlist", []
    if full:
        ensure_emitted(slug)
    with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(max_workers=4) as pool:
        out = Path(tmp) / "denominator-manifest.json"
        jobs = [pool.submit(step, "Design check", [HWC, "check", f"designs/{slug}", "--json", "--manifest-out", str(out)])]
        if manifest.get("controller_config"):
            jobs.append(pool.submit(step, "Pin assignment", [HWC, "solve-pinmux", f"designs/{slug}", "--json"]))
        if full:
            missing = [missing_file_step(m) for m in missing_kicad_files(slug)]
            for path in (p for p in expected_kicad_files(slug) if p.is_file()):
                rel = path.relative_to(ROOT).as_posix()
                jobs.append(pool.submit(step, f"KiCad audit: {path.name}", [HWC, "audit-kicad", rel, "--json"]))
        if slug == POCKET:
            jobs.append(pool.submit(sculta_step))
        steps = [j.result() for j in jobs] + missing
        live = read_json(out)
        steps[0]["command"] = steps[0]["command"].replace(str(out), "<temporary file>")
    return {"slug": slug, "ok": all(s["ok"] for s in steps), "steps": steps, "manifest_summary": live.get("summary", {}),
            "errors": sum(s["errors"] for s in steps), "warnings": sum(s["warnings"] for s in steps),
            "artifacts_stale": full and is_stale(slug),
            "elapsed_ms": round((time.monotonic() - start) * 1e3, 1)}
