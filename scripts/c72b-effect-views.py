"""M7 C7.2b (design note reviews/M7-design-effects-window.md §7.3, ruling G-30 condition 6): the Camera view's picture
with effects against the final renderer's, on pixels.

Usage: python scripts/c72b-effect-views.py <toontown binary, absolute> <out dir> [--backend webgl2|webgpu] [--case NAME]
       ... --fallback   (the view may hold no image of an effect: it shows the final renderer's picture, §7.4)
       python scripts/c72b-effect-views.py --recheck <out dir>   (the judgements again from a run's captures)

The scene: a pale sheet under everything; over it, under the effect, an opaque square, a half-clear one across it, a
gradient and brush strokes. Each effect alone and all of them nested, at three sizes of the camera frame in the view
(640, 960 and 2,560 device pixels wide, the last one cut by the view), antialiasing off as the view is by default, and
on. The view is zoomed and panned until the camera frame's corner lies on a whole device pixel and its width is a whole
number of them, so `render.frame.run` at that width is the same raster; the view's capture is its own canvas
(`inspect.screenshot`).

Judged, the largest difference in a channel, at the pixels both pictures have, the camera frame's outline left out:

- a colour, a shake, a clip, a flatten, a shadow: inside shapes, 3 px and more from any edge of the final picture;
- a blur with antialiasing off, as a view is by default: at every pixel, against the final renderer's kernel run here on
  the view's own picture of the shapes without the blur. Such a view places each edge on a whole pixel, up to half a
  pixel from where it is, so a comparison with the final picture would judge that. What the two differ by is reported.
- a blur with antialiasing on: against the final picture, at every pixel from a radius of 8 device pixels on, inside
  shapes below it.

The bounds are `BOUNDS` and, for a blur, `KERNEL_BOUND` and `blur_bound` by its radius in device pixels (the note's §7.3).
With `--fallback` the window is started with no room for a scope's image (`--canvas-effect-bytes 0`). A view whose effects
need one shows the final renderer's picture with its label, judged at every pixel above the label by `FALLBACK_BOUND`; the others draw
themselves, without a label, judged as above.

Controls that must fail, each judged as its case is: the same view against the picture without the effect, a blur against
half its radius, a shadow against one without its opacity.

Receipts: `rows.json`, `manifest.json` (kind `toontown.c72b.effect-views`), the captures. Exit 0 when every row holds and
every control fails.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import io
import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def _load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


e6 = _load("c43e6", "c43-e6-coexistence.py")
e2e, c42 = e6.e2e, e6.c42
rc = e2e.run_cmd

from mcp import ClientSession  # noqa: E402
from mcp.types import ListRootsResult, Root  # noqa: E402

VIEW = "cameraView"
#: The camera frame's width in device pixels.
WIDTHS = (640, 960, 2560)
#: The camera frame's outline, and the pixels it is smoothed over.
BORDER = 3
#: Pixels this near an edge of the final picture are not inside a shape.
EDGE = 3
#: An edge: two neighbours further apart than this in a channel.
STEP = 3
#: The rectangles' outline. A view without antialiasing (M4) draws no pixel of a line narrower than one that covers no
#: pixel's centre, so a hairline would judge that and not the blur: at 640 px this is 4 pixels wide.
OUTLINE = 6
BOUNDS = {"plain": 2, "colour": 3, "shake": 3, "clip": 3, "flatten": 4, "shadow": 4, "nested": 4}


#: The final renderer's picture in the view against the same renderer's file: the camera frame lies on whole pixels
#: within a fiftieth of one, which moves an edge by that much. (6 at the first run, whose worst was 1 and whose blur of
#: 1 px differed from its control by exactly 6: a bound of 2 tells those apart.)
FALLBACK_BOUND = 2
LABEL = "Effects shown from the final render: they need more memory than this view may use."


#: A blur against the kernel on the view's own shapes: below a radius of 2 device pixels, and from there on.
KERNEL_BOUND = (6, 4)
#: The direction of the blurs along a line, degrees.
ANGLE = 30


def blur_bound(radius_px: float, line: bool) -> int:
    """The note's table (§7.3): levels an antialiased view's pixel may differ by from the final picture. An edge along
    the direction of a line blur stays as sharp as it is."""
    if radius_px < 8:
        return 3
    if line:
        return 18 if radius_px < 14 else 14 if radius_px < 30 else 8 if radius_px < 100 else 5
    return 9 if radius_px < 14 else 7 if radius_px < 30 else 4


def blurred(px, radius: float, line: bool):
    """`px` through the final renderer's kernel (crates/render/src/scope.rs, `Kernel`), written here apart from it and
    from the views'; and how far a colour travels along x and y."""
    import math
    import numpy as np
    src = px.astype(np.float64)
    if not line:
        want, k = (radius / 3) ** 2 / 3, 0
        while (k + 1) * (k + 2) / 3 <= want:
            k += 1
        end = (want * (2 * k + 1) - k * (k + 1) * (2 * k + 1) / 3) / (2 * ((k + 1) ** 2 - want))
        end = math.floor(min(256.0, max(0.0, end * 256 + 0.5))) / 256
        for axis in (1, 1, 1, 0, 0, 0):
            total = src.copy()
            for t in range(1, k + 2):
                total += (1 if t <= k else end) * (np.roll(src, t, axis) + np.roll(src, -t, axis))
            src = total / (2 * k + 1 + 2 * end)
        return src, (3 * (k + 1), 3 * (k + 1))
    if radius <= 1:
        return src, (0, 0)
    dx, dy = math.cos(math.radians(ANGLE)), -math.sin(math.radians(ANGLE))
    half = (radius - 1) / 2
    whole = math.floor(half)
    taps: dict = {}
    for t in range(-(whole + 1), whole + 2):
        weight = half - whole if abs(t) > whole else 1.0
        x, y = t * dx, t * dy
        x0, y0 = math.floor(x), math.floor(y)
        for ox, wx in ((0, 1 - x + x0), (1, x - x0)):
            for oy, wy in ((0, 1 - y + y0), (1, y - y0)):
                taps[x0 + ox, y0 + oy] = taps.get((x0 + ox, y0 + oy), 0.0) + weight * wx * wy
    total = np.zeros_like(src)
    for (x, y), weight in taps.items():
        total += weight * np.roll(src, (-y, -x), (0, 1))
    return total / sum(taps.values()), (max(abs(x) for x, _ in taps), max(abs(y) for _, y in taps))


def case_list() -> dict:
    """name -> (kind, build(effects helper) , control build or None, blur radius in output pixels or None)"""
    shade = {"colour": "#203050FF", "opacity": 60}
    colour = {"multAlpha": 0.5, "multRed": 0.8, "addRed": 40}
    nested = [("clipping", {}), ("blur", {"radius": 12}), ("dropShadow", {"colour": "#204020FF", "opacity": 70}),
              ("colourTransform", {"multAlpha": 0.8, "addBlue": 60, "flatten": True}),
              ("shake", {"axis": "xy", "amplitude": 0.4, "waveTime": 8})]
    return {
        "plain": ("plain", [], None, None),
        "unblurred": ("plain", [("blur", {"radius": 0})], None, None),
        "colour": ("colour", [("colourTransform", {**colour, "flatten": False})], [], None),
        "colour-clamped": ("colour", [("colourTransform", {"multGreen": 0.5, "addRed": 160, "addBlue": -120, "addAlpha": -60, "flatten": False})], [], None),
        "shake": ("shake", [("shake", {"axis": "xy", "amplitude": 0.6, "waveTime": 8})], [], None),
        "clip": ("clip", [("clipping", {})], [], None),
        "clip-inverted": ("clip", [("clipping", {"inverted": True})], [], None),
        "flatten": ("flatten", [("colourTransform", {**colour, "flatten": True})], [], None),
        "shadow": ("shadow", [("dropShadow", shade)], [("dropShadow", {**shade, "opacity": 100})], None),
        "shadow-alone": ("shadow", [("dropShadow", {**shade, "hideElements": True})], [("dropShadow", {**shade, "opacity": 100, "hideElements": True})], None),
        **{f"blur-{r}": ("blur", [("blur", {"radius": r})], [("blur", {"radius": r / 2})], r) for r in (1, 3, 8, 30, 100)},
        **{f"line-{r}": ("blur", [("blur", {"radius": r, "radial": False, "angle": ANGLE})],
                         [("blur", {"radius": r / 2, "radial": False, "angle": ANGLE})], r) for r in (8, 30, 100)},
        "nested": ("nested", nested, [], 12),
    }


def image(data: bytes):
    import numpy as np
    from PIL import Image
    return np.asarray(Image.open(io.BytesIO(data)).convert("RGB"), dtype=np.int16)


def spread(mask, by: int):
    """`mask` grown by `by` pixels on every side."""
    import numpy as np
    out = mask.copy()
    for _ in range(by):
        g = out.copy()
        g[1:] |= out[:-1]
        g[:-1] |= out[1:]
        out = g.copy()
        out[:, 1:] |= g[:, :-1]
        out[:, :-1] |= g[:, 1:]
    return out.astype(bool) if isinstance(out, np.ndarray) else out


def edges(px):
    import numpy as np
    e = np.zeros(px.shape[:2], dtype=bool)
    dx = np.abs(px[:, 1:] - px[:, :-1]).max(axis=2) > STEP
    dy = np.abs(px[1:] - px[:-1]).max(axis=2) > STEP
    e[:, 1:] |= dx
    e[:, :-1] |= dx
    e[1:] |= dy
    e[:-1] |= dy
    return spread(e, EDGE)


def judge(row: dict, out: Path) -> dict:
    import numpy as np
    view = image((out / f"{row['file']}-view.png").read_bytes())
    x0, y0 = row["at"]
    h, w = view.shape[:2]

    def both(name: str):
        want = image((out / f"{name}.png").read_bytes())
        # The part of the camera frame that the view shows.
        left, top = max(0, -x0) + BORDER, max(0, -y0) + BORDER
        right, bottom = min(want.shape[1], w - x0) - BORDER, min(want.shape[0], h - row.get("labelRows", 0) - y0) - BORDER
        return want[top:bottom, left:right], view[y0 + top:y0 + bottom, x0 + left:x0 + right]

    def figures(name: str) -> dict:
        want, seen = both(name)
        off = np.abs(want - seen).max(axis=2)
        inner = ~edges(want)
        got = off[inner]
        return {"pixels": int(off.size), "innerPixels": int(got.size), "allWorst": int(off.max()),
                "allP999": round(float(np.quantile(off, 0.999)), 1), "allMean": round(float(off.mean()), 3),
                "innerWorst": int(got.max()) if got.size else 0,
                "innerP999": round(float(np.quantile(got, 0.999)), 1) if got.size else 0.0}

    def kernel(radius: float) -> dict:
        """The view against the kernel on its own shapes, in the part of the frame whose every source pixel is seen."""
        want, (rx, ry) = blurred(image((out / f"{row['own']}-view.png").read_bytes()), radius, line)
        final = image((out / f"{row['render']}.png").read_bytes())
        left, top = max(0, x0) + BORDER + rx, max(0, y0) + BORDER + ry
        right, bottom = min(w, x0 + final.shape[1]) - BORDER - rx, min(h, y0 + final.shape[0]) - BORDER - ry
        off = np.abs(want - view)[top:bottom, left:right].max(axis=2)
        return {"pixels": int(off.size), "worst": round(float(off.max()), 1), "p999": round(float(np.quantile(off, 0.999)), 1)}

    kind, radius, smooth = row["kind"], row.get("radiusPx"), row["antialias"]
    line = row["name"].startswith("line-")
    f = row["figures"] = figures(row["render"])
    if row.get("shows") == "picture":
        row["judged"], row["bound"] = "all pixels above the label", FALLBACK_BOUND
        row["worst"], enough = f["allWorst"], f["pixels"]
        if row.get("control"):
            row["controlWorst"] = figures(row["control"])["allWorst"]
    elif kind == "blur" and not smooth:
        k = row["kernel"] = kernel(radius)
        row["judged"], row["bound"] = "the kernel on the view's own shapes", KERNEL_BOUND[radius >= 2]
        row["worst"], enough = k["worst"], k["pixels"]
        row["controlWorst"] = kernel(radius / 2)["worst"]
    else:
        everywhere = kind == "blur" and radius >= 8
        row["judged"] = "all pixels" if everywhere else "inside shapes"
        row["bound"] = blur_bound(radius, line) if kind == "blur" else BOUNDS.get(kind, 4)
        row["worst"], enough = f["allWorst" if everywhere else "innerWorst"], f["pixels" if everywhere else "innerPixels"]
        # The control of a small blur: its edges, which the bound leaves out, against half the radius.
        if row.get("control") and (everywhere or kind != "blur"):
            row["controlWorst"] = figures(row["control"])["allWorst" if everywhere else "innerWorst"]
    row["ok"] = row["worst"] <= row["bound"] and enough > 5000
    if "controlWorst" in row:
        row["controlFails"] = row["controlWorst"] > row["bound"]
        row["ok"] = row["ok"] and row["controlFails"]
    return row


async def session_run(endpoint: str, token: str, run, out: Path, backend: str, only: str | None, fallback: bool) -> list:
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

        async def res(cid, params=None):
            env = await rc(s, cid, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{cid}: {json.dumps(env)[:500]}")
            return env.get("result") or {}

        await res("project.create", {"name": "EffectViews", "onUnsaved": "fail"})
        pal = (await res("colour.palette.list"))["palettes"][0]["id"]

        async def colour(name: str, kind: str, value: dict) -> str:
            return (await res("colour.swatch.create", {"paletteId": pal, "name": name, "kind": kind, "value": value}))["colourId"]

        sheet = await colour("sheet", "solid", {"rgba": "#F0E8D0FF"})
        solid = await colour("square", "solid", {"rgba": "#C04020FF"})
        glass = await colour("glass", "solid", {"rgba": "#2040E080"})
        ink = await colour("ink", "solid", {"rgba": "#104018FF"})
        ramp = await colour("ramp", "linearGradient", {"stops": [{"position": 0, "rgba": "#FFE040FF"}, {"position": 1, "rgba": "#8020A060"}]})

        async def element(name: str) -> str:
            el = (await res("element.create", {"type": "drawing", "name": name}))["elementIds"][0]
            await res("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            return el

        async def rectangle(el: str, x0: float, y0: float, x1: float, y1: float, fill: str) -> None:
            z = await res("draw.rectangle.add", {"elementId": el, "frame": 1, "from": {"x": x0, "y": y0}, "to": {"x": x1, "y": y1}, "layer": "new", "thickness": OUTLINE})
            await res("colour.paint.apply", {"objectIds": z["zoneIds"], "colourId": fill})

        await res("colour.current.set", {"colourId": ink})
        back = await element("Sheet")
        await rectangle(back, -620, -340, 620, 340, sheet)
        square = await element("Square")
        await rectangle(square, -320, -180, 60, 200, solid)
        pane = await element("Glass")
        await rectangle(pane, -160, -240, 260, 60, glass)
        await rectangle(pane, 100, 80, 420, 260, ramp)
        lines = await element("Lines")
        for i in range(9):
            x = i * 90 - 400
            await res("draw.stroke.add", {"elementId": lines, "frame": 1, "kind": "brush", "colourId": ink,
                                          "points": [{"x": x, "y": -260, "pressure": 1}, {"x": x + 60, "y": 0, "pressure": 0.4}, {"x": x - 20, "y": 260, "pressure": 1}],
                                          "pen": {"tipShape": "round", "minSize": 4, "maxSize": 26, "tipAngle": 0}})
        mask = await element("Mask")
        await rectangle(mask, -260, -200, 330, 170, solid)
        await res("element.visibility.set", {"elementIds": [mask], "scope": "scene", "visible": False})
        body = [square, pane, lines]

        await res("window.panel.set", {"panelId": VIEW, "visible": True})
        await res("view.active.set", {"viewId": VIEW})
        await res("tool.active.set", {"toolId": "grabber"})
        await res("edit.selection.set", {"context": "staging", "ids": []})
        await res("app.context.set", {"frame": 4})
        await asyncio.sleep(1.5)

        async def summary() -> dict:
            tree = (await e2e.tree(s)).get("result") or {}
            node = c42.find(tree.get("root") or {}, lambda n: n.get("id") == f"{VIEW}.canvas") or {}
            try:
                return json.loads(node.get("value") or "{}")
            except json.JSONDecodeError:
                return {}

        async def shot() -> bytes:
            """The view's own pixels, once two captures in a row are the same."""
            last = b""
            for _ in range(40):
                png = c42.png_of(await rc(s, "inspect.screenshot", {"target": VIEW}))
                if not png:
                    raise RuntimeError("no capture of the Camera view")
                if png == last:
                    return png
                last = png
                await asyncio.sleep(0.35)
            raise RuntimeError("the Camera view did not settle")

        async def place(width: int) -> tuple:
            """Zooms and pans the view until the camera frame is `width` device pixels wide, its corner on a whole one;
            answers that corner in device pixels and the pixels of an output pixel."""
            from PIL import Image
            views = await res("view.list", {})
            views = views.get("views") if isinstance(views, dict) else views
            size = next(v["size"] for v in views if v.get("viewId") == VIEW)
            got = Image.open(io.BytesIO(await shot())).size
            ratio = got[0] / size["width"]
            await res("view.transform.reset", {"viewId": VIEW})
            zoom = 1.0
            for _ in range(4):
                await asyncio.sleep(0.4)
                (x0, y0), (x1, _y1) = (await summary())["cameraFrame"]
                zoom *= width / ((x1 - x0) * ratio)
                await res("view.zoom.set", {"viewId": VIEW, "zoom": zoom})
            for _ in range(3):
                await asyncio.sleep(0.4)
                (x0, y0), (x1, _y1) = (await summary())["cameraFrame"]
                dx, dy = (round(v * ratio) / ratio - v for v in (x0, y0))
                await res("view.pan.set", {"viewId": VIEW, "by": {"x": dx, "y": dy}})
            await asyncio.sleep(0.4)
            (x0, y0), (x1, y1) = (await summary())["cameraFrame"]
            off = max(abs(v * ratio - round(v * ratio)) for v in (x0, y0)) + abs((x1 - x0) * ratio - width)
            run.check(off < 0.02, f"{backend}: the camera frame of {width} px lies on whole pixels", off)
            return (round(x0 * ratio), round(y0 * ratio)), ratio

        async def build(effects: list) -> list:
            """The effects, the first innermost, over the body; answers what was made."""
            made: list = []
            inner = body
            for ty, params in effects:
                fx = (await res("fx.create", {"type": ty, "childIds": inner, "startFrame": 1, "duration": 24, "params": params}))["effectIds"][0]
                if ty == "clipping":
                    await res("fx.paramElement.add", {"effectId": fx, "slot": "mask", "elementIds": [mask]})
                    await res("element.visibility.set", {"elementIds": [mask], "scope": "scene", "visible": True})
                made.append(fx)
                inner = [fx]
            # Over the sheet, wherever the kernel put it.
            await res("edit.selection.set", {"context": "staging", "ids": []})
            return made

        async def clear(steps: int) -> None:
            for _ in range(steps):
                await res("edit.undo", {})

        async def steps() -> int:
            return (await res("edit.history.get", {}))["position"]

        async def render(name: str, width: int) -> None:
            await res("render.frame.run", {"frame": 4, "width": width, "output": "file",
                                           "path": str(out / f"{name}.png"), "onConflict": "overwrite"})

        cases = {k: v for k, v in case_list().items() if only is None or k == only
                 or (k == "unblurred" and only.startswith(("blur", "line")))}
        before = await steps()
        renders: dict = {}
        # Every final picture first: one for both back ends and both settings.
        for label, (_kind, effects, control, _radius) in cases.items():
            for part, spec in (("", effects), ("-control", control)):
                if spec is None:
                    continue
                await build(spec)
                for width in WIDTHS:
                    renders[label + part, width] = f"render-{label}{part}-{width}"
                    if not (out / f"{renders[label + part, width]}.png").exists():
                        await render(renders[label + part, width], width)
                await clear(await steps() - before)
        for width in WIDTHS:
            at, ratio = await place(width)
            camera = (await summary()).get("cameraFrame")
            for antialias in (False, True):
                await res("fx.renderer.options.set", {"values": {"interactiveAntialiasing": antialias}})
                for label, (kind, effects, control, radius) in cases.items():
                    await build(effects)
                    await asyncio.sleep(0.3)
                    # A blur draws through an image at a radius of 0 too.
                    expect = "picture" if fallback and (kind not in ("plain", "colour", "shake") or label == "unblurred") else "tree"
                    for _ in range(60):
                        shown = (await summary()).get("effects") or {}
                        if shown.get("label") == (LABEL if expect == "picture" else None):
                            break
                        await asyncio.sleep(0.2)
                    png = await shot()
                    name = f"{backend}{'-fallback' if fallback else ''}-{label}-{width}-{'smooth' if antialias else 'hard'}"
                    (out / f"{name}-view.png").write_bytes(png)
                    got = await summary()
                    row = {"name": f"{label}, {width} px, antialiasing {'on' if antialias else 'off'} ({backend})", "file": name,
                           "kind": kind, "backend": got.get("backend"), "lastError": got.get("lastError"), "width": width,
                           "antialias": antialias, "shows": shown.get("shows"), "at": list(at), "render": renders[label, width],
                           "control": renders.get((label + "-control", width)), "radius": radius}
                    if radius is not None:
                        row["radiusPx"] = round(radius * width / 1920, 2)
                        row["own"] = name.replace(f"-{label}-", "-unblurred-")
                    if shown.get("label"):
                        row["labelRows"] = round(34 * ratio)
                    rows.append(judge(row, out))
                    run.check(shown.get("shows") == expect, f"{row['name']}: the view shows the {expect}", shown)
                    run.check(row["backend"] == backend and not row["lastError"], f"{row['name']}: drawn by that back end, no error", [row["backend"], row["lastError"]])
                    run.check(row["ok"], row["name"], {k: row.get(k) for k in ("worst", "bound", "judged", "controlWorst", "figures")})
                    await clear(await steps() - before)
            del camera, ratio
    return rows


def one(app: str, out: Path, backend: str, run, only: str | None, fallback: bool) -> list:
    user = Path(tempfile.mkdtemp(prefix="tt-c72b-views-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                                 "--canvas-backend", backend, *(["--canvas-effect-bytes", "0"] if fallback else [])], stdout=log, stderr=subprocess.STDOUT)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            return asyncio.run(session_run(d["endpoint"], d["token"], run, out, backend, only, fallback))
        finally:
            e2e.stop(proc)


def show(rows: list) -> None:
    for r in rows:
        f = r["figures"]
        print(f"{'ok   ' if r['ok'] else 'FAIL '}{r['name']}: {r['judged']} {r['worst']} (bound {r['bound']}), control "
              f"{r.get('controlWorst', '-')}; inside {f['innerWorst']}/{f['innerP999']}, all {f['allWorst']}/{f['allP999']}/{f['allMean']}")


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
    if len(args) != 2 or not backends or any(b not in ("webgl2", "webgpu") for b in backends):
        print(__doc__)
        return 2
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
    want = len(backends) * len(WIDTHS) * 2 * (len(case_list()) if only is None else 2 if only.startswith(("blur", "line")) else 1)
    run.check(len(rows) == want, f"{want} rows ran", len(rows))
    manifest = {"kind": "toontown.c72b.effect-views", "platform": sys.platform, "backends": backends, "fallback": fallback,
                "seconds": round(time.monotonic() - started, 1), "rows": len(rows), "failures": run.failures}
    (out / "rows.json").write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    show(rows)
    print(json.dumps({k: v for k, v in manifest.items() if k != "failures"}, indent=1), len(run.failures), "failures")
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
