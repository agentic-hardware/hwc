---
version: 1
slug: "viewer-static-index-html"
primary_target: "viewer/static/index.html"
related_targets: []
---

# Surface Brief — `viewer/static/index.html`

- **Scope:** Full `hwc` workbench & product showcase (`Overview`, unified `OpenPhone`, `USB-C Isolated Sensor Hub`, `How hwc Works`), served locally via `make serve` and exported statically to `/hwc/`.
- **Mode:** Persuade (landing and product vision openers) shifting cleanly to Operate/Read inside interactive engineering tabs (`A3 Schematics`, `Power & Privacy Switches`, `Parts & BOM`, `Firmware, Pinmux & SPICE`, `3D Enclosure`, `Checks & Files`).
- **Audiences (equal weight):** Product Explorers, Hardware Creators, Electrical & Mechanical Reviewers, Firmware & Software Engineers, AI-Agent & Toolchain Builders.
- **Job:** Make immediately clear that `hwc` enables end-to-end AI-agent-assisted hardware and software design from scratch; show honestly what is done today (Stage G0) vs. next before first hardware order (G1–G4) vs. later roadmap (G5–G7); unify OpenPhone as one product; and let visitors inspect real artifacts effortlessly.
- **Constraints:** Zero external CDNs (`default-src 'self'`), self-hosted WOFF2 fonts & PNG assets, zero `innerHTML`, `<= 800 LOC` per code file, zero personal paths, all existing directory/URL slugs preserved, explicit "envisioned concept — not yet manufactured" captions on concept art, `ZERO_POS_PLACED` honesty.

## Direction contract

- **THESIS:** An approachable independent hardware engineering journal that treats electronics design as readable narrative paired directly with live technical plates — refusing both dark neon circuit clichés and cramped boxed dashboard grids.
- **OWN-WORLD:** Uncoated warm sand paper (`#F5EFE6`) and cream plates (`#FCF9F4`) with espresso-charcoal ink (`#1E1B16`), warm taupe rules (`#D9CFC0`), blueprint-cobalt (`#1B4D89`) for interactive links/logic/next stages, solder-terracotta (`#B84A27`) for physical privacy switches and honest pre-order notes, and pine-green (`#236B42`) for verified Stage G0 passes; set in `Source Serif 4` display headings and `Source Sans 3` reading text with tabular numerals.
- **STORY:** Visitors grasp the end-to-end hardware-and-software mission, see where Stage G0 stands today (zero hardware ordered), pick any of the five equal-weight pathways, explore OpenPhone and the USB-C Isolated Sensor Hub as real envisioned products backed by clickable schematics, SPICE margins, 3D CAD, and C/OS code, and learn how to run `hwc` locally.
- **FIRST VIEWPORT:** Single-row journal header (`hwc`, `Overview`, `OpenPhone`, `Sensor Hub`, `How hwc Works`, external links, G0 status pill) over an open asymmetric hero: `Source Serif 4` headline, plain-language lead, cobalt primary action (`Explore OpenPhone`), terracotta-underlined secondary action (`How to design your own`), honest pre-order note beside a framed `OpenPhone` visual/evidence plate, anchored by the continuous horizontal G0-to-G7 stage rail across the lower fold.
- **FORM:** Hardware Journal (ordered-list position 5, assigned; raised by five declined challengers: persistent stage rail, strict functional color, interactive path highlighting, decisive scale contrast, and generous full-width bands), `seed:11c5cc76f67df72c`.
- **FINISH:** "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
