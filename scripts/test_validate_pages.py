#!/usr/bin/env python3
"""Unit tests for scripts/validate_pages.py (Python stdlib only)."""

from __future__ import annotations

import json
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(ROOT / "viewer"))
import helpers as viewer_helpers  # noqa: E402
import validate_pages as vp  # noqa: E402

SAMPLE_COMMIT = "a" * 40
OTHER_COMMIT = "b" * 40
FAKE_PNG = b"\x89PNG\r\n\x1a\n" + (b"\x00" * 100) + b"IEND\xaeB`\x82"
FAKE_SVG = ("<svg xmlns='http://www.w3.org/2000/svg'>" + (" " * 90) + "</svg>").encode("utf-8")
FAKE_GLB = b"glTF" + struct.pack("<II", 2, 24) + (b"\x00" * 12)
DESIGN_SPECS = (
    ("openphone-track-b", "full_netlist", 73),
    ("openphone-pocket-evt1", "envelope", 29),
    ("reference-usb-pd-sensor-hub", "full_netlist", 46),
)


def make_complete_site(
    site: Path,
    *,
    commit: str = SAMPLE_COMMIT,
    provenance_verified: bool = True,
    eval_ok: bool = True,
    artifacts_stale: bool = False,
    errors: int = 0,
    mcad_ok: bool = True,
    bad_slug: str | None = None,
) -> Path:
    site.mkdir(parents=True, exist_ok=True)
    (site / vp.MARKER_FILE).write_text("HWC_STATIC_EXPORT_V1\n", encoding="utf-8")
    (site / ".nojekyll").write_text("", encoding="utf-8")
    (site / "index.html").write_text('<!doctype html><html lang="en" data-hwc-mode="static"><body>hwc</body></html>\n', encoding="utf-8")
    (site / "static").mkdir(exist_ok=True)
    (site / "static/styles.css").write_text("body { margin: 0; }\n", encoding="utf-8")
    (site / "static/app.js").write_text("console.log('hwc');\n", encoding="utf-8")
    (site / "static/graphics.js").write_text("/* graphics */\n", encoding="utf-8")
    (site / "static/assets").mkdir(exist_ok=True)
    for asset_name in ("openphone-vision.png", "sensor-hub-vision.png"):
        (site / "static/assets" / asset_name).write_bytes(FAKE_PNG)
    (site / "static/fonts").mkdir(exist_ok=True)
    (site / "static/fonts/OFL.txt").write_text("SIL OPEN FONT LICENSE\n", encoding="utf-8")
    for font_name in (
        "source-sans-3-latin-ext.woff2",
        "source-sans-3-latin.woff2",
        "source-serif-4-italic-latin-ext.woff2",
        "source-serif-4-italic-latin.woff2",
        "source-serif-4-latin-ext.woff2",
        "source-serif-4-latin.woff2",
    ):
        (site / "static/fonts" / font_name).write_bytes(b"wOF2" + (b"\x00" * 16))
    meta = {
        "mode": "static",
        "commit": commit,
        "short_commit": commit[:7],
        "provenance_verified": provenance_verified,
        "repo_url": "https://github.com/agentic-hardware/hwc",
        "org_url": "https://agentic-hardware.github.io/",
        "exported_at_utc": "2026-12-28T00:00:00Z",
    }
    (site / vp.META_FILE).write_text(f"{vp.META_PREFIX}{json.dumps(meta, separators=(',', ':'))};\n", encoding="utf-8")

    designs_list = []
    evals_map = {}
    for idx, (raw_slug, mode, count) in enumerate(DESIGN_SPECS):
        slug = bad_slug if (bad_slug is not None and idx == 0) else raw_slug
        designs_list.append(
            {
                "slug": slug,
                "mode": mode,
                "denominator_ok": True,
                "artifacts_stale": artifacts_stale if idx == 0 else False,
                "denominator_summary": {"passed_count": count, "required_count": count},
            }
        )
        evals_map[slug] = {
            "ok": eval_ok if idx == 0 else True,
            "artifacts_stale": artifacts_stale if idx == 0 else False,
            "errors": errors if idx == 0 else 0,
        }

        if bad_slug is not None and idx == 0:
            continue
        design_dir = site / "files" / slug / "design"
        design_dir.mkdir(parents=True, exist_ok=True)
        src_bytes = b"x = 1\n"
        (design_dir / "design.toml").write_bytes(src_bytes)
        artifacts = []
        sheets = []
        if mode == "full_netlist":
            build_dir = site / "files" / slug / "build"
            build_dir.mkdir(parents=True, exist_ok=True)
            art_bytes = b"{}"
            (build_dir / "_dot_sculta-meta.json").write_bytes(art_bytes)
            artifacts.append({"path": ".sculta-meta.json", "size": len(art_bytes)})
            sch_dir = site / "api/design" / slug / "schematic"
            sch_dir.mkdir(parents=True, exist_ok=True)
            (sch_dir / "root.svg").write_bytes(FAKE_SVG)
            sheets.append({"name": "root"})
        detail = {
            "slug": slug,
            "manifest": {"mode": mode},
            "schematic": {"sheets": sheets},
            "artifacts": artifacts,
            "sources": [{"path": "design.toml", "size": len(src_bytes)}],
        }
        detail_path = site / "api/design" / f"{slug}.json"
        detail_path.parent.mkdir(parents=True, exist_ok=True)
        detail_path.write_text(json.dumps(detail), encoding="utf-8")

    (site / "api/designs.json").write_text(json.dumps({"designs": designs_list}), encoding="utf-8")
    (site / "api/evaluations.json").write_text(json.dumps(evals_map), encoding="utf-8")

    mcad_dir = site / "api/mcad/pocket"
    mcad_dir.mkdir(parents=True, exist_ok=True)
    assets = {
        "iso.png": FAKE_PNG,
        "quad.png": FAKE_PNG,
        "blueprint.svg": FAKE_SVG,
        "enclosure.glb": FAKE_GLB,
    }
    for name, payload in assets.items():
        (mcad_dir / name).write_bytes(payload)
    (site / "api/mcad/pocket.json").write_text(
        json.dumps(
            {
                "ok": mcad_ok,
                "geometry_errors": [],
                "assets": {name: f"api/mcad/pocket/{name}" for name in assets},
            }
        ),
        encoding="utf-8",
    )
    return site


def run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(ROOT / "scripts/validate_pages.py"), *args],
        capture_output=True,
        text=True,
        check=False,
    )


class ValidatePagesTests(unittest.TestCase):
    def test_valid_site_and_safe_stage_out(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_raw:
            base = Path(tmp_raw)
            site = make_complete_site(base / "site")
            stage = base / "stage"
            empty_stage = base / "empty-stage"
            empty_stage.mkdir()
            summary = base / "summary.md"

            res = run_cli(
                "--site", str(site),
                "--expected-commit", SAMPLE_COMMIT,
                "--stage-out", str(stage),
                "--summary-out", str(summary),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("[PASS] pages:", res.stdout)
            self.assertIn("openphone-track-b=73/73", res.stdout)
            self.assertTrue((site / vp.MARKER_FILE).is_file())
            self.assertFalse((stage / vp.MARKER_FILE).exists())
            for rel in vp.STAGE_REQUIRED:
                self.assertTrue((stage / rel).is_file(), f"missing staged {rel}")
            self.assertTrue((stage / "static/graphics.js").is_file())
            self.assertTrue((stage / "static/assets/openphone-vision.png").is_file())
            self.assertTrue((stage / "static/assets/sensor-hub-vision.png").is_file())
            self.assertTrue((stage / "static/fonts/source-serif-4-latin.woff2").is_file())
            self.assertTrue((stage / "static/fonts/OFL.txt").is_file())
            self.assertTrue((stage / "api/mcad/pocket/enclosure.glb").is_file())
            self.assertIn("`openphone-track-b` | 73 / 73", summary.read_text(encoding="utf-8"))

            # Empty existing destination is accepted.
            res_empty = run_cli("--site", str(site), "--stage-out", str(empty_stage))
            self.assertEqual(res_empty.returncode, 0, res_empty.stderr)
            self.assertFalse((empty_stage / vp.MARKER_FILE).exists())

            # Non-empty existing destinations (including repeat stage) are rejected untouched.
            res_repeat = run_cli("--site", str(site), "--stage-out", str(stage))
            self.assertNotEqual(res_repeat.returncode, 0)
            self.assertTrue((stage / "index.html").is_file())

            precious = base / "precious"
            (precious / ".git").mkdir(parents=True)
            (precious / "notes.txt").write_text("do not delete\n", encoding="utf-8")
            res_precious = run_cli("--site", str(site), "--stage-out", str(precious))
            self.assertNotEqual(res_precious.returncode, 0)
            self.assertEqual((precious / "notes.txt").read_text(encoding="utf-8"), "do not delete\n")
            self.assertTrue((precious / ".git").is_dir())

    def test_rejects_incomplete_or_corrupt_exports(self) -> None:
        deletions = (
            "static/app.js",
            "static/graphics.js",
            "static/styles.css",
            "static/assets/openphone-vision.png",
            "static/fonts/source-serif-4-latin.woff2",
            "static/fonts/OFL.txt",
            "api/design/openphone-track-b.json",
            "api/design/openphone-track-b/schematic/root.svg",
            "files/openphone-track-b/build/_dot_sculta-meta.json",
            "files/openphone-track-b/design/design.toml",
            "api/mcad/pocket/enclosure.glb",
        )
        for rel in deletions:
            with self.subTest(deleted=rel), tempfile.TemporaryDirectory() as tmp_raw:
                site = make_complete_site(Path(tmp_raw) / "site")
                (site / rel).unlink()
                res = run_cli("--site", str(site))
                self.assertNotEqual(res.returncode, 0, f"expected failure after deleting {rel}")

        with tempfile.TemporaryDirectory() as tmp_raw:
            base = Path(tmp_raw)
            # Corrupt MCAD asset
            s1 = make_complete_site(base / "s1")
            (s1 / "api/mcad/pocket/enclosure.glb").write_bytes(b"corrupt")
            self.assertNotEqual(run_cli("--site", str(s1)).returncode, 0)

            # Truncated download (size mismatch against declared size)
            s2 = make_complete_site(base / "s2")
            (s2 / "files/openphone-track-b/design/design.toml").write_bytes(b"x")
            self.assertNotEqual(run_cli("--site", str(s2)).returncode, 0)

            # Omitted design from designs.json
            s3 = make_complete_site(base / "s3")
            designs = json.loads((s3 / "api/designs.json").read_text(encoding="utf-8"))
            designs["designs"] = designs["designs"][:2]
            (s3 / "api/designs.json").write_text(json.dumps(designs), encoding="utf-8")
            self.assertNotEqual(run_cli("--site", str(s3)).returncode, 0)

            # Omitted evaluation key from evaluations.json
            s4 = make_complete_site(base / "s4")
            evals = json.loads((s4 / "api/evaluations.json").read_text(encoding="utf-8"))
            evals.pop("reference-usb-pd-sensor-hub")
            (s4 / "api/evaluations.json").write_text(json.dumps(evals), encoding="utf-8")
            self.assertNotEqual(run_cli("--site", str(s4)).returncode, 0)

    def test_rejects_leaks(self) -> None:
        # Construct needles dynamically so check_hygiene.py never flags this test file.
        cases = (
            ("ghp_token", "ghp" + "_" + ("A1b2C3d4E5" * 3)),
            ("ghs_token", "ghs" + "_" + ("Z9y8X7w6V5" * 3)),
            ("ghs_jwt", "ghs" + "_1234567_" + "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiIxIn0.sig"),
            ("aws_asia", "ASIA" + "1234567890ABCDEF"),
            ("rfc1918", ".".join(("192", "168", "1", "25"))),
            ("mac_home", "/" + "Users" + "/alice/project"),
            ("mac_tmp", "/" + "private" + "/var/folders/xx/yy/T/build"),
            ("escaped_home", r"\/" + "Users" + r"\/alice\/project"),
        )
        for name, payload in cases:
            with self.subTest(leak=name), tempfile.TemporaryDirectory() as tmp_raw:
                site = make_complete_site(Path(tmp_raw) / "site")
                (site / "files/openphone-track-b/design/note.txt").write_text(payload + "\n", encoding="utf-8")
                res = run_cli("--site", str(site))
                self.assertNotEqual(res.returncode, 0, f"expected failure for {name}")

    def test_rejects_metadata_security_and_stage_hazards(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_raw:
            base = Path(tmp_raw)

            # Missing --site gives a clear error
            missing = run_cli("--site", str(base / "does-not-exist"))
            self.assertNotEqual(missing.returncode, 0)
            self.assertIn("does not exist", missing.stderr)

            # Missing ownership marker
            s1 = make_complete_site(base / "s1")
            (s1 / vp.MARKER_FILE).unlink()
            self.assertNotEqual(run_cli("--site", str(s1)).returncode, 0)

            # Extra top-level entry
            s2 = make_complete_site(base / "s2")
            (s2 / "extra.txt").write_text("oops\n", encoding="utf-8")
            self.assertNotEqual(run_cli("--site", str(s2)).returncode, 0)

            # Symlink inside site
            s3 = make_complete_site(base / "s3")
            outside = base / "outside.txt"
            outside.write_text("x\n", encoding="utf-8")
            (s3 / "api/link.json").symlink_to(outside)
            self.assertNotEqual(run_cli("--site", str(s3)).returncode, 0)

            # Unverified provenance rejected unless --allow-dirty
            s4 = make_complete_site(base / "s4", provenance_verified=False)
            self.assertNotEqual(run_cli("--site", str(s4)).returncode, 0)
            self.assertEqual(run_cli("--site", str(s4), "--allow-dirty").returncode, 0)

            # Expected commit mismatch
            s5 = make_complete_site(base / "s5", commit=SAMPLE_COMMIT)
            self.assertNotEqual(run_cli("--site", str(s5), "--expected-commit", OTHER_COMMIT).returncode, 0)

            # Workflow-command / newline injection in slug
            s6 = make_complete_site(base / "s6", bad_slug="alpha\n::error::boom")
            self.assertNotEqual(run_cli("--site", str(s6)).returncode, 0)

            # Failed evaluation, stale artifacts, non-zero errors, failed MCAD
            for name, kw in (
                ("eval_fail", {"eval_ok": False}),
                ("stale", {"artifacts_stale": True}),
                ("errs", {"errors": 1}),
                ("mcad_fail", {"mcad_ok": False}),
            ):
                sx = make_complete_site(base / name, **kw)
                self.assertNotEqual(run_cli("--site", str(sx)).returncode, 0, f"expected failure for {name}")

            # Unsafe --stage-out destinations (including compiler output folder)
            good = make_complete_site(base / "good")
            sym_stage = base / "sym-stage"
            sym_stage.symlink_to(base / "real-stage")
            for bad_stage in (
                good,
                good / "sub",
                base,
                sym_stage,
                ROOT / "stage-outside-build",
                ROOT / "build/openphone-track-b",
            ):
                self.assertNotEqual(run_cli("--site", str(good), "--stage-out", str(bad_stage)).returncode, 0)

    def test_rejects_live_controls_in_static_index(self) -> None:
        cases = (
            ("missing_static_mode", '<!doctype html><html lang="en"><body>hwc</body></html>\n'),
            ("run_button_id", '<!doctype html><html lang="en" data-hwc-mode="static"><button id="run">Check</button></html>\n'),
            ("run_live_text", '<!doctype html><html lang="en" data-hwc-mode="static"><button>Run Live hwc Check</button></html>\n'),
        )
        for name, html in cases:
            with self.subTest(case=name), tempfile.TemporaryDirectory() as tmp_raw:
                site = make_complete_site(Path(tmp_raw) / "site")
                (site / "index.html").write_text(html, encoding="utf-8")
                res = run_cli("--site", str(site))
                self.assertNotEqual(res.returncode, 0, f"expected failure for {name}")

    def test_toolchain_summary_is_live_and_leak_free(self) -> None:
        info = viewer_helpers.toolchain_summary()
        self.assertTrue(info["version"])
        self.assertGreater(info["model_count"], 0)
        self.assertGreater(info["truth_count"], 0)
        self.assertGreater(info["part_record_count"], 0)
        self.assertTrue(info["mcu_profiles"])
        self.assertEqual(info["diagnostic_code_count"], 25)
        self.assertEqual(info["subcode_count"], 52)
        blob = json.dumps(info)
        for needle in ("/" + "Users" + "/", "/" + "home" + "/", str(Path.home())):
            if len(needle) > 1:
                self.assertNotIn(needle, blob)


if __name__ == "__main__":
    unittest.main()
