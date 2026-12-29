# Design System — Hardware Journal (`hwc`)

This document records the shipped visual system for the `hwc` workbench and product showcase (`viewer/static/`). Product truth lives in [PRODUCT.md](PRODUCT.md).

## Aesthetic Thesis

An approachable, sunlit **Hardware Journal** that treats electronics and firmware engineering as calm, readable narrative paired directly with live technical plates — avoiding both dark neon circuit clichés and cramped boxed dashboard grids.

## Palette & Functional Color Roles

Color commits at full page scale and carries strict functional meaning instead of ornament:

| Token | Value | Role |
| :--- | :--- | :--- |
| `--paper` | `#F5EFE6` | Uncoated warm sand page ground and header canvas |
| `--paper-alt` | `#EFE7DA` | Subtle secondary surface (callouts, table group bands) |
| `--plate` | `#FCF9F4` | Elevated editorial plates, diagram frames, sidebar rail |
| `--surface` | `#FFFFFF` | High-contrast data tables, inspectors, and technical drawings |
| `--ink` | `#1E1B16` | Espresso-charcoal primary text and headings |
| `--ink-2` | `#544D42` | Secondary reading copy (`>= 6.9:1` on `--paper`) |
| `--ink-3` | `#635B4E` | Quiet metadata and table sub-labels (`>= 5.6:1` on `--paper`) |
| `--rule` | `#D9CFC0` | Gentle horizontal dividers and plate outlines |
| `--rule-strong` | `#8F8473` | Control borders, sliders, and diagram lines |
| `--cobalt` | `#1B4D89` | Interactive links, active navigation, primary CTAs, logic/next stages (`G1–G3`) |
| `--cobalt-dark` | `#143A68` | Hover state for cobalt primary actions and links |
| `--cobalt-tint` | `#EDF3FA` | Active sidebar item and selected schematic/table row fill |
| `--terra` | `#B84A27` | Physical privacy kill switches, honest pre-order dot, secondary link underline, `G4` order line |
| `--terra-text` | `#963A1D` | High-contrast terracotta text (`>= 5.6:1` on `--paper`) |
| `--terra-tint` | `#FBF1ED` | Kill-switch pills and software-output diagram fill |
| `--pass` | `#236B42` | Verified Stage `G0` passes and hardware-output diagram accents |
| `--pass-tint` / `--pass-line` | `#E6F0E9` / `#B5D2BE` | Clean status chip and passed-stage accents |
| `--warn` / `--warn-tint` | `#92400E` / `#FDF5E6` | Non-blocking warnings and unverified snapshot alerts |
| `--fault` / `--fault-tint` | `#991B1B` / `#FDECEC` | Hard design-rule failures and error notices |

## Typography (Self-Hosted, CSP `'self'`)

All fonts ship as local variable WOFF2 files in `viewer/static/fonts/` and load cleanly under `default-src 'self'` at both `/` and `/hwc/`:

- **Display & section headings (`--serif`):** `Source Serif 4` (weights `400–600`, normal + italic, tight `-0.02em` to `-0.025em` tracking, balanced headings).
- **Body, controls & tables (`--sans`):** `Source Sans 3` (weights `400–700`, base `15.5px / 1.6`, tabular numerals on metrics and tables).
- **Code, nets, refdes & measurements (`--mono`):** System monospace (`ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`) reserved strictly for technical identifiers and code — never decorative labels.

## Layout & Spacing Rhythm

- **Editorial container (`.editorial`):** Centered `max-width: 1120px`, generous vertical bands (`margin-top: 64px; padding-top: 44px; border-top: 1px solid var(--rule)`).
- **Pathway rows (`.pathway-list`):** Open horizontal hairline-separated rows (three columns on desktop, stacked on tablet/mobile) giving equal weight to all five audiences without a boxed card grid.
- **Alternating showcases (`.showcase`):** Asymmetric two-column product bands pairing plain-language narrative and inline spec lines with framed product concept art and real CAD/schematic thumbnails.
- **Engineering workspace:** Full-width interactive tabs (`A3 Schematics`, `3D Enclosure & Fit`, `Power & Privacy`, `Parts & BOM`, `Firmware & SPICE`, `Checks & Files`) inherit the same palette, typography, and calm border language.
- **Header:** Single-row `64px` top bar (`hwc`, `Overview`, `OpenPhone`, `Sensor Hub`, `How hwc Works`, optional external links, evaluation chip/button). Wraps gracefully below `1000px` and fits all four nav links cleanly at `390px`.

## Illustrative Media & Honesty Rules

- **Authored vector diagrams (`viewer/static/graphics.js`):** Pure DOM/SVG builders (never `innerHTML`) for the `G0–G7` Hardware+Software stage rail, single-source HW↔SW flow, OpenPhone's 5 physical privacy kill switches, and live SPICE margin summaries.
- **Envisioned concept imagery (`viewer/static/assets/`):** `openphone-vision.png` and `sensor-hub-vision.png` depict envisioned products harmonized with `#F5EFE6` paper daylight. Every appearance carries an explicit caption noting hardware has not yet been ordered or manufactured (`ZERO_POS_PLACED`).
- **Real engineering artifacts:** Paired directly with `sculta` 3D renders (`iso.png`, `quad.png`, `blueprint.svg`, `enclosure.glb`) and generated A3 schematic SVGs.

## Accessibility & Motion

- Skip link, landmark `<nav>`/`<main>`, `aria-current` navigation states, keyboard tablist/schematic/3D controls, `aria-live` status announcements, `>= 4.5:1` body contrast, themed `::selection` / focus rings / scrollbars, and `prefers-reduced-motion: reduce` support.
- Zero external runtime scripts, fonts, CDNs, or frontend build steps.
