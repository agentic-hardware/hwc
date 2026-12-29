"""Export the workbench as a static site, for example for GitHub Pages. Python standard library only.

    python3 viewer/export_static.py --out build/site

The site uses the same page, script, and styles as `viewer/server.py`. Every API answer becomes a file, and the
evaluation is a snapshot from this run. The export stops when an evaluation fails, when an emitted file is old or
absent, or when a file contains a personal path.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from evaluate import (  # noqa: E402
    BUILD, DESIGNS, MCAD_ASSETS, MCAD_DIR, POCKET, ROOT, ViewerError, bundle_problems, contained, ensure_emitted,
    evaluate, load_manifest, mcad_asset_valid, mcad_payload, missing_kicad_files, render_mcad_dir,
    tracked_design_files, unsafe_paths)
from g0_evidence import collect_g0_evidence  # noqa: E402
from kicad_svg import render_svg  # noqa: E402
from server import SLUGS, STATIC, design_payload, designs_payload  # noqa: E402

META_FILE = "static/static-meta.js"
META_PREFIX = "window.HWC_STATIC = "
MARKER_FILE = ".hwc-static-export"
MARKER_TEXT = "HWC_STATIC_EXPORT_V1\n"
ALLOWED_TOP = frozenset({MARKER_FILE, ".nojekyll", "index.html", "static", "api", "files"})
HTML_TAG = '<html lang="en">'
APP_TAG = '<script src="static/app.js" defer></script>'
RUN_BTN_LINE = '    <button id="run" class="button primary" type="button" hidden>Run Live <code>hwc</code> Check</button>\n'
PROVENANCE_PATHS = ("catalog", "designs", "engine", "viewer", "Makefile", "CONTRACT.md", "schemas")
# The parts of `make all` that this export does not run. No counts here, because nothing in this run proves them.
FULL_SUITE = (
    ("make build", "Compiler formatting and lint rules"),
    ("make test", "Compiler tests (cargo test)"),
    ("make oracle", "Blood cross-language black-box oracle"),
    ("make hygiene", "Repository hygiene: file size, leaks, readability, and header sync"),
)
FULL_SUITE_NOTE = ("The full G0 gate is the command `make all`. This export does not run the steps below and does not "
                   "record their results. Run `make all` at this commit to check them.")


class ExportError(Exception):
    """A reason to publish nothing."""


def assert_owned_export(out: Path) -> None:
    """Confirm an existing destination is a directory written by this exporter with no extra entries."""
    if out.is_symlink() or not out.is_dir():
        raise ExportError(f"--out {out} exists and is not a regular export directory")
    marker = out / MARKER_FILE
    if marker.is_symlink() or not marker.is_file() or marker.read_text(encoding="utf-8") != MARKER_TEXT:
        raise ExportError(f"--out {out} exists and lacks a valid {MARKER_FILE} ownership marker")
    extras = sorted(p.name for p in out.iterdir() if p.name not in ALLOWED_TOP)
    if extras:
        raise ExportError(f"--out {out} contains unrelated entries ({', '.join(extras)}); refusing to replace")


def safe_out(raw: str) -> Path:
    """Refuse any output folder whose replacement could delete something other than an earlier export."""
    raw_path = Path(raw).expanduser()
    if raw_path.is_symlink():
        raise ExportError(f"--out {raw} is a symlink; refusing to replace")
    out = raw_path.resolve()
    if any(p.is_relative_to(out) for p in (ROOT, Path.home().resolve(), Path(tempfile.gettempdir()).resolve())):
        raise ExportError(f"--out {raw} contains the repository, the home folder, or the temporary folder")
    if out.is_relative_to(ROOT) and not out.is_relative_to(BUILD):
        raise ExportError(f"--out {raw} is inside the repository but outside build/")
    if out == BUILD or any(out.is_relative_to(p) for p in (MCAD_DIR, *(BUILD / s for s in SLUGS))):
        raise ExportError(f"--out {raw} is a compiler output folder")
    if out.exists() or out.is_symlink():
        assert_owned_export(out)
    return out


def git(*args: str) -> str:
    done = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=False)
    if done.returncode:
        raise ExportError(f"git {args[0]} failed: {done.stderr.strip()}")
    return done.stdout.strip()


def web_url(raw: str) -> str:
    if not re.fullmatch(r"https?://[^\s/]+(/\S*)?", raw):
        raise argparse.ArgumentTypeError("use an http or https address")
    return raw.rstrip("/")


def exported_rel_path(raw: str) -> str:
    parts = raw.split("/")
    if not raw or raw.startswith("/") or any(p in ("", ".", "..") for p in parts):
        raise ExportError(f"invalid exported file path: {raw!r}")
    return "/".join(f"_dot_{p[1:]}" if p.startswith(".") else p for p in parts)


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def write_json(path: Path, data: object) -> None:
    write(path, json.dumps(data, separators=(",", ":")))


def copy(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)


def gate_summary(evaluations: dict[str, dict]) -> dict:
    """Count the steps that really ran, grouped by tool."""
    groups: dict[str, dict] = {}
    for result in evaluations.values():
        for step in result["steps"]:
            tool = " ".join([Path((words := step["command"].split())[0]).name, *words[1:2]])
            row = groups.setdefault(tool, {"tool": tool, "label": step["name"].split(":")[0], "runs": 0, "passed": 0})
            row["runs"] += 1
            row["passed"] += step["ok"]
    return {"snapshot_steps": list(groups.values()), "design_count": len(evaluations),
            "full_suite_steps": [{"command": c, "covers": t} for c, t in FULL_SUITE], "full_suite_note": FULL_SUITE_NOTE}


def prepare() -> None:
    for slug in SLUGS:
        if load_manifest(slug).get("mode") == "full_netlist":
            ensure_emitted(slug)
            if missing := missing_kicad_files(slug):
                raise ExportError(f"{slug}: {'; '.join(missing)}")
    if bad := unsafe_paths(MCAD_DIR):
        raise ExportError("; ".join(bad))


def run_evaluations() -> dict[str, dict]:
    evaluations = {slug: evaluate(slug) for slug in SLUGS}
    for slug, result in evaluations.items():
        if result["ok"] is not True:
            steps = ", ".join(s["name"] for s in result["steps"] if not s["ok"])
            raise ExportError(f"{slug}: the evaluation failed with {result['errors']} errors in: {steps}")
        if result["artifacts_stale"]:
            raise ExportError(f"{slug}: the files in build/{slug} are older than the design. Run `make emit`")
    return evaluations


def write_design(site: Path, slug: str) -> int:
    """Write one design's data, drawings, and files. Returns the number of drawings."""
    design = design_payload(slug)
    if design["denominator"].get("ok") is not True:
        raise ExportError(f"{slug}: denominator manifest is not gate-clean")
    if design["artifacts_stale"]:
        raise ExportError(f"{slug}: emitted bundle in build/{slug} is stale or incomplete")
    if probs := bundle_problems(slug, design["denominator"].get("artifact_sha256")):
        raise ExportError(f"{slug}: {'; '.join(probs)}")
    tracked = {p.relative_to(DESIGNS / slug).as_posix() for p in tracked_design_files(slug, strict=True)}
    listed = {item["path"] for item in design["sources"]}
    if listed != tracked:
        extra = sorted(listed - tracked)
        raise ExportError(f"{slug}: design source list includes untracked files ({', '.join(extra)})")
    write_json(site / f"api/design/{slug}.json", design)
    sheets = design["schematic"]["sheets"]
    full = load_manifest(slug).get("mode") == "full_netlist"
    if not full and sheets:
        raise ExportError(f"{slug}: envelope design cannot publish schematics")
    if full:
        sheet_paths = {f"schematic/{s['file']}" for s in sheets}
        bundle_sheets = {a["path"] for a in design["artifacts"] if a["path"].startswith("schematic/")}
        if sheet_paths != bundle_sheets:
            raise ExportError(f"{slug}: schematic index does not match verified emitted bundle")
    for sheet in sheets:
        if sheet["error"]:
            raise ExportError(f"{slug}: {sheet['file']} could not be read: {sheet['error']}")
        svg = render_svg(contained(BUILD / slug / "schematic", sheet["file"]))
        write(site / f"api/design/{slug}/schematic/{sheet['name']}.svg", svg)
    for kind, base, files in (("build", BUILD, design["artifacts"]), ("design", DESIGNS, design["sources"])):
        seen: dict[str, str] = {}
        for item in files:
            rel = exported_rel_path(item["path"])
            if rel in seen:
                raise ExportError(f"{slug}: {kind} file {item['path']} collides with {seen[rel]} at {rel}")
            seen[rel] = item["path"]
            copy(contained(base / slug, item["path"]), site / "files" / slug / kind / rel)
    return len(sheets)


def safe_script_json(data: object) -> str:
    return json.dumps(data, separators=(",", ":")).replace("</", "<\\/").replace("\u2028", "\\u2028").replace("\u2029", "\\u2029")


def write_site(site: Path, meta: dict, evaluations: dict[str, dict]) -> int:
    write(site / MARKER_FILE, MARKER_TEXT)
    write(site / ".nojekyll", "")
    page = (STATIC / "index.html").read_text(encoding="utf-8")
    if page.count(HTML_TAG) != 1 or page.count(APP_TAG) != 1 or page.count(RUN_BTN_LINE) != 1:
        raise ExportError("index.html does not have the expected <html>, static/app.js, or #run button tags")
    page = page.replace(RUN_BTN_LINE, "")
    page = page.replace(HTML_TAG, '<html lang="en" data-hwc-mode="static">')
    write(site / "index.html", page.replace(APP_TAG, f'<script src="{META_FILE}"></script>\n{APP_TAG}'))
    for src in sorted(STATIC.rglob("*")):
        if src.is_symlink() or not src.is_file():
            continue
        rel = src.relative_to(STATIC)
        if rel == Path("index.html"):
            continue
        if any(part.startswith(".") for part in rel.parts) or rel.name == ".DS_Store":
            continue
        copy(src, site / "static" / rel)
    write(site / META_FILE, f"{META_PREFIX}{safe_script_json(meta)};\n")
    write_json(site / "api/designs.json", designs_payload())
    write_json(site / "api/evaluations.json", evaluations)
    evidence = collect_g0_evidence(SLUGS)
    if evidence["mutate"]["ok"] is not True:
        raise ExportError(f"mutation suite failed: {evidence['mutate']['error']}")
    if evidence["spice"]["available"] and evidence["spice"]["ok"] is not True:
        errs = [d["error"] for d in evidence["spice"].get("designs", {}).values() if not d.get("ok") and d.get("error")]
        detail = f": {'; '.join(errs)}" if errs else ""
        raise ExportError(f"SPICE verification failed during static export{detail}")
    if evidence["ec_test"]["available"] and evidence["ec_test"]["ok"] is not True:
        errs = [f"{s['name']}: {s['output']}" for s in evidence["ec_test"].get("suites", []) if not s.get("ok")]
        detail = f": {'; '.join(errs)}" if errs else ""
        raise ExportError(f"C11 firmware tests failed during static export{detail}")
    if evidence["sw_test"]["ok"] is not True:
        raise ExportError(f"A/B software tests failed: {evidence['sw_test']['error']}")
    write_json(site / "api/g0_evidence.json", evidence)
    with tempfile.TemporaryDirectory() as mcad_tmp:
        mdir = Path(mcad_tmp)
        mstate = render_mcad_dir(mdir)
        mcad = mcad_payload(mdir, mstate)
        if not mcad["ok"]:
            raise ExportError(f"{POCKET}: {mcad['error'] or '; '.join(mcad['geometry_errors']) or 'the enclosure failed'}")
        write_json(site / "api/mcad/pocket.json", mcad)
        for name in MCAD_ASSETS:
            asset = contained(mdir, name)
            if asset.is_symlink() or not mcad_asset_valid(name, asset.read_bytes()):
                raise ExportError(f"{POCKET}: rendered asset {name} failed validation")
            copy(asset, site / "api/mcad/pocket" / name)
    return sum(write_design(site, slug) for slug in SLUGS)


def leaks(site: Path) -> list[str]:
    """Files that contain a personal path. This reads the bytes of every file, whatever its suffix."""
    home = str(Path.home())
    needles = [n.encode() for n in {"/Users/", "/home/", *([home] if len(home) > 1 else [])}]
    return [p.relative_to(site).as_posix() for p in sorted(site.rglob("*"))
            if p.is_file() and any(n in (data := p.read_bytes()) for n in needles)]


def publish(stage: Path, out: Path) -> None:
    """Put the finished site in place. The earlier export stays until the new one is ready."""
    old = stage.parent / "old"
    if out.exists() or out.is_symlink():
        assert_owned_export(out)
        out.rename(old)
    try:
        stage.rename(out)
    except OSError:
        if old.exists():
            old.rename(out)
        raise


def untracked_input_files() -> list[str]:
    """Files or symlinks under `PROVENANCE_PATHS` not tracked by git (including ignored/excluded files)."""
    tracked = {p for p in git("ls-files", "-z", "--", *PROVENANCE_PATHS).split("\x00") if p}
    found: list[str] = []
    for rel_root in PROVENANCE_PATHS:
        target = ROOT / rel_root
        if target.is_symlink():
            if rel_root not in tracked:
                found.append(rel_root)
            continue
        if target.is_file():
            if rel_root not in tracked:
                found.append(rel_root)
            continue
        if not target.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(target, followlinks=False):
            dp = Path(dirpath)
            rel_dir = dp.relative_to(ROOT).as_posix()
            keep_dirs = []
            for d in sorted(dirnames):
                child_rel = f"{rel_dir}/{d}"
                if d == "__pycache__" or child_rel == "engine/target":
                    continue
                if (dp / d).is_symlink():
                    if child_rel not in tracked:
                        found.append(child_rel)
                    continue
                keep_dirs.append(d)
            dirnames[:] = keep_dirs
            for name in sorted(filenames):
                if name == ".DS_Store" or name.endswith(".pyc"):
                    continue
                child_rel = f"{rel_dir}/{name}"
                if child_rel not in tracked:
                    found.append(child_rel)
    return sorted(set(found))


def verify_provenance(commit: str, allow_dirty: bool, untracked: list[str]) -> bool:
    """Confirm `commit` exists in git and matches the evaluated working tree (including ignored files)."""
    if not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", commit):
        raise ExportError("--commit must be a full commit hash")
    git("cat-file", "-e", f"{commit}^{{commit}}")
    same_tree = git("rev-parse", f"{commit}^{{tree}}") == git("rev-parse", "HEAD^{tree}")
    dirty = bool(git("status", "--porcelain", "--", *PROVENANCE_PATHS))
    verified = same_tree and not dirty and not untracked
    if not verified:
        reasons = []
        if dirty:
            reasons.append("working tree has uncommitted changes")
        if untracked:
            reasons.append(f"untracked or ignored files present ({', '.join(untracked[:5])})")
        if not same_tree:
            reasons.append(f"commit {commit[:7]} tree differs from HEAD")
        why = "; ".join(reasons)
        if not allow_dirty:
            raise ExportError(f"provenance mismatch ({why}); pass --allow-dirty to export an unverified snapshot")
        print(f"Warning: exporting unverified snapshot ({why}).", file=sys.stderr)
    return verified


def export(args: argparse.Namespace) -> str:
    out = safe_out(args.out)
    untracked = untracked_input_files()
    bad_inputs = [p for p in untracked if p.startswith(("catalog/", "designs/"))]
    if bad_inputs:
        raise ExportError(f"untracked or ignored compiler inputs present: {', '.join(bad_inputs[:5])}")
    commit = args.commit or git("rev-parse", "HEAD")
    provenance_verified = verify_provenance(commit, args.allow_dirty, untracked)
    prepare()
    evaluations = run_evaluations()
    meta = {"mode": "static", "commit": commit, "short_commit": commit[:7], "provenance_verified": provenance_verified,
            "repo_url": args.repo_url, "org_url": f"{args.org_url}/",
            "exported_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "gate_summary": gate_summary(evaluations)}
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".hwc-site-") as tmp:
        site = Path(tmp) / "site"  # A plain subfolder, because the temporary folder itself is private to this user.
        site.mkdir()
        drawings = write_site(site, meta, evaluations)
        if found := leaks(site):
            raise ExportError(f"these files contain a personal path: {', '.join(found)}")
        sizes = [p.stat().st_size for p in site.rglob("*") if p.is_file()]
        publish(site, out)
    steps = sum(len(e["steps"]) for e in evaluations.values())
    return (f"Exported {out}: {len(sizes)} files, {sum(sizes) / 1e6:.1f} MB, {drawings} schematic SVGs, "
            f"evaluation passed for {len(evaluations)} of {len(SLUGS)} designs ({steps} steps)")


def main() -> int:
    parser = argparse.ArgumentParser(description="Export the design workbench as a static site.")
    parser.add_argument("--out", default=str(BUILD / "site"))
    parser.add_argument("--commit", help="the commit that the site names (default: HEAD)")
    parser.add_argument("--repo-url", type=web_url, default="https://github.com/agentic-hardware/hwc")
    parser.add_argument("--org-url", type=web_url, default="https://agentic-hardware.github.io/")
    parser.add_argument("--allow-dirty", action="store_true", help="allow exporting an unverified snapshot")
    try:
        print(export(parser.parse_args()))
    except (ExportError, ViewerError, OSError, ValueError, KeyError) as exc:
        print(f"Export failed: {exc.__class__.__name__ + ': ' if isinstance(exc, (ValueError, KeyError)) else ''}{exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
