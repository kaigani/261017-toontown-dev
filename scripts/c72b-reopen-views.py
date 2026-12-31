"""M7 C7.2b, ruling G-47 item 1 (finding C72B-R1L-01; docs/canvas-format.md §24.8): a view shows the project that is open,
not the one that was open before it, on pixels.

Usage: python scripts/c72b-reopen-views.py <toontown binary, absolute> <out dir> [--backend webgl2|webgpu] [--view ID]
       [--case NAME]

A project is saved as A. With a view on the screen all the time (a view that is hidden and shown is made again, and
shows the right picture whatever it kept):

- `reopened`, `reopened with effects`: changed in many steps, saved as B, A opened again, changed in fewer steps in another
  way: the revisions are below the ones the view has shown.
- `same steps`: changed, saved as B, A opened again, changed in the same steps with other values: the same drawing id, at the
  same revision of it and of the project.
- `particles, same steps` (the Camera view, the one that draws particles: the Drawing view shows one drawing; M7 C7.3b): the same with a particle effect that A has: another seed and more
  particles, B saved, A opened again, a third seed in the same steps: the same block, at the same revision of it.
- `new project`: a new project in place of A, with shapes of its own.
- `checkpoint`: changed, a checkpoint made before the change restored.
- `held stroke` (Camera and Drawing view; Windows, a real press): B on the screen, at a higher revision than A; a brush stroke held
  while an agent opens A, then let go (ruling G-49). The opening waits for the release, finds the stroke in B and is refused
  (`project.unsavedChanges`): B stays open with one step more, and the view shows it.
- `held stroke, saved`: the same with an opening that saves first. It goes through right after the release: A is open without a step,
  and nothing of the stroke is left on the canvas, though its commit was answered at a revision A does not have.

Judged: the Camera view against the final renderer's picture at 960 px, inside shapes, as scripts/c72b-effect-views.py
does, with its bounds (with particles, whose sprites are laid at whole places of a picture, 995 of 1000 pixels: 06's design note 7 §5). The Drawing, Top and Side views, which the renderer does not draw, against themselves made again (another
view shown and this one again): every pixel equal. Each also against its own capture from before the project changed, which
must fail the same judgement.

Receipts: `rows.json`, `manifest.json` (kind `toontown.c72b.reopen-views`), the captures. Exit 0 when every row holds.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import io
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
e6, e2e, c42, rc, image, edges = views.e6, views.e2e, views.c42, views.rc, views.image, views.edges

from mcp import ClientSession  # noqa: E402
from mcp.types import ListRootsResult, Root  # noqa: E402

CAMERA = "cameraView"
VIEWS = (CAMERA, "drawingView", "topView", "sideView")
CASES = ("reopened", "reopened with effects", "same steps", "particles, same steps", "new project", "checkpoint", "held stroke", "held stroke, saved")
#: The views a drawing tool draws in.
STROKES = (CAMERA, "drawingView")
#: Inside a sprite, against the final renderer (scripts/c73b-particle-views.py `INSIDE` and one).
PARTICLES = 4
WIDTH = 960
FRAME = 4


def judge_camera(view: bytes, final: bytes, at: tuple, bound: int, share: float = 1.0) -> dict:
    """The view inside shapes against the final picture, the camera frame's own outline left out; `worst`: of that share
    of the pixels."""
    import numpy as np
    seen, want = image(view), image(final)
    h, w = seen.shape[:2]
    (x0, y0), b = at, views.BORDER
    left, top = max(0, -x0) + b, max(0, -y0) + b
    right, bottom = min(want.shape[1], w - x0) - b, min(want.shape[0], h - y0) - b
    want, seen = want[top:bottom, left:right], seen[y0 + top:y0 + bottom, x0 + left:x0 + right]
    off = np.abs(want - seen).max(axis=2)[~edges(want)]
    return {"pixels": int(off.size), "worst": int(np.quantile(off, share)), "over": int((off > bound).sum()), "bound": bound}


def judge_self(view: bytes, again: bytes) -> dict:
    import numpy as np
    a, b = image(view), image(again)
    if a.shape != b.shape:
        return {"pixels": 0, "worst": 255, "over": -1, "bound": 0}
    off = np.abs(a - b).max(axis=2)
    return {"pixels": int(off.size), "worst": int(off.max()), "over": int((off > 0).sum()), "bound": 0}


async def session_run(endpoint: str, token: str, run, out: Path, work: Path, backend: str, view_ids: list, cases: list, port: int) -> list:
    rows: list = []
    async with contextlib.AsyncExitStack() as stack:
        client = await stack.enter_async_context(
            e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {token}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(endpoint, http_client=client))

        async def roots(_ctx):
            return ListRootsResult(roots=[Root(uri=out.resolve().as_uri()), Root(uri=work.resolve().as_uri())])

        s = await stack.enter_async_context(ClientSession(streams[0], streams[1], list_roots_callback=roots))
        await s.initialize()
        await e2e.gui_tree(s, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the attached GUI is up")

        async def res(cid, params=None):
            env = await rc(s, cid, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{cid}: {json.dumps(env)[:500]}")
            return env.get("result") or {}

        async def job(cid, params):
            started = await res(cid, params)
            if "jobId" not in started:
                return
            got = await res("job.wait", {"jobId": started["jobId"], "timeoutMs": 60000})
            got = got.get("record") or got
            if got.get("state") != "succeeded":
                raise RuntimeError(f"{cid}: {json.dumps(got)[:500]}")

        async def save(name: str) -> None:
            await job("project.saveAs", {"path": str(work / f"{name}.animpkg"), "onExists": "overwrite"})

        async def open_(name: str) -> None:
            await job("project.open", {"path": str(work / f"{name}.animpkg"), "onUnsaved": "fail"})
            await setting()

        async def rectangle(el: str, box: tuple, fill: str) -> None:
            z = await res("draw.rectangle.add", {"elementId": el, "frame": FRAME, "from": {"x": box[0], "y": box[1]},
                                                 "to": {"x": box[2], "y": box[3]}, "layer": "new", "thickness": 6})
            await res("colour.paint.apply", {"objectIds": z["zoneIds"], "colourId": fill})

        made: dict = {}

        async def content(near_box: tuple) -> None:
            """A sheet behind, a near and a far shape: the ids go to `made`."""
            pal = (await res("colour.palette.list"))["palettes"][0]["id"]
            for name, rgba in (("sheet", "#F0E8D0FF"), ("near", "#C04020FF"), ("far", "#20A060FF"), ("ink", "#602080FF")):
                made[f"{name}Colour"] = (await res("colour.swatch.create", {"paletteId": pal, "name": name, "kind": "solid", "value": {"rgba": rgba}}))["colourId"]
            await res("colour.current.set", {"colourId": made["inkColour"]})
            for name, box, z in (("sheet", (-620, -340, 620, 340), -2), ("far", (90, -120, 330, 100), -1), ("near", near_box, 0)):
                el = made[name] = (await res("element.create", {"type": "drawing", "name": name}))["elementIds"][0]
                await res("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
                await rectangle(el, box, made[f"{name}Colour"])
                await res("anim.transform.set", {"nodeIds": [el], "target": "static", "position": {"z": z}})

        shown = {"view": CAMERA}

        async def setting() -> None:
            """What a person has: the near element current at the frame, nothing selected, a tool without marks."""
            await res("view.active.set", {"viewId": shown["view"]})
            await res("app.context.set", {"elementId": made["near"], "frame": FRAME})
            await res("edit.selection.set", {"context": "staging", "ids": []})
            await res("tool.active.set", {"toolId": "grabber"})

        async def change(box: tuple, x: float, effect: tuple | None) -> None:
            """A shape on the near drawing, the far one elsewhere (seen from above and from the side too), an effect."""
            await rectangle(made["near"], box, made["farColour"])
            await res("anim.transform.set", {"nodeIds": [made["far"]], "target": "static", "position": {"x": x, "y": x / 2, "z": -1 - x}})
            if effect:
                await res("fx.create", {"type": effect[0], "childIds": [made["near"], made["far"]], "startFrame": 1, "duration": 24, "params": effect[1]})
            await setting()

        async def flakes(seed: int) -> None:
            """The block of `content`'s particle effect with this seed and more of its particles."""
            fx = made["snow"]
            block = (await res("fx.block.get", {"effectId": fx, "frame": FRAME}))["id"]
            await res("fx.block.seed.set", {"blockId": block, "seed": seed})
            await res("fx.params.set", {"effectId": fx, "frame": FRAME, "values": {"intensity": 20, "scale": 190}})
            await setting()

        async def show(view: str) -> None:
            """The view alone, in the place of every view: one that was away is made again."""
            await res("window.panel.set", {"panelId": view, "visible": True, "floating": False, "focus": True})
            await res("window.panel.move", {"panelId": view, "area": "central"})
            for other in VIEWS:
                if other != view:
                    await res("window.panel.set", {"panelId": other, "visible": False})
            await res("view.active.set", {"viewId": view})
            await asyncio.sleep(0.8)

        async def summary(view: str) -> dict:
            node = c42.find(((await e2e.tree(s)).get("result") or {}).get("root") or {}, lambda n: n.get("id") == f"{view}.canvas") or {}
            try:
                return json.loads(node.get("value") or "{}")
            except json.JSONDecodeError:
                return {}

        async def rest(view: str) -> bytes:
            """The view's own pixels, once three captures in a row are the same."""
            last, same = b"", 0
            for _ in range(60):
                png = c42.png_of(await rc(s, "inspect.screenshot", {"target": view}))
                if not png:
                    raise RuntimeError(f"no capture of {view}")
                same = same + 1 if png == last else 0
                if same == 2:
                    return png
                last = png
                await asyncio.sleep(0.35)
            raise RuntimeError(f"{view} did not settle")

        async def place() -> tuple:
            """The camera frame `WIDTH` device pixels wide with its corner on a whole one: that corner."""
            from PIL import Image
            listed = await res("view.list", {})
            listed = listed.get("views") if isinstance(listed, dict) else listed
            size = next(v["size"] for v in listed if v.get("viewId") == CAMERA)
            ratio = Image.open(io.BytesIO(await rest(CAMERA))).size[0] / size["width"]
            await res("view.transform.reset", {"viewId": CAMERA})
            zoom = 1.0
            for _ in range(4):
                await asyncio.sleep(0.4)
                (x0, _y0), (x1, _y1) = (await summary(CAMERA))["cameraFrame"]
                zoom *= WIDTH / ((x1 - x0) * ratio)
                await res("view.zoom.set", {"viewId": CAMERA, "zoom": zoom})
            for _ in range(3):
                await asyncio.sleep(0.4)
                (x0, y0), _ = (await summary(CAMERA))["cameraFrame"]
                dx, dy = (round(v * ratio) / ratio - v for v in (x0, y0))
                await res("view.pan.set", {"viewId": CAMERA, "by": {"x": dx, "y": dy}})
            await asyncio.sleep(0.4)
            (x0, y0), _ = (await summary(CAMERA))["cameraFrame"]
            return round(x0 * ratio), round(y0 * ratio)

        async def held_open(view: str, row: dict, unsaved: str) -> bytes:
            """A brush stroke held in the view of B while an agent opens A; let go. The view before the stroke."""
            for i in range(4):
                await change((-380 + 40 * i, 60, -300 + 40 * i, 200), 1 + i, None)
            await save("B")
            before = await rest(view)
            await res("tool.active.set", {"toolId": "brush"})
            # Wide: the judgement leaves the edges out, and a thin stroke is nothing else.
            pen = (await res("tool.pen.list"))["currentBrushPenId"]
            await res("tool.pen.set", {"penId": pen, "minSize": 40, "maxSize": 40, "smoothness": 0})
            await asyncio.sleep(0.6)
            page = _load("c43d39reopen", "c43-d39-bindings.py").Cdp(port)
            box = page.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
                          " return {x: b.x, y: b.y, w: b.width, h: b.height, dpr: window.devicePixelRatio || 1}; })()" % view)
            cx, cy = box["x"] + box["w"] / 2, box["y"] + box["h"] / 2
            path = [((cx - 90 + 15 * i) * box["dpr"], (cy + 10 * (i % 3)) * box["dpr"]) for i in range(13)]
            start = (await res("edit.history.get", {}))["position"]
            times: dict = {}
            th = threading.Thread(target=e6.os_drag, args=(e2e.APP_PID["pid"], path, 0.6, 4.0, times))
            th.start()
            asked, opened = None, {}
            while th.is_alive() and "error" not in times:
                since = time.monotonic() - times["press"] if "press" in times else 0.0
                if asked is None and since > 1.6:

                    async def opening() -> dict:
                        env = await rc(s, "project.open", {"path": str(work / "A.animpkg"), "onUnsaved": unsaved})
                        job_id = (env.get("result") or {}).get("jobId")
                        if env.get("status") == "ok" and job_id:
                            got = await res("job.wait", {"jobId": job_id, "timeoutMs": 60000})
                            got = got.get("record") or got
                            env = {"status": got.get("state"), "error": got.get("error")}
                        opened["at"] = time.monotonic()
                        return env

                    asked = asyncio.create_task(opening())
                await asyncio.sleep(0.05)
            th.join()
            if asked is None:
                raise RuntimeError(f"the stroke was not held: {times}")
            env = await asked
            row["opening"] = {"status": env.get("status"), "code": (env.get("error") or {}).get("code"),
                              "secondsAfterTheRelease": round(opened["at"] - times["release"], 2)}
            await asyncio.sleep(1.0)
            project = (await res("app.state.get", {}))["project"]["path"]
            row["shown"] = Path(project).stem
            row["steps"] = (await res("edit.history.get", {}))["position"] - (start if row["shown"] == "B" else 0)
            return before

        async def case(view: str, label: str) -> None:
            shown["view"] = view
            other = "drawingView" if view != "drawingView" else CAMERA
            # An agent may not discard a project's changes: what the case before left goes to a file nobody reads.
            await save("Left")
            await open_("A")
            await show(view)
            await setting()
            if view == CAMERA:
                # Before the project changes: the place is the view's, and a project opened here has the same camera.
                await place()
            await rest(view)
            bound, share = views.BOUNDS["plain"], 1.0
            row: dict = {}
            if label.startswith("held stroke"):
                before = await held_open(view, row, "save" if label.endswith("saved") else "fail")
                await setting()
            elif label.startswith("reopened"):
                fx = label.endswith("effects")
                for i in range(4):
                    await change((-380 + 40 * i, 60, -300 + 40 * i, 200), 1 + i, ("colourTransform", {"multRed": 0.3, "flatten": False}) if fx and i == 0 else None)
                await save("B")
                before = await rest(view)
                await open_("A")
                await change((-300, -260, 40, -150), -2, ("dropShadow", {"colour": "#203050FF", "opacity": 70}) if fx else None)
                bound = views.BOUNDS["shadow"] if fx else bound
            elif label == "same steps":
                await change((-420, 40, -300, 200), 2, None)
                await save("B")
                before = await rest(view)
                await open_("A")
                await change((-200, -300, 100, -150), -2, None)
            elif label == "particles, same steps":
                await open_("Snow")
                await rest(view)
                await flakes(11)
                await save("B")
                before = await rest(view)
                await open_("Snow")
                await flakes(12)
                bound, share = PARTICLES, 0.995
            elif label == "new project":
                await change((-420, 40, -300, 200), 2, None)
                await save("B")
                before = await rest(view)
                kept = dict(made)
                await res("project.create", {"name": "Another", "onUnsaved": "fail"})
                await content((-400, -200, 0, -40))
                await setting()
            else:
                await res("checkpoint.create", {"name": "before"})
                await change((-420, 40, -300, 200), 2, None)
                before = await rest(view)
                await res("checkpoint.restore", {"name": "before"})
                await setting()
            name = f"{backend}-{view}-{label.replace(' ', '-')}"
            row = {"name": f"{label}, {view} ({backend})", "file": name, **row}
            after = await rest(view)
            if view == CAMERA:
                at = await place()
                after = await rest(view)
                await res("render.frame.run", {"frame": FRAME, "width": WIDTH, "output": "file", "path": str(out / f"{name}-want.png"), "onConflict": "overwrite"})
                want = (out / f"{name}-want.png").read_bytes()
                row |= judge_camera(after, want, at, bound, share)
                row["control"] = judge_camera(before, want, at, bound, share)
            else:
                await show(other)
                await show(view)
                await setting()
                want = await rest(view)
                (out / f"{name}-want.png").write_bytes(want)
                row |= judge_self(after, want)
                row["control"] = judge_self(before, want)
            (out / f"{name}-before.png").write_bytes(before)
            (out / f"{name}-view.png").write_bytes(after)
            got = await summary(view)
            row["backend"], row["lastError"] = got.get("backend"), got.get("lastError")
            row["ok"] = row["worst"] <= row["bound"] and row["pixels"] > 5000 and row["control"]["over"] > max(200, 5 * row["over"])
            rows.append(row)
            run.check(row["ok"], row["name"], {k: row.get(k) for k in ("worst", "over", "bound", "control")})
            if label.startswith("held stroke"):
                want = ("A", 0, None) if label.endswith("saved") else ("B", 1, "project.unsavedChanges")
                run.check((row["shown"], row["steps"], row["opening"]["code"]) == want, f"{row['name']}: the project, its new steps, the refusal",
                          [row["shown"], row["steps"], row["opening"]])
                run.check(row["opening"]["secondsAfterTheRelease"] >= 0, f"{row['name']}: the opening waited for the release", row["opening"])
                print(f"note {row['name']}: the opening {row['opening']}, then {row['shown']} is open with {row['steps']} new steps", flush=True)
            run.check(row["backend"] == backend and not row["lastError"], f"{row['name']}: drawn by that back end, no error", [row["backend"], row["lastError"]])
            if label == "new project":
                made.clear()
                made.update(kept)

        await res("project.create", {"name": "Reopen", "onUnsaved": "fail"})
        await content((-260, -120, -60, 80))
        await res("edit.history.get", {})
        await save("A")
        # A with a particle effect, for its own case.
        made["snow"] = (await res("fx.create", {"type": "natureParticles", "name": "Snow", "startFrame": 1, "duration": 24}))["effectIds"][0]
        # Snow that has fallen for 60 frames: a new block's rain from frame 1 has not reached the frame at FRAME.
        first = (await res("fx.block.get", {"effectId": made["snow"], "frame": 1}))["id"]
        await res("fx.block.type.set", {"blockId": first, "type": "snow"})
        await res("fx.block.set", {"blockId": first, "values": {"simulationStart": -60}})
        await save("Snow")
        for view in view_ids:
            for label in cases:
                if (label.startswith("held stroke") and view not in STROKES) or (label.startswith("particles") and view != CAMERA):
                    continue
                try:
                    await case(view, label)
                except Exception as ex:  # noqa: BLE001 - a case that did not run is a failure with its reason
                    run.check(False, f"{label}, {view} ({backend}) ran", repr(ex))
    return rows


def one(app: str, out: Path, backend: str, run, view_ids: list, cases: list) -> list:
    user = Path(tempfile.mkdtemp(prefix="tt-c72b-reopen-"))
    (user / "Settings").mkdir(parents=True)
    (user / "work").mkdir()
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    port = 9243 if backend == "webgl2" else 9244
    env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={port}",
           "WEBVIEW2_USER_DATA_FOLDER": str(user / "webview2")}
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                                 "--canvas-backend", backend], stdout=log, stderr=subprocess.STDOUT, env=env)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            return asyncio.run(session_run(d["endpoint"], d["token"], run, out, user / "work", backend, view_ids, cases, port))
        finally:
            e2e.stop(proc)


def main() -> int:
    args = sys.argv[1:]
    picked: dict = {"--backend": ["webgl2", "webgpu"], "--view": list(VIEWS), "--case": list(CASES)}
    for flag, all_ in list(picked.items()):
        if flag in args:
            i = args.index(flag)
            if args[i + 1] not in all_:
                print(__doc__)
                return 2
            picked[flag] = args[i + 1:i + 2]
            del args[i:i + 2]
    if len(args) != 2:
        print(__doc__)
        return 2
    app, out = args[0], Path(args[1]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    run = e2e.Run(out)
    rows: list = []
    started = time.monotonic()
    if sys.platform == "win32":
        e6.dpi_aware()
    for backend in picked["--backend"]:
        try:
            rows += one(app, out, backend, run, picked["--view"], picked["--case"])
        except BaseException as ex:  # noqa: BLE001 - reported as a failure with its text
            while isinstance(ex, BaseExceptionGroup):
                ex = ex.exceptions[0]
            run.check(False, f"the {backend} session ran", repr(ex))
    want = len(picked["--backend"]) * sum(1 for v in picked["--view"] for c in picked["--case"] if (not c.startswith("held stroke") or v in STROKES) and (not c.startswith("particles") or v == CAMERA))
    run.check(len(rows) == want, f"{want} rows ran", len(rows))
    manifest = {"kind": "toontown.c72b.reopen-views", "platform": sys.platform, "backends": picked["--backend"],
                "seconds": round(time.monotonic() - started, 1), "rows": len(rows), "failures": run.failures}
    (out / "rows.json").write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    for r in rows:
        print(f"{'ok   ' if r['ok'] else 'FAIL '}{r['name']}: worst {r['worst']} ({r['over']} px over {r['bound']}), the picture before "
              f"{r['control']['worst']} ({r['control']['over']} px)")
    print(json.dumps({k: v for k, v in manifest.items() if k != "failures"}, indent=1), len(run.failures), "failures")
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
