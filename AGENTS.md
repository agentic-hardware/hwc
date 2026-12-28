# `hwc` Repository Instructions (`elegant-v3`)

General-purpose agentic hardware compiler, verifier, KiCad/SPICE/MCAD orchestrator, and 4-verb MCP engine (`engine/` → `hwc`), validated by two distinct products: **OpenPhone** (`designs/openphone-track-b`, `designs/openphone-pocket-evt1`) and **Reference USB-PD Sensor Hub** (`designs/reference-usb-pd-sensor-hub`).

## Non-Negotiable Invariants

- **Strict `<= 800 LOC` ceiling:** Every `.rs`, `.py`, `.c`, `.h`, `.sh`, `.blood`, `.overlay`, `.cir`, and `.sculta` file stays `<= 800` lines with **zero allowlist** (`scripts/check_hygiene.py`).
- **`ZERO_PRODUCT_LEAK` in `engine/src/`:** Never embed product names, board names, refdes literals, or MPN strings in `engine/src/`. Put all electrical semantics in `catalog/models.toml` and MCU tables in `catalog/mcu/*.toml`. Keep `INV-1` (uniform refdes alpha-rename), `INV-2` (denominator completeness), and `INV-3` (cross-product generality) passing.
- **Exact contract parity:** `25/25` `DiagnosticCode` variants and `52/52` registered subcodes (`CONTRACT.md` §4 ↔ `schemas/verifier-report.schema.json` ↔ `engine/src/contract/diagnostic.rs`), silent-when-clean JSON, exit codes `0/1/2/3`, `.sculta-meta.json` v1.0 (`{refdes, bbox_mm, layer}` only).
- **Single-source HW/FW sync:** Edit `designs/*/`, run `make emit`, and copy `build/openphone-track-b/board_pins.h` → `firmware/openphone-ec/include/ec_board_pins.h` and `build/reference-usb-pd-sensor-hub/board_pins.h` → `firmware/sensor-hub-mcu/include/hub_board_pins.h`. `make hygiene` fails on drift.
- **Offline Rust deps:** Keep `engine/Cargo.toml` limited to `clap`, `serde`, `serde_json`, `sha2`, `toml`. Never add `pkgs.ngspice` to `flake.nix` under the pinned `flake.lock` rev; `hwc spice` resolves the cached `/nix/store/*-ngspice-*/bin/ngspice` automatically.
- **Signed commits & PO lock:** Prefix `git commit` with `SSH_AUTH_SOCK="$HOME/.1password/agent.sock"` (signed commits); never push without explicit request. **ZERO POs PLACED** until Track B clears `G4`.

## Verification Commands

```sh
make all      # build, test, emit, check, spice, cad, ec-test, sw-test, oracle, hygiene
make build    # nix develop: cargo fmt --check && clippy --all-targets -- -D warnings && build
make test     # nix develop: cargo test
make emit     # hwc emit Track B & Sensor Hub + audit-kicad (.net & all A3 .kicad_sch)
make check    # hwc check (3 designs), solve-pinmux (2 MCUs), mutate (24/24 + 3/3)
make spice    # hwc spice --verify-controls (5 live ngspice-45 decks + 5 negative controls)
make cad      # sculta eval --scene --strict --critique --json designs/openphone-pocket-evt1/enclosure.sculta
make ec-test  # C11 ASan/UBSan tests for openphone-ec (mock & prod) + sensor-hub-mcu
make sw-test  # python3 -m unittest software/ab/test_ab.py
make oracle   # ~/.blood/bin/blood check && lint && test in tests/oracle/
make hygiene  # scripts/check_hygiene.py
```

## Safe Probing

- Never run `sculta-mcp --version` (blocks on stdio); use `sculta --version`.
- Never leak personal paths, hostnames, private IPs, or secrets. Keep `.raw`/`.log` out of the repo.
