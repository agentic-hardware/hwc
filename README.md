# `hwc` — End-to-End Agentic Hardware & Software Design Toolchain

`hwc` helps people design their own complete electronic products — hardware and software together — with an AI agent, from first concept through verified schematics, simulations, 3D enclosure fit, firmware, and OS setup.

Built as a single offline pure-Rust binary paired with `ngspice-45` and `sculta`, `hwc` keeps one declarative product description as the single source of truth for both hardware and software outputs.

## Current Scope & Progress

The full project vision spans the complete product lifecycle (`G0–G7`), including bring-up, testing, certification, and sustaining after hardware arrives. **What is in scope right now is all pre-first-order hardware and software work (`G0–G4`) — everything that can be designed, simulated, and verified before ordering physical hardware.**

- **Done today (Stage `G0`):** Verified datasheet catalog (`ComponentTruth` v2 + electrical primitive models + MCU pinmux tables), 4-verb AI-agent MCP loop (`eval`, `inspect`, `tx`, `export`) with atomic copy-on-write rollback, complete netlists and electrical/isolation/RF/thermal checks, paginated A3 KiCad schematics and grouped BOMs, live `ngspice-45` fault simulations with negative controls, watertight 3D CNC enclosure CAD (`sculta`), generated single-source `board_pins.h` headers, Zephyr `.overlay` and Renode `.repl` stubs, host-tested C11 embedded controller safety/boot firmware, and `postmarketOS` / A/B OS image tools.
- **Next before first hardware order (Stages `G1–G4`):** Stock `kicad-cli` schematic ERC and full Zephyr/Renode HIL firmware builds (`G1`), fab stackup acceptance and test-point planning (`G2`), PCB placement, routing, stock `kicad-cli` DRC and 3D field/thermal solvers (`G3`), release pack, human EE sign-off, and first hardware order (`G4`).
- **Post-order roadmap (Stages `G5–G7`):** Physical prototype bring-up (`G5`), regulatory certification and pilot builds (`G6`), launch, OTA, and repairable sustaining (`G7`).

> **PO Status:** **ZERO purchase orders (POs) have been placed.**

## Two Products Proving Generality (`INV-3`)

1. **OpenPhone — Open 5G Privacy Smartphone:** A modern, full Sub-6 5G, open, privacy-focused smartphone with five physical hardware kill switches (cellular, Wi-Fi/BT, microphone, camera, GPS), `TROPIC01` hardware root of trust, mainline Linux (`postmarketOS`), 4,636 mAh battery, and a repairable 11 mm CNC 6061-T6 aluminum chassis. Pre-order engineering currently pairs two verified designs (plus an off-the-shelf compute module note):
   - **Bench Prototype Circuit (`designs/openphone-track-b`):** `6L` FR-4 bring-up board proving power protection, kill-switch isolation, 5G modem path, root of trust, live SPICE fault simulations, and embedded controller firmware before shrinking into a tight pocket PCB. *(Paired with `designs/track-a-som.toml`, an off-the-shelf Radxa CM5 module for early Linux, power, and thermal characterization.)*
   - **Pocket Handset Enclosure & Fit Plan (`designs/openphone-pocket-evt1`):** `74 × 154 × 11.00 mm` watertight 3D CNC aluminum enclosure, `10L 2+6+2` HDI mainboard stackup, battery swell cavity, Sub-6 5G antenna band plan, and thermal budget.
2. **USB-C Isolated Sensor Hub (`designs/reference-usb-pd-sensor-hub`):** A simpler, compact `4L` industrial USB-C PD `5 V / 9 V` sensor controller with a firmware-gated isolated sensor bus (`TPS22918` + `TCA9803`, zero hardware kill switches, no battery, no cellular modem) demonstrating that `hwc` can design completely different electronic products from the exact same engine.

## Architecture

- **`catalog/`:** Shared `ComponentTruth` v2 JSONs, declarative `models.toml` (`DevicePrimitive` electrical semantics), and data-driven `mcu/*.toml` pinmux/AF/EXTI/low-power-wake tables. Zero MPNs or product names live in `engine/src/`.
- **`engine/` (`hwc`):** One pure-Rust binary (`<= 800 LOC` hard limit per file, `0` warnings) replacing dozens of drifting scripts:
  - `verify/{structural,mna,isolation,domains}.rs` — exact Union-Find + dense Gaussian-elimination MNA solver (dual-extreme NTC `1 kΩ`/`42 kΩ`, per-pole SPDT, Zener clamps, kill-switch KCL leakage), bidirectional forward/reverse electrical & causal isolation graph, and catalog-driven MCU/RF/thermal/mechanical checks.
  - `audit/{kicad_pcb,kicad_sch}.rs` — exact oriented-rect PCB copper clearance (incl. NC pads & 16-chord arcs) and paginated A3 (`420 × 297 mm`) schematic bounds/overlap checks.
  - `emit/{kicad,firmware,solvers,summary,values}.rs` — single-`design_sha256` deterministic emission of `DESIGN_SUMMARY.md`, `.net`, `.kicad_dru`, paginated A3 `.kicad_sch` (with human values, datasheet links, and power/ground symbols), commented `board_pins.h`, Zephyr `.overlay`, Renode `.repl`, Elmer `.sif`, stamped `spice/*.cir`, `bom.csv`, consolidated `bom_grouped.csv`, `bom.json`, `denominator-manifest.json`, and `.sculta-meta.json` v1.0.
  - `spice.rs` — parallel live `ngspice-45 -n -b` runner inside auto-deleted temp dirs with structured corner measurement parsing and `@hwc-fault-override` negative controls proving every deck is non-vacuous.
  - `mcp.rs` — exact 4-verb stdio MCP (`eval`, `inspect`, `tx`, `export`, `< 1,000` schema tokens/tool) with atomic CoW rollback.
- **`firmware/`, `software/`, `tests/oracle/`:** C11 ASan/UBSan firmware verification for both products, `postmarketOS` packaging, byte-compatible `OPBN`/`OPEM` A/B boot tools, and an independent Blood `0.0.25` cross-language black-box oracle.

## Quick Start

```sh
make all         # build, test, emit, check, spice, cad, ec-test, sw-test, oracle, hygiene
make check       # verify OpenPhone (bench + pocket enclosure), Sensor Hub, 24/24 mutations + 3/3 invariances
make spice       # run live ngspice-45 on all 5 decks + 5/5 @hwc-fault-override negative controls
make cad         # sculta watertight MCAD check on OpenPhone Pocket Handset (11.00 mm nom / 11.45 mm wc)
make oracle      # independent Blood 0.0.25 black-box contract tests across both products
make serve       # launch the local workbench UI on http://127.0.0.1:8765
make serve-pages # serve the exported static GitHub Pages build locally on http://127.0.0.1:8766
make pages       # export static /hwc/ snapshot to build/site
make pages-check # export and validate build/site against HEAD with scripts/validate_pages.py
```

## Publishing the Workbench (`/hwc/`)

Every push to `main` (and manual `workflow_dispatch`) runs [`.github/workflows/pages.yml`](.github/workflows/pages.yml), which builds `hwc`, installs a SHA-256-verified `sculta` release binary, exports and validates `build/site`, verifies `main` has not moved forward, and deploys `/hwc/` directly via GitHub Actions Pages (`actions/deploy-pages`, `build_type: workflow`, with the `github-pages` environment restricted to `main`).

Run `make serve` to inspect the live local workbench, `make pages` to export `build/site`, `make serve-pages` to preview the exact static GitHub Pages build locally (`http://127.0.0.1:8766`), and `make pages-check` to validate the export (including completeness, file sizes, symlinks, and leak checks) against `HEAD`.

## Start Here by Role

| Role | Best First Stop | Next Commands / Files |
| :--- | :--- | :--- |
| **Product Explorer** | Run `make serve` (or view the published workbench) → OpenPhone & Sensor Hub product vision pages | [PRODUCT.md](PRODUCT.md), [SPEC.md](SPEC.md) |
| **Hardware Creator** | Open `How hwc Works` to see the pre-order workflow from concept to first hardware order | `designs/reference-usb-pd-sensor-hub/`, `make check`, `hwc mcp --stdio` |
| **Electrical / Mechanical Reviewer** | Inspect clickable A3 schematics, grouped BOM, SPICE margins, and the 3D enclosure | `build/openphone-track-b/DESIGN_SUMMARY.md`, `bom_grouped.csv`, `make cad` |
| **Firmware / Software Engineer** | Inspect generated pin headers, decoded I2C timing, and host-tested C11 / A/B OS tools | `build/*/board_pins.h`, `firmware/`, `software/` |
| **AI-Agent / Toolchain Builder** | Explore the 4-verb MCP interface, invariants, and mutation/oracle proofs | [AGENTS.md](AGENTS.md), `engine/src/`, `schemas/check-descriptions.json`, `tests/oracle/` |

## Glossary

| Term | Meaning |
| :--- | :--- |
| **BBM** | Break-before-make: switching one path open before closing the alternate path to prevent bus contention. |
| **CoW** | Copy-on-write: MCP `eval` rolls state back atomically when `strict` verification fails. |
| **DPR** | Dynamic Power Reduction: modem transmit-power backoff triggered under low battery or thermal limits. |
| **EXTI** | External Interrupt controller line on STM32 MCUs (each wake/IRQ pin needs a unique EXTI line). |
| **G0–G7** | Hardware stage gates from architecture freeze (`G0`) and first-order approval (`G4`) through sustaining (`G7`). |
| **HDI** | High-Density Interconnect PCB construction using microvias and fine trace/space rules. |
| **INV-1..3** | Core generality proofs: refdes rename invariance (`INV-1`), denominator completeness (`INV-2`), cross-product generality (`INV-3`). |
| **`I_off`** | Partial-power-down isolation feature preventing back-power leakage when one supply rail is at `0 V`. |
| **MNA** | Modified Nodal Analysis: exact DC linear circuit solver for voltage windows and leakage checks. |
| **O0–O4** | Hardware openness tiers from open RTL/no blobs (`O0`) and public-TRM silicon (`O1`) to blocked NDA/unobtainable (`O3–O4`). |
| **RSS** | Root-Sum-of-Squares statistical stackup tolerance alongside nominal and worst-case sums. |
| **SAR** | Specific Absorption Rate RF exposure limit (`1.6 W/kg` over `1 g` head, `2.0 W/kg` over `10 g` body). |
| **STOP2** | Low-power STM32 sleep mode supporting wake from selected `I2C` or `EXTI` lines. |
| **VIPPO** | Via-in-pad plated over, typically required only on fine-pitch HDI boards. |

## Key Documents

- [PRODUCT.md](PRODUCT.md) — confirmed audiences, purpose, scope boundary, and product truths
- [AGENTS.md](AGENTS.md) — non-negotiable invariants and verification commands
- [METHODOLOGY.md](METHODOLOGY.md) — `L0–L4` general-purpose agentic hardware design method
- [SPEC.md](SPEC.md) — locked specifications for OpenPhone and USB-C Isolated Sensor Hub
- [CONTRACT.md](CONTRACT.md) — `sculta-core` protocol, exit codes `0/1/2/3`, and `25+52` diagnostic registry
