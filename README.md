# `hwc` — General-Purpose Agentic Hardware Design Toolchain (`elegant-v3`)

`hwc` is a single-binary, product-agnostic hardware compiler, static/MNA verifier, KiCad PCB/A3-schematic auditor, live `ngspice-45` runner, and 4-verb `sculta-core` MCP server designed to let agents build complex electronic products reliably, correctly, and efficiently.

Two distinct electronic products in this repo prove cross-product generality (`INV-3`):

1. **OpenPhone (`designs/openphone-track-b`, `designs/openphone-pocket-evt1`):** Open, secure, Full-Performance Sub-6 5G smartphone proof of concept (`6L` conventional FR-4 carrier + `10L 2+6+2` HDI pocket handset enclosure). It owns all 5 physical hardware kill switches (baseband, Wi-Fi, microphone, camera, GNSS).
2. **Reference USB-PD Sensor Hub (`designs/reference-usb-pd-sensor-hub`):** Non-phone `4L` industrial USB-C PD 9 V sensor hub with a firmware-gated isolated sensor bus (`TPS22918` + `TCA9803`, zero hardware kill switches), eFuse/Zener OVP, and `STM32U575RIT6` controller.

> **PO Status:** **ZERO purchase orders (POs) have been placed.** Track A is screened as `BSP_POWER_THERMAL_ONLY`; Track B awaits `G1–G4` layout, stock `kicad-cli` DRC, HIL, fab, and human sign-offs before any PO.

## Architecture

- **`catalog/`:** Shared `ComponentTruth` v2 JSONs, declarative `models.toml` (`DevicePrimitive` electrical semantics), and data-driven `mcu/*.toml` pinmux/AF/EXTI/low-power-wake tables. Zero MPNs or product names live in `engine/src/`.
- **`engine/` (`hwc`):** One pure-Rust binary (`<= 650 LOC` target per module, `0` warnings) replacing dozens of drifting scripts:
  - `verify/{structural,mna,isolation,domains}.rs` — exact Union-Find + dense Gaussian-elimination MNA solver (dual-extreme NTC `1 kΩ`/`42 kΩ`, per-pole SPDT, Zener clamps, kill-switch KCL leakage), bidirectional forward/reverse electrical & causal isolation graph, and catalog-driven MCU/RF/thermal/mechanical checks.
  - `audit/{kicad_pcb,kicad_sch}.rs` — exact oriented-rect PCB copper clearance (incl. NC pads & 16-chord arcs) and paginated A3 (`420 × 297 mm`) schematic bounds/overlap checks.
  - `emit/{kicad,firmware,solvers}.rs` — single-`design_sha256` deterministic emission of `.net`, `.kicad_dru`, hierarchical A3 `.kicad_sch`, `board_pins.h`, Zephyr `.overlay`, Renode `.repl`, Elmer `.sif`, stamped `spice/*.cir`, BOM, `denominator-manifest.json`, and `.sculta-meta.json` v1.0.
  - `spice.rs` — parallel live `ngspice-45 -n -b` runner inside auto-deleted temp dirs with `@hwc-fault-override` negative controls proving every deck is non-vacuous.
  - `mcp.rs` — exact 4-verb stdio MCP (`eval`, `inspect`, `tx`, `export`, `< 1,000` schema tokens/tool) with atomic CoW rollback.
- **`firmware/`, `software/`, `tests/oracle/`:** C11 ASan/UBSan firmware verification for both products, byte-compatible `OPBN`/`OPEM` A/B boot tools, and an independent Blood `0.0.25` cross-language black-box oracle.

## Quick Start

```sh
make all         # build, test, emit, check, spice, cad, ec-test, sw-test, oracle, hygiene
make check       # verify OpenPhone Track B, Pocket EVT1, Sensor Hub, 24/24 mutations + 3/3 invariances
make spice       # run live ngspice-45 on all 5 decks + 5/5 @hwc-fault-override negative controls
make cad         # sculta watertight MCAD check on Pocket EVT1 (11.00 mm nom / 11.45 mm wc)
make oracle      # independent Blood 0.0.25 black-box contract tests across both products
make serve       # launch the local workbench UI on http://127.0.0.1:8765
make pages       # export static /hwc/ snapshot to build/site
make pages-check # export and validate build/site against HEAD with scripts/validate_pages.py
```

## Publishing the Workbench (`/hwc/`)

Every push to `main` (and manual `workflow_dispatch`) runs [`.github/workflows/pages.yml`](.github/workflows/pages.yml), which builds `hwc`, installs a SHA-256-verified `sculta` release binary, exports and validates `build/site`, verifies `main` has not moved forward, and deploys `/hwc/` directly via GitHub Actions Pages (`actions/deploy-pages`, `build_type: workflow`, with the `github-pages` environment restricted to `main`).

Run `make serve` to inspect the workbench locally, `make pages` to export `build/site`, and `make pages-check` to validate the export (including completeness, file sizes, symlinks, and leak checks) against `HEAD`. You only need to edit `agentic-hardware/agentic-hardware.github.io` if you want to refresh the landing-page commit hash or summary table.

## Key Documents

- [AGENTS.md](AGENTS.md) — non-negotiable invariants and verification commands
- [METHODOLOGY.md](METHODOLOGY.md) — `L0–L4` general-purpose agentic hardware design method
- [SPEC.md](SPEC.md) — locked specifications for OpenPhone and Reference Sensor Hub
- [CONTRACT.md](CONTRACT.md) — `sculta-core` protocol, exit codes `0/1/2/3`, and `25+52` diagnostic registry
