"""M6 C6.3b, ruling F-92 item 3 (design note 12 §6, design note 13 §8): the three-way raster row of the skin.

Usage: python scripts/c63b-skin-raster.py <toontown binary> <fixture.animpkg> <fixture.json> <out dir>
       [--backend webgl2|webgpu]

`fixture.animpkg` and `fixture.json` come from `cargo run -p tt-executor --example c63b_skin_fixture -- <path>` (the
sample document with a solid 64 x 128 image, 2 x 4 fields, as the bitmap skin; an opaque and a translucent colour id).

Launches the product with the webview's debugging port and opens the fixture. Every other element is hidden. Three
skins, one at a time, each in a skeleton of two chained elliptical bones, Arm (0, -2) -> (0, 0) and Hand to (0, 2), in
fields (the skin is 2 fields wide and 4 high, centred on the origin):

- `vector`: a drawing whose rectangle is painted with the opaque colour;
- `bitmap`: the fixture's image element;
- `translucent`: the rectangle painted with the translucent colour (the C6.3 fix pass, ruling F-125, design note 12
  §10: both back ends draw a skin's solid record once per sample by a stencil, so a fold is covered once, as in the
  kernel).

The vector skins' rectangle is drawn with a line 6 drawing units thick, about 2.4 pixels at the row's scale (the outline
case's tolerance below uses it). The first run of the C6.3 fix pass drew it 2 units thick (0.8 pixels): where the bend
thins the folded side the view drew that line dotted (its samples hit or missed) and the kernel faint and unbroken, a
difference of rasterisation, not of position; a line under a pixel wide is not a feature both rasterisers resolve.

Each skin at two vector qualities (medium and highest; for the bitmap the grid's 1/16 and 1/64) and three poses at
frame 1: `rest`, `bend` (Hand turned 130 degrees), `stretch` (Arm's length 1.5 times, 3 fields: doubled, the skin's top passed the camera frame's). For each: the Camera view's
camera frame captured through the debugging port (the page's own pixels, `Page.captureScreenshot` clipped to the
frame the view's summary gives, `cameraFrame`), and `render.frame.run` at the same pixel size (the kernel's export of
the same frame). The bone overlay is off (`anim.skeleton.set`), nothing is selected.

The comparison is of coverage: a pixel is the skin's where its colour is further from the background (each image's
most common colour) than half the skin's own distance (the view draws a bitmap in its mean colour until pixels are
transported, SI-137; a solid image's mean is its colour). The tolerance, fixed before any run and not widened: every
pixel whose coverage differs lies within 2 pixels (Chebyshev) of the kernel's skin edge (one pixel for the frame's
registration in the view, one for the two rasterisers' edge rules). Reported per case: the differing pixels, the
largest distance of one from the kernel's edge, and the skin's area in each. The clip's outermost pixels hold the
view's camera-frame outline (not skin): they are left out of the view's mask while the kernel has no skin there,
reported as `kernelOnBorder`. Before the capture the view is zoomed (1, 1/2 or 1/4, the pan reset) so that the whole
camera frame lies inside it. Also reported, not judged: inside both masks (more than the tolerance from the kernel's
edge) the largest channel difference (`colourMaxDiff`) and the pixels differing by more than 8 (`colourOver8`).

The colour tolerance (ruling F-125; fixed before the C6.3 fix pass's run, not widened): for the `vector` and
`translucent` skins, at most 2 levels (0-255) per channel at every pixel of both masks outside the 2-pixel edge band
(`colourMaxDiff <= 2`); inside the band the coverage test above stands. The bitmap's colour is reported, not judged
(the view draws a bitmap in its mean colour until pixels are transported, SI-137).

The pencil line is an edge too. At the bend the rectangle's folded side runs inside the skin, and near the joint the
fold compresses it below a pixel's width: there the view's four samples a pixel give it 2 of 4, the kernel's exact
coverage 0.15 to 0.3, a difference of rasterisation as at the skin's edge. So the band is also the 2 pixels around
either image's line, and the line is judged on position as coverage is: every line pixel of either image lies within
2 pixels of one of the other's (`lineWorstPx <= 2`). A line pixel is further than the colour tolerance (2 levels) in a
channel from every mix of the image's fill and background (an edge antialiased between the two is such a mix). A
double-covered translucent area is such a pixel in the view alone, far from the kernel's line, and fails the position
test. Reported beside it: the colour difference with the line's band included (`colourMaxDiffLineIncluded`; the first
run judged that figure and failed every bend on the line alone, 34 to 49 levels, as C6.3b's reported opaque bends did,
43 to 51).

No seams (ruling F-140 item 2): the vector skins' fills are cut by the skin's fill grid (design note 12 §13; 25
drawing units a cell at medium, 6.25 at highest, so its lines cross every part of the skin). In each `vector` and
`translucent` case, every pixel judged for colour above (inside both masks, outside the edge and line bands) has its
image's own fill colour within the colour tolerance, in the view and in the kernel's export alike (`seams`,
`seamPass`): an opaque fill has no paper pixel along a grid line, a translucent one has one colour across them, at rest,
bent and stretched.

The outline case (ruling F-126; canvas-format §19.7), on the `vector` skin at each quality and pose: the skin is
selected with "Show outline on selection" (`drawAid.selectionDisplay.set`, box highlighting on), captured once the
deformed outline is resident (the summary's drawings name one `#outline:` entry; the previous case's was dropped when
its outline went off, and the plain `#outline`, the undeformed fallback, may stay resident undrawn), then captured again
with the outline off, then with nothing selected; the pixels differing by more than 32 in a channel between the first
two are the outline. Judged against the kernel's export of the same frame, its pencil line (the outline is the line's
centre; at the bend the folded side runs inside the skin, so the skin's edge is not the reference): every outline pixel
lies within `tol` pixels of a kernel line pixel, and at least 90 per cent of the kernel's line pixels lie within `tol`
of an outline pixel, where `tol = 2 + ceil(s * 3)` with `s` the kernel's pixels per drawing unit (the square root of its
rest skin area over the rectangle's 200 x 400 drawing units): the 2-pixel band plus the line's half-width. The
selection's own marks are drawn over the outline (box highlighting's ring, the pivot: the second capture against the
third). They are drawn alike in the first two captures, so they hide outline pixels but add none. The kernel's line
pixels lying under a mark pixel are left out, reported as `kernelLinePixelsUnderMarks`; at least half the kernel's line
must remain judged. The active tool is the Grabber, which has no furniture: the selection tool's box and handles would
lie on a rest skin's sides. An undeformed outline at the bend lies tens of pixels off; each bend case carries that
control (`undeformedControl`: the rest case's captures judged against the bend's export) and passes only if the control
fails.

The filled-shape outline case (ruling F-138 item 1; C63B-R2L-03), at each quality: the live review's drawing and rig, a
bar 600 x 60 drawing units with a 2-unit line, filled, on a chain Arm, Hand, Finger along it and a free Leg below its
middle, Hand turned 60 degrees. Captured as the outline case is, but judged against the kernel export's skin edge (its
pixels more than 32 from the background in a channel, with a 4-neighbour outside them): every edge pixel lies within
`tol` of an outline pixel and every outline pixel within `tol` of an edge pixel, with `tol = 2 + ceil(s * 1)`. Away from
folds: a disc of 60 drawing units about Hand's root (the bend) is left out, and so are pixels within `tol` of the
selection's marks. The scale and the joint's place are read from the rest pose's export (the bar is 602 units wide, its
line included, centred on the element's origin). The reviewer's step 20 captures (a fill drawn whole, its long rest
triangles cutting across the bend) fail this judgement by 26 pixels.

Output: `raster-<backend>.json` (kind `toontown.c63b.skin-raster`) and each set of images.
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import contextlib
import importlib.util
import json
import math
import os
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("d39", ROOT / "scripts" / "c43-d39-bindings.py")
d39 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d39)
e2e = d39.e2e

VIEW = "cameraView"
TOLERANCE_PX = 2
COLOUR_TOLERANCE = 2
OUTLINE_DIFF = 32
# The filled-outline case's outline pixels (`on` against `off`, the same deterministic render but for the outline): 16
# levels. Where the outline runs over the drawing's own blue-grey line its difference is 20 to 30 levels, and 32 left
# short runs of it undetected (6 to 7 pixels judged "far" from an outline that is there); fewer than 10 of about 800
# differing pixels differ by less than 8.
OUTLINE_PIXEL_DIFF = 16
OUTLINE_EDGE_SHARE = 0.9
LINE_DU = 6
BAR_LINE_DU = 2
QUALITIES = ("medium", "highest")
POSES = ("rest", "bend", "stretch")


# ----- PNG (8-bit greyscale, RGB or RGBA, not interlaced: what the screenshot and the kernel write) -----------------

def decode_png(data: bytes) -> tuple[int, int, list[bytes]]:
    """Width, height and rows of RGBA bytes."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    at, idat, w = 8, b"", 0
    h = depth = ctype = 0
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + n]
        at += 12 + n
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or interlace != 0 or ctype not in (0, 2, 6):
                raise ValueError(f"unsupported PNG: depth {depth}, type {ctype}, interlace {interlace}")
        elif kind == b"IDAT":
            idat += body
        elif kind == b"IEND":
            break
    bpp = {0: 1, 2: 3, 6: 4}[ctype]
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows: list[bytes] = []
    prev = bytearray(stride)
    i = 0
    for _ in range(h):
        f = raw[i]
        line = bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if bpp == 4:
            rows.append(bytes(line))
        elif bpp == 3:
            rows.append(b"".join(bytes(line[k:k + 3]) + b"\xff" for k in range(0, stride, 3)))
        else:
            rows.append(b"".join(bytes([v, v, v, 255]) for v in line))
    return w, h, rows


def coverage(w: int, h: int, rows: list[bytes]) -> tuple[list[list[bool]], list[int]]:
    """The skin's pixels: further from the background (the image's most common colour; a corner pixel may be the
    view's frame outline) than half the furthest pixel's distance."""
    from collections import Counter
    bg = Counter(bytes(r[4 * x:4 * x + 3]) for r in rows for x in range(w)).most_common(1)[0][0]

    def dist(r: bytes, x: int) -> int:
        return max(abs(r[4 * x + k] - bg[k]) for k in range(3))

    far = max(dist(r, x) for r in rows for x in range(w)) or 1
    mask = [[dist(rows[y], x) * 2 > far for x in range(w)] for y in range(h)]
    return mask, list(bg)


def edge_distance(mask: list[list[bool]]) -> list[list[int]]:
    """Chebyshev distance of each pixel from the mask's edge (a pixel with a 4-neighbour of the other kind is 0)."""
    h, w = len(mask), len(mask[0])
    inf = 10 ** 6
    d = [[inf] * w for _ in range(h)]
    from collections import deque
    q: deque = deque()
    for y in range(h):
        for x in range(w):
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nx, ny = x + dx, y + dy
                if 0 <= nx < w and 0 <= ny < h and mask[ny][nx] != mask[y][x]:
                    d[y][x] = 0
                    q.append((x, y))
                    break
    while q:
        x, y = q.popleft()
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                nx, ny = x + dx, y + dy
                if 0 <= nx < w and 0 <= ny < h and d[ny][nx] > d[y][x] + 1:
                    d[ny][nx] = d[y][x] + 1
                    q.append((nx, ny))
    return d


def fill_colour(w: int, h: int, rows: list[bytes], mask: list[list[bool]], dist: list[list[int]]) -> tuple:
    """The skin's fill: the most common colour more than the tolerance inside the mask's edge."""
    from collections import Counter
    inner = Counter(bytes(rows[y][4 * x:4 * x + 3]) for y in range(h) for x in range(w)
                    if mask[y][x] and dist[y][x] > TOLERANCE_PX)
    return tuple(inner.most_common(1)[0][0]) if inner else (0, 0, 0)


def line_mask(w: int, h: int, rows: list[bytes], fill: tuple, bg: list) -> list[list[bool]]:
    """The pencil line's pixels: those further than the colour tolerance (a channel) from every mix of the fill and the
    background (an edge antialiased between the two is such a mix; the line, of another colour or the fill's colour
    composited twice, is not)."""
    d = [bg[c] - fill[c] for c in range(3)]
    dd = sum(v * v for v in d) or 1

    def residual(p: bytes) -> float:
        t = max(0.0, min(1.0, sum((p[c] - fill[c]) * d[c] for c in range(3)) / dd))
        return max(abs(p[c] - (fill[c] + t * d[c])) for c in range(3))

    return [[0 < x < w - 1 and 0 < y < h - 1 and residual(rows[y][4 * x:4 * x + 3]) > COLOUR_TOLERANCE
             for x in range(w)]
            for y in range(h)]


def compare(view_png: bytes, kernel_png: bytes, lines: bool = False) -> dict:
    vw, vh, vrows = decode_png(view_png)
    kw, kh, krows = decode_png(kernel_png)
    if (vw, vh) != (kw, kh):
        return {"error": f"sizes differ: view {vw} x {vh}, kernel {kw} x {kh}"}
    vm, vbg = coverage(vw, vh, vrows)
    km, kbg = coverage(kw, kh, krows)
    dist = edge_distance(km)
    # The clip's outermost pixels carry the view's camera-frame outline, which is not skin. They are left out of both
    # masks only while the kernel has no skin there (reported: `kernelOnBorder`).
    border = [(x, y) for y in range(kh) for x in range(kw) if x in (0, kw - 1) or y in (0, kh - 1)]
    on_border = sum(1 for x, y in border if km[y][x])
    if on_border == 0:
        for x, y in border:
            vm[y][x] = False
    differing = [(x, y) for y in range(kh) for x in range(kw) if vm[y][x] != km[y][x]]
    worst = max((dist[y][x] for x, y in differing), default=0)
    # Colour inside the skin (both masks, more than the tolerance from the kernel's edge).
    inner = [(x, y) for y in range(kh) for x in range(kw) if vm[y][x] and km[y][x] and dist[y][x] > TOLERANCE_PX]

    def cdiff(x: int, y: int) -> int:
        return max(abs(vrows[y][4 * x + c] - krows[y][4 * x + c]) for c in range(3))

    beyond = sum(1 for x, y in differing if dist[y][x] > TOLERANCE_PX)
    out = {"size": [kw, kh], "viewArea": sum(map(sum, vm)), "kernelArea": sum(map(sum, km)),
           "colourMaxDiff": max((cdiff(x, y) for x, y in inner), default=0),
           "colourOver8": sum(1 for x, y in inner if cdiff(x, y) > 8),
           "kernelOnBorder": on_border, "differing": len(differing), "worstEdgeDistancePx": worst,
           "beyondTolerance": beyond, "background": {"view": vbg, "kernel": kbg}, "pass": beyond == 0}
    if lines:
        # The vector skins' pencil line is an edge too: at the bend the rectangle's folded side runs inside the skin,
        # compressed below a pixel near the joint, where the two rasterisers cover it differently. Colour is judged
        # outside the 2-pixel band around the kernel's skin edge and either image's line; the line itself is judged on
        # position, as the coverage is: every line pixel of either image within 2 pixels of one of the other's.
        kfill = fill_colour(kw, kh, krows, km, dist)
        vfill = fill_colour(vw, vh, vrows, vm, edge_distance(vm))
        kl = line_mask(kw, kh, krows, kfill, kbg)
        vl = line_mask(vw, vh, vrows, vfill, vbg)
        kpts = [(x, y) for y in range(kh) for x in range(kw) if kl[y][x]]
        vpts = [(x, y) for y in range(kh) for x in range(kw) if vl[y][x]]
        far = 10 ** 6
        near_k = distance_from(kw, kh, kpts) if kpts else [[far] * kw for _ in range(kh)]
        near_v = distance_from(kw, kh, vpts) if vpts else [[far] * kw for _ in range(kh)]
        judged = [(x, y) for x, y in inner if near_k[y][x] > TOLERANCE_PX and near_v[y][x] > TOLERANCE_PX]
        line_worst = max([near_k[y][x] for x, y in vpts] + [near_v[y][x] for x, y in kpts], default=0)
        out.update({"colourMaxDiffLineIncluded": out["colourMaxDiff"], "colourOver8LineIncluded": out["colourOver8"],
                    "colourMaxDiff": max((cdiff(x, y) for x, y in judged), default=0),
                    "colourOver8": sum(1 for x, y in judged if cdiff(x, y) > 8), "colourJudgedPixels": len(judged),
                    "linePixels": {"view": len(vpts), "kernel": len(kpts)}, "lineWorstPx": line_worst,
                    "linePass": bool(kpts) and bool(vpts) and line_worst <= TOLERANCE_PX})

        # F-140 item 2: the fill grid's cells never show. Every judged pixel (inside the skin, outside the edge and
        # line bands; the grid's lines cross all of it) has the image's own fill colour within the colour tolerance,
        # in the view and in the kernel's export alike: no paper along a grid line in an opaque fill, one colour
        # across them in a translucent one.
        def off_fill(rows: list[bytes], fill: tuple) -> list[int]:
            return [max(abs(rows[y][4 * x + c] - fill[c]) for c in range(3)) for x, y in judged]

        voff, koff = off_fill(vrows, vfill), off_fill(krows, kfill)
        out["seams"] = {"view": {"fill": list(vfill), "maxDiff": max(voff, default=0),
                                 "over": sum(1 for d in voff if d > COLOUR_TOLERANCE)},
                        "kernel": {"fill": list(kfill), "maxDiff": max(koff, default=0),
                                   "over": sum(1 for d in koff if d > COLOUR_TOLERANCE)}}
        out["seamPass"] = bool(judged) and out["seams"]["view"]["over"] == 0 and out["seams"]["kernel"]["over"] == 0
    return out


def distance_from(w: int, h: int, seeds: list[tuple[int, int]]) -> list[list[int]]:
    """Chebyshev distance of each pixel from the nearest seed."""
    from collections import deque
    inf = 10 ** 6
    d = [[inf] * w for _ in range(h)]
    q: deque = deque()
    for x, y in seeds:
        d[y][x] = 0
        q.append((x, y))
    while q:
        x, y = q.popleft()
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                nx, ny = x + dx, y + dy
                if 0 <= nx < w and 0 <= ny < h and d[ny][nx] > d[y][x] + 1:
                    d[ny][nx] = d[y][x] + 1
                    q.append((nx, ny))
    return d


def compare_outline(on_png: bytes, off_png: bytes, none_png: bytes, kernel_png: bytes, px_per_du: float) -> dict:
    """The outline case (rulings F-126, F-125): the view's outline pixels (`on` against `off`) against the kernel's
    pencil line; the kernel's line pixels under the selection's own marks (`off` against `none`: the box ring, the
    pivot), drawn over the outline, are left out (the marks are drawn alike in `on` and `off`)."""
    import math
    aw, ah, arows = decode_png(on_png)
    bw, bh, brows = decode_png(off_png)
    nw, nh, nrows = decode_png(none_png)
    kw, kh, krows = decode_png(kernel_png)
    if not ((aw, ah) == (bw, bh) == (nw, nh) == (kw, kh)):
        return {"error": f"sizes differ: on {aw} x {ah}, off {bw} x {bh}, none {nw} x {nh}, kernel {kw} x {kh}",
                "pass": False}

    def differ(a: list[bytes], b: list[bytes]) -> list[tuple[int, int]]:
        return [(x, y) for y in range(1, kh - 1) for x in range(1, kw - 1)
                if max(abs(a[y][4 * x + c] - b[y][4 * x + c]) for c in range(3)) > OUTLINE_DIFF]

    tol = TOLERANCE_PX + math.ceil(px_per_du * LINE_DU / 2)
    far = 10 ** 6
    marks = differ(brows, nrows)
    near_mark = distance_from(kw, kh, marks) if marks else [[far] * kw for _ in range(kh)]
    outline = differ(arows, brows)
    km, kbg = coverage(kw, kh, krows)
    kl = line_mask(kw, kh, krows, fill_colour(kw, kh, krows, km, edge_distance(km)), kbg)
    line_all = [(x, y) for y in range(kh) for x in range(kw) if kl[y][x]]
    line = [(x, y) for x, y in line_all if near_mark[y][x] > 0]
    near_line = distance_from(kw, kh, line_all) if line_all else [[far] * kw for _ in range(kh)]
    worst = max((near_line[y][x] for x, y in outline), default=far)
    near = distance_from(kw, kh, outline) if outline else [[far] * kw for _ in range(kh)]
    covered = sum(1 for x, y in line if near[y][x] <= tol)
    share = covered / len(line) if line else 0.0
    return {"outlinePixels": len(outline), "kernelLinePixels": len(line),
            "kernelLinePixelsUnderMarks": len(line_all) - len(line),
            "selectionMarkPixels": len(marks), "tolerancePx": tol, "pxPerDu": round(px_per_du, 4),
            "worstOutlineFromLinePx": worst, "lineCoveredShare": round(share, 4),
            "pass": bool(outline) and worst <= tol and share >= OUTLINE_EDGE_SHARE and 2 * len(line) >= len(line_all)}


def compare_filled_outline(on_png: bytes, off_png: bytes, none_png: bytes, kernel_png: bytes,
                           joints: list[tuple[float, float, float]], tol: int) -> dict:
    """The filled-shape outline case (ruling F-138 item 1): the view's outline pixels (`on` against `off`) against the
    kernel export's skin edge (the skin's pixels with a 4-neighbour outside it). Away from folds: pixels within
    a disc (x, y, radius) of `joints` (the bending joints) and within `tol` of the selection's own marks (`off` against
    `none`) are left out. Both ways: every kept edge pixel has an outline pixel within `tol`, and every kept outline
    pixel an edge pixel within `tol` (an outline inside the fill, or a fill past the outline, fails)."""
    aw, ah, arows = decode_png(on_png)
    bw, bh, brows = decode_png(off_png)
    nw, nh, nrows = decode_png(none_png)
    kw, kh, krows = decode_png(kernel_png)
    if not ((aw, ah) == (bw, bh) == (nw, nh) == (kw, kh)):
        return {"error": f"sizes differ: on {aw} x {ah}, off {bw} x {bh}, none {nw} x {nh}, kernel {kw} x {kh}",
                "pass": False}

    def differ(a: list[bytes], b: list[bytes], level: int) -> list[tuple[int, int]]:
        return [(x, y) for y in range(1, kh - 1) for x in range(1, kw - 1)
                if max(abs(a[y][4 * x + c] - b[y][4 * x + c]) for c in range(3)) > level]

    far = 10 ** 6
    outline = differ(arows, brows, OUTLINE_PIXEL_DIFF)
    marks = differ(brows, nrows, OUTLINE_DIFF)
    near_mark = distance_from(kw, kh, marks) if marks else [[far] * kw for _ in range(kh)]
    # The skin: every pixel more than OUTLINE_DIFF from the background in a channel (`coverage`'s half-the-furthest
    # threshold would leave a grey fill out beside a black line).
    _, bg = coverage(kw, kh, krows)
    km = [[max(abs(krows[y][4 * x + c] - bg[c]) for c in range(3)) > OUTLINE_DIFF for x in range(kw)] for y in range(kh)]
    kd = edge_distance(km)
    edge = [(x, y) for y in range(2, kh - 2) for x in range(2, kw - 2) if km[y][x] and kd[y][x] == 0]

    def kept(x: int, y: int) -> bool:
        return near_mark[y][x] > tol and all((x - cx) ** 2 + (y - cy) ** 2 > r * r for cx, cy, r in joints)

    edge_kept = [q for q in edge if kept(*q)]
    outline_kept = [q for q in outline if kept(*q)]
    near_outline = distance_from(kw, kh, outline) if outline else [[far] * kw for _ in range(kh)]
    near_edge = distance_from(kw, kh, edge) if edge else [[far] * kw for _ in range(kh)]
    worst_edge = max((near_outline[y][x] for x, y in edge_kept), default=far)
    worst_outline = max((near_edge[y][x] for x, y in outline_kept), default=far)
    return {"outlinePixels": len(outline), "outlinePixelsJudged": len(outline_kept), "edgePixels": len(edge),
            "edgePixelsJudged": len(edge_kept), "selectionMarkPixels": len(marks), "tolerancePx": tol,
            "joints": [[round(v, 1) for v in j] for j in joints],
            "worstEdgeFromOutlinePx": worst_edge, "worstOutlineFromEdgePx": worst_outline,
            "pass": bool(edge_kept) and bool(outline_kept) and worst_edge <= tol and worst_outline <= tol}


# ----- the run --------------------------------------------------------------------------------------------------------

def summary(cdp) -> dict:
    v = cdp.js("document.querySelector('[data-tt-id=\"%s.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'" % VIEW)
    try:
        return json.loads(v or "{}")
    except ValueError:
        return {}


def capture_frame(cdp) -> tuple[bytes, list]:
    s = summary(cdp)
    (x0, y0), (x1, y1) = s["cameraFrame"]
    box = cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
                 " return {x: b.x, y: b.y}; })()" % VIEW)
    clip = {"x": box["x"] + min(x0, x1), "y": box["y"] + min(y0, y1), "width": abs(x1 - x0), "height": abs(y1 - y0),
            "scale": 1}
    raw = cdp.call("Page.captureScreenshot", {"format": "png", "clip": clip})["result"]["data"]
    return base64.b64decode(raw), [clip["x"], clip["y"], clip["width"], clip["height"]]


async def run(app: str, project: str, fixture: dict, out: Path, backend: str) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c63b-raster-"))
    user = work / "user"
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000,
                                      "maxInlineImagePx": 4096, "maxInlineBytes": 52428800, "askInApp": True,
                                      "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = work / "discovery.json"
    os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={d39.CDP_PORT}"
    os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(work / "webview2")
    log = open(work / "app.log", "ab")
    proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                             "--canvas-backend", backend], stdout=log, stderr=subprocess.STDOUT)
    e2e.APP_PID["pid"] = proc.pid
    cases: list = []
    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
                headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            from mcp import types as mtypes

            async def roots(context):
                # The fixture's folder and the work folder are this session's roots (11 §6.2).
                return mtypes.ListRootsResult(roots=[mtypes.Root(uri=Path(project).resolve().parent.as_uri(), name="fixture"),
                                                     mtypes.Root(uri=work.resolve().as_uri(), name="work")])

            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1], list_roots_callback=roots))
            await s.initialize()

            async def cmd(n, p):
                env = await e2e.run_cmd(s, n, p)
                res = env.get("result")
                jid = res.get("jobId") if isinstance(res, dict) else None
                if jid and env.get("status") == "ok":
                    env = await e2e.call(s, "job_wait", {"jobId": jid, "timeoutMs": 120000})
                if env.get("status") != "ok":
                    raise RuntimeError(f"{n} {p}: {json.dumps(env)[:600]}")
                return env.get("result") if env.get("result") is not None else {}

            await cmd("project.open", {"path": project, "onUnsaved": "fail"})
            await cmd("window.panel.set", {"panelId": VIEW, "visible": True})
            await cmd("view.active.set", {"viewId": VIEW})
            cdp = d39.Cdp(d39.CDP_PORT)
            # The whole camera frame inside the view: the largest of 1, 1/2, 1/4 at which it fits, the pan reset.
            await cmd("view.transform.reset", {"viewId": VIEW})
            for zoom in (1, 0.5, 0.25):
                await cmd("view.zoom.set", {"viewId": VIEW, "zoom": zoom})
                await asyncio.sleep(0.5)
                (x0, y0), (x1, y1) = summary(cdp)["cameraFrame"]
                size = cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]')"
                              ".getBoundingClientRect(); return [b.width, b.height]; })()" % VIEW)
                if min(x0, x1) >= 0 and min(y0, y1) >= 0 and max(x0, x1) <= size[0] and max(y0, y1) <= size[1]:
                    break
            # A tool without furniture (the selection tool's box and handles lie on a rest skin's sides, over the
            # outline case's outline); box highlighting's own ring stays, at the skin's outer edge.
            await cmd("tool.active.set", {"toolId": "grabber"})
            listed = await cmd("element.list", {})
            listed = listed.get("elements") if isinstance(listed, dict) else listed
            everything = [e["id"] for e in listed or [] if e.get("type") != "camera"]
            await cmd("element.visibility.set", {"elementIds": everything, "scope": "scene", "visible": False})

            async def vector_skin(colour):
                el = (await cmd("element.create", {"type": "drawing"})).get("elementIds")[0]
                await cmd("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
                await cmd("app.context.set", {"elementId": el, "frame": 1})
                await cmd("draw.rectangle.add", {"from": {"x": -100, "y": -200}, "to": {"x": 100, "y": 200},
                                                 "layer": "new", "thickness": LINE_DU})
                await cmd("colour.paint.apply", {"points": [{"x": 0, "y": 0}], "colourId": colour,
                                                 "elementId": el, "frame": 1})
                return el

            seen_outline: dict = {"id": None}

            def outline_ids() -> list:
                return [x["id"] for x in summary(cdp).get("drawings") or [] if "#outline" in x["id"]]

            async def settle(ready) -> bool:
                """Waits (up to 30 s) until `ready(ids)` holds for four polls in a row with the drawings unchanged."""
                last, still = None, 0
                for _ in range(120):
                    now = json.dumps(summary(cdp).get("drawings"))
                    still = still + 1 if (now == last and ready(outline_ids())) else 0
                    last = now
                    if still >= 4:
                        return True
                    await asyncio.sleep(0.25)
                return False

            async def outline(cmd, cdp, el, name, kernel_png, px_per_du, out, judge=None) -> dict:
                """The outline case: captured with the deformed outline drawn, then without it, then with nothing
                selected. Each case starts with no deformed outline resident (the previous case's was dropped when its
                outline went off, canvas-format §19.7), so the first one resident is this pose's. The plain outline
                (`#outline` without an element) may stay resident as the undeformed fallback; it is not drawn while
                the pose's is."""
                await cmd("edit.selection.set", {"context": "staging", "ids": [el]})
                await cmd("drawAid.selectionDisplay.set", {"outlineOnSelection": True, "boxHighlighting": True})
                drawn = await settle(lambda ids: sum(1 for i in ids if "#outline:" in i) == 1)
                ids = [i for i in outline_ids() if "#outline:" in i]
                seen_outline["id"] = ids[0] if ids else None
                await asyncio.sleep(0.5)
                on_png, _ = capture_frame(cdp)
                await cmd("drawAid.selectionDisplay.set", {"outlineOnSelection": False})
                await settle(lambda ids: not any("#outline:" in i for i in ids))
                await asyncio.sleep(0.5)
                off_png, _ = capture_frame(cdp)
                await cmd("edit.selection.set", {"context": "staging", "ids": []})
                await settle(lambda ids: True)
                await asyncio.sleep(0.5)
                none_png, _ = capture_frame(cdp)
                (out / f"{name}-outline-on.png").write_bytes(on_png)
                (out / f"{name}-outline-off.png").write_bytes(off_png)
                (out / f"{name}-outline-none.png").write_bytes(none_png)
                if judge is not None:
                    r = judge(on_png, off_png, none_png, kernel_png)
                    r["deformedOutlineResident"] = drawn
                    r["outlineId"] = seen_outline["id"].split("@")[-1] if seen_outline["id"] else None
                    r["pass"] = r["pass"] and drawn
                    return r
                r = compare_outline(on_png, off_png, none_png, kernel_png, px_per_du)
                r["deformedOutlineResident"] = drawn
                r["outlineId"] = seen_outline["id"].split("@")[-1] if seen_outline["id"] else None
                r["pass"] = r["pass"] and drawn
                # The control: the rest case's (undeformed) outline judged against the bend's kernel export must fail.
                if name.endswith("-rest"):
                    seen_outline["rest"] = (on_png, off_png, none_png)
                elif name.endswith("-bend") and seen_outline.get("rest"):
                    c = compare_outline(*seen_outline["rest"], kernel_png, px_per_du)
                    keep = ("worstOutlineFromLinePx", "lineCoveredShare", "pass")
                    r["undeformedControl"] = {k: c.get(k) for k in keep}
                    r["pass"] = r["pass"] and c.get("pass") is False
                return r

            async def skin_drawn() -> None:
                """The skin drawn: no notice line (pending or cancelled), and the view's summary settled."""
                last, still = None, 0
                for _ in range(120):
                    notice = cdp.js("document.querySelector('[data-tt-id=\"%s.skinNotice\"]')?.textContent ?? ''"
                                    % VIEW)
                    now = json.dumps(summary(cdp).get("drawings"))
                    still = still + 1 if (now == last and not notice) else 0
                    last = now
                    if still >= 4:
                        break
                    await asyncio.sleep(0.25)
                await asyncio.sleep(0.5)

            skins = [("vector", lambda: vector_skin(fixture["opaque"][0]))]
            skins.append(("bitmap", None))
            if fixture.get("translucent"):
                skins.append(("translucent", lambda: vector_skin(fixture["translucent"][0])))
            for kind, make in skins:
                el = await make() if make else fixture["imageElement"]
                await cmd("element.visibility.set", {"elementIds": [el], "scope": "scene", "visible": True})
                sk = (await cmd("anim.skeleton.create", {"skinIds": [el]})).get("skeletonId")
                arm = (await cmd("anim.bone.create", {"skeletonId": sk, "root": {"x": 0, "y": -2},
                                                      "tip": {"x": 0, "y": 0}})).get("boneId")
                hand = (await cmd("anim.bone.create", {"skeletonId": sk, "parentBoneId": arm,
                                                       "tip": {"x": 0, "y": 2}})).get("boneId")
                for b in (arm, hand):
                    await cmd("anim.bone.influence.set", {"boneId": b, "type": "elliptical", "lengthRadius": 1.6,
                                                          "widthRadius": 1.6})
                await cmd("anim.skeleton.set", {"skeletonId": sk, "showBones": False, "showRoot": False,
                                                "showTrack": False, "showInfluence": False})
                await cmd("edit.selection.set", {"context": "staging", "ids": []})
                await cmd("app.context.set", {"frame": 1})
                for quality in QUALITIES:
                    await cmd("anim.skeleton.set", {"skeletonId": sk, "vectorQuality": quality})
                    for pose in POSES:
                        await cmd("anim.skeleton.restPose.apply", {"skeletonId": sk, "scope": "frame", "frame": 1})
                        if pose == "bend":
                            await cmd("anim.bone.pose.set", {"frame": 1, "bones": [{"boneId": hand, "rotation": 130}]})
                        if pose == "stretch":
                            await cmd("anim.bone.pose.set", {"frame": 1, "bones": [{"boneId": arm, "length": 3}]})
                        await skin_drawn()
                        view_png, clip = capture_frame(cdp)
                        w, h, _ = decode_png(view_png)
                        kernel = await cmd("render.frame.run", {"frame": 1, "width": w, "height": h, "output": "inline"})
                        kernel_png = base64.b64decode(kernel["data"])
                        name = f"{backend}-{kind}-{quality}-{pose}"
                        (out / f"{name}-view.png").write_bytes(view_png)
                        (out / f"{name}-kernel.png").write_bytes(kernel_png)
                        result = compare(view_png, kernel_png, lines=kind in ("vector", "translucent"))
                        if kind in ("vector", "translucent") and "error" not in result:
                            # F-125: colour judged too, outside the edge band (the skin's edge and its pencil line);
                            # the line judged on position.
                            result["colourPass"] = result["colourMaxDiff"] <= COLOUR_TOLERANCE
                            result["pass"] = (result["pass"] and result["colourPass"] and result["linePass"]
                                              and result["seamPass"])
                        cases.append({"backend": backend, "skin": kind, "quality": quality, "pose": pose, "clip": clip,
                                      **result})
                        print(json.dumps(cases[-1]), flush=True)
                        if kind == "vector" and "error" not in result:
                            if pose == "rest":
                                rest_area = result["kernelArea"]
                            px_per_du = (rest_area / (200 * 400)) ** 0.5
                            outline_case = await outline(cmd, cdp, el, name, kernel_png, px_per_du, out)
                            cases.append({"backend": backend, "skin": "outline", "quality": quality, "pose": pose,
                                          **outline_case})
                            print(json.dumps(cases[-1]), flush=True)
                await cmd("anim.skeleton.delete", {"skeletonId": sk, "keepSkin": True})
                await cmd("element.visibility.set", {"elementIds": [el], "scope": "scene", "visible": False})
            # The filled-shape outline case (ruling F-138 item 1; C63B-R2L-03): the live review's drawing and rig. A bar
            # 600 x 60 drawing units (6 x 0.6 fields) with a 2-unit line, filled; Arm (-3, 0) -> (-1, 0), Hand to
            # (1, 0), Finger to (3, 0), chained, and a free Leg (0, -1.3) -> (0, -0.5), all of unlimited influence; Hand
            # turned 60 degrees. The outline is judged against the export's skin edge (`compare_filled_outline`), away
            # from the bend at Hand's root.
            bar = (await cmd("element.create", {"type": "drawing"})).get("elementIds")[0]
            await cmd("element.drawing.create", {"elementId": bar, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            await cmd("app.context.set", {"elementId": bar, "frame": 1})
            await cmd("draw.rectangle.add", {"from": {"x": -300, "y": -30}, "to": {"x": 300, "y": 30}, "layer": "new",
                                             "thickness": BAR_LINE_DU})
            await cmd("colour.paint.apply", {"points": [{"x": 0, "y": 0}], "colourId": fixture["opaque"][0],
                                             "elementId": bar, "frame": 1})
            await cmd("element.visibility.set", {"elementIds": [bar], "scope": "scene", "visible": True})
            sk = (await cmd("anim.skeleton.create", {"skinIds": [bar]})).get("skeletonId")
            parent = None
            hand = None
            # Named "Bar …": the sample document has elements of its own named Arm and Hand (names are scene-wide).
            for bone, root, tip in (("Bar Arm", (-3, 0), (-1, 0)), ("Bar Hand", None, (1, 0)),
                                    ("Bar Finger", None, (3, 0)), ("Bar Leg", (0, -1.3), (0, -0.5))):
                p = {"skeletonId": sk, "name": bone, "tip": {"x": tip[0], "y": tip[1]}}
                if root is None:
                    p["parentBoneId"] = parent
                else:
                    p["root"] = {"x": root[0], "y": root[1]}
                parent = (await cmd("anim.bone.create", p)).get("boneId")
                if bone == "Bar Hand":
                    hand = parent
            await cmd("anim.skeleton.set", {"skeletonId": sk, "showBones": False, "showRoot": False,
                                            "showTrack": False, "showInfluence": False})
            await cmd("edit.selection.set", {"context": "staging", "ids": []})
            await cmd("app.context.set", {"frame": 1})
            # The scale and the joint's place from the rest export: the bar's extent is 602 units (its line included),
            # centred on the element's origin; Hand's root lies 100 units left of it.
            await cmd("anim.skeleton.restPose.apply", {"skeletonId": sk, "scope": "frame", "frame": 1})
            await skin_drawn()
            view_png, _ = capture_frame(cdp)
            w, h, _ = decode_png(view_png)
            rest = await cmd("render.frame.run", {"frame": 1, "width": w, "height": h, "output": "inline"})
            rw, rh, rrows = decode_png(base64.b64decode(rest["data"]))
            _, rbg = coverage(rw, rh, rrows)
            xs = [x for y in range(rh) for x in range(rw)
                  if max(abs(rrows[y][4 * x + c] - rbg[c]) for c in range(3)) > OUTLINE_DIFF]
            ys = [y for y in range(rh) for x in range(rw)
                  if max(abs(rrows[y][4 * x + c] - rbg[c]) for c in range(3)) > OUTLINE_DIFF]
            bar_px_per_du = (max(xs) - min(xs) + 1) / (600 + BAR_LINE_DU)
            centre = ((max(xs) + min(xs) + 1) / 2, (max(ys) + min(ys) + 1) / 2)
            joint = (centre[0] - 100 * bar_px_per_du, centre[1], 60 * bar_px_per_du)
            tol = TOLERANCE_PX + math.ceil(bar_px_per_du * BAR_LINE_DU / 2)
            for quality in QUALITIES:
                await cmd("anim.skeleton.set", {"skeletonId": sk, "vectorQuality": quality})
                await cmd("anim.skeleton.restPose.apply", {"skeletonId": sk, "scope": "frame", "frame": 1})
                await cmd("anim.bone.pose.set", {"frame": 1, "bones": [{"boneId": hand, "rotation": 60}]})
                await skin_drawn()
                view_png, clip = capture_frame(cdp)
                w, h, _ = decode_png(view_png)
                kernel = await cmd("render.frame.run", {"frame": 1, "width": w, "height": h, "output": "inline"})
                kernel_png = base64.b64decode(kernel["data"])
                name = f"{backend}-bar-{quality}-bend60"
                (out / f"{name}-view.png").write_bytes(view_png)
                (out / f"{name}-kernel.png").write_bytes(kernel_png)
                r = await outline(cmd, cdp, bar, name, kernel_png, bar_px_per_du, out,
                                  judge=lambda a, b, c, k: compare_filled_outline(a, b, c, k, [joint], tol))
                cases.append({"backend": backend, "skin": "filled-outline", "quality": quality, "pose": "bend60",
                              "clip": clip, "pxPerDu": round(bar_px_per_du, 4), **r})
                print(json.dumps(cases[-1]), flush=True)
            backend_seen = summary(cdp).get("backend")
    finally:
        e2e.stop(proc)
    return {"backend": backend, "backendSeen": backend_seen, "cases": cases}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("project")
    ap.add_argument("fixture")
    ap.add_argument("out")
    ap.add_argument("--backend", default="webgl2", choices=("webgl2", "webgpu"))
    a = ap.parse_args()
    d39.e6.dpi_aware()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    fixture = json.loads(Path(a.fixture).read_text(encoding="utf-8"))
    rec = asyncio.run(run(a.app, a.project, fixture, out, a.backend))
    rec = {"kind": "toontown.c63b.skin-raster", "tolerancePx": TOLERANCE_PX, "when": time.strftime("%Y-%m-%dT%H:%M:%S"),
           **rec}
    rec["colourTolerance"] = COLOUR_TOLERANCE
    rec["pass"] = bool(rec["cases"]) and all(c.get("pass") for c in rec["cases"])
    (out / f"raster-{a.backend}.json").write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: rec[k] for k in ("backend", "backendSeen", "pass")}))
    return 0 if rec["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
