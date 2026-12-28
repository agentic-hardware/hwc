# Agentic Hardware Engineering Methodology (`L0–L4` / `G0–G7`)

`hwc` turns lessons from earlier `cellphone-greenfield` iterations (`main` and `elegant-v2`) into a repeatable, product-agnostic design methodology.

## 1. Layered Verification Stack (`L0 → L4`)

| Layer | Responsibility | Artifacts / Tools |
| :---: | :--- | :--- |
| **L0** | Declarative truth & catalog | `designs/<product>/*.toml`, `catalog/truths/*.component-truth.json`, `catalog/models.toml`, `catalog/mcu/*.toml` |
| **L1-emit** | Single-hash deterministic synthesis | `hwc emit`: `.net`, `.kicad_dru`, paginated A3 `.kicad_sch`, `board_pins.h`, `.overlay`, `.repl`, `.sif`, stamped `spice/*.cir`, BOM, `.sculta-meta.json` v1.0 |
| **L2** | Fast static, MNA, causal & CAD checks (`< 2 s`) | `hwc check` (`structural`, `mna`, `isolation`, `domains`), `hwc audit-kicad` (`.net`, `.kicad_pcb`, A3 `.kicad_sch`), `hwc solve-pinmux` |
| **L3** | Native continuum physics & SIL | `hwc spice --verify-controls` (`ngspice-45`), `sculta` watertight MCAD, C11 ASan/UBSan firmware tests, Blood `0.0.25` black-box oracle (plus remote `kicad-cli`, `Elmer`, `openEMS`, `Renode` at `G1/G3`) |
| **L4** | Dual-track cross-provider audit | Fresh read-only Critic + Challenger running real CLI mutations in `/tmp` |

## 2. Core Principles

1. **Product-Agnostic Engine:** Every MPN electrical primitive lives in `catalog/models.toml` and every MCU pinmux table lives in `catalog/mcu/*.toml`. `engine/src/` knows only roles, domains, electrical primitives, and graph topology (`ZERO_PRODUCT_LEAK` + `INV-1..3`).
2. **Do Not Reimplement SPICE in Heuristic Rust:** Rust handles exact structural invariants, linear/active-set MNA DC checks, bidirectional causal isolation, and KiCad geometry. Multi-corner transient switching, surge clamping, and Middlebrook loop stability run natively in `ngspice-45` via `hwc spice --verify-controls`.
3. **Independent Denominator Ownership:** Every gate emits a `DenominatorManifest` partitioning `{required, checked, passed, failed, waived, unknown}`. Clean requires `required > 0`, `checked > 0`, `failed == 0`, `unknown == 0`, and all waivers expiring strictly after `gate_id`.
4. **Non-Vacuous Proofs:** Mutation suites (`24/24` + `3/3`) only count once baseline connectivity (`0` single-pin nets, `0` NC nets), voltage windows, and canonical ground continuity pass independently. Every SPICE deck ships a `@hwc-fault-override` proving it fails when degraded.
5. **Dual-Track Verdict & Literal 3-Round Hard Breaker:** Report findings separately under **`[Product-Design/FW]`** and **`[Tooling/Verifier]`**. Synthetic mutations using out-of-catalog parts or minor internal heuristic boundaries are `P2`/`P3` non-blocking follow-ups. Stop immediately when both tracks reach `0 P0 | 0 P1`, and **never exceed 3 review rounds** without pausing for human escalation.

## 3. Stage Gates (`G0 → G7`)

| Gate | Focus | Exit Criteria |
| :---: | :--- | :--- |
| **G0** | Architecture & Denominator Freeze | Locked specs, `ComponentTruth` v2 catalog, `hwc check` + `mutate`, `hwc spice --verify-controls`, watertight `sculta`, `ZERO POs PLACED`. |
| **G1** | Pre-Silicon Schematic & FW | Stock `kicad-cli` ERC + extracted `.net`, `dtbs_check`, Zephyr `west build`, MCU Renode HIL. |
| **G2** | Fab Acceptance & Physical DFT | UL 94 V-0 stackup acceptance, vendor STEPs, test-point/Kelvin/SMU-link map. |
| **G3** | Native Layout & Physics Sign-Off | Stock `kicad-cli` DRC, `hwc audit-kicad` (`0` NC-pad bridges), `Elmer`, `openEMS`, `scikit-rf`. |
| **G4** | Release Pack & PO Gate | Single-hash bundle, stock lock, independent human EE + layout + leadership sign-offs. |
| **G5** | `EVT` Bring-Up | Smoke-free ordered power-up, `20 V` fault injection, `45 °C` NTC cutoff, guarded `<= 50 µA` SMU kill-switch test. |
| **G6** | `DVT` / `PVT` / `MP` | Reliability, UL/IEC 62368-1, IEC 62133-2/UN 38.3, FCC/ISED/RED, SAR/HAC, PTCRB/GCF, MES/key ceremony, ECO lock. |
| **G7** | Launch & Sustaining | `UN 3481` shipping, Day-0 OTA, 5–7 yr CVE cadence, Right-to-Repair spares/LTB, RMA loop. |
