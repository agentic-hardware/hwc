"use strict";
/* Authored technical vector diagrams for hwc. Pure DOM/SVG nodes — never innerHTML. */

window.HWC_GRAPHICS = (() => {
  const SVG_NS = "http://www.w3.org/2000/svg";
  function mk(tag, props, kids, isSvg) {
    const el = isSvg ? document.createElementNS(SVG_NS, tag) : document.createElement(tag);
    for (const [k, v] of Object.entries(props || {})) {
      if (v === null || v === undefined || v === false) continue;
      if (k === "style") Object.entries(v).forEach(([sk, sv]) => el.style.setProperty(sk, sv));
      else el.setAttribute(k, v === true ? "" : v);
    }
    for (const kid of kids.flat(Infinity)) {
      if (kid !== null && kid !== undefined && kid !== false) el.append(kid);
    }
    return el;
  }
  const el = (t, p, ...k) => mk(t, p, k, false);
  const svg = (t, p, ...k) => mk(t, p, k, true);

  /** Continuous horizontal stage rail marking Stage G0 status today, G1-G4 next before first order, G5-G7 beyond. */
  function journeyDiagram({ passedCount = 0, requiredCount = 0, allPassed = true, unavailable = false, noOrders = true, compact = false } = {}) {
    const isUnavailable = unavailable || requiredCount <= 0;
    const isOk = !isUnavailable && allPassed;
    const g0State = isUnavailable ? "warn" : isOk ? "done" : "fail";
    const g0Sub = isUnavailable ? "Not checked" : isOk ? "Done today" : "Checks failing";
    const stages = [
      { id: "G0", label: "Concept & verify", sub: g0Sub, x: 168, state: g0State },
      { id: "G1", label: "ERC & HIL FW", sub: "Next", x: 294, state: "next" },
      { id: "G2", label: "Fab & DFT", sub: "Pre-order", x: 420, state: "next" },
      { id: "G3", label: "Layout & DRC", sub: "Pre-order", x: 546, state: "next" },
      { id: "G4", label: "First order", sub: "PO gate", x: 668, state: "gate" },
      { id: "G5", label: "Bring-up", sub: "Post-order", x: 806, state: "later" },
      { id: "G6", label: "Cert & pilot", sub: "Post-order", x: 924, state: "later" },
      { id: "G7", label: "Launch & repair", sub: "Sustaining", x: 1044, state: "later" },
    ];
    const strokeOf = { done: "#236B42", warn: "#92400E", fail: "#991B1B", next: "#1B4D89", gate: "#B84A27", later: "#8F8473" };
    const textOf = { done: "#236B42", warn: "#92400E", fail: "#991B1B", next: "#1B4D89", gate: "#963A1D", later: "#635B4E" };
    const fillOf = { done: "#E6F0E9", warn: "#FDF5E6", fail: "#FDECEC", next: "#EDF3FA", gate: "#FBF1ED", later: "#EFE7DA" };
    const g0Word = isUnavailable ? "not yet checked" : isOk ? "complete today" : "failing checks";
    const diagram = svg("svg", {
      class: "journey-svg",
      viewBox: "0 0 1120 264",
      role: "img",
      "aria-label": `Hardware and software lifecycle from Stage G0 through G7. Stage G0 is ${g0Word}; G1 through G4 are next before the first hardware order; G5 through G7 are future post-order stages.`,
    },
    svg("rect", { x: 18, y: 14, width: 700, height: 214, rx: 10, fill: "#FCF9F4", stroke: "#D9CFC0", "stroke-width": 1.2 }),
    svg("text", { x: 36, y: 38, fill: "#1B4D89", "font-size": 12.5, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, "Active scope: pre-first-order hardware & software (G0–G4)"),
    svg("rect", { x: 744, y: 14, width: 358, height: 214, rx: 10, fill: "#F3EDE2", stroke: "#D9CFC0", "stroke-width": 1.2, "stroke-dasharray": "5 4" }),
    svg("text", { x: 762, y: 38, fill: "#635B4E", "font-size": 12.5, "font-weight": 600, "font-family": "Source Sans 3, sans-serif" }, "Long-term roadmap post-order (G5–G7)"),
    svg("text", { x: 36, y: 126, fill: "#544D42", "font-size": 12.5, "font-weight": 650, "font-family": "Source Sans 3, sans-serif" }, "Hardware"),
    svg("text", { x: 36, y: 174, fill: "#544D42", "font-size": 12.5, "font-weight": 650, "font-family": "Source Sans 3, sans-serif" }, "Software"),
    svg("path", { d: "M168 122 L1044 122", stroke: "#D9CFC0", "stroke-width": 4, "stroke-linecap": "round" }),
    svg("path", { d: "M168 170 L1044 170", stroke: "#D9CFC0", "stroke-width": 4, "stroke-linecap": "round" }),
    svg("path", { d: "M168 122 L222 122", stroke: strokeOf[g0State], "stroke-width": 4, "stroke-linecap": "round" }),
    svg("path", { d: "M168 170 L222 170", stroke: strokeOf[g0State], "stroke-width": 4, "stroke-linecap": "round" }),
    svg("line", { x1: 731, y1: 52, x2: 731, y2: 224, stroke: "#B84A27", "stroke-width": 1.6, "stroke-dasharray": "4 4" }),
    svg("text", { x: 731, y: 248, "text-anchor": "middle", fill: "#963A1D", "font-size": 12, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, "First hardware order line"),
    stages.map((st) => svg("g", null,
      svg("line", { x1: st.x, y1: 122, x2: st.x, y2: 170, stroke: strokeOf[st.state], "stroke-width": st.state === g0State ? 3 : 1.5, "stroke-dasharray": st.state === "later" ? "3 3" : null }),
      svg("circle", { cx: st.x, cy: 122, r: st.state === g0State ? 11.5 : 8.5, fill: fillOf[st.state], stroke: strokeOf[st.state], "stroke-width": 2.4 }),
      svg("circle", { cx: st.x, cy: 170, r: st.state === g0State ? 11.5 : 8.5, fill: fillOf[st.state], stroke: strokeOf[st.state], "stroke-width": 2.4 }),
      st.state === "done" && svg("path", { d: `M${st.x - 4.5} 122 l3 3 l5.5 -6 M${st.x - 4.5} 170 l3 3 l5.5 -6`, fill: "none", stroke: "#236B42", "stroke-width": 2.1, "stroke-linecap": "round", "stroke-linejoin": "round" }),
      st.state === "fail" && svg("path", { d: `M${st.x - 3.5} 118.5 l7 7 M${st.x + 3.5} 118.5 l-7 7 M${st.x - 3.5} 166.5 l7 7 M${st.x + 3.5} 166.5 l-7 7`, fill: "none", stroke: "#991B1B", "stroke-width": 2.1, "stroke-linecap": "round" }),
      st.state === "warn" && svg("path", { d: `M${st.x} 117.5 v5.5 M${st.x} 126 v.2 M${st.x} 165.5 v5.5 M${st.x} 174 v.2`, fill: "none", stroke: "#92400E", "stroke-width": 2.1, "stroke-linecap": "round" }),
      svg("text", { x: st.x, y: 70, "text-anchor": "middle", fill: textOf[st.state], "font-size": 13.5, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, st.id),
      svg("text", { x: st.x, y: 88, "text-anchor": "middle", fill: "#1E1B16", "font-size": 12, "font-weight": 600, "font-family": "Source Sans 3, sans-serif" }, st.label),
      svg("text", { x: st.x, y: 207, "text-anchor": "middle", fill: textOf[st.state], "font-size": 12, "font-weight": st.state === g0State ? 700 : 500, "font-family": "Source Sans 3, sans-serif" }, st.sub))));
    const checkText = isUnavailable
      ? "Stage G0 check counts are unavailable right now. Run make check locally to verify."
      : isOk
        ? `${passedCount} of ${requiredCount} required Stage G0 checks pass across all designs.`
        : `Stage G0 is failing (${passedCount} of ${requiredCount} required checks pass). Fix failures before continuing.`;
    const g0Heading = isUnavailable ? "Stage G0 · Checks unavailable" : isOk ? "Done today · Stage G0" : "Needs fixes · Stage G0";
    const orderSentence = noOrders
      ? "Zero physical hardware has been ordered yet."
      : "Check design files for current purchase-order status.";
    if (compact) return el("div", { class: "journey-wrap", tabindex: "0", role: "region", "aria-label": "Product lifecycle stages diagram" }, diagram);
    return el("div", null,
      el("div", { class: "journey-wrap", tabindex: "0", role: "region", "aria-label": "Product lifecycle stages diagram" }, diagram),
      el("div", { class: "journey-summary" },
        el("div", { class: `stage-col${isUnavailable ? " is-warn" : isOk ? "" : " is-fault"}` },
          el("h3", null, g0Heading),
          el("p", null, `${checkText} ${orderSentence}`),
          el("ul", null,
            el("li", null, "Verified parts catalog, AI-agent MCP loop & atomic undo"),
            el("li", null, "Full circuits, A3 schematics, grouped BOM & datasheet links"),
            el("li", null, "Live ngspice fault simulations & watertight 3D enclosure"),
            el("li", null, "C pin headers, Zephyr overlay, C11 tests & A/B OS tools"))),
        el("div", { class: "stage-col is-next" },
          el("h3", null, "Next before first order · Stages G1–G4"),
          el("p", null, "Complete hardware and software work you can finish before spending money on boards."),
          el("ul", null,
            el("li", null, "G1: Stock KiCad ERC, full Zephyr build & Renode HIL"),
            el("li", null, "G2: Board factory stackup & probe/test-point plan"),
            el("li", null, "G3: PCB layout, routing, DRC & 3D field/thermal solvers"),
            el("li", null, "G4: Frozen release pack, human EE sign-off & first order"))),
        el("div", { class: "stage-col is-later" },
          el("h3", null, "Beyond first order · Stages G5–G7"),
          el("p", null, "Full product lifecycle once prototype hardware arrives in the lab."),
          el("ul", null,
            el("li", null, "G5: Smoke-free bring-up, fault injection & SMU leakage tests"),
            el("li", null, "G6: Safety/radio certification, pilot build & reliability"),
            el("li", null, "G7: Shipping, OTA updates, spares & long-term repair")))));
  }

  /** Single-source HW <-> SW compilation flow driven by an AI agent over MCP. */
  function coDesignFlowDiagram() {
    const box = (x, y, w, h, title, lines, stroke, fill) => svg("g", null,
      svg("rect", { x, y, width: w, height: h, rx: 8, fill, stroke, "stroke-width": 1.6 }),
      svg("text", { x: x + 16, y: y + 26, fill: stroke === "#D9CFC0" ? "#1E1B16" : stroke, "font-size": 14, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, title),
      lines.map((line, i) => svg("text", { x: x + 16, y: y + 48 + i * 20, fill: "#544D42", "font-size": 12.5, "font-family": "Source Sans 3, sans-serif" }, line)));
    const diagram = svg("svg", {
      viewBox: "0 0 980 280",
      role: "img",
      "aria-label": "One declarative product design and component catalog feed hwc and an AI agent over MCP, compiling deterministically into matching hardware outputs and software outputs.",
    },
    box(16, 28, 224, 98, "1. Your Product Design", ["Plain TOML files describing", "parts, nets, power limits,", "enclosure & safety rules"], "#1E1B16", "#FCF9F4"),
    box(16, 152, 224, 98, "2. Verified Part Catalog", ["Datasheet pin maps, electrical", "models, MCU pinmux tables", "& errata provenance"], "#1E1B16", "#FCF9F4"),
    box(336, 52, 240, 174, "hwc Engine + AI Agent", ["4-verb MCP: eval, inspect,", "tx, export (with instant undo)", "", "Exact DC/MNA, isolation,", "pinmux, RF & thermal checks", "One shared design SHA-256"], "#1B4D89", "#EDF3FA"),
    box(668, 18, 294, 114, "Hardware Outputs", ["Paginated A3 KiCad schematics", "Netlist (.net) & rules (.kicad_dru)", "Grouped BOM + datasheet links", "ngspice decks & 3D sculta CAD"], "#236B42", "#E6F0E9"),
    box(668, 150, 294, 114, "Software Outputs", ["Generated C pin headers (board_pins.h)", "Zephyr devicetree (.overlay)", "Renode simulator stub (.repl)", "C11 safety tests & A/B OS tools"], "#963A1D", "#FBF1ED"),
    svg("path", { d: "M240 77 L286 77 L286 118 L334 118", fill: "none", stroke: "#1B4D89", "stroke-width": 2 }),
    svg("path", { d: "M240 201 L286 201 L286 160 L334 160", fill: "none", stroke: "#1B4D89", "stroke-width": 2 }),
    svg("path", { d: "M576 114 L622 114 L622 75 L666 75", fill: "none", stroke: "#236B42", "stroke-width": 2 }),
    svg("path", { d: "M576 164 L622 164 L622 207 L666 207", fill: "none", stroke: "#B84A27", "stroke-width": 2 }),
    svg("polygon", { points: "330,113 338,118 330,123", fill: "#1B4D89" }),
    svg("polygon", { points: "330,155 338,160 330,165", fill: "#1B4D89" }),
    svg("polygon", { points: "662,70 670,75 662,80", fill: "#236B42" }),
    svg("polygon", { points: "662,202 670,207 662,212", fill: "#B84A27" }));
    return el("figure", { class: "diagram-plate", tabindex: "0", role: "region", "aria-label": "Hardware and software co-design flow diagram" },
      diagram,
      el("figcaption", { class: "diagram-caption" }, "One product description compiles both hardware and software artifacts under a single design hash, so pin maps and firmware cannot silently drift apart."));
  }

  /** OpenPhone's 5 physical privacy kill switches diagram. */
  function killSwitchDiagram() {
    const items = [
      ["Cellular 5G", "Cuts 3.8 V modem & USB", "No DMA to processor"],
      ["Wi-Fi & Bluetooth", "Cuts 3.3 V wireless rail", "Isolated off-state"],
      ["Microphone", "Cuts 1.8 V mic bias rail", "Physically silent"],
      ["Camera", "Cuts 3.3 V camera rail", "Physically dark"],
      ["GPS / GNSS", "Cuts 3.3 V receiver rail", "Zero tracking"],
    ];
    const diagram = svg("svg", {
      viewBox: "0 0 980 286",
      role: "img",
      "aria-label": "Diagram showing five physical slide switches interrupting power and crossing signals between OpenPhone's trusted core and the cellular, Wi-Fi, microphone, camera, and GPS domains with leakage at or below 50 microamps.",
    },
    svg("rect", { x: 18, y: 24, width: 196, height: 238, rx: 10, fill: "#EDF3FA", stroke: "#1B4D89", "stroke-width": 1.6 }),
    svg("text", { x: 116, y: 112, "text-anchor": "middle", fill: "#1B4D89", "font-size": 15, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, "Trusted Core"),
    svg("text", { x: 116, y: 136, "text-anchor": "middle", fill: "#1E1B16", "font-size": 12.5, "font-family": "Source Sans 3, sans-serif" }, "Power, RK3588S,"),
    svg("text", { x: 116, y: 154, "text-anchor": "middle", fill: "#1E1B16", "font-size": 12.5, "font-family": "Source Sans 3, sans-serif" }, "STM32U585 & TROPIC01"),
    svg("text", { x: 116, y: 182, "text-anchor": "middle", fill: "#544D42", "font-size": 12, "font-family": "Source Sans 3, sans-serif" }, "Software cannot flip"),
    svg("text", { x: 116, y: 198, "text-anchor": "middle", fill: "#544D42", "font-size": 12, "font-family": "Source Sans 3, sans-serif" }, "a cut switch back on"),
    items.map(([name, desc, note], i) => {
      const y = 32 + i * 48;
      return svg("g", null,
        svg("line", { x1: 214, y1: y + 18, x2: 304, y2: y + 18, stroke: "#1E1B16", "stroke-width": 2 }),
        svg("rect", { x: 304, y: y + 4, width: 120, height: 28, rx: 14, fill: "#FBF1ED", stroke: "#B84A27", "stroke-width": 1.8 }),
        svg("circle", { cx: 324, cy: y + 18, r: 8, fill: "#B84A27" }),
        svg("text", { x: 374, y: y + 22, "text-anchor": "middle", fill: "#963A1D", "font-size": 12, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, "Physical cut"),
        svg("line", { x1: 424, y1: y + 18, x2: 492, y2: y + 18, stroke: "#8F8473", "stroke-width": 1.8, "stroke-dasharray": "5 4" }),
        svg("rect", { x: 492, y: y, width: 472, height: 36, rx: 6, fill: "#FCF9F4", stroke: "#D9CFC0", "stroke-width": 1.3 }),
        svg("text", { x: 508, y: y + 22, fill: "#1E1B16", "font-size": 13.5, "font-weight": 700, "font-family": "Source Sans 3, sans-serif" }, name),
        svg("text", { x: 646, y: y + 22, fill: "#544D42", "font-size": 12.2, "font-family": "Source Sans 3, sans-serif" }, desc),
        svg("text", { x: 948, y: y + 22, "text-anchor": "end", fill: "#236B42", "font-size": 12, "font-weight": 600, "font-family": "Source Sans 3, sans-serif" }, note));
    }));
    return el("figure", { class: "diagram-plate", tabindex: "0", role: "region", "aria-label": "Physical privacy kill switches diagram" },
      diagram,
      el("figcaption", { class: "diagram-caption" }, "Each slide switch cuts the supply rail and isolates crossing signals. Verified by exact DC leakage math (<= 50 µA off-state) and live ngspice simulation."));
  }

  /** Visual summary cards rendered from live g0_evidence.json SPICE measurements. */
  function spiceMarginVisual(g0Evidence, slug) {
    const entry = g0Evidence?.spice?.designs?.[slug];
    if (!entry || !Array.isArray(entry.decks) || !entry.decks.length) return null;
    const cards = entry.decks.map((d) => {
      const m0 = d.measurements?.[0];
      const metricPairs = m0 ? Object.entries(m0.metrics || {}).slice(0, 3).map(([k, v]) => `${k}: ${v}`) : [];
      const ctrl = d.control;
      return el("div", { class: "margin-card" },
        el("h3", { class: "mono" }, d.deck.replace(/\.cir$/, "")),
        el("div", { class: "margin-val", style: { color: d.passed ? "var(--pass)" : "var(--fault)" } },
          d.passed ? "Passed" : "Failed"),
        metricPairs.length > 0 && el("p", { class: "margin-meta mono" }, metricPairs.join(" · ")),
        ctrl && el("p", { class: "margin-meta" },
          `Fault control (${ctrl.fault_override}): `,
          el("strong", { style: { color: ctrl.caught ? "var(--pass)" : "var(--fault)" } }, ctrl.caught ? "caught" : "missed")));
    });
    return el("section", { class: "block" },
      el("h2", null, "SPICE simulation results & fault controls"),
      el("div", { class: "spice-margins" }, cards));
  }

  return { journeyDiagram, coDesignFlowDiagram, killSwitchDiagram, spiceMarginVisual };
})();
