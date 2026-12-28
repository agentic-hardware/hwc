"""KiCad `.kicad_sch` reader and SVG renderer for the pages that `hwc emit` writes.

The reader keeps only what the viewer draws: symbols, wires, no-connects, global labels, and sheet
boxes. Every drawn wire, pin, and label carries `data-net`, and every symbol carries `data-refdes`,
so that the browser can highlight a net or open a part without a second lookup.
"""

from __future__ import annotations

import math
import re
from dataclasses import dataclass, field
from html import escape
from pathlib import Path

PAPER_MM = {"A4": (297.0, 210.0), "A3": (420.0, 297.0), "A2": (594.0, 420.0), "A1": (841.0, 594.0)}
FRAME_MM = 6.0
# KiCad text of size 1.0 advances about 1.0 mm. A monospace glyph is about 0.6 em wide.
FONT_SCALE = 1.45
TOKEN_RE = re.compile(r'"((?:[^"\\]|\\.)*)"|([()])|([^\s()"]+)')
ESCAPE_RE = re.compile(r"\\(.)")
Point = tuple[float, float]

STYLE = """
.sch{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.sch .paper{fill:#fff}.sch .frame{fill:none;stroke:#4a505c;stroke-width:.25}
.sch .body{fill:#fbfaf7;stroke:#16181d;stroke-width:.2}
.sch .pinline{stroke:#16181d;stroke-width:.18;fill:none}
.sch .wire{stroke:#15603a;stroke-width:.22;fill:none;stroke-linecap:round}
.sch .hit{stroke:transparent;stroke-width:2.2;fill:none;pointer-events:stroke}
.sch .flag{fill:#fff;stroke:#4a505c;stroke-width:.14}
.sch .nettext{fill:#16181d}.sch .pinname{fill:#16181d}.sch .pinnum{fill:#4a505c}
.sch .ref{fill:#16181d;font-weight:700}.sch .val{fill:#4a505c}
.sch .nc{stroke:#b45309;stroke-width:.2;fill:none}
.sch .sheetbox{fill:#fbfaf7;stroke:#16181d;stroke-width:.25}
.sch .title{fill:#16181d;font-weight:700}.sch .note{fill:#4a505c}
.sch [data-net],.sch [data-refdes],.sch [data-sheet]{cursor:pointer}
"""


class SchematicError(ValueError):
    """The file is not a schematic that this reader understands."""


def parse_sexpr(text: str) -> list:
    """Parse one S-expression into nested lists of strings."""
    stack: list[list] = [[]]
    for m in TOKEN_RE.finditer(text):
        string, paren, atom = m.groups()
        if paren == "(":
            stack.append([])
        elif paren == ")":
            if len(stack) < 2:
                raise SchematicError("unbalanced `)`")
            done = stack.pop()
            stack[-1].append(done)
        elif atom is not None:
            stack[-1].append(atom)
        else:
            stack[-1].append(ESCAPE_RE.sub(lambda e: "\n" if e.group(1) == "n" else e.group(1), string))
    if len(stack) != 1 or not stack[0] or not isinstance(stack[0][0], list):
        raise SchematicError("unbalanced or empty S-expression")
    return stack[0][0]


def children(node: list, key: str) -> list[list]:
    return [c for c in node if isinstance(c, list) and c and c[0] == key]


def child(node: list, key: str) -> list:
    return next((c for c in node if isinstance(c, list) and c and c[0] == key), [])


def numbers(node: list, count: int) -> list[float]:
    """The first `count` numeric arguments of a node; missing ones are zero."""
    out = []
    for raw in node[1 : count + 1]:
        try:
            out.append(float(raw))
        except (TypeError, ValueError):
            out.append(0.0)
    return out + [0.0] * (count - len(out))


def arg(node: list, default: str = "") -> str:
    """First argument of a node, as text."""
    return str(node[1]) if len(node) > 1 else default


def font_size(node: list, default: float = 1.27) -> float:
    size = numbers(child(child(child(node, "effects"), "font"), "size"), 1)[0]
    return size or default


@dataclass
class LibPin:
    number: str
    name: str
    x: float
    y: float
    angle: float
    length: float


@dataclass
class LibUnit:
    rects: list[tuple[float, float, float, float]] = field(default_factory=list)
    pins: list[LibPin] = field(default_factory=list)


@dataclass
class Pin:
    number: str
    name: str
    tip: Point
    end: Point
    net: str = ""
    nc: bool = False


@dataclass
class Text:
    value: str
    at: Point
    size: float


@dataclass
class Symbol:
    unit: int
    rects: list[tuple[Point, Point]]
    pins: list[Pin]
    ref: Text
    val: Text


@dataclass
class Label:
    net: str
    at: Point
    angle: float
    size: float


@dataclass
class SheetBox:
    name: str
    file: str
    at: Point
    size: Point


@dataclass
class Schematic:
    title: str
    rev: str
    paper: str
    comments: list[str]
    symbols: list[Symbol]
    wires: list[tuple[Point, Point, str]]
    labels: list[Label]
    no_connects: list[Point]
    sheets: list[SheetBox]

    @property
    def size_mm(self) -> Point:
        return PAPER_MM.get(self.paper, PAPER_MM["A3"])


def key_of(p: Point) -> tuple[int, int]:
    """Grid key that ignores rounding noise below 0.01 mm."""
    return round(p[0] * 100), round(p[1] * 100)


class NetMap:
    """Joins wire ends that touch and names each group by its global label."""

    def __init__(self) -> None:
        self.parent: dict[tuple[int, int], tuple[int, int]] = {}
        self.names: dict[tuple[int, int], str] = {}

    def find(self, p: Point) -> tuple[int, int]:
        k = key_of(p)
        self.parent.setdefault(k, k)
        while self.parent[k] != k:
            self.parent[k] = self.parent[self.parent[k]]
            k = self.parent[k]
        return k

    def join(self, a: Point, b: Point) -> None:
        self.parent[self.find(a)] = self.find(b)

    def net(self, p: Point) -> str:
        return self.names.get(self.find(p), "")


def place(at: list[float], mirror: str, x: float, y: float) -> Point:
    """Library point (y up) to page point (y down): rotate, mirror, then translate."""
    rad = math.radians(at[2])
    c, s = round(math.cos(rad), 9), round(math.sin(rad), 9)
    rx, ry = x * c - y * s, x * s + y * c
    if mirror == "x":
        ry = -ry
    elif mirror == "y":
        rx = -rx
    return round(at[0] + rx, 4), round(at[1] - ry, 4)


def read_library(root: list) -> dict[tuple[str, int], LibUnit]:
    """Units keyed by (library id, unit number). Unit 0 holds graphics that all units share."""
    out: dict[tuple[str, int], LibUnit] = {}
    for sym in children(child(root, "lib_symbols"), "symbol"):
        for sub in children(sym, "symbol"):
            m = re.search(r"_(\d+)_\d+$", str(sub[1]))
            unit = out.setdefault((str(sym[1]), int(m.group(1)) if m else 1), LibUnit())
            for r in children(sub, "rectangle"):
                unit.rects.append((*numbers(child(r, "start"), 2), *numbers(child(r, "end"), 2)))
            for p in children(sub, "pin"):
                pose = numbers(child(p, "at"), 3) + numbers(child(p, "length"), 1)
                unit.pins.append(LibPin(arg(child(p, "number")), arg(child(p, "name")), *pose))
    return out


def read_symbol(node: list, library: dict[tuple[str, int], LibUnit]) -> Symbol:
    at = numbers(child(node, "at"), 3)
    mirror = arg(child(node, "mirror"))
    unit = int(numbers(child(node, "unit"), 1)[0]) or 1
    props = {str(p[1]): p for p in children(node, "property") if len(p) > 2}

    def text(key: str) -> Text:
        p = props.get(key, [])
        pos = numbers(child(p, "at"), 2) if p else at[:2]
        return Text(str(p[2]) if p else "", (pos[0], pos[1]), font_size(p) if p else 1.27)

    name = arg(child(node, "lib_id"))
    parts = [library[k] for k in ((name, 0), (name, unit)) if k in library]
    pins, rects = [], []
    for part in parts:
        for x0, y0, x1, y1 in part.rects:
            rects.append((place(at, mirror, x0, y0), place(at, mirror, x1, y1)))
        for p in part.pins:
            rad = math.radians(p.angle)
            ex, ey = p.x + p.length * math.cos(rad), p.y + p.length * math.sin(rad)
            pins.append(Pin(p.number, p.name, place(at, mirror, p.x, p.y), place(at, mirror, ex, ey)))
    return Symbol(unit, rects, pins, text("Reference"), text("Value"))


def read_schematic(path: Path) -> Schematic:
    root = parse_sexpr(path.read_text(encoding="utf-8"))
    if root[0] != "kicad_sch":
        raise SchematicError(f"{path.name} is not a kicad_sch file")
    library = read_library(root)
    block = child(root, "title_block")
    symbols = [read_symbol(n, library) for n in children(root, "symbol")]
    labels = []
    for n in children(root, "global_label"):
        x, y, angle = numbers(child(n, "at"), 3)
        labels.append(Label(str(n[1]), (x, y), angle % 360, font_size(n, 1.0)))
    segments, nets = [], NetMap()
    for n in children(root, "wire"):
        pts = [tuple(numbers(p, 2)) for p in children(child(n, "pts"), "xy")]
        for a, b in zip(pts, pts[1:]):
            nets.join(a, b)
            segments.append((a, b))
    for lab in labels:
        nets.names.setdefault(nets.find(lab.at), lab.net)
    no_connects = [tuple(numbers(child(n, "at"), 2)) for n in children(root, "no_connect")]
    open_ends = {key_of(p) for p in no_connects}
    for sym in symbols:
        for pin in sym.pins:
            pin.net = nets.net(pin.tip)
            pin.nc = key_of(pin.tip) in open_ends
    sheets = []
    for n in children(root, "sheet"):
        props = {str(p[1]): str(p[2]) for p in children(n, "property") if len(p) > 2}
        sheets.append(SheetBox(
            props.get("Sheetname", ""), props.get("Sheetfile", ""),
            tuple(numbers(child(n, "at"), 2)), tuple(numbers(child(n, "size"), 2)),
        ))
    return Schematic(
        arg(child(block, "title"), path.stem), arg(child(block, "rev")), arg(child(root, "paper"), "A3"),
        [str(c[2]) for c in children(block, "comment") if len(c) > 2],
        symbols, [(a, b, nets.net(a)) for a, b in segments], labels, no_connects, sheets,
    )


def num(v: float) -> str:
    return f"{v:.3f}".rstrip("0").rstrip(".") or "0"


def svg_text(value: str, x: float, y: float, size: float, cls: str, anchor: str = "start", turn: float = 0.0) -> str:
    if not value:
        return ""
    spin = f' transform="rotate({num(turn)} {num(x)} {num(y)})"' if turn else ""
    return (
        f'<text class="{cls}" x="{num(x)}" y="{num(y)}" font-size="{num(size * FONT_SCALE)}" '
        f'text-anchor="{anchor}" dominant-baseline="central"{spin}>{escape(value)}</text>'
    )


def svg_line(a: Point, b: Point, cls: str) -> str:
    return f'<line class="{cls}" x1="{num(a[0])}" y1="{num(a[1])}" x2="{num(b[0])}" y2="{num(b[1])}"/>'


def net_attr(net: str) -> str:
    return f' data-net="{escape(net, quote=True)}"' if net else ""


def draw_pin(pin: Pin) -> str:
    dx, dy = pin.end[0] - pin.tip[0], pin.end[1] - pin.tip[1]
    length = math.hypot(dx, dy) or 1.0
    ux, uy = dx / length, dy / length
    vertical = abs(uy) > abs(ux)
    anchor = "end" if (uy > 0 if vertical else ux < 0) else "start"
    turn = -90.0 if vertical else 0.0
    mid = ((pin.tip[0] + pin.end[0]) / 2, (pin.tip[1] + pin.end[1]) / 2)
    off = (-0.75, 0.0) if vertical else (0.0, -0.75)
    out = [f'<g class="pin" data-pin="{escape(pin.number, quote=True)}"{net_attr(pin.net)}>']
    if pin.net:
        out.append(svg_line(pin.tip, pin.end, "hit"))
    out.append(svg_line(pin.tip, pin.end, "pinline"))
    out.append(svg_text(pin.number, mid[0] + off[0], mid[1] + off[1], 0.8, "pinnum", "middle", turn))
    out.append(svg_text(pin.name, pin.end[0] + ux * 0.51, pin.end[1] + uy * 0.51, 0.95, "pinname", anchor, turn))
    return "".join(out) + "</g>"


def draw_symbol(sym: Symbol) -> str:
    out = [f'<g class="sym" data-refdes="{escape(sym.ref.value, quote=True)}" data-mpn="{escape(sym.val.value, quote=True)}" '
           f'data-unit="{sym.unit}"><title>{escape(sym.ref.value)} {escape(sym.val.value)}</title>']
    for a, b in sym.rects:
        out.append(f'<rect class="body" x="{num(min(a[0], b[0]))}" y="{num(min(a[1], b[1]))}" '
                   f'width="{num(abs(a[0] - b[0]))}" height="{num(abs(a[1] - b[1]))}"/>')
    for t, cls in ((sym.ref, "ref"), (sym.val, "val")):
        out.append(svg_text(t.value, t.at[0], t.at[1], t.size * (1.0 if cls == "ref" else 0.8), cls, "middle"))
    out.extend(draw_pin(p) for p in sym.pins)
    return "".join(out) + "</g>"


def draw_label(lab: Label) -> str:
    """A passive global label: a box that starts at the wire end and extends along its angle."""
    width, half = (len(lab.net) * 0.9 + 1.4) * lab.size, 1.0 * lab.size
    (x, y), notch = lab.at, 0.6 * lab.size
    # Drawn pointing right, then turned. Text stays upright, so 180 degrees is mirrored instead.
    sign = -1.0 if lab.angle == 180 else 1.0
    turn = {90.0: -90.0, 270.0: 90.0}.get(lab.angle, 0.0)
    corners = [(0.0, 0.0), (notch, -half), (width, -half), (width, half), (notch, half)]
    points = " ".join(f"{num(x + sign * px)},{num(y + py)}" for px, py in corners)
    spin = f' transform="rotate({num(turn)} {num(x)} {num(y)})"' if turn else ""
    return (
        f'<g class="label"{net_attr(lab.net)}{spin}><polygon class="flag" points="{points}"/>'
        + svg_text(lab.net, x + sign * (notch + 0.3), y, lab.size, "nettext", "end" if sign < 0 else "start")
        + "</g>"
    )


def draw_sheet_box(box: SheetBox) -> str:
    (x, y), (w, h) = box.at, box.size
    return (
        f'<g class="sheet" data-sheet="{escape(Path(box.file).stem, quote=True)}"><rect class="sheetbox" x="{num(x)}" y="{num(y)}" '
        f'width="{num(w)}" height="{num(h)}"/>'
        + svg_text(box.name, x + w / 2, y + h / 2 - 1.2, 1.5, "title", "middle")
        + svg_text(box.file, x + w / 2, y + h / 2 + 1.6, 1.1, "note", "middle")
        + "</g>"
    )


def draw_title_block(sch: Schematic, name: str) -> str:
    w, h = sch.size_mm
    x, y, bw, bh = w - FRAME_MM - 130, h - FRAME_MM - 22, 130.0, 22.0
    rows = [svg_text(sch.title, x + 3, y + 4.5, 2.0, "title"),
            svg_text(f"Sheet {name}   Rev {sch.rev}   Paper {sch.paper}", x + 3, y + 10, 1.3, "note")]
    for i, comment in enumerate(sch.comments[:2]):
        rows.append(svg_text(comment, x + 3, y + 14.5 + 4 * i, 1.0, "note"))
    return (
        f'<rect class="frame" x="{num(FRAME_MM)}" y="{num(FRAME_MM)}" width="{num(w - 2 * FRAME_MM)}" '
        f'height="{num(h - 2 * FRAME_MM)}"/><rect class="frame" x="{num(x)}" y="{num(y)}" width="{num(bw)}" '
        f'height="{num(bh)}"/>' + "".join(rows)
    )


def render_svg(path: Path) -> str:
    """Render one schematic page as a standalone SVG in millimetre units."""
    sch = read_schematic(path)
    w, h = sch.size_mm
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" class="sch" viewBox="0 0 {num(w)} {num(h)}" '
        f'width="{num(w)}mm" height="{num(h)}mm" role="img" aria-label="{escape(sch.title, quote=True)}">',
        f"<style>{STYLE}</style>",
        f'<rect class="paper" width="{num(w)}" height="{num(h)}"/>',
        draw_title_block(sch, path.stem),
    ]
    for a, b, net in sch.wires:
        out.append(f"<g{net_attr(net)}>{svg_line(a, b, 'hit')}{svg_line(a, b, 'wire')}</g>")
    out.extend(draw_label(lab) for lab in sch.labels)
    out.extend(draw_symbol(s) for s in sch.symbols)
    d = 0.65
    for x, y in sch.no_connects:
        out.append(f'<path class="nc" d="M{num(x - d)} {num(y - d)}L{num(x + d)} {num(y + d)}'
                   f'M{num(x + d)} {num(y - d)}L{num(x - d)} {num(y + d)}"/>')
    out.extend(draw_sheet_box(s) for s in sch.sheets)
    out.append("</svg>")
    return "".join(out)


def extract_sheet_index(sch_dir: Path) -> dict:
    """Describe every page of a schematic folder.

    `sheets` follows the page order of the root page. `net_map` gives the sheets of each net,
    `net_pins` gives every pin on it, and `part_sheets` gives the sheets that draw each part.
    """
    pages, order = {}, ["root"]
    net_map: dict[str, list[str]] = {}
    net_pins: dict[str, list[dict]] = {}
    part_sheets: dict[str, list[str]] = {}
    for path in sorted(sch_dir.glob("*.kicad_sch")) if sch_dir.is_dir() else []:
        name = path.stem
        page = {"name": name, "file": path.name, "title": name, "part_count": 0, "net_count": 0,
                "pin_count": 0, "no_connect_count": 0, "is_root": False, "error": None}
        pages[name] = page
        try:
            sch = read_schematic(path)
        except (OSError, ValueError) as exc:
            page["error"] = str(exc)
            continue
        if sch.sheets:
            page["is_root"] = True
            order = [name] + [Path(s.file).stem for s in sch.sheets]
        nets = {lab.net for lab in sch.labels}
        page.update(
            title=sch.title, paper=sch.paper, rev=sch.rev, part_count=len({s.ref.value for s in sch.symbols}),
            net_count=len(nets), pin_count=sum(len(s.pins) for s in sch.symbols),
            no_connect_count=len(sch.no_connects),
        )
        for net in nets:
            net_map.setdefault(net, []).append(name)
        for sym in sch.symbols:
            if name not in (on := part_sheets.setdefault(sym.ref.value, [])):
                on.append(name)
            for pin in sym.pins:
                if pin.net:
                    net_pins.setdefault(pin.net, []).append(
                        {"sheet": name, "refdes": sym.ref.value, "pin": pin.number, "name": pin.name})
    rank = {name: i for i, name in enumerate(order)}
    return {
        "sheets": sorted(pages.values(), key=lambda p: (rank.get(p["name"], len(rank)), p["name"])),
        "net_map": dict(sorted(net_map.items())),
        "net_pins": dict(sorted(net_pins.items())),
        "part_sheets": part_sheets,
    }
