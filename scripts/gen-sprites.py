"""Makes the built-in sprite sets of the particle effects (06 §3.8.5, §3.8.6; design note
reviews/M7-design-particles.md §7): `crates/executor/src/sprites.json`.

Usage: python scripts/gen-sprites.py [--check]

The art is written here as shapes, so it can be made again and changed in one place. Units are drawing units, 100 a
field, Y up, about the sprite's own origin. What turns with its path is drawn as it falls: head down (`flying` turns shapes written
along +X). Every set has a palette of its own
with fixed ids. `--check` compares the file with what this script makes, and changes nothing.
"""

from __future__ import annotations

import json
import math
import random
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates" / "executor" / "src" / "sprites.json"


# ----- contours: a list of [x, y] (a line) and [x1, y1, x2, y2, x, y] (a cubic), the first one the start ---------------

def n(v: float) -> float:
    r = round(v, 1)
    return int(r) if r == int(r) else r


def poly(points):
    return [list(p) for p in points]


def smooth(points, tension=1.0):
    """A closed curve through the points."""
    out, m = [list(points[0])], len(points)
    for i in range(m):
        a, b, c, d = points[i - 1], points[i], points[(i + 1) % m], points[(i + 2) % m]
        k = tension / 6
        out.append([b[0] + (c[0] - a[0]) * k, b[1] + (c[1] - a[1]) * k,
                    c[0] - (d[0] - b[0]) * k, c[1] - (d[1] - b[1]) * k, c[0], c[1]])
    return out


def ellipse(x, y, rx, ry=None):
    ry = rx if ry is None else ry
    k = 0.5522847498
    return [[x + rx, y], [x + rx, y + ry * k, x + rx * k, y + ry, x, y + ry],
            [x - rx * k, y + ry, x - rx, y + ry * k, x - rx, y], [x - rx, y - ry * k, x - rx * k, y - ry, x, y - ry],
            [x + rx * k, y - ry, x + rx, y - ry * k, x + rx, y]]


def turned(contour, degrees, x=0.0, y=0.0, scale=1.0):
    c, s = math.cos(math.radians(degrees)) * scale, math.sin(math.radians(degrees)) * scale
    out = []
    for seg in contour:
        q = []
        for i in range(0, len(seg), 2):
            q += [seg[i] * c - seg[i + 1] * s + x, seg[i] * s + seg[i + 1] * c + y]
        out.append(q)
    return out


def star(points, outer, inner, turn=90.0):
    return poly([(math.cos(math.radians(turn + i * 180 / points)) * (inner if i % 2 else outer),
                  math.sin(math.radians(turn + i * 180 / points)) * (inner if i % 2 else outer))
                 for i in range(points * 2)])


def sparkle(outer, waist=0.12, points=4, turn=90.0):
    """A star with hollow sides."""
    out = []
    for i in range(points):
        a, b = math.radians(turn + i * 360 / points), math.radians(turn + (i + 1) * 360 / points)
        p, q = (math.cos(a) * outer, math.sin(a) * outer), (math.cos(b) * outer, math.sin(b) * outer)
        if not out:
            out.append([*p])
        out.append([p[0] * waist, p[1] * waist, q[0] * waist, q[1] * waist, *q])
    return out


def tear(length, width):
    """A drop flying along +X: round at the front, a point behind."""
    h, r = length / 2, width / 2
    return [[-h, 0], [-h * 0.2, r * 0.35, h - r * 1.9, r, h - r, r], [h + r * 0.35, r, h + r * 0.35, -r, h - r, -r],
            [h - r * 1.9, -r, -h * 0.2, -r * 0.35, -h, 0]]


def blob(rng, r, points=9, rough=0.18, flat=1.0):
    turn = rng.random() * 360
    return smooth([(math.cos(math.radians(turn + i * 360 / points)) * r * (1 + rng.uniform(-rough, rough)),
                    math.sin(math.radians(turn + i * 360 / points)) * r * flat * (1 + rng.uniform(-rough, rough)))
                   for i in range(points)])


def shard(rng, r, points=5, rough=0.35):
    turn = rng.random() * 360
    return poly([(math.cos(math.radians(turn + i * 360 / points + rng.uniform(-18, 18))) * r * rng.uniform(1 - rough, 1),
                  math.sin(math.radians(turn + i * 360 / points + rng.uniform(-18, 18))) * r * rng.uniform(1 - rough, 1))
                 for i in range(points)])


def bar(length, width, taper=1.0):
    return poly([(-length / 2, -width / 2 * taper), (length / 2, -width / 2), (length / 2, width / 2),
                 (-length / 2, width / 2 * taper)])


def petal(length, width):
    h = length / 2
    return [[-h, 0], [-h * 0.5, width * 0.75, h * 0.6, width * 0.7, h, width * 0.1],
            [h * 0.85, 0, h * 0.85, 0, h, -width * 0.1], [h * 0.6, -width * 0.7, -h * 0.5, -width * 0.75, -h, 0]]


def leaf(length, width):
    """A blade along +X: broad behind its middle, drawn out to a point."""
    h = length / 2
    return [[-h, 0], [-h * 0.75, width * 0.78, h * 0.15, width * 0.56, h, 0],
            [h * 0.15, -width * 0.56, -h * 0.75, -width * 0.78, -h, 0]]


def heart(r):
    return [[0, r * 0.55], [r * 0.15, r * 1.1, r * 1.15, r * 1.05, r, r * 0.25], [r * 0.9, -r * 0.35, r * 0.25, -r * 0.7, 0, -r],
            [-r * 0.25, -r * 0.7, -r * 0.9, -r * 0.35, -r, r * 0.25], [-r * 1.15, r * 1.05, -r * 0.15, r * 1.1, 0, r * 0.55]]


def flame(h, w, lean=0.0):
    return [[lean, h * 0.62], [lean * 0.4 + w * 0.1, h * 0.3, w * 0.62, h * 0.1, w * 0.5, -h * 0.16],
            [w * 0.42, -h * 0.4, -w * 0.42, -h * 0.4, -w * 0.5, -h * 0.14],
            [-w * 0.56, h * 0.08, -w * 0.16, h * 0.16, lean, h * 0.62]]


def zigzag(rng, length, width, steps=4):
    top, bottom = [], []
    for i in range(steps + 1):
        x = -length / 2 + length * i / steps
        y = 0 if i in (0, steps) else rng.uniform(0.5, 1) * width * (1 if i % 2 else -1)
        t = width * 0.22 * (1 - abs(2 * i / steps - 1) * 0.8)
        top.append((x, y + t))
        bottom.append((x, y - t))
    return poly(top + bottom[::-1])


# ----- shapes and sets ------------------------------------------------------------------------------------------------

def fill(colour, *contours):
    return {"c": colour, "p": [[[n(v) for v in seg] for seg in c] for c in contours]}


def soft_ellipse(colour, x, y, rx, ry, turn):
    """A turned ellipse with the matrix its gradient needs (an upright shape's gradient fits its box)."""
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    matrix = [2 * rx * c, 2 * rx * s, -2 * ry * s, 2 * ry * c, x - rx * c + ry * s, y - rx * s - ry * c]
    return {**fill(colour, turned(ellipse(0, 0, rx, ry), turn, x, y)), "m": [n(v) for v in matrix]}


def stroke(colour, width, contour):
    return {**fill(colour, contour), "w": width}


def flying(variants):
    """Shapes written along +X, turned to fall."""
    return [[{**shape, "p": [[[n(v) for v in seg] for seg in turned(c, -90)] for c in shape["p"]]} for shape in v] for v in variants]


SETS: list[dict] = []
TURNS = ("rain", "snow", "hail", "eruption")


def sprites(ident, name, types, colours, variants, flight=None):
    """One set. A colour is (name, "#rrggbbaa") or (name, [(position, "#rrggbbaa"), ...]), a radial gradient. `flight` is
    how its sprites fly where that is theirs and not the particle type's: along their way, tumbling or rising."""
    key = ident.replace(".", "_")
    swatches = []
    for i, (label, value) in enumerate(colours, 1):
        kind, v = ("solid", {"rgba": value}) if isinstance(value, str) else (
            "radialGradient", {"stops": [{"position": at, "rgba": c} for at, c in value]})
        swatches.append({"id": f"col_sprites_{key}_{i}", "name": label, "kind": kind, "value": v})
    SETS.append({"id": f"builtin.sprites.{ident}", "name": name, "types": list(types),
                 "palette": {"id": f"pal_sprites_{key}", "name": f"{name} Sprites", "swatches": swatches},
                 **({"flight": flight} if flight else {}), "variants": variants})


def soft(colour, inner=0.45):
    """A puff's gradient: full in the middle, nothing at the edge."""
    rgb, a = colour[:7], int(colour[7:9], 16)
    return [(0, colour), (inner, f"{rgb}{round(a * 0.72):02x}"), (1, f"{rgb}00")]


def veil(colour):
    """A gradient without a rim: it falls off evenly, so that shapes that overlap are one mass."""
    rgb, a = colour[:7], int(colour[7:9], 16)
    return [(at, f"{rgb}{round(a * part):02x}") for at, part in ((0, 1), (0.25, 0.86), (0.5, 0.5), (0.75, 0.15), (1, 0))]


def rain_sets():
    drop = lambda l, w: [fill(0, tear(l, w)), fill(1, turned(ellipse(0, 0, w * 0.28, w * 0.16), 0, l / 2 - w * 0.6, w * 0.16))]  # noqa: E731
    sprites("rain.streaks", "Rain Streaks", ["rain"], [("Streak", "#b8d4ecb4"), ("Glint", "#f2f9ffd0")],
            flying([[fill(0, tear(l, w)), fill(1, turned(bar(l * 0.35, w * 0.3, 0.2), 0, l * 0.25))]
             for l, w in ((62, 3.2), (48, 2.8), (76, 3.4), (40, 2.6))]))
    sprites("rain.drops", "Cartoon Drops", ["rain", "splash"], [("Water", "#4fa3e3ff"), ("Highlight", "#dff2ffff")],
            flying([drop(l, w) for l, w in ((36, 18), (28, 15), (44, 20))]))
    sprites("rain.ink", "Ink Rain", ["rain"], [("Ink", "#1c2333ff")],
            flying([[fill(0, tear(l, w))] for l, w in ((70, 4), (52, 5), (86, 3.4))]))
    sprites("rain.neon", "Neon Rain", ["rain"],
            [("Cyan", "#39f0ffc8"), ("Magenta", "#ff4fd8c8"), ("Lime", "#b6ff4ac8"), ("Core", "#ffffffe6")],
            flying([[fill(c, tear(70, 6)), fill(3, tear(52, 1.8))] for c in (0, 1, 2)]))


def snow_sets():
    def flake(arms, r, twigs):
        out = []
        for i in range(arms):
            a = i * 360 / arms + 90
            out.append(turned(bar(r, r * 0.11), a, math.cos(math.radians(a)) * r / 2, math.sin(math.radians(a)) * r / 2))
            for at, size in twigs:
                for side in (-1, 1):
                    b = a + side * 55
                    x = math.cos(math.radians(a)) * r * at + math.cos(math.radians(b)) * r * size / 2
                    y = math.sin(math.radians(a)) * r * at + math.sin(math.radians(b)) * r * size / 2
                    out.append(turned(bar(r * size, r * 0.09), b, x, y))
        return [fill(0, *out)]

    rng = random.Random(11)
    sprites("snow.flakes", "Snowflakes", ["snow"], [("Snow", "#f7fbffff"), ("Shade", "#cfe0f2ff")],
            [flake(6, 13, ((0.55, 0.36),)), flake(6, 11, ((0.4, 0.3), (0.75, 0.24))),
             [fill(1, ellipse(0, -0.6, 5.2)), fill(0, ellipse(0, 0, 4.8))], flake(8, 10, ())])
    sprites("snow.soft", "Soft Snow", ["snow"], [("Snow", soft("#ffffffff", 0.6))],
            [[fill(0, ellipse(0, 0, r))] for r in (7, 9.5, 12)])
    sprites("snow.driven", "Driven Snow", ["snow"], [("Snow", veil("#ffffffff")), ("Core", "#ffffffe6")],
            [[soft_ellipse(0, 0, 0, l / 2, w / 2, -90), fill(1, turned(tear(l * 0.5, w * 0.34), -90))]
             for l, w in ((34, 12), (46, 14), (26, 10), (58, 15))], "along")
    sprites("snow.cartoon", "Cartoon Snow", ["snow", "hail"], [("Snow", "#ffffffff"), ("Outline", "#6f9cc4ff")],
            [[fill(1, blob(rng, r + 2, 8, 0.06)), fill(0, blob(rng, r, 8, 0.06))] for r in (9, 12, 7)])


def hail_sets():
    rng = random.Random(12)
    sprites("hail.stones", "Hailstones", ["hail"], [("Ice", "#dcebf7f0"), ("Shade", "#9dbcd6f0"), ("Glint", "#ffffffff")],
            [[fill(1, blob(rng, r, 8, 0.1)), fill(0, turned(blob(rng, r * 0.82, 8, 0.1), 0, -r * 0.08, r * 0.1)),
              fill(2, turned(ellipse(0, 0, r * 0.22, r * 0.14), 35, -r * 0.3, r * 0.36))] for r in (9, 7, 11, 6)])
    sprites("hail.ice", "Ice Splinters", ["hail"], [("Ice", "#bfe3fadc"), ("Edge", "#ffffffe6")],
            [[fill(0, shard(rng, r, 5)), fill(1, turned(bar(r * 1.1, r * 0.12), rng.uniform(0, 180)))] for r in (12, 9, 15)])


def falling_sets():
    """Whimsical things that may fall, drift or be thrown up."""
    rng = random.Random(13)
    every = list(TURNS)
    sprites("falling.stars", "Falling Stars", [*every, "magic"],
            [("Gold", "#ffd23fff"), ("Light", "#fff1a8ff"), ("Orange", "#ff9f1cff")],
            [[fill(a, star(5, r, r * 0.45)), fill(b, star(5, r * 0.55, r * 0.25))]
             for a, b, r in ((0, 1, 15), (2, 0, 12), (1, 0, 10))])
    sprites("falling.petals", "Petals", every, [("Pink", "#f7a8c4ff"), ("Pale", "#fde0ebff"), ("Deep", "#e0709aff")],
            [[fill(a, petal(l, w)), fill(b, turned(petal(l * 0.6, w * 0.35), 0, -l * 0.12))]
             for a, b, l, w in ((0, 1, 26, 14), (1, 0, 22, 13), (2, 0, 24, 12))], "tumbling")
    sprites("falling.leaves", "Autumn Leaves", every,
            [("Rust", "#cf5a33ff"), ("Amber", "#eba93cff"), ("Olive", "#b9bd58ff"), ("Vein", "#8f5d33ff")],
            [[fill(c, leaf(l, w)),
              # The stem behind the blade, then the vein from it almost to the point.
              fill(3, poly([(-l * 0.74, w * 0.1), (-l * 0.72, w * 0.02), (-l * 0.48, -1.6), (l * 0.4, -0.3), (l * 0.4, 0.3), (-l * 0.48, 1.6)]))]
             for c, l, w in ((0, 50, 29), (1, 45, 28), (2, 48, 23), (1, 37, 25))], "tumbling")
    sprites("falling.sweets", "Sweets", every,
            [("Red", "#e8394aff"), ("White", "#fff6f0ff"), ("Mint", "#58c9a1ff"), ("Yellow", "#ffcf40ff")],
            [[fill(a, poly([(-20, -8), (-10, 0), (-20, 8)]), poly([(20, -8), (10, 0), (20, 8)]), ellipse(0, 0, 11)),
              fill(b, turned(bar(20, 3.4), 60), turned(bar(20, 3.4), 60, 5.5), turned(bar(17, 3), 60, -6))]
             if i < 2 else [fill(a, ellipse(0, 0, 12)), fill(b, ellipse(0, 0, 7.5)), fill(a, ellipse(0, 0, 3.6))]
             for i, (a, b) in enumerate(((0, 1), (2, 1), (3, 0)))])
    sprites("falling.coins", "Coins", every, [("Gold", "#f4c12bff"), ("Rim", "#b27a12ff"), ("Shine", "#fff0aaff")],
            [[fill(1, ellipse(0, 0, rx + 1.6, 14.5)), fill(0, ellipse(0, 0, rx, 12.6)),
              fill(2, ellipse(-rx * 0.25, 3, rx * 0.24, 5.5))] for rx in (13, 8.5, 3.4)])
    sprites("falling.confetti", "Confetti", [*every, "explosion"],
            [("Red", "#ff4d5eff"), ("Blue", "#3f8efcff"), ("Green", "#43c467ff"), ("Yellow", "#ffd23fff")],
            [[fill(0, bar(32, 16))], [fill(1, ellipse(0, 0, 12))], [fill(2, poly([(-16, -12), (18, -8), (0, 18)]))],
             [fill(3, zigzag(rng, 48, 12, 4))]], "tumbling")
    sprites("falling.hearts", "Hearts", [*every, "magic"], [("Red", "#e8324fff"), ("Pink", "#ff8fb0ff"), ("Shine", "#ffe3ebff")],
            [[fill(c, heart(r)), fill(2, turned(ellipse(0, 0, r * 0.2, r * 0.12), 40, -r * 0.5, r * 0.5))]
             for c, r in ((0, 13), (1, 11), (0, 9))])
    sprites("falling.lights", "Light Glows", [*every, "magic", "celestial"],
            [("Warm", soft("#ffe9a6e6", 0.3)), ("Cool", soft("#bfe6ffe6", 0.3)), ("Core", "#fffffff0")],
            [[fill(c, ellipse(0, 0, r)), fill(2, sparkle(r * 0.7, 0.08, p))] for c, r, p in ((0, 22, 4), (1, 18, 4), (0, 15, 6))])


def puffs(rng, count, width, height, lobes, colours):
    """`count` banks of soft puffs, wider than high."""
    out = []
    for _ in range(count):
        shapes = []
        for k in range(lobes):
            x = (k / max(lobes - 1, 1) - 0.5) * width * 0.62 + rng.uniform(-0.06, 0.06) * width
            edge = 1 - abs(x) / width
            r = height * rng.uniform(0.42, 0.62) * edge
            shapes.append(fill(rng.randrange(colours), ellipse(x, rng.uniform(-0.14, 0.14) * height, r * rng.uniform(1.5, 2.1), r)))
        out.append(shapes)
    return out


def streaks(rng, count, length, height, thick, lines):
    """`count` groups of long thin veils, one behind the other, each fading out to its ends."""
    out = []
    for _ in range(count):
        shapes = []
        for k in range(lines):
            half = length / 2 * rng.uniform(0.6, 1)
            at = (k / max(lines - 1, 1) - 0.5) * height + rng.uniform(-0.12, 0.12) * height
            shapes.append(soft_ellipse(0, rng.uniform(-1, 1) * (length / 2 - half), at, half, thick * rng.uniform(0.6, 1.2), rng.uniform(-1.5, 2.5)))
        out.append(shapes)
    return out


def fir(x, base, h, w):
    """A fir: a trunk, and four tiers that hang over each other."""
    trunk = poly([(x - h * 0.028, base), (x + h * 0.028, base), (x + h * 0.02, base + h * 0.24), (x - h * 0.02, base + h * 0.24)])
    tiers = []
    for part, low, high in ((1, 0.14, 0.5), (0.8, 0.33, 0.68), (0.58, 0.52, 0.84), (0.36, 0.7, 1.0)):
        r, y, top = w / 2 * part, base + h * low, base + h * high
        tiers.append([[x, top], [x + r * 0.22, y + (top - y) * 0.45, x + r * 0.5, y + (top - y) * 0.2, x + r, y],
                      [x + r * 0.45, y + h * 0.035, x - r * 0.45, y + h * 0.035, x - r, y],
                      [x - r * 0.5, y + (top - y) * 0.2, x - r * 0.22, y + (top - y) * 0.45, x, top]])
    return [trunk, *tiers]


def one(colour, contours):
    """Contours that overlap, as shapes of one colour: in a single shape they would cut holes."""
    return [fill(colour, c) for c in contours]


def drift_sets():
    """Fog and cloud: at least 20 variants a set."""
    both = ["fog", "cloud"]
    sprites("drift.fog", "Fog Banks", both, [("Fog", soft("#e8eef2a0")), ("Shade", soft("#c9d3dc90"))],
            puffs(random.Random(21), 20, 620, 230, 4, 2))
    sprites("drift.steam", "Steam", both, [("Steam", soft("#ffffffb4")), ("Thin", soft("#ffffff6e"))],
            puffs(random.Random(22), 20, 380, 240, 3, 2))
    sprites("drift.smoke", "Smoke", both, [("Smoke", soft("#5a5f66b4")), ("Soot", soft("#33363ba0"))],
            puffs(random.Random(23), 20, 460, 260, 4, 2))
    sprites("drift.glow", "Light Glows, Large", both,
            [("Gold", soft("#ffdc8a8c", 0.3)), ("Rose", soft("#ffb3c88c", 0.3)), ("Sky", soft("#a9dcff8c", 0.3))],
            puffs(random.Random(24), 21, 420, 260, 2, 3))
    rng = random.Random(25)
    sprites("drift.rays", "Light Rays", both, [("Ray", soft("#fff4c878", 0.5))],
            # One turn for all: the light of one far source falls in parallel.
            [[soft_ellipse(0, (k - 0.5) * 130 + rng.uniform(-40, 40), 0, rng.uniform(420, 560), rng.uniform(14, 44), 64)
              for k in range(rng.randrange(2, 4))] for _ in range(20)])
    rng = random.Random(26)
    trees = []
    for _ in range(20):
        # Three rows, the farther the paler and the smaller, on ground that runs through under all of them.
        shapes = []
        for colour, count, high, low in ((0, 3, 255, 34), (1, 2, 305, 16), (2, 1, 360, 0)):
            for k in range(count):
                h = high * rng.uniform(0.82, 1.08)
                x = ((k + 0.5) / count - 0.5) * 520 + rng.uniform(-60, 60)
                shapes += one(colour, fir(max(-190, min(190, x)), -50 + low, h, h * rng.uniform(0.46, 0.58)))
            # What is farther stands higher in the picture: the ground goes down behind what is nearer.
            top = [(-285 + 570 * i / 8, -12 + low + rng.uniform(-7, 7)) for i in range(9)]
            shapes.append(fill(colour, poly([(-285, -420), *top, (285, -420)])))
        trees.append(shapes)
    sprites("drift.forest", "Forest", both, [("Far", "#7fa094ff"), ("Middle", "#4c7466ff"), ("Near", "#274239ff")], trees)
    rng = random.Random(27)
    bushes = []
    for _ in range(20):
        shapes = []
        for c, y, r in ((1, 62, 92), (0, 20, 84), (1, -40, 70)):
            for k in range(4):
                x = (k - 1.5) * 108 + rng.uniform(-16, 16)
                shapes.append(fill(c, turned(blob(rng, r * rng.uniform(0.82, 1.12), 11, 0.1), 0, x, y + rng.uniform(-20, 20))))
        bushes.append(shapes)
    sprites("drift.bushes", "Bushes", both, [("Green", "#5b8f46ff"), ("Dark", "#3f6b34ff")], bushes)

    def cumulus(rng, w, h, top, shade):
        lobes = [(x, rng.uniform(0.55, 1) * h * (1 - abs(x) * 0.8)) for x in (-0.72, -0.4, -0.05, 0.3, 0.68)]
        def body(c, dy, k):
            return [fill(c, ellipse(x * w / 2, r * 0.25 + dy, r * 1.25 * k, r * 0.82 * k)) for x, r in lobes] + [
                fill(c, ellipse(0, dy, w * 0.5 * k, h * 0.3 * k))]
        return body(shade, -h * 0.1, 1.0) + body(top, h * 0.04, 0.93)

    rng = random.Random(28)
    sprites("cloud.fair", "Fair Clouds", ["cloud"], [("Cloud", "#ffffffff"), ("Shade", "#d5e1ecff")],
            [cumulus(rng, rng.uniform(320, 520), rng.uniform(110, 170), 0, 1) for _ in range(20)])
    rng = random.Random(29)
    sprites("cloud.storm", "Storm Clouds", ["cloud"], [("Cloud", "#6f7885ff"), ("Shade", "#474f5cff")],
            [cumulus(rng, rng.uniform(400, 620), rng.uniform(130, 200), 0, 1) for _ in range(20)])
    rng = random.Random(29)
    sprites("cloud.night", "Night Clouds", ["cloud"], [("Cloud", "#4a5878ff"), ("Shade", "#2b3550ff")],
            [cumulus(rng, rng.uniform(320, 520), rng.uniform(110, 170), 0, 1) for _ in range(20)])
    sprites("cloud.wisps", "Wisps", both, [("Wisp", veil("#ffffffb4"))], streaks(random.Random(30), 20, 820, 90, 13, 4))
    sprites("drift.veils", "Mist Veils", both, [("Mist", veil("#eef3f680"))], streaks(random.Random(31), 20, 980, 150, 54, 2))
    sprites("drift.haze", "Haze", both, [("Haze", veil("#e8eef24c")), ("Shade", veil("#c9d3dc46"))],
            puffs(random.Random(32), 20, 660, 300, 3, 2))


def eruption_sets():
    rng = random.Random(41)
    sprites("eruption.lava", "Lava", ["eruption"],
            [("Crust", "#7a1f10ff"), ("Lava", "#f2541bff"), ("Heat", "#ffd04aff")],
            [[fill(0, blob(rng, r, 8, 0.2)), fill(1, blob(rng, r * 0.75, 8, 0.15)), fill(2, blob(rng, r * 0.36, 6, 0.1))]
             for r in (15, 11, 19, 8)])
    sprites("eruption.rock", "Rock and Ash", ["eruption", "explosion"],
            [("Rock", "#4b4440ff"), ("Light", "#776c64ff"), ("Ash", soft("#8d8680aa"))],
            [[fill(0, shard(rng, r, 6, 0.2)), fill(1, turned(shard(rng, r * 0.5, 4, 0.2), 0, -r * 0.2, r * 0.25))] for r in (14, 10, 18)]
            + [[fill(2, ellipse(0, 0, 26))]])
    sprites("eruption.geyser", "Geyser", ["eruption", "splash"], [("Water", "#7cc7f2dc"), ("Foam", "#ffffffe6")],
            [[fill(0, blob(rng, r, 8, 0.1)), fill(1, turned(blob(rng, r * 0.5, 7, 0.1), 0, -r * 0.2, r * 0.24))] for r in (13, 9, 17)])


def shatter_sets():
    """Each variant is a picture that breaks; its pieces are cut when the block runs."""
    rng = random.Random(51)
    walls = []
    for rows, columns in ((6, 4), (5, 3), (8, 5)):
        w, h, shapes = 800 / columns, 600 / rows, [fill(2, poly([(-400, -300), (400, -300), (400, 300), (-400, 300)]))]
        for r in range(rows):
            for c in range(-1, columns + 1):
                x0 = max(-400, -400 + (c + (0.5 if r % 2 else 0)) * w + 4)
                x1 = min(400, -400 + (c + 1 + (0.5 if r % 2 else 0)) * w - 4)
                if x1 - x0 > 8:
                    y0 = -300 + r * h + 4
                    shapes.append(fill(rng.randrange(2), poly([(x0, y0), (x1, y0), (x1, y0 + h - 8), (x0, y0 + h - 8)])))
        walls.append(shapes)
    sprites("shatter.masonry", "Masonry", ["shatter"],
            [("Brick", "#a8523bff"), ("Dark Brick", "#8f4230ff"), ("Mortar", "#cbbfb0ff")], walls)
    panes = []
    for across in (1, 2, 3):
        shapes = [fill(0, poly([(-400, -300), (400, -300), (400, 300), (-400, 300)]))]
        shapes += [fill(1, poly([(x, -300), (x + 70, -300), (x + 330, 300), (x + 260, 300)])) for x in range(-380, 120, 500 // across)]
        panes.append(shapes)
    sprites("shatter.glass", "Glass", ["shatter"], [("Glass", "#b9e2f0a0"), ("Sheen", "#ffffff78")], panes)
    bottle = lambda neck, body, h: smooth([(-neck, h), (neck, h), (neck, h * 0.45), (body, h * 0.15), (body, -h), (-body, -h),  # noqa: E731
                                           (-body, h * 0.15), (-neck, h * 0.45)], 0.35)
    sprites("shatter.ceramic", "Ceramic", ["shatter"], [("Glaze", "#2f7f79ff"), ("Band", "#e9e0c9ff"), ("Light", "#7fc2b8ff")],
            [[fill(0, bottle(nk, b, h)), fill(1, poly([(-b, -h * 0.45), (b, -h * 0.45), (b, -h * 0.2), (-b, -h * 0.2)])),
              fill(2, ellipse(-b * 0.55, -h * 0.1, b * 0.12, h * 0.3))] for nk, b, h in ((50, 150, 290), (90, 230, 220), (36, 120, 300))])


def magic_sets():
    sprites("magic.glitter", "Glitter", ["magic"],
            [("Gold", "#ffd75eff"), ("Silver", "#e8f0ffff"), ("Rose", "#ff9ad5ff"), ("Aqua", "#8ef0e6ff")],
            [[fill(c, sparkle(r, 0.1))] for c, r in ((0, 13), (1, 10), (2, 12), (3, 9))])
    sprites("magic.bubbles", "Bubbles", ["magic"], [("Film", "#bfe8ff46"), ("Rim", "#e9f8ffd2"), ("Glint", "#fffffff0")],
            [[fill(0, ellipse(0, 0, r)), fill(1, ellipse(0, 0, r), ellipse(0, 0, r * 0.9)),
              fill(2, turned(ellipse(0, 0, r * 0.2, r * 0.1), 42, -r * 0.42, r * 0.46))] for r in (20, 14, 27)])
    sprites("magic.stars", "Magic Stars", ["magic", "celestial"],
            [("Violet", "#b07cffff"), ("Blue", "#6fb7ffff"), ("Light", "#f6ecffff")],
            [[fill(c, star(p, r, r * 0.42)), fill(2, star(p, r * 0.5, r * 0.2))] for c, p, r in ((0, 5, 15), (1, 5, 12), (0, 6, 13))])


def explosion_sets():
    rng = random.Random(61)
    sprites("explosion.blast", "Blast", ["explosion"],
            [("Smoke", "#4a403cff"), ("Fire", "#ff6a1fff"), ("Heat", "#ffd84aff"), ("White", "#fff7d6ff")],
            [[fill(0, blob(rng, r * 1.15, 10, 0.16)), fill(1, blob(rng, r, 10, 0.18)), fill(2, blob(rng, r * 0.66, 9, 0.16)),
              fill(3, blob(rng, r * 0.3, 7, 0.1))] for r in (34, 26, 42)])
    sprites("explosion.electric", "Electric Sparks", ["explosion", "fire"],
            [("Arc", "#7fd4ffff"), ("Core", "#f3fbffff")],
            [[fill(0, zigzag(rng, l, w, s)), fill(1, turned(zigzag(rng, l * 0.5, w * 0.4, 3), 0))]
             for l, w, s in ((54, 12, 5), (38, 10, 4), (70, 14, 6))])
    sprites("explosion.fireworks", "Fireworks", ["explosion", "celestial"],
            [("Red", "#ff5a5aff"), ("Gold", "#ffd65aff"), ("Green", "#7dff8cff"), ("Blue", "#78b4ffff"), ("Core", "#ffffffff")],
            flying([[fill(c, tear(20, 5)), fill(4, turned(ellipse(0, 0, 1.8), 0, 7.5))] for c in (0, 1, 2, 3)]))


def splash_sets():
    rng = random.Random(71)
    for ident, name, colours in (
            ("water", "Water", [("Water", "#5fb4eae6"), ("Highlight", "#e6f6ffff")]),
            ("slime", "Slime", [("Slime", "#79c832ff"), ("Highlight", "#dcff8cff")]),
            ("mud", "Mud", [("Mud", "#6b4a2cff"), ("Highlight", "#a37c50ff")])):
        sprites(f"splash.{ident}", name, ["splash"], colours,
                flying([[fill(0, tear(l, w)), fill(1, turned(ellipse(0, 0, w * 0.22, w * 0.12), 0, l * 0.22, w * 0.18))]
                 for l, w in ((30, 13), (22, 11), (38, 12))]) + [[fill(0, blob(rng, 9, 7, 0.16)), fill(1, ellipse(-2.4, 3, 2.2, 1.4))]])


def fire_sets():
    sprites("fire.flames", "Flames", ["fire"], [("Red", "#e8431cf0"), ("Orange", "#ff8a1ff0"), ("Yellow", "#ffe066ff")],
            [[fill(0, flame(h, w, l)), fill(1, turned(flame(h, w, l), 0, 0, -h * 0.04, 0.72)),
              fill(2, turned(flame(h, w, l), 0, 0, -h * 0.09, 0.4))] for h, w, l in ((120, 70, 8), (96, 60, -10), (140, 74, 3))])
    sprites("fire.smoke", "Smoke Puffs", ["fire", "eruption", "explosion"], [("Smoke", veil("#777b818c")), ("Light", veil("#9a9ea36e"))],
            [[fill(c, ellipse(0, 0, r, r * 0.9)), fill(c, ellipse(r * 0.35 * side, r * 0.3, r * 0.7))]
             for c, r, side in ((0, 80, 1), (1, 70, -1), (0, 92, -1))], "rising")
    sprites("fire.sparks", "Sparks", ["fire", "explosion", "eruption"], [("Spark", "#ffb43cff"), ("Core", "#fff6ccff")],
            flying([[fill(0, tear(l, w)), fill(1, tear(l * 0.6, w * 0.45))] for l, w in ((22, 4), (15, 3.4), (30, 4))]), "along")


def celestial_sets():
    sprites("celestial.fire", "Fire Burst", ["celestial"], [("Glow", soft("#ff7a2bd2", 0.35)), ("Flame", "#ffb13bff"), ("Core", "#fff3c4ff")],
            flying([[fill(0, ellipse(0, 0, r * 1.5)), fill(1, tear(r * 2.2, r * 0.8)), fill(2, tear(r * 1.2, r * 0.36))] for r in (18, 14, 23)]))
    sprites("celestial.light", "Light Burst", ["celestial", "magic"], [("Glow", soft("#fff2b4c8", 0.3)), ("Ray", "#ffffffe6")],
            [[fill(0, ellipse(0, 0, r * 1.3)), fill(1, sparkle(r, 0.07, p))] for r, p in ((22, 4), (17, 6), (28, 8))])
    rng = random.Random(91)
    sprites("celestial.meteors", "Meteors", ["celestial"],
            [("Trail", "#ff8a3c8c"), ("Fire", "#ffc65ae6"), ("Rock", "#5b4a44ff"), ("Light", "#92786cff")],
            flying([[fill(0, turned(tear(l, r * 2.6), 0, -l * 0.34)), fill(1, turned(tear(l * 0.6, r * 2.2), 0, -l * 0.15)),
              fill(2, blob(rng, r, 8, 0.12)), fill(3, turned(ellipse(0, 0, r * 0.32), 0, r * 0.2, r * 0.28))]
             for l, r in ((150, 15), (110, 11), (190, 18))]))


def made() -> str:
    for family in (rain_sets, snow_sets, hail_sets, falling_sets, drift_sets, eruption_sets, shatter_sets, magic_sets,
                   explosion_sets, splash_sets, fire_sets, celestial_sets):
        family()
    lines = ",\n".join(json.dumps(s, separators=(",", ":")) for s in SETS)
    return f'{{"version":1,"sets":[\n{lines}\n]}}\n'


def main() -> int:
    text = made()
    if "--check" in sys.argv:
        same = OUT.exists() and OUT.read_text(encoding="utf-8") == text
        print("the sprite sets are up to date" if same else "the sprite sets differ: run scripts/gen-sprites.py")
        return 0 if same else 1
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT.name}: {len(SETS)} sets, {len(text)} bytes")
    for s in SETS:
        print(f"  {s['id']:40} {len(s['variants']):3} variants  {', '.join(s['types'])}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
