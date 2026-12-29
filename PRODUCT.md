# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Five equal-weight audiences visit the `hwc` workbench:

1. **Product Explorers:** People curious about what **OpenPhone** (a modern, full Sub-6 5G, open, privacy-focused smartphone) and the **USB-C Isolated Sensor Hub** are envisioned to be as finished products — clear product story, envisioned concept visuals alongside real 3D CAD renders, privacy guarantees, target specs, and honest pre-order status.
2. **Hardware Creators:** Makers and engineers who want to use `hwc` together with an AI agent to design their own electronic hardware and software from scratch before ordering physical boards.
3. **Electrical & Mechanical Reviewers:** Engineers inspecting clickable A3 schematics, net tracing, grouped bills of materials (BOMs) with datasheet links, power trees, kill-switch isolation, live `ngspice-45` simulations with negative controls, PCB stackups, and watertight 3D enclosure geometry.
4. **Firmware & Software Engineers:** Developers reviewing single-source generated C pin headers (`board_pins.h`), STM32 pinmux and I2C timing calculations, Zephyr `.overlay` and Renode `.repl` stubs, host-tested C11 embedded controller safety/boot code, and `postmarketOS` / A/B OS image tools.
5. **AI-Agent & Toolchain Builders:** Developers connecting agents to the 4-verb stdio Model Context Protocol (MCP) server (`eval`, `inspect`, `tx`, `export`) with atomic copy-on-write rollback, extending the component catalog, and reviewing mutation and cross-language oracle generality proofs (`INV-1..3`).

## Product Purpose

`hwc` is an end-to-end, AI-agent-assisted hardware and software design system built so people can design their own complete electronic products from scratch — from first concept through pre-order engineering, prototype bring-up, testing, and sustaining development.

- **Current active scope (Phase 1 — Pre-First-Order Hardware & Software):** Everything in both hardware and software that can be designed, compiled, simulated, and verified before ordering the first physical hardware (Stages G0–G4). Stages G5–G7 (physical bring-up, regulatory certification, pilot/launch, and repairable sustaining) remain on the longer-term roadmap beyond the first hardware order.
- **What is done today (Stage G0):** Architecture freeze, verified datasheet component catalog (`ComponentTruth` v2, electrical primitive models, MCU pinmux tables), 4-verb MCP loop with atomic rollback, full circuit netlists and static/MNA/isolation/RF/thermal checks, paginated A3 KiCad schematics and grouped BOMs, live `ngspice-45` analog/fault decks with negative controls, watertight 3D CNC enclosure CAD (`sculta`), generated single-source `board_pins.h` headers, Zephyr/Renode stubs, C11 ASan/UBSan safety/boot firmware tests, and `postmarketOS` / A/B boot image tools.
- **Next before ordering hardware (Stages G1–G4):** Stock `kicad-cli` schematic ERC and full Zephyr/Renode HIL firmware builds (G1), fab stackup acceptance and test-point plan (G2), PCB placement, routing, stock `kicad-cli` DRC and 3D field/thermal solvers (G3), release pack, human EE sign-off, and first hardware order (G4). **Zero purchase orders have been placed.**

Success means any of the five audiences immediately understands what `hwc` helps you build, what is done versus still ahead before ordering hardware, and what the two sample products are envisioned to become.

## Positioning

Unlike PCB-only validators or static spec viewers, `hwc` treats one declarative product description as the single source of truth for both hardware (KiCad schematics, netlists, design rules, BOM, `ngspice` decks, 3D enclosure keepouts) and software (C pin headers, Zephyr overlays, Renode models, firmware tests, A/B boot images), driven safely by AI agents through atomic rollback checks and verified non-vacuous negative controls.

## Operating Context

- Served locally via `make serve` (`viewer/server.py`, live re-evaluation against `./engine/target/debug/hwc`) and exported as a static snapshot for GitHub Pages (`/hwc/`, `viewer/export_static.py` + `scripts/validate_pages.py`).
- Strict Content Security Policy (`default-src 'self'`, zero external CDNs, fonts, or scripts). Every asset works cleanly under both `/` and `/hwc/`.
- Self-hosted assets only; zero external runtime dependencies or frontend build frameworks.

## Capabilities and Constraints

- **Two unified sample products (keeping all directory paths, `design_id`s, URL slugs, and API JSON routes unchanged):**
  - **OpenPhone** — Modern, full Sub-6 5G, open, privacy-focused smartphone with 5 physical hardware kill switches (cellular, Wi-Fi/BT, microphone, camera, GPS), `TROPIC01` hardware root of trust, mainline Linux (`postmarketOS`), 4,636 mAh battery, and repairable 11 mm CNC 6061-T6 aluminum chassis. Currently pairs two pre-order engineering designs (`openphone-track-b`: **OpenPhone — Bench Prototype Circuit**, 6L FR-4 bring-up carrier + `designs/track-a-som.toml` Radxa CM5 evaluation module; and `openphone-pocket-evt1`: **OpenPhone — Pocket Handset Enclosure & Fit Plan**, 10L HDI stackup + watertight 3D CNC enclosure).
  - **USB-C Isolated Sensor Hub** (`reference-usb-pd-sensor-hub`) — Compact 4L industrial USB-C PD sensor controller with firmware-gated isolation (zero kill switches, battery, or cellular modem) proving cross-product generality (`INV-3`).
- **Repository invariants:** Every `.rs`, `.py`, `.c`, `.h`, `.sh`, `.blood`, `.overlay`, `.cir`, and `.sculta` file stays `<= 800` lines with zero allowlist (`scripts/check_hygiene.py`); zero personal paths, hostnames, private IPs, or secrets anywhere; `viewer/static/app.js` renders all 9 `VIEWER_REQUIRED_FIELDS` (`sequencing_edges`, `high_speed_buses`, `clocks`, `boot_policy`, `debug_policy`, `fpc_routes`, `assembly_steps`, `battery_cavity`, `brief`); all dynamic text rendered as DOM text nodes (never `innerHTML`).
- **Honesty invariant:** Zero hardware has been ordered or manufactured (`ZERO_POS_PLACED`). All envisioned concept illustrations must be explicitly captioned as envisioned product concepts, never photographs of built hardware.

## Brand Commitments

- Write in ISO 24495-1:2023 plain language using self-descriptive product names instead of cryptic internal codenames.
- Approachable, pleasant, less compact, and less gridded out: natural flowing editorial hierarchy with illustrative visuals and graphics rather than rigid boxed card grids.
- Equal opening weight across the five confirmed audiences, including readers curious about the envisioned finished products.

## Evidence on Hand

- Watertight 3D CAD assets exported by `sculta` for OpenPhone Pocket Handset Enclosure (`api/mcad/pocket/iso.png`, `quad.png`, `blueprint.svg`, `enclosure.glb`).
- Deterministic paginated A3 schematic SVGs for OpenPhone Bench Prototype Circuit (10 child sheets + root) and USB-C Isolated Sensor Hub (4 child sheets + root).
- Live/snapshot Stage G0 verification evidence (`api/g0_evidence.json`: `24/24` mutations + `3/3` invariances, `5/5` live `ngspice-45` decks + `5/5` negative controls, C11 ASan/UBSan firmware tests, A/B boot image tests).
- Real BOM, grouped BOM, datasheet links, pinmux, I2C timing, power trees, stackups, and thermal/RF specs (`designs/*/`, `build/*/`).
- Firmware and OS software (`firmware/openphone-ec/`, `firmware/sensor-hub-mcu/`, `software/ab/`, `software/pmos/device-openphone-v1/`).
- **Absences (do not fabricate):** No physical prototypes, PCBs, or enclosures have been manufactured or photographed. No customer quotes, user counts, pricing tiers, or certification test passes exist. Concept images represent envisioned products only.

## Product Principles

1. **End-to-end honesty:** Make clear both the full design-to-product goal and the exact pre-order Stage G0 boundary completed today — with zero hardware ordered yet.
2. **Product before plumbing:** Let visitors understand OpenPhone and the USB-C Sensor Hub as real, approachable products before diving into internal file paths or codenames.
3. **One source of truth across HW & SW:** Always show hardware and software artifacts side by side as outputs of the same design.
4. **Evidence you can inspect:** Pair plain-language explanations and clean diagrams directly with clickable schematics, real BOMs, live SPICE corners, and 3D CAD geometry.
5. **Natural flow over dense grids:** Give ideas room to breathe with clear hierarchy, generous spacing, and purposeful graphics.
