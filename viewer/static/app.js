"use strict";
/* Hardware design workbench. No dependencies. All page text is set as text nodes, never as HTML. */

/* Set by static-meta.js and index.html in an exported site. Without them, this page talks to viewer/server.py. */
const STATIC_META = window.HWC_STATIC || null;
const IS_STATIC = Boolean(STATIC_META) || document.documentElement.dataset.hwcMode === "static";

const NAV_ITEMS = [
  ["overview", "Overview"],
  ["openphone-track-b", "Track B"],
  ["openphone-pocket-evt1", "Pocket EVT1"],
  ["reference-usb-pd-sensor-hub", "Sensor Hub"],
  ["toolchain", "How hwc Works"],
];
const PRODUCT_SLUGS = new Set(["openphone-track-b", "openphone-pocket-evt1", "reference-usb-pd-sensor-hub"]);
const ENVELOPE_SLUGS = new Set(["openphone-pocket-evt1"]);
const NAMES = {
  overview: "Overview",
  compare: "Overview",
  toolchain: "How hwc Works",
  "openphone-track-b": "OpenPhone Track B Carrier",
  "openphone-pocket-evt1": "OpenPhone Pocket EVT1",
  "reference-usb-pd-sensor-hub": "Reference USB-PD Sensor Hub",
};
const TRUST_SCOPE_PLAIN = {
  BSP_POWER_THERMAL_ONLY: "Bring-up board: power, thermal, and OS only (boot flash stays on CM5)",
  FULL_SUB6_5G_CHIP_DOWN_TARGET: "Handheld target: full verified boot planned for chip-down layout",
  REFERENCE_DESIGN_NON_PHONE: "Non-phone reference board proving cross-product generality",
};
const SECTIONS = [
  ["overview", "Overview & Checks", "list"],
  ["schematics", "A3 Schematics", "sheet"],
  ["power", "Power & Isolation", "power"],
  ["bom", "BOM & Parts", "table"],
  ["firmware", "Pinmux, SPICE & 3D", "chip"],
  ["files", "Files", "file"],
];
const ENVELOPE_SECTIONS = [
  ["overview", "Overview & Checks", "list", "overview", ""],
  ["power", "Power & Isolation", "power", "power", ""],
  ["bom", "BOM & Parts", "table", "bom", ""],
  ["firmware/3d", "3D Enclosure", "chip", "firmware", "3d"],
  ["files", "Files", "file", "files", ""],
];
const FULL_SECTIONS = SECTIONS.map(([id, name, glyph]) => [id, name, glyph, id, ""]);
const GLOSSARY = [
  ["Stage gates (G0–G4)", "Five review checkpoints from early design freeze (G0) through board layout (G1–G3) and permission to order parts (G4)."],
  ["Full circuit vs. envelope", "A full circuit design accounts for every pin of every part, including pins deliberately left unconnected. An envelope design checks printed circuit board (PCB) size, thickness, heat, radios, and 3D fit before wiring starts."],
  ["Physical kill switch", "A slide switch that cuts power to a camera, microphone, or radio directly in hardware, so software cannot silently turn it back on."],
  ["Openness tiers (O0–O4)", "Rates how open a chip is: O0 is open hardware, O1 has public docs and open drivers, O2 allows closed firmware files, and O3–O4 are blocked."],
  ["SPICE & negative control", "Circuit simulation run in ngspice. Every simulation ships a deliberate fault case that must fail, proving the simulation detects the planted fault."],
  ["Pinmux & interrupts (EXTI)", "Maps chip pins to functions like I2C or buttons. Each interrupt button or wake signal needs its own unused EXTI line."],
  ["DC circuit solver (MNA)", "Exact math that checks steady voltages, resistor dividers, and tiny off-state leakage currents before anything is built."],
  ["Model Context Protocol (MCP) server", "A standard local interface that lets AI coding agents run hwc checks, inspect results, undo bad edits, and export files safely."],
];
const GATES = [
  ["G0", "Architecture and check list frozen"],
  ["G1", "Schematic rule checks and firmware builds"],
  ["G2", "Board factory acceptance and test points"],
  ["G3", "Layout and physics sign-off"],
  ["G4", "Release pack and purchase approval"],
];
const CHECK_GROUPS = {
  NET: "Netlist", PWR: "Power", SEC: "Security", KS: "Kill switches", FW: "Firmware", RF: "Radio", MEC: "Mechanics",
  SPICE: "SPICE", BATT: "Battery safety", CAT: "Catalog", DFM: "Board manufacture", PD: "USB Power Delivery",
  STR: "Structure", THM: "Thermal", ENV: "Envelope",
};
const OPENNESS = {
  O0: "Open hardware, no closed firmware", O1: "Closed chip, public manual, open driver", O2: "Closed firmware file allowed",
  O3: "Blocked", O4: "Blocked",
};
const BARRIERS = {
  ovp: "Overvoltage", uvp: "Undervoltage", ocp: "Overcurrent", ntc_cutoff: "Hot battery charge cutoff",
  secondary_protector: "Second battery protector", usb_pd_ovp_clamp: "USB overvoltage clamp",
};
const ICONS = {
  check: "M3 8.5l3.2 3.2L13 5", x: "M4 4l8 8M12 4l-8 8", alert: "M8 2.5L14.5 13.5h-13zM8 6.5v3.5M8 11.9v.1",
  clock: "M8 14A6 6 0 108 2a6 6 0 000 12zM8 5v3.2l2 1.3", minus: "M3.5 8h9", plus: "M3.5 8h9M8 3.5v9",
  fit: "M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10", reset: "M3 8a5 5 0 105-5H4M6.2.8L4 3l2.2 2.2",
  download: "M8 2v8M4.8 7L8 10.2 11.2 7M2.5 13.5h11", busy: "M8 2a6 6 0 106 6", up: "M4 10l4-4 4 4", down: "M4 6l4 4 4-4",
  list: "M6 4h8M6 8h8M6 12h8M2.5 4h.1M2.5 8h.1M2.5 12h.1", sheet: "M2 3h12v10H2zM5 6h3v4H5zM8 8h3.5",
  power: "M9 1.8L3.5 9H8l-1 5.2L12.5 7H8z", table: "M2 3h12v10H2zM2 6.4h12M2 9.7h12M6 3v10",
  chip: "M4.5 4.5h7v7h-7zM6.5 4.5v-2M9.5 4.5v-2M6.5 13.5v-2M9.5 13.5v-2M4.5 6.5h-2M4.5 9.5h-2M13.5 6.5h-2M13.5 9.5h-2",
  file: "M3.5 2h6l3 3v9h-9zM9.5 2v3h3",
};
const SVG_NS = "http://www.w3.org/2000/svg";

/* DOM helpers */
function put(el, props, kids) {
  for (const [key, value] of Object.entries(props || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (key.startsWith("on")) el.addEventListener(key.slice(2), value);
    else if (key === "style") Object.entries(value).forEach(([k, v]) => el.style.setProperty(k, v));
    else el.setAttribute(key, value === true ? "" : value);
  }
  for (const kid of kids.flat(Infinity)) if (kid !== null && kid !== undefined && kid !== false) el.append(kid);
  return el;
}
const h = (tag, props, ...kids) => put(document.createElement(tag), props, kids);
const s = (tag, props, ...kids) => put(document.createElementNS(SVG_NS, tag), props, kids);
const $ = (id) => document.getElementById(id);
const icon = (name) => s("svg", { class: "icon", viewBox: "0 0 16 16", "aria-hidden": "true" }, s("path", { d: ICONS[name] }));
const fmt = (v, digits = 2) => (v === null || v === undefined ? "" : Number(v).toLocaleString("en-US", { maximumFractionDigits: digits }));
const usd = (v) => `$${Number(v).toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 4 })}`;
const total2 = (v) => `$${Number(v).toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
const words = (v) => String(v ?? "").replaceAll("_", " ");
const unit = (u) => (u === "degC" ? "\u00b0C" : u);
const byNatural = (a, b) => String(a ?? "").localeCompare(String(b ?? ""), "en", { numeric: true });
const say = (text) => { $("live").textContent = text; };

const STATUS = { passed: ["pass", "check", "Passed"], failed: ["fault", "x", "Failed"], waived: ["warn", "alert", "Waived"], unknown: ["warn", "alert", "Unknown"] };
function mark(kind, text) {
  const name = { pass: "check", warn: "alert", fault: "x", none: "minus", pending: "clock" }[kind];
  return h("span", { class: kind === "pending" ? "warn" : kind }, icon(name), text);
}
const yesNo = (v) => (v ? "Yes" : "No");
function notice(kind, ...kids) {
  return h("div", { class: `notice is-${kind}`, role: kind === "fault" ? "alert" : null }, mark(kind, ""), h("div", null, ...kids));
}
const block = (title, lead, ...kids) => h("section", { class: "block" }, h("h2", null, title), lead && h("p", { class: "lead" }, lead), ...kids);
const facts = (rows) => h("dl", { class: "facts" }, rows.filter((r) => r[1] !== null && r[1] !== undefined && r[1] !== "")
  .map(([k, v]) => [h("dt", null, k), h("dd", null, v)]));

/** Table from column specs: {label, cell(row), num, mono, sort(row)}. */
function table(columns, rows, { caption, tall, empty, onrow, selected, cls } = {}) {
  let order = null;
  const body = h("tbody");
  const draw = () => {
    const list = order ? [...rows].sort((a, b) => {
      const [x, y] = [order.col.sort(a), order.col.sort(b)];
      return (typeof x === "number" && typeof y === "number" ? x - y : byNatural(x, y)) * order.dir;
    }) : rows;
    body.replaceChildren(...list.map((row) => {
      const tr = h("tr", { class: onrow && "is-link", "aria-selected": selected && String(selected(row)) },
        columns.map((c, i) => h(i === 0 ? "th" : "td", { scope: i === 0 && "row", class: [c.num && "num", c.mono && "mono"].filter(Boolean).join(" ") || null }, c.cell(row))));
      if (onrow) tr.addEventListener("click", (e) => { if (!e.target.closest("button,a")) onrow(row, tr); });
      return tr;
    }));
    if (!list.length) body.append(h("tr", null, h("td", { colspan: columns.length, class: "empty" }, empty || "Nothing to show.")));
  };
  const heads = columns.map((c) => {
    const th = h("th", { scope: "col", class: c.num && "num" });
    if (!c.sort) { th.append(c.label); return th; }
    const arrow = h("span");
    th.append(h("button", { class: "sort", type: "button", onclick: () => {
      order = { col: c, dir: order?.col === c ? -order.dir : 1 };
      heads.forEach((other) => { other.removeAttribute("aria-sort"); other.querySelector(".sort span")?.replaceChildren(); });
      th.setAttribute("aria-sort", order.dir > 0 ? "ascending" : "descending");
      arrow.replaceChildren(icon(order.dir > 0 ? "up" : "down"));
      draw();
    } }, c.label, arrow));
    return th;
  });
  draw();
  const box = h("div", { class: `scroll${tall ? " tall" : ""}`, tabindex: "0", role: "region", "aria-label": caption },
    h("table", { class: cls }, h("thead", null, h("tr", null, heads)), body));
  box.setRows = (next) => { rows = next; draw(); };
  return box;
}

function tabs(label, items, current, onpick) {
  const buttons = items.map(([id, text, count]) => h("button", {
    type: "button", role: "tab", "aria-selected": String(id === current), tabindex: id === current ? "0" : "-1", "data-tab": id,
    onclick: () => { bar.select(id); onpick(id); },
  }, text, count !== undefined && h("span", { class: "count" }, ` ${count}`)));
  const bar = h("div", { class: "tabs", role: "tablist", "aria-label": label, onkeydown: (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    const next = buttons[(buttons.indexOf(document.activeElement) + step + buttons.length) % buttons.length];
    next.focus(); next.click(); e.preventDefault();
  } }, buttons);
  bar.select = (id) => buttons.forEach((b) => {
    b.setAttribute("aria-selected", String(b.dataset.tab === id));
    b.tabIndex = b.dataset.tab === id ? 0 : -1;
  });
  return bar;
}
function choose(label, options, value, onchange) {
  return h("label", { class: "field" }, label, h("select", { onchange: (e) => onchange(e.target.value) },
    options.map(([v, text]) => h("option", { value: v, selected: v === value }, text))));
}

/* Data */
const cache = new Map();
async function request(url, options) {
  let response;
  try { response = await fetch(url, options); } catch { throw new Error(IS_STATIC ? "The file could not be downloaded. Check your connection, then try again." : "The workbench server does not answer. Start it with `make serve`, then try again."); }
  if (!response.ok) {
    const body = await response.json().catch(() => ({}));
    throw new Error(body.error || `The server answered with status ${response.status}.`);
  }
  return response;
}
async function getJson(url) {
  if (!cache.has(url)) cache.set(url, request(url).then((r) => r.json()).catch((e) => { cache.delete(url); throw e; }));
  return cache.get(url);
}
/* All addresses are relative, so the page works at `/` and in a subfolder. */
const apiJsonUrl = (path) => `api/${path}${IS_STATIC ? ".json" : ""}`;
const encodePath = (path) => path.split("/").map(encodeURIComponent).join("/");
const staticFilePath = (path) => path.split("/").map((p) => encodeURIComponent(p.startsWith(".") ? `_dot_${p.slice(1)}` : p)).join("/");
function artifactUrl(slug, path, { isDesign = false, download = false } = {}) {
  if (IS_STATIC) return `files/${slug}/${isDesign ? "design" : "build"}/${staticFilePath(path)}`;
  const query = [isDesign && "src=design", download && "download"].filter(Boolean).join("&");
  return `api/design/${slug}/artifact/${encodePath(path)}${query && `?${query}`}`;
}
/** A link to another site. Anything but http(s) becomes plain text. */
const webLink = (url, ...kids) => h(/^https?:\/\//.test(url) ? "a" : "span", { href: /^https?:\/\//.test(url) && url }, ...kids);

/* Routing: #/overview, #/compare, #/glossary, #/toolchain/<anchor>, #/<product>/<section>/<detail>?net=..&part=.. */
function safeDecode(part) {
  try { return decodeURIComponent(part); } catch { return null; }
}
function route() {
  const [path, query] = location.hash.replace(/^#\/?/, "").split("?");
  const parts = path.split("/").map(safeDecode);
  const params = new URLSearchParams(query || "");
  if (parts.some((p) => p === null)) return { view: "overview", section: "", detail: "", anchor: "", params };
  const [rawView, section, detail] = parts;
  if (rawView === "toolchain") {
    return { view: "toolchain", section: "", detail: section || "", anchor: section ? `tc-${section}` : "", params };
  }
  if (!rawView || rawView === "overview") return { view: "overview", section: "", detail: "", anchor: "", params };
  if (rawView === "compare") return { view: "overview", section: "", detail: "", anchor: "compare-section", params };
  if (rawView === "glossary") return { view: "overview", section: "", detail: "", anchor: "glossary", params };
  if (!PRODUCT_SLUGS.has(rawView)) return { view: "overview", section: "", detail: "", anchor: "", params };
  const validSection = SECTIONS.some((x) => x[0] === section) ? section : "overview";
  if (validSection === "firmware" && detail === "files") {
    return { view: rawView, section: "files", detail: "", anchor: "", params };
  }
  return { view: rawView, section: validSection, detail: detail || "", anchor: "", params };
}
function href(view, section, detail, params) {
  if (view === "overview") return "#/overview";
  if (view === "compare") return "#/compare";
  if (view === "glossary") return "#/glossary";
  if (view === "toolchain") return `#/toolchain${section ? `/${encodeURIComponent(section)}` : ""}`;
  const query = new URLSearchParams(Object.entries(params || {}).filter(([, v]) => v)).toString();
  return `#/${view}/${section || "overview"}${detail ? `/${encodeURIComponent(detail)}` : ""}${query ? `?${query}` : ""}`;
}
function renderSidebar(r, isEnvelope) {
  if (!PRODUCT_SLUGS.has(r.view)) {
    $("sections").hidden = true;
    $("sections").replaceChildren();
    return;
  }
  const items = isEnvelope ? ENVELOPE_SECTIONS : FULL_SECTIONS;
  $("sections").hidden = false;
  $("sections").replaceChildren(...items.map(([, name, glyph, sec, det]) => {
    const active = r.section === sec && (!det || r.detail === det || (sec === "firmware" && !r.detail && det === "3d"));
    return h("a", { href: href(r.view, sec, det), "aria-current": active && "page" }, icon(glyph), name);
  }));
}
let drawing = 0;
let cleanup = null;
async function render() {
  const r = route();
  const turn = ++drawing;
  cleanup?.(); cleanup = null;
  $("products").replaceChildren(...NAV_ITEMS.map(([id, name]) => h("a", {
    href: href(id, id === r.view ? r.section : ""),
    "aria-current": id === r.view && "page",
  }, name)));
  renderSidebar(r, ENVELOPE_SLUGS.has(r.view));
  document.title = `${NAMES[r.view] || "Overview"} | hwc — Hardware design workbench`;
  showChip(r.view);
  const main = $("main");
  main.replaceChildren(h("div", { class: "skeleton", "aria-label": "Loading" }, [40, 72, 65, 80, 58, 76].map((w) => h("i", { style: { width: `${w}%` } }))));
  try {
    const isProduct = PRODUCT_SLUGS.has(r.view);
    const data = await getJson(apiJsonUrl(isProduct ? `design/${r.view}` : "designs"));
    if (turn !== drawing) return;
    if (isProduct) renderSidebar(r, data.manifest?.mode === "envelope");
    const page = r.view === "overview" ? overviewLanding(data)
      : r.view === "toolchain" ? toolchainPage(data)
      : { overview, schematics, power, bom, firmware, files: filesPage }[r.section](data, r);
    main.replaceChildren(...[page].flat(Infinity).filter(Boolean));
    if (r.anchor) document.getElementById(r.anchor)?.scrollIntoView({ block: "start" });
    else main.scrollTop = 0;
    refreshEvidenceSlots();
    main.dispatchEvent(new Event("shown"));
  } catch (error) {
    if (turn !== drawing) return;
    main.replaceChildren(h("h1", null, "This page could not be loaded"),
      notice("fault", h("p", null, error.message), h("button", { class: "button", type: "button", onclick: render }, icon("reset"), "Try again")));
  }
}
const title = (d, text, lead) => [h("h1", null, text), h("p", { class: "lead" }, lead),
  d.artifacts_stale && notice("warn", "The files in ", h("code", null, `build/${d.slug}`), " are older than the design. Run ", h("code", null, "make emit"), " to update them.")];

/* Overview landing page (serves all 4 personas without clutter) */
function overviewLanding(data) {
  const slugs = data.designs.map((d) => d.slug);
  const value = (v) => (v === null || v === undefined ? h("span", { class: "muted" }, "None") : Array.isArray(v) ? (v.length ? v.map((x) => h("div", null, x)) : h("span", { class: "muted" }, "None")) : String(v));
  const grid = (rows, caption) => {
    let last = null;
    return h("div", { class: "scroll", tabindex: "0", role: "region", "aria-label": caption }, h("table", { class: "matrix" },
      h("thead", null, h("tr", null, h("th", { scope: "col" }, "Property"), slugs.map((x) => h("th", { scope: "col" }, h("a", { href: href(x, "overview") }, NAMES[x]))))),
      h("tbody", null, rows.map((row) => {
        const lead = row.section !== last && h("tr", { class: "group" }, h("th", { colspan: slugs.length + 1, scope: "colgroup" }, row.section));
        last = row.section;
        return [lead, h("tr", null, h("th", { scope: "row" }, row.label), slugs.map((x) => h("td", null, value(row.values[x]))))];
      }))));
  };
  const sets = new Map();
  data.families.forEach((f) => { const key = f.in.join("|"); sets.set(key, [...(sets.get(key) || []), f.id]); });
  const groups = [...sets].sort((a, b) => b[0].split("|").length - a[0].split("|").length || b[1].length - a[1].length);
  const totalPassed = data.designs.reduce((t, d) => t + (d.denominator_summary?.passed_count ?? 0), 0);
  const totalRequired = data.designs.reduce((t, d) => t + (d.denominator_summary?.required_count ?? 0), 0);
  const passedDesigns = data.designs.filter((d) => d.denominator_ok && d.gate === "G0").length;
  const allG0 = passedDesigns === data.designs.length;
  const noOrders = data.designs.every((d) => d.po_status === "ZERO_POS_PLACED");
  const statusHeadline = allG0
    ? `All ${data.designs.length} sample designs pass G0 design checks (${totalPassed} of ${totalRequired} required checks).`
    : `${passedDesigns} of ${data.designs.length} sample designs pass G0 design checks (${totalPassed} of ${totalRequired} required checks).`;
  const scrollSameHash = (hash, id) => () => { if (location.hash === hash) document.getElementById(id)?.scrollIntoView({ block: "start" }); };
  const hasLiveVerdicts = [...PRODUCT_SLUGS].some((s) => verdicts.has(s));
  const a = data.track_a;
  return [
    h("h1", null, "hwc — Hardware design workbench"),
    h("p", { class: "hero-lead" }, "hwc is a board-level hardware compiler, verifier, KiCad auditor, and Model Context Protocol (MCP) engine for AI agents. Built as one Rust binary and paired with ngspice and sculta, it checks printed circuit board (PCB) designs, firmware pin maps, and 3D enclosures before board layout begins."),
    statusStrip(allG0, totalPassed, totalRequired, noOrders, statusHeadline),
    block("Start where it fits you", "Pick the path that matches what you came to do.",
      h("div", { class: "path-list" },
        pathItem("Reviewing a sample design",
          "Inspect A3 schematics, trace nets, check bill of materials (BOM) datasheets and power margins, or download KiCad and firmware files.",
          [h("a", { href: href("openphone-track-b", "overview") }, "OpenPhone Track B"),
            h("a", { href: href("openphone-pocket-evt1", "firmware", "3d") }, "Pocket EVT1 (3D)"),
            h("a", { href: href("reference-usb-pd-sensor-hub", "overview") }, "Sensor Hub")]),
        pathItem("Evaluating hwc for your own board",
          "See what hwc compiles and checks, its current limits, how one engine handles unlike products, and how to run it locally.",
          [h("a", { href: href("toolchain") }, "How hwc Works"),
            h("a", { href: href("compare"), onclick: scrollSameHash("#/compare", "compare-section") }, "Compare products")]),
        pathItem("Connecting an AI agent or contributing",
          "Explore the 4-verb Model Context Protocol (MCP) interface, automatic rollback on strict errors, exit codes, and catalog structure.",
          [h("a", { href: href("toolchain", "mcp") }, "Agent & MCP guide"),
            h("a", { href: href("toolchain", "proof") }, "Verification proof")]),
        pathItem("Checking project status & safety",
          "Get a plain-language summary of OpenPhone and the reference board, what kill switches protect, and what is not built yet.",
          [h("a", { href: href("glossary"), onclick: scrollSameHash("#/glossary", "glossary") }, "Key terms"),
            h("button", { class: "link", type: "button", onclick: (e) => {
              if (IS_STATIC) { if ($("results").hidden) toggleResults(e.currentTarget); else $("results").querySelector(".results-head button")?.focus(); }
              else if (hasLiveVerdicts) { if ($("results").hidden) toggleResults(e.currentTarget); else $("results").querySelector(".results-head button")?.focus(); }
              else { reportInvoker = e.currentTarget; evaluate(); }
            } }, IS_STATIC ? "Inspect snapshot report" : hasLiveVerdicts ? "View live results" : "Run live checks")]))),
    block("Sample designs", "Three designs validate the same engine across an open 5G smartphone carrier, a handheld 3D envelope, and a non-phone industrial board.",
      h("div", { class: "brief-grid" }, data.designs.map((d) => productBriefCard(d))),
      a && trackACallout(a)),
    h("section", { class: "block", id: "compare-section" },
      h("h2", null, "Compare products side by side"),
      h("p", { class: "lead" }, "Listed parts totals cover only components declared in each design file. Plug-in modules, PCBs, and assembly are separate."),
      grid(data.matrix, "Product comparison"),
      h("details", { class: "disclosure", style: { "margin-top": "14px" } },
        h("summary", null, `Show all ${data.families.length} check families across products (INV-3 cross-product proof)`),
        h("p", { class: "lead" }, "Invariant INV-3 proves the compiler works across unlike products. Each check family below ran only on the products whose design uses that feature."),
        table([
          { label: "Runs on", cell: ([key]) => (key.split("|").length === slugs.length ? "All 3 products" : key.split("|").map((x) => h("div", null, NAMES[x] || x))) },
          { label: "Families", num: true, cell: ([, ids]) => ids.length },
          { label: "Check families", cell: ([, ids]) => h("ul", { class: "names mono" }, ids.map((id) => h("li", null, id))) },
        ], groups, { caption: "Shared and product-specific checks", cls: "families" }))),
    h("section", { class: "block", id: "glossary" },
      h("h2", null, "Key terms in plain language"),
      h("p", { class: "lead" }, "Short definitions of the hardware and verification terms used across this site."),
      h("dl", { class: "glossary" }, GLOSSARY.map(([term, def]) => h("div", { class: "glossary-item" }, h("dt", null, term), h("dd", null, def))))),
  ];
}
function pathItem(heading, text, links) {
  return h("div", { class: "path-item" }, h("h3", null, heading), h("p", null, text), h("div", { class: "path-links" }, links));
}
function productBriefCard(d) {
  const s = d.denominator_summary || {};
  const isEnv = d.mode === "envelope";
  const stats = [
    d.layer_count && `${d.layer_count}L PCB`,
    `${d.part_count} parts`,
    d.net_count > 0 && `${d.net_count} nets`,
    `${d.rail_count} rails`,
    d.sheet_count > 0 && `${d.sheet_count} sheets`,
    d.spice_count > 0 && `${d.spice_count} SPICE`,
    d.has_mcad && "3D CAD",
    d.bom_total_usd !== undefined && `${total2(d.bom_total_usd)} listed`,
  ].filter(Boolean);
  return h("article", { class: "brief-card" },
    h("header", null,
      h("h3", null, h("a", { href: href(d.slug, "overview") }, d.title || NAMES[d.slug])),
      h("div", { class: "badges" },
        d.denominator_ok ? mark("pass", `${d.gate}: ${s.passed_count ?? 0}/${s.required_count ?? 0}`) : mark("fault", `${d.gate}: Failed`),
        h("span", null, isEnv ? "Size & thermal plan" : "Full circuit"),
        h("span", null, d.kill_switches > 0 ? `${d.kill_switches} physical kill switches` : "Software-gated only"))),
    d.summary && h("p", { class: "card-summary" }, d.summary),
    h("div", { class: "card-stats" }, stats.map((st) => h("span", null, st))),
    h("div", { class: "card-links" },
      h("a", { href: href(d.slug, "overview") }, "Overview"),
      d.sheet_count > 0 && h("a", { href: href(d.slug, "schematics") }, "Schematics"),
      d.has_mcad && h("a", { href: href(d.slug, "firmware", "3d") }, "3D enclosure"),
      h("a", { href: href(d.slug, "power") }, "Power"),
      h("a", { href: href(d.slug, "bom") }, "BOM"),
      h("a", { href: href(d.slug, "files") }, "Files")));
}
function trackACallout(a) {
  const som = a.selected_som;
  const statusText = a.status === "SELECTED_PENDING_RESTOCK_ETA" ? "Selected (awaiting restock)" : words(a.status || "Unknown");
  const poText = a.po_status === "ZERO_POS_PLACED" ? "None placed" : words(a.po_status || "Unknown").replace(/\bpos\b/gi, "POs");
  return h("aside", { class: "track-a-callout", "aria-label": "Track A evaluation module" },
    h("h3", null, `Also in this repository: OpenPhone Track A evaluation module (${som.vendor} ${som.model})`),
    h("p", null, `Off-the-shelf ${som.soc} module (${som.ram_gb} GB RAM, ${som.emmc_gb} GB eMMC, ${som.openness_tier} openness) selected for early Linux, power, and thermal testing. ${a.trust_scope_limit?.reason || ""}`),
    h("div", { class: "track-a-meta" },
      h("span", null, `Status: ${statusText}`),
      h("span", null, `Purchase orders: ${poText}`),
      h("span", null, "Not a custom PCB or verified design")));
}
function statusStrip(passed, passedCount, requiredCount, noOrders, headline) {
  const orderText = noOrders
    ? "No hardware has been ordered or manufactured yet. Stage G0 checks electrical rules, simulations, and 3D fit before board layout (G1–G3) and purchase approval (G4)."
    : "Check po_status in the design files: at least one design does not confirm that zero purchase orders are placed.";
  const note = headline || `${passedCount} of ${requiredCount} required checks pass at stage G0.`;
  return h("div", { class: "status-strip" },
    h("div", { class: "status-main" },
      passed ? mark("pass", "G0 design checks passed") : mark("fault", "G0 design checks failed"),
      h("strong", null, note),
      h("p", null, orderText)),
    h("details", { class: "gates-toggle" },
      h("summary", null, "See all 5 hardware stages (G0–G4)"),
      h("ol", { class: "gates" }, GATES.map(([id, text], i) => h("li", null,
        h("strong", null, id, i === 0 ? (passed ? mark("pass", "Design checks passed") : mark("fault", "Failed")) : mark("pending", "Pending")),
        h("p", null, i === 0 ? note : text))))));
}

/* How hwc Works (evaluators & agent/toolchain builders) */
function toolchainPage(data) {
  const tc = data.toolchain || {};
  const ver = tc.version ? `v${tc.version}` : "";
  const depCount = Array.isArray(tc.dependencies) ? tc.dependencies.length : 5;
  const modelCount = tc.model_count || 0;
  const kindCount = Array.isArray(tc.model_kinds) ? tc.model_kinds.length : 0;
  const truthCount = tc.truth_count || 0;
  const partCount = tc.part_record_count || 0;
  const mcuList = (tc.mcu_profiles || []).map((m) => `${m.mpn}${m.package ? ` (${m.package})` : ""}`).join(", ") || "STM32 profiles";
  const codes = tc.diagnostic_code_count || 25;
  const subcodes = tc.subcode_count || 52;
  const repoLinks = STATIC_META?.repo_url && STATIC_META?.commit && STATIC_META.provenance_verified !== false
    ? [["README.md", "README"], ["CONTRACT.md", "Protocol & error contract"], ["METHODOLOGY.md", "Verification methodology"]]
      .map(([file, label]) => webLink(`${STATIC_META.repo_url}/blob/${encodeURIComponent(STATIC_META.commit)}/${file}`, label))
    : [];
  const commands = [
    ["make build", "Build the local binary at ./engine/target/debug/hwc inside nix develop (format, lint, and offline Rust build)."],
    ["make all", "Run the full stage G0 suite: Rust build/tests, emit, checks, ngspice, sculta CAD, C11 firmware, Blood oracle, and hygiene."],
    ["./engine/target/debug/hwc check designs/openphone-track-b --explain", "Run every check on Track B and print plain-language explanations."],
    ["./engine/target/debug/hwc emit designs/openphone-track-b --out build/openphone-track-b", "Generate KiCad netlist, A3 schematics, pin header, overlay, bill of materials (BOM), and manifest."],
    ["./engine/target/debug/hwc spice designs/openphone-track-b --verify-controls", "Run live ngspice simulations and prove every deliberate fault fails."],
    ["./engine/target/debug/hwc mcp --stdio", "Start the 4-verb Model Context Protocol (MCP) server for AI agents."],
    ["make serve", "Launch this workbench locally with live hwc re-evaluation."],
  ];
  return [
    h("h1", null, "How hwc works"),
    h("p", { class: "hero-lead" }, `hwc ${ver} is a single Rust binary paired with ngspice for circuit simulation and sculta for 3D enclosure checks. Product-specific part data lives in the catalog, not in the compiler code.`),
    block("What it covers today", "An honest boundary between what hwc compiles and checks now versus what stays in external tools or later stages.",
      h("div", { class: "scope-grid" },
        h("div", { class: "scope-box" }, h("h3", null, "Included today (stage G0)"), h("ul", null,
          h("li", null, "Compiles TOML designs into KiCad netlists, design rules (.kicad_dru), paginated A3 schematics, C pin headers, Zephyr overlays, Renode stubs, bills of materials (BOMs), and .sculta-meta.json."),
          h("li", null, "Checks pin wiring, power-rail voltages and sequencing, battery safety, kill-switch back-power leakage, MCU pinmux, RF budgets, and 1D thermal stackups."),
          h("li", null, "Audits KiCad printed circuit board (.kicad_pcb), schematic (.kicad_sch), and netlist (.net) files for clearances, bounds, and overlap."),
          h("li", null, "Runs live ngspice simulations with fault negative controls and serves a 4-verb stdio Model Context Protocol (MCP) interface."))),
        h("div", { class: "scope-box" }, h("h3", null, "Outside hwc or later stages (G1–G4)"), h("ul", null,
          h("li", null, "Does not place or route .kicad_pcb layouts or export Gerber/IPC-2581 manufacturing packs."),
          h("li", null, "Full copper-zone DRC and stock schematic ERC wait for kicad-cli at gate G1 and G3."),
          h("li", null, "Uses external ngspice for analog transient physics and sculta for watertight 3D CAD geometry."),
          h("li", null, "Current MCU pinmux checks use STM32-style I2C timing registers and P-port EXTI naming."))))),
    block("One engine, shared catalog, multiple products", "Every count below is read live from repository files when this site is generated.",
      table([
        { label: "Layer", mono: true, cell: (r) => r[0] },
        { label: "What lives there", cell: (r) => r[1] },
        { label: "Current size", cell: (r) => r[2] },
      ], [
        ["catalog/", "Verified datasheet pin maps, part records, electrical primitive models, and MCU pinmux tables.",
          `${truthCount} component truths, ${partCount} part records, ${modelCount} electrical models (${kindCount} kinds), MCUs: ${mcuList}`],
        ["designs/<product>/", "Declarative TOML netlists or envelopes, power budgets, stackups, safety limits, and SPICE/CAD files.",
          `${data.designs.length} sample designs (${data.designs.filter((d) => d.mode === "full_netlist").length} full netlist, ${data.designs.filter((d) => d.mode === "envelope").length} envelope)`],
        ["engine/ (hwc)", "Single offline Rust binary with zero product names, part numbers, or refdes strings in source code.",
          `hwc ${ver || "0.3.0"}${tc.license ? ` (${tc.license})` : ""}, ${depCount} direct Rust crates`],
      ], { caption: "Architecture layers" })),
    h("section", { class: "block", id: "tc-mcp" },
      h("h2", null, "AI agent interface (Model Context Protocol)"),
      h("p", { class: "lead" }, "Run ./engine/target/debug/hwc mcp --stdio to give agents four concise tools. When strict mode is on (the default), any failed design rule leaves the session state untouched."),
      table([
        { label: "Tool", mono: true, cell: (r) => r[0] },
        { label: "What it does", cell: (r) => r[1] },
        { label: "Key rule", cell: (r) => r[2] },
      ], [
        ["eval", "Loads a design directory and runs every required check.", "With strict: true, a failure rolls state back atomically."],
        ["inspect", "Reads status, required-check denominator, metrics, or registered subcodes.", "Read-only; safe to call at any point."],
        ["tx", "Saves a checkpoint, rolls back / undoes to the last checkpoint, or resets.", "Instant snapshot pointer — no disk mutation."],
        ["export", "Writes the full KiCad, firmware, BOM, solver, and manifest bundle.", "Refuses a failing design unless force: true."],
      ], { caption: "MCP tools" }),
      h("div", { style: { "margin-top": "12px" } }, facts([
        ["Exit codes", "0 clean · 1 parse or solver error · 2 CLI or file error · 3 hard design-rule failure"],
        ["Error contract", `${codes} canonical diagnostic codes and ${subcodes} registered hardware subcodes (silent-when-clean JSON)`],
      ]))),
    h("section", { class: "block", id: "tc-proof" },
      h("h2", null, "How verification avoids false passes"),
      h("p", { class: "lead" }, "A passing report only counts if every required check ran and the checks fail when real defects are introduced."),
      h("div", { id: "tc-proof-slot" }, proofTable())),
    h("section", { class: "block", id: "tc-quickstart" },
      h("h2", null, "Try it locally"),
      h("p", { class: "lead" }, "Clone the repository in an environment with Nix (make build runs inside nix develop using cached offline Rust crates) and run make build first to produce ./engine/target/debug/hwc. Full make all also needs ngspice, sculta, a C11 compiler, and Blood."),
      table([
        { label: "Command", mono: true, cell: ([cmd]) => h("div", { class: "cmd-row" }, h("code", null, cmd), copyButton(cmd)) },
        { label: "What it does", cell: ([, desc]) => desc },
      ], commands, { caption: "Local commands" }),
      repoLinks.length > 0 && h("p", { class: "path-links", style: { "margin-top": "12px" } }, "Source docs: ", ...repoLinks.flatMap((el, i) => (i ? [h("span", { class: "muted" }, "\u00b7"), el] : [el])))),
  ];
}
function snapshotRequiredStatus() {
  if (!IS_STATIC) {
    if (verdicts.size < PRODUCT_SLUGS.size) return mark("none", "Run make check");
    return [...PRODUCT_SLUGS].every((s) => verdicts.get(s)?.ok) ? mark("pass", "Passed in live run") : mark("fault", "Failed in live run");
  }
  if (!STATIC_META) return mark("warn", "Snapshot metadata unavailable");
  if (snapshotError) return mark("fault", "Snapshot results failed to load");
  if (verdicts.size < PRODUCT_SLUGS.size) return mark("none", "Loading snapshot results");
  const allOk = [...PRODUCT_SLUGS].every((s) => verdicts.get(s)?.ok);
  if (!allOk) return mark("fault", "Failed in snapshot");
  return STATIC_META.provenance_verified === false
    ? mark("warn", "Passed (unverified snapshot)")
    : mark("pass", "Passed in verified snapshot");
}
function proofTable() {
  const mut = g0Evidence?.mutate;
  const sp = g0Evidence?.spice;
  const ec = g0Evidence?.ec_test;
  const sw = g0Evidence?.sw_test;
  const spEntries = sp?.available ? Object.values(sp.designs || {}) : [];
  const decksOk = spEntries.reduce((t, x) => t + (x.decks_passed || 0), 0);
  const decksTot = spEntries.reduce((t, x) => t + (x.decks_total || 0), 0);
  const ctrlOk = spEntries.reduce((t, x) => t + (x.controls_caught || 0), 0);
  const ctrlTot = spEntries.reduce((t, x) => t + (x.controls_total || 0), 0);
  const statusOf = (ok, text) => (ok === true ? mark("pass", text) : ok === false ? mark("fault", text) : mark("none", text));
  const rows = [
    ["Required-check list", "Every check in the manifest must pass with zero failed and zero unknown items before export succeeds.",
      snapshotRequiredStatus()],
    ["Planted-defect suite (hwc mutate)", "Plants 24 real circuit/safety defects and checks 3 invariance rules (including cross-product generality).",
      mut?.available ? statusOf(mut.ok, `${mut.mutations_caught}/${mut.mutations_applicable} caught, ${mut.invariances_passed}/${mut.invariances_total} invariances`) : mark("none", "Run hwc mutate locally")],
    ["SPICE negative controls", "Each ngspice deck declares a @hwc-fault-override that must fail when injected, proving the simulation detects the planted fault.",
      sp?.available ? statusOf(sp.ok, `${decksOk}/${decksTot} decks, ${ctrlOk}/${ctrlTot} controls caught`) : mark("none", sp?.reason || "Run make spice locally")],
    ["Firmware & A/B boot tests", "C11 ASan/UBSan host tests verify generated pin headers and safety logic; Python tests verify A/B boot images.",
      ec?.available && sw?.available ? statusOf(ec.ok && sw.ok, `${(ec.suites || []).filter((x) => x.ok).length}/${(ec.suites || []).length} C11 suites, A/B ${sw.ok ? "passed" : "failed"}`) : mark("none", "Run make ec-test sw-test")],
    ["Blood cross-language oracle", "Independent Blood test suite cross-checks contract parity across products.",
      mark("none", "Run make oracle locally")],
  ];
  return table([
    { label: "Proof", cell: (r) => r[0] },
    { label: "Why it matters", cell: (r) => r[1] },
    { label: "Latest snapshot status", cell: (r) => r[2] },
  ], rows, { caption: "Verification proofs" });
}
function refreshEvidenceSlots() {
  const slot = document.getElementById("tc-proof-slot");
  if (slot) slot.replaceChildren(proofTable());
}

/* Overview */
function overview(d) {
  const dn = d.denominator;
  const sum = dn.summary;
  const passed = sum.passed_count ?? 0;
  const pcb = d.stackup;
  const mech = d.mechanics;
  const hasSummary = d.artifacts?.some((a) => a.path === "DESIGN_SUMMARY.md");
  const hasBomCsv = d.artifacts?.some((a) => a.path === "bom_grouped.csv");
  const scopePlain = TRUST_SCOPE_PLAIN[d.manifest.trust_scope] || words(d.manifest.trust_scope);
  const lead = d.summary || `${d.manifest.mode === "envelope" ? "Envelope" : "Full netlist"} design, revision ${d.manifest.revision}.`;
  return [
    ...title(d, d.title || NAMES[d.slug], h("span", null, lead, " ", h("span", { class: "muted" }, `(${scopePlain} \u00b7 `), h("code", null, d.manifest.trust_scope), h("span", { class: "muted" }, ")"))),
    h("div", { class: "quick-actions" },
      d.schematic.sheets.length > 0 && h("a", { class: "button primary", href: href(d.slug, "schematics") }, icon("sheet"), "Open A3 schematics"),
      d.has_mcad && h("a", { class: "button primary", href: href(d.slug, "firmware", "3d") }, icon("chip"), "Open 3D enclosure"),
      hasSummary && h("a", { class: "button", href: artifactUrl(d.slug, "DESIGN_SUMMARY.md") }, icon("file"), "Read summary"),
      hasBomCsv && h("a", { class: "button", href: artifactUrl(d.slug, "bom_grouped.csv", { download: true }), download: IS_STATIC && "bom_grouped.csv" }, icon("download"), "Download BOM (.csv)"),
      h("a", { class: "button", href: href(d.slug, "files") }, icon("file"), "Browse all files")),
    statusStrip(dn.ok && d.manifest.gate_id === "G0", passed, sum.required_count ?? 0, d.manifest.po_status === "ZERO_POS_PLACED",
      `${passed} of ${sum.required_count ?? 0} design checks pass (rev ${d.manifest.revision}).`),
    briefBlock(d),
    checksBlock(d),
    h("div", { class: "columns" },
      pcb && block("PCB stack", `${pcb.layer_count} layers, ${pcb.stackup_code}. Thickness is to scale.`, stackupDrawing(pcb), h("div", { class: "pad" }, facts([
        ["Laminate", pcb.laminate], ["Finished thickness", `${pcb.nominal_thickness_mm} mm \u00b1${pcb.tolerance_pct}%`], ["Flammability", pcb.ul94_rating],
        ["Minimum trace / space", `${pcb.min_trace_um} / ${pcb.min_space_um} \u00b5m`], ["Minimum drill", `${pcb.min_drill_mm} mm`], ["Microvias", pcb.microvias_allowed ? "Allowed" : "Not allowed"],
        ["Controlled impedance", (pcb.impedances || []).map((z) => h("div", null, `${z.target_ohm} \u03a9 ${words(z.mode)}, ${z.trace_width_mm} mm trace${z.gap_mm ? `, ${z.gap_mm} mm gap` : ""}`))],
      ]))),
      mech && h("div", null, heightBlock(mech), batteryCavityBlock(mech, d.budget), thermalBlock(mech))),
    d.high_speed_buses.length > 0 && highSpeedBlock(d),
    d.clocks.length > 0 && clocksBlock(d),
    d.rf_chains.length > 0 && radioBlock(d),
    mech?.fpc_routes?.length > 0 && fpcBlock(mech),
    mech?.assembly_steps?.length > 0 && assemblyBlock(mech),
  ];
}
function briefBlock(d) {
  const b = d.brief;
  const hasSummary = d.artifacts?.some((a) => a.path === "DESIGN_SUMMARY.md");
  if (!b && !hasSummary) return null;
  return block("Product brief", null, h("div", { class: "brief-panel" },
    b && facts([["Purpose", b.purpose], ["Target readers", b.target_users]]),
    b && h("div", { class: "brief-cols" },
      b.key_capabilities?.length > 0 && h("div", null, h("h3", null, "Key capabilities"), h("ul", null, b.key_capabilities.map((x) => h("li", null, x)))),
      b.non_goals?.length > 0 && h("div", null, h("h3", null, "Explicit non-goals"), h("ul", null, b.non_goals.map((x) => h("li", null, x))))),
    b?.architecture_overview && h("div", null, h("h3", null, "Architecture overview"), h("p", { style: { "margin-top": "4px" } }, b.architecture_overview)),
    b?.verification_scope && h("div", null, h("h3", null, "Verification scope"), h("p", { class: "muted", style: { "margin-top": "4px" } }, b.verification_scope)),
    hasSummary && h("p", { style: { "font-size": "13px" } }, "Generated dossier: ", h("a", { href: artifactUrl(d.slug, "DESIGN_SUMMARY.md") }, h("code", null, "DESIGN_SUMMARY.md")), " \u00b7 ", h("a", { href: artifactUrl(d.slug, "bom_grouped.csv", { download: true }), download: IS_STATIC && "bom_grouped.csv" }, h("code", null, "bom_grouped.csv")))));
}
function checksBlock(d) {
  const dn = d.denominator;
  if (dn.error) return block("Design checks", null, notice("fault", `The checks are not available. ${dn.error}`, h("p", null, "Run ", h("code", null, "make build"), ", then reload this page.")));
  const count = {};
  dn.checks.forEach((c) => { count[c.group] = (count[c.group] || 0) + 1; });
  const order = Object.keys(CHECK_GROUPS);
  const groups = Object.keys(count).sort((a, b) => order.indexOf(a) - order.indexOf(b));
  const checks = [...dn.checks].sort((a, b) => groups.indexOf(a.group) - groups.indexOf(b.group) || byNatural(a.id, b.id));
  const state = { text: "", group: "", status: "" };
  const list = table([
    { label: "Check", sort: (c) => c.title || c.id, cell: (c) => h("div", null, h("span", { class: "check-title" }, c.title || c.id), h("code", { class: "check-id" }, c.id)) },
    { label: "Area", sort: (c) => c.area || c.group, cell: (c) => c.area || CHECK_GROUPS[c.group] || c.group },
    { label: "What it checks", cell: (c) => h("span", { class: "check-desc" }, c.description || "") },
    { label: "Result", sort: (c) => c.status, cell: (c) => { const [cls, , text] = STATUS[c.status]; return mark(cls, text); } },
  ], checks, { caption: "Design checks", tall: true, empty: "No check matches these filters." });
  const shown = h("span", { class: "muted" });
  const update = () => {
    const rows = checks.filter((c) => (!state.group || c.group === state.group) && (!state.status || c.status === state.status)
      && [c.id, c.title, c.area, c.description].join(" ").toLowerCase().includes(state.text));
    list.setRows(rows);
    shown.textContent = `${rows.length} of ${checks.length} checks`;
  };
  update();
  return block("Design checks", h("span", null, "Every check that ", h("code", null, "hwc check"), " requires for this design. Source: ", h("code", null, dn.source), "."),
    h("div", { class: "tools" },
      h("input", { type: "search", placeholder: "Search checks or descriptions", "aria-label": "Search checks", oninput: (e) => { state.text = e.target.value.trim().toLowerCase(); update(); } }),
      choose("Area", [["", `All areas (${checks.length})`], ...groups.map((g) => [g, `${CHECK_GROUPS[g] || g}, ${g}-* (${count[g]})`])], "", (v) => { state.group = v; update(); }),
      choose("Result", [["", "All results"], ...Object.entries(STATUS).map(([k, v]) => [k, v[2]])], "", (v) => { state.status = v; update(); }), shown),
    list);
}
function batteryCavityBlock(mech, budget) {
  const bc = mech.battery_cavity;
  if (!bc) return null;
  const freeMm = Math.max(0, bc.cavity_z_mm - bc.cell_nominal_z_mm - bc.thermal_break_mm);
  const swellPct = bc.cell_nominal_z_mm > 0 ? (freeMm / bc.cell_nominal_z_mm) * 100 : 0;
  const ok = swellPct >= bc.min_swell_pct - 1e-6;
  return block("Battery cavity & swell margin", "Free thickness reserved inside the cavity for end-of-life cell swelling.",
    h("div", { class: "card-box" }, facts([
      ["Nominal capacity", budget.battery_capacity_mah_nominal && `${fmt(budget.battery_capacity_mah_nominal, 0)} mAh`],
      ["Cell thickness", `${fmt(bc.cell_nominal_z_mm)} mm`],
      ["Cavity height", `${fmt(bc.cavity_z_mm)} mm`],
      ["Thermal break", `${fmt(bc.thermal_break_mm)} mm`],
      ["Free swell headroom", h("span", null, `${fmt(freeMm)} mm (${fmt(swellPct, 1)}% vs ${fmt(bc.min_swell_pct, 1)}% min)  `, ok ? mark("pass", "Within limit") : mark("fault", "Below minimum"))],
    ])));
}
function highSpeedBlock(d) {
  return block("High-speed buses", "Impedance targets and DMA isolation policy declared for high-speed links.", table([
    { label: "Bus", mono: true, cell: (b) => b.id },
    { label: "Protocol", mono: true, cell: (b) => b.protocol.toUpperCase() },
    { label: "Crosses domains", mono: true, cell: (b) => `${b.from_domain} -> ${b.to_domain}` },
    { label: "Target impedance", num: true, cell: (b) => (b.target_ohm ? `${fmt(b.target_ohm, 0)} \u03a9` : "None") },
    { label: "DMA capable", cell: (b) => (b.dma_capable ? mark("warn", "Yes") : mark("pass", "No (isolated)")) },
    { label: "Nets", cell: (b) => (b.nets?.length ? b.nets.map((n) => h("div", null, netCell(d, n))) : h("span", { class: "muted" }, "Envelope only")) },
  ], d.high_speed_buses, { caption: "High-speed buses" }));
}
function clocksBlock(d) {
  return block("Clocks & harmonics", "Clock sources checked against receiver bands for harmonic desense.", table([
    { label: "Clock", mono: true, cell: (c) => c.name },
    { label: "Frequency", num: true, cell: (c) => `${fmt(c.freq_mhz, 3)} MHz` },
    { label: "Highest harmonic checked", num: true, cell: (c) => `${c.max_harmonic}x (${fmt(c.freq_mhz * c.max_harmonic, 1)} MHz)` },
    { label: "Fundamental", num: true, cell: (c) => `${fmt(c.fundamental_dbm, 1)} dBm` },
    { label: "Rolloff", num: true, cell: (c) => `${fmt(c.rolloff_db_per_order, 1)} dB/order` },
  ], d.clocks, { caption: "Clocks and harmonics" }));
}
function fpcBlock(mech) {
  return block("Flex cable bend radii", "Declared FPC bend radius compared with manufacturer minimum.", table([
    { label: "Route", mono: true, cell: (f) => words(f.name) },
    { label: "Bend radius", num: true, cell: (f) => `${fmt(f.bend_radius_mm)} mm` },
    { label: "Minimum allowed", num: true, cell: (f) => `${fmt(f.min_bend_radius_mm)} mm` },
    { label: "Result", cell: (f) => (f.bend_radius_mm >= f.min_bend_radius_mm ? mark("pass", "Within limit") : mark("fault", "Too tight")) },
  ], mech.fpc_routes, { caption: "Flex cable bend radii" }));
}
function assemblyBlock(mech) {
  const steps = [...mech.assembly_steps].sort((a, b) => a.step - b.step);
  return block("Assembly sequence", "Ordered mechanical and board assembly steps checked for reachability.", table([
    { label: "Step", num: true, cell: (st) => st.step },
    { label: "Operation", cell: (st) => words(st.name) },
    { label: "Accessible", cell: (st) => (st.accessible ? mark("pass", "Yes") : mark("fault", st.blocked_by ? `Blocked by ${st.blocked_by}` : "Blocked")) },
  ], steps, { caption: "Assembly sequence" }));
}
function stackupDrawing(pcb) {
  const OZ = 0.0348;
  const kinds = { signal: ["#B98546", "Signal"], plane_gnd: ["#5B626E", "Ground"], plane_power: ["#8C4A2F", "Power"] };
  const mask = (pcb.mask_allowance_mm || [0])[0] / 2;
  let z = mask;
  const layers = pcb.layers.map((l) => {
    const top = z + l.dielectric_above_mm;
    z = top + l.copper_oz * OZ;
    return { ...l, top, thick: l.copper_oz * OZ };
  });
  const total = z + mask;
  const [height, y0, x0, w] = [330, 14, 10, 190];
  const k = height / total;
  let lastY = -99;
  const rows = layers.map((l) => {
    const y = y0 + l.top * k;
    const mid = y + (l.thick * k) / 2;
    const ty = Math.max(mid, lastY + 19);
    lastY = ty;
    const [fill, kind] = kinds[l.kind] || ["#8A8578", words(l.kind)];
    return [s("rect", { x: x0, y, width: w, height: Math.max(l.thick * k, 1.5), fill }),
      s("path", { class: "lead-line", d: `M${x0 + w} ${mid}L${x0 + w + 14} ${mid}L${x0 + w + 26} ${ty}H${x0 + w + 34}` }),
      s("text", { x: x0 + w + 40, y: ty + 4, class: "tm" }, l.name), s("text", { x: x0 + w + 160, y: ty + 4, class: "t2" }, kind),
      s("text", { x: x0 + w + 282, y: ty + 4, class: "t2", "text-anchor": "end" }, `${l.copper_oz} oz`)];
  });
  return h("div", { class: "scroll pad" }, s("svg", { class: "drawing", width: 500, height: height + 28, viewBox: `0 0 500 ${height + 28}`, role: "img", "aria-label": `Cross-section of ${pcb.layer_count} copper layers` },
    s("rect", { x: x0, y: y0, width: w, height, fill: "#E9E2CE" }),
    s("rect", { x: x0, y: y0, width: w, height: Math.max(mask * k, 1.5), fill: "#4F7A5E" }), s("rect", { x: x0, y: y0 + height - Math.max(mask * k, 1.5), width: w, height: Math.max(mask * k, 1.5), fill: "#4F7A5E" }), rows));
}
function heightBlock(mech) {
  const top = Math.max(...mech.z_columns.map((c) => Math.max(c.worst_mm, c.limit_mm || 0)));
  const pct = (v) => (v / top) * 470;
  return block("Height", "Each bar is one stack of parts. The line marks the height limit.", h("div", { class: "scroll pad" }, mech.z_columns.map((c) => {
    let x = 0;
    return h("div", { style: { "margin-bottom": "12px" } }, h("div", null, h("strong", null, words(c.name))),
      s("svg", { class: "drawing", width: 480, height: 34, viewBox: "0 0 480 34", role: "img", "aria-label": `${words(c.name)}: ${c.worst_mm} mm worst case, limit ${c.limit_mm} mm` },
        c.slices.map((p, i) => {
          const r = s("rect", { x: pct(x), y: 6, width: Math.max(pct(p.nominal_mm) - 1, 1), height: 22, fill: i % 2 ? "#A7A294" : "#7C7869" }, s("title", null, `${words(p.part)}: ${p.nominal_mm} mm \u00b1${p.tol_mm}`));
          x += p.nominal_mm;
          return r;
        }),
        s("rect", { x: pct(x), y: 6, width: Math.max(pct(c.worst_mm - c.nominal_mm), 1), height: 22, fill: "#E9E2CE", stroke: "#8A8578" }, s("title", null, "Worst-case tolerance")),
        s("line", { x1: pct(c.limit_mm), x2: pct(c.limit_mm), y1: 0, y2: 34, stroke: "#16181D", "stroke-width": 2 })),
      facts([["Nominal / statistical / worst case", `${fmt(c.nominal_mm)} / ${fmt(c.rss_mm)} / ${fmt(c.worst_mm)} mm`],
        ["Limit", h("span", null, `${fmt(c.limit_mm)} mm  `, c.worst_mm <= c.limit_mm ? mark("pass", "Within limit") : mark("fault", "Over limit"))],
        ["Parts", c.slices.map((p) => `${words(p.part)} ${p.nominal_mm}`).join(", ")]]));
  })));
}
function thermalBlock(mech) {
  if (!mech.thermal) return null;
  return block("Temperature", `Steady state at ${mech.thermal.ambient_degc} \u00b0C ambient. This is the same formula that hwc check uses, not a measurement.`, table([
    { label: "Quantity", cell: (r) => r.label }, { label: "Value", num: true, cell: (r) => `${fmt(r.value, 1)} ${unit(r.unit)}` },
    { label: "Limit", num: true, cell: (r) => (r.limit === null ? "None" : `${fmt(r.limit, 1)} ${unit(r.unit)}`) },
    { label: "Result", cell: (r) => (r.limit === null ? mark("none", "No limit") : r.value <= r.limit + 1e-9 ? mark("pass", "Within limit") : mark("fault", "Over limit")) },
  ], mech.thermal.rows, { caption: "Temperature" }));
}
function radioBlock(d) {
  const rows = d.rf_chains.flatMap((c) => (c.bands || []).map((b) => ({ ...b, chain: c.id })));
  return block("Radio bands", "Design values from the file. They are not antenna measurements.", table([
    { label: "Band", mono: true, cell: (b) => b.name }, { label: "Chain", mono: true, cell: (b) => b.chain },
    { label: "Range (MHz)", num: true, cell: (b) => `${fmt(b.f_low_mhz)} to ${fmt(b.f_high_mhz)}` },
    { label: "S11 / limit (dB)", num: true, cell: (b) => `${b.s11_db} / ${b.max_s11_db}` },
    { label: "Efficiency / minimum (%)", num: true, cell: (b) => `${b.efficiency_pct} / ${b.min_efficiency_pct}` },
    { label: "Required", cell: (b) => yesNo((d.budget.required_rf_bands || []).includes(b.name)) },
  ], rows, { caption: "Radio bands" }));
}

/* Part and net inspectors, shared by the schematic and BOM pages */
function netButton(net, onnet) {
  return h("button", { class: "link mono", type: "button", onclick: () => onnet(net) }, net);
}
function closeButton(onclose) {
  return h("button", { class: "button icon-only", type: "button", "aria-label": "Close panel", onclick: onclose }, icon("x"));
}
function copyButton(text) {
  const b = h("button", { class: "link", type: "button", onclick: async () => {
    try { await navigator.clipboard.writeText(text); b.textContent = "Copied"; } catch { b.textContent = "Copy failed. Select the text instead."; }
    setTimeout(() => { b.textContent = "Copy"; }, 1600);
  } }, "Copy");
  return b;
}
const MODEL_UNITS = {
  r_ohm: "\u03a9", r25_ohm: "\u03a9", r_hot_ohm: "\u03a9", r_cold_ohm: "\u03a9", active_discharge_ohm: "\u03a9",
  r_dc_mohm: "m\u03a9", esr_mohm: "m\u03a9", r_ds_on_mohm: "m\u03a9", r_on_mohm: "m\u03a9",
  c_uf: "\u00b5F", l_uh: "\u00b5H", beta_k: "K", tol_pct: "%", v_ref_tol_pct: "%",
  v_rated_v: "V", v_fwd_v: "V", v_zener_v: "V", v_zener_min_v: "V", v_zener_max_v: "V",
  v_rwm_v: "V", v_clamp_v: "V", v_th_min_v: "V", v_th_max_v: "V", v_ref_v: "V",
  v_out_fixed_v: "V", abs_max_vin_v: "V", en_abs_max_v: "V", en_vil_max_v: "V", en_vih_min_v: "V",
  vbus_abs_max_v: "V", vbus_op_max_v: "V", v_uvlo_min_v: "V", vol_max_v: "V", hv_abs_max_v: "V", lv_abs_max_v: "V",
  vos_max_mv: "mV", i_sat_a: "A", fb_bias_max_na: "nA",
  i_rev_ua_25c: "\u00b5A", i_rev_ua_85c: "\u00b5A", i_dss_ua_25c: "\u00b5A", i_dss_ua_85c: "\u00b5A",
  i_off_ua_25c: "\u00b5A", i_off_ua_85c: "\u00b5A", i_sd_ua_25c: "\u00b5A", i_sd_ua_85c: "\u00b5A",
  max_leakage_ua_25c: "\u00b5A", max_leakage_ua_85c: "\u00b5A",
};
function formatModelFacts(model) {
  const rows = Object.entries(model).map(([k, v]) => {
    const label = words(k.replace(/_(ohm|mohm|uf|uh|v|mv|a|na|ua|pct|k)(?=_|$)/g, ""));
    let text;
    if (typeof v === "boolean") text = yesNo(v);
    else if (typeof v === "number") text = MODEL_UNITS[k] ? `${fmt(v, 4)} ${MODEL_UNITS[k]}` : fmt(v, 4);
    else if (Array.isArray(v)) text = v.every((x) => typeof x !== "object") ? v.join(", ") : `${v.length} entries`;
    else text = words(String(v));
    return [label.charAt(0).toUpperCase() + label.slice(1), text];
  });
  return [facts(rows), h("details", { class: "model-details" }, h("summary", null, "Raw model JSON"), h("pre", { tabindex: "0" }, JSON.stringify(model, null, 2)))];
}
function partInspector(d, refdes, { onnet, onclose, showLink }) {
  const part = d.bom.find((p) => p.refdes === refdes);
  if (!part) return [h("header", null, h("h2", null, refdes), closeButton(onclose)), h("p", { class: "muted" }, "The design files do not list this part.")];
  const model = d.models[part.mpn];
  const truth = d.truths[part.truth_key || part.mpn];
  const wired = part.pins.filter((p) => p.net).length;
  const drivers = Object.entries(truth?.drivers || {}).filter(([, v]) => v && v.status && v.status !== "not_applicable");
  return [
    h("header", null, h("div", null, h("h2", { class: "mono" }, part.refdes), h("p", null, part.value && part.value !== part.mpn ? `${part.value} \u00b7 ` : "", h("span", { class: "mono" }, part.mpn))), closeButton(onclose)),
    h("div", { style: { margin: "10px 0 12px" } },
      showLink && part.sheets.map((x) => h("div", null, h("a", { href: href(d.slug, "schematics", x, { part: refdes }) }, `Show on sheet ${x}`))),
      part.datasheet_url && h("div", null, webLink(part.datasheet_url, "Open manufacturer datasheet"))),
    facts([["Role", words(part.role)], ["Domain", h("code", null, part.domain)], ["Block", part.block && words(part.block)],
      ["Description", part.description], ["Manufacturer", part.manufacturer || truth?.manufacturer],
      ["Package", part.package || truth?.package], ["Lifecycle", part.lifecycle && words(part.lifecycle)],
      ["Quantity", part.dnp ? `${part.qty}, not fitted` : part.qty], ["Unit cost", usd(part.unit_cost_usd)]]),
    h("h3", null, `Pins (${wired} wired of ${part.pins.length})`),
    part.pins.length ? h("table", null, h("thead", null, h("tr", null, ["Pin", "Name", "Net"].map((x) => h("th", { scope: "col" }, x)))),
      h("tbody", null, part.pins.map((p) => h("tr", null, h("td", { class: "mono" }, p.pin), h("td", { class: "mono" }, p.name),
        h("td", null, p.net ? netButton(p.net, onnet) : h("span", { class: "muted" }, p.nc ? "Not connected" : "Not listed"))))))
      : h("p", { class: "muted" }, "This design does not list pins for this part."),
    h("h3", null, "Component truth"),
    truth ? [facts([
      ["Openness", `${truth.openness.tier}: ${OPENNESS[truth.openness.tier] || "Unknown"}`], ["Errata review", truth.errata_audit_status === "verified_clean" ? mark("pass", "Verified clean") : mark("warn", words(truth.errata_audit_status))],
      ["Datasheet revision", truth.provenance.revision], ["Datasheet SHA-256", h("span", null, h("code", null, truth.provenance.datasheet_sha256), " ", copyButton(truth.provenance.datasheet_sha256))],
      ["Source tool", truth.provenance.source_tool], ["Recorded", truth.provenance.extracted_at_utc], ["File", h("code", null, truth.file)],
      ["Drivers", drivers.map(([k, v]) => h("div", null, `${words(k)}: ${words(v.status)}`))],
    ]), h("p", { class: "muted", style: { "margin-top": "8px" } }, "These are recorded values. This page does not download the datasheet or recompute its hash."),
      truth.errata?.length > 0 && [h("h3", null, "Errata"), h("ul", null, truth.errata.map((e) => h("li", null, h("code", null, e.erratum_id), ` (${e.severity}, ${e.mitigated ? "mitigated" : "open"}): ${e.summary}`)))],
      truth.mandatory_support_circuits?.length > 0 && h("details", { style: { "margin-top": "12px" } }, h("summary", null, "Required support circuits"), h("ul", null, truth.mandatory_support_circuits.map((x) => h("li", null, x))))]
      : notice("warn", "The catalog has no component truth file for this part."),
    h("h3", null, "Electrical model"),
    model ? formatModelFacts(model) : h("p", { class: "muted" }, "The catalog has no electrical model for this part."),
  ];
}

/* Schematics */
function schematics(d, r) {
  const index = d.schematic;
  if (!index.sheets.length) {
    const envelope = d.manifest.mode === "envelope";
    return [...title(d, "A3 schematics", "Schematic pages that hwc emit writes."),
      envelope ? notice("none", h("strong", null, "This design has no schematic."), h("p", null, `${NAMES[d.slug]} is an envelope design. It sets the size, power, security, and radio limits of the product, and lists ${d.bom.length} main parts. It has no netlist, so there are no pages to draw.`),
        h("p", null, h("a", { href: href(d.slug, "firmware", "3d") }, "Open the enclosure"), " or ", h("a", { href: href(d.slug, "power") }, "see the power rails"), "."))
        : notice("warn", "No schematic pages were found. Run ", h("code", null, "make emit"), ", then reload this page.")];
  }
  const names = index.sheets.map((x) => x.name);
  const state = { sheet: "", net: "", part: "", svg: null, box: null, page: null };
  const viewer = h("div", { class: "viewer", tabindex: "0", role: "application", "aria-label": "Schematic page. Use arrow keys to move, plus and minus to zoom, zero to fit." });
  const drawer = h("aside", { class: "drawer", hidden: true, "aria-label": "Inspector" });
  const split = h("div", { class: "split" }, viewer, drawer);
  const message = h("span", { class: "fault", role: "status" });
  const search = h("input", { type: "search", list: "sch-names", placeholder: "Find a part or net", "aria-label": "Find a part or net", autocomplete: "off", spellcheck: "false" });
  const bar = tabs("Schematic pages", index.sheets.map((x) => [x.name, x.name, x.is_root ? undefined : x.part_count]), names[0], (id) => open(id));

  const setBox = (b) => { state.box = b; state.svg?.setAttribute("viewBox", b.map((v) => v.toFixed(3)).join(" ")); };
  const aspect = () => viewer.clientWidth / Math.max(viewer.clientHeight, 1);
  const frame = (x, y, w, hgt) => {
    const a = aspect();
    const [fw, fh] = w / hgt > a ? [w, w / a] : [hgt * a, hgt];
    setBox([x + w / 2 - fw / 2, y + hgt / 2 - fh / 2, fw, fh]);
  };
  const bounds = (els) => {
    const boxes = els.map((e) => e.getBBox()).filter((b) => b.width || b.height);
    if (!boxes.length) return null;
    const [x0, y0] = [Math.min(...boxes.map((b) => b.x)), Math.min(...boxes.map((b) => b.y))];
    return [x0, y0, Math.max(...boxes.map((b) => b.x + b.width)) - x0, Math.max(...boxes.map((b) => b.y + b.height)) - y0];
  };
  const all = (selector) => (state.svg ? [...state.svg.querySelectorAll(selector)] : []);
  const fit = () => { const b = bounds(all(".sym, .label, .sheet")); if (b) frame(b[0] - 5, b[1] - 5, b[2] + 10, b[3] + 10); else whole(); };
  const whole = () => frame(0, 0, ...state.page);
  const zoom = (factor, cx = 0.5, cy = 0.5) => {
    if (!state.box) return;
    const [x, y, w, hgt] = state.box;
    const nw = Math.min(Math.max(w * factor, 15), state.page[0] * 3);
    const f = nw / w;
    setBox([x + w * cx * (1 - f), y + hgt * cy * (1 - f), nw, hgt * f]);
  };
  /** Centre on elements without zooming out from a closer view. */
  const reveal = (els) => {
    const b = bounds(els);
    if (!b) return;
    const w = Math.max(b[2] + 30, Math.min(state.box[2], 130));
    const hgt = Math.max(b[3] + 30, w / aspect());
    // Stay on the page, so that a part near an edge is not shown beside empty space.
    const keep = (at, len, page) => (len >= page ? (page - len) / 2 : Math.max(0, Math.min(at, page - len)));
    frame(keep(b[0] + b[2] / 2 - w / 2, w, state.page[0]), keep(b[1] + b[3] / 2 - hgt / 2, hgt, state.page[1]), w, hgt);
  };
  const remember = () => history.replaceState(null, "", href(d.slug, "schematics", state.sheet, { net: state.net, part: state.part }));
  const showDrawer = (...kids) => {
    const was = drawer.hidden;
    drawer.replaceChildren(...kids.flat(Infinity).filter(Boolean)); drawer.hidden = false; drawer.scrollTop = 0; split.classList.add("open");
    if (was) reshape();
  };
  const clear = () => {
    state.net = state.part = "";
    paint(); drawer.hidden = true; split.classList.remove("open"); reshape(); message.textContent = ""; search.removeAttribute("aria-invalid"); remember();
  };
  const reshape = () => { if (state.box) { const [x, y, w, hgt] = state.box; const nh = w / aspect(); setBox([x, y + hgt / 2 - nh / 2, w, nh]); } };
  const paint = () => {
    state.svg?.classList.toggle("has-net", Boolean(state.net));
    all("[data-net]").forEach((e) => e.classList.toggle("hl", e.dataset.net === state.net));
    all(".sym").forEach((e) => e.classList.toggle("is-selected", e.dataset.refdes === state.part));
  };
  async function open(sheet) {
    if (state.sheet === sheet && state.svg) return true;
    state.sheet = sheet; state.svg = null; bar.select(sheet);
    viewer.replaceChildren(h("p", { class: "empty" }, "Loading the page"));
    try {
      const text = await (await request(`api/design/${encodeURIComponent(d.slug)}/schematic/${encodeURIComponent(sheet)}.svg`)).text();
      if (state.sheet !== sheet) return false;
      const doc = new DOMParser().parseFromString(text, "image/svg+xml");
      if (doc.querySelector("parsererror")) throw new Error("The server sent a drawing that the browser cannot read.");
      const svg = document.importNode(doc.documentElement, true);
      state.page = svg.getAttribute("viewBox").split(" ").slice(2).map(Number);
      svg.removeAttribute("width"); svg.removeAttribute("height");
      state.svg = svg;
      viewer.replaceChildren(svg);
      all(".sheet").forEach((e) => { e.setAttribute("tabindex", "0"); e.setAttribute("role", "link"); e.setAttribute("aria-label", `Open sheet ${e.dataset.sheet}`); });
      fit(); paint(); remember();
      return true;
    } catch (error) {
      if (state.sheet !== sheet) return false;
      viewer.replaceChildren(h("div", { class: "empty", role: "alert" }, h("p", null, error.message), h("button", { class: "button", type: "button", onclick: () => { state.sheet = ""; open(sheet); } }, icon("reset"), "Try again")));
      return false;
    }
  }
  async function showNet(net, { sheet, part, pan } = {}) {
    state.net = net; state.part = part || "";
    const where = index.net_map[net] || [];
    const target = sheet || (where.includes(state.sheet) ? state.sheet : where[0]);
    const pins = index.net_pins[net] || [];
    const changed = target !== state.sheet;
    if (target && !(await open(target))) return;
    paint();
    const rail = d.rails.find((x) => x.id === net);
    showDrawer(h("header", null, h("div", null, h("h2", { class: "mono" }, net), h("p", { class: "muted" }, `${pins.length} pins on ${where.length} ${where.length === 1 ? "sheet" : "sheets"}`)), closeButton(clear)),
      rail && h("div", { style: { "margin-top": "10px" } }, facts([["Rail voltage", `${rail.v_nom_v} V \u00b1${rail.v_tol_pct}%`], ["Rated current", `${fmt(rail.i_rated_ma)} mA`], ["Steady / burst load", `${fmt(rail.load_ma_steady)} / ${fmt(rail.load_ma_burst)} mA`]])),
      where.map((name) => [h("h3", null, name === state.sheet ? `${name} (this sheet)` : name),
        h("table", null, h("tbody", null, pins.filter((p) => p.sheet === name).map((p) => h("tr", null,
          h("td", null, h("button", { class: "link mono", type: "button", "aria-label": `Go to ${p.refdes} pin ${p.pin} on sheet ${name}`, onclick: () => showNet(net, { sheet: name, part: p.refdes, pan: true }) }, `${p.refdes}.${p.pin}`)),
          h("td", { class: "mono" }, p.name)))))]));
    if (part) reveal(all(`.sym[data-refdes="${CSS.escape(part)}"]`));
    else if (pan || changed) reveal(all(`.label[data-net="${CSS.escape(net)}"]`).slice(0, 1));
    remember();
    say(`Net ${net}: ${pins.length} pins`);
  }
  async function showPart(refdes, { pan } = {}) {
    const where = index.part_sheets[refdes] || [];
    const target = where.includes(state.sheet) ? state.sheet : where[0];
    state.part = refdes; state.net = "";
    if (target && !(await open(target))) return;
    paint();
    showDrawer(partInspector(d, refdes, { onnet: (net) => showNet(net), onclose: clear }));
    if (pan) reveal(all(`.sym[data-refdes="${CSS.escape(refdes)}"]`));
    remember();
  }
  const find = () => {
    const q = search.value.trim().toUpperCase();
    message.textContent = ""; search.removeAttribute("aria-invalid");
    if (!q) return;
    const [refs, nets] = [Object.keys(index.part_sheets), Object.keys(index.net_map)];
    const hit = (list, test) => list.find((x) => test(x.toUpperCase()));
    const part = hit(refs, (x) => x === q);
    const net = part ? null : hit(nets, (x) => x === q) || hit(nets, (x) => x.startsWith(q)) || hit(nets, (x) => x.includes(q));
    if (part) showPart(part, { pan: true });
    else if (net) { search.value = net; showNet(net, { pan: true }); }
    else { message.textContent = `No part or net matches "${search.value.trim()}".`; search.setAttribute("aria-invalid", "true"); }
  };
  search.addEventListener("change", find);
  search.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); find(); } });

  const pointers = new Map();
  let moved = 0;
  viewer.addEventListener("pointerdown", (e) => { if (e.button === 0) { pointers.set(e.pointerId, e); moved = pointers.size > 1 ? 99 : 0; } });
  viewer.addEventListener("pointermove", (e) => {
    const from = pointers.get(e.pointerId);
    if (!from || !state.box) return;
    const rect = viewer.getBoundingClientRect();
    if (pointers.size === 2) {
      const other = [...pointers.values()].find((p) => p.pointerId !== e.pointerId);
      const gap = (p) => Math.hypot(p.clientX - other.clientX, p.clientY - other.clientY) || 1;
      zoom(gap(from) / gap(e), (other.clientX - rect.left) / rect.width, (other.clientY - rect.top) / rect.height);
    } else {
      const [dx, dy] = [e.clientX - from.clientX, e.clientY - from.clientY];
      moved += Math.hypot(dx, dy);
      if (moved < 4) return;
      if (!viewer.hasPointerCapture(e.pointerId)) { viewer.setPointerCapture(e.pointerId); viewer.classList.add("is-drag"); }
      const k = state.box[2] / rect.width;
      setBox([state.box[0] - dx * k, state.box[1] - dy * k, state.box[2], state.box[3]]);
    }
    pointers.set(e.pointerId, e);
  });
  const release = (e) => { pointers.delete(e.pointerId); viewer.classList.remove("is-drag"); };
  viewer.addEventListener("pointerup", release);
  viewer.addEventListener("pointercancel", release);
  viewer.addEventListener("pointerleave", (e) => { if (!viewer.hasPointerCapture(e.pointerId)) release(e); });
  viewer.addEventListener("click", (e) => {
    if (moved >= 4) return;
    const el = e.target.closest("[data-net],[data-refdes],[data-sheet]");
    if (!el || !viewer.contains(el)) return;
    if (el.dataset.sheet) open(el.dataset.sheet);
    else if (el.dataset.net) showNet(el.dataset.net);
    else showPart(el.dataset.refdes);
  });
  viewer.addEventListener("wheel", (e) => {
    e.preventDefault();
    const rect = viewer.getBoundingClientRect();
    const delta = e.deltaY * (e.deltaMode === 1 ? 16 : 1);
    zoom(Math.exp(Math.max(-120, Math.min(120, delta)) * (e.ctrlKey ? 0.01 : 0.0022)), (e.clientX - rect.left) / rect.width, (e.clientY - rect.top) / rect.height);
  }, { passive: false });
  viewer.addEventListener("keydown", (e) => {
    const linked = e.target.closest?.("[data-sheet]");
    if (linked && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); open(linked.dataset.sheet); return; }
    const pan = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!state.box) return;
    if (pan) setBox([state.box[0] + pan[0] * state.box[2] * 0.1, state.box[1] + pan[1] * state.box[3] * 0.1, state.box[2], state.box[3]]);
    else if (e.key === "+" || e.key === "=") zoom(0.8);
    else if (e.key === "-") zoom(1.25);
    else if (e.key === "0") fit();
    else if (e.key === "Escape") clear();
    else return;
    e.preventDefault();
  });
  const watcher = new ResizeObserver(reshape);
  watcher.observe(viewer);
  cleanup = () => watcher.disconnect();
  const tool = (glyph, label, run, text) => h("button", { class: `button${text ? "" : " icon-only"}`, type: "button", "aria-label": label, title: label, onclick: run }, icon(glyph), text);
  $("main").addEventListener("shown", async () => {
    split.style.setProperty("--pane", `${Math.max(420, $("main").clientHeight - split.offsetTop + $("main").offsetTop - 24)}px`);
    const first = names.includes(r.detail) ? r.detail : names.find((x) => !index.sheets.find((y) => y.name === x).is_root) || names[0];
    const [net, part] = [r.params.get("net"), r.params.get("part")];
    if (net && index.net_map[net]) await showNet(net, { sheet: index.net_map[net].includes(r.detail) ? r.detail : undefined, part, pan: true });
    else if (part && index.part_sheets[part]) { if (index.part_sheets[part].includes(r.detail)) await open(r.detail); await showPart(part, { pan: true }); }
    else await open(first);
  }, { once: true });
  return [...title(d, "A3 schematics", "Click a wire or label to follow a net. Click a part to inspect it. Scroll to zoom and drag to move."),
    bar, h("div", { class: "tools" }, search, h("datalist", { id: "sch-names" }, [...Object.keys(index.part_sheets).sort(byNatural), ...Object.keys(index.net_map)].map((x) => h("option", { value: x }))),
      tool("plus", "Zoom in", () => zoom(0.7)), tool("minus", "Zoom out", () => zoom(1.4)), tool("fit", "Fit the drawing to the window", fit, "Fit"),
      tool("reset", "Show the full page and clear the selection", () => { clear(); whole(); }, "Reset"), message), split];
}

/* Power, domains and isolation */
function power(d) {
  return [
    ...title(d, "Power, domains, and isolation", `${d.rails.length} power rails and ${d.domains.length} trust domains.`),
    block("Power rail tree", "Bars show load as a share of each rail's rated current: solid for steady load, light for burst load.", railTree(d)),
    d.sequencing_edges?.length > 0 && sequencingBlock(d),
    domainBlock(d), isolationBlock(d), bootDebugBlock(d), protectionBlock(d),
  ];
}
function sequencingBlock(d) {
  const edges = d.sequencing_edges;
  const nodes = [...new Set(edges.flatMap((e) => [e.from_rail, e.to_rail]))];
  const depth = new Map(nodes.map((n) => [n, 0]));
  for (let pass = 0; pass < nodes.length; pass++) {
    edges.forEach((e) => {
      const next = (depth.get(e.from_rail) || 0) + 1;
      if (next > (depth.get(e.to_rail) || 0)) depth.set(e.to_rail, next);
    });
  }
  const cols = new Map();
  nodes.forEach((n) => { const c = depth.get(n) || 0; cols.set(c, [...(cols.get(c) || []), n]); });
  const maxCol = Math.max(...cols.keys(), 0);
  const maxRows = Math.max(...[...cols.values()].map((list) => list.length), 1);
  const [boxW, boxH, gapX, gapY, pad] = [166, 26, 46, 12, 16];
  const pos = new Map();
  for (const [c, list] of cols) {
    list.forEach((n, r) => pos.set(n, [pad + c * (boxW + gapX), pad + r * (boxH + gapY)]));
  }
  const W = pad * 2 + (maxCol + 1) * boxW + maxCol * gapX;
  const H = pad * 2 + maxRows * boxH + Math.max(maxRows - 1, 0) * gapY;
  const dag = h("div", { class: "scroll pad wide", tabindex: "0", role: "region", "aria-label": "Power sequencing diagram" },
    s("svg", { class: "drawing", width: W, height: H, viewBox: `0 0 ${W} ${H}` },
      edges.map((e) => {
        const [x1, y1] = pos.get(e.from_rail);
        const [x2, y2] = pos.get(e.to_rail);
        const mx = (x1 + boxW + x2) / 2;
        return s("path", { class: "seq-edge", d: `M${x1 + boxW} ${y1 + boxH / 2}C${mx} ${y1 + boxH / 2} ${mx} ${y2 + boxH / 2} ${x2} ${y2 + boxH / 2}` });
      }),
      nodes.map((n) => {
        const [x, y] = pos.get(n);
        return s("g", { class: "seq-node" },
          s("rect", { x, y, width: boxW, height: boxH }),
          s("text", { x: x + boxW / 2, y: y + boxH / 2 + 4, "text-anchor": "middle" }, n.length > 20 ? `${n.slice(0, 19)}\u2026` : n));
      })));
  const tbl = table([
    { label: "Upstream rail", cell: (e) => netCell(d, e.from_rail) },
    { label: "Downstream rail", cell: (e) => netCell(d, e.to_rail) },
    { label: "Min delay (ms)", num: true, cell: (e) => fmt(e.min_delay_ms, 2) },
    { label: "Max delay (ms)", num: true, cell: (e) => (e.max_delay_ms == null ? "None" : fmt(e.max_delay_ms, 2)) },
  ], edges, { caption: "Power sequencing dependencies", tall: edges.length > 14 });
  return block("Power sequencing order", `${edges.length} ordered power-rail dependencies verified to be acyclic.`, dag, tbl);
}
function bootDebugBlock(d) {
  const bp = d.manifest.boot_policy;
  const dp = d.manifest.debug_policy;
  if (!bp && !dp) return null;
  return block("Boot & debug security policy", "Declared verified-boot protections and production debug-port restrictions.",
    h("div", { class: "columns" },
      bp && h("div", { class: "card-box" }, h("h3", { style: { "margin-bottom": "8px" } }, "Boot policy"), facts([
        ["Measured boot", bp.measured_boot ? mark("pass", "Enabled") : mark("warn", "Disabled")],
        ["Anti-rollback counters", bp.anti_rollback_counters ? mark("pass", "Enabled") : mark("warn", "Disabled")],
        ["Boot flash layer", words(bp.boot_flash_layer)],
        ["NOR quad-enable bit (QE)", String(bp.nor_qe_bit)],
        ["NOR block-protect relock", h("code", null, bp.nor_bp_relock)],
      ])),
      dp && h("div", { class: "card-box" }, h("h3", { style: { "margin-bottom": "8px" } }, "Debug policy"), facts([
        ["Production fuse locked", dp.production_fuse_locked ? mark("pass", "Locked") : mark("warn", "Not yet locked (bring-up)")],
        ["SWD gated or removable", dp.swd_gated_or_removable ? mark("pass", "Yes") : mark("fault", "No")],
        ["Undeclared debug headers", dp.undeclared_debug_headers?.length ? mark("fault", dp.undeclared_debug_headers.join(", ")) : mark("pass", "None")],
      ]))));
}
function railTree(d) {
  const ids = new Set(d.rails.map((r) => r.id));
  const kids = (id) => d.rails.filter((r) => (ids.has(r.parent_rail) ? r.parent_rail : null) === id);
  const rows = [];
  const walk = (id, depth, seen) => kids(id).forEach((r, i, list) => {
    if (seen.has(r.id)) return;
    rows.push({ ...r, depth, last: i === list.length - 1, parentRow: rows.findIndex((x) => x.id === id) });
    walk(r.id, depth + 1, new Set([...seen, r.id]));
  });
  walk(null, 0, new Set());
  const [rowH, top, step, W] = [30, 34, 22, 1000];
  const [barX, barW] = [640, 240];
  const mid = (i) => top + i * rowH + rowH / 2;
  const share = (ma, r) => (r.i_rated_ma ? ma / r.i_rated_ma : 0);
  const tone = (u) => (u > 1 ? "#B91C1C" : u >= 0.9 ? "#B45309" : "#4A505C");
  const canOpen = (id) => Boolean(d.schematic.net_map[id]);
  const num = (x, y, text, cls) => s("text", { x, y: y + 4, "text-anchor": "end", class: cls }, text);
  return h("div", { class: "scroll pad wide", tabindex: "0", role: "region", "aria-label": "Power rail tree" }, s("svg", { class: "drawing", width: W, height: top + rows.length * rowH + 6, viewBox: `0 0 ${W} ${top + rows.length * rowH + 6}` },
    [["Rail", 6, "start"], ["Voltage", 372, "end"], ["Steady", 452, "end"], ["Burst", 532, "end"], ["Rated (mA)", 620, "end"], ["Share of rated current", barX, "start"], ["Steady / burst", W - 6, "end"]]
      .map(([t, x, a]) => s("text", { x, y: 16, "text-anchor": a, class: "t2" }, t)),
    s("line", { x1: 0, x2: W, y1: 26, y2: 26, class: "rule" }),
    rows.map((r, i) => {
      const y = mid(i);
      const x = 6 + r.depth * step;
      const [a, b] = [share(r.load_ma_steady, r), share(r.load_ma_burst, r)];
      const name = s("text", { x: r.depth ? x + 4 : x, y: y + 4, class: "tm" }, r.id);
      if (canOpen(r.id)) name.style.fill = "var(--select)";
      return [s("line", { x1: 0, x2: W, y1: y + rowH / 2, y2: y + rowH / 2, class: "rule" }),
        r.depth > 0 && s("path", { class: "lead-line", d: `M${x - step + 6} ${mid(r.parentRow) + 9}V${y}H${x}` }),
        canOpen(r.id) ? s("a", { href: href(d.slug, "schematics", "", { net: r.id }) }, s("title", null, `Show ${r.id} in the schematic`), name) : name,
        num(372, y, `${r.v_nom_v} V`), num(452, y, fmt(r.load_ma_steady)), num(532, y, fmt(r.load_ma_burst)), num(620, y, fmt(r.i_rated_ma)),
        s("rect", { x: barX, y: y - 7, width: barW, height: 14, fill: "#F7F6F2", stroke: "#D6D1C7" }),
        s("rect", { x: barX, y: y - 7, width: Math.min(b, 1) * barW, height: 14, fill: tone(b), opacity: 0.35 }),
        s("rect", { x: barX, y: y - 7, width: Math.min(a, 1) * barW, height: 14, fill: tone(a) }),
        num(W - 6, y, `${fmt(a * 100, 0)}% / ${fmt(b * 100, 0)}%`)];
    })));
}
function domainBlock(d) {
  return block("Trust domains", "A lower openness number means more open. The limit is the highest number that a part in the domain may have.", table([
    { label: "Domain", mono: true, cell: (x) => x.id }, { label: "Kind", cell: (x) => words(x.class) },
    { label: "Openness limit", cell: (x) => `${x.max_openness}: ${OPENNESS[x.max_openness] || "Unknown"}` },
    { label: "Trusted", cell: (x) => (x.untrusted ? "No, treated as hostile" : "Yes") },
    { label: "Kill switch", cell: (x) => (x.switch_required ? (x.has_switch ? mark("pass", "Required and present") : mark("fault", "Required but missing")) : x.has_switch ? "Present, not required" : h("span", { class: "muted" }, "Not required")) },
    { label: "Parts", num: true, cell: (x) => d.bom.filter((p) => p.domain === x.id).length },
  ], d.domains, { caption: "Trust domains" }));
}
const openNet = (d, net) => { location.hash = href(d.slug, "schematics", "", { net }); };
function netCell(d, net) {
  return d.schematic.net_map[net] ? netButton(net, () => openNet(d, net)) : h("code", null, net);
}
function isolationBlock(d) {
  const missing = d.missing_kill_switch_domains || [];
  if (d.kill_switches.length) {
    return block("Hardware kill switches", "Each switch cuts power to one domain. Barrier parts block current on every signal that still crosses into it.",
      missing.length > 0 && notice("fault", `This design requires a hardware kill switch for these domains, but does not declare one: ${missing.join(", ")}.`), table([
      { label: "Switch", mono: true, cell: (k) => k.id }, { label: "Domain", mono: true, cell: (k) => k.target_domain },
      { label: "Rails cut", cell: (k) => k.cut_rails.map((n) => h("div", null, netCell(d, n))) },
      { label: "Leakage limit", num: true, cell: (k) => `${k.max_leakage_ua} \u00b5A` },
      { label: "Signals that cross", cell: (k) => (k.crossings.length ? h("details", null, h("summary", null, `${k.crossings.length} ${k.crossings.length === 1 ? "signal" : "signals"}`), h("table", null, h("thead", null, h("tr", null, h("th", { scope: "col" }, "Net"), h("th", { scope: "col" }, "Parts on the net"))),
        h("tbody", null, k.crossings.map((c) => h("tr", null, h("td", null, netCell(d, c.net)), h("td", { class: "mono" }, c.parts.join(", ") || "None"))))))
        : h("span", { class: "muted" }, d.manifest.mode === "envelope" ? "Not defined in an envelope design" : "None")) },
    ], d.kill_switches, { caption: "Hardware kill switches" }));
  }
  const gates = (d.controller?.signals || []).filter((x) => !x.exti && !x.af && /(^|_)(en|oe|sel)(_n)?$/.test(x.signal));
  const gateRequired = d.power_safety?.pd_sink?.usb_data_gate_required;
  return block("Isolation", null,
    missing.length ? notice("fault", `This design has no hardware kill switch, but the checks require one for: ${missing.join(", ")}.`)
      : notice("none", h("strong", null, d.denominator.error ? "No hardware kill switches. The checks did not run, so this page cannot confirm that none are required." : "No hardware kill switches, and none are required."), h("p", null, "The controller firmware turns the isolation below on and off. Unlike a hardware switch, it depends on that firmware working correctly."), gateRequired && h("p", null, "The USB data path must stay gated until power negotiation is safe.")),
    gates.length > 0 && table([
      { label: "Control signal", mono: true, cell: (x) => x.signal }, { label: "Pin", mono: true, cell: (x) => x.pin }, { label: "Net", cell: (x) => netCell(d, x.net) },
      { label: "Parts it controls", mono: true, cell: (x) => x.loads.join(", ") || "None" },
    ], gates, { caption: "Firmware-controlled isolation" }));
}
function protectionBlock(d) {
  const p = d.power_safety;
  if (!p?.barriers?.length) return null;
  return block("Power protection", p.pd_sink ? `USB Power Delivery is limited to ${p.pd_sink.pd_max_contract_v} V.` : null, table([
    { label: "Protection", cell: (b) => BARRIERS[b.kind] || words(b.kind) }, { label: "Part", mono: true, cell: (b) => b.mpn }, { label: "Net", cell: (b) => netCell(d, b.net) },
    { label: "Highest operating value", num: true, cell: (b) => `${b.operating_max_value} ${unit(b.rated_unit)}` }, { label: "Rated or trip value", num: true, cell: (b) => `${b.rated_value} ${unit(b.rated_unit)}` },
  ], p.barriers, { caption: "Power protection" }));
}

/* Bill of materials */
function bom(d, r) {
  const total = d.bom_total_usd;
  const { bom_qty100_target_usd: target, bom_qty100_max_usd: max } = d.budget;
  const state = { text: "", tier: "", errata: "", part: "", view: "refdes" };
  const truth = (p) => d.truths[p.truth_key || p.mpn];
  const tier = (p) => truth(p)?.openness.tier || p.props?.openness_tier || "";
  const errata = (p) => truth(p)?.errata_audit_status || "none";
  const drawer = h("aside", { class: "drawer", hidden: true, "aria-label": "Inspector" });
  const pick = (p) => {
    const ref = p.refdes || p.refdes_list?.[0];
    if (!ref) return;
    state.part = ref;
    drawer.hidden = false; split.classList.add("open");
    drawer.replaceChildren(...partInspector(d, ref, { onnet: (n) => openNet(d, n), showLink: true, onclose: () => { drawer.hidden = true; split.classList.remove("open"); state.part = ""; update(); } }).flat(Infinity).filter(Boolean));
    drawer.scrollTop = 0;
    history.replaceState(null, "", href(d.slug, "bom", "", { part: ref }));
    listWrap.querySelectorAll("tbody tr").forEach((tr) => tr.setAttribute("aria-selected", String(tr.querySelector("button")?.textContent === ref)));
  };
  const refTable = table([
    { label: "Reference", sort: (p) => p.refdes, cell: (p) => h("button", { class: "link mono", type: "button", onclick: () => pick(p) }, p.refdes) },
    { label: "Value", sort: (p) => p.value || p.mpn, cell: (p) => p.value || p.mpn },
    { label: "Part number", mono: true, sort: (p) => p.mpn, cell: (p) => p.mpn },
    { label: "Package", mono: true, sort: (p) => p.package || "", cell: (p) => p.package || h("span", { class: "muted" }, "-") },
    { label: "Description", sort: (p) => p.description || "", cell: (p) => p.description || words(p.role) },
    { label: "Domain", mono: true, sort: (p) => p.domain, cell: (p) => p.domain },
    { label: "Qty", num: true, sort: (p) => p.qty, cell: (p) => (p.dnp ? `${p.qty} (DNP)` : p.qty) },
    { label: "Unit cost", num: true, sort: (p) => p.unit_cost_usd, cell: (p) => usd(p.unit_cost_usd) },
    { label: "Openness", sort: tier, cell: (p) => tier(p) || h("span", { class: "muted" }, "Unknown") },
    { label: "Errata", sort: errata, cell: (p) => ({ verified_clean: mark("pass", "Clean"), mitigated: mark("warn", "Mitigated"), none: mark("none", "No truth") }[errata(p)] || mark("fault", words(errata(p)))) },
  ], d.bom, { caption: "Bill of materials by reference", tall: true, empty: "No part matches these filters.", onrow: pick, selected: (p) => p.refdes === state.part });
  const grouped = d.bom_grouped || [];
  const grpTable = table([
    { label: "Part number", mono: true, sort: (g) => g.mpn, cell: (g) => h("button", { class: "link mono", type: "button", onclick: () => pick(g) }, g.mpn) },
    { label: "Value", sort: (g) => g.value || g.mpn, cell: (g) => g.value || g.mpn },
    { label: "Package", mono: true, sort: (g) => g.package || "", cell: (g) => g.package || h("span", { class: "muted" }, "-") },
    { label: "Qty", num: true, sort: (g) => g.qty_total, cell: (g) => (g.dnp ? `${g.qty_total} (DNP)` : g.qty_total) },
    { label: "References", mono: true, cell: (g) => g.refdes_list.join(", ") },
    { label: "Description", cell: (g) => g.description || g.roles.map(words).join(", ") },
    { label: "Total", num: true, sort: (g) => g.ext_cost_usd, cell: (g) => usd(g.ext_cost_usd) },
    { label: "Datasheet", cell: (g) => (g.datasheet_url ? webLink(g.datasheet_url, "PDF") : h("span", { class: "muted" }, "-")) },
  ], grouped, { caption: "Bill of materials grouped by part number", tall: true, empty: "No part matches these filters.", onrow: pick });
  refTable.style.setProperty("max-height", "var(--pane, 640px)");
  grpTable.style.setProperty("max-height", "var(--pane, 640px)");
  const listWrap = h("div", null, refTable);
  const split = h("div", { class: "split" }, listWrap, drawer);
  const shown = h("span", { class: "muted" });
  const btnRef = h("button", { type: "button", "aria-pressed": "true", onclick: () => setView("refdes") }, "Every reference");
  const btnGrp = h("button", { type: "button", "aria-pressed": "false", onclick: () => setView("grouped") }, "Grouped by part");
  const setView = (v) => {
    state.view = v;
    btnRef.setAttribute("aria-pressed", String(v === "refdes"));
    btnGrp.setAttribute("aria-pressed", String(v === "grouped"));
    listWrap.replaceChildren(v === "refdes" ? refTable : grpTable);
    update();
  };
  const update = () => {
    if (state.view === "refdes") {
      const rows = d.bom.filter((p) => (!state.tier || tier(p) === state.tier) && (!state.errata || errata(p) === state.errata)
        && [p.refdes, p.mpn, p.value, p.package, words(p.role), p.domain, p.block, p.description, ...p.pins.map((x) => x.net)].join(" ").toLowerCase().includes(state.text));
      refTable.setRows(rows);
      shown.textContent = `${rows.length} of ${d.bom.length} parts`;
    } else {
      const rows = grouped.filter((g) => [g.mpn, g.value, g.package, g.manufacturer, g.description, ...g.refdes_list, ...g.roles].join(" ").toLowerCase().includes(state.text));
      grpTable.setRows(rows);
      shown.textContent = `${rows.length} of ${grouped.length} unique part numbers`;
    }
  };
  update();
  const options = (fn, names) => [...new Set(d.bom.map(fn))].filter(Boolean).sort().map((v) => [v, `${names(v)} (${d.bom.filter((p) => fn(p) === v).length})`]);
  if (r.params.get("part")) { const p = d.bom.find((x) => x.refdes === r.params.get("part")); if (p) $("main").addEventListener("shown", () => { pick(p); refTable.querySelector("tr[aria-selected=true]")?.scrollIntoView({ block: "center" }); }, { once: true }); }
  const px = (v) => Math.min(v / (Math.max(max, total) * 1.08), 1) * 560;
  return [
    ...title(d, "BOM and parts list", `${d.bom.length} listed parts, ${new Set(d.bom.map((p) => p.mpn)).size} unique part numbers.`),
    block("Cost against budget", "Sum of the unit costs in the design files, compared with the quantity-100 budget. It covers listed parts only: no plug-in modules, board, or assembly.",
      h("div", { class: "scroll pad" }, s("svg", { class: "drawing", width: 600, height: 58, viewBox: "0 0 600 58", role: "img", "aria-label": `${total2(total)} listed, target ${total2(target)}, maximum ${total2(max)}` },
        s("rect", { x: 0, y: 8, width: px(max), height: 18, fill: "#EFECE6" }), s("rect", { x: 0, y: 11, width: px(total), height: 12, fill: total > max ? "#B91C1C" : "#16181D" }),
        [target, max].map((v) => s("line", { x1: px(v), x2: px(v), y1: 4, y2: 30, stroke: "#16181D", "stroke-width": 2 })),
        s("text", { x: 0, y: 48 }, `Listed ${total2(total)}`), s("text", { x: px(target) - 6, y: 48, "text-anchor": "end", class: "t2" }, `Target ${total2(target)}`), s("text", { x: px(max) - 4, y: 48, class: "t2" }, `Max ${total2(max)}`)))),
    block("Parts", null, h("div", { class: "tools" },
      h("div", { class: "toggle-group", role: "group", "aria-label": "BOM view" }, btnRef, btnGrp),
      h("input", { type: "search", placeholder: "Search parts, values, or nets", "aria-label": "Search parts, values, or nets", oninput: (e) => { state.text = e.target.value.trim().toLowerCase(); update(); } }),
      choose("Openness", [["", "All tiers"], ...options(tier, (v) => v)], "", (v) => { state.tier = v; update(); }),
      choose("Errata", [["", "All reviews"], ...options(errata, (v) => ({ verified_clean: "Clean", mitigated: "Mitigated", none: "No truth file" }[v] || words(v)))], "", (v) => { state.errata = v; update(); }), shown), split),
  ];
}

/* Pinmux, SPICE, 3D and files */
function firmware(d, r) {
  if (r.detail === "files") return filesPage(d);
  if (!d.controller && !d.spice_decks.length) {
    return d.mechanics
      ? [...title(d, "3D enclosure", "Watertight 3D CAD geometry, clearance checks, renders, and keepouts."), solid(d)]
      : filesPage(d);
  }
  const items = [d.controller && ["pinmux", "Pinmux", pinmux], d.spice_decks.length && ["spice", "SPICE", spice], d.mechanics && ["3d", d.has_mcad ? "Enclosure" : "3D keepouts", solid]].filter(Boolean);
  const current = items.find((x) => x[0] === r.detail) || items[0];
  const body = h("div");
  const show = (id) => { cleanup?.(); cleanup = null; body.replaceChildren(...[items.find((x) => x[0] === id)[2](d)].flat(Infinity).filter(Boolean)); };
  show(current[0]);
  return [...title(d, "Pinmux, SPICE, and 3D", "Controller pin assignments, circuit simulations, and 3D mechanical keepouts."),
    tabs("Engineering data", items.map(([id, text]) => [id, text]), current[0], (id) => { history.replaceState(null, "", href(d.slug, "firmware", id)); show(id); }), body];
}
function filesPage(d) {
  return [...title(d, "Files", "Preview or download the design source files and the outputs compiled by hwc."), files(d)];
}

function pinmux(d) {
  const c = d.controller;
  const byLine = new Map();
  c.signals.filter((x) => x.exti_line !== null).forEach((x) => byLine.set(x.exti_line, [...(byLine.get(x.exti_line) || []), x]));
  const search = h("input", { type: "search", placeholder: "Search signals", "aria-label": "Search signals", oninput: (e) => {
    const q = e.target.value.trim().toLowerCase();
    list.setRows(c.signals.filter((x) => [x.signal, x.pin, x.net, x.af].join(" ").toLowerCase().includes(q)));
  } });
  const list = table([
    { label: "Signal", mono: true, sort: (x) => x.signal, cell: (x) => x.signal }, { label: "Port", mono: true, sort: (x) => x.pin, cell: (x) => x.pin },
    { label: "Package pin", num: true, sort: (x) => Number(x.package_pin) || 0, cell: (x) => x.package_pin || h("span", { class: "muted" }, "Unknown") },
    { label: "Net", sort: (x) => x.net, cell: (x) => netCell(d, x.net) }, { label: "Interrupt line", num: true, sort: (x) => x.exti_line ?? -1, cell: (x) => (x.exti_line === null ? "" : `EXTI${x.exti_line}`) },
    { label: "Alternate function", sort: (x) => x.af || "", cell: (x) => (x.af ? h("span", null, h("code", null, x.af), " ", x.af_ok ? mark("pass", "Valid") : mark("fault", "Not in catalog")) : "") },
    { label: "Active", cell: (x) => (x.active_low === undefined ? "" : x.active_low ? "Low" : "High") }, { label: "Voltage", num: true, cell: (x) => `${x.io_voltage_v} V` },
  ], c.signals, { caption: "Controller signals", tall: true, empty: "No signal matches this search." });
  return [
    block("Controller", null, facts([["Part", h("code", null, `${c.mcu_mpn} (${c.refdes.join(", ") || "not in parts list"})`)], ["Package", c.mcu.package], ["Host bus", h("code", null, c.host_i2c_bus)], ["Low-power mode", c.low_power_mode], ["Watchdog", `${c.iwdg_timeout_ms} ms`], ["Boot release order", (c.boot_release_sequence || []).map(words).join(", then ")]])),
    block("Signals", `${c.signals.length} signals. A valid alternate function matches the controller catalog.`, h("div", { class: "tools" }, search), list),
    block("Interrupt lines", c.exti_conflicts.length ? notice("fault", `Two signals share line ${c.exti_conflicts.join(", ")}.`) : `${c.exti_lines.length} of 16 lines are in use, and no two signals share a line.`, table([
      { label: "Line", mono: true, cell: ([n]) => `EXTI${n}` }, { label: "Signal", mono: true, cell: ([, x]) => (x.length ? x.map((y) => y.signal).join(", ") : h("span", { class: "muted" }, "Free")) }, { label: "Port", mono: true, cell: ([, x]) => x.map((y) => y.pin).join(", ") },
    ], Array.from({ length: 16 }, (_, n) => [n, byLine.get(n) || []]), { caption: "Interrupt lines", tall: true })),
    block("I2C buses", null, table([
      { label: "Bus", mono: true, cell: (b) => b.bus_id }, { label: "Peripheral", mono: true, cell: (b) => b.peripheral_name }, { label: "Wakes the controller", cell: (b) => yesNo(b.wake_required) },
      { label: "Devices (7-bit address)", cell: (b) => (b.devices || []).map((x) => h("div", { class: "mono" }, `${x.name} 0x${x.addr_7bit.toString(16).toUpperCase().padStart(2, "0")}`)) },
    ], c.i2c_buses, { caption: "I2C buses" }), c.i2c_buses.map((b) => timing(d, b))),
  ];
}
function timing(d, b) {
  const t = b.timing;
  if (!t) return b.timingr_hex ? notice("warn", `${b.bus_id}: the timing value ${b.timingr_hex} cannot be decoded.`) : null;
  const define = `${d.manifest.fw_header_prefix}_${b.peripheral_name.toUpperCase()}_KERNEL_HZ`;
  return h("div", { style: { "margin-top": "18px" } }, h("h3", null, `Data hold time on ${b.bus_id}`), h("div", { style: { "margin-top": "8px" } }, facts([
    ["TIMINGR", h("code", null, b.timingr_hex)], ["Kernel clock", h("span", null, `${fmt(b.kernel_clock_mhz)} MHz, emitted as `, h("code", null, `${define} ${t.kernel_hz}`))],
    ["Fields", h("code", null, `PRESC ${t.presc}, SCLDEL ${t.scldel}, SDADEL ${t.sdadel}, SCLH ${t.sclh}, SCLL ${t.scll}`)],
    ["Hold time", h("span", null, `(PRESC + 1) \u00d7 SDADEL \u00f7 clock = ${t.presc + 1} \u00d7 ${t.sdadel} \u00f7 ${fmt(b.kernel_clock_mhz)} MHz = `, h("strong", null, `${fmt(t.sda_hold_ns)} ns`))],
    ["Needed", h("span", null, `${fmt(t.required_hold_ns)} ns  `, t.ok ? mark("pass", "Met") : mark("fault", "Not met"))], ["Declared hold", t.declared_hold_ns && `${fmt(t.declared_hold_ns)} ns`],
    ["Setup time", `${fmt(t.setup_ns)} ns`], ["Clock speed", `About ${fmt(t.scl_khz, 0)} kHz before rise and sync delays`],
  ])));
}
function spice(d) {
  const body = h("div");
  const controlSlot = h("div");
  const simSlot = h("div");
  const evUrl = apiJsonUrl("g0_evidence");
  const renderDeck = (name, spiceData) => {
    const k = d.spice_decks.find((x) => x.name === name);
    const bad = k.bindings.filter((b) => !b.match).length;
    const value = (b, v) => (v === null || v === undefined ? "Missing" : b.field === "tol_pct" ? `${fmt(v, 3)}%` : b.field === "c_uf" ? `${fmt(v * 1e12, 3)} pF` : `${fmt(v, 4)} \u03a9`);
    const deckRes = spiceData?.designs?.[d.slug]?.decks?.find((x) => x.deck === name);
    simSlot.replaceChildren(...(deckRes ? [
      block("Simulation results & measured corners",
        h("span", null, deckRes.passed ? mark("pass", "Nominal pass") : mark("fault", "Nominal fail"),
          deckRes.control ? [" \u00b7 Negative control ", h("code", null, deckRes.control.fault_override), ": ", deckRes.control.caught ? mark("pass", "Caught") : mark("fault", "Missed")] : null),
        deckRes.measurements?.length > 0
          ? table([
            { label: "Corner / Summary", mono: true, cell: (m) => m.label },
            { label: "Measured values", mono: true, cell: (m) => Object.entries(m.metrics || {}).map(([key, val]) => `${key}=${val}`).join(", ") },
          ], deckRes.measurements, { caption: "Measured SPICE corners", tall: true })
          : h("p", { class: "muted" }, "No structured corner lines were emitted by this deck.")),
    ] : []));
    body.replaceChildren(
      block(k.name, k.title, h("div", null, k.fault_overrides.length > 0 && h("p", { class: "lead" }, "Negative control: ", h("code", null, k.fault_overrides.join("; ")), ". With this change the deck must fail."),
        k.unresolved.map((u) => notice("warn", "Open item for gate G1: ", words(u), ".")))),
      block("Modelled and fitted values", k.bindings.length ? (bad ? null : `All ${k.bindings.length} bound values match the fitted parts.`) : null, bad > 0 && notice("fault", `${bad} of ${k.bindings.length} values differ from the fitted parts.`), table([
        { label: "Deck parameter", mono: true, sort: (b) => b.param, cell: (b) => b.param }, { label: "Part", mono: true, sort: (b) => b.refdes, cell: (b) => h("a", { href: href(d.slug, "bom", "", { part: b.refdes }) }, b.refdes) },
        { label: "Part number", mono: true, cell: (b) => b.mpn || "Not fitted" }, { label: "Property", mono: true, cell: (b) => b.field },
        { label: "Modelled", num: true, cell: (b) => value(b, b.modelled) }, { label: "Fitted", num: true, cell: (b) => value(b, b.fitted) }, { label: "Result", cell: (b) => (b.match ? mark("pass", "Match") : mark("fault", "Mismatch")) },
      ], k.bindings, { caption: "Modelled and fitted values", empty: "This deck binds no parameters to parts." })),
      block("Deck source", `${k.lines} lines`, h("div", { class: "scroll tall", tabindex: "0", role: "region", "aria-label": "Deck source" }, codeView(k.source, true))));
  };
  let activeDeck = d.spice_decks[0].name;
  let cachedSpice = g0Evidence?.spice || null;
  const showLiveControl = (label) => {
    const runBtn = h("button", { class: "button", type: "button", onclick: (e) => loadEvidence(e.currentTarget) }, label);
    controlSlot.replaceChildren(notice("none",
      h("p", null, "Live SPICE simulations are not run automatically because full fault decks take several minutes."),
      runBtn));
  };
  const loadEvidence = (btn) => {
    if (btn) { btn.disabled = true; btn.setAttribute("aria-busy", "true"); btn.textContent = "Running SPICE and G0 checks\u2026"; }
    cache.delete(evUrl);
    getJson(evUrl).then((ev) => {
      g0Evidence = ev || g0Evidence;
      cachedSpice = ev?.spice || null;
      refreshEvidenceSlots();
      if (cachedSpice?.available) {
        if (IS_STATIC) controlSlot.replaceChildren();
        else showLiveControl("Re-run live SPICE checks");
        renderDeck(activeDeck, cachedSpice);
      } else if (cachedSpice?.reason) {
        controlSlot.replaceChildren(notice("none", `SPICE simulation results unavailable: ${cachedSpice.reason}. Run `, h("code", null, "make spice"), " locally."));
      }
    }).catch((err) => {
      const retryBtn = h("button", { class: "button", type: "button", onclick: (e) => loadEvidence(e.currentTarget) }, icon("reset"), "Try again");
      controlSlot.replaceChildren(notice("fault", h("p", null, `SPICE results could not be loaded: ${err.message}`), retryBtn));
    });
  };
  renderDeck(activeDeck, cachedSpice);
  if (IS_STATIC && !cachedSpice) {
    loadEvidence(null);
  } else if (!IS_STATIC) {
    showLiveControl(cachedSpice?.available ? "Re-run live SPICE checks" : "Run live SPICE checks");
  } else if (cachedSpice?.reason) {
    controlSlot.replaceChildren(notice("none", `SPICE simulation results unavailable: ${cachedSpice.reason}. Run `, h("code", null, "make spice"), " locally."));
  }
  return [h("div", { class: "tools" }, choose("Deck", d.spice_decks.map((k) => [k.name, k.name]), activeDeck, (n) => { activeDeck = n; renderDeck(n, cachedSpice); }), h("span", { class: "muted" }, "Run ", h("code", null, "make spice"), " to re-simulate locally.")), controlSlot, simSlot, body];
}
function codeView(text, isSpice) {
  const lines = text.replace(/\n$/, "").split("\n");
  return h("pre", { class: "code" }, lines.map((line) => {
    const row = h("span", { class: "l" });
    if (!isSpice) row.append(line);
    else if (/^\s*\*/.test(line)) row.append(h("span", { class: line.includes("@hwc-") ? "c-bind" : "c-note" }, line));
    else {
      const [, head, rest] = line.match(/^(\s*\S*)(.*)$/);
      row.append(h("span", { class: head.trim().startsWith(".") ? "c-dir" : head.trim() === "+" ? "" : "c-ref" }, head), rest);
    }
    return row;
  }));
}
function solid(d) {
  const board = d.mechanics;
  const [bw, bh] = board.board_size_mm;
  const keepouts = board.keepouts_3d || [];
  if (!d.has_mcad) {
    const boxes = [{ name: "board", min: [-bw / 2, -bh / 2, -board.pcb_thickness_mm], max: [bw / 2, bh / 2, 0], fill: "#4F7A5E" },
      ...keepouts.map((k) => ({ name: k.refdes, min: k.bbox_mm.slice(0, 3), max: k.bbox_mm.slice(3), fill: "#7C8BA5" }))];
    return block("Board and keepouts", `${keepouts.length} reserved volumes on a ${bw} \u00d7 ${bh} mm board. This design has no enclosure model.`, boxViewer(boxes, {}));
  }
  const body = h("div", null, h("p", { class: "empty" }, "Loading the enclosure"));
  const mcadUrl = apiJsonUrl("mcad/pocket");
  const retry = () => h("button", { class: "button", type: "button", onclick: () => { cache.delete(mcadUrl); render(); } }, icon("reset"), "Try again");
  getJson(mcadUrl).then((m) => {
    if (!m.ok || !m.parts.length) cache.delete(mcadUrl);
    if (!m.parts.length) throw new Error(m.error || "sculta did not return any parts.");
    const shell = /cover|frame|oled|glass/;
    const colour = (n) => (/pcb/.test(n) ? "#4F7A5E" : /battery/.test(n) ? "#5B626E" : /switch/.test(n) ? "#A8483C" : shell.test(n) ? "#B9B4A6" : "#7C8BA5");
    const boxes = [...m.parts.map((p) => ({ name: p.name, min: p.bbox_min, max: p.bbox_max, fill: colour(p.name), wire: shell.test(p.name) || p.volume < 0.3 * p.size.reduce((a, b) => a * b, 1) })),
      ...m.keepouts.map((k) => ({ name: `${k.refdes} keepout`, min: k.bbox_mm.slice(0, 3), max: k.bbox_mm.slice(3), fill: "#B45309", wire: true, keepout: true }))];
    const tight = m.parts.filter((p) => !p.watertight || p.non_manifold_edges);
    const asset = (n) => m.assets[n];
    body.replaceChildren(...[
      !m.ok && notice("fault", m.error && h("p", null, `The renders could not be updated. ${m.error}`),
        m.geometry_errors.length > 0 && [h("p", null, "The enclosure does not pass its geometry checks:"), h("ul", null, m.geometry_errors.map((x) => h("li", null, x)))], retry()),
      block("3D envelope", "Each part is drawn as its bounding box, so curved shapes look square. Drag to turn, scroll to zoom.", boxViewer(boxes, { keepouts: true }),
        h("p", { style: { "margin-top": "10px" } }, h("a", { class: "button", href: asset("enclosure.glb"), download: "enclosure.glb", style: { "text-decoration": "none", color: "inherit" } }, icon("download"), "Download the exact model (.glb)"))),
      block("Renders", null, h("div", { class: "renders" }, [["iso.png", "Isometric view"], ["quad.png", "Four views"]].map(([n, text]) => h("figure", null, h("a", { href: asset(n) }, h("img", { src: asset(n), alt: `${text} of the Pocket EVT1 enclosure`, width: 960, height: 960, loading: "lazy" })), h("figcaption", null, text))))),
      block("Blueprint", null, h("a", { href: asset("blueprint.svg"), style: { display: "block" } }, h("img", { class: "blueprint", src: asset("blueprint.svg"), alt: "Orthographic drawing of the Pocket EVT1 enclosure" }))),
      block("Clearances", `Every gap must be at least ${m.clearance_min_mm} mm.`, table([
        { label: "From", mono: true, cell: (c) => c.a }, { label: "To", mono: true, cell: (c) => c.b }, { label: "Smallest gap", num: true, sort: (c) => c.min_mm, cell: (c) => `${c.min_mm.toFixed(2)} mm` }, { label: "Result", cell: (c) => (c.ok ? mark("pass", "Clear") : mark("fault", words(c.status).toLowerCase())) }], m.clearances, { caption: "Clearances" })),
      block("Parts", tight.length ? `${tight.length} parts have open or invalid geometry.` : `All ${m.parts.length} parts are closed solids with no invalid edges.`, table([
        { label: "Part", mono: true, sort: (p) => p.name, cell: (p) => p.name }, { label: "Size (mm)", num: true, cell: (p) => p.size.map((v) => v.toFixed(2)).join(" \u00d7 ") }, { label: "Volume (mm\u00b3)", num: true, sort: (p) => p.volume, cell: (p) => fmt(p.volume, 0) },
        { label: "Closed", cell: (p) => (p.watertight ? mark("pass", "Yes") : mark("fault", "No")) }, { label: "Invalid edges", num: true, cell: (p) => p.non_manifold_edges }], m.parts, { caption: "Enclosure parts" })),
      block("Keepouts", "A keepout from the design file should match one modelled part.", table([
        { label: "Reference", mono: true, cell: (k) => k.refdes }, { label: "Matching part", cell: (k) => (k.part ? mark("pass", h("code", null, k.part)) : mark("fault", "No match")) }, { label: "Lowest corner (mm)", num: true, cell: (k) => k.bbox_mm.slice(0, 3).join(", ") }, { label: "Highest corner (mm)", num: true, cell: (k) => k.bbox_mm.slice(3).join(", ") }], m.keepouts, { caption: "Keepouts" })),
      m.lint_findings.length > 0 && block("Geometry warnings", "sculta reports these. They do not fail the check.", table([{ label: "Part", mono: true, cell: (f) => f.part }, { label: "Warning", cell: (f) => f.message }], m.lint_findings, { caption: "Geometry warnings" })),
    ].filter(Boolean));
  }).catch((e) => body.replaceChildren(notice("fault", h("p", null, `The enclosure could not be loaded. ${e.message}`), retry())));
  return body;
}
/** Back-to-front box order. One box can hide another unless some axis puts it wholly on the far side. */
function paintOrder(boxes, eye, solidView) {
  const outline = (b) => b.wire || !solidView;
  const canHide = (a, b) => ![0, 1, 2].some((i) => (eye[i] > 1e-9 && a.max[i] <= b.min[i] + 1e-6) || (eye[i] < -1e-9 && a.min[i] >= b.max[i] - 1e-6));
  const depth = (b) => eye.reduce((t, e, i) => t + (e * (b.min[i] + b.max[i])) / 2, 0);
  const left = boxes.filter((b) => !outline(b)).sort((a, b) => depth(a) - depth(b));
  const out = [];
  while (left.length) {
    const next = left.findIndex((b) => !left.some((o) => o !== b && canHide(b, o) && !canHide(o, b)));
    out.push(...left.splice(Math.max(next, 0), 1));
  }
  return [...out, ...boxes.filter(outline)];
}
/** Canvas box viewer with optional vertical separation. */
function boxViewer(boxes, { keepouts }) {
  const START = { yaw: -0.6, pitch: 0.95, zoom: 1 };
  const view = { ...START, spread: 0, solid: true, keepouts: false, hover: "" };
  const canvas = h("canvas", { class: "canvas", tabindex: "0", role: "img", "aria-label": `3D view of ${boxes.length} boxes. Use arrow keys to turn, plus and minus to zoom.` });
  const label = h("span", { class: "mono" });
  const FACES = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
  const AXIS = [2, 2, 1, 1, 0, 0];
  const SHADE = [0.62, 1, 0.8, 0.8, 0.72, 0.72];
  const solidBoxes = boxes.filter((b) => !b.keepout);
  const centre = [0, 1, 2].map((i) => (Math.min(...solidBoxes.map((b) => b.min[i])) + Math.max(...solidBoxes.map((b) => b.max[i]))) / 2);
  const radius = Math.hypot(...[0, 1, 2].map((i) => Math.max(...solidBoxes.map((b) => b.max[i])) - centre[i]));
  let queued = false;
  let faces = [];
  const tint = (hex, k) => `rgb(${[1, 3, 5].map((i) => Math.round(parseInt(hex.slice(i, i + 2), 16) * k)).join(" ")})`;
  const draw = () => {
    queued = false;
    const [w, hgt, dpr] = [canvas.clientWidth, canvas.clientHeight, window.devicePixelRatio || 1];
    if (!w) return;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(hgt * dpr)) { canvas.width = Math.round(w * dpr); canvas.height = Math.round(hgt * dpr); }
    const g = canvas.getContext("2d");
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, hgt);
    const scale = (Math.min(w, hgt) / 2 / radius) * 0.92 * view.zoom;
    const [cy, sy, cp, sp] = [Math.cos(view.yaw), Math.sin(view.yaw), Math.cos(view.pitch), Math.sin(view.pitch)];
    const project = ([x, y, z]) => {
      const [px, py, pz] = [x - centre[0], y - centre[1], (z - centre[2]) * (1 + view.spread)];
      const [rx, ry] = [px * cy - py * sy, px * sy + py * cy];
      return [w / 2 + rx * scale, hgt / 2 - (ry * sp + pz * cp) * scale];
    };
    faces = [];
    const eye = [-cp * sy, -cp * cy, sp];
    paintOrder(boxes.filter((b) => !b.keepout || view.keepouts), eye, view.solid).forEach((b) => {
      const v = Array.from({ length: 8 }, (_, i) => project([i & 1 ? b.max[0] : b.min[0], i & 2 ? b.max[1] : b.min[1], i & 4 ? b.max[2] : b.min[2]]));
      const filled = view.solid && !b.wire;
      FACES.forEach((f, n) => { if (!filled || eye[AXIS[n]] * (n % 2 ? 1 : -1) > 0) faces.push({ b, pts: f.map((i) => v[i]), shade: SHADE[n] }); });
    });
    const trace = (pts) => { g.beginPath(); pts.forEach((p, i) => (i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1]))); g.closePath(); };
    faces.forEach((f) => {
      trace(f.pts);
      if (view.solid && !f.b.wire) { g.fillStyle = tint(f.b.fill, f.shade); g.fill(); }
      g.setLineDash(f.b.keepout ? [4, 3] : []);
      g.strokeStyle = f.b.keepout ? "#B45309" : f.b.wire && view.solid ? "#8A8578" : "#16181D";
      g.lineWidth = 0.8;
      g.stroke();
    });
    // The highlighted box goes on top, so that it shows even when another part hides it.
    g.setLineDash([]); g.strokeStyle = "#1D4ED8"; g.lineWidth = 2;
    faces.filter((f) => f.b.name === view.hover).forEach((f) => { trace(f.pts); g.stroke(); });
  };
  const queue = () => { if (!queued) { queued = true; requestAnimationFrame(draw); } };
  const turn = (dx, dy) => { view.yaw += dx * 0.008; view.pitch = Math.max(0, Math.min(Math.PI, view.pitch - dy * 0.008)); queue(); };
  const scaleBy = (k) => { view.zoom = Math.max(0.4, Math.min(12, view.zoom * k)); queue(); };
  const inside = (pts, x, y) => pts.reduce((odd, [ax, ay], i) => { const [bx, by] = pts[(i + 3) % 4]; return (ay > y) !== (by > y) && x < ((bx - ax) * (y - ay)) / (by - ay) + ax ? !odd : odd; }, false);
  let last = null;
  canvas.addEventListener("pointerdown", (e) => { last = e; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener("pointermove", (e) => {
    if (last) { turn(e.clientX - last.clientX, e.clientY - last.clientY); last = e; return; }
    const hit = [...faces].reverse().find((f) => (!f.b.wire || !view.solid) && inside(f.pts, e.offsetX, e.offsetY));
    if ((hit?.b.name || "") !== view.hover) { pick(hit?.b.name || ""); }
  });
  const stop = () => { last = null; };
  canvas.addEventListener("pointerup", stop); canvas.addEventListener("pointercancel", stop);
  canvas.addEventListener("wheel", (e) => { e.preventDefault(); scaleBy(Math.exp(-Math.max(-120, Math.min(120, e.deltaY)) * 0.002)); }, { passive: false });
  canvas.addEventListener("keydown", (e) => {
    const move = { ArrowLeft: [-15, 0], ArrowRight: [15, 0], ArrowUp: [0, -15], ArrowDown: [0, 15] }[e.key];
    if (move) turn(...move); else if (e.key === "+" || e.key === "=") scaleBy(1.2); else if (e.key === "-") scaleBy(1 / 1.2); else return;
    e.preventDefault();
  });
  const select = h("select", { onchange: (e) => pick(e.target.value) }, h("option", { value: "" }, "None"), boxes.map((b) => h("option", { value: b.name }, b.name)));
  function pick(name) {
    view.hover = name; select.value = name;
    const b = boxes.find((x) => x.name === name);
    label.textContent = b ? b.max.map((v, i) => (v - b.min[i]).toFixed(2)).join(" \u00d7 ") + " mm" : "";
    if (b?.keepout && !view.keepouts) { view.keepouts = true; if (box) box.checked = true; }
    queue();
  }
  const box = keepouts ? h("input", { type: "checkbox", onchange: (e) => { view.keepouts = e.target.checked; queue(); } }) : null;
  const spread = h("input", { type: "range", min: 0, max: 8, step: 0.1, value: 0, oninput: (e) => { view.spread = Number(e.target.value); queue(); } });
  const shaded = h("input", { type: "checkbox", checked: true, onchange: (e) => { view.solid = e.target.checked; queue(); } });
  const watcher = new ResizeObserver(queue);
  watcher.observe(canvas);
  cleanup = () => watcher.disconnect();
  return h("div", null, h("div", { class: "tools", style: { "margin-bottom": "10px" } }, h("label", { class: "field" }, "Highlight", select), h("label", { class: "field" }, shaded, h("span", null, "Shaded")), box && h("label", { class: "field" }, box, h("span", null, "Keepouts")),
    h("label", { class: "field" }, "Separate layers", spread), h("button", { class: "button", type: "button", onclick: () => { Object.assign(view, START, { spread: 0 }); spread.value = 0; pick(""); } }, icon("reset"), "Reset view"), label), h("div", { class: "scroll" }, canvas));
}
function files(d) {
  const lists = [["Generated files", d.artifacts, false, `build/${d.slug}`], ["Design files", d.sources, true, `designs/${d.slug}`]];
  const preview = h("div", null, h("p", { class: "empty" }, "Choose a file to preview it."));
  const size = (n) => (n < 1024 ? `${n} B` : `${fmt(n / 1024, 1)} KB`);
  const show = async (path, isDesign, button) => {
    document.querySelectorAll(".files tr[aria-selected]").forEach((x) => x.removeAttribute("aria-selected"));
    button.closest("tr").setAttribute("aria-selected", "true");
    preview.replaceChildren(h("p", { class: "empty" }, "Loading the file"));
    try {
      const text = await (await request(artifactUrl(d.slug, path, { isDesign }))).text();
      const LIMIT = 4000;
      const lines = text.split("\n");
      preview.replaceChildren(h("div", { class: "head", style: { "margin-bottom": "8px" } }, h("h3", { class: "mono" }, path),
        h("a", { href: artifactUrl(d.slug, path, { isDesign, download: true }), download: IS_STATIC && path.split("/").pop() }, "Download"),
        STATIC_META && STATIC_META.provenance_verified !== false && STATIC_META.repo_url && STATIC_META.commit && isDesign && webLink(`${STATIC_META.repo_url}/blob/${encodeURIComponent(STATIC_META.commit)}/designs/${d.slug}/${encodePath(path)}`, "View on GitHub")),
        lines.length > LIMIT && h("p", { class: "muted" }, `Showing the first ${fmt(LIMIT)} of ${fmt(lines.length)} lines.`) || "",
        h("div", { class: "scroll", tabindex: "0", role: "region", "aria-label": path }, codeView(lines.slice(0, LIMIT).join("\n"), path.endsWith(".cir"))));
    } catch (e) { preview.replaceChildren(notice("fault", e.message)); }
  };
  return block("Files", null, h("div", { class: "files" }, h("div", null, lists.map(([name, list, isDesign, where]) => h("div", { style: { "margin-bottom": "20px" } }, h("h3", null, name), h("p", { class: "muted mono", style: { "margin-bottom": "6px" } }, where),
    list.length ? table([{ label: "File", cell: (f) => h("button", { class: "link mono", type: "button", onclick: (e) => show(f.path, isDesign, e.currentTarget) }, f.path) }, { label: "Size", num: true, sort: (f) => f.size, cell: (f) => size(f.size) }], list, { caption: name })
      : h("p", { class: "muted" }, d.manifest.mode === "envelope" ? "An envelope design has no generated files." : "No files yet. Run make emit.")))), preview));
}

/* Live evaluation and static snapshot report */
const verdicts = new Map();
let running = false;
let reportInvoker = null;
function targets(view) { return PRODUCT_SLUGS.has(view) ? [view] : [...PRODUCT_SLUGS]; }
function closeResults() {
  const panel = $("results");
  if (panel.hidden) return;
  panel.hidden = true;
  $("chip").setAttribute("aria-expanded", "false");
  showChip(route().view);
  const back = reportInvoker && document.contains(reportInvoker) ? reportInvoker : $("chip");
  reportInvoker = null;
  back?.focus();
}
function resultsHeader(label) {
  return h("div", { class: "results-head" }, h("strong", null, label),
    h("button", { class: "button icon-only", type: "button", "aria-label": "Close report", title: "Close (Esc)", onclick: closeResults }, icon("x")));
}
function showChip(view) {
  const chip = $("chip");
  const run = $("run");
  const wanted = targets(view);
  const found = wanted.map((x) => verdicts.get(x)).filter(Boolean);
  if (IS_STATIC) return showSnapshot(wanted, found);
  run.hidden = false;
  run.disabled = running;
  run.setAttribute("aria-busy", String(running));
  run.replaceChildren(...(running ? [icon("busy"), "Running evaluation"] : ["Run Live ", h("code", null, "hwc"), " Check"]));
  chip.disabled = !found.length;
  if (!found.length) { chip.replaceChildren("Not evaluated yet"); $("results").hidden = true; chip.setAttribute("aria-expanded", "false"); return; }
  const failed = found.filter((x) => !x.ok).length;
  const sum = (key) => found.reduce((t, x) => t + (x[key] || 0), 0);
  const verdict = failed ? mark("fault", `Failed, ${sum("errors")} errors`)
    : found.length < wanted.length ? mark("none", `Passed ${found.length} of ${wanted.length} designs`)
      : mark("pass", `Passed, ${fmt(sum("elapsed_ms"), 0)} ms`);
  chip.replaceChildren(verdict, icon($("results").hidden ? "down" : "up"));
  if (!$("results").hidden) $("results").replaceChildren(resultsHeader("Live evaluation results"), ...found.map(verdictView));
}
function verdictView(v) {
  if (v.error) return h("div", { style: { "margin-bottom": "18px" } }, h("h2", null, NAMES[v.slug]), notice("fault", h("p", null, `The evaluation did not finish. ${v.error}`)));
  const m = v.manifest_summary;
  const problems = v.steps.flatMap((x) => [...(x.report?.errors || []).map((e) => ["fault", x.name, e]), ...(x.report?.warnings || []).map((e) => ["warn", x.name, e]), ...(!x.ok && x.stderr ? [["fault", x.name, { message: x.stderr }]] : [])]);
  return h("div", { style: { "margin-bottom": "18px" } }, h("div", { class: "head" }, h("h2", null, NAMES[v.slug]), v.ok ? mark("pass", "Passed") : mark("fault", "Failed"),
    h("span", { class: "muted" }, `${m.passed_count ?? 0} of ${m.required_count ?? 0} checks passed, ${v.errors} errors, ${v.warnings} warnings, ${fmt(v.elapsed_ms, 0)} ms`)),
  v.artifacts_stale && notice("warn", "The KiCad files are older than the design, so their audit covers an earlier version. Run ", h("code", null, "make emit"), "."),
  h("div", { style: { "margin-top": "10px" } }, table([
    { label: "Step", cell: (x) => x.name }, { label: "Result", cell: (x) => (x.ok ? mark("pass", "Passed") : mark("fault", "Failed")) }, { label: "Exit code", num: true, cell: (x) => x.exit_code ?? "Did not run" },
    { label: "Errors", num: true, cell: (x) => x.errors }, { label: "Warnings", num: true, cell: (x) => x.warnings }, { label: "Time", num: true, cell: (x) => `${fmt(x.elapsed_ms, 0)} ms` }, { label: "Command", mono: true, cell: (x) => x.command },
  ], v.steps, { caption: "Evaluation steps" })),
  problems.length > 0 && h("div", { style: { "margin-top": "10px" } }, table([
    { label: "Step", cell: (x) => x[1] }, { label: "Level", cell: (x) => (x[0] === "fault" ? mark("fault", "Error") : mark("warn", "Warning")) },
    { label: "Code", mono: true, cell: (x) => [x[2].code, x[2].subcode].filter(Boolean).join(" / ") },
    { label: "Location", mono: true, cell: (x) => { const loc = x[2].location || {}; return [loc.refdes, loc.net, loc.layer].filter(Boolean).join(" \u00b7 ") || x[2].part || "-"; } },
    { label: "Message", cell: (x) => { const fix = x[2].suggested_fix; return h("div", null, x[2].message || "", fix && h("span", { class: "fix-note" }, `Suggested fix: ${fix.action}${fix.target_file ? ` (${fix.target_file})` : ""}`)); } },
  ], problems, { caption: "Errors and warnings" })),
  !IS_STATIC && h("p", { class: "lead", style: { "margin-top": "8px" } }, "This run does not include SPICE simulation, mutation tests, or firmware tests. Run ", h("code", null, "make all"), " for the full set."));
}
/* Exported site: one status button toggles the snapshot report panel. */
let snapshotError = "";
function showSnapshot(wanted, found) {
  const [chip, run, panel] = [$("chip"), $("run"), $("results")];
  const failed = found.filter((x) => !x.ok);
  const verified = STATIC_META && STATIC_META.provenance_verified !== false;
  run.hidden = true;
  chip.setAttribute("aria-expanded", String(!panel.hidden));
  chip.disabled = false;
  chip.replaceChildren(!STATIC_META ? mark("warn", "Report unavailable")
    : snapshotError ? mark("fault", "Snapshot failed to load \u00b7 Report")
      : failed.length ? mark("fault", `Failed, ${failed.reduce((t, x) => t + (x.errors || 0), 0)} errors \u00b7 Report`)
        : found.length < wanted.length ? mark("none", "Loading report")
          : verified ? mark("pass", `Snapshot checks passed (${STATIC_META.short_commit}) \u00b7 Report`)
            : mark("warn", `Unverified snapshot (${STATIC_META.short_commit}) \u00b7 Report`), icon(panel.hidden ? "down" : "up"));
  if (!panel.hidden) {
    panel.replaceChildren(
      resultsHeader(verified ? "G0 snapshot evaluation report" : "Unverified evaluation snapshot"),
      ...(STATIC_META ? [snapshotIntro(), ...found.map(verdictView), fullSuiteBlock()]
        : [notice("warn", h("p", null, "static/static-meta.js could not be loaded. Reload the page to try again."),
          h("button", { class: "button", type: "button", onclick: () => location.reload() }, icon("reset"), "Reload"))]));
  }
}
function snapshotIntro() {
  const g = STATIC_META.gate_summary;
  const verified = STATIC_META.provenance_verified !== false;
  return h("div", { style: { "margin-bottom": "18px" } }, h("h2", null, verified ? "G0 evaluation snapshot" : "Unverified evaluation snapshot"),
    !verified && notice("warn", "This snapshot does not match a clean commit tree. Its provenance is unverified."),
    h("p", { class: "lead" }, "These results were computed before this site was published. They come from commit ",
      webLink(`${STATIC_META.repo_url}/commit/${encodeURIComponent(STATIC_META.commit)}`, h("code", null, STATIC_META.short_commit)),
      `, exported on ${STATIC_META.exported_at_utc.slice(0, 16).replace("T", " at ")} UTC. Nothing runs in your browser.`),
    snapshotError && notice("fault", `The results could not be loaded. ${snapshotError}`),
    h("div", { style: { "margin-top": "10px" } }, table([
      { label: "Ran for this snapshot", cell: (x) => x.label }, { label: "Tool", mono: true, cell: (x) => x.tool },
      { label: "Passed", num: true, cell: (x) => `${x.passed} of ${x.runs}` },
      { label: "Result", cell: (x) => (x.passed === x.runs ? mark("pass", "Passed") : mark("fault", "Failed")) },
    ], g.snapshot_steps, { caption: `Steps in this snapshot, for all ${g.design_count} designs` })));
}
let g0Evidence = null;
function evidenceBlock() {
  if (!g0Evidence) return null;
  const rows = [];
  const mut = g0Evidence.mutate;
  if (mut?.available) rows.push(["Mutation suite", "hwc mutate", `${mut.mutations_caught}/${mut.mutations_applicable} defects, ${mut.invariances_passed}/${mut.invariances_total} invariances`, mut.ok]);
  const sp = g0Evidence.spice;
  if (sp?.available) {
    const entries = Object.values(sp.designs || {});
    const decksOk = entries.reduce((t, x) => t + (x.decks_passed || 0), 0);
    const decksTot = entries.reduce((t, x) => t + (x.decks_total || 0), 0);
    const ctrlOk = entries.reduce((t, x) => t + (x.controls_caught || 0), 0);
    const ctrlTot = entries.reduce((t, x) => t + (x.controls_total || 0), 0);
    rows.push(["SPICE simulations & controls", "hwc spice --verify-controls", `${decksOk}/${decksTot} decks, ${ctrlOk}/${ctrlTot} negative controls`, sp.ok]);
  } else if (sp?.reason) {
    rows.push(["SPICE simulations & controls", "hwc spice", sp.reason, null]);
  }
  const ec = g0Evidence.ec_test;
  if (ec?.available) {
    const passed = (ec.suites || []).filter((x) => x.ok).length;
    rows.push(["C11 ASan/UBSan firmware tests", "make ec-test", `${passed}/${(ec.suites || []).length} suites passed`, ec.ok]);
  }
  const sw = g0Evidence.sw_test;
  if (sw?.available) rows.push(["A/B boot image tests", "make sw-test", sw.ok ? "Passed" : "Failed", sw.ok]);
  if (!rows.length) return null;
  return h("div", { style: { "margin": "14px 0 18px" } }, h("h2", null, "Additional G0 evidence"),
    table([
      { label: "Suite", cell: (r) => r[0] },
      { label: "Tool", mono: true, cell: (r) => r[1] },
      { label: "Detail", cell: (r) => r[2] },
      { label: "Result", cell: (r) => (r[3] === null ? mark("none", "Unavailable") : r[3] ? mark("pass", "Passed") : mark("fault", "Failed")) },
    ], rows, { caption: "Additional G0 evidence" }));
}
function fullSuiteBlock() {
  const g = STATIC_META.gate_summary;
  return h("div", null, evidenceBlock(), h("h2", null, "Full G0 gate"),
    h("p", { class: "lead" }, g.full_suite_note.split("`").map((text, i) => (i % 2 ? h("code", null, text) : text))),
    h("div", { style: { "margin-top": "10px" } }, table([
      { label: "Not in this snapshot", cell: (x) => x.covers }, { label: "Command", mono: true, cell: (x) => x.command },
    ], g.full_suite_steps, { caption: "Steps that this snapshot does not include" })));
}
async function loadSnapshot() {
  try {
    Object.entries(await getJson(apiJsonUrl("evaluations"))).forEach(([slug, verdict]) => verdicts.set(slug, verdict));
    g0Evidence = await getJson(apiJsonUrl("g0_evidence")).catch(() => null);
    snapshotError = "";
  } catch (error) { snapshotError = error.message; }
  showChip(route().view);
  refreshEvidenceSlots();
}
function toggleResults(invoker) {
  const open = $("results").hidden;
  if (open) reportInvoker = invoker || document.activeElement;
  $("results").hidden = !open;
  $("chip").setAttribute("aria-expanded", String(open));
  showChip(route().view);
  if (open) {
    if (snapshotError) loadSnapshot();
    $("results").querySelector(".results-head button")?.focus();
  }
}
async function evaluate() {
  if (running) return;
  running = true;
  showChip(route().view);
  say("Evaluation started");
  const wanted = targets(route().view);
  await Promise.all(wanted.map(async (slug) => {
    try { verdicts.set(slug, await (await request(`api/design/${slug}/evaluate`, { method: "POST" })).json()); } catch (e) { verdicts.set(slug, { slug, ok: false, error: e.message, errors: 1 }); }
  }));
  running = false;
  cache.clear();
  g0Evidence = null;
  await render();
  const failed = wanted.filter((x) => !verdicts.get(x).ok).length;
  $("results").hidden = false;
  $("chip").setAttribute("aria-expanded", "true");
  showChip(route().view);
  refreshEvidenceSlots();
  $("results").querySelector(".results-head button")?.focus();
  say(failed ? `Evaluation finished. ${failed} designs failed.` : "Evaluation finished. Everything passed.");
}
$("run").addEventListener("click", (e) => {
  if (IS_STATIC) toggleResults(e.currentTarget);
  else { reportInvoker = e.currentTarget; evaluate(); }
});
$("chip").addEventListener("click", (e) => toggleResults(e.currentTarget));
document.addEventListener("keydown", (e) => { if (!e.defaultPrevented && e.key === "Escape" && !$("results").hidden) closeResults(); });
document.querySelector(".skip").addEventListener("click", (e) => { e.preventDefault(); $("main").focus(); });
window.addEventListener("hashchange", render);
if (IS_STATIC && STATIC_META) {
  $("ext-links").hidden = false;
  $("ext-links").append(webLink(STATIC_META.org_url, "agentic-hardware"), webLink(STATIC_META.repo_url, "GitHub"));
  loadSnapshot();
}
render();
