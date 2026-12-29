"""Live checks for the workbench: tool runs, emitted-file integrity, gate rules, and enclosure geometry."""

from __future__ import annotations

import contextlib
import json
import os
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
GATE_RE = re.compile(r"G([0-7])")
SHA256_RE = re.compile(r"[0-9a-f]{64}")
BUNDLE_FILES = ("netlist.net", "rules.kicad_dru", "board_pins.h", "controller.overlay", "platform.repl",
                "bom.csv", "bom_grouped.csv", "bom.json", "denominator-manifest.json", ".sculta-meta.json",
                "DESIGN_SUMMARY.md")
DESIGN_SUFFIXES = {".toml", ".cir", ".sculta", ".md"}
BUILD_LOCK = threading.Lock()
FRESH_CACHE: dict[str, tuple[tuple, tuple[dict[str, bytes] | None, str]]] = {}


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
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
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


def unsafe_paths(base: Path) -> list[str]:
    """Return any symlink at `build/`, any ancestor down to `base`, or anywhere inside `base`."""
    found: list[str] = []
    if base.is_relative_to(ROOT):
        cur = ROOT
        for part in base.relative_to(ROOT).parts:
            cur = cur / part
            if cur.is_symlink():
                return [f"{cur.relative_to(ROOT).as_posix()} is a symlink"]
    elif base.is_symlink():
        return [f"{base} is a symlink"]
    if base.is_dir():
        for dirpath, dirnames, filenames in os.walk(base, followlinks=False):
            for name in sorted([*dirnames, *filenames]):
                p = Path(dirpath) / name
                if p.is_symlink():
                    rel = p.relative_to(ROOT).as_posix() if p.is_relative_to(ROOT) else str(p)
                    found.append(f"{rel} is a symlink")
    return found


def input_entries(slug: str) -> list[tuple[str, int, int, bool]]:
    """Per-file (rel_path, mtime_ns, size, is_symlink) across design, catalog, and compiler."""
    rows: list[tuple[str, int, int, bool]] = []
    for base in (DESIGNS / slug, CATALOG):
        if not base.exists():
            continue
        for dirpath, dirnames, filenames in os.walk(base, followlinks=False):
            dirnames[:] = sorted(d for d in dirnames if d != ".DS_Store")
            for name in sorted(filenames):
                if name == ".DS_Store":
                    continue
                p = Path(dirpath) / name
                st = p.lstat()
                rows.append((p.relative_to(ROOT).as_posix(), st.st_mtime_ns, st.st_size, p.is_symlink()))
    hwc = ROOT / HWC
    if hwc.exists() or hwc.is_symlink():
        st = hwc.lstat()
        rows.append((HWC, st.st_mtime_ns, st.st_size, hwc.is_symlink()))
    return rows


def signature(slug: str) -> tuple:
    """Changes on any added, deleted, resized, symlinked, or rewritten design, catalog, or compiler file."""
    return tuple(input_entries(slug))


def newest_input_mtime(slug: str) -> int:
    return max((row[1] for row in input_entries(slug)), default=0)


def gate_clean(data: object) -> bool:
    """The rule of `is_gate_clean` in engine/src/contract/denominator.rs."""
    if not isinstance(data, dict) or data.get("schema_version") != "0.1.0":
        return False
    owner, sha, gate_id = data.get("owner"), data.get("artifact_sha256"), data.get("gate_id")
    if not isinstance(owner, str) or not owner.strip() or not isinstance(sha, str) or not SHA256_RE.fullmatch(sha):
        return False
    gate = GATE_RE.fullmatch(gate_id) if isinstance(gate_id, str) else None
    sets, summary = data.get("sets"), data.get("summary")
    if not gate or not isinstance(sets, dict) or not isinstance(summary, dict):
        return False
    lists = {k: sets.get(k) for k in ("required", "checked", "passed", "failed", "waived", "unknown")}
    if any(not isinstance(v, list) for v in lists.values()):
        return False
    required, checked, passed, failed, waived_raw, unknown = (
        lists[k] for k in ("required", "checked", "passed", "failed", "waived", "unknown"))
    if not required or not checked or failed or unknown:
        return False
    if any(not isinstance(x, str) or not x.strip() for x in (*required, *checked, *passed)):
        return False
    waived = []
    for w in waived_raw:
        if not isinstance(w, dict):
            return False
        wid, rationale, approver, exp = w.get("id"), w.get("rationale"), w.get("approver"), w.get("expires_gate")
        expiry = GATE_RE.fullmatch(exp) if isinstance(exp, str) else None
        if (not all(isinstance(s, str) and s.strip() for s in (wid, rationale, approver))
                or not expiry or int(expiry[1]) <= int(gate[1])):
            return False
        waived.append(wid)
    covered = sorted([*passed, *waived])
    if len(set(covered)) != len(covered) or covered != sorted(required) or covered != sorted(checked):
        return False
    return all(summary.get(f"{k}_count") == len(lists[k]) for k in lists)


def sculta_meta_valid(data: object) -> bool:
    """Validate `.sculta-meta.json` v1.0 schema: {refdes, bbox_mm, layer} entries only."""
    if not isinstance(data, dict) or data.get("schema_version") != "1.0":
        return False
    keepouts = data.get("keepouts_3d")
    if not isinstance(keepouts, list):
        return False
    for k in keepouts:
        if not isinstance(k, dict) or set(k.keys()) != {"refdes", "bbox_mm", "layer"}:
            return False
        bb = k["bbox_mm"]
        if (not isinstance(k["refdes"], str) or not k["refdes"].strip()
                or not isinstance(k["layer"], str) or not k["layer"].strip()
                or not isinstance(bb, list) or len(bb) != 6
                or any(isinstance(x, bool) or not isinstance(x, (int, float)) for x in bb)):
            return False
    return True


def expected_kicad_sheets(slug: str) -> list[Path]:
    """The root schematic and every child sheet that it links."""
    base = BUILD / slug / "schematic"
    root = base / "root.kicad_sch"
    linked = []
    if root.is_file() and not root.is_symlink():
        with contextlib.suppress(OSError, ValueError):
            linked = [base / s.file for s in read_schematic(root).sheets if s.file]
    return list(dict.fromkeys([root, *linked]))


def expected_kicad_files(slug: str) -> list[Path]:
    """Every KiCad file to audit: the netlist, the root page, each linked child page, and any extra page."""
    base = BUILD / slug / "schematic"
    extras = sorted(p for p in base.glob("*.kicad_sch")) if base.is_dir() else []
    return list(dict.fromkeys([BUILD / slug / "netlist.net", *expected_kicad_sheets(slug), *extras]))


def tracked_spice_decks(slug: str) -> list[Path]:
    """Tracked `.cir` decks under `designs/<slug>/spice/` only."""
    spice_dir = (DESIGNS / slug / "spice").resolve()
    return [p for p in tracked_design_files(slug) if p.parent.resolve() == spice_dir and p.suffix == ".cir"]


def fresh_bundle(slug: str) -> tuple[dict[str, bytes] | None, str]:
    """Emit `slug` into a fresh temporary folder and return `{rel_path: bytes}`, cached by `signature`."""
    key = signature(slug)
    cached = FRESH_CACHE.get(slug)
    if cached and cached[0] == key:
        return cached[1]
    with tempfile.TemporaryDirectory() as tmp:
        result = run([HWC, "emit", f"designs/{slug}", "--out", tmp])
        if result["exit_code"] != 0:
            val: tuple[dict[str, bytes] | None, str] = (None, result["stderr"] or result.get("stdout", "").strip())
        else:
            root = Path(tmp)
            files = {p.relative_to(root).as_posix(): p.read_bytes()
                     for p in sorted(root.rglob("*")) if p.is_file() and not p.is_symlink()}
            val = (files, "")
    FRESH_CACHE[slug] = (key, val)
    return val


def _bundle_filter(slug: str, ref: dict[str, bytes]) -> dict[str, bytes]:
    tracked = {f"spice/{p.name}" for p in tracked_spice_decks(slug)}
    return {rel: data for rel, data in ref.items() if not rel.startswith("spice/") or rel in tracked}


def expected_bundle_files(slug: str) -> list[Path]:
    """Exact compiler output files produced by `engine/src/emit/mod.rs` (`render_bundle`)."""
    if load_manifest(slug).get("mode") != "full_netlist":
        return []
    ref, _ = fresh_bundle(slug)
    if ref is not None:
        return [BUILD / slug / rel for rel in _bundle_filter(slug, ref)]
    out = [BUILD / slug / name for name in BUNDLE_FILES]
    if (DESIGNS / slug / "mechanics.toml").is_file():
        out.append(BUILD / slug / "thermal.sif")
    out.extend(BUILD / slug / "spice" / p.name for p in tracked_spice_decks(slug))
    out.extend(expected_kicad_sheets(slug))
    return list(dict.fromkeys(out))


def tracked_design_files(slug: str, *, strict: bool = False) -> list[Path]:
    """Tracked regular files inside `designs/<slug>`, never untracked or ignored scratch files."""
    base = (DESIGNS / slug).resolve()
    done = subprocess.run(["git", "ls-files", "-z", "--", f"designs/{slug}"],
                          cwd=ROOT, capture_output=True, check=False)
    if done.returncode == 0:
        out = []
        for raw in done.stdout.decode("utf-8", "replace").split("\x00"):
            if not raw:
                continue
            cand = ROOT / raw
            if cand.name == ".DS_Store" or cand.is_symlink() or not cand.is_file():
                continue
            if cand.resolve().is_relative_to(base):
                out.append(cand)
        return sorted(dict.fromkeys(out))
    if strict:
        raise ViewerError(500, f"git ls-files failed for designs/{slug}: {done.stderr.decode('utf-8', 'replace').strip()}")
    return sorted(p for p in base.rglob("*") if p.is_file() and not p.is_symlink() and p.suffix in DESIGN_SUFFIXES)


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


def bundle_problems(slug: str, expected_sha: str | None = None) -> list[str]:
    """Validate symlink safety, byte-for-byte parity with fresh `hwc emit`, manifest integrity, and metadata."""
    if load_manifest(slug).get("mode") != "full_netlist":
        return []
    if bad := unsafe_paths(BUILD / slug):
        return bad
    ref, err = fresh_bundle(slug)
    if ref is None:
        return [*missing_kicad_files(slug), f"fresh hwc emit failed: {err or 'no output'}"]
    wanted = _bundle_filter(slug, ref)
    problems = missing_kicad_files(slug)
    for rel, want in wanted.items():
        path = BUILD / slug / rel
        if path.is_symlink():
            problems.append(f"build/{slug}/{rel} is a symlink")
        elif not path.is_file():
            if f"build/{slug}/{rel} is missing" not in problems:
                problems.append(f"build/{slug}/{rel} is missing")
        elif path.read_bytes() != want:
            problems.append(f"build/{slug}/{rel} differs from fresh hwc emit")
    sch_dir = BUILD / slug / "schematic"
    if sch_dir.is_dir():
        for extra in sorted(sch_dir.glob("*.kicad_sch")):
            rel = extra.relative_to(BUILD / slug).as_posix()
            if rel not in wanted:
                problems.append(f"build/{slug}/{rel} is not in fresh hwc emit")
    try:
        man = json.loads(ref["denominator-manifest.json"].decode("utf-8"))
    except (KeyError, ValueError, UnicodeDecodeError):
        man = {}
    if not gate_clean(man):
        problems.append(f"fresh denominator-manifest.json for {slug} failed gate integrity validation")
    if expected_sha and man.get("artifact_sha256") != expected_sha:
        problems.append(f"build/{slug}/denominator-manifest.json SHA does not match live hwc check")
    try:
        meta = json.loads(ref[".sculta-meta.json"].decode("utf-8"))
    except (KeyError, ValueError, UnicodeDecodeError):
        meta = None
    if not sculta_meta_valid(meta):
        problems.append(f"fresh .sculta-meta.json for {slug} is not valid v1.0 metadata")
    return list(dict.fromkeys(problems))


def is_stale(slug: str) -> bool:
    """True when an emitted file is absent, unsafe, differs from fresh emit, or is older than inputs."""
    if load_manifest(slug).get("mode") != "full_netlist":
        return False
    if bundle_problems(slug):
        return True
    newest = newest_input_mtime(slug)
    return any(not p.is_file() or p.is_symlink() or p.stat().st_mtime_ns < newest for p in expected_bundle_files(slug))


def ensure_emitted(slug: str) -> None:
    if load_manifest(slug).get("mode") != "full_netlist":
        return
    with BUILD_LOCK:
        if unsafe_paths(BUILD / slug) or not is_stale(slug):
            return
        ref, _ = fresh_bundle(slug)
        if ref is None or unsafe_paths(BUILD / slug):
            return
        wanted = _bundle_filter(slug, ref)
        for rel, data in wanted.items():
            target = BUILD / slug / rel
            if target.is_symlink():
                return
            target.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.NamedTemporaryFile(dir=target.parent, prefix=".hwc-", delete=False) as tf:
                tmp_path = Path(tf.name)
                tf.write(data)
            if target.is_symlink():
                tmp_path.unlink(missing_ok=True)
                return
            tmp_path.replace(target)
        sch_dir = BUILD / slug / "schematic"
        if sch_dir.is_dir():
            for extra in sorted(sch_dir.glob("*.kicad_sch")):
                rel = extra.relative_to(BUILD / slug).as_posix()
                if rel not in wanted and not extra.is_symlink() and '(generator "hwc")' in extra.read_text(encoding="utf-8", errors="ignore"):
                    extra.unlink()


def mcad_asset_valid(name: str, data: bytes) -> bool:
    """Confirm a rendered enclosure asset matches its expected container format and is non-empty."""
    if name.endswith(".png"):
        return len(data) > 100 and data.startswith(b"\x89PNG\r\n\x1a\n") and data.endswith(b"IEND\xaeB`\x82")
    if name.endswith(".svg"):
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            return False
        return len(data) > 100 and "<svg" in text and "</svg>" in text
    if name.endswith(".glb"):
        return (len(data) >= 20 and data[:4] == b"glTF"
                and int.from_bytes(data[4:8], "little") == 2
                and int.from_bytes(data[8:12], "little") == len(data))
    return False


def render_mcad_dir(dest: Path) -> dict:
    """Render and validate all enclosure assets plus `critique.json` into `dest`."""
    base = [sculta(), "eval", "--scene", "--strict", "--size", "960"]
    main = run([*base, "--critique", "--json", "--out", f"{dest}/enclosure.glb", "--render", f"{dest}/iso.png",
                "--view", "iso", "--draw", f"{dest}/blueprint.svg", POCKET_SOURCE])
    quad = run([*base, "--render", f"{dest}/quad.png", "--view", "quad", POCKET_SOURCE])
    if main["exit_code"] != 0 or quad["exit_code"] != 0:
        return {"ok": False, "error": main["stderr"] or quad["stderr"] or main["stdout"][:400]}
    critique = dest / "critique.json"
    critique.write_text(main["stdout"], encoding="utf-8")
    if read_json(critique).get("ok") is not True:
        return {"ok": False, "error": "sculta critique.json did not report ok=true"}
    for name in MCAD_ASSETS:
        p = dest / name
        if p.is_symlink() or not p.is_file() or not mcad_asset_valid(name, p.read_bytes()):
            return {"ok": False, "error": f"rendered enclosure asset {name} is missing or invalid"}
    return {"ok": True}


def ensure_mcad() -> dict:
    """Render the enclosure when an output is missing, invalid, or older than its source."""
    names = [*MCAD_ASSETS, "critique.json"]
    with BUILD_LOCK:
        if bad := unsafe_paths(MCAD_DIR):
            return {"ok": False, "error": "; ".join(bad)}
        newest = (ROOT / POCKET_SOURCE).stat().st_mtime_ns
        cached_ok = (
            all((p := MCAD_DIR / n).is_file() and not p.is_symlink() and p.stat().st_mtime_ns >= newest for n in names)
            and read_json(MCAD_DIR / "critique.json").get("ok") is True
            and all(mcad_asset_valid(n, (MCAD_DIR / n).read_bytes()) for n in MCAD_ASSETS)
        )
        if cached_ok:
            return {"ok": True}
        MCAD_DIR.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=MCAD_DIR) as tmp:
            state = render_mcad_dir(Path(tmp))
            if not state["ok"]:
                return state
            if bad := unsafe_paths(MCAD_DIR):
                return {"ok": False, "error": "; ".join(bad)}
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


def mcad_payload(mcad_dir: Path = MCAD_DIR, state: dict | None = None) -> dict:
    state = ensure_mcad() if state is None else state
    data = read_json(mcad_dir / "critique.json")
    mech = read_toml(DESIGNS / POCKET / "mechanics.toml")
    asset_errors = [f"{n} is missing or corrupted" for n in MCAD_ASSETS
                    if not (p := mcad_dir / n).is_file() or p.is_symlink() or not mcad_asset_valid(n, p.read_bytes())]
    keepouts, errors = mech.get("keepouts_3d", []), [*enclosure_errors(data, mech), *asset_errors]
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
            "assets": {n: f"api/mcad/pocket/{n}" for n in MCAD_ASSETS
                       if (p := mcad_dir / n).is_file() and not p.is_symlink()}}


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


def missing_file_step(message: str, name: str = "Emitted bundle") -> dict:
    return {"name": name, "command": "check emitted bundle integrity and freshness", "exit_code": None, "elapsed_ms": 0,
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
            for path in (p for p in expected_kicad_files(slug) if p.is_file() and not p.is_symlink()):
                rel = path.relative_to(ROOT).as_posix()
                jobs.append(pool.submit(step, f"KiCad audit: {path.name}", [HWC, "audit-kicad", rel, "--json"]))
        if slug == POCKET:
            jobs.append(pool.submit(sculta_step))
        steps = [j.result() for j in jobs]
        live = read_json(out)
        if full:
            missing = [missing_file_step(m) for m in bundle_problems(slug, live.get("artifact_sha256"))]
            if not missing and is_stale(slug):
                missing = [missing_file_step(f"build/{slug} contains files older than the design, catalog, or compiler")]
            steps += missing
        steps[0]["command"] = steps[0]["command"].replace(str(out), "<temporary file>")
    return {"slug": slug, "ok": all(s["ok"] for s in steps), "steps": steps, "manifest_summary": live.get("summary", {}),
            "errors": sum(s["errors"] for s in steps), "warnings": sum(s["warnings"] for s in steps),
            "artifacts_stale": full and is_stale(slug),
            "elapsed_ms": round((time.monotonic() - start) * 1e3, 1)}
