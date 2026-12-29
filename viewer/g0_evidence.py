"""Collects live G0 verification evidence (mutation, SPICE, firmware, A/B software tests)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from evaluate import DESIGNS, HWC, ROOT, run

NGSPICE_STORE = Path("/nix/store")


def find_ngspice() -> str | None:
    env_bin = os.environ.get("NGSPICE_BIN")
    if env_bin and os.access(env_bin, os.X_OK):
        return env_bin
    on_path = shutil.which("ngspice")
    if on_path:
        return on_path
    if NGSPICE_STORE.is_dir():
        for cand in sorted(NGSPICE_STORE.glob("*-ngspice-*/bin/ngspice")):
            if os.access(cand, os.X_OK):
                return str(cand)
    return None


def _run_mutate() -> dict:
    r = run([HWC, "mutate", "designs/openphone-track-b", "--peer-design", "designs/reference-usb-pd-sensor-hub", "--json"])
    payload = {}
    try:
        payload = json.loads(r["stdout"])
    except (ValueError, TypeError):
        pass
    ok = r["exit_code"] == 0 and payload.get("ok") is True
    return {
        "available": r["exit_code"] is not None,
        "ok": ok,
        "elapsed_ms": r["elapsed_ms"],
        "mutations_caught": payload.get("mutations_caught", 0),
        "mutations_applicable": payload.get("mutations_applicable", 0),
        "invariances_passed": payload.get("invariances_passed", 0),
        "invariances_total": payload.get("invariances_total", 0),
        "error": None if ok else (r["stderr"] or "hwc mutate failed"),
    }


def _spice_error(slug: str, r: dict, payload: dict) -> str:
    details: list[str] = []
    decks = payload.get("decks")
    if isinstance(decks, list):
        for deck in decks:
            if not isinstance(deck, dict):
                continue
            name = deck.get("deck", "?")
            probs = deck.get("problems")
            if isinstance(probs, list) and probs:
                details.append(f"{name}: {'; '.join(str(p) for p in probs)}")
            elif deck.get("passed") is not True or (
                isinstance(deck.get("control"), dict) and deck["control"].get("caught") is not True
            ):
                details.append(f"{name}: failed")
    if details:
        return f"{slug}: {'; '.join(details)}"
    return r["stderr"] or f"hwc spice failed for {slug} (exit_code={r['exit_code']})"


def _run_spice(slugs: tuple[str, ...]) -> dict:
    ngspice = find_ngspice()
    if not ngspice:
        return {"available": False, "ok": None, "reason": "ngspice binary not available in this environment", "designs": {}}
    by_design: dict[str, dict] = {}
    all_ok = True
    for slug in slugs:
        spice_dir = DESIGNS / slug / "spice"
        if not spice_dir.is_dir() or not list(spice_dir.glob("*.cir")):
            continue
        r = run([HWC, "spice", f"designs/{slug}", "--verify-controls", "--json"], timeout=600.0)
        payload = {}
        try:
            payload = json.loads(r["stdout"])
        except (ValueError, TypeError):
            pass
        ok = r["exit_code"] == 0 and payload.get("ok") is True
        all_ok = all_ok and ok
        by_design[slug] = {
            "ok": ok,
            "elapsed_ms": r["elapsed_ms"],
            "decks_total": payload.get("decks_total", 0),
            "decks_passed": payload.get("decks_passed", 0),
            "controls_total": payload.get("controls_total", 0),
            "controls_caught": payload.get("controls_caught", 0),
            "decks": payload.get("decks", []),
            "error": None if ok else _spice_error(slug, r, payload),
        }
    return {"available": True, "ok": all_ok, "designs": by_design}


def _run_sw_test() -> dict:
    r = run(["python3", "-m", "unittest", "software/ab/test_ab.py"])
    ok = r["exit_code"] == 0
    return {"available": r["exit_code"] is not None, "ok": ok, "elapsed_ms": r["elapsed_ms"],
            "error": None if ok else (r["stderr"] or r["stdout"])}


def _clean_text(text: str) -> str:
    return text.replace(f"{ROOT}/", "").replace(str(Path.home()), "~").strip()


def _run_ec_test() -> dict:
    cc = "/usr/bin/cc" if os.access("/usr/bin/cc", os.X_OK) else shutil.which("cc")
    if not cc:
        return {"available": False, "ok": None, "reason": "C compiler not found", "suites": []}
    ec_dir = ROOT / "firmware/openphone-ec"
    hub_dir = ROOT / "firmware/sensor-hub-mcu"
    ec_srcs = [
        str(ec_dir / "src/ec_sha256.c"), str(ec_dir / "src/ec_i2c_timing.c"),
        str(ec_dir / "src/ec_protocol.c"), str(ec_dir / "src/ec_safety.c"),
        str(ec_dir / "src/ec_boot.c"), str(ec_dir / "tests/test_ec.c"),
    ]
    flags = ["-std=c11", "-Wall", "-Wextra", "-Werror", "-fsanitize=address,undefined"]
    suites = []
    all_ok = True
    with tempfile.TemporaryDirectory(prefix="hwc-ectest-") as tmp:
        jobs = [
            ("test_ec_mock", [cc, *flags, "-DCONFIG_OPENPHONE_EC_BRINGUP_MOCK_ROT", f"-I{ec_dir / 'include'}", *ec_srcs]),
            ("test_ec_prod", [cc, *flags, f"-I{ec_dir / 'include'}", *ec_srcs]),
            ("test_hub_pins", [cc, *flags, f"-I{hub_dir / 'include'}", str(hub_dir / "tests/test_hub_pins.c")]),
        ]
        for name, cmd in jobs:
            binary = str(Path(tmp) / name)
            comp = subprocess.run([*cmd, "-o", binary], cwd=ROOT, capture_output=True, text=True, check=False)
            if comp.returncode != 0:
                all_ok = False
                suites.append({"name": name, "ok": False, "output": _clean_text(comp.stderr)})
                continue
            exec_res = subprocess.run([binary], cwd=ROOT, capture_output=True, text=True, check=False)
            ok = exec_res.returncode == 0
            all_ok = all_ok and ok
            suites.append({"name": name, "ok": ok, "output": _clean_text(exec_res.stdout or exec_res.stderr)})
    return {"available": True, "ok": all_ok, "suites": suites}


def collect_g0_evidence(slugs: tuple[str, ...]) -> dict:
    """Gather structured G0 evidence without failing when optional tools (ngspice) are absent."""
    return {
        "mutate": _run_mutate(),
        "spice": _run_spice(slugs),
        "ec_test": _run_ec_test(),
        "sw_test": _run_sw_test(),
    }
