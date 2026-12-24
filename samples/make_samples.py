#!/usr/bin/env python3
"""Writes the sample files in this folder. Everything in them was made for this
project: a sensor board that is routed here, its schematic, a footprint and a
symbol library. They are not taken from KiCad or its libraries.

usage: make_samples.py [output directory]
"""
import heapq
import math
import sys
import uuid
from pathlib import Path

out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent
out.mkdir(parents=True, exist_ok=True)
count = 0


def uid():
    global count
    count += 1
    return f'(uuid "{uuid.uuid5(uuid.NAMESPACE_URL, f"circuit-quick-look/{count}")}")'


def n(v):
    return f"{v:.4f}".rstrip("0").rstrip(".") if abs(v) > 1e-9 else "0"


def turn(p, angle):
    """Counterclockwise on the screen, y pointing down."""
    s, c = math.sin(math.radians(angle)), math.cos(math.radians(angle))
    return p[0] * c + p[1] * s, -p[0] * s + p[1] * c


# ---------------------------------------------------------------- Footprints

class Pad:
    def __init__(self, number, x, y, w, h, shape="roundrect", drill=None, extra="", kind=None, angle=0):
        self.number, self.x, self.y, self.w, self.h = number, x, y, w, h
        self.shape, self.drill, self.extra, self.angle = shape, drill, extra, angle
        self.kind = kind or ("thru_hole" if drill else "smd")
        self.net = 0


def line(a, b, layer, width=0.12):
    return ("line", a, b, layer, width)


def outline(x, y, layer, width):
    c = [(-x, -y), (x, -y), (x, y), (-x, y)]
    return [line(c[i], c[(i + 1) % 4], layer, width) for i in range(4)]


def chip(name, pitch=1.65, w=0.8, h=0.95, body=(0.8, 0.4)):
    x, y = body
    return dict(name=name, text=(0, -1.5), pads=[Pad("1", -pitch / 2, 0, w, h), Pad("2", pitch / 2, 0, w, h)],
                shapes=[line((-0.25, -y - 0.12), (0.25, -y - 0.12), "SilkS"), line((-0.25, y + 0.12), (0.25, y + 0.12), "SilkS")]
                + outline(x, y, "Fab", 0.1) + outline(pitch / 2 + w / 2 + 0.25, h / 2 + 0.25, "CrtYd", 0.05))


def soic(pins, name):
    side = pins // 2
    pads = [Pad(str(i + 1), -2.7, (i - (side - 1) / 2) * 1.27, 1.6, 0.6) for i in range(side)]
    pads += [Pad(str(side + i + 1), 2.7, ((side - 1) / 2 - i) * 1.27, 1.6, 0.6) for i in range(side)]
    y = side * 1.27 / 2 + 0.1
    return dict(name=name, text=(0, -y - 1.1), pads=pads,
                shapes=[line((-1.6, -y), (1.6, -y), "SilkS"), line((-1.6, y), (1.6, y), "SilkS"), ("circle", (-3.3, -y + 0.05), 0.15, "SilkS", 0.1, True),
                        ("arc", (-0.6, -y), (0, -y + 0.6), (0.6, -y), "SilkS", 0.12)]
                + outline(1.95, y, "Fab", 0.1) + outline(3.75, y + 0.25, "CrtYd", 0.05))


def quad(name="QFP-32_7x7mm"):
    pads = []
    for k in range(4):
        for i in range(8):
            x, y = turn((-4.2, (i - 3.5) * 0.8), k * 90)
            pads.append(Pad(str(k * 8 + i + 1), x, y, 1.5, 0.5, angle=k * 90))
    pads.append(Pad("33", 0, 0, 3.4, 3.4, "rect"))
    c = 3.6
    corner = []
    for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        corner += [line((sx * c, sy * c), (sx * (c - 0.4), sy * c), "SilkS"), line((sx * c, sy * c), (sx * c, sy * (c - 0.4)), "SilkS")]
    return dict(name=name, text=(0, -5.9), pads=pads,
                shapes=corner + [("circle", (-4.6, -3.7), 0.2, "SilkS", 0.1, True)] + outline(3.5, 3.5, "Fab", 0.1) + outline(5.2, 5.2, "CrtYd", 0.05))


def header(pins, name):
    pads = [Pad(str(i + 1), 0, i * 2.54, 1.7, 1.7, "rect" if i == 0 else "circle", 1.0) for i in range(pins)]
    b, t = (pins - 1) * 2.54 + 1.33, -1.33
    box = [(-1.33, t), (1.33, t), (1.33, b), (-1.33, b)]
    return dict(name=name, text=(0, -2.4), pads=pads, shapes=[line(box[i], box[(i + 1) % 4], "SilkS") for i in range(4)] + [line((-1.33, 1.27), (1.33, 1.27), "SilkS")])


def usb():
    pads = [Pad(str(i + 1), 2.6, (i - 2) * 0.65, 1.35, 0.4, "rect") for i in range(5)]
    pads += [Pad("6", 0, s * 3.6, 1.9, 1.1, "oval", (1.3, 0.55)) for s in (-1, 1)]
    pads += [Pad("6", -2.2, s * 3.6, 2.1, 1.1, "oval", (1.5, 0.55)) for s in (-1, 1)]
    return dict(name="USB_Micro", text=(-0.6, -5.2), pads=pads,
                shapes=[line((-3.6, -4), (1.5, -4), "Fab", 0.1), line((1.5, -4), (1.5, 4), "Fab", 0.1), line((1.5, 4), (-3.6, 4), "Fab", 0.1),
                        line((1.2, -3.1), (1.2, -2.0), "SilkS"), line((1.2, 3.1), (1.2, 2.0), "SilkS")])


def led():
    f = chip("LED_0805", 1.9, 1.0, 1.3, (1.0, 0.62))
    f["shapes"] += [line((-1.75, -0.95), (-1.75, 0.95), "SilkS")]
    f["pads"][0].extra = "(chamfer_ratio 0.3) (chamfer top_left bottom_left)"
    return f


def sensor():
    pads = []
    for i in range(4):
        pads.append(Pad(str(i + 1), -1.6, (i - 1.5) * 0.95, 0.8, 0.5, "trapezoid", extra="(rect_delta 0.2 0)"))
        pads.append(Pad(str(8 - i), 1.6, (i - 1.5) * 0.95, 0.8, 0.5, "trapezoid", extra="(rect_delta -0.2 0)"))
    pads.sort(key=lambda p: int(p.number))
    return dict(name="Sensor_4x4mm", text=(0, -3.1), pads=pads,
                shapes=outline(2.3, 2.3, "SilkS", 0.12) + [("circle", (0, 0), 0.7, "SilkS", 0.12, False), ("circle", (-2.75, -1.9), 0.15, "SilkS", 0.1, True)])


def hole():
    return dict(name="MountingHole_3.2mm", text=(0, -3.9), hide=True, pads=[Pad("1", 0, 0, 6, 6, "circle", 3.2)], shapes=[])


def touch():
    drop = [(0, -3.2), (1.3, -1.1), (2.0, 0.6), (1.6, 2.0), (0, 2.7), (-1.6, 2.0), (-2.0, 0.6), (-1.3, -1.1)]
    points = " ".join(f"(xy {n(x)} {n(y)})" for x, y in drop)
    pad = Pad("1", 0, 0, 1.2, 1.2, "custom", extra="(options (clearance outline) (anchor circle))\n\t\t\t(primitives (gr_poly (pts " + points + ") (width 0.2) (fill yes)))")
    pad.reach = 2.6
    return dict(name="Touch_Drop", text=(0, -4.2), pads=[pad], shapes=[])


def write_footprint(f, ref, value, at=None, angle=0, back=False, nets=None, indent="\t"):
    """at None: a footprint file."""
    side, flip = ("B", -1) if back else ("F", 1)
    mirror = " (justify mirror)" if back else ""
    o = [f'(footprint "{f["name"]}"']
    if at is None:
        o += ["\t(version 20240108)", '\t(generator "circuit-quick-look")']
    o.append(f'\t(layer "{side}.Cu")')
    if at:
        o += ["\t" + uid(), f"\t(at {n(at[0])} {n(at[1])} {n(angle)})"]
    else:
        o += [f'\t(descr "{f.get("descr", "")}")']
    tx, ty = f["text"]
    hide = " (hide yes)" if f.get("hide") else ""
    o.append(f'\t(property "Reference" "{ref}" (at {n(tx)} {n(ty * flip)} {n(angle)}) (layer "{side}.SilkS"){hide} {uid()} (effects (font (size 1 1) (thickness 0.15)){mirror}))')
    o.append(f'\t(property "Value" "{value}" (at {n(tx)} {n(-ty * flip)} {n(angle)}) (layer "{side}.Fab"){hide} {uid()} (effects (font (size 1 1) (thickness 0.15)){mirror}))')
    o.append(f'\t(attr {"through_hole" if any(p.drill for p in f["pads"]) else "smd"})')
    for s in f["shapes"]:
        def p(q):
            return f"{n(q[0])} {n(q[1] * flip)}"
        if s[0] == "line":
            o.append(f'\t(fp_line (start {p(s[1])}) (end {p(s[2])}) (stroke (width {s[4]}) (type solid)) (layer "{side}.{s[3]}") {uid()})')
        elif s[0] == "arc":
            o.append(f'\t(fp_arc (start {p(s[1])}) (mid {p(s[2])}) (end {p(s[3])}) (stroke (width {s[5]}) (type solid)) (layer "{side}.{s[4]}") {uid()})')
        else:
            c, r = s[1], s[2]
            o.append(f'\t(fp_circle (center {p(c)}) (end {p((c[0] + r, c[1]))}) (stroke (width {s[4]}) (type solid)) (fill {"solid" if s[5] else "none"}) (layer "{side}.{s[3]}") {uid()})')
    for pad in f["pads"]:
        layers = '"*.Cu" "*.Mask"' if pad.drill else f'"{side}.Cu" "{side}.Paste" "{side}.Mask"'
        drill = ""
        if pad.drill:
            drill = f" (drill oval {pad.drill[0]} {pad.drill[1]})" if isinstance(pad.drill, tuple) else f" (drill {pad.drill})"
        extra = ("(roundrect_rratio 0.25) " if pad.shape == "roundrect" else "") + pad.extra
        net = f' (net {pad.net} "{nets[pad.net]}")' if nets and pad.net else ""
        own = angle + pad.angle * flip
        o.append(f'\t(pad "{pad.number}" {pad.kind} {pad.shape} (at {n(pad.x)} {n(pad.y * flip)} {n(own % 360)}) (size {n(pad.w)} {n(pad.h)}){drill} (layers {layers}) {extra}{net} {uid()})')
    o.append(")")
    return "\n".join((indent if at else "") + l for l in o)


# ---------------------------------------------------------------- Board

W, H, X0, Y0 = 62.0, 40.0, 100.0, 70.0
GRID = 0.25
CLEAR = 0.2


class Board:
    def __init__(self):
        self.nets = [""]
        self.parts = []
        self.items = []  # copper: (layers, net, kind, data)
        self.tracks, self.vias = [], []

    def net(self, name):
        if name not in self.nets:
            self.nets.append(name)
        return self.nets.index(name)

    def place(self, f, ref, value, x, y, angle=0, back=False, nets=()):
        at = (X0 + x, Y0 + y)
        for pad, name in zip(f["pads"], list(nets) + [""] * len(f["pads"])):
            pad.net = self.net(name) if name else 0
        for pad in f["pads"]:
            flip = -1 if back else 1
            dx, dy = turn((pad.x, pad.y * flip), angle)
            pad.at = (at[0] + dx, at[1] + dy)
            layers = (0, 1) if pad.drill else ((1,) if back else (0,))
            r = getattr(pad, "reach", None)
            if r or pad.shape == "circle":
                self.items.append((layers, pad.net, "disc", (pad.at, r or pad.w / 2, 0, angle)))
            else:
                self.items.append((layers, pad.net, "box", (pad.at, pad.w / 2, pad.h / 2, angle + pad.angle * flip)))
        self.parts.append((f, ref, value, at, angle, back))

    def distance(self, item, p):
        kind, d = item[2], item[3]
        if kind == "disc":
            return math.dist(p, d[0]) - d[1]
        if kind == "box":
            x, y = turn((p[0] - d[0][0], p[1] - d[0][1]), -d[3])
            dx, dy = abs(x) - d[1], abs(y) - d[2]
            return math.hypot(max(dx, 0), max(dy, 0)) + min(max(dx, dy), 0)
        (ax, ay), (bx, by), r = d
        vx, vy = bx - ax, by - ay
        l = vx * vx + vy * vy
        t = 0 if l == 0 else max(0, min(1, ((p[0] - ax) * vx + (p[1] - ay) * vy) / l))
        return math.hypot(p[0] - ax - t * vx, p[1] - ay - t * vy) - r

    def blocked(self, net, width):
        """For both layers, the grid points where a track of this net can't be, and those where no via can."""
        nx, ny = int(W / GRID) + 1, int(H / GRID) + 1
        track, via = [set(), set()], set()
        for item in self.items:
            if item[1] == net and net:
                continue
            d = item[3]
            centers = [d[0], d[1]] if item[2] == "line" else [d[0]]
            size = {"disc": lambda: d[1], "box": lambda: math.hypot(d[1], d[2]), "line": lambda: d[2]}[item[2]]() + 1.2
            x0, x1 = min(c[0] for c in centers) - size - X0, max(c[0] for c in centers) + size - X0
            y0, y1 = min(c[1] for c in centers) - size - Y0, max(c[1] for c in centers) + size - Y0
            for i in range(max(0, int(x0 / GRID)), min(nx, int(x1 / GRID) + 2)):
                for j in range(max(0, int(y0 / GRID)), min(ny, int(y1 / GRID) + 2)):
                    a = self.distance(item, (X0 + i * GRID, Y0 + j * GRID))
                    if a < width / 2 + CLEAR:
                        for l in item[0]:
                            track[l].add((i, j))
                    if a < 0.35 + CLEAR:
                        via.add((i, j))
        return track, via, nx, ny

    def route(self, name, width=0.25):
        net = self.net(name)
        pads = [(i, p) for i, part in enumerate(self.parts) for p in part[0]["pads"] if p.net == net]
        track, via, nx, ny = self.blocked(net, width)
        edge = int(0.7 / GRID)

        def nodes(part, pad):
            i, j = round((pad.at[0] - X0) / GRID), round((pad.at[1] - Y0) / GRID)
            back = self.parts[part][5]
            return [(l, i, j) for l in ((0, 1) if pad.drill else ((1,) if back else (0,)))]
        tree = set(nodes(*pads[0]))
        for part, pad in pads[1:]:
            goal = set(nodes(part, pad))
            if goal & tree:
                continue
            gx, gy = next(iter(goal))[1:]
            queue = [(0, 0, s, None, None) for s in tree]
            heapq.heapify(queue)
            seen = {}
            end = None
            while queue:
                _, cost, node, before, way = heapq.heappop(queue)
                if node in seen:
                    continue
                seen[node] = before
                if node in goal:
                    end = node
                    break
                l, i, j = node
                for dx, dy in ((1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)):
                    q = (l, i + dx, j + dy)
                    if not (edge <= q[1] < nx - edge and edge <= q[2] < ny - edge) or q in seen or (q[1:] in track[l] and q not in goal):
                        continue
                    bend = 0 if way in (None, (dx, dy)) else 0.6
                    c = cost + math.hypot(dx, dy) + bend
                    h = max(abs(q[1] - gx), abs(q[2] - gy))
                    heapq.heappush(queue, (c + h, c, q, node, (dx, dy)))
                q = (1 - l, i, j)
                if q not in seen and (i, j) not in via and (i, j) not in track[1 - l]:
                    heapq.heappush(queue, (cost + 12 + max(abs(i - gx), abs(j - gy)), cost + 12, q, node, None))
            if end is None:
                print("not routed:", name, pad.number, file=sys.stderr)
                continue
            path = [end]
            while seen[path[-1]] is not None:
                path.append(seen[path[-1]])
            tree.update(path)
            self.commit(path, net, width, pads)

    def commit(self, path, net, width, pads):
        def xy(q):
            return round(X0 + q[1] * GRID, 4), round(Y0 + q[2] * GRID, 4)
        # The ends go to the middle of the pads.
        for q in (path[0], path[-1]):
            for _, pad in pads:
                if 1e-6 < math.dist(xy(q), pad.at) < GRID:
                    self.add_track(q[0], xy(q), tuple(round(v, 4) for v in pad.at), width, net)
        start = path[0]
        for k in range(1, len(path)):
            a, b = path[k - 1], path[k]
            after = path[k + 1] if k + 1 < len(path) else None
            if a[0] != b[0]:
                self.vias.append((xy(b), net))
                self.items.append(((0, 1), net, "disc", (xy(b), 0.35)))
                start = b
                continue
            if after is None or after[0] != b[0] or (after[1] - b[1], after[2] - b[2]) != (b[1] - a[1], b[2] - a[2]):
                self.add_track(b[0], xy(start), xy(b), width, net)
                start = b

    def add_track(self, layer, a, b, width, net):
        self.tracks.append((layer, a, b, width, net))
        self.items.append(((layer,), net, "line", (a, b, width / 2)))

    def pour(self, layer, net):
        """The copper that is left around everything else, as closed lines with slits to their holes."""
        step = 0.2
        x0, y0, nx, ny = X0 + 0.5, Y0 + 0.5, int((W - 1) / step) + 1, int((H - 1) / step) + 1
        field = [[1.0] * nx for _ in range(ny)]
        for j in range(ny):
            for i in range(nx):
                p = (x0 + i * step, y0 + j * step)
                # Inside the round corners, and away from the edge.
                dx, dy = abs(p[0] - X0 - W / 2) - W / 2 + 4, abs(p[1] - Y0 - H / 2) - H / 2 + 4
                field[j][i] = 3.45 - math.hypot(max(dx, 0), max(dy, 0)) - min(max(dx, dy), 0) if max(dx, dy) > -2 else 2.0
        for item in self.items:
            if layer not in item[0]:
                continue
            d = item[3]
            own = item[1] == net
            if own and (item[2] == "line" or len(d) < 4):
                continue
            centers = [d[0], d[1]] if item[2] == "line" else [d[0]]
            size = {"disc": lambda: d[1], "box": lambda: math.hypot(d[1], d[2]), "line": lambda: d[2]}[item[2]]() + 1.0
            for j in range(max(0, int((min(c[1] for c in centers) - size - y0) / step)), min(ny, int((max(c[1] for c in centers) + size - y0) / step) + 2)):
                for i in range(max(0, int((min(c[0] for c in centers) - size - x0) / step)), min(nx, int((max(c[0] for c in centers) + size - x0) / step) + 2)):
                    p = (x0 + i * step, y0 + j * step)
                    v = self.distance(item, p) - 0.3
                    if own:
                        # Thermal relief: a gap with four bridges.
                        x, y = turn((p[0] - d[0][0], p[1] - d[0][1]), -d[3])
                        v = max(v, 0.3 - min(abs(x), abs(y)), -(v + 0.3) - 0.02)
                    field[j][i] = min(field[j][i], v)
        for row in field:
            row[0], row[-1] = min(row[0], -0.01), min(row[-1], -0.01)
        field[0] = [min(v, -0.01) for v in field[0]]
        field[-1] = [min(v, -0.01) for v in field[-1]]
        # Marching squares.
        links = {}

        def cut(a, b):
            va, vb = field[a[1]][a[0]], field[b[1]][b[0]]
            t = va / (va - vb)
            return round(x0 + (a[0] + (b[0] - a[0]) * t) * step, 4), round(y0 + (a[1] + (b[1] - a[1]) * t) * step, 4)
        for j in range(ny - 1):
            for i in range(nx - 1):
                c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
                inside = [field[q[1]][q[0]] > 0 for q in c]
                if all(inside) or not any(inside):
                    continue
                ins, outs = [], []
                for k in range(4):
                    if inside[k] != inside[(k + 1) % 4]:
                        a, b = c[k], c[(k + 1) % 4]
                        (outs if inside[k] else ins).append(cut(*sorted((a, b))))
                for a, b in zip(outs, ins if len(ins) == 1 else ins[1:] + ins[:1] if inside[0] else ins):
                    if a != b:
                        links[a] = b
        loops = []
        while links:
            start, p = links.popitem()
            loop = [start]
            while p != start and p in links:
                loop.append(p)
                p = links.pop(p)
            if p == start and len(loop) > 2:
                loops.append(simplify(loop, 0.012))

        def area(l):
            return sum(l[i - 1][0] * l[i][1] - l[i][0] * l[i - 1][1] for i in range(len(l))) / 2
        outer = [l for l in loops if area(l) * area(max(loops, key=lambda l: abs(area(l)))) > 0]
        holes = [l for l in loops if l not in outer and abs(area(l)) > 0.05]
        outer = [l for l in outer if abs(area(l)) > 2]
        # Join each hole with what lies to its left.
        for h in sorted(holes, key=lambda h: min(p[0] for p in h)):
            k = min(range(len(h)), key=lambda i: h[i][0])
            x, y = h[k]
            best = None
            for l in outer:
                for i in range(len(l)):
                    a, b = l[i - 1], l[i]
                    if (a[1] <= y) != (b[1] <= y):
                        t = a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
                        if t < x and (best is None or t > best[0]):
                            best = (t, l, i)
            if best:
                t, l, i = best
                q = (round(t, 4), y)
                l[i:i] = [q] + h[k:] + h[:k + 1] + [q]
        return outer


def simplify(loop, tolerance):
    def reduce(p):
        if len(p) < 3:
            return p
        (ax, ay), (bx, by) = p[0], p[-1]
        l = math.hypot(bx - ax, by - ay) or 1
        far, k = max((abs((bx - ax) * (ay - q[1]) - (ax - q[0]) * (by - ay)) / l, i) for i, q in enumerate(p[1:-1], 1))
        return [p[0], p[-1]] if far < tolerance else reduce(p[:k + 1])[:-1] + reduce(p[k:])
    m = len(loop) // 2
    return reduce(loop[:m + 1])[:-1] + reduce(loop[m:] + loop[:1])[:-1]


def make_board():
    b = Board()
    g, v5, v3 = "GND", "+5V", "+3V3"
    mcu = {1: "SCL", 2: "SDA", 4: v3, 5: g, 7: "XIN", 8: "XOUT", 10: "LED1", 11: "LED2", 12: "LED3", 14: "MOSI", 15: "MISO", 16: "SCK", 17: "CS",
           18: v3, 19: "TOUCH", 21: g, 24: "TX", 25: "RX", 28: "D-", 29: "D+", 31: "RESET", 33: g}
    b.place(quad(), "U1", "MCU", 31, 20.5, 45, nets=[mcu.get(i, "") for i in range(1, 34)])
    b.place(usb(), "J1", "USB", 3.8, 20, 0, nets=[v5, "D-", "D+", "", g, g, g, g, g])
    b.place(soic(8, "SOIC-8"), "U2", "LDO", 14.5, 9.5, 90, nets=[v3, g, g, "", v5, g, g, v5])
    b.place(sensor(), "U3", "SENSOR", 50, 29, 0, nets=[v3, g, "SCL", "SDA", g, "", v3, g])
    b.place(header(6, "Header_1x06"), "J2", "PROG", 55.5, 7.6, 0, nets=[v3, "TX", "RX", "RESET", "SCK", g])
    b.place(soic(8, "SOIC-8"), "U4", "FLASH", 34.5, 31.5, 30, True, nets=["CS", "MISO", v3, g, "MOSI", "SCK", v3, v3])
    b.place(touch(), "TP1", "TOUCH", 45, 10, 0, nets=["TOUCH"])
    parts = [("C1", "1u", 8.5, 4.9, 0, v5, g), ("C2", "10u", 21.5, 6, 90, v3, g), ("C3", "100n", 40.3, 18.0, 90, v3, g), ("C4", "22p", 20.2, 27.4, 0, g, "XIN"),
             ("C5", "22p", 25.0, 31.6, 45, g, "XOUT"), ("R1", "10k", 48.6, 17.2, 0, "RESET", v3), ("R2", "4k7", 40.9, 25.4, 90, "SCL", v3), ("R3", "4k7", 45.4, 25.4, 90, "SDA", v3)]
    for ref, value, x, y, a, p, q in parts:
        b.place(chip("C_0603" if ref[0] == "C" else "R_0603"), ref, value, x, y, a, nets=[p, q])
    for i in range(3):
        b.place(led(), f"D{i + 1}", "LED", 13 + 5.5 * i, 37.2 - 0.3, 180, nets=[g, f"A{i + 1}"])
        b.place(chip("R_0603"), f"R{i + 4}", "330", 10.5 + 4.2 * i, 31.6, 270, i == 1, nets=[f"A{i + 1}", f"LED{i + 1}"])
    for i, (x, y) in enumerate(((3.6, 3.6), (W - 3.6, 3.6), (W - 3.6, H - 3.6), (3.6, H - 3.6))):
        b.place(hole(), f"H{i + 1}", "M3", x, y, nets=[g])
    for name in ("D-", "D+", "XIN", "XOUT", "SCL", "SDA", "A1", "A2", "A3", "LED1", "LED2", "LED3", "CS", "MISO", "MOSI", "SCK", "TX", "RX", "RESET", "TOUCH"):
        b.route(name, 0.2)
    b.route(v5, 0.4)
    b.route(v3, 0.3)
    b.route(g, 0.3)

    o = ['(kicad_pcb', '\t(version 20240108)', '\t(generator "circuit-quick-look")', '\t(general (thickness 1.6))', '\t(paper "A4")',
         '\t(title_block (title "Sensor node") (rev "B"))', '\t(layers']
    names = [(0, "F.Cu", "signal"), (31, "B.Cu", "signal"), (34, "B.Paste", "user"), (35, "F.Paste", "user"), (36, "B.SilkS", 'user "B.Silkscreen"'),
             (37, "F.SilkS", 'user "F.Silkscreen"'), (38, "B.Mask", "user"), (39, "F.Mask", "user"), (40, "Dwgs.User", 'user "User.Drawings"'),
             (44, "Edge.Cuts", "user"), (46, "B.CrtYd", 'user "B.Courtyard"'), (47, "F.CrtYd", 'user "F.Courtyard"'), (48, "B.Fab", "user"), (49, "F.Fab", "user")]
    o += [f'\t\t({i} "{name}" {kind})' for i, name, kind in names] + ["\t)", "\t(setup (pad_to_mask_clearance 0))"]
    o += [f'\t(net {i} "{name}")' for i, name in enumerate(b.nets)]
    for f, ref, value, at, angle, back in b.parts:
        o.append(write_footprint(f, ref, value, at, angle, back, b.nets))
    r, k = 4.0, 4.0 * (1 - math.sqrt(0.5))
    x1, y1, x2, y2 = X0, Y0, X0 + W, Y0 + H
    edge = '(stroke (width 0.1) (type default)) (layer "Edge.Cuts")'
    for a, e in (((x1 + r, y1), (x2 - r, y1)), ((x2, y1 + r), (x2, y2 - r)), ((x2 - r, y2), (x1 + r, y2)), ((x1, y2 - r), (x1, y1 + r))):
        o.append(f"\t(gr_line (start {n(a[0])} {n(a[1])}) (end {n(e[0])} {n(e[1])}) {edge} {uid()})")
    for a, m, e in (((x1, y1 + r), (x1 + k, y1 + k), (x1 + r, y1)), ((x2 - r, y1), (x2 - k, y1 + k), (x2, y1 + r)),
                    ((x2, y2 - r), (x2 - k, y2 - k), (x2 - r, y2)), ((x1 + r, y2), (x1 + k, y2 - k), (x1, y2 - r))):
        o.append(f"\t(gr_arc (start {n(a[0])} {n(a[1])}) (mid {n(m[0])} {n(m[1])}) (end {n(e[0])} {n(e[1])}) {edge} {uid()})")
    o.append(f'\t(gr_text "SENSOR NODE" (at {n(X0 + 43.5)} {n(Y0 + 37.3)}) (layer "F.SilkS") {uid()} (effects (font (size 1.6 1.6) (thickness 0.25) (bold yes))))')
    o.append(f'\t(gr_text "rev B\\n2026" (at {n(X0 + 12)} {n(Y0 + 20)}) (layer "B.SilkS") {uid()} (effects (font (size 1.5 1.5) (thickness 0.2)) (justify mirror)))')
    o.append(f'\t(dimension (type aligned) (layer "Dwgs.User") {uid()} (pts (xy {n(x1)} {n(y2)}) (xy {n(x2)} {n(y2)})) (height 5)'
             f' (gr_text "{n(W)} mm" (at {n(X0 + W / 2)} {n(y2 + 3.6)}) (layer "Dwgs.User") {uid()} (effects (font (size 1.5 1.5) (thickness 0.2))))'
             ' (format (prefix "") (suffix "") (units 3) (units_format 1) (precision 4)) (style (thickness 0.15) (arrow_length 1.27) (text_position_mode 0) (extension_height 0.58) (extension_offset 0.5)))')
    layer = ("F.Cu", "B.Cu")
    for l, a, e, w, net in b.tracks:
        o.append(f'\t(segment (start {n(a[0])} {n(a[1])}) (end {n(e[0])} {n(e[1])}) (width {w}) (layer "{layer[l]}") (net {net}) {uid()})')
    for p, net in b.vias:
        o.append(f'\t(via (at {n(p[0])} {n(p[1])}) (size 0.7) (drill 0.35) (layers "F.Cu" "B.Cu") (net {net}) {uid()})')
    for l in (0, 1):
        gnd = b.net(g)
        o.append(f'\t(zone (net {gnd}) (net_name "GND") (layer "{layer[l]}") {uid()} (hatch edge 0.5) (connect_pads (clearance 0.3)) (min_thickness 0.25) (filled_areas_thickness no)')
        o.append("\t\t(fill yes (thermal_gap 0.3) (thermal_bridge_width 0.6))")
        o.append(f"\t\t(polygon (pts (xy {n(x1)} {n(y1)}) (xy {n(x2)} {n(y1)}) (xy {n(x2)} {n(y2)}) (xy {n(x1)} {n(y2)})))")
        for loop in b.pour(l, gnd):
            o.append(f'\t\t(filled_polygon (layer "{layer[l]}") (pts ' + " ".join(f"(xy {n(x)} {n(y)})" for x, y in loop) + "))")
        o.append("\t)")
    o.append(")")
    (out / "sensor-node.kicad_pcb").write_text("\n".join(o) + "\n")


# ---------------------------------------------------------------- Symbols and schematic

FONT = "(effects (font (size 1.27 1.27)))"


def stroke(w=0, kind="default"):
    return f"(stroke (width {w}) (type {kind}))"


def pin(kind, x, y, angle, length, name, number, shape="line", hide=False):
    return (f'(pin {kind} {shape} (at {n(x)} {n(y)} {angle}) (length {length}){" (hide yes)" if hide else ""} '
            f'(name "{name}" {FONT}) (number "{number}" {FONT}))')


def symbol(name, ref, value, units, ref_at, value_at, names="", numbers="", description="", prefix=""):
    o = [f'(symbol "{prefix}{name}" {numbers} {names} (exclude_from_sim no) (in_bom yes) (on_board yes)']
    for key, v, at, hide in (("Reference", ref, ref_at, False), ("Value", value, value_at, False), ("Footprint", "", (0, 0), True), ("Datasheet", "~", (0, 0), True),
                             ("Description", description, (0, 0), True)):
        o.append(f'\t(property "{key}" "{v}" (at {n(at[0])} {n(at[1])} 0) (effects (font (size 1.27 1.27)){" (hide yes)" if hide else ""}))')
    for unit, items in units.items():
        o += [f'\t(symbol "{name}_{unit}_1"'] + ["\t\t" + i for i in items] + ["\t)"]
    return "\n".join(o + [")"])


HIDE = "(pin_numbers hide)"


def rect(x, y, x2, y2, fill="background"):
    return f"(rectangle (start {n(x)} {n(y)}) (end {n(x2)} {n(y2)}) {stroke(0.254)} (fill (type {fill})))"


def poly(points, fill="none", w=0.254):
    return "(polyline (pts " + " ".join(f"(xy {n(x)} {n(y)})" for x, y in points) + f") {stroke(w)} (fill (type {fill})))"


def make_symbols(prefix=""):
    s = {}
    P = "passive"
    s["R"] = symbol("R", "R", "R", {0: [rect(-1.016, 2.54, 1.016, -2.54, "none")], 1: [pin(P, 0, 3.81, 270, 1.27, "~", 1), pin(P, 0, -3.81, 90, 1.27, "~", 2)]},
                    (2.8, 0), (-2.8, 0), "(pin_names (offset 0))", HIDE, "Resistor", prefix)
    s["C"] = symbol("C", "C", "C", {0: [poly([(-2.032, 0.762), (2.032, 0.762)], w=0.508), poly([(-2.032, -0.762), (2.032, -0.762)], w=0.508)],
                                    1: [pin(P, 0, 3.81, 270, 2.8, "~", 1), pin(P, 0, -3.81, 90, 2.8, "~", 2)]},
                    (3.2, 1.6), (3.2, -1.6), "(pin_names (offset 0.254))", HIDE, "Capacitor", prefix)
    s["LED"] = symbol("LED", "D", "LED", {0: [poly([(-1.27, -1.27), (-1.27, 1.27)]), poly([(1.27, 1.27), (1.27, -1.27), (-1.27, 0), (1.27, 1.27)], "outline"),
                                              poly([(-0.5, 1.8), (-1.6, 2.9), (-1.1, 2.9)], w=0.15), poly([(-1.6, 2.9), (-1.6, 2.4)], w=0.15)],
                                          1: [pin(P, -3.81, 0, 0, 2.54, "K", 1), pin(P, 3.81, 0, 180, 2.54, "A", 2)]},
                      (0, 4.4), (0, -2.8), "(pin_names (offset 1.016) hide)", HIDE, "Light emitting diode", prefix)
    s["GND"] = symbol("GND", "#PWR", "GND", {0: [poly([(0, 0), (0, -1.27), (1.27, -1.27), (0, -2.54), (-1.27, -1.27), (0, -1.27)], w=0)],
                                             1: [pin("power_in", 0, 0, 270, 0, "GND", 1, hide=True)]}, (0, -6.35), (0, -3.81), "(pin_names (offset 0))", "(power)", "Ground", prefix)
    s["+3V3"] = symbol("+3V3", "#PWR", "+3V3", {0: [poly([(-0.762, 1.27), (0, 2.54), (0.762, 1.27)], w=0), poly([(0, 0), (0, 2.54)], w=0)],
                                                1: [pin("power_in", 0, 0, 90, 0, "+3V3", 1, hide=True)]}, (0, -3.81), (0, 3.81), "(pin_names (offset 0))", "(power)", "Supply", prefix)

    def amp(a, b, c):
        return [poly([(-5.08, 5.08), (5.08, 0), (-5.08, -5.08), (-5.08, 5.08)], "background"), pin("input", -7.62, 2.54, 0, 2.54, "+", a),
                pin("input", -7.62, -2.54, 0, 2.54, "-", b), pin("output", 7.62, 0, 180, 2.54, "~", c)]
    s["OPAMP2"] = symbol("OPAMP2", "U", "OPAMP2", {1: amp(3, 2, 1), 2: amp(5, 6, 7), 3: [pin("power_in", -2.54, 7.62, 270, 3.81, "V+", 8), pin("power_in", -2.54, -7.62, 90, 3.81, "V-", 4)]},
                         (0, 5.08), (0, -5.08), "(pin_names (offset 0.127))", "", "Two operational amplifiers and their supply", prefix)
    left = [("~{RESET}", 1, "inverted"), ("SDA", 2, "line"), ("SCL", 3, "clock"), ("AIN0", 4, "line"), ("AIN1", 5, "line")]
    right = [("LED", 9, "line"), ("INT", 8, "line"), ("TX", 7, "line"), ("RX", 6, "line")]
    s["MCU"] = symbol("MCU", "U", "MCU", {0: [rect(-10.16, 10.16, 10.16, -10.16)],
                                          1: [pin("bidirectional", -12.7, 5.08 - 2.54 * i, 0, 2.54, a, b, c) for i, (a, b, c) in enumerate(left)]
                                          + [pin("bidirectional", 12.7, 5.08 - 2.54 * i, 180, 2.54, a, b, c) for i, (a, b, c) in enumerate(right)]
                                          + [pin("power_in", 0, 12.7, 270, 2.54, "VDD", 10), pin("power_in", 0, -12.7, 90, 2.54, "GND", 11)]},
                      (-8.2, 11.43), (8.0, -11.43), "", "", "Microcontroller with ten signals", prefix)
    return s


def make_library():
    symbols = make_symbols()
    text = "\n".join("\t" + l for s in symbols.values() for l in s.split("\n"))
    derived = '\t(symbol "R_US" (extends "R")\n\t\t(property "Reference" "R" (at 2.8 0 0) ' + FONT + ')\n\t\t(property "Value" "R_US" (at -2.8 0 90) ' + FONT + ')\n\t\t(property "Description" "Derived from R" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))\n\t)'
    (out / "symbols.kicad_sym").write_text('(kicad_symbol_lib\n\t(version 20231120)\n\t(generator "circuit-quick-look")\n' + text + "\n" + derived + "\n)\n")


def make_schematic():
    o = ["(kicad_sch", "\t(version 20231120)", '\t(generator "circuit-quick-look")', "\t" + uid(), '\t(paper "User" 240 170)',
         '\t(title_block (title "Sensor node") (date "2026-12-23") (rev "B") (company "Sample for Circuit Quick Look") (comment 1 "Drawn for this project"))', "\t(lib_symbols"]
    o += ["\t\t" + l for s in make_symbols("Sample:").values() for l in s.split("\n")] + ["\t)"]

    def place(lib, ref, value, x, y, angle=0, mirror="", unit=1, ref_at=(0, 0), value_at=(0, 0), justify="", turned=0):
        hide = " (hide yes)" if ref.startswith("#") else ""
        j = f" (justify {justify})" if justify else ""
        m = f" (mirror {mirror})" if mirror else ""
        o.append(f'\t(symbol (lib_id "Sample:{lib}") (at {n(x)} {n(y)} {angle}){m} (unit {unit}) (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no) {uid()}\n'
                 f'\t\t(property "Reference" "{ref}" (at {n(x + ref_at[0])} {n(y + ref_at[1])} {turned}) (effects (font (size 1.27 1.27)){j}{hide}))\n'
                 f'\t\t(property "Value" "{value}" (at {n(x + value_at[0])} {n(y + value_at[1])} {turned}) (effects (font (size 1.27 1.27)){j}))\n\t)')

    def wire(*points, kind="wire"):
        for a, b in zip(points, points[1:]):
            o.append(f"\t({kind} (pts (xy {n(a[0])} {n(a[1])}) (xy {n(b[0])} {n(b[1])})) {stroke()} {uid()})")

    def label(text, x, y, angle=0, kind="label", shape=""):
        s = f" (shape {shape})" if shape else ""
        o.append(f'\t({kind} "{text}"{s} (at {n(x)} {n(y)} {angle}) (effects (font (size 1.27 1.27)) (justify {"right" if angle >= 180 else "left"}{" bottom" if kind == "label" else ""})) {uid()})')

    def dot(x, y):
        o.append(f"\t(junction (at {n(x)} {n(y)}) (diameter 0) (color 0 0 0 0) {uid()})")
    g = 1.27
    mx, my = 92 * g, 48 * g
    place("MCU", "U1", "MCU", mx, my, ref_at=(-8.2, -11.43), value_at=(8, 11.43))
    # Supply
    wire((mx, my - 12.7), (mx, my - 20.32))
    place("+3V3", "#PWR1", "+3V3", mx, my - 20.32, value_at=(0, -3.81))
    wire((mx, my - 17.78), (mx + 15.24, my - 17.78), (mx + 15.24, my - 15.24))
    dot(mx, my - 17.78)
    place("C", "C1", "100n", mx + 15.24, my - 11.43, ref_at=(2.54, -1.27), value_at=(2.54, 1.27), justify="left")
    place("GND", "#PWR2", "GND", mx + 15.24, my - 7.62, value_at=(0, 3.81))
    place("GND", "#PWR3", "GND", mx, my + 12.7, value_at=(0, 3.81))
    # LED, with symbols that are turned
    y = my - 5.08
    wire((mx + 12.7, y), (mx + 22.86, y))
    place("R", "R1", "330", mx + 26.67, y, 90, ref_at=(0, -2.54), value_at=(0, 2.54), turned=90)
    wire((mx + 30.48, y), (mx + 35.56, y))
    place("LED", "D1", "red", mx + 39.37, y, 180, ref_at=(0, -3.4), value_at=(0, 3.4))
    wire((mx + 43.18, y), (mx + 48.26, y), (mx + 48.26, y + 5.08))
    place("GND", "#PWR4", "GND", mx + 48.26, y + 5.08, value_at=(0, 3.81))
    label("LED_K", mx + 31.2, y)
    # Serial
    o.append(f"\t(no_connect (at {n(mx + 12.7)} {n(my - 2.54)}) {uid()})")
    for i, (name, shape) in enumerate((("TX", "output"), ("RX", "input"))):
        wire((mx + 12.7, my + 2.54 * i), (mx + 20.32, my + 2.54 * i))
        label(name, mx + 20.32, my + 2.54 * i, 0, "global_label", shape)
    # I2C with a bus
    for i, name in enumerate(("SDA", "SCL")):
        y = my - 2.54 + 2.54 * i
        wire((mx - 12.7, y), (mx - 33.02, y))
        o.append(f"\t(bus_entry (at {n(mx - 35.56)} {n(y - 2.54)}) (size 2.54 2.54) {stroke()} {uid()})")
        label(name, mx - 32.3, y)
        x = mx - 17.78 - 7.62 * i
        dot(x, y)
        wire((x, y), (x, my - 11.43))
        place("R", f"R{i + 2}", "4k7", x, my - 15.24, 0, "y" if i else "", ref_at=(-2.2 if i else 2.2, -1.27), value_at=(-2.2 if i else 2.2, 1.27), justify="right" if i == 0 and False else "left")
        wire((x, my - 19.05), (x, my - 21.59))
        place("+3V3", f"#PWR{i + 5}", "+3V3", x, my - 21.59, value_at=(0, -3.4) if i == 0 else (0, -3.4))
    wire((mx - 35.56, my - 20.32), (mx - 35.56, my + 5.08), kind="bus")
    label("I2C{SDA SCL}", mx - 35.56, my - 9.5, 90)
    wire((mx - 12.7, my - 5.08), (mx - 15.24, my - 5.08))
    label("~{RESET}", mx - 15.24, my - 5.08, 180, "global_label", "input")
    # Amplifier: two units, one of them mirrored
    ax, ay = 44 * g, 86 * g
    for i in range(2):
        x = ax + i * 40.64
        place("OPAMP2", "U2", "OPAMP2", x, ay, 0, "x" if i else "", i + 1, ref_at=(1, -5.6), value_at=(3, 5.6))
        minus = ay + (-2.54 if i else 2.54)
        plus = ay - (-2.54 if i else 2.54)
        turn_y = minus + (-7.62 if i else 7.62)
        wire((x + 7.62, ay), (x + 12.7, ay))
        wire((x - 7.62, minus), (x - 10.16, minus), (x - 10.16, turn_y), (x + 10.16, turn_y), (x + 10.16, ay))
        dot(x + 10.16, ay)
        if i == 0:
            wire((x + 12.7, ay), (x + 27.94, ay), (x + 27.94, plus), (x + 33.02, plus))
            wire((x - 7.62, plus), (x - 20.32, plus))
            label("SENSE", x - 20.32, plus, 180, "hierarchical_label", "input")
        else:
            label("AIN0", x + 12.7, ay, 0, "global_label", "output")
    wire((mx - 12.7, my + 2.54), (mx - 17.78, my + 2.54))
    label("AIN0", mx - 17.78, my + 2.54, 180, "global_label", "input")
    o.append(f"\t(no_connect (at {n(mx - 12.7)} {n(my + 5.08)}) {uid()})")
    # A sheet
    sx, sy = 144 * g, 68 * g
    o.append(f'\t(sheet (at {n(sx)} {n(sy)}) (size 30.48 15.24) (fields_autoplaced yes) {stroke(0.1524, "solid")} (fill (color 0 0 0 0.0)) {uid()}\n'
             f'\t\t(property "Sheetname" "Power" (at {n(sx)} {n(sy - 0.7)} 0) (effects (font (size 1.27 1.27)) (justify left bottom)))\n'
             f'\t\t(property "Sheetfile" "power.kicad_sch" (at {n(sx)} {n(sy + 15.9)} 0) (effects (font (size 1.27 1.27)) (justify left top)))\n'
             f'\t\t(pin "VBUS" input (at {n(sx)} {n(sy + 5.08)} 180) {uid()} (effects (font (size 1.27 1.27)) (justify left)))\n'
             f'\t\t(pin "ENABLE" output (at {n(sx + 30.48)} {n(sy + 5.08)} 0) {uid()} (effects (font (size 1.27 1.27)) (justify right)))\n\t)')
    wire((sx, sy + 5.08), (sx - 7.62, sy + 5.08))
    label("VBUS", sx - 7.62, sy + 5.08, 180, "global_label", "input")
    o.append(f'\t(text "Reads a bridge sensor and\\nsends it over a serial line." (exclude_from_sim no) (at 18 26 0) (effects (font (size 2 2)) (justify left bottom)) {uid()})')
    o.append(f"\t(rectangle (start {n(ax - 38)} {n(ay - 15)}) (end {n(ax + 78)} {n(ay + 14)}) {stroke(0, 'dash')} (fill (type none)) {uid()})")
    o.append(f'\t(text "Amplifier" (exclude_from_sim no) (at {n(ax - 37)} {n(ay - 12)} 0) (effects (font (size 1.8 1.8) (bold yes)) (justify left bottom)) {uid()})')
    o.append('\t(sheet_instances (path "/" (page "1")))\n)')
    (out / "sensor-node.kicad_sch").write_text("\n".join(o) + "\n")


def make_old():
    """The same kind of board as KiCad 5 wrote it: words without quotes, arcs by center and angle."""
    (out / "old-format.kicad_pcb").write_text("""(kicad_pcb (version 20171130) (host circuit-quick-look 1)
  (general (thickness 1.6))
  (page A4)
  (layers (0 F.Cu signal) (31 B.Cu signal) (37 F.SilkS user) (39 F.Mask user) (44 Edge.Cuts user))
  (net 0 "")
  (net 1 GND)
  (net 2 /OUT)
  (module Own:TO-92 (layer F.Cu) (tedit 5A02FF81) (tstamp 5B0C1234)
    (at 110 60 90)
    (fp_text reference Q1 (at 0 -3.2 90) (layer F.SilkS) (effects (font (size 1 1) (thickness 0.15))))
    (fp_text value NPN (at 0 3 90) (layer F.Fab) hide (effects (font (size 1 1) (thickness 0.15))))
    (fp_arc (start 0 0) (end -2.2 1.2) (angle 237.4) (layer F.SilkS) (width 0.12))
    (fp_line (start -2.2 1.2) (end 2.2 1.2) (layer F.SilkS) (width 0.12))
    (pad 1 thru_hole rect (at -1.27 0 90) (size 1.1 1.6) (drill 0.7) (layers *.Cu *.Mask) (net 1 GND))
    (pad 2 thru_hole oval (at 0 0 90) (size 1.1 1.6) (drill 0.7) (layers *.Cu *.Mask))
    (pad 3 thru_hole oval (at 1.27 0 90) (size 1.1 1.6) (drill 0.7) (layers *.Cu *.Mask) (net 2 /OUT))
  )
  (gr_line (start 102 50) (end 118 50) (layer Edge.Cuts) (width 0.15))
  (gr_arc (start 118 52) (end 118 50) (angle 90) (layer Edge.Cuts) (width 0.15))
  (gr_line (start 120 52) (end 120 70) (layer Edge.Cuts) (width 0.15))
  (gr_line (start 120 70) (end 100 70) (layer Edge.Cuts) (width 0.15))
  (gr_line (start 100 70) (end 100 52) (layer Edge.Cuts) (width 0.15))
  (gr_arc (start 102 52) (end 100 52) (angle 90) (layer Edge.Cuts) (width 0.15))
  (gr_circle (center 104 66) (end 105.6 66) (layer Edge.Cuts) (width 0.15))
  (gr_text "OLD FORMAT" (at 112 67) (layer F.SilkS) (effects (font (size 1.2 1.2) (thickness 0.2))))
  (segment (start 110 58.73) (end 113 55.73) (width 0.4) (layer F.Cu) (net 2))
  (segment (start 113 55.73) (end 118 55.73) (width 0.4) (layer F.Cu) (net 2))
  (via (at 118 55.73) (size 0.8) (drill 0.4) (layers F.Cu B.Cu) (net 2))
  (zone (net 1) (net_name GND) (layer B.Cu) (tstamp 0) (hatch edge 0.508)
    (connect_pads (clearance 0.508)) (min_thickness 0.254)
    (fill yes (arc_segments 16) (thermal_gap 0.508) (thermal_bridge_width 0.508))
    (polygon (pts (xy 101 60) (xy 119 60) (xy 119 69) (xy 101 69)))
    (filled_polygon (pts (xy 107 61.5) (xy 112.2 61.5) (xy 112.2 60.6) (xy 118.8 60.6) (xy 118.8 68.8) (xy 107 68.8)))
  )
)
""")


def make_footprint():
    f = usb()
    f.update(name="USB_Micro_Sample", descr="Connector with slots, a custom pad and a hole without copper")
    f["pads"].append(Pad("", -1.0, 0, 0.9, 0.9, "circle", 0.9, kind="np_thru_hole"))
    drop = touch()["pads"][0]
    drop.number, drop.x, drop.angle = "7", 7.0, 90
    f["pads"].append(drop)
    f["shapes"] += outline(4.2, 4.6, "CrtYd", 0.05)
    (out / "connector.kicad_mod").write_text(write_footprint(f, "REF**", "USB_Micro") + "\n")


sys.setrecursionlimit(10000)
make_board()
make_library()
make_schematic()
make_old()
make_footprint()
