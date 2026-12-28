"""Export the workbench as a static site, for example for GitHub Pages. Python standard library only.

    python3 viewer/export_static.py --out build/site

The site uses the same page, script, and styles as `viewer/server.py`. Every API answer becomes a file, and the
evaluation is a snapshot from this run. The export stops when an evaluation fails, when an emitted file is old or
absent, or when a file contains a personal path.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from evaluate import (  # noqa: E402
    BUILD, DESIGNS, MCAD_ASSETS, MCAD_DIR, POCKET, ROOT, ViewerError, contained, ensure_emitted, ensure_mcad, evaluate,
    load_manifest, mcad_payload, missing_kicad_files)
from kicad_svg import render_svg  # noqa: E402
from server import SLUGS, STATIC, design_payload, designs_payload  # noqa: E402

META_FILE = "static/static-meta.js"
APP_TAG = '<script src="static/app.js" defer></script>'
# The parts of `make all` that this export does not run. No counts here, because nothing in this run proves them.
FULL_SUITE = (
    ("make build", "Compiler formatting and lint rules"),
    ("make test", "Compiler tests (cargo test)"),
    ("make check", "Mutation tests (hwc mutate), next to the design checks in this snapshot"),
    ("make spice", "Circuit simulations and their negative controls"),
    ("make ec-test", "C11 firmware tests with address and undefined-behavior sanitizers"),
    ("make sw-test", "A/B software update image tests"),
    ("make oracle", "Blood oracle"),
    ("make hygiene", "Repository hygiene: file size, leaks, and header sync"),
)
FULL_SUITE_NOTE = ("The full G0 gate is the command `make all`. This export does not run the steps below and does not "
                   "record their results. Run `make all` at this commit to check them.")


class ExportError(Exception):
    """A reason to publish nothing."""


def safe_out(raw: str) -> Path:
    """Refuse any output folder whose replacement could delete something other than an earlier export."""
    out = Path(raw).expanduser().resolve()
    if any(p.is_relative_to(out) for p in (ROOT, Path.home().resolve(), Path(tempfile.gettempdir()).resolve())):
        raise ExportError(f"--out {raw} contains the repository, the home folder, or the temporary folder")
    if out.is_relative_to(ROOT) and not out.is_relative_to(BUILD):
        raise ExportError(f"--out {raw} is inside the repository but outside build/")
    if out == BUILD or any(out.is_relative_to(p) for p in (MCAD_DIR, *(BUILD / s for s in SLUGS))):
        raise ExportError(f"--out {raw} is a compiler output folder")
    if out.exists() and not (out / META_FILE).is_file() and (not out.is_dir() or any(out.iterdir())):
        raise ExportError(f"--out {raw} exists and is not an earlier export")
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
    state = ensure_mcad()
    if not state["ok"]:
        raise ExportError(f"{POCKET}: the enclosure could not be rendered: {state.get('error')}")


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
    write_json(site / f"api/design/{slug}.json", design)
    sheets = design["schematic"]["sheets"]
    for sheet in sheets:
        if sheet["error"]:
            raise ExportError(f"{slug}: {sheet['file']} could not be read: {sheet['error']}")
        svg = render_svg(contained(BUILD / slug / "schematic", sheet["file"]))
        write(site / f"api/design/{slug}/schematic/{sheet['name']}.svg", svg)
    for kind, base, files in (("build", BUILD, design["artifacts"]), ("design", DESIGNS, design["sources"])):
        for item in files:
            rel = "/".join(f"_dot_{p[1:]}" if p.startswith(".") else p for p in item["path"].split("/"))
            copy(contained(base / slug, item["path"]), site / "files" / slug / kind / rel)
    return len(sheets)


def write_site(site: Path, meta: dict, evaluations: dict[str, dict]) -> int:
    write(site / ".nojekyll", "")
    page = (STATIC / "index.html").read_text(encoding="utf-8")
    if page.count(APP_TAG) != 1:
        raise ExportError("index.html does not load static/app.js in the expected way")
    write(site / "index.html", page.replace(APP_TAG, f'<script src="{META_FILE}"></script>\n{APP_TAG}'))
    for name in ("styles.css", "app.js"):
        copy(STATIC / name, site / "static" / name)
    write(site / META_FILE, f"window.HWC_STATIC = {json.dumps(meta, separators=(',', ':'))};\n")
    write_json(site / "api/designs.json", designs_payload())
    write_json(site / "api/evaluations.json", evaluations)
    mcad = mcad_payload()
    if not mcad["ok"]:
        raise ExportError(f"{POCKET}: {mcad['error'] or '; '.join(mcad['geometry_errors']) or 'the enclosure failed'}")
    write_json(site / "api/mcad/pocket.json", mcad)
    for name in MCAD_ASSETS:
        copy(contained(MCAD_DIR, name), site / "api/mcad/pocket" / name)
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
    if out.exists():
        out.rename(old)
    try:
        stage.rename(out)
    except OSError:
        if old.exists():
            old.rename(out)
        raise


def export(args: argparse.Namespace) -> str:
    out = safe_out(args.out)
    commit = args.commit or git("rev-parse", "HEAD")
    if not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", commit):
        raise ExportError("--commit must be a full commit hash")
    if git("status", "--porcelain", "--", "catalog", "designs", "engine", "viewer"):
        print("Warning: the working tree has uncommitted changes, so the site does not match the commit exactly.", file=sys.stderr)
    prepare()
    evaluations = run_evaluations()
    meta = {"mode": "static", "commit": commit, "short_commit": commit[:7], "repo_url": args.repo_url,
            "org_url": f"{args.org_url}/", "exported_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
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
    try:
        print(export(parser.parse_args()))
    except (ExportError, ViewerError, OSError, ValueError, KeyError) as exc:
        print(f"Export failed: {exc.__class__.__name__ + ': ' if isinstance(exc, (ValueError, KeyError)) else ''}{exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
