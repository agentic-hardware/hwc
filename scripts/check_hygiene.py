#!/usr/bin/env python3
"""Repository hygiene gate.

Checks: <=800 LOC (zero allowlist); no product names, catalog part numbers, or
reference designators in engine/src; no path or secret leaks; exact 25-code and
3-way 52-subcode parity; emitted denominator manifests; and byte-exact HW/FW
header sync.
"""

from __future__ import annotations

import json
import os
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAX_LOC = 800
CODE_EXTS = {".rs", ".py", ".c", ".h", ".sh", ".blood", ".overlay", ".cir", ".sculta"}
# Local caches only. `.direnv` holds machine paths created by `.envrc`.
IGNORE_DIRS = {".git", "__pycache__", ".t3", ".agents", ".venv", ".direnv"}
IGNORE_REL_DIRS = {"build", "engine/target"}
IGNORE_REL_FILES = {".impeccable/hook.cache.json"}
CHUNK_SIZE = 1_048_576
CHUNK_OVERLAP = 512

PRODUCT_TOKENS = (
    "openphone", "track-b", "track_b", "pocket-evt1", "pocket_evt1", "sensor-hub",
    "rk3588", "stm32u5", "tropic01", "bq25890", "tps552882", "tps259470", "tpd6s300",
    "fusb302", "tlv1702", "sisa14", "es8316", "rg520", "rm520", "fe990", "w25q256",
    "ts3usb", "tmuxhs", "tps22918", "tca9803", "sn74lvc", "bzt52", "smbj24",
    "dmg1012", "2n7002", "ina232",
)
PRODUCT_RE = re.compile("|".join(re.escape(t) for t in PRODUCT_TOKENS), re.I)

# Part-number tokens come from the catalog, so a new part is covered with no edit here.
MPN_STEM_LEN = 6
MPN_STEM_MIN = 5
# Bare `L1`/`L2`, `S11`/`S21`, `R1` and `C1` are ordinary terms in comments, so R, C, L, J and S
# prefixes are left out on purpose.
REFDES_RE = re.compile(r"\b(?:U|Q|D|SW|TP|JP|CAM)[0-9]{1,3}\b")
# One pass over Rust source, so `//` inside a string and `"` inside a comment stay harmless.
RUST_TEXT_RE = re.compile(
    r"""(?P<comment>//[^\n]*|/\*.*?\*/)"""
    r"""|(?P<raw>\bb?r(?P<h>\#*)".*?"(?P=h))"""
    r"""|(?P<string>"(?:\\.|[^"\\])*")"""
    r"""|(?P<char>'(?:\\[^\n]|[^'\\\n])')""",
    re.S,
)

LEAK_PATTERNS = [
    (re.compile(r"/Users/[A-Za-z0-9._-]+/"), "personal macOS home path"),
    (re.compile(r"/home/[A-Za-z0-9._-]+/"), "personal Linux home path"),
    (re.compile(r"\b192\.168\.\d{1,3}\.\d{1,3}\b"), "private RFC1918 192.168.x.x address"),
    (re.compile(r"\b10\.\d{1,3}\.\d{1,3}\.\d{1,3}\b"), "private RFC1918 10.x.x.x address"),
    (re.compile(r"\b172\.(1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3}\b"), "private RFC1918 172.16-31.x.x address"),
    (re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"), "private key block"),
    (re.compile(r"\bgh[pousr]_[A-Za-z0-9._-]{20,}"), "GitHub token"),
    (re.compile(r"\bgithub_pat_[A-Za-z0-9_]{20,}\b"), "fine-grained GitHub token"),
    (re.compile(r"\bsk-ant-[A-Za-z0-9_-]{10,}"), "Anthropic API secret key"),
    (re.compile(r"\bsk-(?:proj-[A-Za-z0-9_-]{20,}|[A-Za-z0-9]{20,})"), "API secret key"),
    (re.compile(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"), "AWS access key ID"),
]
PLACEHOLDER_RE = re.compile(r"""\bmpn\s*=\s*["'](TBD|PLACEHOLDER|GENERIC|UNKNOWN|TODO)""", re.I)

HEADER_SYNC = (
    ("build/openphone-track-b/board_pins.h", "firmware/openphone-ec/include/ec_board_pins.h"),
    ("build/reference-usb-pd-sensor-hub/board_pins.h", "firmware/sensor-hub-mcu/include/hub_board_pins.h"),
)
DOC_FILES = ("README.md", "PRODUCT.md", "DESIGN.md", "SPEC.md", "METHODOLOGY.md", "CONTRACT.md", "AGENTS.md")
VIEWER_REQUIRED_FIELDS = (
    "sequencing_edges", "high_speed_buses", "clocks", "boot_policy",
    "debug_policy", "fpc_routes", "assembly_steps", "battery_cavity", "brief",
)
MD_LINK_RE = re.compile(r"(?<!!)\[[^\]]+\]\(([^)#\s]+)(?:#[^)]*)?\)")


def iter_repo_files():
    for dirpath, dirnames, filenames in os.walk(ROOT):
        here = Path(dirpath)
        dirnames[:] = sorted(
            d for d in dirnames
            if d not in IGNORE_DIRS and (here / d).relative_to(ROOT).as_posix() not in IGNORE_REL_DIRS
        )
        for name in sorted(filenames):
            path = here / name
            # `.git` is a plain file inside a linked worktree and stores an absolute path.
            if name not in IGNORE_DIRS and path.is_file() and path.relative_to(ROOT).as_posix() not in IGNORE_REL_FILES:
                yield path


def scan_file_leaks(
    path: Path,
    rel: str,
    errors: list[str],
    extra_patterns: tuple[tuple[re.Pattern[str], str], ...] = (),
) -> None:
    """Stream the file in chunks; a NUL-stripped view also catches UTF-16 text."""
    seen: set[str] = set()
    is_design_toml = rel.startswith("designs/") and path.suffix == ".toml"
    patterns = (*LEAK_PATTERNS, *extra_patterns)
    prev = b""
    try:
        with path.open("rb") as fh:
            while chunk := fh.read(CHUNK_SIZE):
                buf = prev + chunk
                texts = [buf.decode("utf-8", errors="ignore")]
                if b"\x00" in buf:
                    texts.append(buf.replace(b"\x00", b"").decode("utf-8", errors="ignore"))
                for text in texts:
                    for pat, desc in patterns:
                        if desc not in seen and pat.search(text):
                            seen.add(desc)
                            errors.append(f"LEAK_SCAN: {rel} matched {desc}")
                    if is_design_toml and "mpn" not in seen:
                        if m := PLACEHOLDER_RE.search(text):
                            seen.add("mpn")
                            errors.append(f"PLACEHOLDER_MPN: {rel} contains `{m.group(0)}`")
                prev = buf[-CHUNK_OVERLAP:]
    except OSError as exc:
        errors.append(f"LEAK_SCAN: {rel} is unreadable ({exc.strerror})")


def has_letter_and_digit(s: str) -> bool:
    return any(c.isalpha() for c in s) and any(c.isdigit() for c in s)


def mpn_pattern(mpns: list[str]) -> re.Pattern[str]:
    """Match catalog part numbers and their family stems.

    `ABC1234XYZ` is matched whole and by its first six characters, which also catches siblings of
    a catalog part. Digit-only numbers such as `3000` match only as a complete quoted string.
    """
    tokens: set[str] = set()
    quoted: set[str] = set()
    for mpn in mpns:
        if not has_letter_and_digit(mpn):
            quoted.add(mpn)
            continue
        tokens.add(mpn)
        stem = re.match(r"[A-Za-z0-9]*", mpn).group(0)[:MPN_STEM_LEN]
        if len(stem) >= MPN_STEM_MIN and has_letter_and_digit(stem):
            tokens.add(stem)
    parts = [rf"(?<![A-Za-z0-9])(?:{'|'.join(re.escape(t) for t in sorted(tokens, key=lambda t: (-len(t), t)))})"]
    if quoted:
        parts.append(f"\"(?:{'|'.join(re.escape(q) for q in sorted(quoted))})\"")
    return re.compile("|".join(parts), re.I)


def load_mpn_pattern(errors: list[str]) -> re.Pattern[str] | None:
    try:
        models = tomllib.loads((ROOT / "catalog/models.toml").read_text(encoding="utf-8"))["models"]
    except (OSError, ValueError, KeyError) as exc:
        errors.append(f"ZERO_PRODUCT_LEAK: cannot load catalog/models.toml: {exc}")
        return None
    if not models:
        errors.append("ZERO_PRODUCT_LEAK: catalog/models.toml defines 0 models")
        return None
    return mpn_pattern(list(models))


def product_leaks(text: str, mpn_re: re.Pattern[str] | None) -> list[tuple[int, str]]:
    """Return (line, token) for each product name, part number, or reference designator."""
    hits: set[tuple[int, str]] = set()
    for lineno, line in enumerate(text.splitlines(), 1):
        for pat in (PRODUCT_RE, mpn_re):
            if pat and (m := pat.search(line)):
                hits.add((lineno, m.group(0)))
    for span in RUST_TEXT_RE.finditer(text):
        if span.lastgroup == "char":
            continue
        for m in REFDES_RE.finditer(span.group(0)):
            hits.add((text.count("\n", 0, span.start() + m.start()) + 1, m.group(0)))
    return sorted(hits)


def check_product_leaks(path: Path, rel: str, mpn_re: re.Pattern[str] | None, errors: list[str]) -> None:
    text = path.read_text(encoding="utf-8", errors="replace")
    for lineno, token in product_leaks(text, mpn_re):
        errors.append(f"ZERO_PRODUCT_LEAK: {rel}:{lineno} contains `{token}`")


def check_files(errors: list[str]) -> None:
    mpn_re = load_mpn_pattern(errors)
    code_files = 0
    engine_sources = 0
    for path in iter_repo_files():
        rel = path.relative_to(ROOT).as_posix()
        if path.suffix.lower() in CODE_EXTS:
            code_files += 1
            loc = len(path.read_bytes().splitlines())
            if loc > MAX_LOC:
                errors.append(f"LOC_LIMIT: {rel} has {loc} lines (> {MAX_LOC} hard limit, zero allowlist)")
        if rel.startswith("engine/src/") and path.suffix == ".rs":
            engine_sources += 1
            check_product_leaks(path, rel, mpn_re, errors)
        scan_file_leaks(path, rel, errors)
    if code_files == 0:
        errors.append("LOC_LIMIT: found 0 code files")
    if engine_sources == 0:
        errors.append("ZERO_PRODUCT_LEAK: found 0 .rs files in engine/src")


def section(text: str, start: str, end: str) -> str:
    """Return text between two headings, or "" when either is missing."""
    _, found_start, rest = text.partition(start)
    body, found_end, _ = rest.partition(end)
    return body if found_start and found_end else ""


def screaming_snake(pascal: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", pascal).upper()


def compare_sets(label: str, left: set, right: set, errors: list[str]) -> None:
    if left != right:
        errors.append(f"PARITY: {label}: only-first={sorted(left - right)} only-second={sorted(right - left)}")


def check_diagnostic_parity(errors: list[str]) -> None:
    try:
        schema = json.loads((ROOT / "schemas/verifier-report.schema.json").read_text(encoding="utf-8"))
        schema_list = schema["$defs"]["diagnostic_code"]["enum"]
        schema_subcodes = schema["$defs"]["subcode"]["enum"]
        subcode_ref = schema["$defs"]["diagnostic"]["properties"]["subcode"]
        contract = (ROOT / "CONTRACT.md").read_text(encoding="utf-8")
        rust = (ROOT / "engine/src/contract/diagnostic.rs").read_text(encoding="utf-8")
    except (OSError, ValueError, KeyError) as exc:
        errors.append(f"PARITY: cannot load sources: {exc}")
        return

    schema_codes = set(schema_list)
    intro = section(contract, "\n## 4.", "\n### 4.1")
    contract_codes = set(re.findall(r"`([A-Z][A-Z_]+)`", intro))
    enum_body = section(rust, "pub enum DiagnosticCode {", "\n}")
    rust_codes = {screaming_snake(v) for v in re.findall(r"^\s*([A-Z][A-Za-z0-9]*),", enum_body, re.M)}
    for label, codes in (("schema", schema_codes), ("CONTRACT.md", contract_codes), ("diagnostic.rs", rust_codes)):
        if len(codes) != 25:
            errors.append(f"PARITY: {label} has {len(codes)} DiagnosticCode values (expected 25)")
    if len(schema_list) != len(schema_codes):
        errors.append("PARITY: schema DiagnosticCode enum has duplicates")
    compare_sets("codes schema vs CONTRACT.md", schema_codes, contract_codes, errors)
    compare_sets("codes schema vs diagnostic.rs", schema_codes, rust_codes, errors)

    tables = section(contract, "\n## 4.", "\n## 5.")
    contract_rows = re.findall(r"^\|\s*`([A-Z][A-Z0-9_]+)`\s*\|\s*`([A-Z_]+)`\s*\|", tables, re.M)
    rust_rows = [
        (name, screaming_snake(variant))
        for name, variant in re.findall(
            r'name:\s*"([A-Z][A-Z0-9_]+)"\s*,\s*default_code:\s*DiagnosticCode::([A-Za-z0-9]+)', rust
        )
    ]
    for label, rows in (("CONTRACT.md", contract_rows), ("diagnostic.rs", rust_rows)):
        if len(rows) != 52 or len({name for name, _ in rows}) != 52:
            errors.append(f"PARITY: {label} defines {len(rows)} subcode rows (expected 52 unique)")
    if len(schema_subcodes) != 52 or len(set(schema_subcodes)) != 52:
        errors.append(f"PARITY: schema lists {len(schema_subcodes)} subcodes (expected 52 unique)")
    if subcode_ref != {"$ref": "#/$defs/subcode"}:
        errors.append("PARITY: schema diagnostic.subcode must reference #/$defs/subcode")
    compare_sets("subcode/code pairs CONTRACT.md vs diagnostic.rs", set(contract_rows), set(rust_rows), errors)
    compare_sets("subcodes schema vs CONTRACT.md", set(schema_subcodes), {n for n, _ in contract_rows}, errors)
    compare_sets("subcodes schema vs diagnostic.rs", set(schema_subcodes), {n for n, _ in rust_rows}, errors)
    for name, code in contract_rows:
        if code not in schema_codes:
            errors.append(f"PARITY: subcode `{name}` maps to unknown code `{code}`")


def check_hw_fw_sync(errors: list[str]) -> None:
    for emitted_rel, committed_rel in HEADER_SYNC:
        emitted, committed = ROOT / emitted_rel, ROOT / committed_rel
        manifest = emitted.with_name("denominator-manifest.json")
        if not manifest.is_file():
            errors.append(f"DENOMINATOR: {manifest.relative_to(ROOT).as_posix()} missing (run `make emit` first)")
        if not emitted.is_file():
            errors.append(f"HW_FW_SYNC: {emitted_rel} missing (run `make emit` first)")
        elif not committed.is_file():
            errors.append(f"HW_FW_SYNC: {committed_rel} missing")
        elif emitted.read_bytes() != committed.read_bytes():
            errors.append(f"HW_FW_SYNC: {committed_rel} drifted from {emitted_rel}")


def check_readability(errors: list[str]) -> None:
    """Enforce descriptions, product briefs, check docs parity, doc links, and viewer coverage."""
    designs_dir = ROOT / "designs"
    for design_toml in sorted(designs_dir.glob("*/design.toml")):
        slug = design_toml.parent.name
        try:
            manifest = tomllib.loads(design_toml.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            errors.append(f"BRIEF_COVERAGE: cannot parse designs/{slug}/design.toml: {exc}")
            continue
        for key in ("title", "summary"):
            if not isinstance(manifest.get(key), str) or not manifest[key].strip():
                errors.append(f"BRIEF_COVERAGE: designs/{slug}/design.toml missing non-empty `{key}`")
        brief = manifest.get("brief")
        if not isinstance(brief, dict):
            errors.append(f"BRIEF_COVERAGE: designs/{slug}/design.toml missing `[brief]` section")
        else:
            for key in ("purpose", "architecture_overview"):
                if not isinstance(brief.get(key), str) or not brief[key].strip():
                    errors.append(f"BRIEF_COVERAGE: designs/{slug}/design.toml missing `brief.{key}`")
            caps = brief.get("key_capabilities")
            if not isinstance(caps, list) or not caps or any(not isinstance(c, str) or not c.strip() for c in caps):
                errors.append(f"BRIEF_COVERAGE: designs/{slug}/design.toml missing `brief.key_capabilities`")
        instances = list(manifest.get("instances", []))
        for rel in manifest.get("includes", []):
            frag = tomllib.loads((design_toml.parent / rel).read_text(encoding="utf-8"))
            instances.extend(frag.get("instances", []))
        for inst in instances:
            if not inst.get("dnp") and not str(inst.get("description") or "").strip():
                errors.append(f"DESC_COVERAGE: {slug} fitted instance `{inst.get('refdes', '?')}` lacks description")

    try:
        cat = json.loads((ROOT / "schemas/check-descriptions.json").read_text(encoding="utf-8"))
        exact, prefixes = cat["checks"], cat["prefixes"]
    except (OSError, ValueError, KeyError) as exc:
        errors.append(f"CHECK_DOCS_PARITY: cannot load schemas/check-descriptions.json: {exc}")
        return

    def has_doc(cid: str) -> bool:
        entry = exact.get(cid)
        if isinstance(entry, dict) and str(entry.get("title", "")).strip() and str(entry.get("description", "")).strip():
            return True
        for prefix, pentry in prefixes.items():
            if cid.startswith(prefix) and isinstance(pentry, dict) and str(pentry.get("title", "")).strip() and str(pentry.get("description", "")).strip():
                return True
        return False

    seen_ids: set[str] = set()
    for rs in sorted((ROOT / "engine/src/verify").rglob("*.rs")):
        for m in re.findall(r'"([A-Z]{2,5}-[A-Z0-9_-]+)"', rs.read_text(encoding="utf-8")):
            if not m.endswith(("-", "/")):
                seen_ids.add(m)
    for manifest_path in sorted((ROOT / "build").glob("*/denominator-manifest.json")):
        try:
            doc = json.loads(manifest_path.read_text(encoding="utf-8"))
            seen_ids.update(doc.get("sets", {}).get("required", []))
        except (OSError, ValueError):
            pass
    for cid in sorted(seen_ids):
        if not has_doc(cid):
            errors.append(f"CHECK_DOCS_PARITY: check `{cid}` lacks title/description in schemas/check-descriptions.json")

    for doc_name in DOC_FILES:
        doc_path = ROOT / doc_name
        if not doc_path.is_file():
            continue
        text = doc_path.read_text(encoding="utf-8")
        for target in MD_LINK_RE.findall(text):
            if "://" in target or target.startswith("mailto:"):
                continue
            if not (doc_path.parent / target).exists():
                errors.append(f"DOC_LINKS: {doc_name} references missing path `{target}`")

    app_js = (ROOT / "viewer/static/app.js").read_text(encoding="utf-8")
    for field in VIEWER_REQUIRED_FIELDS:
        if field not in app_js:
            errors.append(f"VIEWER_COVERAGE: viewer/static/app.js does not render `{field}`")


def main() -> int:
    errors: list[str] = []
    check_files(errors)
    check_diagnostic_parity(errors)
    check_hw_fw_sync(errors)
    check_readability(errors)
    if errors:
        for e in errors:
            print(f"[FAIL] {e}", file=sys.stderr)
        return 1
    print(
        "[PASS] hygiene: <=800 LOC (0 allowlist), 0 engine product leaks, "
        "0 path/secret leaks, 25+52 parity (3-way), 2/2 manifests, 2/2 HW/FW headers synced, "
        "readability (descriptions, briefs, check docs, links, viewer)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
