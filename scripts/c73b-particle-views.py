"""M7 C7.3b (design note reviews/M7-design-particles-window.md §5, ruling G-58 conditions 4 and 7, Q19): particles in the
Camera view against the final renderer's picture, on pixels.

Usage: python scripts/c73b-particle-views.py <toontown binary, absolute> <out dir> [--backend webgl2|webgpu] [--case NAME]
       python scripts/c73b-particle-views.py --recheck <out dir>   (the judgements again from a run's captures)

Over a pale sheet, one particle effect: ten presets at the camera's own size and at twice it (and at half), and the same
two kinds of sprites in each scope of the note's §4.3, under a mirrored and turned peg, and on a sky, at three sizes of the
camera frame in the view, with a view's antialiasing off and on. The view is placed and captured as
`scripts/c72b-effect-views.py` does it.

Judged, the largest difference in a channel of a pixel:

- **inside**: where the final picture is flat for 3 pixels around and shows a particle: 99.5 of 100 pixels within `INSIDE`
  (plus the scope's own bound of c72b, plus 1, in a scope).
- **mean**: over every pixel that shows a particle in either picture, at most 16 at 640 px and 11 from there on. Not in
  a scope: its own edges are the views', not the particles'.
- **against hard edges**: the mean at most half of that of the same picture with hard edges (the final renderer's at four
  times the size, one sample a pixel), where that is over 5.
- **between the back ends**: at most 2 at every pixel, where no scope draws an edge of its own.
- **antialiasing**: a view's own setting changes no pixel of a particle that is in no scope by more than 2.

The control of each row, which must fail the mean or the inside: the final picture of the next frame.

`add-alpha` measures what docs/canvas-format.md §25.7 states: a Colour Transform that adds opacity, without flatten, over
sprites whose paints overlap. It is reported and has no bound; with flatten it has.

Receipts: `rows.json`, `manifest.json` (kind `toontown.c73b.particle-views`), the captures. Exit 0 when every row holds and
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


views = _load("c72bviews", "c72b-effect-views.py")
e6, e2e, c42, rc, image, spread, edges = views.e6, views.e2e, views.c42, views.rc, views.image, views.spread, views.edges

from mcp import ClientSession  # noqa: E402
from mcp.types import ListRootsResult, Root  # noqa: E402

VIEW = "cameraView"
BORDER = 3
FRAME = 24
#: Sizes of the camera frame in the view, device pixels: the presets', the scopes'.
PRESET_WIDTHS = (960, 1920, 3840)
WIDTHS = (640, 960, 2560)
INSIDE = 3
BACKENDS = 2

NATURE = ("rain", "snow", "hail", "fog", "cloud", "eruption")
PRESETS = {
    "light-snow": "builtin.snow.light", "confetti": "builtin.snow.confetti", "autumn-leaves": "builtin.snow.leaves",
    "fog": "builtin.fog.normal", "blast": "builtin.explosion.blast.normal", "flame": "builtin.fire.flame.normal",
    "fireworks": "builtin.explosion.fireworks.normal", "glass-small": "builtin.shatter.glass.small",
    "bubbles": "builtin.magic.bubbles.normal",
}
#: Steps before the first frame, so that the frame captured is full; a burst begins at its first.
PRE_ROLL = {"builtin.magic.bubbles.normal": 72, "builtin.magic.bubbles.heavy": 72, "builtin.explosion.fireworks.normal": 24}
SHADE = {"colour": "#203050FF", "opacity": 60}


def case_list() -> dict:
    """name -> {preset, around: the effects over it (the first innermost), kind: the scope's bound of c72b or None, ...}"""
    out: dict = {k: {"preset": v} for k, v in PRESETS.items()}
    # A fog hardly moves in one frame.
    out["fog"]["later"] = 20
    out["rain-blur"] = {"preset": "builtin.rain.normal", "around": [("blur", {"radius": 6})], "kind": "blur", "widths": PRESET_WIDTHS}
    scopes = {
        "colour": ("colour", [("colourTransform", {"multAlpha": 0.5, "multRed": 0.8, "addRed": 40, "flatten": False})]),
        "flatten": ("flatten", [("colourTransform", {"multAlpha": 0.5, "addBlue": 60, "flatten": True})]),
        "add-alpha": ("measured", [("colourTransform", {"addAlpha": -90, "flatten": False})]),
        "add-alpha-flat": ("flatten", [("colourTransform", {"addAlpha": -90, "flatten": True})]),
        "shadow": ("shadow", [("dropShadow", SHADE)]),
        "shadow-alone": ("shadow", [("dropShadow", {**SHADE, "hideElements": True})]),
        "blur": ("blur", [("blur", {"radius": 12})]),
        "shake": ("shake", [("shake", {"axis": "xy", "amplitude": 0.6, "waveTime": 8})]),
        "clip": ("clip", [("clipping", {})]),
        "mask": ("clip", [("clipping", {"mask": "particles"})]),
        "mask-inverted": ("clip", [("clipping", {"mask": "particles", "inverted": True})]),
        "nested": ("nested", [("clipping", {}), ("blur", {"radius": 4}), ("dropShadow", {"colour": "#204020FF", "opacity": 70}),
                              ("colourTransform", {"multAlpha": 0.8, "addBlue": 60, "flatten": True})]),
    }
    for sprites, preset in (("leaves", "builtin.snow.leaves"), ("bubbles", "builtin.magic.bubbles.heavy")):
        for name, (kind, around) in scopes.items():
            out[f"{name}-{sprites}"] = {"preset": preset, "around": around, "kind": kind, "widths": WIDTHS}
        out[f"mirrored-{sprites}"] = {"preset": preset, "peg": {"scale": {"x": -0.8, "y": 1.1}, "rotation": 25, "position": {"x": 1, "y": 0.5, "z": 1}}, "widths": WIDTHS}
        out[f"sky-{sprites}"] = {"preset": preset, "background": "darkSkyGradient", "widths": WIDTHS}
    return out


def judge(row: dict, out: Path) -> dict:
    import numpy as np
    view = image((out / f"{row['file']}-view.png").read_bytes())
    empty = image((out / f"{row['ground']}-view.png").read_bytes())
    x0, y0 = row["at"]
    h, w = view.shape[:2]

    def cut(of, inset: int = BORDER):
        """Of a final picture, or of a capture, the part of the camera frame that the view shows."""
        full = (row["height"], row["width"])
        left, top = max(0, -x0) + inset, max(0, -y0) + inset
        right, bottom = min(full[1], w - x0) - inset, min(full[0], h - y0) - inset
        if of.shape[:2] == full and of is not view and of is not empty:
            return of[top:bottom, left:right]
        return of[y0 + top:y0 + bottom, x0 + left:x0 + right]

    seen, bare = cut(view), cut(empty)

    def figures(name: str) -> dict:
        want = cut(image((out / f"{name}.png").read_bytes()))
        off = np.abs(want - seen).max(axis=2)
        shown = (np.abs(want - bare).max(axis=2) > 2) | (np.abs(seen - bare).max(axis=2) > 2)
        inner = off[shown & ~edges(want)]
        got = off[shown]
        return {"pixels": int(got.size), "mean": round(float(got.mean()), 2) if got.size else 0.0, "worst": int(got.max()) if got.size else 0,
                "innerPixels": int(inner.size), "inner995": round(float(np.quantile(inner, 0.995)), 1) if inner.size else 0.0,
                "innerWorst": int(inner.max()) if inner.size else 0}

    kind = row["kind"]
    f, control = row["figures"], row["control"] = figures(row["render"]), figures(row["next"])
    row["bound"] = {"inside": INSIDE if kind is None else (views.blur_bound(row["radiusPx"], False) if kind == "blur" else views.BOUNDS.get(kind, 4)) + 1,
                    "mean": None if kind else 16 if row["width"] <= 640 else 11}
    if kind == "blur" and not row["antialias"]:
        row["bound"]["inside"] = max(row["bound"]["inside"], 10)
    b = row["bound"]
    holds = lambda g: g["inner995"] <= b["inside"] and (b["mean"] is None or g["mean"] <= b["mean"])  # noqa: E731
    row["ok"] = f["pixels"] > 500 and (kind == "measured" or (holds(f) and control["mean"] > max(2 * f["mean"], 1)))
    if row.get("hard"):
        # The same picture with hard edges: one sample a pixel of one four times as large.
        hard = image((out / f"{row['hard']}.png").read_bytes())[2::4, 2::4]
        want = cut(image((out / f"{row['render']}.png").read_bytes()))
        hard = cut(hard.copy())
        shown = (np.abs(want - bare).max(axis=2) > 2) | (np.abs(hard - bare).max(axis=2) > 2)
        row["hardMean"] = round(float(np.abs(want - hard).max(axis=2)[shown].mean()), 2)
        row["ok"] = row["ok"] and (row["hardMean"] <= 5 or f["mean"] <= row["hardMean"] / 2)
    if row.get("twin"):
        other = image((out / f"{row['twin']}-view.png").read_bytes())
        off = np.abs(other - view).max(axis=2) if other.shape == view.shape else np.full((1, 1), 255)
        row["againstHard"] = {"worst": int(off.max()), "pixels": int((off > 0).sum())}
        row["ok"] = row["ok"] and row["againstHard"]["worst"] <= BACKENDS
    return row


def between(rows: list, out: Path) -> list:
    """Each view of the one back end against the other's."""
    import numpy as np
    found = []
    by = {(r["backend"], r["case"], r["width"], r["antialias"]): r for r in rows}
    for (backend, case, width, smooth), r in by.items():
        other = by.get(("webgpu", case, width, smooth))
        if backend != "webgl2" or not other:
            continue
        a, b = (image((out / f"{x['file']}-view.png").read_bytes()) for x in (r, other))
        same = a.shape == b.shape
        off = np.abs(a - b).max(axis=2) if same else np.zeros((1, 1))
        own = r["kind"] is not None
        worst = int(off.max()) if same else 255
        found.append({"name": f"{case}, {width} px, antialiasing {'on' if smooth else 'off'}: WebGL2 against WebGPU", "worst": worst,
                      "over": int((off > BACKENDS).sum()), "judged": not own, "ok": own or worst <= BACKENDS})
    return found


async def session_run(endpoint: str, token: str, run, out: Path, backend: str, only: str | None) -> list:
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

        await res("project.create", {"name": "ParticleViews", "onUnsaved": "fail"})
        pal = (await res("colour.palette.list"))["palettes"][0]["id"]
        sheet, ink = [(await res("colour.swatch.create", {"paletteId": pal, "name": n, "kind": "solid", "value": {"rgba": v}}))["colourId"]
                      for n, v in (("sheet", "#C8D0D8FF"), ("ink", "#104018FF"))]

        async def rectangle(name: str, box: tuple, z: float = 0, fill: str = sheet) -> str:
            el = (await res("element.create", {"type": "drawing", "name": name}))["elementIds"][0]
            await res("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 48})
            made = await res("draw.rectangle.add", {"elementId": el, "frame": 1, "from": {"x": box[0], "y": box[1]}, "to": {"x": box[2], "y": box[3]}, "layer": "new", "thickness": 6})
            await res("colour.paint.apply", {"objectIds": made["zoneIds"], "colourId": fill})
            if z:
                await res("anim.transform.set", {"nodeIds": [el], "target": "static", "position": {"z": z}})
            return el

        await res("colour.current.set", {"colourId": ink})
        await rectangle("Sheet", (-3000, -2000, 3000, 2000), -8)
        mask = await rectangle("Mask", (-300, -200, 340, 180))
        shape = await rectangle("Shape", (-420, -240, 420, 240), fill=ink)
        await res("element.visibility.set", {"elementIds": [mask, shape], "scope": "scene", "visible": False})
        await res("window.panel.set", {"panelId": VIEW, "visible": True})
        await res("view.active.set", {"viewId": VIEW})
        await res("tool.active.set", {"toolId": "grabber"})
        await res("edit.selection.set", {"context": "staging", "ids": []})
        await res("app.context.set", {"frame": FRAME})
        await asyncio.sleep(1.5)

        async def summary() -> dict:
            node = c42.find(((await e2e.tree(s)).get("result") or {}).get("root") or {}, lambda n: n.get("id") == f"{VIEW}.canvas") or {}
            try:
                return json.loads(node.get("value") or "{}")
            except json.JSONDecodeError:
                return {}

        async def shot() -> bytes:
            """The view's own pixels, once two captures in a row are the same."""
            last = b""
            for _ in range(60):
                if not (await summary()).get("particles", {"settled": True})["settled"]:
                    await asyncio.sleep(0.2)
                    continue
                png = c42.png_of(await rc(s, "inspect.screenshot", {"target": VIEW}))
                if not png:
                    raise RuntimeError("no capture of the Camera view")
                if png == last:
                    return png
                last = png
                await asyncio.sleep(0.35)
            raise RuntimeError("the Camera view did not settle")

        async def place(width: int) -> tuple:
            """The camera frame `width` device pixels wide, its corner on a whole one; answers that corner."""
            from PIL import Image
            found = await res("view.list", {})
            found = found.get("views") if isinstance(found, dict) else found
            size = next(v["size"] for v in found if v.get("viewId") == VIEW)
            ratio = Image.open(io.BytesIO(await shot())).size[0] / size["width"]
            await res("view.transform.reset", {"viewId": VIEW})
            zoom = 1.0
            for _ in range(4):
                await asyncio.sleep(0.4)
                (x0, y0), (x1, _y1) = (await summary())["cameraFrame"]
                zoom *= width / ((x1 - x0) * ratio)
                await res("view.zoom.set", {"viewId": VIEW, "zoom": zoom})
            for _ in range(3):
                await asyncio.sleep(0.4)
                (x0, y0), _ = (await summary())["cameraFrame"]
                dx, dy = (round(v * ratio) / ratio - v for v in (x0, y0))
                await res("view.pan.set", {"viewId": VIEW, "by": {"x": dx, "y": dy}})
            await asyncio.sleep(0.4)
            (x0, y0), (x1, _y1) = (await summary())["cameraFrame"]
            off = max(abs(v * ratio - round(v * ratio)) for v in (x0, y0)) + abs((x1 - x0) * ratio - width)
            run.check(off < 0.02, f"{backend}: the camera frame of {width} px lies on whole pixels", off)
            return round(x0 * ratio), round(y0 * ratio)

        async def steps() -> int:
            return (await res("edit.history.get", {}))["position"]

        async def build(spec: dict) -> None:
            ty = spec["preset"].split(".")[1]
            kind = "natureParticles" if ty in NATURE else "actionParticles"
            block = {"type": ty, "seed": 1234, "static": {"duration": 48}}
            own = (await res("fx.create", {"type": kind, "name": "Swarm", "startFrame": 1, "blocks": [block]}))["effectIds"][0]
            blk = (await res("fx.block.get", {"effectId": own, "frame": 1}))["id"]
            await res("fx.preset.apply", {"presetId": spec["preset"], "effectId": own, "blockId": blk})
            await res("fx.block.set", {"blockId": blk, "values": {"duration": 48, **({"simulationStart": 1 - PRE_ROLL[spec["preset"]]} if spec["preset"] in PRE_ROLL else {}),
                                                                        **({"background": spec["background"]} if "background" in spec else {})}})
            if "peg" in spec:
                peg = (await res("element.create", {"type": "peg", "name": "Turned"}))["elementIds"][0]
                await res("anim.transform.set", {"nodeIds": [peg], "target": "static", **spec["peg"]})
                await res("element.parent.set", {"elementIds": [own], "parentId": peg})
            inner = [own]
            for fx_type, params in spec.get("around", []):
                params = dict(params)
                as_mask = params.pop("mask", None) == "particles"
                if as_mask:
                    await res("element.visibility.set", {"elementIds": [shape], "scope": "scene", "visible": True})
                    inner = [shape]
                fx = (await res("fx.create", {"type": fx_type, "childIds": inner, "startFrame": 1, "duration": 48, "params": params}))["effectIds"][0]
                if fx_type == "clipping":
                    await res("fx.paramElement.add", {"effectId": fx, "slot": "mask", "elementIds": [own if as_mask else mask]})
                    if not as_mask:
                        await res("element.visibility.set", {"elementIds": [mask], "scope": "scene", "visible": True})
                inner = [fx]
            await res("edit.selection.set", {"context": "staging", "ids": []})

        async def clear(to: int) -> None:
            for _ in range(await steps() - to):
                await res("edit.undo", {})

        async def render(name: str, width: int, frame: int = FRAME) -> str:
            if not (out / f"{name}.png").exists():
                await res("render.frame.run", {"frame": frame, "width": width, "output": "file", "path": str(out / f"{name}.png"), "onConflict": "overwrite"})
            return name

        cases = {k: v for k, v in case_list().items() if only is None or only in k}
        before = await steps()
        for label, spec in cases.items():
            await build(spec)
            for width in spec.get("widths", PRESET_WIDTHS):
                await render(f"render-{label}-{width}", width)
                await render(f"render-{label}-{width}-next", width, FRAME + spec.get("later", 1))
                if width <= 960 and "kind" not in spec:
                    await render(f"render-{label}-{width}-large", 4 * width)
            await clear(before)
        for width in sorted({w for v in cases.values() for w in v.get("widths", PRESET_WIDTHS)}):
            at = await place(width)
            for smooth in (False, True):
                await res("fx.renderer.options.set", {"values": {"interactiveAntialiasing": smooth}})
                ground = f"{backend}-ground-{width}-{'smooth' if smooth else 'hard'}"
                (out / f"{ground}-view.png").write_bytes(await shot())
                for label, spec in cases.items():
                    if width not in spec.get("widths", PRESET_WIDTHS):
                        continue
                    kind = spec.get("kind")
                    await build(spec)
                    await asyncio.sleep(0.4)
                    png = await shot()
                    name = f"{backend}-{label}-{width}-{'smooth' if smooth else 'hard'}"
                    (out / f"{name}-view.png").write_bytes(png)
                    got = await summary()
                    shown = got.get("effects") or {}
                    row = {"name": f"{label}, {width} px, antialiasing {'on' if smooth else 'off'} ({backend})", "file": name, "case": label,
                           "kind": kind, "backend": backend, "width": width, "height": round(width * 9 / 16), "antialias": smooth, "at": list(at),
                           "ground": ground, "render": f"render-{label}-{width}", "next": f"render-{label}-{width}-next", "shows": shown.get("shows")}
                    if width <= 960 and kind is None:
                        row["hard"] = f"render-{label}-{width}-large"
                    if smooth and kind is None:
                        row["twin"] = name.replace("-smooth", "-hard")
                    if kind == "blur":
                        row["radiusPx"] = round(spec["around"][0][1]["radius"] * width / 1920, 2)
                    rows.append(judge(row, out))
                    run.check(shown.get("shows") == "tree" and not shown.get("label"), f"{row['name']}: the view draws it itself", shown)
                    run.check(got.get("backend") == backend and not got.get("lastError"), f"{row['name']}: drawn by that back end, no error", [got.get("backend"), got.get("lastError")])
                    run.check(row["ok"], row["name"], {k: row.get(k) for k in ("figures", "control", "bound", "hardMean", "againstHard")})
                    await clear(before)
    return rows


def one(app: str, out: Path, backend: str, run, only: str | None) -> list:
    user = Path(tempfile.mkdtemp(prefix="tt-c73b-views-"))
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
            return asyncio.run(session_run(d["endpoint"], d["token"], run, out, backend, only))
        finally:
            e2e.stop(proc)


def show(rows: list, pairs: list) -> None:
    for r in rows:
        f = r["figures"]
        print(f"{'ok   ' if r['ok'] else 'FAIL '}{r['name']}: inside {f['inner995']} of {f['innerPixels']} px (bound {r['bound']['inside']}), mean {f['mean']} "
              f"of {f['pixels']} (bound {r['bound']['mean']}, hard {r.get('hardMean', '-')}), control {r['control']['mean']}, worst {f['worst']}")
    for p in pairs:
        if p["judged"] or not p["ok"]:
            print(f"{'ok   ' if p['ok'] else 'FAIL '}{p['name']}: {p['worst']}, {p['over']} px over {BACKENDS}")


def main() -> int:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--recheck":
        out = Path(args[1])
        rows = [judge(r, out) for r in json.loads((out / "rows.json").read_text(encoding="utf-8"))["rows"]]
        pairs = between(rows, out)
        show(rows, pairs)
        return 0 if rows and all(r["ok"] for r in rows + pairs) else 1
    backends, only = ["webgl2", "webgpu"], None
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
            rows += one(app, out, backend, run, only)
        except BaseException as ex:  # noqa: BLE001 - reported as a failure with its text
            while isinstance(ex, BaseExceptionGroup):
                ex = ex.exceptions[0]
            run.check(False, f"the {backend} session ran", repr(ex))
    want = len(backends) * 2 * sum(len(v.get("widths", PRESET_WIDTHS)) for k, v in case_list().items() if only is None or only in k)
    run.check(len(rows) == want, f"{want} rows ran", len(rows))
    pairs = between(rows, out)
    for p in pairs:
        run.check(p["ok"], p["name"], p)
    manifest = {"kind": "toontown.c73b.particle-views", "platform": sys.platform, "backends": backends,
                "seconds": round(time.monotonic() - started, 1), "rows": len(rows), "failures": run.failures}
    (out / "rows.json").write_text(json.dumps({"rows": rows, "pairs": pairs}, indent=1) + "\n", encoding="utf-8")
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    show(rows, pairs)
    print(json.dumps({k: v for k, v in manifest.items() if k != "failures"}, indent=1), len(run.failures), "failures")
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
