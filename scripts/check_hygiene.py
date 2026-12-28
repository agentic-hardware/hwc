#!/usr/bin/env python3
"""Repository hygiene gate.

Checks: <=800 LOC (zero allowlist), no product names in engine/src, no path or
secret leaks, exact 25+52 diagnostic parity, and byte-exact HW/FW header sync.
"""

from __future__ import annotations

import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAX_LOC = 800
CODE_EXTS = {".rs", ".py", ".c", ".h", ".sh", ".blood", ".overlay", ".cir", ".sculta"}
# Local caches only. `.direnv` holds machine paths created by `.envrc`.
IGNORE_DIRS = {".git", "__pycache__", ".t3", ".agents", ".venv", ".direnv"}
IGNORE_REL_DIRS = {"build", "engine/target"}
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

LEAK_PATTERNS = [
    (re.compile(r"/Users/[A-Za-z0-9._-]+/"), "personal macOS home path"),
    (re.compile(r"/home/[A-Za-z0-9._-]+/"), "personal Linux home path"),
    (re.compile(r"\b192\.168\.\d{1,3}\.\d{1,3}\b"), "private RFC1918 192.168.x.x address"),
    (re.compile(r"\b10\.\d{1,3}\.\d{1,3}\.\d{1,3}\b"), "private RFC1918 10.x.x.x address"),
    (re.compile(r"\b172\.(1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3}\b"), "private RFC1918 172.16-31.x.x address"),
    (re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"), "private key block"),
    (re.compile(r"\bghp_[A-Za-z0-9]{20,}\b"), "GitHub token"),
    (re.compile(r"\bgithub_pat_[A-Za-z0-9_]{20,}\b"), "fine-grained GitHub token"),
    (re.compile(r"\bsk-ant-[A-Za-z0-9_-]{10,}"), "Anthropic API secret key"),
    (re.compile(r"\bsk-(?:proj-[A-Za-z0-9_-]{20,}|[A-Za-z0-9]{20,})"), "API secret key"),
    (re.compile(r"\bAKIA[0-9A-Z]{16}\b"), "AWS access key ID"),
]
PLACEHOLDER_RE = re.compile(r"""\bmpn\s*=\s*["'](TBD|PLACEHOLDER|GENERIC|UNKNOWN|TODO)""", re.I)

HEADER_SYNC = (
    ("build/openphone-track-b/board_pins.h", "firmware/openphone-ec/include/ec_board_pins.h"),
    ("build/reference-usb-pd-sensor-hub/board_pins.h", "firmware/sensor-hub-mcu/include/hub_board_pins.h"),
)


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
            if name not in IGNORE_DIRS and path.is_file():
                yield path


def scan_file_leaks(path: Path, rel: str, errors: list[str]) -> None:
    """Stream the file in chunks; a NUL-stripped view also catches UTF-16 text."""
    seen: set[str] = set()
    is_design_toml = rel.startswith("designs/") and path.suffix == ".toml"
    prev = b""
    try:
        with path.open("rb") as fh:
            while chunk := fh.read(CHUNK_SIZE):
                buf = prev + chunk
                texts = [buf.decode("utf-8", errors="ignore")]
                if b"\x00" in buf:
                    texts.append(buf.replace(b"\x00", b"").decode("utf-8", errors="ignore"))
                for text in texts:
                    for pat, desc in LEAK_PATTERNS:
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


def check_product_leaks(path: Path, rel: str, errors: list[str]) -> None:
    text = path.read_text(encoding="utf-8", errors="replace")
    for lineno, line in enumerate(text.splitlines(), 1):
        if m := PRODUCT_RE.search(line):
            errors.append(f"ZERO_PRODUCT_LEAK: {rel}:{lineno} contains `{m.group(0)}`")


def check_files(errors: list[str]) -> None:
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
            check_product_leaks(path, rel, errors)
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
    compare_sets("subcode/code pairs CONTRACT.md vs diagnostic.rs", set(contract_rows), set(rust_rows), errors)
    for name, code in contract_rows:
        if code not in schema_codes:
            errors.append(f"PARITY: subcode `{name}` maps to unknown code `{code}`")


def check_hw_fw_sync(errors: list[str]) -> None:
    for emitted_rel, committed_rel in HEADER_SYNC:
        emitted, committed = ROOT / emitted_rel, ROOT / committed_rel
        if not emitted.is_file():
            errors.append(f"HW_FW_SYNC: {emitted_rel} missing (run `make emit` first)")
        elif not committed.is_file():
            errors.append(f"HW_FW_SYNC: {committed_rel} missing")
        elif emitted.read_bytes() != committed.read_bytes():
            errors.append(f"HW_FW_SYNC: {committed_rel} drifted from {emitted_rel}")


def main() -> int:
    errors: list[str] = []
    check_files(errors)
    check_diagnostic_parity(errors)
    check_hw_fw_sync(errors)
    if errors:
        for e in errors:
            print(f"[FAIL] {e}", file=sys.stderr)
        return 1
    print(
        "[PASS] hygiene: <=800 LOC (0 allowlist), 0 engine product leaks, "
        "0 path/secret leaks, 25+52 parity, 2/2 HW/FW headers synced"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
