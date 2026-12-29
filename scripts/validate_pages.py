#!/usr/bin/env python3
"""Validate an exported static workbench directory and optionally stage it for Pages.

Python standard library only. Never modifies the source `--site` directory.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "viewer"))
sys.path.insert(0, str(ROOT / "scripts"))
from check_hygiene import scan_file_leaks  # noqa: E402
from evaluate import MCAD_ASSETS, MCAD_DIR, mcad_asset_valid  # noqa: E402
from export_static import (  # noqa: E402
    BUILD,
    MARKER_FILE,
    META_FILE,
    META_PREFIX,
    ExportError,
    assert_owned_export,
    exported_rel_path,
)
from server import SLUGS  # noqa: E402

COMMIT_RE = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
SLUG_RE = re.compile(r"[a-z0-9][a-z0-9-]*")
SHEET_NAME_RE = re.compile(r"[A-Za-z0-9_.-]+")
REQUIRED_FILES = (
    ".nojekyll",
    "index.html",
    "static/styles.css",
    "static/graphics.js",
    "static/app.js",
    "static/assets/openphone-vision.png",
    "static/assets/sensor-hub-vision.png",
    "static/fonts/source-sans-3-latin-ext.woff2",
    "static/fonts/source-sans-3-latin.woff2",
    "static/fonts/source-serif-4-italic-latin-ext.woff2",
    "static/fonts/source-serif-4-italic-latin.woff2",
    "static/fonts/source-serif-4-latin-ext.woff2",
    "static/fonts/source-serif-4-latin.woff2",
    "static/fonts/OFL.txt",
    META_FILE,
    "api/designs.json",
    "api/evaluations.json",
    "api/mcad/pocket.json",
)
STAGE_REQUIRED = (
    ".nojekyll",
    "index.html",
    "static/styles.css",
    "static/graphics.js",
    "static/app.js",
    "static/assets/openphone-vision.png",
    "static/assets/sensor-hub-vision.png",
    "static/fonts/source-sans-3-latin-ext.woff2",
    "static/fonts/source-sans-3-latin.woff2",
    "static/fonts/source-serif-4-italic-latin-ext.woff2",
    "static/fonts/source-serif-4-italic-latin.woff2",
    "static/fonts/source-serif-4-latin-ext.woff2",
    "static/fonts/source-serif-4-latin.woff2",
    "static/fonts/OFL.txt",
    META_FILE,
)


class ValidationError(Exception):
    """A reason not to deploy the static site."""


def _extra_leak_patterns() -> tuple[tuple[re.Pattern[str], str], ...]:
    home = str(Path.home())
    raw = [
        ("/Users/", "macOS home path"),
        ("/home/", "Linux home path"),
        ("/private/var/folders/", "macOS temporary path"),
        ("/var/folders/", "macOS temporary path"),
        (r"\/Users\/", "JSON-escaped macOS home path"),
        (r"\/home\/", "JSON-escaped Linux home path"),
        (r"\/private\/var\/folders\/", "JSON-escaped macOS temporary path"),
        (r"\/var\/folders\/", "JSON-escaped macOS temporary path"),
    ]
    if len(home) > 1:
        raw.append((home, "current home path"))
        raw.append((home.replace("/", r"\/"), "JSON-escaped current home path"))
    return tuple((re.compile(re.escape(needle)), label) for needle, label in raw)


def _read_json(path: Path, label: str) -> dict:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise ValidationError(f"{label} could not be parsed as JSON: {exc}") from exc
    if not isinstance(data, dict):
        raise ValidationError(f"{label} must contain a JSON object")
    return data


def _require_regular(site: Path, rel: str, *, allow_empty: bool = False) -> Path:
    base = site.resolve()
    raw = site / rel
    if raw.is_symlink() or not raw.is_file():
        raise ValidationError(f"required file missing or not a regular file: {rel}")
    resolved = raw.resolve()
    if not resolved.is_relative_to(base) or resolved == base:
        raise ValidationError(f"required file escapes site directory: {rel}")
    if not allow_empty and resolved.stat().st_size == 0:
        raise ValidationError(f"required file is empty: {rel}")
    return resolved


def _is_nonneg_int(value: object) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _assert_no_symlinks(site: Path) -> list[tuple[Path, str]]:
    files: list[tuple[Path, str]] = []
    for dirpath, dirnames, filenames in os.walk(site, followlinks=False):
        dp = Path(dirpath)
        for name in sorted(dirnames):
            cand = dp / name
            if cand.is_symlink():
                raise ValidationError(f"site contains symlink directory: {cand.relative_to(site).as_posix()}")
        for name in sorted(filenames):
            cand = dp / name
            if cand.is_symlink():
                raise ValidationError(f"site contains symlink file: {cand.relative_to(site).as_posix()}")
            if cand.is_file():
                files.append((cand, cand.relative_to(site).as_posix()))
    return files


def _scan_all_leaks(files: list[tuple[Path, str]]) -> None:
    errors: list[str] = []
    extra = _extra_leak_patterns()
    for path, rel in files:
        scan_file_leaks(path, rel, errors, extra_patterns=extra)
    if errors:
        raise ValidationError("; ".join(errors[:10]))


def _parse_static_meta(text: str) -> dict:
    stripped = text.strip()
    if not stripped.startswith(META_PREFIX) or not stripped.endswith(";"):
        raise ValidationError(f"{META_FILE} does not have the expected `{META_PREFIX}...;` envelope")
    try:
        data = json.loads(stripped[len(META_PREFIX) : -1].strip())
    except ValueError as exc:
        raise ValidationError(f"{META_FILE} contains invalid JSON: {exc}") from exc
    if not isinstance(data, dict):
        raise ValidationError(f"{META_FILE} must contain a JSON object")
    return data


def _validate_design_files(site: Path, slug: str, mode: object) -> None:
    detail_rel = f"api/design/{slug}.json"
    detail = _read_json(_require_regular(site, detail_rel), detail_rel)
    if detail.get("slug") != slug:
        raise ValidationError(f"{detail_rel}: slug does not match {slug!r}")
    manifest_mode = detail.get("manifest", {}).get("mode") if isinstance(detail.get("manifest"), dict) else mode
    if manifest_mode not in ("full_netlist", "envelope"):
        raise ValidationError(f"{detail_rel}: unexpected design mode {manifest_mode!r}")

    schematic = detail.get("schematic")
    if not isinstance(schematic, dict) or not isinstance(schematic.get("sheets"), list):
        raise ValidationError(f"{detail_rel}: missing schematic.sheets list")
    sheets = schematic["sheets"]
    if manifest_mode == "full_netlist" and not sheets:
        raise ValidationError(f"{detail_rel}: full_netlist design has no schematic sheets")
    if manifest_mode == "envelope" and sheets:
        raise ValidationError(f"{detail_rel}: envelope design must not publish schematic sheets")
    for sheet in sheets:
        name = sheet.get("name") if isinstance(sheet, dict) else None
        if not isinstance(name, str) or not SHEET_NAME_RE.fullmatch(name) or name in (".", ".."):
            raise ValidationError(f"{detail_rel}: invalid schematic sheet name {name!r}")
        svg_path = _require_regular(site, f"api/design/{slug}/schematic/{name}.svg")
        if "<svg" not in svg_path.read_text(encoding="utf-8", errors="ignore"):
            raise ValidationError(f"schematic SVG for {slug}/{name} does not contain <svg>")

    for kind, key, required in (("build", "artifacts", manifest_mode == "full_netlist"), ("design", "sources", True)):
        items = detail.get(key)
        if not isinstance(items, list) or (required and not items):
            raise ValidationError(f"{detail_rel}: missing or empty {key} list")
        for item in items:
            raw_path = item.get("path") if isinstance(item, dict) else None
            size = item.get("size") if isinstance(item, dict) else None
            if not isinstance(raw_path, str):
                raise ValidationError(f"{detail_rel}: invalid entry in {key}")
            if not _is_nonneg_int(size):
                raise ValidationError(f"{detail_rel}: invalid declared size for {key} entry {raw_path!r}")
            try:
                mapped = exported_rel_path(raw_path)
            except ExportError as exc:
                raise ValidationError(str(exc)) from exc
            resolved = _require_regular(site, f"files/{slug}/{kind}/{mapped}", allow_empty=(size == 0))
            actual_size = resolved.stat().st_size
            if actual_size != size:
                raise ValidationError(
                    f"{detail_rel}: size mismatch for files/{slug}/{kind}/{mapped} "
                    f"(expected {size}, got {actual_size})"
                )


def _validate_mcad(site: Path) -> None:
    mcad = _read_json(_require_regular(site, "api/mcad/pocket.json"), "api/mcad/pocket.json")
    if mcad.get("ok") is not True:
        raise ValidationError("api/mcad/pocket.json ok is not true")
    if mcad.get("geometry_errors") != []:
        raise ValidationError(f"api/mcad/pocket.json reports geometry errors: {mcad.get('geometry_errors')!r}")
    assets = mcad.get("assets")
    if not isinstance(assets, dict) or set(MCAD_ASSETS).difference(assets.keys()):
        raise ValidationError("api/mcad/pocket.json is missing required MCAD asset references")
    for name in sorted(MCAD_ASSETS):
        rel = f"api/mcad/pocket/{name}"
        if assets.get(name) != rel:
            raise ValidationError(f"api/mcad/pocket.json asset {name} points to unexpected path {assets.get(name)!r}")
        asset = _require_regular(site, rel)
        if not mcad_asset_valid(name, asset.read_bytes()):
            raise ValidationError(f"MCAD asset failed format validation: {rel}")


def validate_site(
    site: Path,
    *,
    expected_commit: str | None = None,
    allow_dirty: bool = False,
    require_spice: bool = False,
) -> tuple[dict, list[tuple[str, int | None, int | None]]]:
    if not site.exists() and not site.is_symlink():
        raise ValidationError(f"--site {site} does not exist")
    try:
        assert_owned_export(site)
    except ExportError as exc:
        raise ValidationError(str(exc)) from exc

    files = _assert_no_symlinks(site)
    for rel in REQUIRED_FILES:
        _require_regular(site, rel, allow_empty=(rel == ".nojekyll"))
    _scan_all_leaks(files)

    index_html = (site / "index.html").read_text(encoding="utf-8")
    if 'data-hwc-mode="static"' not in index_html:
        raise ValidationError('index.html must declare data-hwc-mode="static"')
    if 'id="run"' in index_html or "Run Live" in index_html:
        raise ValidationError("index.html must not expose live-execution controls in static mode")

    meta = _parse_static_meta((site / META_FILE).read_text(encoding="utf-8"))
    if meta.get("mode") != "static":
        raise ValidationError(f"{META_FILE} mode must be 'static', got {meta.get('mode')!r}")
    commit = meta.get("commit")
    if not isinstance(commit, str) or not COMMIT_RE.fullmatch(commit):
        raise ValidationError(f"{META_FILE} commit must be a 40/64-char lowercase hex SHA")
    if meta.get("short_commit") != commit[:7]:
        raise ValidationError(f"{META_FILE} short_commit does not match commit prefix")
    if meta.get("provenance_verified") is not True and not allow_dirty:
        raise ValidationError(f"{META_FILE} provenance_verified is not true; pass --allow-dirty to override")
    if expected_commit is not None:
        if not COMMIT_RE.fullmatch(expected_commit):
            raise ValidationError("--expected-commit must be a 40/64-char lowercase hex SHA")
        if commit != expected_commit:
            raise ValidationError(f"snapshot commit {commit} does not match expected commit {expected_commit}")

    designs_doc = _read_json(site / "api/designs.json", "api/designs.json")
    evals_doc = _read_json(site / "api/evaluations.json", "api/evaluations.json")
    entries = designs_doc.get("designs")
    if not isinstance(entries, list) or not entries:
        raise ValidationError("api/designs.json has no designs list")

    expected_slugs = set(SLUGS)
    if set(evals_doc.keys()) != expected_slugs:
        raise ValidationError(
            f"api/evaluations.json keys {sorted(evals_doc.keys())} do not match expected {sorted(expected_slugs)}"
        )

    counts: list[tuple[str, int | None, int | None]] = []
    seen: set[str] = set()
    for entry in entries:
        if not isinstance(entry, dict):
            raise ValidationError("api/designs.json contains a non-object design entry")
        slug = entry.get("slug")
        if not isinstance(slug, str) or not SLUG_RE.fullmatch(slug) or slug in seen:
            raise ValidationError(f"api/designs.json has invalid or duplicate slug: {slug!r}")
        seen.add(slug)
        if entry.get("denominator_ok") is not True:
            raise ValidationError(f"{slug}: denominator_ok is not true in api/designs.json")
        if entry.get("artifacts_stale") is not False:
            raise ValidationError(f"{slug}: artifacts_stale is not false in api/designs.json")
        ev = evals_doc.get(slug)
        if not isinstance(ev, dict):
            raise ValidationError(f"{slug}: missing evaluation entry in api/evaluations.json")
        if ev.get("ok") is not True or ev.get("artifacts_stale") is not False or ev.get("errors") != 0 or isinstance(ev.get("errors"), bool):
            raise ValidationError(f"{slug}: evaluation is not clean")
        _validate_design_files(site, slug, entry.get("mode"))
        summary = entry.get("denominator_summary")
        passed = summary.get("passed_count") if isinstance(summary, dict) else None
        required = summary.get("required_count") if isinstance(summary, dict) else None
        passed = passed if _is_nonneg_int(passed) else None
        required = required if _is_nonneg_int(required) else None
        counts.append((slug, passed, required))

    if seen != expected_slugs:
        raise ValidationError(
            f"api/designs.json slugs {sorted(seen)} do not match expected {sorted(expected_slugs)}"
        )

    _validate_mcad(site)
    ev_path = site / "api/g0_evidence.json"
    if require_spice and not (ev_path.exists() or ev_path.is_symlink()):
        raise ValidationError("api/g0_evidence.json is required when --require-spice is set")
    if ev_path.exists() or ev_path.is_symlink():
        ev = _read_json(_require_regular(site, "api/g0_evidence.json"), "api/g0_evidence.json")
        if ev.get("mutate", {}).get("ok") is not True:
            raise ValidationError("api/g0_evidence.json reports mutate suite failure")
        spice = ev.get("spice") if isinstance(ev.get("spice"), dict) else {}
        if require_spice and (spice.get("available") is not True or spice.get("ok") is not True):
            raise ValidationError("api/g0_evidence.json requires live passing SPICE evidence")
        if spice.get("available") and spice.get("ok") is not True:
            raise ValidationError("api/g0_evidence.json reports SPICE failure")
        if ev.get("ec_test", {}).get("available") and ev.get("ec_test", {}).get("ok") is not True:
            raise ValidationError("api/g0_evidence.json reports C11 firmware test failure")
        if ev.get("sw_test", {}).get("ok") is not True:
            raise ValidationError("api/g0_evidence.json reports A/B software test failure")
    return meta, counts


def _safe_stage_out(site: Path, raw_stage: Path) -> Path:
    if raw_stage.is_symlink():
        raise ValidationError(f"--stage-out {raw_stage} is a symlink; refusing to replace")
    site_res = site.resolve()
    out = raw_stage.resolve()
    build_res = BUILD.resolve()
    compiler_dirs = (MCAD_DIR.resolve(), *((BUILD / s).resolve() for s in SLUGS))
    if out == site_res or out.is_relative_to(site_res) or site_res.is_relative_to(out):
        raise ValidationError(f"--stage-out {raw_stage} overlaps --site {site}")
    if any(p.is_relative_to(out) for p in (ROOT, Path.home().resolve(), Path(tempfile.gettempdir()).resolve())):
        raise ValidationError(f"--stage-out {raw_stage} contains the repository, home folder, or temp folder")
    if out.is_relative_to(ROOT) and (out == build_res or not out.is_relative_to(build_res)):
        raise ValidationError(f"--stage-out {raw_stage} must be a subdirectory under build/ when inside the repo")
    if any(out.is_relative_to(p) for p in compiler_dirs):
        raise ValidationError(f"--stage-out {raw_stage} is a compiler output folder")
    if out.exists():
        if not out.is_dir():
            raise ValidationError(f"--stage-out {raw_stage} exists and is not a directory")
        if any(out.iterdir()):
            raise ValidationError(f"--stage-out {raw_stage} exists and is not empty; refusing to overwrite")
    return out


def stage_site(site: Path, raw_stage: Path) -> Path:
    out = _safe_stage_out(site, raw_stage)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".hwc-stage-") as tmp_raw:
        staged = Path(tmp_raw) / "site"
        staged.mkdir()
        for dirpath, dirnames, filenames in os.walk(site, followlinks=False):
            dp = Path(dirpath)
            rel_dir = dp.relative_to(site)
            dirnames[:] = sorted(d for d in dirnames if not (dp / d).is_symlink())
            for name in sorted(filenames):
                src = dp / name
                if src.is_symlink() or not src.is_file():
                    continue
                if rel_dir == Path(".") and name == MARKER_FILE:
                    continue
                dst = staged / rel_dir / name
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(src, dst)
        for rel in STAGE_REQUIRED:
            if not (staged / rel).is_file():
                raise ValidationError(f"staged directory is missing {rel}")
        if (staged / MARKER_FILE).exists():
            raise ValidationError(f"staged directory unexpectedly contains {MARKER_FILE}")
        existed_empty = out.exists()
        if existed_empty:
            out.rmdir()
        try:
            staged.rename(out)
        except OSError:
            if existed_empty and not out.exists():
                out.mkdir()
            raise
    return out


def _write_summary(path_raw: str | None, meta: dict, counts: list[tuple[str, int | None, int | None]]) -> None:
    if not path_raw:
        return
    md = [
        "### hwc Workbench Pages Summary",
        "",
        f"- **Source commit:** `{meta['commit']}` (`{meta['short_commit']}`)",
        "",
        "| Design | Checks |",
        "| :--- | :---: |",
    ]
    for slug, passed, required in counts:
        ratio = f"{passed} / {required}" if passed is not None and required is not None else "ok"
        md.append(f"| `{slug}` | {ratio} |")
    md.append("")
    md.append(
        "Update `agentic-hardware/agentic-hardware.github.io` only if you want to refresh the landing-page commit hash or table."
    )
    out = Path(path_raw)
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a", encoding="utf-8") as fh:
        fh.write("\n".join(md) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate an exported /hwc/ static site and optionally stage it.")
    parser.add_argument("--site", default=str(ROOT / "build/site"), help="Exported site directory (default: build/site)")
    parser.add_argument("--expected-commit", help="Require snapshot commit to match this full lowercase hex SHA")
    parser.add_argument("--stage-out", help="Write a clean deployable copy omitting .hwc-static-export")
    parser.add_argument("--summary-out", help="Append Markdown summary to this file (e.g. $GITHUB_STEP_SUMMARY)")
    parser.add_argument("--allow-dirty", action="store_true", help="Allow provenance_verified=false snapshots")
    parser.add_argument("--require-spice", action="store_true", help="Fail unless api/g0_evidence.json includes live passing SPICE evidence")
    args = parser.parse_args()
    try:
        site = Path(args.site).expanduser()
        meta, counts = validate_site(
            site,
            expected_commit=args.expected_commit,
            allow_dirty=args.allow_dirty,
            require_spice=args.require_spice,
        )
        staged = stage_site(site, Path(args.stage_out).expanduser()) if args.stage_out else None
        _write_summary(args.summary_out, meta, counts)
        ratios = ", ".join(f"{s}={p}/{r}" if p is not None and r is not None else f"{s}=ok" for s, p, r in counts)
        extra = f" staged={staged}" if staged else ""
        print(f"[PASS] pages: commit={meta['short_commit']} ({meta['commit']}) checks={ratios}{extra}")
        return 0
    except (ValidationError, OSError, ValueError) as exc:
        print(f"[FAIL] validate_pages: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
