"use strict";
/* Hardware & Software Design Workbench — Hardware Journal edition.
 * Zero external dependencies. Every dynamic value is written as a DOM text node, never innerHTML.
 */

const STATIC_META = window.HWC_STATIC || null;
const IS_STATIC = Boolean(STATIC_META) || document.documentElement.dataset.hwcMode === "static";
const G = window.HWC_GRAPHICS;

const NAV_ITEMS = [
  ["overview", "Overview"],
  ["openphone", "OpenPhone"],
  ["reference-usb-pd-sensor-hub", "Sensor Hub"],
  ["toolchain", "How hwc Works"],
];
const ALL_SLUGS = ["openphone-track-b", "openphone-pocket-evt1", "reference-usb-pd-sensor-hub"];
const PRODUCT_SLUGS = new Set(ALL_SLUGS);
const BENCH_SLUG = "openphone-track-b";
const POCKET_SLUG = "openphone-pocket-evt1";
const HUB_SLUG = "reference-usb-pd-sensor-hub";

const NAMES = {
  overview: "Overview",
  openphone: "OpenPhone",
  toolchain: "How hwc Works",
  [BENCH_SLUG]: "OpenPhone — Bench Prototype Circuit",
  [POCKET_SLUG]: "OpenPhone — Pocket Handset Enclosure",
  [HUB_SLUG]: "USB-C Isolated Sensor Hub",
};
const SHORT_NAMES = {
  [BENCH_SLUG]: "Bench Prototype",
  [POCKET_SLUG]: "Pocket Enclosure",
  [HUB_SLUG]: "Sensor Hub",
};
const TRUST_SCOPE_PLAIN = {
  BSP_POWER_THERMAL_ONLY: "Bench bring-up: power, thermal, and OS (boot flash stays on CM5 module)",
  FULL_SUB6_5G_CHIP_DOWN_TARGET: "Pocket handset target: full verified boot planned for 10-layer board",
  REFERENCE_DESIGN_NON_PHONE: "Non-phone example board proving cross-product generality",
};
const OPENPHONE_SECTIONS = [
  ["overview", "Product & Overview", "list"],
  ["enclosure", "3D Enclosure & Fit", "box"],
  ["schematics", "A3 Schematics", "sheet"],
  ["power", "Power & Privacy", "power"],
  ["bom", "Parts & BOM", "table"],
  ["firmware", "Firmware & SPICE", "chip"],
  ["files", "Checks & Files", "file"],
];
const HUB_SECTIONS = [
  ["overview", "Product & Overview", "list"],
  ["schematics", "A3 Schematics", "sheet"],
  ["power", "Power & Isolation", "power"],
  ["bom", "Parts & BOM", "table"],
  ["firmware", "Firmware & SPICE", "chip"],
  ["files", "Checks & Files", "file"],
];
const GLOSSARY = [
  ["Stage gates (G0–G7)", "Eight milestones spanning concept and design freeze (G0), pre-order engineering and PCB layout (G1–G3), first hardware order (G4), bring-up (G5), certification (G6), and long-term sustaining (G7)."],
  ["Bench circuit vs. pocket enclosure", "OpenPhone pairs a probe-friendly 6-layer bench circuit (every pin and wire verified) with a 3D pocket handset enclosure and fit plan (size, heat, battery swell, and 5G antennas) before shrinking into the final phone board."],
  ["Physical privacy kill switch", "A slide switch that cuts power and isolates signals directly in hardware for a camera, microphone, or radio, so software cannot silently turn it back on."],
  ["Openness tiers (O0–O4)", "Rates chip openness: O0 is open hardware, O1 has public docs and open drivers, O2 allows closed firmware blobs behind isolation, and O3–O4 are blocked."],
  ["SPICE & negative controls", "Analog circuit simulation run live in ngspice. Every simulation ships a deliberate fault override that must fail, proving the test catches real defects."],
  ["Single-source pin headers", "Generated C headers (board_pins.h), Zephyr overlays, and Renode stubs emitted directly from the circuit design so hardware and software never drift apart."],
  ["DC circuit solver (MNA)", "Exact linear math that verifies steady voltages, resistor dividers, and tiny off-state leakage currents before any hardware is ordered."],
  ["Model Context Protocol (MCP)", "A standard local interface letting AI coding agents evaluate designs, inspect results, undo bad edits atomically, and export build bundles safely."],
];
const CHECK_GROUPS = {
  NET: "Netlist", PWR: "Power", SEC: "Security", KS: "Kill switches", FW: "Firmware", RF: "Radio",
  MEC: "Mechanics", SPICE: "SPICE", BATT: "Battery safety", CAT: "Catalog", DFM: "Manufacture",
  PD: "USB Power Delivery", STR: "Structure", THM: "Thermal", ENV: "Envelope",
};
const OPENNESS = {
  O0: "Open hardware, no closed firmware",
  O1: "Closed chip, public manual, open driver",
  O2: "Closed firmware file allowed",
  O3: "Blocked",
  O4: "Blocked",
};
const BARRIERS = {
  ovp: "Overvoltage", uvp: "Undervoltage", ocp: "Overcurrent",
  ntc_cutoff: "Hot battery charge cutoff", secondary_protector: "Second battery protector",
  usb_pd_ovp_clamp: "USB overvoltage clamp",
};
const ICONS = {
  check: "M3 8.5l3.2 3.2L13 5", x: "M4 4l8 8M12 4l-8 8",
  alert: "M8 2.5L14.5 13.5h-13zM8 6.5v3.5M8 11.9v.1",
  clock: "M8 14A6 6 0 108 2a6 6 0 000 12zM8 5v3.2l2 1.3",
  minus: "M3.5 8h9", plus: "M3.5 8h9M8 3.5v9",
  fit: "M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10",
  reset: "M3 8a5 5 0 105-5H4M6.2.8L4 3l2.2 2.2",
  download: "M8 2v8M4.8 7L8 10.2 11.2 7M2.5 13.5h11",
  busy: "M8 2a6 6 0 106 6", up: "M4 10l4-4 4 4", down: "M4 6l4 4 4-4",
  list: "M6 4h8M6 8h8M6 12h8M2.5 4h.1M2.5 8h.1M2.5 12h.1",
  box: "M8 1.8l5.5 3.1v6.2L8 14.2 2.5 11.1V4.9zM8 8v6.2M8 8l5.5-3.1M8 8L2.5 4.9",
  sheet: "M2 3h12v10H2zM5 6h3v4H5zM8 8h3.5",
  power: "M9 1.8L3.5 9H8l-1 5.2L12.5 7H8z",
  table: "M2 3h12v10H2zM2 6.4h12M2 9.7h12M6 3v10",
  chip: "M4.5 4.5h7v7h-7zM6.5 4.5v-2M9.5 4.5v-2M6.5 13.5v-2M9.5 13.5v-2M4.5 6.5h-2M4.5 9.5h-2M13.5 6.5h-2M13.5 9.5h-2",
  file: "M3.5 2h6l3 3v9h-9zM9.5 2v3h3",
  arrow: "M3 8h9.5M9 4.5L12.5 8 9 11.5",
};
const SVG_NS = "http://www.w3.org/2000/svg";
const CONCEPT_CAPTION = "Envisioned product concept — hardware not yet ordered or manufactured (Stage\u00a0G0).";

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
const yesNo = (v) => (v ? "Yes" : "No");
const STATUS = {
  passed: ["pass", "check", "Passed"], failed: ["fault", "x", "Failed"],
  waived: ["warn", "alert", "Waived"], unknown: ["warn", "alert", "Unknown"],
};
function mark(kind, text) {
  const name = { pass: "check", warn: "alert", fault: "x", none: "minus", pending: "clock" }[kind];
  return h("span", { class: kind === "pending" ? "warn" : kind }, icon(name), text);
}
function notice(kind, ...kids) {
  return h("div", { class: `notice is-${kind}`, role: kind === "fault" ? "alert" : null }, mark(kind, ""), h("div", null, ...kids));
}
const block = (titleText, lead, ...kids) => h("section", { class: "block" }, h("h2", null, titleText), lead && h("p", { class: "lead" }, lead), ...kids);
const facts = (rows) => h("dl", { class: "facts" }, rows.filter((r) => r[1] !== null && r[1] !== undefined && r[1] !== "")
  .map(([k, v]) => [h("dt", null, k), h("dd", null, v)]));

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

/* Data & URLs */
const cache = new Map();
async function request(url, options) {
  let response;
  try { response = await fetch(url, options); }
  catch { throw new Error(IS_STATIC ? "The file could not be downloaded. Check your connection, then try again." : "The workbench server does not answer. Start it with `make serve`, then try again."); }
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
const apiJsonUrl = (path) => `api/${path}${IS_STATIC ? ".json" : ""}`;
const encodePath = (path) => path.split("/").map(encodeURIComponent).join("/");
const staticFilePath = (path) => path.split("/").map((p) => encodeURIComponent(p.startsWith(".") ? `_dot_${p.slice(1)}` : p)).join("/");
function artifactUrl(slug, path, { isDesign = false, download = false } = {}) {
  if (IS_STATIC) return `files/${slug}/${isDesign ? "design" : "build"}/${staticFilePath(path)}`;
  const query = [isDesign && "src=design", download && "download"].filter(Boolean).join("&");
  return `api/design/${slug}/artifact/${encodePath(path)}${query && `?${query}`}`;
}
const webLink = (url, ...kids) => h(/^https?:\/\//.test(url) ? "a" : "span", { href: /^https?:\/\//.test(url) && url }, ...kids);

/* Routing — unified #/openphone with 100% backward compatibility for legacy slugs */
function safeDecode(part) {
  try { return decodeURIComponent(part); } catch { return null; }
}
function route() {
  const [path, query] = location.hash.replace(/^#\/?/, "").split("?");
  const parts = path.split("/").map(safeDecode);
  const params = new URLSearchParams(query || "");
  if (parts.some((p) => p === null)) return { view: "overview", section: "", detail: "", anchor: "", params };
  const [rawView, rawSec, rawDet] = parts;
  if (!rawView || rawView === "overview") return { view: "overview", section: "", detail: "", anchor: "", params };
  if (rawView === "compare") return { view: "overview", section: "", detail: "", anchor: "compare-section", params };
  if (rawView === "glossary") return { view: "overview", section: "", detail: "", anchor: "glossary", params };
  if (rawView === "toolchain") return { view: "toolchain", section: "", detail: rawSec || "", anchor: rawSec ? `tc-${rawSec}` : "", params };
  if (rawView === "openphone") {
    if (rawSec === "firmware" && rawDet === "files") return { view: "openphone", section: "files", detail: "", anchor: "", params };
    const valid = OPENPHONE_SECTIONS.some((x) => x[0] === rawSec) ? rawSec : "overview";
    return { view: "openphone", section: valid, detail: rawDet || "", anchor: "", params };
  }
  if (rawView === BENCH_SLUG) {
    if (rawSec === "firmware" && rawDet === "files") return { view: "openphone", section: "files", detail: "", anchor: "", params };
    const valid = OPENPHONE_SECTIONS.some((x) => x[0] === rawSec) ? rawSec : "overview";
    return { view: "openphone", section: valid, detail: valid === "bom" && !rawDet ? "bench" : rawDet || "", anchor: "", params };
  }
  if (rawView === POCKET_SLUG) {
    if (rawSec === "firmware" && rawDet === "3d") return { view: "openphone", section: "enclosure", detail: "", anchor: "", params };
    if (rawSec === "firmware" && rawDet === "files") return { view: "openphone", section: "files", detail: "pocket", anchor: "", params };
    if (rawSec === "power") return { view: "openphone", section: "power", detail: "pocket", anchor: "", params };
    if (rawSec === "bom") return { view: "openphone", section: "bom", detail: "pocket", anchor: "", params };
    if (rawSec === "files") return { view: "openphone", section: "files", detail: "pocket", anchor: "", params };
    return { view: "openphone", section: "enclosure", detail: "", anchor: "", params };
  }
  if (rawView === HUB_SLUG) {
    if (rawSec === "firmware" && rawDet === "files") return { view: HUB_SLUG, section: "files", detail: "", anchor: "", params };
    const valid = HUB_SECTIONS.some((x) => x[0] === rawSec) ? rawSec : "overview";
    return { view: HUB_SLUG, section: valid, detail: rawDet || "", anchor: "", params };
  }
  return { view: "overview", section: "", detail: "", anchor: "", params };
}
function href(view, section, detail, params) {
  if (view === "overview") return "#/overview";
  if (view === "compare") return "#/compare";
  if (view === "glossary") return "#/glossary";
  if (view === "toolchain") return `#/toolchain${section ? `/${encodeURIComponent(section)}` : ""}`;
  if (view === BENCH_SLUG) return href("openphone", section === "firmware" && detail === "3d" ? "enclosure" : section, section === "bom" && !detail ? "bench" : detail, params);
  if (view === POCKET_SLUG) {
    if (section === "bom") return href("openphone", "bom", "pocket", params);
    if (section === "power") return href("openphone", "power", "pocket", params);
    if (section === "files") return href("openphone", "files", "pocket", params);
    return href("openphone", "enclosure", "", params);
  }
  const query = new URLSearchParams(Object.entries(params || {}).filter(([, v]) => v)).toString();
  return `#/${view}/${section || "overview"}${detail ? `/${encodeURIComponent(detail)}` : ""}${query ? `?${query}` : ""}`;
}
function renderSidebar(r) {
  const isProduct = r.view === "openphone" || r.view === HUB_SLUG;
  if (!isProduct) {
    $("sections").hidden = true;
    $("sections").replaceChildren();
    return;
  }
  const items = r.view === "openphone" ? OPENPHONE_SECTIONS : HUB_SECTIONS;
  $("sections").hidden = false;
  $("sections").replaceChildren(...items.map(([id, name, glyph]) =>
    h("a", { href: href(r.view, id), "aria-current": r.section === id && "page" }, icon(glyph), name)));
}

let drawing = 0;
let cleanup = null;
async function render() {
  const r = route();
  const turn = ++drawing;
  cleanup?.(); cleanup = null;
  $("products").replaceChildren(...NAV_ITEMS.map(([id, name]) => h("a", {
    href: href(id), "aria-current": id === r.view && "page",
  }, name)));
  renderSidebar(r);
  document.title = `${NAMES[r.view] || "Overview"} | hwc`;
  showChip(r.view);
  const main = $("main");
  main.replaceChildren(h("div", { class: "skeleton", "aria-label": "Loading" }, [42, 74, 64, 82, 56].map((w) => h("i", { style: { width: `${w}%` } }))));
  try {
    let page;
    if (r.view === "overview" || r.view === "toolchain") {
      const data = await getJson(apiJsonUrl("designs"));
      if (turn !== drawing) return;
      page = r.view === "overview" ? overviewLanding(data) : toolchainPage(data);
    } else if (r.view === "openphone") {
      const [bench, pocket, summary] = await Promise.all([
        getJson(apiJsonUrl(`design/${BENCH_SLUG}`)),
        getJson(apiJsonUrl(`design/${POCKET_SLUG}`)),
        getJson(apiJsonUrl("designs")),
      ]);
      if (turn !== drawing) return;
      page = openphoneRoute(bench, pocket, summary.track_a, r);
    } else {
      const data = await getJson(apiJsonUrl(`design/${HUB_SLUG}`));
      if (turn !== drawing) return;
      page = hubRoute(data, r);
    }
    main.replaceChildren(...[page].flat(Infinity).filter(Boolean));
    if (r.anchor) document.getElementById(r.anchor)?.scrollIntoView({ block: "start" });
    else main.scrollTop = 0;
    refreshEvidenceSlots();
    main.dispatchEvent(new Event("shown"));
  } catch (error) {
    if (turn !== drawing) return;
    main.replaceChildren(h("div", { class: "editorial" },
      h("h1", null, "This page could not be loaded"),
      notice("fault", h("p", null, error.message), h("button", { class: "button", type: "button", onclick: render }, icon("reset"), "Try again"))));
  }
}

const titleBlock = (d, text, lead) => [
  h("h1", null, text),
  h("p", { class: "lead" }, lead),
  d?.artifacts_stale && notice("warn", "The files in ", h("code", null, `build/${d.slug}`), " are older than the design. Run ", h("code", null, "make emit"), " to update them."),
];

/* Overview landing page — Hardware Journal editorial flow */
function overviewLanding(data) {
  const bySlug = Object.fromEntries(data.designs.map((d) => [d.slug, d]));
  const bench = bySlug[BENCH_SLUG];
  const pocket = bySlug[POCKET_SLUG];
  const hub = bySlug[HUB_SLUG];
  const totalPassed = data.designs.reduce((t, d) => t + (d.denominator_summary?.passed_count ?? 0), 0);
  const totalRequired = data.designs.reduce((t, d) => t + (d.denominator_summary?.required_count ?? 0), 0);
  const allG0 = data.designs.length > 0 && data.designs.every((d) => d.denominator_ok && d.gate === "G0");
  const unavailable = data.designs.length === 0 || data.designs.some((d) => !(d.denominator_summary?.required_count > 0));
  const noOrders = data.designs.length > 0 && data.designs.every((d) => d.po_status === "ZERO_POS_PLACED");
  const orderText = noOrders ? "Zero hardware ordered yet." : "Check design files for current purchase-order status.";
  const g0Note = unavailable
    ? `Stage G0 checks unavailable right now. ${orderText}`
    : allG0
      ? `Stage G0 complete: ${totalPassed}/${totalRequired} checks passing. ${orderText}`
      : `Stage G0 failing (${totalPassed}/${totalRequired} checks passing). ${orderText}`;
  const scrollSame = (hash, id) => () => { if (location.hash === hash) document.getElementById(id)?.scrollIntoView({ block: "start" }); };
  const hasLive = ALL_SLUGS.some((s) => verdicts.has(s));

  const sets = new Map();
  data.families.forEach((f) => { const key = f.in.join("|"); sets.set(key, [...(sets.get(key) || []), f.id]); });
  const groups = [...sets].sort((a, b) => b[0].split("|").length - a[0].split("|").length || b[1].length - a[1].length);
  const slugs = data.designs.map((d) => d.slug);
  const valNode = (v) => (v === null || v === undefined ? h("span", { class: "muted" }, "None")
    : Array.isArray(v) ? (v.length ? v.map((x) => h("div", null, x)) : h("span", { class: "muted" }, "None")) : String(v));
  let lastSec = null;
  const matrixTable = h("div", { class: "scroll", tabindex: "0", role: "region", "aria-label": "Design comparison" },
    h("table", { class: "matrix" },
      h("thead", null, h("tr", null, h("th", { scope: "col" }, "Property"), slugs.map((x) => h("th", { scope: "col" }, h("a", { href: href(x, "overview") }, SHORT_NAMES[x] || NAMES[x]))))),
      h("tbody", null, data.matrix.map((row) => {
        const hdr = row.section !== lastSec && h("tr", { class: "group" }, h("th", { colspan: slugs.length + 1, scope: "colgroup" }, row.section));
        lastSec = row.section;
        return [hdr, h("tr", null, h("th", { scope: "row" }, row.label), slugs.map((x) => h("td", null, valNode(row.values[x]))))];
      }))));

  return h("div", { class: "editorial" },
    bench?.artifacts_stale && notice("warn", "The files in ", h("code", null, `build/${bench.slug}`), " are older than the design. Run ", h("code", null, "make emit"), " to update them."),
    h("section", { class: "hero" },
      h("div", null,
        h("h1", null, "Design real hardware and software with an AI agent."),
        h("p", { class: "hero-lead" }, "hwc helps you take an electronic product from a blank sheet through verified schematics, simulations, 3D enclosure fit, and firmware — before ordering the first physical prototype."),
        h("div", { class: "hero-actions" },
          h("a", { class: "button primary", href: href("openphone") }, "Explore OpenPhone"),
          h("a", { class: "btn-quiet", href: href("toolchain") }, "How to design your own")),
        h("p", { class: "honest-note" },
          h("span", { class: "honest-dot", "aria-hidden": "true" }),
          h("span", null, `Current focus: all pre-first-order hardware & software (${g0Note})`))),
      h("figure", { class: "plate" },
        h("img", { src: "static/assets/openphone-vision.png", alt: "Envisioned concept of OpenPhone, a modern matte slate aluminum 5G privacy smartphone with five physical kill switches along the left edge", width: 1200, height: 900 }),
        h("figcaption", null,
          h("span", { class: "concept-tag" }, "Envisioned product concept"),
          h("span", null, "OpenPhone 5G · Hardware not yet ordered or manufactured")))),

    h("section", { class: "journal-band tight-top" },
      h("div", { class: "band-head" },
        h("h2", null, "Where this project stands today"),
        h("p", null, "The full vision covers a product's whole lifecycle — from concept through bring-up, testing, and repairable sustaining. Right now, our active scope is everything in hardware and software you can finish before ordering the first board.")),
      G.journeyDiagram({ passedCount: totalPassed, requiredCount: totalRequired, allPassed: allG0, unavailable, noOrders })),

    h("section", { class: "journal-band" },
      h("div", { class: "band-head" },
        h("h2", null, "Five ways to explore"),
        h("p", null, "Pick the starting point that matches what you came to do.")),
      h("ul", { class: "pathway-list" },
        pathwayRow("Curious what these products look like?",
          "See OpenPhone and the USB-C Sensor Hub as envisioned products: privacy goals, physical proportions, 3D enclosure, and honest pre-order status.",
          [h("a", { href: href("openphone") }, "OpenPhone vision"), h("a", { href: href(HUB_SLUG, "overview") }, "Sensor Hub vision")]),
        pathwayRow("Want to design your own hardware?",
          "Learn how one product description and an AI agent compile schematics, BOMs, simulations, and matching firmware before ordering parts.",
          [h("a", { href: href("toolchain") }, "How hwc Works"), h("a", { href: href("toolchain", "quickstart") }, "Run locally")]),
        pathwayRow("Reviewing circuits, simulations, or 3D fit?",
          "Open clickable A3 schematics, trace nets, inspect grouped BOM datasheets, check live SPICE margins, and rotate the watertight 3D case.",
          [h("a", { href: href("openphone", "schematics") }, "Schematics"), h("a", { href: href("openphone", "enclosure") }, "3D enclosure"), h("a", { href: href("openphone", "bom") }, "BOM")]),
        pathwayRow("Writing firmware or OS software early?",
          "Inspect single-source C pin headers, STM32 pinmux and I2C timing, Zephyr overlays, C11 safety tests, and A/B boot image tools.",
          [h("a", { href: href("openphone", "firmware") }, "Pinmux & SPICE"), h("a", { href: href("openphone", "files") }, "Generated code")]),
        pathwayRow("Connecting an AI agent or auditing safety?",
          "Explore the 4-verb Model Context Protocol (MCP) interface with instant undo, kill-switch isolation, and non-vacuous verification proofs.",
          [h("a", { href: href("toolchain", "mcp") }, "MCP interface"),
            h("button", { class: "link", type: "button", onclick: (e) => {
              if (IS_STATIC || hasLive) { if ($("results").hidden) toggleResults(e.currentTarget); else $("results").querySelector(".results-head button")?.focus(); }
              else { reportInvoker = e.currentTarget; evaluate(); }
            } }, IS_STATIC ? "Snapshot report" : hasLive ? "Live results" : "Run live checks")]))),

    h("section", { class: "journal-band" },
      h("div", { class: "band-head" },
        h("h2", null, "Two sample products built with hwc"),
        h("p", null, "One engine compiles both a full open 5G smartphone and a compact industrial USB-C sensor controller — proving nothing in hwc is hard-wired to one product.")),

      h("article", { class: "showcase" },
        h("div", { class: "showcase-copy" },
          h("h3", null, "OpenPhone — Open 5G Privacy Smartphone"),
          h("p", { class: "summary" }, "A modern, full Sub-6 5G smartphone designed for privacy and repairability: five physical slide switches that cut power directly to the modem, Wi-Fi/BT, microphone, camera, and GPS; a TROPIC01 hardware root of trust; mainline Linux (postmarketOS); and a sturdy 11 mm CNC aluminum chassis."),
          h("div", { class: "spec-line" },
            h("span", null, h("strong", null, "74 × 154 × 11.0 mm"), " enclosure"),
            h("span", null, h("strong", null, "5"), " physical kill switches"),
            h("span", null, h("strong", null, "4,636 mAh"), " battery"),
            h("span", null, h("strong", null, "$580"), " target BOM (qty 100)")),
          h("div", { class: "pair-notes" },
            h("div", null, h("strong", null, "Bench Prototype Circuit: "), `${bench?.denominator_summary?.passed_count ?? 0}/${bench?.denominator_summary?.required_count ?? 0} Stage G0 checks · ${bench?.layer_count ?? 6}-layer probe-friendly bring-up board verifying power, privacy switches, 5G path, SPICE faults, and firmware before shrinking into a tight phone PCB.`),
            h("div", null, h("strong", null, "Pocket Handset Enclosure & Fit Plan: "), `${pocket?.denominator_summary?.passed_count ?? 0}/${pocket?.denominator_summary?.required_count ?? 0} Stage G0 checks · watertight 3D CNC chassis, ${pocket?.layer_count ?? 10}-layer HDI stackup, battery swell margin, 5G antenna slits, and thermal budget.`),
            data.track_a && h("div", null, h("strong", null, "Early Compute Module Note: "), `Off-the-shelf ${data.track_a.selected_som.vendor} ${data.track_a.selected_som.model} (${data.track_a.selected_som.soc}) selected for early Linux and thermal tests (${data.track_a.po_status === "ZERO_POS_PLACED" ? "no purchase orders placed" : words(data.track_a.po_status || "see design file")}).`)),
          h("div", { class: "showcase-actions" },
            h("a", { class: "button primary", href: href("openphone") }, "Explore OpenPhone"),
            h("a", { href: href("openphone", "schematics") }, "A3 schematics"),
            h("a", { href: href("openphone", "enclosure") }, "3D enclosure"),
            h("a", { href: href("openphone", "power") }, "Privacy switches"))),
        h("div", { class: "showcase-media" },
          h("figure", { class: "plate plate-cad" },
            h("img", { src: "api/mcad/pocket/iso.png", alt: "Real sculta 3D CAD isometric render of the OpenPhone CNC aluminum enclosure", width: 960, height: 960, loading: "lazy" }),
            h("figcaption", null, "Real watertight 3D CAD model exported by sculta (74 × 154 × 11.0 mm).")),
          h("div", { class: "showcase-thumbs" },
            h("a", { class: "thumb-plate", href: href("openphone", "enclosure") },
              h("img", { src: "api/mcad/pocket/quad.png", alt: "Four orthographic CAD views of the OpenPhone enclosure", width: 960, height: 960, loading: "lazy" }),
              h("span", null, "Four-view CAD drawing")),
            h("a", { class: "thumb-plate", href: href("openphone", "schematics") },
              h("img", { src: `api/design/${BENCH_SLUG}/schematic/root.svg`, alt: "Generated A3 root schematic sheet map for OpenPhone bench prototype", loading: "lazy" }),
              h("span", null, "10-sheet A3 schematic map"))))),

      h("article", { class: "showcase flip" },
        h("div", { class: "showcase-copy" },
          h("h3", null, "USB-C Isolated Sensor Hub"),
          h("p", { class: "summary" }, "A simpler, compact industrial controller powered over USB-C Power Delivery (5 V / 9 V). It protects power inputs against 28 V faults, monitors current, and keeps its external sensor bus safely isolated until firmware enables it — with no battery, no cellular modem, and no slide kill switches."),
          h("div", { class: "spec-line" },
            h("span", null, h("strong", null, "4-layer"), " PCB (80 × 60 mm)"),
            h("span", null, h("strong", null, `${hub?.denominator_summary?.passed_count ?? 0}/${hub?.denominator_summary?.required_count ?? 0}`), " Stage G0 checks"),
            h("span", null, h("strong", null, `${hub?.part_count ?? 0}`), " listed parts"),
            h("span", null, h("strong", null, "STM32U575"), " controller")),
          h("div", { class: "pair-notes" },
            h("div", null, h("strong", null, "Why it is here: "), "This board proves hwc is a general-purpose hardware and software tool — not a one-off phone script. If you want to design your own sensor node, controller, or USB-C gadget, this is the easiest example to start from.")),
          h("div", { class: "showcase-actions" },
            h("a", { class: "button primary", href: href(HUB_SLUG, "overview") }, "Explore Sensor Hub"),
            h("a", { href: href(HUB_SLUG, "schematics") }, "A3 schematics"),
            h("a", { href: href(HUB_SLUG, "bom") }, "Parts & BOM"),
            h("a", { href: href(HUB_SLUG, "firmware", "spice") }, "SPICE simulation"))),
        h("div", { class: "showcase-media" },
          h("figure", { class: "plate" },
            h("img", { src: "static/assets/sensor-hub-vision.png", alt: "Envisioned concept of the compact USB-C Isolated Sensor Hub circuit board in an aluminum frame", width: 1200, height: 900, loading: "lazy" }),
            h("figcaption", null, CONCEPT_CAPTION)),
          h("div", { class: "showcase-thumbs" },
            h("a", { class: "thumb-plate", href: href(HUB_SLUG, "schematics", "usb_pd") },
              h("img", { src: `api/design/${HUB_SLUG}/schematic/usb_pd.svg`, alt: "Generated USB-C Power Delivery schematic sheet for the Sensor Hub", loading: "lazy" }),
              h("span", null, "USB-C PD schematic sheet")),
            h("a", { class: "thumb-plate", href: href(HUB_SLUG, "schematics", "root") },
              h("img", { src: `api/design/${HUB_SLUG}/schematic/root.svg`, alt: "Root sheet hierarchy for the USB-C Isolated Sensor Hub", loading: "lazy" }),
              h("span", null, "Full 4-sheet overview")))))),

    h("section", { class: "journal-band", id: "compare-section" },
      h("div", { class: "band-head" },
        h("h2", null, "Compare all three Stage G0 designs"),
        h("p", null, "Listed part totals reflect only components declared in each design file; plug-in modules, PCBs, and assembly are separate.")),
      matrixTable,
      h("details", { class: "disclosure", style: { "margin-top": "16px" } },
        h("summary", null, `Show all ${data.families.length} check families across designs (cross-product proof INV-3)`),
        h("p", { class: "lead" }, "Invariant INV-3 proves the compiler works across unlike products: each check family runs only on designs that declare that feature."),
        table([
          { label: "Runs on", cell: ([key]) => (key.split("|").length === slugs.length ? "All 3 designs" : key.split("|").map((x) => h("div", null, SHORT_NAMES[x] || NAMES[x] || x))) },
          { label: "Families", num: true, cell: ([, ids]) => ids.length },
          { label: "Check families", cell: ([, ids]) => h("ul", { class: "names mono" }, ids.map((id) => h("li", null, id))) },
        ], groups, { caption: "Shared and product-specific checks", cls: "families" }))),

    h("section", { class: "journal-band", id: "glossary" },
      h("div", { class: "band-head" },
        h("h2", null, "Key terms in plain language"),
        h("p", null, "Short definitions of the hardware, software, and safety terms used throughout this workbench.")),
      h("dl", { class: "glossary" }, GLOSSARY.map(([term, def]) => h("div", { class: "glossary-item" }, h("dt", null, term), h("dd", null, def))))),
    h("p", { class: "muted", style: { "margin-top": "36px", "font-size": "13.5px" } },
      "Shortcut links: ", h("a", { href: href("compare"), onclick: scrollSame("#/compare", "compare-section") }, "Comparison matrix"), " · ",
      h("a", { href: href("glossary"), onclick: scrollSame("#/glossary", "glossary") }, "Glossary"), " · ",
      h("a", { href: href("toolchain") }, "How hwc Works")));
}
function pathwayRow(heading, text, links) {
  return h("li", { class: "pathway-row" }, h("h3", null, heading), h("p", null, text), h("div", { class: "pathway-links" }, links));
}

/* Unified OpenPhone product view */
function openphoneRoute(bench, pocket, trackA, r) {
  if (r.section === "enclosure") return openphoneEnclosure(pocket);
  if (r.section === "schematics") return schematics(bench, r);
  if (r.section === "power") return openphonePower(bench, pocket, r);
  if (r.section === "bom") return openphoneBom(bench, pocket, r);
  if (r.section === "firmware") return openphoneFirmware(bench, pocket, r);
  if (r.section === "files") return openphoneFiles(bench, pocket, r);
  return openphoneOverview(bench, pocket, trackA);
}
function openphoneOverview(bench, pocket, trackA) {
  const bPass = bench.denominator.summary.passed_count ?? 0;
  const bReq = bench.denominator.summary.required_count ?? 0;
  const pPass = pocket.denominator.summary.passed_count ?? 0;
  const pReq = pocket.denominator.summary.required_count ?? 0;
  const hasErr = Boolean(bench.denominator.error || pocket.denominator.error);
  const allOk = !hasErr && bench.denominator.ok && pocket.denominator.ok;
  const noOrders = bench.manifest.po_status === "ZERO_POS_PLACED" && pocket.manifest.po_status === "ZERO_POS_PLACED";
  const orderText = noOrders ? "Zero hardware ordered yet." : "Check design files for purchase-order status.";
  const statusLine = hasErr
    ? `Stage G0 checks unavailable (${bPass}/${bReq} bench, ${pPass}/${pReq} pocket). ${orderText}`
    : allOk
      ? `Stage G0 passed (${bPass}/${bReq} bench circuit checks, ${pPass}/${pReq} pocket enclosure checks). ${orderText}`
      : `Stage G0 failing (${bPass}/${bReq} bench circuit checks, ${pPass}/${pReq} pocket enclosure checks). ${orderText}`;
  const hasSummary = bench.artifacts?.some((a) => a.path === "DESIGN_SUMMARY.md");
  const hasBomCsv = bench.artifacts?.some((a) => a.path === "bom_grouped.csv");
  const stale = Boolean(bench.artifacts_stale);
  const hasPins = Boolean(bench.artifacts?.some((a) => a.path === "board_pins.h"));
  const hasOverlay = Boolean(bench.artifacts?.some((a) => a.path === "controller.overlay") && bench.artifacts?.some((a) => a.path === "platform.repl"));
  return h("div", { class: "editorial" },
    bench.artifacts_stale && notice("warn", "The files in ", h("code", null, `build/${bench.slug}`), " are older than the design. Run ", h("code", null, "make emit"), " to update them."),
    h("section", { class: "hero" },
      h("div", null,
        h("h1", null, "OpenPhone"),
        h("p", { class: "hero-lead" }, "A modern, full Sub-6 5G, open, privacy-focused smartphone built around five physical hardware kill switches, a TROPIC01 hardware root of trust, mainline Linux (postmarketOS), and a repairable 11 mm CNC aluminum chassis."),
        h("div", { class: "hero-actions" },
          h("a", { class: "button primary", href: href("openphone", "enclosure") }, icon("box"), "Explore 3D enclosure"),
          h("a", { class: "btn-quiet", href: href("openphone", "schematics") }, "Open A3 schematics")),
        h("p", { class: "honest-note" },
          h("span", { class: "honest-dot", "aria-hidden": "true" }),
          h("span", null, statusLine))),
      h("figure", { class: "plate" },
        h("img", { src: "static/assets/openphone-vision.png", alt: "Envisioned concept of OpenPhone showing its matte aluminum frame and five terracotta-accented privacy slide switches", width: 1200, height: 900 }),
        h("figcaption", null, CONCEPT_CAPTION))),

    h("div", { class: "quick-actions" },
      hasSummary && h("a", { class: "button", href: artifactUrl(BENCH_SLUG, "DESIGN_SUMMARY.md") }, icon("file"), "Read bench summary"),
      hasBomCsv && h("a", { class: "button", href: artifactUrl(BENCH_SLUG, "bom_grouped.csv", { download: true }), download: IS_STATIC && "bom_grouped.csv" }, icon("download"), "Download bench BOM (.csv)"),
      h("a", { class: "button", href: href("openphone", "power") }, icon("power"), "Power & kill switches"),
      h("a", { class: "button", href: href("openphone", "firmware") }, icon("chip"), "Firmware & SPICE")),

    h("section", { class: "journal-band tight-top" },
      h("div", { class: "band-head" },
        h("h2", null, "Five physical privacy switches"),
        h("p", null, "Unlike software mute toggles, every slide switch physically cuts the supply rail and isolates crossing signals — verified to <= 50 µA off-state leakage.")),
      G.killSwitchDiagram()),

    h("section", { class: "journal-band" },
      h("div", { class: "band-head" },
        h("h2", null, "Why OpenPhone has two pre-order designs"),
        h("p", null, "Building a pocket smartphone right away makes early bench probing difficult. OpenPhone keeps risk low by proving the full circuit on a larger 6-layer bench board while simultaneously locking the final pocket-sized 3D enclosure and thermal limits.")),
      h("div", { class: "scope-grid" },
        h("div", { class: "scope-box" },
          h("h3", null, "1. Bench Prototype Circuit (6-layer FR-4)"),
          h("p", { class: "muted", style: { "margin-bottom": "10px" } }, `${bPass}/${bReq} Stage G0 checks · ${bench.bom.length} listed parts · ${bench.net_count} nets`),
          h("ul", null,
            h("li", null, "Tests USB-C PD 28 V eFuse protection, 45 °C battery cutoff, and five physical kill switches"),
            h("li", null, "STM32U585 embedded controller, TROPIC01 root of trust, and USB-only Sub-6 5G modem path"),
            h("li", null, "4 live ngspice-45 simulation decks with fault negative controls + 10 A3 schematic sheets")),
          h("p", { style: { "margin-top": "12px" } }, h("a", { href: href("openphone", "schematics") }, "Open A3 schematics"), " · ", h("a", { href: href("openphone", "bom", "bench") }, "Bench BOM"))),
        h("div", { class: "scope-box is-next" },
          h("h3", null, "2. Pocket Handset Enclosure & Fit Plan (10-layer HDI)"),
          h("p", { class: "muted", style: { "margin-bottom": "10px" } }, `${pPass}/${pReq} Stage G0 checks · 74.0 × 154.0 × 11.00 mm nominal`),
          h("ul", null,
            h("li", null, "Watertight sculta CNC 6061-T6 aluminum chassis (11.45 mm worst-case vs 11.50 mm limit)"),
            h("li", null, "4,636 mAh Li-Po cavity with 19.5% free swell headroom (>= 10% requirement)"),
            h("li", null, "Full Sub-6 5G 4×4 MIMO antenna slits, n71/n77/n78/GNSS bands, and <= 3.2 W thermal budget")),
          h("p", { style: { "margin-top": "12px" } }, h("a", { href: href("openphone", "enclosure") }, "Open 3D enclosure"), " · ", h("a", { href: href("openphone", "bom", "pocket") }, "Target parts")))),
      trackA && trackACallout(trackA)),

    h("section", { class: "journal-band" },
      h("h2", null, "Software & firmware already written before ordering hardware"),
      h("p", { class: "lead" }, "Both hardware and software move forward together from one source of truth."),
      h("div", { id: "op-sw-slot", "data-stale": String(stale), "data-pins": String(hasPins), "data-overlay": String(hasOverlay) },
        openphoneSoftwareTable({ stale, hasPins, hasOverlay }))),

    briefBlock(bench, "Bench Prototype Circuit — product brief"),
    briefBlock(pocket, "Pocket Handset Enclosure — product brief"),
  );
}
function openphoneSoftwareTable({ stale, hasPins, hasOverlay }) {
  const ec = g0Evidence?.ec_test;
  const sw = g0Evidence?.sw_test;
  const pinsStatus = stale ? mark("warn", "Stale — run make emit") : hasPins ? mark("none", "Emitted with make emit") : mark("warn", "Not emitted");
  const overlayStatus = stale ? mark("warn", "Stale — run make emit") : hasOverlay ? mark("none", "Emitted with make emit") : mark("warn", "Not emitted");
  const ecStatus = ec?.available ? (ec.ok ? mark("pass", "C11 ASan/UBSan passed") : mark("fault", "C11 tests failed")) : mark("none", "Run make ec-test");
  const swStatus = sw?.available ? (sw.ok ? mark("pass", "Unit tests passed") : mark("fault", "Unit tests failed")) : mark("none", "Run make sw-test");
  return table([
    { label: "Artifact", mono: true, cell: (r) => r[0] },
    { label: "What it does", cell: (r) => r[1] },
    { label: "Stage G0 status", cell: (r) => r[2] },
  ], [
    ["board_pins.h", "Auto-generated C pin definitions and decoded I2C clock constants, byte-synced to firmware.", pinsStatus],
    ["controller.overlay / platform.repl", "Zephyr devicetree overlay and Renode simulator stub emitted directly from the circuit design.", overlayStatus],
    ["firmware/openphone-ec/", "STM32U585 embedded controller safety, I2C timing, SHA-256, and verified-boot code.", ecStatus],
    ["software/ab/ab_image.py", "Byte-compatible OPBN/OPEM dual-slot A/B boot image packager and anti-rollback verifier.", swStatus],
    ["software/pmos/device-openphone-v1/", "postmarketOS device package targeting mainline Linux (1080×2400, Panthor GPU, verity hook).", mark("none", "Scaffold in repo")],
  ], { caption: "Pre-order software artifacts" });
}
function trackACallout(a) {
  const som = a.selected_som;
  const statusText = a.status === "SELECTED_PENDING_RESTOCK_ETA" ? "Selected (awaiting restock)" : words(a.status || "Unknown");
  return h("aside", { class: "track-a-callout", "aria-label": "Early compute module note" },
    h("h3", null, `Early Linux compute module: ${som.vendor} ${som.model} (${som.sku})`),
    h("p", null, `An off-the-shelf ${som.soc} module (${som.ram_gb} GB RAM, ${som.emmc_gb} GB eMMC, ${som.openness_tier} openness) selected for early postmarketOS, power, and thermal characterization alongside the bench board. ${a.trust_scope_limit?.reason || ""}`),
    h("div", { class: "track-a-meta" },
      h("span", null, `Status: ${statusText}`),
      h("span", null, `Purchase orders: ${a.po_status === "ZERO_POS_PLACED" ? "None placed" : words(a.po_status || "See design file")}`),
      h("span", null, "Full EC-verified boot moves to the final pocket board")));
}

function openphoneEnclosure(pocket) {
  const mech = pocket.mechanics;
  const pcb = pocket.stackup;
  return [
    ...titleBlock(pocket, "OpenPhone — 3D Enclosure & Physical Fit",
      "Watertight CNC aluminum chassis, 10-layer HDI mainboard stackup, battery swell margin, antenna bands, and thermal limits."),
    h("div", { style: { "margin-top": "28px" } }, solid(pocket)),
    h("div", { class: "columns" },
      pcb && block("10-layer HDI PCB stack", `${pcb.layer_count} layers, ${pcb.stackup_code}. Thickness drawn to scale.`, stackupDrawing(pcb), h("div", { class: "pad" }, facts([
        ["Laminate", pcb.laminate], ["Finished thickness", `${pcb.nominal_thickness_mm} mm \u00b1${pcb.tolerance_pct}%`],
        ["Flammability", pcb.ul94_rating], ["Minimum trace / space", `${pcb.min_trace_um} / ${pcb.min_space_um} \u00b5m`],
        ["Minimum drill", `${pcb.min_drill_mm} mm`], ["Microvias", pcb.microvias_allowed ? "Allowed" : "Not allowed"],
        ["Controlled impedance", (pcb.impedances || []).map((z) => h("div", null, `${z.target_ohm} \u03a9 ${words(z.mode)}, ${z.trace_width_mm} mm trace${z.gap_mm ? `, ${z.gap_mm} mm gap` : ""}`))],
      ]))),
      mech && h("div", null, heightBlock(mech), batteryCavityBlock(mech, pocket.budget), thermalBlock(mech))),
    pocket.high_speed_buses.length > 0 && highSpeedBlock(pocket),
    pocket.clocks.length > 0 && clocksBlock(pocket),
    pocket.rf_chains.length > 0 && radioBlock(pocket),
    mech?.fpc_routes?.length > 0 && fpcBlock(mech),
    mech?.assembly_steps?.length > 0 && assemblyBlock(mech),
  ];
}
function openphonePower(bench, pocket, r) {
  if (r?.detail === "pocket") $("main").addEventListener("shown", () => document.getElementById("pocket-power")?.scrollIntoView({ block: "start" }), { once: true });
  return [
    ...titleBlock(bench, "OpenPhone — Power, Domains & Privacy Switches",
      `${bench.rails.length} power rails, ${bench.domains.length} trust domains, and ${bench.kill_switches.length} physical hardware kill switches.`),
    block("How the five physical kill switches protect you", null, G.killSwitchDiagram()),
    block("Power rail tree", "Bars show steady (solid) and burst (light) load as a share of each rail's rated current.", railTree(bench)),
    bench.sequencing_edges?.length > 0 && sequencingBlock(bench),
    domainBlock(bench),
    isolationBlock(bench),
    bootDebugBlock(bench),
    protectionBlock(bench),
    pocket.manifest.boot_policy && h("section", { class: "block", id: "pocket-power" },
      h("h2", null, "Pocket handset target policies"),
      h("p", { class: "lead" }, "Target security policies locked for the final pocket phone board."),
      h("div", { class: "columns" },
        h("div", { class: "card-box" }, h("h3", { style: { "margin-bottom": "8px" } }, "Boot policy"), facts([
          ["Measured boot", pocket.manifest.boot_policy.measured_boot ? mark("pass", "Enabled") : mark("warn", "Disabled")],
          ["Anti-rollback counters", pocket.manifest.boot_policy.anti_rollback_counters ? mark("pass", "Enabled") : mark("warn", "Disabled")],
          ["Boot flash layer", words(pocket.manifest.boot_policy.boot_flash_layer)],
        ])),
        pocket.manifest.debug_policy && h("div", { class: "card-box" }, h("h3", { style: { "margin-bottom": "8px" } }, "Debug policy"), facts([
          ["Production fuse locked", pocket.manifest.debug_policy.production_fuse_locked ? mark("pass", "Locked") : mark("warn", "Not yet locked")],
          ["SWD gated or removable", pocket.manifest.debug_policy.swd_gated_or_removable ? mark("pass", "Yes") : mark("fault", "No")],
        ])))),
  ];
}
function openphoneBom(bench, pocket, r) {
  const initial = r.detail === "pocket" ? "pocket" : "bench";
  const initialPart = r.params.get("part") || "";
  const body = h("div");
  const show = (id, partRef = "") => {
    body.replaceChildren(...[bomBody(id === "pocket" ? pocket : bench, { params: new URLSearchParams(partRef ? { part: partRef } : {}) })].flat(Infinity).filter(Boolean));
  };
  const bar = tabs("OpenPhone bill of materials", [
    ["bench", "Bench Prototype BOM", bench.bom.length],
    ["pocket", "Pocket Handset Target Parts", pocket.bom.length],
  ], initial, (id) => { history.replaceState(null, "", href("openphone", "bom", id)); show(id, ""); });
  show(initial, initialPart);
  return [
    ...titleBlock(bench, "OpenPhone — Parts & Bill of Materials",
      "Inspect every resistor, chip, and datasheet in the Bench Prototype Circuit, or browse the major target components for the Pocket Handset."),
    bar, body,
  ];
}
function openphoneFirmware(bench, pocket, r) {
  const body = h("div");
  const items = [
    ["pinmux", "Pinmux & I2C Timing", () => pinmux(bench)],
    ["spice", "SPICE Simulations", () => spice(bench)],
    bench.mechanics && ["3d", "3D Keepouts", () => solid(bench)],
    ["stack", "6-Layer Bench Stack & Buses", () => [
      bench.stackup && block("Bench PCB stackup", `${bench.stackup.layer_count} layers, ${bench.stackup.stackup_code}.`, stackupDrawing(bench.stackup)),
      bench.high_speed_buses.length > 0 && highSpeedBlock(bench),
      bench.clocks.length > 0 && clocksBlock(bench),
      bench.mechanics && thermalBlock(bench.mechanics),
      bench.mechanics?.assembly_steps?.length > 0 && assemblyBlock(bench.mechanics),
    ]],
  ].filter(Boolean);
  const current = items.find((x) => x[0] === r.detail) || items[0];
  const show = (id) => { cleanup?.(); cleanup = null; body.replaceChildren(...[items.find((x) => x[0] === id)[2]()].flat(Infinity).filter(Boolean)); refreshEvidenceSlots(); };
  show(current[0]);
  return [
    ...titleBlock(bench, "OpenPhone — Firmware, Pinmux & SPICE",
      "Generated controller pin maps, decoded I2C timing, live ngspice fault simulations, and bench-board electrical details."),
    tabs("Engineering tabs", items.map(([id, text]) => [id, text]), current[0], (id) => { history.replaceState(null, "", href("openphone", "firmware", id)); show(id); }),
    body,
  ];
}
function openphoneFiles(bench, pocket, r) {
  if (r?.detail === "pocket") $("main").addEventListener("shown", () => document.getElementById("pocket-checks")?.scrollIntoView({ block: "start" }), { once: true });
  return [
    ...titleBlock(bench, "OpenPhone — Design Checks & Files",
      "Filter every required Stage G0 check and download source or generated hardware and software files for both OpenPhone designs."),
    checksBlock(bench, "Bench Prototype Circuit — Stage G0 checks"),
    h("div", { id: "pocket-checks" }, checksBlock(pocket, "Pocket Handset Enclosure — Stage G0 checks")),
    block("Bench Prototype Circuit — files", null, files(bench)),
    block("Pocket Handset Enclosure — files", null, files(pocket)),
  ];
}

/* USB-C Isolated Sensor Hub view */
function hubRoute(d, r) {
  if (r.section === "schematics") return schematics(d, r);
  if (r.section === "power") return power(d);
  if (r.section === "bom") return [...titleBlock(d, "USB-C Isolated Sensor Hub — Parts & BOM", `${d.bom.length} listed parts, ${new Set(d.bom.map((p) => p.mpn)).size} unique part numbers.`), bomBody(d, r)];
  if (r.section === "firmware") return firmware(d, r);
  if (r.section === "files") return [...titleBlock(d, "USB-C Isolated Sensor Hub — Checks & Files", "Filter every required Stage G0 check and download source or generated outputs."), checksBlock(d), block("Files", null, files(d))];
  return hubOverview(d);
}
function hubOverview(d) {
  const sum = d.denominator.summary;
  const passed = sum.passed_count ?? 0;
  const req = sum.required_count ?? 0;
  const hasErr = Boolean(d.denominator.error);
  const ok = !hasErr && d.denominator.ok;
  const noOrders = d.manifest.po_status === "ZERO_POS_PLACED";
  const orderText = noOrders ? "Zero hardware ordered yet." : "Check design files for purchase-order status.";
  const hasSummary = d.artifacts?.some((a) => a.path === "DESIGN_SUMMARY.md");
  const hasBomCsv = d.artifacts?.some((a) => a.path === "bom_grouped.csv");
  const scopePlain = TRUST_SCOPE_PLAIN[d.manifest.trust_scope] || words(d.manifest.trust_scope);
  const statusLine = hasErr
    ? `Stage G0 checks unavailable (${passed}/${req}) · ${scopePlain}. ${orderText}`
    : ok
      ? `Stage G0 passed (${passed}/${req} checks) · ${scopePlain}. ${orderText}`
      : `Stage G0 failing (${passed}/${req} checks) · ${scopePlain}. ${orderText}`;
  return h("div", { class: "editorial" },
    d.artifacts_stale && notice("warn", "The files in ", h("code", null, `build/${d.slug}`), " are older than the design. Run ", h("code", null, "make emit"), " to update them."),
    h("section", { class: "hero" },
      h("div", null,
        h("h1", null, d.title || NAMES[HUB_SLUG]),
        h("p", { class: "hero-lead" }, d.summary || "A compact, non-phone industrial USB-C powered sensor controller."),
        h("div", { class: "hero-actions" },
          h("a", { class: "button primary", href: href(HUB_SLUG, "schematics") }, icon("sheet"), "Open A3 schematics"),
          h("a", { class: "btn-quiet", href: href(HUB_SLUG, "firmware", "spice") }, "View SPICE simulation")),
        h("p", { class: "honest-note" },
          h("span", { class: "honest-dot", "aria-hidden": "true" }),
          h("span", null, statusLine))),
      h("figure", { class: "plate" },
        h("img", { src: "static/assets/sensor-hub-vision.png", alt: "Envisioned concept of the compact deep-green USB-C Isolated Sensor Hub circuit board nested in a brushed aluminum frame", width: 1200, height: 900 }),
        h("figcaption", null, CONCEPT_CAPTION))),
    h("div", { class: "quick-actions" },
      hasSummary && h("a", { class: "button", href: artifactUrl(d.slug, "DESIGN_SUMMARY.md") }, icon("file"), "Read summary"),
      hasBomCsv && h("a", { class: "button", href: artifactUrl(d.slug, "bom_grouped.csv", { download: true }), download: IS_STATIC && "bom_grouped.csv" }, icon("download"), "Download BOM (.csv)"),
      h("a", { class: "button", href: href(HUB_SLUG, "bom") }, icon("table"), "Parts & BOM"),
      h("a", { class: "button", href: href(HUB_SLUG, "files") }, icon("file"), "Checks & files")),
    briefBlock(d, "Product brief"),
    checksBlock(d, "Design checks"),
    h("div", { class: "columns" },
      d.stackup && block("PCB stack", `${d.stackup.layer_count} layers, ${d.stackup.stackup_code}. Thickness drawn to scale.`, stackupDrawing(d.stackup), h("div", { class: "pad" }, facts([
        ["Laminate", d.stackup.laminate], ["Finished thickness", `${d.stackup.nominal_thickness_mm} mm \u00b1${d.stackup.tolerance_pct}%`],
        ["Flammability", d.stackup.ul94_rating], ["Minimum trace / space", `${d.stackup.min_trace_um} / ${d.stackup.min_space_um} \u00b5m`],
        ["Minimum drill", `${d.stackup.min_drill_mm} mm`], ["Microvias", d.stackup.microvias_allowed ? "Allowed" : "Not allowed"],
      ]))),
      d.mechanics && h("div", null, heightBlock(d.mechanics), thermalBlock(d.mechanics))),
    d.high_speed_buses.length > 0 && highSpeedBlock(d),
    d.clocks.length > 0 && clocksBlock(d),
    d.rf_chains.length > 0 && radioBlock(d),
    d.mechanics?.fpc_routes?.length > 0 && fpcBlock(d.mechanics),
    d.mechanics?.assembly_steps?.length > 0 && assemblyBlock(d.mechanics));
}

/* How hwc Works page — end-to-end creator, reviewer & AI-agent guide */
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
  const totalPassed = data.designs.reduce((t, d) => t + (d.denominator_summary?.passed_count ?? 0), 0);
  const totalRequired = data.designs.reduce((t, d) => t + (d.denominator_summary?.required_count ?? 0), 0);
  const allG0 = data.designs.length > 0 && data.designs.every((d) => d.denominator_ok && d.gate === "G0");
  const unavailable = data.designs.length === 0 || data.designs.some((d) => !(d.denominator_summary?.required_count > 0));
  const noOrders = data.designs.length > 0 && data.designs.every((d) => d.po_status === "ZERO_POS_PLACED");
  const repoLinks = STATIC_META?.repo_url && STATIC_META?.commit && STATIC_META.provenance_verified !== false
    ? [["README.md", "README"], ["PRODUCT.md", "Product truth"], ["CONTRACT.md", "Error contract"], ["METHODOLOGY.md", "Methodology"]]
      .map(([file, label]) => webLink(`${STATIC_META.repo_url}/blob/${encodeURIComponent(STATIC_META.commit)}/${file}`, label))
    : [];
  const commands = [
    ["make build", "Compile ./engine/target/debug/hwc inside nix develop (format, lint, offline Rust build)."],
    ["make all", "Run the full Stage G0 suite: build, tests, emit, checks, ngspice, sculta CAD, C11 firmware, Blood oracle, and hygiene."],
    ["./engine/target/debug/hwc check designs/reference-usb-pd-sensor-hub --explain", "Verify the simpler Sensor Hub with plain-language explanations."],
    ["./engine/target/debug/hwc emit designs/openphone-track-b --out build/openphone-track-b", "Emit KiCad netlist, A3 schematics, pin header, Zephyr overlay, BOM, and manifest."],
    ["./engine/target/debug/hwc spice designs/openphone-track-b --verify-controls", "Run live ngspice-45 simulations and confirm every planted fault fails."],
    ["./engine/target/debug/hwc mcp --stdio", "Start the 4-verb Model Context Protocol (MCP) server for your AI coding agent."],
    ["make serve", "Launch this workbench locally with live re-evaluation."],
  ];
  return h("div", { class: "editorial" },
    h("h1", null, "How hwc helps you design your own hardware"),
    h("p", { class: "hero-lead" }, `hwc ${ver} is an offline Rust hardware compiler paired with ngspice for analog simulation and sculta for 3D enclosure checks. Describe your product once, collaborate with an AI agent safely, and keep hardware and software in lockstep before ordering your first board.`),

    h("section", { class: "journal-band tight-top" },
      h("div", { class: "band-head" },
        h("h2", null, "One product description, both hardware and software"),
        h("p", null, "Every part, pin, power limit, and safety rule lives in plain TOML files — never hard-coded inside the compiler — and fans out deterministically under a single design hash.")),
      G.coDesignFlowDiagram()),

    h("section", { class: "journal-band" },
      h("div", { class: "band-head" },
        h("h2", null, "What is built today vs. what comes next"),
        h("p", null, "The full vision covers a product's complete journey (G0–G7). Right now, active work focuses on everything in hardware and software you can finish before ordering physical parts (G0–G4).")),
      G.journeyDiagram({ passedCount: totalPassed, requiredCount: totalRequired, allPassed: allG0, unavailable, noOrders })),

    h("section", { class: "journal-band" },
      h("h2", null, "Three layers, zero product names inside the engine"),
      pLead("Every count below is read live from repository files when this workbench is generated."),
      table([
        { label: "Layer", mono: true, cell: (r) => r[0] },
        { label: "What lives there", cell: (r) => r[1] },
        { label: "Current size", cell: (r) => r[2] },
      ], [
        ["catalog/", "Verified datasheet pin maps, part records, electrical primitive models, and MCU pinmux tables.",
          `${truthCount} component truths, ${partCount} part records, ${modelCount} models (${kindCount} kinds), MCUs: ${mcuList}`],
        ["designs/<product>/", "Declarative TOML circuits or enclosures, budgets, stackups, safety limits, SPICE decks, and 3D CAD.",
          `${data.designs.length} verified designs (2 full netlists, 1 3D envelope)`],
        ["engine/ (hwc)", "Single offline Rust binary with zero product names, part numbers, or refdes strings in source code.",
          `hwc ${ver || "0.3.0"}${tc.license ? ` (${tc.license})` : ""}, ${depCount} direct Rust crates`],
      ], { caption: "Architecture layers" })),

    h("section", { class: "journal-band", id: "tc-mcp" },
      h("h2", null, "AI-agent interface (Model Context Protocol)"),
      pLead("Run ./engine/target/debug/hwc mcp --stdio to give any MCP-compatible agent four concise tools. When strict mode is enabled (default), any failed design rule leaves state untouched."),
      table([
        { label: "Tool", mono: true, cell: (r) => r[0] },
        { label: "What it does", cell: (r) => r[1] },
        { label: "Safety guarantee", cell: (r) => r[2] },
      ], [
        ["eval", "Loads a design directory and runs every required check.", "With strict: true, a failure rolls state back atomically."],
        ["inspect", "Reads status, required-check denominator, metrics, or subcodes.", "Read-only; safe to call anytime."],
        ["tx", "Saves a checkpoint, undoes to the last checkpoint, or resets.", "Instant snapshot pointer — no disk corruption."],
        ["export", "Writes the full KiCad, firmware, BOM, solver, and manifest bundle.", "Refuses failing designs unless force: true."],
      ], { caption: "MCP tools" }),
      h("div", { style: { "margin-top": "16px" } }, facts([
        ["Exit codes", "0 clean · 1 parse or solver error · 2 CLI or file error · 3 hard design-rule failure"],
        ["Error contract", `${codes} canonical diagnostic codes and ${subcodes} registered hardware subcodes (silent-when-clean JSON)`],
      ]))),

    h("section", { class: "journal-band", id: "tc-proof" },
      h("h2", null, "How verification avoids false passes"),
      pLead("A passing report counts only when every required check ran and the suite fails whenever real defects are planted."),
      h("div", { id: "tc-proof-slot" }, proofTable())),

    h("section", { class: "journal-band", id: "tc-quickstart" },
      h("h2", null, "Try it locally"),
      pLead("Clone the repository with Nix installed and run make build first to produce ./engine/target/debug/hwc. Full make all also uses ngspice, sculta, a C11 compiler, and Blood."),
      table([
        { label: "Command", mono: true, cell: ([cmd]) => h("div", { class: "cmd-row" }, h("code", null, cmd), copyButton(cmd)) },
        { label: "What it does", cell: ([, desc]) => desc },
      ], commands, { caption: "Local commands" }),
      repoLinks.length > 0 && h("p", { style: { "margin-top": "16px", "font-size": "14.5px" } }, "Source docs: ", ...repoLinks.flatMap((el, i) => (i ? [h("span", { class: "muted" }, " · "), el] : [el])))));
}
const pLead = (text) => h("p", { class: "lead", style: { "margin-bottom": "16px" } }, text);

function snapshotRequiredStatus() {
  if (!IS_STATIC) {
    if (verdicts.size < ALL_SLUGS.length) return mark("none", "Run make check");
    return ALL_SLUGS.every((s) => verdicts.get(s)?.ok) ? mark("pass", "Passed in live run") : mark("fault", "Failed in live run");
  }
  if (!STATIC_META) return mark("warn", "Snapshot metadata unavailable");
  if (snapshotError) return mark("fault", "Snapshot results failed to load");
  if (verdicts.size < ALL_SLUGS.length) return mark("none", "Loading snapshot results");
  if (!ALL_SLUGS.every((s) => verdicts.get(s)?.ok)) return mark("fault", "Failed in snapshot");
  return STATIC_META.provenance_verified === false ? mark("warn", "Passed (unverified snapshot)") : mark("pass", "Passed in verified snapshot");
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
  return table([
    { label: "Proof", cell: (r) => r[0] },
    { label: "Why it matters", cell: (r) => r[1] },
    { label: "Latest snapshot status", cell: (r) => r[2] },
  ], [
    ["Required-check list", "Every check in the manifest must pass with zero failed and zero unknown items before export succeeds.", snapshotRequiredStatus()],
    ["Planted-defect suite (hwc mutate)", "Plants 24 real circuit/safety defects and checks 3 invariance rules (including cross-product generality).",
      mut?.available ? statusOf(mut.ok, `${mut.mutations_caught}/${mut.mutations_applicable} caught, ${mut.invariances_passed}/${mut.invariances_total} invariances`) : mark("none", "Run hwc mutate locally")],
    ["SPICE negative controls", "Each ngspice deck declares a @hwc-fault-override that must fail when injected, proving the simulation catches the fault.",
      sp?.available ? statusOf(sp.ok, `${decksOk}/${decksTot} decks, ${ctrlOk}/${ctrlTot} controls caught`) : mark("none", sp?.reason || "Run make spice locally")],
    ["Firmware & A/B OS tests", "C11 ASan/UBSan host tests verify generated pin headers and safety logic; Python tests verify A/B boot images.",
      ec?.available && sw?.available ? statusOf(ec.ok && sw.ok, `${(ec.suites || []).filter((x) => x.ok).length}/${(ec.suites || []).length} C11 suites, A/B ${sw.ok ? "passed" : "failed"}`) : mark("none", "Run make ec-test sw-test")],
    ["Blood cross-language oracle", "Independent Blood test suite cross-checks contract parity across products.", mark("none", "Run make oracle locally")],
  ], { caption: "Verification proofs" });
}
function refreshEvidenceSlots() {
  const proofSlot = document.getElementById("tc-proof-slot");
  if (proofSlot) proofSlot.replaceChildren(proofTable());
  const swSlot = document.getElementById("op-sw-slot");
  if (swSlot) {
    swSlot.replaceChildren(openphoneSoftwareTable({
      stale: swSlot.dataset.stale === "true",
      hasPins: swSlot.dataset.pins === "true",
      hasOverlay: swSlot.dataset.overlay === "true",
    }));
  }
  const spiceSlots = document.querySelectorAll("[data-spice-visual]");
  spiceSlots.forEach((slot) => {
    const slug = slot.getAttribute("data-spice-visual");
    const vis = G.spiceMarginVisual(g0Evidence, slug);
    if (vis) slot.replaceChildren(vis);
  });
}

/* Shared engineering sections */
function briefBlock(d, heading = "Product brief") {
  const b = d.brief;
  const hasSummary = d.artifacts?.some((a) => a.path === "DESIGN_SUMMARY.md");
  if (!b && !hasSummary) return null;
  return block(heading, null, h("div", { class: "brief-panel" },
    b && facts([["Purpose", b.purpose], ["Target readers", b.target_users]]),
    b && h("div", { class: "brief-cols" },
      b.key_capabilities?.length > 0 && h("div", null, h("h3", null, "Key capabilities"), h("ul", null, b.key_capabilities.map((x) => h("li", null, x)))),
      b.non_goals?.length > 0 && h("div", null, h("h3", null, "Explicit non-goals"), h("ul", null, b.non_goals.map((x) => h("li", null, x))))),
    b?.architecture_overview && h("div", null, h("h3", null, "Architecture overview"), h("p", { style: { "margin-top": "4px" } }, b.architecture_overview)),
    b?.verification_scope && h("div", null, h("h3", null, "Verification scope"), h("p", { class: "muted", style: { "margin-top": "4px" } }, b.verification_scope)),
    hasSummary && h("p", { style: { "font-size": "14px" } }, "Generated dossier: ", h("a", { href: artifactUrl(d.slug, "DESIGN_SUMMARY.md") }, h("code", null, "DESIGN_SUMMARY.md")), " · ", h("a", { href: artifactUrl(d.slug, "bom_grouped.csv", { download: true }), download: IS_STATIC && "bom_grouped.csv" }, h("code", null, "bom_grouped.csv")))));
}
function checksBlock(d, heading = "Design checks") {
  const dn = d.denominator;
  if (dn.error) return block(heading, null, notice("fault", `The checks are not available. ${dn.error}`, h("p", null, "Run ", h("code", null, "make build"), ", then reload this page.")));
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
  ], checks, { caption: heading, tall: true, empty: "No check matches these filters." });
  const shown = h("span", { class: "muted" });
  const update = () => {
    const rows = checks.filter((c) => (!state.group || c.group === state.group) && (!state.status || c.status === state.status)
      && [c.id, c.title, c.area, c.description].join(" ").toLowerCase().includes(state.text));
    list.setRows(rows);
    shown.textContent = `${rows.length} of ${checks.length} checks`;
  };
  update();
  return block(heading, h("span", null, "Every check required by ", h("code", null, "hwc check"), ". Source: ", h("code", null, dn.source), "."),
    h("div", { class: "tools" },
      h("input", { type: "search", placeholder: "Search checks or descriptions", "aria-label": "Search checks", oninput: (e) => { state.text = e.target.value.trim().toLowerCase(); update(); } }),
      choose("Area", [["", `All areas (${checks.length})`], ...groups.map((g) => [g, `${CHECK_GROUPS[g] || g} (${count[g]})`])], "", (v) => { state.group = v; update(); }),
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
      ["Cell thickness", `${fmt(bc.cell_nominal_z_mm)} mm`], ["Cavity height", `${fmt(bc.cavity_z_mm)} mm`],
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
  const kinds = { signal: ["#B88244", "Signal"], plane_gnd: ["#555D69", "Ground"], plane_power: ["#964B2C", "Power"] };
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
    const [fill, kind] = kinds[l.kind] || ["#8F8473", words(l.kind)];
    return [s("rect", { x: x0, y, width: w, height: Math.max(l.thick * k, 1.5), fill }),
      s("path", { class: "lead-line", d: `M${x0 + w} ${mid}L${x0 + w + 14} ${mid}L${x0 + w + 26} ${ty}H${x0 + w + 34}` }),
      s("text", { x: x0 + w + 40, y: ty + 4, class: "tm" }, l.name), s("text", { x: x0 + w + 160, y: ty + 4, class: "t2" }, kind),
      s("text", { x: x0 + w + 282, y: ty + 4, class: "t2", "text-anchor": "end" }, `${l.copper_oz} oz`)];
  });
  return h("div", { class: "scroll pad" }, s("svg", { class: "drawing", width: 500, height: height + 28, viewBox: `0 0 500 ${height + 28}`, role: "img", "aria-label": `Cross-section of ${pcb.layer_count} copper layers` },
    s("rect", { x: x0, y: y0, width: w, height, fill: "#EAE2CE" }),
    s("rect", { x: x0, y: y0, width: w, height: Math.max(mask * k, 1.5), fill: "#3B6E52" }),
    s("rect", { x: x0, y: y0 + height - Math.max(mask * k, 1.5), width: w, height: Math.max(mask * k, 1.5), fill: "#3B6E52" }), rows));
}
function heightBlock(mech) {
  const top = Math.max(...mech.z_columns.map((c) => Math.max(c.worst_mm, c.limit_mm || 0)));
  const pct = (v) => (v / top) * 470;
  return block("Height", "Each bar is one stack of parts. The vertical line marks the height limit.", h("div", { class: "scroll pad" }, mech.z_columns.map((c) => {
    let x = 0;
    return h("div", { style: { "margin-bottom": "14px" } }, h("div", null, h("strong", null, words(c.name))),
      s("svg", { class: "drawing", width: 480, height: 34, viewBox: "0 0 480 34", role: "img", "aria-label": `${words(c.name)}: ${c.worst_mm} mm worst case, limit ${c.limit_mm} mm` },
        c.slices.map((p, i) => {
          const rect = s("rect", { x: pct(x), y: 6, width: Math.max(pct(p.nominal_mm) - 1, 1), height: 22, fill: i % 2 ? "#A89F8F" : "#776F61" }, s("title", null, `${words(p.part)}: ${p.nominal_mm} mm \u00b1${p.tol_mm}`));
          x += p.nominal_mm;
          return rect;
        }),
        s("rect", { x: pct(x), y: 6, width: Math.max(pct(c.worst_mm - c.nominal_mm), 1), height: 22, fill: "#EAE2CE", stroke: "#8F8473" }, s("title", null, "Worst-case tolerance")),
        s("line", { x1: pct(c.limit_mm), x2: pct(c.limit_mm), y1: 0, y2: 34, stroke: "#1E1B16", "stroke-width": 2 })),
      facts([["Nominal / statistical / worst case", `${fmt(c.nominal_mm)} / ${fmt(c.rss_mm)} / ${fmt(c.worst_mm)} mm`],
        ["Limit", h("span", null, `${fmt(c.limit_mm)} mm  `, c.worst_mm <= c.limit_mm ? mark("pass", "Within limit") : mark("fault", "Over limit"))],
        ["Parts", c.slices.map((p) => `${words(p.part)} ${p.nominal_mm}`).join(", ")]]));
  })));
}
function thermalBlock(mech) {
  if (!mech.thermal) return null;
  return block("Temperature", `Steady state at ${mech.thermal.ambient_degc} \u00b0C ambient. Same formula used by hwc check (not a lab measurement).`, table([
    { label: "Quantity", cell: (r) => r.label }, { label: "Value", num: true, cell: (r) => `${fmt(r.value, 1)} ${unit(r.unit)}` },
    { label: "Limit", num: true, cell: (r) => (r.limit === null ? "None" : `${fmt(r.limit, 1)} ${unit(r.unit)}`) },
    { label: "Result", cell: (r) => (r.limit === null ? mark("none", "No limit") : r.value <= r.limit + 1e-9 ? mark("pass", "Within limit") : mark("fault", "Over limit")) },
  ], mech.thermal.rows, { caption: "Temperature" }));
}
function radioBlock(d) {
  const rows = d.rf_chains.flatMap((c) => (c.bands || []).map((b) => ({ ...b, chain: c.id })));
  return block("Radio bands", "Design targets from the design file (not chamber antenna measurements).", table([
    { label: "Band", mono: true, cell: (b) => b.name }, { label: "Chain", mono: true, cell: (b) => b.chain },
    { label: "Range (MHz)", num: true, cell: (b) => `${fmt(b.f_low_mhz)} to ${fmt(b.f_high_mhz)}` },
    { label: "S11 / limit (dB)", num: true, cell: (b) => `${b.s11_db} / ${b.max_s11_db}` },
    { label: "Efficiency / min (%)", num: true, cell: (b) => `${b.efficiency_pct} / ${b.min_efficiency_pct}` },
    { label: "Required", cell: (b) => yesNo((d.budget.required_rf_bands || []).includes(b.name)) },
  ], rows, { caption: "Radio bands" }));
}

/* Part & net inspectors */
const netButton = (net, onnet) => h("button", { class: "link mono", type: "button", onclick: () => onnet(net) }, net);
const closeButton = (onclose) => h("button", { class: "button icon-only", type: "button", "aria-label": "Close panel", onclick: onclose }, icon("x"));
function copyButton(text) {
  const b = h("button", { class: "link", type: "button", onclick: async () => {
    try { await navigator.clipboard.writeText(text); b.textContent = "Copied"; } catch { b.textContent = "Copy failed"; }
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
      ["Openness", `${truth.openness.tier}: ${OPENNESS[truth.openness.tier] || "Unknown"}`],
      ["Errata review", truth.errata_audit_status === "verified_clean" ? mark("pass", "Verified clean") : mark("warn", words(truth.errata_audit_status))],
      ["Datasheet revision", truth.provenance.revision],
      ["Datasheet SHA-256", h("span", null, h("code", null, truth.provenance.datasheet_sha256), " ", copyButton(truth.provenance.datasheet_sha256))],
      ["Source tool", truth.provenance.source_tool], ["Recorded", truth.provenance.extracted_at_utc], ["File", h("code", null, truth.file)],
      ["Drivers", drivers.map(([k, v]) => h("div", null, `${words(k)}: ${words(v.status)}`))],
    ]), h("p", { class: "muted", style: { "margin-top": "8px", "font-size": "13px" } }, "Recorded values only; this page does not re-download datasheets."),
      truth.errata?.length > 0 && [h("h3", null, "Errata"), h("ul", null, truth.errata.map((e) => h("li", null, h("code", null, e.erratum_id), ` (${e.severity}, ${e.mitigated ? "mitigated" : "open"}): ${e.summary}`)))],
      truth.mandatory_support_circuits?.length > 0 && h("details", { style: { "margin-top": "12px" } }, h("summary", null, "Required support circuits"), h("ul", null, truth.mandatory_support_circuits.map((x) => h("li", null, x))))]
      : notice("warn", "The catalog has no component truth file for this part."),
    h("h3", null, "Electrical model"),
    model ? formatModelFacts(model) : h("p", { class: "muted" }, "The catalog has no electrical model for this part."),
  ];
}

/* Interactive A3 schematic viewer */
function schematics(d, r) {
  const index = d.schematic;
  if (!index.sheets.length) return [...titleBlock(d, "A3 Schematics", "No schematic pages were found."), notice("warn", "Run ", h("code", null, "make emit"), ", then reload.")];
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
  const all = (sel) => (state.svg ? [...state.svg.querySelectorAll(sel)] : []);
  const fit = () => { const b = bounds(all(".sym, .label, .sheet")); if (b) frame(b[0] - 5, b[1] - 5, b[2] + 10, b[3] + 10); else whole(); };
  const whole = () => frame(0, 0, ...state.page);
  const zoom = (factor, cx = 0.5, cy = 0.5) => {
    if (!state.box) return;
    const [x, y, w, hgt] = state.box;
    const nw = Math.min(Math.max(w * factor, 15), state.page[0] * 3);
    const f = nw / w;
    setBox([x + w * cx * (1 - f), y + hgt * cy * (1 - f), nw, hgt * f]);
  };
  const reveal = (els) => {
    const b = bounds(els);
    if (!b) return;
    const w = Math.max(b[2] + 30, Math.min(state.box[2], 130));
    const hgt = Math.max(b[3] + 30, w / aspect());
    const keep = (at, len, page) => (len >= page ? (page - len) / 2 : Math.max(0, Math.min(at, page - len)));
    frame(keep(b[0] + b[2] / 2 - w / 2, w, state.page[0]), keep(b[1] + b[3] / 2 - hgt / 2, hgt, state.page[1]), w, hgt);
  };
  const remember = () => { if (!viewer.isConnected) return; history.replaceState(null, "", href(d.slug, "schematics", state.sheet, { net: state.net, part: state.part })); };
  const showDrawer = (...kids) => {
    const was = drawer.hidden;
    drawer.replaceChildren(...kids.flat(Infinity).filter(Boolean)); drawer.hidden = false; drawer.scrollTop = 0; split.classList.add("open");
    if (was) reshape();
  };
  const clear = () => {
    state.net = state.part = ""; paint(); drawer.hidden = true; split.classList.remove("open"); reshape(); message.textContent = ""; search.removeAttribute("aria-invalid"); remember();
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
    viewer.replaceChildren(h("p", { class: "empty" }, "Loading schematic sheet"));
    try {
      const text = await (await request(`api/design/${encodeURIComponent(d.slug)}/schematic/${encodeURIComponent(sheet)}.svg`)).text();
      if (state.sheet !== sheet || !viewer.isConnected) return false;
      const doc = new DOMParser().parseFromString(text, "image/svg+xml");
      if (doc.querySelector("parsererror")) throw new Error("The server sent a drawing that the browser cannot read.");
      const svg = document.importNode(doc.documentElement, true);
      state.page = svg.getAttribute("viewBox").split(" ").slice(2).map(Number);
      svg.removeAttribute("width"); svg.removeAttribute("height");
      state.svg = svg; viewer.replaceChildren(svg);
      all(".sheet").forEach((e) => { e.setAttribute("tabindex", "0"); e.setAttribute("role", "link"); e.setAttribute("aria-label", `Open sheet ${e.dataset.sheet}`); });
      fit(); paint(); remember(); return true;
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
    if (!viewer.isConnected) return;
    paint();
    const rail = d.rails.find((x) => x.id === net);
    showDrawer(h("header", null, h("div", null, h("h2", { class: "mono" }, net), h("p", { class: "muted" }, `${pins.length} pins on ${where.length} ${where.length === 1 ? "sheet" : "sheets"}`)), closeButton(clear)),
      rail && h("div", { style: { "margin-top": "10px" } }, facts([["Rail voltage", `${rail.v_nom_v} V \u00b1${rail.v_tol_pct}%`], ["Rated current", `${fmt(rail.i_rated_ma)} mA`], ["Steady / burst load", `${fmt(rail.load_ma_steady)} / ${fmt(rail.load_ma_burst)} mA`]])),
      where.map((name) => [h("h3", null, name === state.sheet ? `${name} (this sheet)` : name),
        h("table", null, h("tbody", null, pins.filter((p) => p.sheet === name).map((p) => h("tr", null,
          h("td", null, h("button", { class: "link mono", type: "button", onclick: () => showNet(net, { sheet: name, part: p.refdes, pan: true }) }, `${p.refdes}.${p.pin}`)),
          h("td", { class: "mono" }, p.name)))))]));
    if (part) reveal(all(`.sym[data-refdes="${CSS.escape(part)}"]`));
    else if (pan || changed) reveal(all(`.label[data-net="${CSS.escape(net)}"]`).slice(0, 1));
    remember(); say(`Net ${net}: ${pins.length} pins`);
  }
  async function showPart(refdes, { pan } = {}) {
    const where = index.part_sheets[refdes] || [];
    const target = where.includes(state.sheet) ? state.sheet : where[0];
    state.part = refdes; state.net = "";
    if (target && !(await open(target))) return;
    if (!viewer.isConnected) return;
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
  viewer.addEventListener("pointerup", release); viewer.addEventListener("pointercancel", release);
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
  const tool = (glyph, label, fn, text) => h("button", { class: `button${text ? "" : " icon-only"}`, type: "button", "aria-label": label, title: label, onclick: fn }, icon(glyph), text);
  $("main").addEventListener("shown", async () => {
    split.style.setProperty("--pane", `${Math.max(440, $("main").clientHeight - split.offsetTop + $("main").offsetTop - 28)}px`);
    const first = names.includes(r.detail) ? r.detail : names.find((x) => !index.sheets.find((y) => y.name === x).is_root) || names[0];
    const [net, part] = [r.params.get("net"), r.params.get("part")];
    if (net && index.net_map[net]) await showNet(net, { sheet: index.net_map[net].includes(r.detail) ? r.detail : undefined, part, pan: true });
    else if (part && index.part_sheets[part]) { if (index.part_sheets[part].includes(r.detail)) await open(r.detail); await showPart(part, { pan: true }); }
    else await open(first);
  }, { once: true });
  return [...titleBlock(d, `${SHORT_NAMES[d.slug] || d.title} — A3 Schematics`, "Click a wire or label to trace a net across sheets. Click a part to inspect its pins and datasheet. Scroll to zoom and drag to pan."),
    bar, h("div", { class: "tools" }, search, h("datalist", { id: "sch-names" }, [...Object.keys(index.part_sheets).sort(byNatural), ...Object.keys(index.net_map)].map((x) => h("option", { value: x }))),
      tool("plus", "Zoom in", () => zoom(0.7)), tool("minus", "Zoom out", () => zoom(1.4)), tool("fit", "Fit drawing", fit, "Fit"),
      tool("reset", "Reset view", () => { clear(); whole(); }, "Reset"), message), split];
}

/* Power, domains, isolation */
function power(d) {
  return [...titleBlock(d, `${d.title} — Power & Isolation`, `${d.rails.length} power rails and ${d.domains.length} trust domains.`),
    block("Power rail tree", "Solid bars show steady load; light bars show burst load as a share of rated current.", railTree(d)),
    d.sequencing_edges?.length > 0 && sequencingBlock(d), domainBlock(d), isolationBlock(d), bootDebugBlock(d), protectionBlock(d)];
}
function sequencingBlock(d) {
  const edges = d.sequencing_edges;
  const nodes = [...new Set(edges.flatMap((e) => [e.from_rail, e.to_rail]))];
  const depth = new Map(nodes.map((n) => [n, 0]));
  for (let pass = 0; pass < nodes.length; pass++) edges.forEach((e) => { const next = (depth.get(e.from_rail) || 0) + 1; if (next > (depth.get(e.to_rail) || 0)) depth.set(e.to_rail, next); });
  const cols = new Map();
  nodes.forEach((n) => { const c = depth.get(n) || 0; cols.set(c, [...(cols.get(c) || []), n]); });
  const maxCol = Math.max(...cols.keys(), 0);
  const maxRows = Math.max(...[...cols.values()].map((list) => list.length), 1);
  const [boxW, boxH, gapX, gapY, pad] = [166, 26, 46, 12, 16];
  const pos = new Map();
  for (const [c, list] of cols) list.forEach((n, idx) => pos.set(n, [pad + c * (boxW + gapX), pad + idx * (boxH + gapY)]));
  const W = pad * 2 + (maxCol + 1) * boxW + maxCol * gapX;
  const H = pad * 2 + maxRows * boxH + Math.max(maxRows - 1, 0) * gapY;
  return block("Power sequencing order", `${edges.length} ordered power-rail dependencies verified to be acyclic.`,
    h("div", { class: "scroll pad wide", tabindex: "0", role: "region", "aria-label": "Power sequencing diagram" },
      s("svg", { class: "drawing", width: W, height: H, viewBox: `0 0 ${W} ${H}` },
        edges.map((e) => { const [x1, y1] = pos.get(e.from_rail); const [x2, y2] = pos.get(e.to_rail); const mx = (x1 + boxW + x2) / 2; return s("path", { class: "seq-edge", d: `M${x1 + boxW} ${y1 + boxH / 2}C${mx} ${y1 + boxH / 2} ${mx} ${y2 + boxH / 2} ${x2} ${y2 + boxH / 2}` }); }),
        nodes.map((n) => { const [x, y] = pos.get(n); return s("g", { class: "seq-node" }, s("rect", { x, y, width: boxW, height: boxH }), s("text", { x: x + boxW / 2, y: y + boxH / 2 + 4, "text-anchor": "middle" }, n.length > 20 ? `${n.slice(0, 19)}\u2026` : n)); }))),
    table([{ label: "Upstream rail", cell: (e) => netCell(d, e.from_rail) }, { label: "Downstream rail", cell: (e) => netCell(d, e.to_rail) },
      { label: "Min delay (ms)", num: true, cell: (e) => fmt(e.min_delay_ms, 2) }, { label: "Max delay (ms)", num: true, cell: (e) => (e.max_delay_ms == null ? "None" : fmt(e.max_delay_ms, 2)) }],
    edges, { caption: "Power sequencing dependencies", tall: edges.length > 14 }));
}
function bootDebugBlock(d) {
  const bp = d.manifest.boot_policy; const dp = d.manifest.debug_policy;
  if (!bp && !dp) return null;
  return block("Boot & debug security policy", "Declared verified-boot protections and production debug-port restrictions.",
    h("div", { class: "columns" },
      bp && h("div", { class: "card-box" }, h("h3", { style: { "margin-bottom": "8px" } }, "Boot policy"), facts([
        ["Measured boot", bp.measured_boot ? mark("pass", "Enabled") : mark("warn", "Disabled")],
        ["Anti-rollback counters", bp.anti_rollback_counters ? mark("pass", "Enabled") : mark("warn", "Disabled")],
        ["Boot flash layer", words(bp.boot_flash_layer)], ["NOR quad-enable bit (QE)", String(bp.nor_qe_bit)], ["NOR block-protect relock", h("code", null, bp.nor_bp_relock)],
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
  const [rowH, top, step, W, barX, barW] = [30, 34, 22, 1000, 640, 240];
  const mid = (i) => top + i * rowH + rowH / 2;
  const share = (ma, r) => (r.i_rated_ma ? ma / r.i_rated_ma : 0);
  const tone = (u) => (u > 1 ? "#991B1B" : u >= 0.9 ? "#92400E" : "#544D42");
  const canOpen = (id) => Boolean(d.schematic.net_map[id]);
  const num = (x, y, text, cls) => s("text", { x, y: y + 4, "text-anchor": "end", class: cls }, text);
  return h("div", { class: "scroll pad wide", tabindex: "0", role: "region", "aria-label": "Power rail tree" }, s("svg", { class: "drawing", width: W, height: top + rows.length * rowH + 6, viewBox: `0 0 ${W} ${top + rows.length * rowH + 6}` },
    [["Rail", 6, "start"], ["Voltage", 372, "end"], ["Steady", 452, "end"], ["Burst", 532, "end"], ["Rated (mA)", 620, "end"], ["Share of rated current", barX, "start"], ["Steady / burst", W - 6, "end"]].map(([t, x, a]) => s("text", { x, y: 16, "text-anchor": a, class: "t2" }, t)),
    s("line", { x1: 0, x2: W, y1: 26, y2: 26, class: "rule" }),
    rows.map((r, i) => {
      const y = mid(i); const x = 6 + r.depth * step;
      const [a, b] = [share(r.load_ma_steady, r), share(r.load_ma_burst, r)];
      const name = s("text", { x: r.depth ? x + 4 : x, y: y + 4, class: "tm" }, r.id);
      if (canOpen(r.id)) name.style.fill = "var(--cobalt)";
      return [s("line", { x1: 0, x2: W, y1: y + rowH / 2, y2: y + rowH / 2, class: "rule" }),
        r.depth > 0 && s("path", { class: "lead-line", d: `M${x - step + 6} ${mid(r.parentRow) + 9}V${y}H${x}` }),
        canOpen(r.id) ? s("a", { href: href(d.slug, "schematics", "", { net: r.id }) }, s("title", null, `Show ${r.id} in the schematic`), name) : name,
        num(372, y, `${r.v_nom_v} V`), num(452, y, fmt(r.load_ma_steady)), num(532, y, fmt(r.load_ma_burst)), num(620, y, fmt(r.i_rated_ma)),
        s("rect", { x: barX, y: y - 7, width: barW, height: 14, fill: "#F5EFE6", stroke: "#D9CFC0" }),
        s("rect", { x: barX, y: y - 7, width: Math.min(b, 1) * barW, height: 14, fill: tone(b), opacity: 0.35 }),
        s("rect", { x: barX, y: y - 7, width: Math.min(a, 1) * barW, height: 14, fill: tone(a) }),
        num(W - 6, y, `${fmt(a * 100, 0)}% / ${fmt(b * 100, 0)}%`)];
    })));
}
const openNet = (d, net) => { location.hash = href(d.slug, "schematics", "", { net }); };
const netCell = (d, net) => (d.schematic.net_map[net] ? netButton(net, () => openNet(d, net)) : h("code", null, net));
function domainBlock(d) {
  return block("Trust domains", "Lower openness tiers mean more open parts. Each domain caps the highest tier allowed inside it.", table([
    { label: "Domain", mono: true, cell: (x) => x.id }, { label: "Kind", cell: (x) => words(x.class) },
    { label: "Openness limit", cell: (x) => `${x.max_openness}: ${OPENNESS[x.max_openness] || "Unknown"}` },
    { label: "Trusted", cell: (x) => (x.untrusted ? "No, treated as hostile" : "Yes") },
    { label: "Kill switch", cell: (x) => (x.switch_required ? (x.has_switch ? mark("pass", "Required and present") : mark("fault", "Required but missing")) : x.has_switch ? "Present, not required" : h("span", { class: "muted" }, "Not required")) },
    { label: "Parts", num: true, cell: (x) => d.bom.filter((p) => p.domain === x.id).length },
  ], d.domains, { caption: "Trust domains" }));
}
function isolationBlock(d) {
  const missing = d.missing_kill_switch_domains || [];
  if (d.kill_switches.length) {
    return block("Hardware kill switch details", "Each slide switch cuts power to one domain and isolates crossing signals.",
      missing.length > 0 && notice("fault", `Missing required kill switches: ${missing.join(", ")}.`), table([
        { label: "Switch", mono: true, cell: (k) => k.id }, { label: "Domain", mono: true, cell: (k) => k.target_domain },
        { label: "Rails cut", cell: (k) => k.cut_rails.map((n) => h("div", null, netCell(d, n))) },
        { label: "Leakage limit", num: true, cell: (k) => `${k.max_leakage_ua} \u00b5A` },
        { label: "Crossing signals", cell: (k) => (k.crossings.length ? h("details", null, h("summary", null, `${k.crossings.length} ${k.crossings.length === 1 ? "signal" : "signals"}`), h("table", null, h("thead", null, h("tr", null, h("th", { scope: "col" }, "Net"), h("th", { scope: "col" }, "Parts"))), h("tbody", null, k.crossings.map((c) => h("tr", null, h("td", null, netCell(d, c.net)), h("td", { class: "mono" }, c.parts.join(", ") || "None")))))) : h("span", { class: "muted" }, "None")) },
      ], d.kill_switches, { caption: "Hardware kill switches" }));
  }
  const gates = (d.controller?.signals || []).filter((x) => !x.exti && !x.af && /(^|_)(en|oe|sel)(_n)?$/.test(x.signal));
  const gateRequired = d.power_safety?.pd_sink?.usb_data_gate_required;
  return block("Firmware-gated isolation", null,
    missing.length ? notice("fault", `Missing required kill switches: ${missing.join(", ")}.`)
      : notice("none", h("strong", null, "No physical kill switches, and none are required for this design."),
        h("p", null, "Controller firmware enables and disables isolation safely. Unlike a hardware slide switch, it relies on firmware remaining healthy."),
        gateRequired && h("p", null, "The USB data path stays disconnected until power negotiation finishes safely.")),
    gates.length > 0 && table([{ label: "Control signal", mono: true, cell: (x) => x.signal }, { label: "Pin", mono: true, cell: (x) => x.pin },
      { label: "Net", cell: (x) => netCell(d, x.net) }, { label: "Parts controlled", mono: true, cell: (x) => x.loads.join(", ") || "None" }],
    gates, { caption: "Firmware-controlled isolation" }));
}
function protectionBlock(d) {
  const p = d.power_safety;
  if (!p?.barriers?.length) return null;
  return block("Power protection", p.pd_sink ? `USB Power Delivery is limited to ${p.pd_sink.pd_max_contract_v} V.` : null, table([
    { label: "Protection", cell: (b) => BARRIERS[b.kind] || words(b.kind) }, { label: "Part", mono: true, cell: (b) => b.mpn },
    { label: "Net", cell: (b) => netCell(d, b.net) }, { label: "Highest operating", num: true, cell: (b) => `${b.operating_max_value} ${unit(b.rated_unit)}` },
    { label: "Rated or trip", num: true, cell: (b) => `${b.rated_value} ${unit(b.rated_unit)}` },
  ], p.barriers, { caption: "Power protection" }));
}

/* BOM body (shared by OpenPhone & Sensor Hub) */
function bomBody(d, r) {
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
    state.part = ref; drawer.hidden = false; split.classList.add("open");
    drawer.replaceChildren(...partInspector(d, ref, { onnet: (n) => openNet(d, n), showLink: true, onclose: () => { drawer.hidden = true; split.classList.remove("open"); state.part = ""; update(); } }).flat(Infinity).filter(Boolean));
    drawer.scrollTop = 0;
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
  const listWrap = h("div", null, refTable);
  const split = h("div", { class: "split" }, listWrap, drawer);
  const shown = h("span", { class: "muted" });
  const btnRef = h("button", { type: "button", "aria-pressed": "true", onclick: () => setView("refdes") }, "Every reference");
  const btnGrp = h("button", { type: "button", "aria-pressed": "false", onclick: () => setView("grouped") }, "Grouped by part");
  const setView = (v) => { state.view = v; btnRef.setAttribute("aria-pressed", String(v === "refdes")); btnGrp.setAttribute("aria-pressed", String(v === "grouped")); listWrap.replaceChildren(v === "refdes" ? refTable : grpTable); update(); };
  const update = () => {
    if (state.view === "refdes") {
      const rows = d.bom.filter((p) => (!state.tier || tier(p) === state.tier) && (!state.errata || errata(p) === state.errata)
        && [p.refdes, p.mpn, p.value, p.package, words(p.role), p.domain, p.block, p.description, ...p.pins.map((x) => x.net)].join(" ").toLowerCase().includes(state.text));
      refTable.setRows(rows); shown.textContent = `${rows.length} of ${d.bom.length} parts`;
    } else {
      const rows = grouped.filter((g) => [g.mpn, g.value, g.package, g.manufacturer, g.description, ...g.refdes_list, ...g.roles].join(" ").toLowerCase().includes(state.text));
      grpTable.setRows(rows); shown.textContent = `${rows.length} of ${grouped.length} unique part numbers`;
    }
  };
  update();
  const options = (fn, names) => [...new Set(d.bom.map(fn))].filter(Boolean).sort().map((v) => [v, `${names(v)} (${d.bom.filter((p) => fn(p) === v).length})`]);
  if (r.params.get("part")) { const p = d.bom.find((x) => x.refdes === r.params.get("part")); if (p) setTimeout(() => pick(p), 0); }
  const px = (v) => Math.min(v / (Math.max(max, total) * 1.08), 1) * 560;
  return [
    block("Cost against budget", "Sum of listed part costs vs. quantity-100 budget. Plug-in modules, PCBs, and assembly are separate.",
      h("div", { class: "scroll pad" }, s("svg", { class: "drawing", width: 600, height: 58, viewBox: "0 0 600 58", role: "img", "aria-label": `${total2(total)} listed, target ${total2(target)}, maximum ${total2(max)}` },
        s("rect", { x: 0, y: 8, width: px(max), height: 18, fill: "#EFE7DA" }), s("rect", { x: 0, y: 11, width: px(total), height: 12, fill: total > max ? "#991B1B" : "#1B4D89" }),
        [target, max].map((v) => s("line", { x1: px(v), x2: px(v), y1: 4, y2: 30, stroke: "#1E1B16", "stroke-width": 2 })),
        s("text", { x: 0, y: 48 }, `Listed ${total2(total)}`), s("text", { x: px(target) - 6, y: 48, "text-anchor": "end", class: "t2" }, `Target ${total2(target)}`), s("text", { x: px(max) - 4, y: 48, class: "t2" }, `Max ${total2(max)}`)))),
    block("Parts", null, h("div", { class: "tools" },
      h("div", { class: "toggle-group", role: "group", "aria-label": "BOM view" }, btnRef, btnGrp),
      h("input", { type: "search", placeholder: "Search parts, values, or nets", "aria-label": "Search parts, values, or nets", oninput: (e) => { state.text = e.target.value.trim().toLowerCase(); update(); } }),
      choose("Openness", [["", "All tiers"], ...options(tier, (v) => v)], "", (v) => { state.tier = v; update(); }),
      choose("Errata", [["", "All reviews"], ...options(errata, (v) => ({ verified_clean: "Clean", mitigated: "Mitigated", none: "No truth file" }[v] || words(v)))], "", (v) => { state.errata = v; update(); }), shown), split),
  ];
}

/* Firmware, pinmux, SPICE & 3D */
function firmware(d, r) {
  const items = [d.controller && ["pinmux", "Pinmux & I2C Timing", pinmux], d.spice_decks.length && ["spice", "SPICE Simulations", spice], d.mechanics && ["3d", "3D Keepouts", solid]].filter(Boolean);
  const current = items.find((x) => x[0] === r.detail) || items[0];
  const body = h("div");
  const show = (id) => { cleanup?.(); cleanup = null; body.replaceChildren(...[items.find((x) => x[0] === id)[2](d)].flat(Infinity).filter(Boolean)); refreshEvidenceSlots(); };
  show(current[0]);
  return [...titleBlock(d, `${d.title} — Firmware & SPICE`, "Controller pin assignments, I2C clock decoding, and live ngspice fault simulations."),
    tabs("Engineering tabs", items.map(([id, text]) => [id, text]), current[0], (id) => { history.replaceState(null, "", href(d.slug, "firmware", id)); show(id); }), body];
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
    { label: "Net", sort: (x) => x.net, cell: (x) => netCell(d, x.net) }, { label: "Interrupt", num: true, sort: (x) => x.exti_line ?? -1, cell: (x) => (x.exti_line === null ? "" : `EXTI${x.exti_line}`) },
    { label: "Alternate function", sort: (x) => x.af || "", cell: (x) => (x.af ? h("span", null, h("code", null, x.af), " ", x.af_ok ? mark("pass", "Valid") : mark("fault", "Not in catalog")) : "") },
    { label: "Active", cell: (x) => (x.active_low === undefined ? "" : x.active_low ? "Low" : "High") }, { label: "Voltage", num: true, cell: (x) => `${x.io_voltage_v} V` },
  ], c.signals, { caption: "Controller signals", tall: true, empty: "No signal matches this search." });
  return [
    block("Controller", null, facts([["Part", h("code", null, `${c.mcu_mpn} (${c.refdes.join(", ") || "not in parts list"})`)], ["Package", c.mcu.package], ["Host bus", h("code", null, c.host_i2c_bus)], ["Low-power mode", c.low_power_mode], ["Watchdog", `${c.iwdg_timeout_ms} ms`], ["Boot release order", (c.boot_release_sequence || []).map(words).join(", then ")]])),
    block("Signals", `${c.signals.length} signals matched against the MCU catalog.`, h("div", { class: "tools" }, search), list),
    block("Interrupt lines", c.exti_conflicts.length ? notice("fault", `Shared interrupt line: ${c.exti_conflicts.join(", ")}.`) : `${c.exti_lines.length} of 16 lines in use, zero conflicts.`, table([
      { label: "Line", mono: true, cell: ([n]) => `EXTI${n}` }, { label: "Signal", mono: true, cell: ([, x]) => (x.length ? x.map((y) => y.signal).join(", ") : h("span", { class: "muted" }, "Free")) }, { label: "Port", mono: true, cell: ([, x]) => x.map((y) => y.pin).join(", ") },
    ], Array.from({ length: 16 }, (_, n) => [n, byLine.get(n) || []]), { caption: "Interrupt lines", tall: true })),
    block("I2C buses", null, table([{ label: "Bus", mono: true, cell: (b) => b.bus_id }, { label: "Peripheral", mono: true, cell: (b) => b.peripheral_name }, { label: "Wakes controller", cell: (b) => yesNo(b.wake_required) },
      { label: "Devices (7-bit address)", cell: (b) => (b.devices || []).map((x) => h("div", { class: "mono" }, `${x.name} 0x${x.addr_7bit.toString(16).toUpperCase().padStart(2, "0")}`)) }],
    c.i2c_buses, { caption: "I2C buses" }), c.i2c_buses.map((b) => timing(d, b))),
  ];
}
function timing(d, b) {
  const t = b.timing;
  if (!t) return b.timingr_hex ? notice("warn", `${b.bus_id}: cannot decode ${b.timingr_hex}.`) : null;
  const define = `${d.manifest.fw_header_prefix}_${b.peripheral_name.toUpperCase()}_KERNEL_HZ`;
  return h("div", { style: { "margin-top": "20px" } }, h("h3", null, `Data hold time on ${b.bus_id}`), h("div", { style: { "margin-top": "8px" } }, facts([
    ["TIMINGR", h("code", null, b.timingr_hex)], ["Kernel clock", h("span", null, `${fmt(b.kernel_clock_mhz)} MHz, emitted as `, h("code", null, `${define} ${t.kernel_hz}`))],
    ["Fields", h("code", null, `PRESC ${t.presc}, SCLDEL ${t.scldel}, SDADEL ${t.sdadel}, SCLH ${t.sclh}, SCLL ${t.scll}`)],
    ["Hold time", h("span", null, `${t.presc + 1} \u00d7 ${t.sdadel} \u00f7 ${fmt(b.kernel_clock_mhz)} MHz = `, h("strong", null, `${fmt(t.sda_hold_ns)} ns`))],
    ["Needed", h("span", null, `${fmt(t.required_hold_ns)} ns  `, t.ok ? mark("pass", "Met") : mark("fault", "Not met"))],
    ["Setup time", `${fmt(t.setup_ns)} ns`], ["Clock speed", `About ${fmt(t.scl_khz, 0)} kHz before rise and sync delays`],
  ])));
}
function spice(d) {
  const body = h("div");
  const controlSlot = h("div");
  const simSlot = h("div");
  const visSlot = h("div", { "data-spice-visual": d.slug });
  const evUrl = apiJsonUrl("g0_evidence");
  const renderDeck = (name, spiceData) => {
    const k = d.spice_decks.find((x) => x.name === name);
    const bad = k.bindings.filter((b) => !b.match).length;
    const value = (b, v) => (v === null || v === undefined ? "Missing" : b.field === "tol_pct" ? `${fmt(v, 3)}%` : b.field === "c_uf" ? `${fmt(v * 1e12, 3)} pF` : `${fmt(v, 4)} \u03a9`);
    const deckRes = spiceData?.designs?.[d.slug]?.decks?.find((x) => x.deck === name);
    simSlot.replaceChildren(...(deckRes ? [
      block("Simulation results & measured corners",
        h("span", null, deckRes.passed ? mark("pass", "Nominal pass") : mark("fault", "Nominal fail"),
          deckRes.control ? [" · Negative control ", h("code", null, deckRes.control.fault_override), ": ", deckRes.control.caught ? mark("pass", "Caught") : mark("fault", "Missed")] : null),
        deckRes.measurements?.length > 0
          ? table([{ label: "Corner / Summary", mono: true, cell: (m) => m.label },
            { label: "Measured values", mono: true, cell: (m) => Object.entries(m.metrics || {}).map(([key, val]) => `${key}=${val}`).join(", ") }],
          deckRes.measurements, { caption: "Measured SPICE corners", tall: true })
          : h("p", { class: "muted" }, "No structured corner lines emitted by this deck.")),
    ] : []));
    body.replaceChildren(
      block(k.name, k.title, h("div", null, k.fault_overrides.length > 0 && h("p", { class: "lead" }, "Negative control: ", h("code", null, k.fault_overrides.join("; ")), ". With this change injected, the deck must fail."),
        k.unresolved.map((u) => notice("warn", "Open item for Stage G1: ", words(u), ".")))),
      block("Modelled and fitted values", k.bindings.length ? (bad ? null : `All ${k.bindings.length} bound values match the fitted parts.`) : null, bad > 0 && notice("fault", `${bad} values differ from fitted parts.`), table([
        { label: "Deck parameter", mono: true, sort: (b) => b.param, cell: (b) => b.param },
        { label: "Part", mono: true, sort: (b) => b.refdes, cell: (b) => h("a", { href: href(d.slug, "bom", "", { part: b.refdes }) }, b.refdes) },
        { label: "Part number", mono: true, cell: (b) => b.mpn || "Not fitted" }, { label: "Property", mono: true, cell: (b) => b.field },
        { label: "Modelled", num: true, cell: (b) => value(b, b.modelled) }, { label: "Fitted", num: true, cell: (b) => value(b, b.fitted) },
        { label: "Result", cell: (b) => (b.match ? mark("pass", "Match") : mark("fault", "Mismatch")) },
      ], k.bindings, { caption: "Modelled and fitted values", empty: "No bound parameters in this deck." })),
      block("Deck source", `${k.lines} lines`, h("div", { class: "scroll tall", tabindex: "0", role: "region", "aria-label": "Deck source" }, codeView(k.source, true))));
  };
  let activeDeck = d.spice_decks[0].name;
  let cachedSpice = g0Evidence?.spice || null;
  const showLiveControl = (label) => {
    controlSlot.replaceChildren(notice("none",
      h("p", null, "Live SPICE simulations are run on demand because full fault decks take several minutes."),
      h("button", { class: "button", type: "button", onclick: (e) => loadEvidence(e.currentTarget) }, label)));
  };
  const loadEvidence = (btn) => {
    if (btn) { btn.disabled = true; btn.setAttribute("aria-busy", "true"); btn.textContent = "Running SPICE checks\u2026"; }
    cache.delete(evUrl);
    getJson(evUrl).then((ev) => {
      g0Evidence = ev || g0Evidence; cachedSpice = ev?.spice || null; refreshEvidenceSlots();
      if (cachedSpice?.available) { if (IS_STATIC) controlSlot.replaceChildren(); else showLiveControl("Re-run live SPICE checks"); renderDeck(activeDeck, cachedSpice); }
      else if (cachedSpice?.reason) controlSlot.replaceChildren(notice("none", `SPICE unavailable: ${cachedSpice.reason}. Run `, h("code", null, "make spice"), " locally."));
    }).catch((err) => controlSlot.replaceChildren(notice("fault", h("p", null, `SPICE results could not be loaded: ${err.message}`), h("button", { class: "button", type: "button", onclick: (e) => loadEvidence(e.currentTarget) }, icon("reset"), "Try again"))));
  };
  renderDeck(activeDeck, cachedSpice);
  const initialVis = G.spiceMarginVisual(g0Evidence, d.slug);
  if (initialVis) visSlot.append(initialVis);
  if (IS_STATIC && !cachedSpice) loadEvidence(null);
  else if (!IS_STATIC) showLiveControl(cachedSpice?.available ? "Re-run live SPICE checks" : "Run live SPICE checks");
  return [
    h("div", { class: "tools" }, choose("Deck", d.spice_decks.map((k) => [k.name, k.name]), activeDeck, (n) => { activeDeck = n; renderDeck(n, cachedSpice); }), h("span", { class: "muted" }, "Run ", h("code", null, "make spice"), " locally to re-simulate.")),
    visSlot, controlSlot, simSlot, body,
  ];
}
function codeView(text, isSpice) {
  return h("pre", { class: "code" }, text.replace(/\n$/, "").split("\n").map((line) => {
    const row = h("span", { class: "l" });
    if (!isSpice) row.append(line);
    else if (/^\s*\*/.test(line)) row.append(h("span", { class: line.includes("@hwc-") ? "c-bind" : "c-note" }, line));
    else { const [, head, rest] = line.match(/^(\s*\S*)(.*)$/); row.append(h("span", { class: head.trim().startsWith(".") ? "c-dir" : head.trim() === "+" ? "" : "c-ref" }, head), rest); }
    return row;
  }));
}
function solid(d) {
  const board = d.mechanics;
  const [bw, bh] = board.board_size_mm;
  const keepouts = board.keepouts_3d || [];
  if (!d.has_mcad) {
    const boxes = [{ name: "board", min: [-bw / 2, -bh / 2, -board.pcb_thickness_mm], max: [bw / 2, bh / 2, 0], fill: "#3B6E52" }, ...keepouts.map((k) => ({ name: k.refdes, min: k.bbox_mm.slice(0, 3), max: k.bbox_mm.slice(3), fill: "#6C83A3" }))];
    return block("Board and keepouts", `${keepouts.length} reserved volumes on a ${bw} \u00d7 ${bh} mm board.`, boxViewer(boxes, {}));
  }
  const body = h("div", null, h("p", { class: "empty" }, "Loading 3D enclosure"));
  const mcadUrl = apiJsonUrl("mcad/pocket");
  const retry = () => h("button", { class: "button", type: "button", onclick: () => { cache.delete(mcadUrl); render(); } }, icon("reset"), "Try again");
  getJson(mcadUrl).then((m) => {
    if (!m.ok || !m.parts.length) cache.delete(mcadUrl);
    if (!m.parts.length) throw new Error(m.error || "sculta did not return any parts.");
    const shell = /cover|frame|oled|glass/;
    const colour = (n) => (/pcb/.test(n) ? "#3B6E52" : /battery/.test(n) ? "#555D69" : /switch/.test(n) ? "#B84A27" : shell.test(n) ? "#C5BCAE" : "#6C83A3");
    const boxes = [...m.parts.map((p) => ({ name: p.name, min: p.bbox_min, max: p.bbox_max, fill: colour(p.name), wire: shell.test(p.name) || p.volume < 0.3 * p.size.reduce((a, b) => a * b, 1) })),
      ...m.keepouts.map((k) => ({ name: `${k.refdes} keepout`, min: k.bbox_mm.slice(0, 3), max: k.bbox_mm.slice(3), fill: "#B84A27", wire: true, keepout: true }))];
    const tight = m.parts.filter((p) => !p.watertight || p.non_manifold_edges);
    const asset = (n) => m.assets[n];
    body.replaceChildren(...[
      !m.ok && notice("fault", m.error && h("p", null, m.error), m.geometry_errors.length > 0 && h("ul", null, m.geometry_errors.map((x) => h("li", null, x))), retry()),
      block("Interactive 3D envelope", "Drag to rotate, scroll to zoom, or slide to separate internal layers.", boxViewer(boxes, { keepouts: true }),
        h("p", { style: { "margin-top": "12px" } }, h("a", { class: "button", href: asset("enclosure.glb"), download: "enclosure.glb" }, icon("download"), "Download exact 3D model (.glb)"))),
      block("Rendered views (real sculta CAD)", null, h("div", { class: "renders" }, [["iso.png", "Isometric CAD render"], ["quad.png", "Four orthographic CAD views"]].map(([n, text]) => h("figure", null, h("a", { href: asset(n) }, h("img", { src: asset(n), alt: `${text} of OpenPhone enclosure`, width: 960, height: 960, loading: "lazy" })), h("figcaption", null, text))))),
      block("Dimensioned blueprint", null, h("a", { href: asset("blueprint.svg"), style: { display: "block" } }, h("img", { class: "blueprint", src: asset("blueprint.svg"), alt: "Orthographic blueprint of OpenPhone enclosure" }))),
      block("Clearances", `Every gap must be at least ${m.clearance_min_mm} mm.`, table([{ label: "From", mono: true, cell: (c) => c.a }, { label: "To", mono: true, cell: (c) => c.b }, { label: "Smallest gap", num: true, sort: (c) => c.min_mm, cell: (c) => `${c.min_mm.toFixed(2)} mm` }, { label: "Result", cell: (c) => (c.ok ? mark("pass", "Clear") : mark("fault", words(c.status).toLowerCase())) }], m.clearances, { caption: "Clearances" })),
      block("Watertight parts", tight.length ? `${tight.length} parts have invalid geometry.` : `All ${m.parts.length} parts are watertight closed solids.`, table([{ label: "Part", mono: true, sort: (p) => p.name, cell: (p) => p.name }, { label: "Size (mm)", num: true, cell: (p) => p.size.map((v) => v.toFixed(2)).join(" \u00d7 ") }, { label: "Volume (mm\u00b3)", num: true, sort: (p) => p.volume, cell: (p) => fmt(p.volume, 0) }, { label: "Closed", cell: (p) => (p.watertight ? mark("pass", "Yes") : mark("fault", "No")) }, { label: "Invalid edges", num: true, cell: (p) => p.non_manifold_edges }], m.parts, { caption: "Enclosure parts" })),
      block("Keepouts", "Each reserved PCB keepout volume matches one modelled CAD solid.", table([{ label: "Reference", mono: true, cell: (k) => k.refdes }, { label: "Matching part", cell: (k) => (k.part ? mark("pass", h("code", null, k.part)) : mark("fault", "No match")) }, { label: "Lowest corner (mm)", num: true, cell: (k) => k.bbox_mm.slice(0, 3).join(", ") }, { label: "Highest corner (mm)", num: true, cell: (k) => k.bbox_mm.slice(3).join(", ") }], m.keepouts, { caption: "Keepouts" })),
      m.lint_findings.length > 0 && block("Geometry notes", "Reported by sculta; non-blocking.", table([{ label: "Part", mono: true, cell: (f) => f.part }, { label: "Note", cell: (f) => f.message }], m.lint_findings, { caption: "Geometry warnings" })),
    ].filter(Boolean));
  }).catch((e) => body.replaceChildren(notice("fault", h("p", null, `The enclosure could not be loaded. ${e.message}`), retry())));
  return body;
}
function paintOrder(boxes, eye, solidView) {
  const outline = (b) => b.wire || !solidView;
  const canHide = (a, b) => ![0, 1, 2].some((i) => (eye[i] > 1e-9 && a.max[i] <= b.min[i] + 1e-6) || (eye[i] < -1e-9 && a.min[i] >= b.max[i] - 1e-6));
  const depth = (b) => eye.reduce((t, e, i) => t + (e * (b.min[i] + b.max[i])) / 2, 0);
  const left = boxes.filter((b) => !outline(b)).sort((a, b) => depth(a) - depth(b));
  const out = [];
  while (left.length) { const next = left.findIndex((b) => !left.some((o) => o !== b && canHide(b, o) && !canHide(o, b))); out.push(...left.splice(Math.max(next, 0), 1)); }
  return [...out, ...boxes.filter(outline)];
}
function boxViewer(boxes, { keepouts }) {
  const START = { yaw: -0.6, pitch: 0.95, zoom: 1 };
  const view = { ...START, spread: 0, solid: true, keepouts: false, hover: "" };
  const canvas = h("canvas", { class: "canvas", tabindex: "0", role: "img", "aria-label": `3D view of ${boxes.length} boxes. Use arrow keys to turn, plus and minus to zoom.` });
  const label = h("span", { class: "mono" });
  const FACES = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
  const AXIS = [2, 2, 1, 1, 0, 0]; const SHADE = [0.62, 1, 0.8, 0.8, 0.72, 0.72];
  const solidBoxes = boxes.filter((b) => !b.keepout);
  const centre = [0, 1, 2].map((i) => (Math.min(...solidBoxes.map((b) => b.min[i])) + Math.max(...solidBoxes.map((b) => b.max[i]))) / 2);
  const radius = Math.hypot(...[0, 1, 2].map((i) => Math.max(...solidBoxes.map((b) => b.max[i])) - centre[i]));
  let queued = false; let faces = [];
  const tint = (hex, k) => `rgb(${[1, 3, 5].map((i) => Math.round(parseInt(hex.slice(i, i + 2), 16) * k)).join(" ")})`;
  const draw = () => {
    queued = false;
    const [w, hgt, dpr] = [canvas.clientWidth, canvas.clientHeight, window.devicePixelRatio || 1];
    if (!w) return;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(hgt * dpr)) { canvas.width = Math.round(w * dpr); canvas.height = Math.round(hgt * dpr); }
    const g = canvas.getContext("2d"); g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, w, hgt);
    const scale = (Math.min(w, hgt) / 2 / radius) * 0.92 * view.zoom;
    const [cy, sy, cp, sp] = [Math.cos(view.yaw), Math.sin(view.yaw), Math.cos(view.pitch), Math.sin(view.pitch)];
    const project = ([x, y, z]) => { const [px, py, pz] = [x - centre[0], y - centre[1], (z - centre[2]) * (1 + view.spread)]; const [rx, ry] = [px * cy - py * sy, px * sy + py * cy]; return [w / 2 + rx * scale, hgt / 2 - (ry * sp + pz * cp) * scale]; };
    faces = [];
    const eye = [-cp * sy, -cp * cy, sp];
    paintOrder(boxes.filter((b) => !b.keepout || view.keepouts), eye, view.solid).forEach((b) => {
      const v = Array.from({ length: 8 }, (_, i) => project([i & 1 ? b.max[0] : b.min[0], i & 2 ? b.max[1] : b.min[1], i & 4 ? b.max[2] : b.min[2]]));
      const filled = view.solid && !b.wire;
      FACES.forEach((f, n) => { if (!filled || eye[AXIS[n]] * (n % 2 ? 1 : -1) > 0) faces.push({ b, pts: f.map((i) => v[i]), shade: SHADE[n] }); });
    });
    const trace = (pts) => { g.beginPath(); pts.forEach((p, i) => (i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1]))); g.closePath(); };
    faces.forEach((f) => { trace(f.pts); if (view.solid && !f.b.wire) { g.fillStyle = tint(f.b.fill, f.shade); g.fill(); } g.setLineDash(f.b.keepout ? [4, 3] : []); g.strokeStyle = f.b.keepout ? "#B84A27" : f.b.wire && view.solid ? "#8F8473" : "#1E1B16"; g.lineWidth = 0.85; g.stroke(); });
    g.setLineDash([]); g.strokeStyle = "#1B4D89"; g.lineWidth = 2.2;
    faces.filter((f) => f.b.name === view.hover).forEach((f) => { trace(f.pts); g.stroke(); });
  };
  const queue = () => { if (!queued) { queued = true; requestAnimationFrame(draw); } };
  const turn = (dx, dy) => { view.yaw += dx * 0.008; view.pitch = Math.max(0, Math.min(Math.PI, view.pitch - dy * 0.008)); queue(); };
  const scaleBy = (k) => { view.zoom = Math.max(0.4, Math.min(12, view.zoom * k)); queue(); };
  const inside = (pts, x, y) => pts.reduce((odd, [ax, ay], i) => { const [bx, by] = pts[(i + 3) % 4]; return (ay > y) !== (by > y) && x < ((bx - ax) * (y - ay)) / (by - ay) + ax ? !odd : odd; }, false);
  let last = null;
  canvas.addEventListener("pointerdown", (e) => { last = e; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener("pointermove", (e) => { if (last) { turn(e.clientX - last.clientX, e.clientY - last.clientY); last = e; return; } const hit = [...faces].reverse().find((f) => (!f.b.wire || !view.solid) && inside(f.pts, e.offsetX, e.offsetY)); if ((hit?.b.name || "") !== view.hover) pick(hit?.b.name || ""); });
  canvas.addEventListener("pointerup", () => { last = null; }); canvas.addEventListener("pointercancel", () => { last = null; });
  canvas.addEventListener("wheel", (e) => { e.preventDefault(); scaleBy(Math.exp(-Math.max(-120, Math.min(120, e.deltaY)) * 0.002)); }, { passive: false });
  canvas.addEventListener("keydown", (e) => { const move = { ArrowLeft: [-15, 0], ArrowRight: [15, 0], ArrowUp: [0, -15], ArrowDown: [0, 15] }[e.key]; if (move) turn(...move); else if (e.key === "+" || e.key === "=") scaleBy(1.2); else if (e.key === "-") scaleBy(1 / 1.2); else return; e.preventDefault(); });
  const select = h("select", { onchange: (e) => pick(e.target.value) }, h("option", { value: "" }, "None"), boxes.map((b) => h("option", { value: b.name }, b.name)));
  function pick(name) { view.hover = name; select.value = name; const b = boxes.find((x) => x.name === name); label.textContent = b ? b.max.map((v, i) => (v - b.min[i]).toFixed(2)).join(" \u00d7 ") + " mm" : ""; if (b?.keepout && !view.keepouts) { view.keepouts = true; if (box) box.checked = true; } queue(); }
  const box = keepouts ? h("input", { type: "checkbox", onchange: (e) => { view.keepouts = e.target.checked; queue(); } }) : null;
  const spread = h("input", { type: "range", min: 0, max: 8, step: 0.1, value: 0, oninput: (e) => { view.spread = Number(e.target.value); queue(); } });
  const shaded = h("input", { type: "checkbox", checked: true, onchange: (e) => { view.solid = e.target.checked; queue(); } });
  const watcher = new ResizeObserver(queue); watcher.observe(canvas); cleanup = () => watcher.disconnect();
  return h("div", null, h("div", { class: "tools", style: { "margin-bottom": "10px" } }, h("label", { class: "field" }, "Highlight", select), h("label", { class: "field" }, shaded, h("span", null, "Shaded")), box && h("label", { class: "field" }, box, h("span", null, "Keepouts")),
    h("label", { class: "field" }, "Separate layers", spread), h("button", { class: "button", type: "button", onclick: () => { Object.assign(view, START, { spread: 0 }); spread.value = 0; pick(""); } }, icon("reset"), "Reset view"), label), h("div", { class: "scroll" }, canvas));
}
function files(d) {
  const lists = [["Generated files", d.artifacts, false, `build/${d.slug}`], ["Design files", d.sources, true, `designs/${d.slug}`]];
  const preview = h("div", null, h("p", { class: "empty" }, "Choose a file to preview it."));
  const size = (n) => (n < 1024 ? `${n} B` : `${fmt(n / 1024, 1)} KB`);
  const show = async (path, isDesign, button) => {
    button.closest(".files").querySelectorAll("tr[aria-selected]").forEach((x) => x.removeAttribute("aria-selected"));
    button.closest("tr").setAttribute("aria-selected", "true");
    preview.replaceChildren(h("p", { class: "empty" }, "Loading file"));
    try {
      const text = await (await request(artifactUrl(d.slug, path, { isDesign }))).text();
      const LIMIT = 4000; const lines = text.split("\n");
      preview.replaceChildren(h("div", { class: "head", style: { "margin-bottom": "8px" } }, h("h3", { class: "mono" }, path),
        h("a", { href: artifactUrl(d.slug, path, { isDesign, download: true }), download: IS_STATIC && path.split("/").pop() }, "Download"),
        STATIC_META && STATIC_META.provenance_verified !== false && STATIC_META.repo_url && STATIC_META.commit && isDesign && webLink(`${STATIC_META.repo_url}/blob/${encodeURIComponent(STATIC_META.commit)}/designs/${d.slug}/${encodePath(path)}`, "View on GitHub")),
        lines.length > LIMIT && h("p", { class: "muted" }, `Showing the first ${fmt(LIMIT)} of ${fmt(lines.length)} lines.`),
        h("div", { class: "scroll", tabindex: "0", role: "region", "aria-label": path }, codeView(lines.slice(0, LIMIT).join("\n"), path.endsWith(".cir"))));
    } catch (e) { preview.replaceChildren(notice("fault", e.message)); }
  };
  return h("div", { class: "files" }, h("div", null, lists.map(([name, list, isDesign, where]) => h("div", { style: { "margin-bottom": "20px" } }, h("h3", null, name), h("p", { class: "muted mono", style: { "margin-bottom": "6px" } }, where),
    list.length ? table([{ label: "File", cell: (f) => h("button", { class: "link mono", type: "button", onclick: (e) => show(f.path, isDesign, e.currentTarget) }, f.path) }, { label: "Size", num: true, sort: (f) => f.size, cell: (f) => size(f.size) }], list, { caption: name })
      : h("p", { class: "muted" }, d.manifest.mode === "envelope" ? "Envelope designs do not emit netlist bundles." : "Run make emit to generate files.")))), preview);
}

/* Live evaluation & static snapshot report */
const verdicts = new Map();
let running = false;
let reportInvoker = null;
let snapshotError = "";
let g0Evidence = null;
function targets(view) {
  if (view === "openphone") return [BENCH_SLUG, POCKET_SLUG];
  if (PRODUCT_SLUGS.has(view)) return [view];
  return ALL_SLUGS;
}
function closeResults() {
  const panel = $("results"); if (panel.hidden) return;
  panel.hidden = true; $("chip").setAttribute("aria-expanded", "false"); showChip(route().view);
  const back = reportInvoker && document.contains(reportInvoker) ? reportInvoker : $("chip"); reportInvoker = null; back?.focus();
}
const resultsHeader = (label) => h("div", { class: "results-head" }, h("strong", null, label), h("button", { class: "button icon-only", type: "button", "aria-label": "Close report", title: "Close (Esc)", onclick: closeResults }, icon("x")));
function showChip(view) {
  const chip = $("chip"); const run = $("run"); const wanted = targets(view);
  const found = wanted.map((x) => verdicts.get(x)).filter(Boolean);
  if (IS_STATIC) return showSnapshot(wanted, found);
  if (run) {
    run.hidden = false; run.disabled = running; run.setAttribute("aria-busy", String(running));
    run.replaceChildren(...(running ? [icon("busy"), "Running evaluation"] : ["Run Live ", h("code", null, "hwc"), " Check"]));
  }
  chip.disabled = !found.length; chip.className = "chip is-idle";
  if (!found.length) { chip.replaceChildren("Not evaluated yet"); $("results").hidden = true; chip.setAttribute("aria-expanded", "false"); return; }
  const failed = found.filter((x) => !x.ok).length;
  const sum = (key) => found.reduce((t, x) => t + (x[key] || 0), 0);
  chip.className = `chip ${failed ? "is-fault" : ""}`;
  chip.replaceChildren(failed ? mark("fault", `Failed, ${sum("errors")} errors`) : found.length < wanted.length ? mark("none", `${found.length}/${wanted.length} checked`) : mark("pass", `G0 passed, ${fmt(sum("elapsed_ms"), 0)} ms`), icon($("results").hidden ? "down" : "up"));
  if (!$("results").hidden) $("results").replaceChildren(resultsHeader("Live evaluation results"), ...found.map(verdictView));
}
function verdictView(v) {
  if (v.error) return h("div", { style: { "margin-bottom": "18px" } }, h("h2", null, NAMES[v.slug]), notice("fault", h("p", null, v.error)));
  const m = v.manifest_summary;
  const problems = v.steps.flatMap((x) => [...(x.report?.errors || []).map((e) => ["fault", x.name, e]), ...(x.report?.warnings || []).map((e) => ["warn", x.name, e]), ...(!x.ok && x.stderr ? [["fault", x.name, { message: x.stderr }]] : [])]);
  return h("div", { style: { "margin-bottom": "18px" } }, h("div", { class: "head" }, h("h2", null, NAMES[v.slug]), v.ok ? mark("pass", "Passed") : mark("fault", "Failed"),
    h("span", { class: "muted" }, `${m.passed_count ?? 0}/${m.required_count ?? 0} checks passed · ${v.errors} errors · ${v.warnings} warnings · ${fmt(v.elapsed_ms, 0)} ms`)),
  v.artifacts_stale && notice("warn", "Emitted files are older than the design. Run ", h("code", null, "make emit"), "."),
  h("div", { style: { "margin-top": "10px" } }, table([{ label: "Step", cell: (x) => x.name }, { label: "Result", cell: (x) => (x.ok ? mark("pass", "Passed") : mark("fault", "Failed")) }, { label: "Exit", num: true, cell: (x) => x.exit_code ?? "Skipped" }, { label: "Errors", num: true, cell: (x) => x.errors }, { label: "Warnings", num: true, cell: (x) => x.warnings }, { label: "Time", num: true, cell: (x) => `${fmt(x.elapsed_ms, 0)} ms` }, { label: "Command", mono: true, cell: (x) => x.command }], v.steps, { caption: "Evaluation steps" })),
  problems.length > 0 && h("div", { style: { "margin-top": "10px" } }, table([{ label: "Step", cell: (x) => x[1] }, { label: "Level", cell: (x) => (x[0] === "fault" ? mark("fault", "Error") : mark("warn", "Warning")) }, { label: "Code", mono: true, cell: (x) => [x[2].code, x[2].subcode].filter(Boolean).join(" / ") }, { label: "Message", cell: (x) => { const fix = x[2].suggested_fix; return h("div", null, x[2].message || "", fix && h("span", { class: "fix-note" }, `Suggested fix: ${fix.action}${fix.target_file ? ` (${fix.target_file})` : ""}`)); } }], problems, { caption: "Errors and warnings" })));
}
function showSnapshot(wanted, found) {
  const [chip, run, panel] = [$("chip"), $("run"), $("results")];
  const failed = found.filter((x) => !x.ok);
  const verified = STATIC_META && STATIC_META.provenance_verified !== false;
  if (run) run.hidden = true; chip.setAttribute("aria-expanded", String(!panel.hidden)); chip.disabled = false;
  chip.className = `chip ${!STATIC_META || !verified ? "is-warn" : snapshotError || failed.length ? "is-fault" : found.length < wanted.length ? "is-idle" : ""}`;
  chip.replaceChildren(!STATIC_META ? mark("warn", "Report unavailable") : snapshotError ? mark("fault", "Snapshot failed") : failed.length ? mark("fault", `Failed (${failed.length})`) : found.length < wanted.length ? mark("none", "Loading report") : verified ? mark("pass", `G0 passed (${STATIC_META.short_commit})`) : mark("warn", `Unverified (${STATIC_META.short_commit})`), icon(panel.hidden ? "down" : "up"));
  if (!panel.hidden) {
    panel.replaceChildren(resultsHeader(verified ? "Stage G0 snapshot evaluation report" : "Unverified evaluation snapshot"),
      ...(STATIC_META ? [snapshotIntro(), ...found.map(verdictView), fullSuiteBlock()] : [notice("warn", h("p", null, "static/static-meta.js could not be loaded."))]));
  }
}
function snapshotIntro() {
  const g = STATIC_META.gate_summary;
  const verified = STATIC_META.provenance_verified !== false;
  return h("div", { style: { "margin-bottom": "18px" } },
    !verified && notice("warn", "This snapshot does not match a clean commit tree."),
    h("p", { class: "lead" }, "Computed from commit ", webLink(`${STATIC_META.repo_url}/commit/${encodeURIComponent(STATIC_META.commit)}`, h("code", null, STATIC_META.short_commit)), `, exported ${STATIC_META.exported_at_utc.slice(0, 16).replace("T", " at ")} UTC.`),
    h("div", { style: { "margin-top": "10px" } }, table([{ label: "Ran for snapshot", cell: (x) => x.label }, { label: "Tool", mono: true, cell: (x) => x.tool }, { label: "Passed", num: true, cell: (x) => `${x.passed} of ${x.runs}` }, { label: "Result", cell: (x) => (x.passed === x.runs ? mark("pass", "Passed") : mark("fault", "Failed")) }], g.snapshot_steps, { caption: "Snapshot steps" })));
}
function evidenceBlock() {
  if (!g0Evidence) return null;
  const rows = [];
  const mut = g0Evidence.mutate;
  if (mut?.available) rows.push(["Mutation suite", "hwc mutate", `${mut.mutations_caught}/${mut.mutations_applicable} defects, ${mut.invariances_passed}/${mut.invariances_total} invariances`, mut.ok]);
  const sp = g0Evidence.spice;
  if (sp?.available) {
    const entries = Object.values(sp.designs || {});
    rows.push(["SPICE simulations & controls", "hwc spice --verify-controls", `${entries.reduce((t, x) => t + (x.decks_passed || 0), 0)}/${entries.reduce((t, x) => t + (x.decks_total || 0), 0)} decks, ${entries.reduce((t, x) => t + (x.controls_caught || 0), 0)}/${entries.reduce((t, x) => t + (x.controls_total || 0), 0)} negative controls`, sp.ok]);
  }
  const ec = g0Evidence.ec_test;
  if (ec?.available) rows.push(["C11 ASan/UBSan firmware tests", "make ec-test", `${(ec.suites || []).filter((x) => x.ok).length}/${(ec.suites || []).length} suites passed`, ec.ok]);
  const sw = g0Evidence.sw_test;
  if (sw?.available) rows.push(["A/B boot image tests", "make sw-test", sw.ok ? "Passed" : "Failed", sw.ok]);
  if (!rows.length) return null;
  return h("div", { style: { "margin": "14px 0 18px" } }, h("h2", null, "Additional Stage G0 evidence"), table([{ label: "Suite", cell: (r) => r[0] }, { label: "Tool", mono: true, cell: (r) => r[1] }, { label: "Detail", cell: (r) => r[2] }, { label: "Result", cell: (r) => (r[3] ? mark("pass", "Passed") : mark("fault", "Failed")) }], rows, { caption: "Additional G0 evidence" }));
}
function fullSuiteBlock() {
  const g = STATIC_META.gate_summary;
  return h("div", null, evidenceBlock(), h("h2", null, "Full G0 command"), h("p", { class: "lead" }, g.full_suite_note.split("`").map((t, i) => (i % 2 ? h("code", null, t) : t))),
    h("div", { style: { "margin-top": "10px" } }, table([{ label: "Not in snapshot", cell: (x) => x.covers }, { label: "Command", mono: true, cell: (x) => x.command }], g.full_suite_steps, { caption: "Full suite steps" })));
}
async function loadSnapshot() {
  try {
    Object.entries(await getJson(apiJsonUrl("evaluations"))).forEach(([slug, verdict]) => verdicts.set(slug, verdict));
    g0Evidence = await getJson(apiJsonUrl("g0_evidence")).catch(() => null);
    snapshotError = "";
  } catch (error) { snapshotError = error.message; }
  showChip(route().view); refreshEvidenceSlots();
}
function toggleResults(invoker) {
  const open = $("results").hidden;
  if (open) reportInvoker = invoker || document.activeElement;
  $("results").hidden = !open; $("chip").setAttribute("aria-expanded", String(open)); showChip(route().view);
  if (open) { if (snapshotError) loadSnapshot(); $("results").querySelector(".results-head button")?.focus(); }
}
async function evaluate() {
  if (running) return;
  running = true; showChip(route().view); say("Evaluation started");
  const wanted = targets(route().view);
  await Promise.all(wanted.map(async (slug) => {
    try { verdicts.set(slug, await (await request(`api/design/${slug}/evaluate`, { method: "POST" })).json()); }
    catch (e) { verdicts.set(slug, { slug, ok: false, error: e.message, errors: 1 }); }
  }));
  running = false; cache.clear(); g0Evidence = null; await render();
  $("results").hidden = false; $("chip").setAttribute("aria-expanded", "true"); showChip(route().view); refreshEvidenceSlots();
  $("results").querySelector(".results-head button")?.focus();
}
$("run")?.addEventListener("click", (e) => { if (IS_STATIC) toggleResults(e.currentTarget); else { reportInvoker = e.currentTarget; evaluate(); } });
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
