"""M7 C7.1b (ruling G-28 item 3; design note 3 §6.1; docs/canvas-format.md §4.5, §20.2): the fill an Edit Texture drag
holds against the released one, and the fills the views draw against the final renderer's, on pixels.

Usage: python scripts/c71b-fill-hold.py <toontown binary, absolute> <out dir> [--backend webgl2|webgpu]
       python scripts/c71b-fill-hold.py --recheck <out dir>   (the judgements again from a run's captures)

Windows only: a real press, drag and release, the press held while the view is captured (a workstation receipt). Both
back ends unless one is named, each in an application of its own. One drawing holds a linear, a radial, a single and a
tiled texture fill; a skin whose bone is bent holds a linear one. In the Drawing and the Camera view (the skin: the
Camera view) each object's fill is dragged by a handle and captured three times: before the press, held at the drag's
end, and after the release, once the committed revision is drawn.

- **Held = released**: every pixel of the two whole captures within 2 of 255 in each channel, the handles included.
- **Moved**: inside the object, at least 4 px from its edge and from both manipulators, at least 30 % of the pixels differ
  by more than 8 between the released picture and the one before. This is the control: the picture before is what a
  view draws that moves the handles alone, and the judgement of "held = released" at the same pixels must refuse it.
- **The final renderer's picture**: at those pixels of the released capture, `draw.drawing.render` at four times the
  view's scale, read at the pixel's centre, within 6 of 255 in each channel (not for the skin: `c63a_skin_render`
  judges a deformed fill). Its control: the same render of the fill in its mean colour, as the first build drew a
  texture, must be refused (textures only).

Receipts: `rows.json`, `manifest.json` (kind `toontown.c71b.fill-hold`), the captures. Exit 0 when every row holds.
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
import threading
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

HELD_LEVELS = 2
RENDER_LEVELS = 6
MOVED_LEVELS = 8
MOVED_SHARE = 0.30
#: How far from an object's edge and from a manipulator a judged pixel lies (view pixels).
CLEAR_PX = 4.0
HANDLE_HALF = 4.0
#: The objects: name, rectangle in drawing units, the handle dragged, the drag in view pixels.
SHAPES = {
    "linear": ((-145, 10, -15, 100), 1, (-34, 22)),
    "radial": ((15, 10, 145, 100), 1, (-26, 12)),
    "texture": ((-145, -100, -15, -10), 2, (-36, 20)),
    "tiled texture": ((15, -100, 145, -10), 2, (-58, 34)),
}
SKIN = ((-60, -30, 60, 30), 1, (-30, 16))
EMPTY = (0.0, 0.0)  # drawing units: nothing is drawn here


def image(data: bytes):
    import numpy as np
    from PIL import Image
    return np.asarray(Image.open(io.BytesIO(data)).convert("RGBA"), dtype=np.float64)


def picture(path: Path) -> None:
    """A 16 by 12 picture, no row or column of which repeats, with a translucent corner."""
    import numpy as np
    from PIL import Image
    y, x = np.mgrid[0:12, 0:16]
    px = np.stack([40 + 13 * x, 230 - 17 * y, 60 + 90 * ((x // 4 + y // 3) % 2), np.full_like(x, 255)], axis=-1)
    px[:4, :5, 3] = 120
    Image.fromarray(px.astype("uint8")).save(path)


def inverse(m):
    a, b, c, d, e, f = m
    k = a * d - b * c
    return (d / k, -b / k, -c / k, a / k, (c * f - d * e) / k, (b * e - a * f) / k)


def outline(kind: str, h: list) -> list:
    """The manipulator's lines in view pixels, from its handles (`fillMapping.ts`, `fillHandles`)."""
    import math
    if kind == "linear":
        return [(h[0], h[1])]
    if kind == "radial":
        c, p, q = h[:3]
        ring = [tuple(c[k] + math.cos(t) * (p[k] - c[k]) + math.sin(t) * (q[k] - c[k]) for k in range(2))
                for t in (2 * math.pi * i / 64 for i in range(65))]
        return list(zip(ring, ring[1:]))
    # The four corners: the ends of the two longest of the handles' spans are told by their order (corners first).
    corners = h[:4]
    return [(corners[i], corners[(i + 1) % 4]) for i in range(4)]


def clear_mask(shape, ratio: float, box_view, kind: str, manipulators: list):
    """The capture pixels inside the object (`box_view`: its corners in view pixels), `CLEAR_PX` from its edge and from
    every manipulator's lines and handles."""
    import numpy as np
    h, w = shape[:2]
    yy, xx = np.mgrid[0:h, 0:w]
    vx, vy = (xx + 0.5) / ratio, (yy + 0.5) / ratio
    keep = np.ones((h, w), dtype=bool)
    n = len(box_view)
    area = sum(box_view[i][0] * box_view[(i + 1) % n][1] - box_view[(i + 1) % n][0] * box_view[i][1] for i in range(n))
    for i in range(n):
        (x0, y0), (x1, y1) = box_view[i], box_view[(i + 1) % n]
        side = ((x1 - x0) * (vy - y0) - (y1 - y0) * (vx - x0)) / max(1e-9, ((x1 - x0) ** 2 + (y1 - y0) ** 2) ** 0.5)
        keep &= (side if area > 0 else -side) > CLEAR_PX
    for hs in manipulators:
        for (ax, ay), (bx, by) in outline(kind, hs):
            dx, dy = bx - ax, by - ay
            t = np.clip(((vx - ax) * dx + (vy - ay) * dy) / max(1e-9, dx * dx + dy * dy), 0, 1)
            keep &= np.hypot(vx - ax - t * dx, vy - ay - t * dy) > CLEAR_PX
        for px, py in hs:
            keep &= np.maximum(abs(vx - px), abs(vy - py)) > HANDLE_HALF + CLEAR_PX
    return keep


def sampled(render, m_pixel, m_view, ratio: float, keep):
    """`render` (RGBA, `m_pixel` its drawing → pixel map) read at each kept capture pixel's centre, linearly."""
    import numpy as np
    ys, xs = np.nonzero(keep)
    inv = inverse(m_view)
    vx, vy = (xs + 0.5) / ratio, (ys + 0.5) / ratio
    dx, dy = inv[0] * vx + inv[2] * vy + inv[4], inv[1] * vx + inv[3] * vy + inv[5]
    px = m_pixel[0] * dx + m_pixel[2] * dy + m_pixel[4] - 0.5
    py = m_pixel[1] * dx + m_pixel[3] * dy + m_pixel[5] - 0.5
    x0, y0 = np.floor(px).astype(int), np.floor(py).astype(int)
    fx, fy = (px - x0)[:, None], (py - y0)[:, None]
    at = lambda i, j: render[np.clip(y0 + j, 0, render.shape[0] - 1), np.clip(x0 + i, 0, render.shape[1] - 1)]  # noqa: E731
    return ((at(0, 0) * (1 - fx) + at(1, 0) * fx) * (1 - fy) + (at(0, 1) * (1 - fx) + at(1, 1) * fx) * fy)


def judge(row: dict, out: Path) -> dict:
    """The row's judgements from its captures."""
    import numpy as np
    cap = {k: image((out / f"{row['file']}-{k}.png").read_bytes())[..., :3] for k in ("before", "held", "released")}
    ratio = row["ratio"]
    keep = clear_mask(cap["released"].shape, ratio, row["box"], row["kind"], [row["handlesBefore"], row["handlesAfter"]])
    n = int(keep.sum())
    over = np.abs(cap["held"] - cap["released"]).max(axis=2)
    moved = np.abs(cap["before"] - cap["released"]).max(axis=2)[keep]
    share = float((moved > MOVED_LEVELS).mean()) if n else 0.0
    got = {"judgedPixels": n, "heldWorst": float(over.max()), "heldPixelsOver": int((over > HELD_LEVELS).sum()),
           "movedShare": round(share, 3), "controlWorst": float(moved.max()) if n else 0.0}
    got["held"] = got["heldWorst"] <= HELD_LEVELS
    got["moved"] = n >= 500 and share >= MOVED_SHARE and got["controlWorst"] > HELD_LEVELS
    r = out / f"{row['file']}-render.png"
    if r.exists() and n:
        want = sampled(image(r.read_bytes())[..., :3], row["drawingToPixel"], row["drawingToView"], ratio, keep)
        seen = cap["released"][keep]
        off = np.abs(want - seen).max(axis=1)
        got["renderWorst"] = round(float(off.max()), 2)
        got["renderPixelsOver"] = int((off > RENDER_LEVELS).sum())
        got["render"] = got["renderWorst"] <= RENDER_LEVELS
        if "texture" in row["kind"]:
            mean = np.abs(want - want.mean(axis=0)).max(axis=1)
            got["renderControlWorst"] = round(float(mean.max()), 2)
            got["render"] = got["render"] and got["renderControlWorst"] > RENDER_LEVELS
    got["ok"] = got["held"] and got["moved"] and got.get("render", True)
    return got


async def summary(session, view: str) -> dict:
    res = (await e2e.tree(session)).get("result") or {}
    node = c42.find(res.get("root") or {}, lambda n: n.get("id") == f"{view}.canvas") or {}
    try:
        return json.loads(node.get("value") or "{}")
    except json.JSONDecodeError:
        return {}


async def session_run(endpoint: str, token: str, run, out: Path, backend: str) -> list:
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

        await res("project.create", {"name": "FillHold", "onUnsaved": "fail"})
        picture(out / "picture.png")
        pal = (await res("colour.palette.list"))["palettes"][0]["id"]
        stops = {
            "linear": [(0, "#C02020FF"), (0.5, "#F0E040FF"), (1, "#2040C0FF")],
            "radial": [(0, "#FFFFFFFF"), (0.4, "#20A060FF"), (1, "#301050FF")],
        }
        colours = {}
        for name, kind in (("linear", "linearGradient"), ("radial", "radialGradient"), ("texture", "texture"), ("tiled texture", "texture")):
            value = ({"stops": [{"position": p, "rgba": c} for p, c in stops[name]]} if name in stops else
                     {"image": str((out / "picture.png").resolve()), "tile": name.startswith("tiled")})
            colours[name] = (await res("colour.swatch.create", {"paletteId": pal, "name": name, "kind": kind, "value": value}))["colourId"]
        ink = (await res("colour.swatch.create", {"paletteId": pal, "name": "ink", "kind": "solid", "value": {"rgba": "#202020FF"}}))["colourId"]
        await res("colour.current.set", {"colourId": ink})

        async def element(name: str, shapes: dict) -> tuple:
            el = (await res("element.create", {"type": "drawing", "name": name}))["elementIds"][0]
            await res("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            await res("app.context.set", {"elementId": el, "frame": 1})
            ids = {}
            for fill, (x0, y0, x1, y1) in shapes.items():
                z = await res("draw.rectangle.add", {"from": {"x": x0, "y": y0}, "to": {"x": x1, "y": y1}, "thickness": 1, "layer": "new"})
                done = (await res("colour.paint.apply", {"objectIds": z["zoneIds"][:1], "colourId": colours[fill]}))["painted"]
                ids[fill] = done[0]["objectId"]
            return el, (await res("draw.drawing.get", {}))["drawingId"], ids

        # The skin first, then the drawing over it; only the one judged is shown.
        limb, limb_drawing, limb_ids = await element("Limb", {"linear": SKIN[0]})
        sk = (await res("anim.skeleton.create", {"skinIds": [limb]}))["skeletonId"]
        chain = []
        # In fields. The second bone starts at the first one's tip, beyond the half that is judged.
        for x0, x1 in ((-0.5, 0.1), (0.1, 0.5)):
            p = {"skeletonId": sk, "tip": {"x": x1, "y": 0}}
            p.update({"parentBoneId": chain[-1]} if chain else {"root": {"x": x0, "y": 0}})
            chain.append((await res("anim.bone.create", p))["boneId"])
        await res("anim.bone.pose.set", {"bones": [{"boneId": chain[-1], "rotation": 35}], "frame": 1})
        bob, bob_drawing, ids = await element("Bob", {k: v[0] for k, v in SHAPES.items()})
        for view in ("drawingView", "cameraView"):
            await res("window.panel.set", {"panelId": view, "visible": True})
        await asyncio.sleep(1.0)

        async def logical(view: str) -> dict:
            listed = await res("view.list", {})
            views = listed.get("views") or [] if isinstance(listed, dict) else listed
            return next((v.get("size") for v in views if v.get("viewId") == view), None) or {}

        async def mapping(view: str) -> list:
            return (await res("draw.viewMapping.get", {"view": view}))["drawingToView"]

        located: dict = {}

        async def locate(view: str):
            """The view's canvas in the window, corrected by one Select click at its centre (as c44b-preview-e2e)."""
            place, t0 = None, time.monotonic()
            while time.monotonic() - t0 < 30.0 and not place:
                place = await e6.locate_view(s, rc, view, out)
                if not place:
                    await asyncio.sleep(0.5)
            size = await logical(view)
            if not place or not size.get("width"):
                raise RuntimeError(f"the {view} canvas is not found in the window")
            ratio = place[2] / size["width"]
            await res("tool.active.set", {"toolId": "select"})
            await asyncio.sleep(0.4)
            want = (size["width"] / 2, size["height"] / 2)
            before = json.dumps((await summary(s, view)).get("lastGesture"))
            times: dict = {}
            c = (place[0] + want[0] * ratio, place[1] + want[1] * ratio)
            e6.os_drag(e2e.APP_PID["pid"], [c, c], 0.05, 0.05, times)
            t1, offset = time.monotonic(), None
            while time.monotonic() - t1 < 10.0 and offset is None:
                rec = (await summary(s, view)).get("lastGesture")
                if rec is not None and json.dumps(rec) != before and rec.get("events"):
                    offset = (rec["events"][0]["x"] - want[0], rec["events"][0]["y"] - want[1])
                await asyncio.sleep(0.2)
            if offset is None:
                raise RuntimeError(f"no click reached the {view} canvas: {times}")
            located[view] = (place, ratio, offset)

        async def shot(view: str, name: str, part: str) -> None:
            png = c42.png_of(await rc(s, "inspect.screenshot", {"target": view}))
            if not png:
                raise RuntimeError(f"no capture of {view}")
            (out / f"{name}-{part}.png").write_bytes(png)

        async def case(view: str, kind: str, label: str, el: str, drawing: str, obj: str, box, handle: int, by) -> None:
            await res("view.active.set", {"viewId": view})
            await res("app.context.set", {"elementId": el, "frame": 1})
            await res("view.transform.reset", {"viewId": view})
            size, m = await logical(view), await mapping(view)
            zoom = min(size["height"] / 250, size["width"] / 340) / abs(m[0])
            await res("view.zoom.set", {"viewId": view, "zoom": round(min(zoom, 2.0), 3)})
            if view == "drawingView":
                await res("view.pan.set", {"viewId": view, "centre": {"x": 0, "y": 0}})
            await asyncio.sleep(0.6)
            if view not in located:
                await locate(view)
            place, ratio, offset = located[view]
            await res("tool.active.set", {"toolId": "editTexture"})
            await res("draw.selection.set", {"by": "ids", "ids": [obj], "mode": "replace"})
            handles, t0 = None, time.monotonic()
            while time.monotonic() - t0 < 10.0 and not handles:
                handles = (await summary(s, view)).get("fillHandles")
                await asyncio.sleep(0.2)
            if not handles:
                raise RuntimeError(f"{label} in {view}: no manipulator is shown")
            await asyncio.sleep(1.0)
            m = await mapping(view)
            name = f"{backend}-{view}-{label.replace(' ', '-')}"
            row = {"name": f"{label} ({view}, {backend})", "file": name, "kind": kind, "ratio": ratio, "drawingToView": m,
                   "box": [c42.apply(m, x, y) for x, y in ((box[0], box[1]), (box[2], box[1]), (box[2], box[3]), (box[0], box[3]))],
                   "handlesBefore": handles}
            await shot(view, name, "before")
            rev0 = (await summary(s, view)).get("drawings")
            start = handles[handle]
            path = [(start[0] + by[0] * k / 12, start[1] + by[1] * k / 12) for k in range(13)]
            client = [(place[0] + (x - offset[0]) * ratio, place[1] + (y - offset[1]) * ratio) for x, y in path]
            times: dict = {}
            th = threading.Thread(target=e6.os_drag, args=(e2e.APP_PID["pid"], client, 0.6, 2.4, times))
            th.start()
            taken = False
            while th.is_alive() and "error" not in times:
                if "press" in times and time.monotonic() - times["press"] > 0.6 + 0.9 and not taken:
                    await shot(view, name, "held")
                    taken = "release" not in times
                await asyncio.sleep(0.05)
            th.join()
            if not taken:
                raise RuntimeError(f"{row['name']}: no capture while the press was held: {times}")
            t1 = time.monotonic()
            while time.monotonic() - t1 < 15.0 and (await summary(s, view)).get("drawings") == rev0:
                await asyncio.sleep(0.1)
            await asyncio.sleep(1.0)
            after = await summary(s, view)
            row["handlesAfter"], row["backend"] = after.get("fillHandles") or [], after.get("backend")
            await shot(view, name, "released")
            at = row["handlesAfter"][handle] if len(row["handlesAfter"]) > handle else [1e9, 1e9]
            row["handleOffPx"] = round(max(abs(at[k] - start[k] - by[k]) for k in range(2)), 2)
            if el == bob:
                # The view's own background, so the picture's translucent corner lies over the same colour.
                back = image((out / f"{name}-before.png").read_bytes())
                ex, ey = c42.apply(m, *EMPTY)
                bg = back[int(ey * ratio), int(ex * ratio)].astype(int)
                region = {"x": box[0], "y": box[1], "width": box[2] - box[0], "height": box[3] - box[1]}
                got = await res("draw.drawing.render", {
                    "drawingId": drawing, "width": round(region["width"] * abs(m[0]) * ratio * 4), "region": region,
                    "background": "#{:02X}{:02X}{:02X}FF".format(*bg[:3])})
                import base64
                (out / f"{name}-render.png").write_bytes(base64.b64decode(got["png"]))
                row["drawingToPixel"] = got["drawingToPixel"]
            row.update(judge(row, out))
            rows.append(row)
            run.check(row["backend"] == backend, f"{row['name']}: drawn by that back end, no fallback", row["backend"])
            run.check(row["handleOffPx"] <= 2.0, f"{row['name']}: the release moved the handle", row["handleOffPx"])
            run.check(row["held"], f"{row['name']}: the held picture is the released one", row)
            run.check(row["moved"], f"{row['name']}: the fill moved, and the fill before is refused", row)
            if "render" in row:
                run.check(row["render"], f"{row['name']}: the view draws the final renderer's fill", row)
            await res("edit.undo", {})
            await asyncio.sleep(0.3)

        await res("element.visibility.set", {"elementIds": [limb], "scope": "scene", "visible": False})
        # The bones' marks lie over the drawing's objects and over EMPTY: not a part of any fill.
        marks = ("showTrack", "showRoot", "showBones", "showInfluence")
        await res("anim.skeleton.set", {"skeletonId": sk, **dict.fromkeys(marks, False)})
        for view in ("drawingView", "cameraView"):
            for label, (box, handle, by) in SHAPES.items():
                await case(view, label, label, bob, bob_drawing, ids[label], box, handle, by)
        await res("element.visibility.set", {"elementIds": [limb], "scope": "scene", "visible": True})
        await res("element.visibility.set", {"elementIds": [bob], "scope": "scene", "visible": False})
        # The unbent half of the skin is judged: the bent half's outline is no rectangle.
        box, handle, by = SKIN
        await case("cameraView", "linear", "skin linear", limb, limb_drawing, limb_ids["linear"], (box[0], box[1], -20, box[3]), handle, by)
    return rows


def one(app: str, out: Path, backend: str, run) -> list:
    user = Path(tempfile.mkdtemp(prefix="tt-c71b-hold-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                                 "--canvas-backend", backend], stdout=log, stderr=subprocess.STDOUT)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            return asyncio.run(session_run(d["endpoint"], d["token"], run, out, backend))
        finally:
            e2e.stop(proc)


def show(rows: list) -> None:
    for r in rows:
        print(f"{'ok   ' if r['ok'] else 'FAIL '}{r['name']}: held worst {r['heldWorst']:.0f} ({r['heldPixelsOver']} px over), "
              f"moved {r['movedShare']:.0%} of {r['judgedPixels']} px, render worst {r.get('renderWorst', '-')} "
              f"({r.get('renderPixelsOver', '-')} px over), render control {r.get('renderControlWorst', '-')}")


def main() -> int:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--recheck":
        out = Path(args[1])
        rows = [{**r, **judge(r, out)} for r in json.loads((out / "rows.json").read_text(encoding="utf-8"))]
        show(rows)
        return 0 if rows and all(r["ok"] for r in rows) else 1
    backends = ["webgl2", "webgpu"]
    if "--backend" in args:
        i = args.index("--backend")
        backends = args[i + 1:i + 2]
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
            rows += one(app, out, backend, run)
        except BaseException as ex:  # noqa: BLE001 - reported as a failure with its text
            while isinstance(ex, BaseExceptionGroup):
                ex = ex.exceptions[0]
            run.check(False, f"the {backend} session ran", repr(ex))
    want = len(backends) * (2 * len(SHAPES) + 1)
    run.check(len(rows) == want, f"{want} rows ran", len(rows))
    manifest = {"kind": "toontown.c71b.fill-hold", "platform": sys.platform, "backends": backends,
                "seconds": round(time.monotonic() - started, 1), "rows": len(rows), "failures": run.failures,
                "bounds": {"heldLevels": HELD_LEVELS, "renderLevels": RENDER_LEVELS, "movedShare": MOVED_SHARE}}
    (out / "rows.json").write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    show(rows)
    print(json.dumps(manifest, indent=1))
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
