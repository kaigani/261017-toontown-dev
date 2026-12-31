"""M7 C7.2b (design note reviews/M7-design-effects-window.md §5.1, §6, §7.5; ruling G-30 conditions 3 and 7): what the
Camera view holds while the button is down against what it shows after the release, on pixels, with effects.

Usage: python scripts/c72b-held-views.py <toontown binary, absolute> <out dir> [--backend webgl2|webgpu] [--case NAME]
       [--fallback]
       python scripts/c72b-held-views.py --recheck <out dir>   (the judgements again from a run's captures)

Windows only: a real press, drag and release, the press held while the view is captured (a workstation receipt). Both
back ends unless one is named, each in an application of its own. The cases:

- `shadow …`: a Drop Shadow over two children at clearly different depths, dragged by its inside, a corner, a side and a
  slant handle. With the inside, each child's silhouette moves by its own distance on the screen (condition 3).
- `slider …`: a parameter's slider on the effect's page.
- `<tool> under <effect>`: a rectangle, a line or a brush stroke drawn on a child of the effect, and on a clip's mask.
- `first <tool> under <effect>`: the same on a child whose drawing is empty, so the press finds nothing of it in the view (ruling
  G-46 item 2), under a Blur, a Clipping, a Colour Transform and a Shake, which needs no tree of its own (G-52 item 1).
- `width of a <first|later> line <under effect|alone>, depth <z>` (ruling G-52 item 1): a rectangle with a pen of 40 on a drawing under a
  peg scaled unevenly, empty or with a line in it, at three depths. The element current before it stands at another depth and
  has nothing drawn, so nothing in the picture tells the view that its drawing's mapping is another one. The two patches are hidden:
  without an effect's tree the held ink lies over the view, as it has since M4, and what stands in front of the drawing would be
  judged in place of the width.
- `move under <effect>`: a child of the effect, and a clip's mask, moved with the Select tool.
- `particles …` (M7 C7.3b, design note 7 §4.4, §5): a swarm of leaves in a deep region. A peg above it, plain and mirrored, moved with the Select tool:
  each place by its own distance, as its depth has it. A slider on a Colour Transform over it, and a Drop Shadow of it by its inside.

Three captures of the view's own canvas a case (`inspect.screenshot`): before the press, held at the drag's end, and after
the release once the view rests. Judged, the largest difference in a channel:

- **held = released**: at every pixel, the handles and the selection's marks included, at most `HELD` levels. A
  brush stroke is fitted by its release (M4) and a shape's corners are joined by it, so an edge of these may stand up to
  one pixel aside: each picture's pixel lies in the range of the other's within one pixel of it (`outside`). A line that a mask may hide is shown over the view while it is held, 1 px thin in the
  accent colour, and goes at the release: its pixels are left out, and it must have been there. At most `TIPS` pixels of a
  picture may be further off, each on the ink's edge in both pictures: one antialiasing sample at the round end of a line (ruling G-53).
- **the width**: the ink changes as much of the view while it is held as when it is released, to less than half of what one pixel of width is. The held ink
  made one pixel wider, and one pixel thinner, must each fail it: the edge's allowance alone would let them through.
- **moved**: the control. The picture before, which is what a view shows that holds nothing, must fail the same judgement.
- **one map for both children** (the shadow's inside): the far child's silhouette moved by the near child's distance must
  fail it too, and moved by its own distance it must not.

With `--fallback` (a build with the diagnostics; §7.4, ruling G-47 item 4) the window has no room for a scope's image, so it shows
the final renderer's picture, and the cases are those of `FALLBACK`. A slider held on the page: the label says "updating" while
it moves and only the reason once the picture is of the value held, which the same judgement then compares with the released one. A
gesture on the canvas keeps the last picture, and the label says "not updated while you drag".

Receipts: `rows.json`, `manifest.json` (kind `toontown.c72b.held-views`), the captures. Exit 0 when every row holds.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def _load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


views = _load("c72bviews", "c72b-effect-views.py")
e6, e2e, c42, rc, image, spread = views.e6, views.e2e, views.c42, views.rc, views.image, views.spread

from mcp import ClientSession  # noqa: E402
from mcp.types import ListRootsResult, Root  # noqa: E402

VIEW = "cameraView"
HELD = 2
TIPS = 2
#: The thin line's colour (`input.ts` `ACCENT`) and how near a pixel lies to it to count as it.
ACCENT = (32, 128, 255)
SHADE = "#203050FF"
#: Seconds the press is held at the drag's end: the capture is taken in them.
HOLD = 2.6

SCOPES = {
    "colour": ("colourTransform", {"multAlpha": 0.5, "multRed": 0.8, "addRed": 40, "flatten": False}),
    "flatten": ("colourTransform", {"multAlpha": 0.5, "addBlue": 60, "flatten": True}),
    "blur": ("blur", {"radius": 18}),
    "clip": ("clipping", {}),
    "shadow": ("dropShadow", {"colour": SHADE, "opacity": 70}),
    "shake": ("shake", {"axis": "xy", "amplitude": 0.5, "waveTime": 8}),
}
DEPTHS = (-6, 0, 3)


def case_list() -> dict:
    """name -> what is dragged."""
    out: dict = {f"shadow {part}": {"kind": "shadow", "part": part} for part in ("inside", "corner", "side", "skew")}
    for name, ty, start, param, to in (
        ("blur radius", "blur", {"radius": 10}, "radius", 0.45),
        ("shadow opacity", "dropShadow", {"colour": SHADE, "opacity": 100}, "opacity", 0.3),
        ("colour multiply", "colourTransform", {"multRed": 1.0}, "multRed", 0.2),
        ("flatten alpha", "colourTransform", {"multAlpha": 1.0, "flatten": True}, "multAlpha", 0.35),
        ("shadow offset", "dropShadow", {"colour": SHADE, "opacity": 80}, "transform.x", 0.54),
        ("shadow scale", "dropShadow", {"colour": SHADE, "opacity": 80}, "transform.scaleY", 0.66),
        ("shadow skew", "dropShadow", {"colour": SHADE, "opacity": 80}, "transform.skew", 0.6),
        ("shake amplitude", "shake", {"axis": "xy", "amplitude": 0.0, "waveTime": 8}, "amplitude", 0.2),
    ):
        out[f"slider {name}"] = {"kind": "slider", "type": ty, "start": start, "param": param, "to": to}
    for scope in SCOPES:
        for tool in ("rectangle", "line", "brush"):
            out[f"{tool} under {scope}"] = {"kind": "tool", "tool": tool, "scope": scope, "on": "near"}
        out[f"move under {scope}"] = {"kind": "move", "scope": scope, "on": "near"}
    for scope in ("blur", "clip", "colour", "shake"):
        for tool in ("rectangle", "brush"):
            out[f"first {tool} under {scope}"] = {"kind": "tool", "tool": tool, "scope": scope, "on": "fresh"}
            if scope == "shake":
                out[f"first {tool} under {scope}"]["pen"] = 40
    for scope in (None, *(x for x in SCOPES if x != "flatten")):
        for z in DEPTHS:
            for line in ("first", "later"):
                out[f"width of a {line} line {f'under {scope}' if scope else 'alone'}, depth {z}"] = {
                    "kind": "tool", "tool": "rectangle", "scope": scope, "on": "pulled", "z": z, "later": line == "later", "pen": 40}
    for name, scale in (("a peg", {"x": 1, "y": 1}), ("a mirrored peg", {"x": -0.8, "y": 1.1})):
        out[f"particles under {name}"] = {"kind": "move", "scope": None, "on": "swarm", "scale": scale}
    out["particles, slider flatten alpha"] = {"kind": "slider", "type": "colourTransform", "start": {"multAlpha": 1.0, "flatten": True},
                                              "param": "multAlpha", "to": 0.35, "on": "swarm"}
    out["particles, slider colour multiply"] = {"kind": "slider", "type": "colourTransform", "start": {"multRed": 1.0}, "param": "multRed", "to": 0.2, "on": "swarm"}
    out["particles, shadow inside"] = {"kind": "shadow", "part": "inside", "on": "swarm"}
    out["rectangle on the mask"] = {"kind": "tool", "tool": "rectangle", "scope": "clip", "on": "mask"}
    out["move of the mask"] = {"kind": "move", "scope": "clip", "on": "mask"}
    return out


#: The cases of `--fallback`: three values held on the page, each behind a scope, and one gesture on the canvas.
FALLBACK = ("slider blur radius", "slider flatten alpha", "slider shadow offset", "shadow inside")


def silhouettes(px, colour, levels: int = 3):
    """The bounds of the near (left) and the far (right) patch of one flat colour; None when there are not two."""
    import numpy as np
    at = np.abs(px - np.array(colour)).max(axis=2) <= levels
    cols = np.flatnonzero(at.sum(axis=0) > 20)
    if len(cols) < 40:
        return None
    gaps = np.diff(cols)
    k = int(gaps.argmax())
    if gaps[k] < 8:
        return None
    out = {}
    for side, (a, b) in (("near", (cols[0], cols[k])), ("far", (cols[k + 1], cols[-1]))):
        rows = np.flatnonzero(at[:, a:b + 1].sum(axis=1) > 20)
        out[side] = [int(a), int(rows[0]), int(b), int(rows[-1])]
    return out


def outside(a, b):
    """How far each pixel of either picture lies outside what the other shows within one pixel of it."""
    import numpy as np

    def one(p, q):
        pad = np.pad(q, ((1, 1), (1, 1), (0, 0)), mode="edge")
        h, w = q.shape[:2]
        near = np.stack([pad[1 + y:1 + y + h, 1 + x:1 + x + w] for y in (-1, 0, 1) for x in (-1, 0, 1)])
        return np.maximum(near.min(axis=0) - p, p - near.max(axis=0)).max(axis=2)

    return np.maximum(0, np.maximum(one(a, b), one(b, a)))


def edge(px):
    """Where a picture is not flat within one pixel: of what the ink changed, the ink's edge."""
    import numpy as np
    pad = np.pad(px, ((1, 1), (1, 1), (0, 0)), mode="edge")
    h, w = px.shape[:2]
    near = np.stack([pad[1 + y:1 + y + h, 1 + x:1 + x + w] for y in (-1, 0, 1) for x in (-1, 0, 1)])
    return (near.max(axis=0) - near.min(axis=0)).max(axis=2) > HELD


def changed(px, before, by: int = 0):
    """How much each pixel differs from the picture before; `by` 1 and -1: of ink one pixel wider and one thinner."""
    import numpy as np
    at = np.abs(px - before).sum(axis=2).astype(float)
    if by:
        pick = np.maximum if by > 0 else np.minimum
        for axis in (0, 1):
            at = pick(at, np.roll(at, 1, axis=axis))
    return at


def judge(row: dict, out: Path) -> dict:
    import numpy as np
    cap = {k: image((out / f"{row['file']}-{k}.png").read_bytes()) for k in ("before", "held", "released")}
    differ = outside if row.get("edges") else lambda a, b: np.abs(a - b).max(axis=2)
    plain = np.abs(cap["held"] - cap["released"]).max(axis=2)
    off = differ(cap["held"], cap["released"])
    keep = np.ones(off.shape, dtype=bool)
    row["judged"] = "every pixel"
    if row.get("way"):
        # The thin line: where the held picture is the released one with the line's colour laid over it, by any share.
        to = np.array(ACCENT) - cap["released"]
        by = cap["held"] - cap["released"]
        share = np.clip((by * to).sum(axis=2) / np.maximum((to * to).sum(axis=2), 1), 0, 1)
        rest = np.abs(by - share[..., None] * to).max(axis=2)
        line = (rest <= HELD) & (share > 0.02)
        row["wayPixels"] = int((line & (plain > 8)).sum())
        keep &= ~spread(line & (plain > 0), 1)
        row["judged"] = "every pixel but the thin line's"
    if row.get("edges"):
        # A stroke's edge may stand a part of a pixel aside: the release fits the curve (M4).
        row["judged"] += ", an edge to one pixel"
        tips = (off > HELD) & keep & edge(cap["held"] - cap["before"]) & edge(cap["released"] - cap["before"])
        if 0 < tips.sum() <= TIPS and not ((off > HELD) & keep & ~tips).any():
            row["tips"] = [int(v) for v in off[tips]]
            row["judged"] += f", {len(row['tips'])} pixel(s) of the ink's edge apart (one sample at a round end)"
            keep &= ~tips
        # The width: the sum of what the ink changed, against that of ink a pixel wider and a pixel thinner.
        sums = {k: float(changed(cap[p], cap["before"], by)[keep].sum())
                for k, p, by in (("released", "released", 0), ("held", "held", 0), ("wide", "held", 1), ("thin", "held", -1),
                                 ("up", "released", 1), ("down", "released", -1))}
        half = min(sums["up"] - sums["released"], sums["released"] - sums["down"]) / 2
        row["width"] = {k: round((sums[k] - sums["released"]) / max(2 * half, 1), 3) for k in ("held", "wide", "thin")}
        row["widthOk"] = abs(row["width"]["held"]) < 0.5 and row["width"]["wide"] >= 0.5 and row["width"]["thin"] <= -0.5
    got = off[keep]
    row["pixels"], row["worst"], row["over"] = int(got.size), int(got.max()), int((got > HELD).sum())
    row["worstAnywhere"] = int(plain.max())
    control = differ(cap["before"], cap["released"])[keep]
    row["controlWorst"], row["controlOver"] = int(control.max()), int((control > HELD).sum())
    row["ok"] = (row["worst"] <= HELD and row["pixels"] > 5000 and row["controlWorst"] > 8 and row["controlOver"] > 200
                 and (not row.get("way") or row["wayPixels"] > 20) and row.get("widthOk", True))
    if row.get("shade"):
        # Each child's silhouette with its way on the screen, and the picture that one map for both would give: the far
        # one moved as the near one is. The near child stands left of the far one, with a gap between them.
        shade = row["shade"]
        was, now = (silhouettes(cap[k], shade) for k in ("before", "held"))
        if was is None or now is None:
            row["ok"], row["oneMap"] = False, "no two silhouettes"
            return row
        way = {side: [now[side][0] - was[side][0], now[side][1] - was[side][1]] for side in ("near", "far")}
        row["ways"] = way
        # The far silhouette where it was, moved by each child's way, against the held one; the handles' lines and the
        # pixels along the edge, which a whole number of pixels may miss, left out.
        x0, y0, x1, y1 = was["far"]
        cut = (now["near"][2] + now["far"][0]) // 2
        want = cap["held"]
        held = np.abs(want - np.array(shade)).max(axis=2) <= 3
        held[:, :cut] = False
        marks = spread((np.abs(want - np.array(shade)).max(axis=2) > 3) & (np.abs(want - np.array(row["ground"])).max(axis=2) > 3), 1)
        off_by = {}
        for side, (dx, dy) in way.items():
            put = np.zeros_like(held)
            put[max(0, y0 + dy):y1 + dy + 1, max(0, x0 + dx):x1 + dx + 1] = True
            rim = spread(put, 1) & spread(~put, 1)
            off_by[side] = int(((put != held) & ~marks & ~rim).sum())
        row["oneMap"] = off_by
        row["oneMapFails"] = off_by["far"] <= 40 and off_by["near"] > 400
        row["ok"] = row["ok"] and row["oneMapFails"]
    return row


async def session_run(endpoint: str, token: str, run, out: Path, backend: str, only: str | None, port: int, fallback: bool) -> list:
    rows: list = []
    async with contextlib.AsyncExitStack() as stack:
        client = await stack.enter_async_context(
            e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {token}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(endpoint, http_client=client))

        async def roots(_ctx):
            return ListRootsResult(roots=[Root(uri=out.resolve().as_uri())])

        s = await stack.enter_async_context(ClientSession(streams[0], streams[1], list_roots_callback=roots))
        await s.initialize()
        await e2e.gui_tree(s, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the attached GUI is up")
        page = _load("c43d39held", "c43-d39-bindings.py").Cdp(port)

        async def res(cid, params=None):
            env = await rc(s, cid, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{cid}: {json.dumps(env)[:500]}")
            return env.get("result") or {}

        await res("project.create", {"name": "HeldViews", "onUnsaved": "fail"})
        pal = (await res("colour.palette.list"))["palettes"][0]["id"]

        async def colour(name: str, rgba: str) -> str:
            return (await res("colour.swatch.create", {"paletteId": pal, "name": name, "kind": "solid", "value": {"rgba": rgba}}))["colourId"]

        sheet, red, green, ink = [await colour(*c) for c in (("sheet", "#F0E8D0FF"), ("near", "#C04020FF"), ("far", "#20A060FF"), ("ink", "#602080FF"))]
        await res("colour.current.set", {"colourId": ink})

        async def element(name: str, box: tuple, fill: str | None, z: float) -> str:
            el = (await res("element.create", {"type": "drawing", "name": name}))["elementIds"][0]
            await res("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            if fill is None:
                # An empty drawing: only its place.
                await res("anim.transform.set", {"nodeIds": [el], "target": "static", "position": {"z": z}})
                return el
            made = await res("draw.rectangle.add", {"elementId": el, "frame": 1, "from": {"x": box[0], "y": box[1]}, "to": {"x": box[2], "y": box[3]}, "layer": "new", "thickness": 4})
            await res("colour.paint.apply", {"objectIds": made["zoneIds"], "colourId": fill})
            if z:
                await res("anim.transform.set", {"nodeIds": [el], "target": "static", "position": {"z": z}})
            return el

        # The sheet behind everything, the far child and its shadow too; the children each in their half of the view; the mask over a part of the near one.
        back = await element("Sheet", (-2400, -1600, 2400, 1600), sheet, -8)
        # The fresh one has no drawing: its box is where the tools go, across the mask's right edge.
        boxes = {"near": (-260, -120, -60, 80), "far": (90, -120, 330, 100), "mask": (-300, -160, -110, 40), "fresh": (-250, -80, -70, 100)}
        ids = {"near": await element("Near", boxes["near"], red, 3), "far": await element("Far", boxes["far"], green, -4)}
        ids["mask"] = await element("Mask", boxes["mask"], red, 0)
        ids["fresh"] = await element("Fresh", boxes["fresh"], None, 4)
        # The pulled one: empty, under a peg scaled unevenly. The other peg, with nothing under it, stands at another depth.
        boxes["pulled"] = (-170, -130, 30, 130)
        ids["pulled"] = await element("Pulled", boxes["pulled"], None, 0)
        for name, at in (("pull", {"scale": {"x": 1.5, "y": 0.6}}), ("aside", {"position": {"z": -12}})):
            ids[name] = (await res("element.create", {"type": "peg", "name": name}))["elementIds"][0]
            await res("anim.transform.set", {"nodeIds": [ids[name]], "target": "static", **at})
        await res("element.parent.set", {"elementIds": [ids["pulled"]], "parentId": ids["pull"]})
        hide = lambda on: res("element.visibility.set", {"elementIds": [ids["mask"]], "scope": "scene", "visible": on})  # noqa: E731
        await hide(False)
        pen = (await res("tool.pen.list"))["currentBrushPenId"]
        nib = lambda size: res("tool.pen.set", {"penId": pen, "minSize": size, "maxSize": size, "smoothness": 0})  # noqa: E731
        await nib(16)
        for panel in (VIEW, "properties"):
            await res("window.panel.set", {"panelId": panel, "visible": True, "floating": False, "focus": True})
        await res("view.active.set", {"viewId": VIEW})
        await asyncio.sleep(1.5)

        async def summary() -> dict:
            node = c42.find(((await e2e.tree(s)).get("result") or {}).get("root") or {}, lambda n: n.get("id") == f"{VIEW}.canvas") or {}
            try:
                return json.loads(node.get("value") or "{}")
            except json.JSONDecodeError:
                return {}

        async def capture() -> bytes:
            png = c42.png_of(await rc(s, "inspect.screenshot", {"target": VIEW}))
            if not png:
                raise RuntimeError("no capture of the Camera view")
            return png

        async def rest() -> bytes:
            """The view's own pixels, once two captures in a row are the same."""
            last = b""
            for _ in range(40):
                png = await capture()
                if png == last:
                    return png
                last = png
                await asyncio.sleep(0.35)
            raise RuntimeError("the Camera view did not settle")

        def rect(ident: str) -> dict:
            got = page.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); if (!e) return null;"
                          " const b = e.getBoundingClientRect(); return {x: b.x, y: b.y, w: b.width, h: b.height, dpr: window.devicePixelRatio || 1}; })()"
                          % json.dumps(ident))
            if not got:
                raise RuntimeError(f"no {ident}")
            return got

        def slider(ident: str, to: float) -> list:
            got = page.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); if (!e) return null;"
                          " e.scrollIntoView({block: 'center', inline: 'nearest'}); const b = e.getBoundingClientRect();"
                          " const at = (p) => b.x + 8 + p * (b.width - 16), y = b.y + b.height / 2;"
                          " const x = at((Number(e.value) - Number(e.min)) / (Number(e.max) - Number(e.min)));"
                          " return {x, y, to: at(%f), dpr: window.devicePixelRatio || 1, top: document.elementFromPoint(x, y) === e}; })()" % (json.dumps(ident), to))
            if not got or not got["top"]:
                raise RuntimeError(f"the slider {ident} is absent or covered: {got}")
            k = got["dpr"]
            return [((got["x"] + (got["to"] - got["x"]) * i / 10) * k, got["y"] * k) for i in range(11)]

        async def effect(ty: str, params: dict, children: list) -> str:
            fx = (await res("fx.create", {"type": ty, "childIds": children, "startFrame": 1, "duration": 24, "params": params}))["effectIds"][0]
            if ty == "clipping":
                await res("fx.paramElement.add", {"effectId": fx, "slot": "mask", "elementIds": [ids["mask"]]})
                await hide(True)
            return fx

        async def swarm(scale: dict) -> None:
            """Leaves from the near edge of a deep region to its far one, and the near patch, under a peg."""
            own = (await res("fx.create", {"type": "natureParticles", "name": "Swarm", "startFrame": 1,
                                           "blocks": [{"type": "snow", "seed": 1234, "static": {"duration": 24}}]}))["effectIds"][0]
            blk = (await res("fx.block.get", {"effectId": own, "frame": 1}))["id"]
            await res("fx.preset.apply", {"presetId": "builtin.snow.leaves", "effectId": own, "blockId": blk})
            await res("fx.block.set", {"blockId": blk, "values": {"duration": 24}})
            peg = (await res("element.create", {"type": "peg", "name": "Over"}))["elementIds"][0]
            await res("anim.transform.set", {"nodeIds": [peg], "target": "static", "scale": scale})
            await res("element.parent.set", {"elementIds": [own, ids["near"]], "parentId": peg})
            ids.update(swarm=own, over=peg)

        async def position() -> int:
            return (await res("edit.history.get", {}))["position"]

        framed: list = []

        async def case(label: str, spec: dict) -> None:
            start = await position()
            kind = spec["kind"]
            await res("edit.selection.set", {"context": "staging", "ids": []})
            both = [ids["near"], ids["far"]]
            name = f"{backend}-{label.replace(' ', '-')}"
            row = {"name": f"{label} ({backend})", "file": name, "kind": kind}
            if spec.get("on") == "swarm":
                await swarm(spec.get("scale", {"x": 1, "y": 1}))
                both = [ids["swarm"]]
            if kind == "shadow":
                fx = await effect("dropShadow", {"colour": SHADE, "opacity": 100, "hideElements": spec["part"] == "inside"}, both)
                await res("app.context.set", {"elementId": fx, "frame": 4})
                await res("anim.tool.set", {"tool": "transform"})
            elif kind == "slider":
                fx = await effect(spec["type"], spec["start"], both)
                await res("app.context.set", {"elementId": fx, "frame": 4})
                await res("tool.active.set", {"toolId": "grabber"})
                page.js("document.querySelector('[data-tt-id=\"properties.page.element\"]').click()")
            else:
                await nib(spec.get("pen", 16))
                if spec["on"] == "pulled":
                    await res("element.visibility.set", {"elementIds": both, "scope": "scene", "visible": False})
                    await res("anim.transform.set", {"nodeIds": [ids["pulled"]], "target": "static", "position": {"z": spec["z"]}})
                    if spec["later"]:
                        await res("draw.rectangle.add", {"elementId": ids["pulled"], "frame": 4, "from": {"x": -120, "y": -60}, "to": {"x": -20, "y": 40},
                                                         "layer": "new", "thickness": 8})
                more = {"fresh": ["fresh"], "pulled": ["pull"]}.get(spec["on"], [])
                if spec["scope"]:
                    await effect(*SCOPES[spec["scope"]], both + [ids[x] for x in more])
                if "pen" in spec:
                    await res("app.context.set", {"elementId": ids["aside"], "frame": 4})
                    await asyncio.sleep(0.6)
                # A swarm is pressed on the patch beside it, under the peg that is selected.
                pressed, moved = ("near", "over") if spec["on"] == "swarm" else (spec["on"], spec["on"])
                await res("app.context.set", {"elementId": ids[pressed], "frame": 4})
                if kind == "tool":
                    await res("tool.active.set", {"toolId": spec["tool"]})
                else:
                    await res("edit.selection.set", {"context": "staging", "ids": [ids[moved]]})
                    # Select moves the static place, so there is no path: a path's keyframe marks follow at the release (M6
                    # C6.1b), and these rows are about effects.
                    await res("anim.tool.set", {"tool": "select"})
            canvas = rect(f"{VIEW}.canvas")
            if not framed:
                # The whole camera frame in the view, so the children's handles and outlines are inside it.
                await res("view.transform.reset", {"viewId": VIEW})
                await asyncio.sleep(0.8)
                (x0, y0), (x1, y1) = (await summary())["cameraFrame"]
                await res("view.zoom.set", {"viewId": VIEW, "zoom": 0.94 * min(canvas["w"] / (x1 - x0), canvas["h"] / (y1 - y0))})
                framed.append(True)
            await asyncio.sleep(0.8)
            k = canvas["dpr"]
            client = lambda pts: [((canvas["x"] + x) * k, (canvas["y"] + y) * k) for x, y in pts]  # noqa: E731
            run_to = lambda a, by: [(a[0] + by[0] * i / 12, a[1] + by[1] * i / 12) for i in range(13)]  # noqa: E731
            seen = await summary()
            if kind == "shadow":
                handles = (seen.get("shadow") or {}).get("handles") or []
                want = {"corner": ("corner", 1), "side": ("side", 1), "skew": ("skew", 0)}.get(spec["part"])
                if want:
                    at = next((h["at"] for h in handles if (h["kind"], h["index"]) == want), None)
                    by = {"corner": (34, -22), "side": (40, 5), "skew": (36, 3)}[spec["part"]]
                else:
                    cs = [h["at"] for h in handles if h["kind"] == "corner"]
                    at = [sum(c[i] for c in cs) / len(cs) for i in (0, 1)] if cs else None
                    by = (46, 30)
                if at is None:
                    raise RuntimeError(f"{label}: the shadow's handles are not shown: {seen.get('shadow')}")
                path = client(run_to(at, by))
            elif kind == "slider":
                path = slider(f"properties.effect.{spec['param']}.slider", spec["to"])
            else:
                m = (await res("draw.viewMapping.get", {"view": VIEW}))["drawingToView"]
                b = boxes[pressed]
                centre = c42.apply(m, (b[0] + b[2]) / 2, (b[1] + b[3]) / 2)
                if kind == "move":
                    path = client(run_to(centre, (30, -18)))
                else:
                    a, z = c42.apply(m, b[0] + 30, b[1] - 20), c42.apply(m, b[2] + 16, b[3] - 40)
                    bend = 26 if spec["tool"] == "brush" else 0
                    path = client([(a[0] + (z[0] - a[0]) * i / 12, a[1] + (z[1] - a[1]) * i / 12 - bend * (1 - (i / 6 - 1) ** 2)) for i in range(13)])
                    row["way"], row["edges"] = spec["scope"] == "clip", True
            (out / f"{name}-before.png").write_bytes(await rest())
            before = await position()
            if fallback:
                # Every text the label has while the button is down, frame by frame.
                page.js("(() => { const seen = window.__ttLabels = []; window.__ttWatch = true; const look = () => {"
                        " const e = document.querySelector('[data-tt-id=\"%s.effectsNotice\"]'); const now = e ? e.textContent : null;"
                        " if (seen.at(-1) !== now) seen.push(now); if (window.__ttWatch) requestAnimationFrame(look); }; look(); })()" % VIEW)
            times: dict = {}
            th = threading.Thread(target=e6.os_drag, args=(e2e.APP_PID["pid"], path, 0.6, HOLD, times))
            th.start()
            held = None
            while th.is_alive() and "error" not in times:
                if held is None and "press" in times and time.monotonic() - times["press"] > 0.6 + 1.0:
                    png = await capture()
                    held = png if "release" not in times else None
                    row["effects"] = (await summary()).get("effects") if "release" not in times else None
                    if fallback:
                        labels = page.js("(() => { window.__ttWatch = false; return window.__ttLabels; })()")
                await asyncio.sleep(0.05)
            th.join()
            if held is None:
                raise RuntimeError(f"{row['name']}: no capture while the press was held: {times}")
            (out / f"{name}-held.png").write_bytes(held)
            t0 = time.monotonic()
            while time.monotonic() - t0 < 15.0 and await position() == before:
                await asyncio.sleep(0.1)
            row["steps"] = await position() - before
            await asyncio.sleep(0.5)
            (out / f"{name}-released.png").write_bytes(await rest())
            after = await summary()
            row["backend"], row["lastError"] = after.get("backend"), after.get("lastError")
            if kind == "shadow" and spec["part"] == "inside":
                row["shade"] = None if spec.get("on") == "swarm" else list(bytes.fromhex(SHADE[1:7]))
                row["ground"] = list(bytes.fromhex("F0E8D0"))
            if fallback:
                row["labels"] = labels
                gesture, said = kind == "shadow", (row["effects"] or {}).get("label") or ""
                if gesture:
                    # The picture stays and only the handles move, so it is not the released one.
                    row.update(judged="the label", worst=0, over=0, worstAnywhere=0, controlWorst=0, controlOver=0,
                               ok="not updated while you drag" in said)
                else:
                    judge(row, out)
                    row["ok"] = row["ok"] and any(", updating:" in (x or "") for x in labels)
                rows.append(row)
                run.check(row["steps"] == 1, f"{row['name']}: the release made one step", row["steps"])
                run.check((row["effects"] or {}).get("shows") == "picture", f"{row['name']}: the final renderer's picture", row["effects"])
                run.check(gesture or ("updat" not in said and said != ""), f"{row['name']}: at rest under the button, the reason alone", said)
                run.check(gesture or not any("not updated" in (x or "") for x in labels), f"{row['name']}: never 'not updated'", labels)
                run.check(row["ok"], row["name"], {x: row.get(x) for x in ("worst", "over", "controlWorst", "labels")})
                for _ in range(await position() - start):
                    await res("edit.undo", {})
                return
            rows.append(judge(row, out))
            run.check(row["steps"] == 1, f"{row['name']}: the release made one step", row["steps"])
            run.check(row["backend"] == backend and not row["lastError"], f"{row['name']}: drawn by that back end, no error", [row["backend"], row["lastError"]])
            if spec.get("scope", "") not in (None, "shake"):
                run.check((row["effects"] or {}).get("shows") == "tree", f"{row['name']}: the view draws the effects itself", row["effects"])
            run.check(row["ok"], row["name"], {x: row.get(x) for x in ("worst", "over", "width", "tips", "judged", "controlWorst", "oneMap", "ways", "wayPixels")})
            for _ in range(await position() - start):
                await res("edit.undo", {})

        for label, spec in case_list().items():
            if (only is not None and only not in label) or (fallback and label not in FALLBACK):
                continue
            try:
                await case(label, spec)
            except Exception as ex:  # noqa: BLE001 - a case that did not run is a failure with its reason
                run.check(False, f"{label} ({backend}) ran", repr(ex))
                while (await res("edit.history.get", {}))["position"] > 0 and (await res("fx.list", {})).get("effects"):
                    await res("edit.undo", {})
        del back
    return rows


def one(app: str, out: Path, backend: str, run, only: str | None, fallback: bool) -> list:
    user = Path(tempfile.mkdtemp(prefix="tt-c72b-held-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    port = 9241 if backend == "webgl2" else 9242
    env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={port}",
           "WEBVIEW2_USER_DATA_FOLDER": str(user / "webview2")}
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                                 "--canvas-backend", backend, *(["--canvas-effect-bytes", "0"] if fallback else [])], stdout=log, stderr=subprocess.STDOUT, env=env)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            return asyncio.run(session_run(d["endpoint"], d["token"], run, out, backend, only, port, fallback))
        finally:
            e2e.stop(proc)


def show(rows: list) -> None:
    for r in rows:
        extra = f", one map {r['oneMap']} for ways {r.get('ways')}" if "oneMap" in r else ""
        print(f"{'ok   ' if r['ok'] else 'FAIL '}{r['name']}: {r['judged']}: worst {r['worst']} ({r['over']} px over {HELD}; "
              f"{r['worstAnywhere']} anywhere), control {r['controlWorst']} ({r['controlOver']} px){extra}")


def main() -> int:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--recheck":
        out = Path(args[1])
        rows = [judge(r, out) for r in json.loads((out / "rows.json").read_text(encoding="utf-8"))]
        show(rows)
        return 0 if rows and all(r["ok"] for r in rows) else 1
    backends, only = ["webgl2", "webgpu"], None
    fallback = "--fallback" in args
    args = [a for a in args if a != "--fallback"]
    if "--backend" in args:
        i = args.index("--backend")
        backends = args[i + 1:i + 2]
        del args[i:i + 2]
    if "--case" in args:
        i = args.index("--case")
        only = args[i + 1]
        del args[i:i + 2]
    if len(args) != 2 or not backends or any(b not in ("webgl2", "webgpu") for b in backends) or sys.platform != "win32":
        print(__doc__)
        return 2
    e6.dpi_aware()
    app, out = args[0], Path(args[1]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    run = e2e.Run(out)
    rows: list = []
    started = time.monotonic()
    for backend in backends:
        try:
            rows += one(app, out, backend, run, only, fallback)
        except BaseException as ex:  # noqa: BLE001 - reported as a failure with its text
            while isinstance(ex, BaseExceptionGroup):
                ex = ex.exceptions[0]
            run.check(False, f"the {backend} session ran", repr(ex))
    want = len(backends) * len([c for c in case_list() if (only is None or only in c) and (not fallback or c in FALLBACK)])
    run.check(len(rows) == want, f"{want} rows ran", len(rows))
    manifest = {"kind": "toontown.c72b.held-views", "platform": sys.platform, "backends": backends, "fallback": fallback, "bound": HELD,
                "seconds": round(time.monotonic() - started, 1), "rows": len(rows), "failures": run.failures}
    (out / "rows.json").write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    show(rows)
    print(json.dumps({k: v for k, v in manifest.items() if k != "failures"}, indent=1), len(run.failures), "failures")
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
