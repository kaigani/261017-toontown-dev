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
- `translucent`: the rectangle painted with the translucent colour (design note 12 §6: overlaps at a fold are drawn
  twice by the window and once by the kernel, so this case's difference is reported with its figure).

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
edge) the largest channel difference (`colourMaxDiff`) and the pixels differing by more than 8 (`colourOver8`): the
translucent case's overlap at a fold. Output: `raster.json` (kind
`toontown.c63b.skin-raster`) and each pair of images.
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import contextlib
import importlib.util
import json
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


def compare(view_png: bytes, kernel_png: bytes) -> dict:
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
    # Colour inside the skin (both masks, more than the tolerance from the kernel's edge): reported, not judged (the
    # translucent case's overlap at a fold is drawn twice by the view, design note 12 §6).
    inner = [(x, y) for y in range(kh) for x in range(kw) if vm[y][x] and km[y][x] and dist[y][x] > TOLERANCE_PX]
    cdiff = [max(abs(vrows[y][4 * x + c] - krows[y][4 * x + c]) for c in range(3)) for x, y in inner]
    beyond = sum(1 for x, y in differing if dist[y][x] > TOLERANCE_PX)
    return {"size": [kw, kh], "viewArea": sum(map(sum, vm)), "kernelArea": sum(map(sum, km)),
            "colourMaxDiff": max(cdiff, default=0), "colourOver8": sum(1 for d in cdiff if d > 8),
            "kernelOnBorder": on_border, "differing": len(differing), "worstEdgeDistancePx": worst,
            "beyondTolerance": beyond,
            "background": {"view": vbg, "kernel": kbg}, "pass": beyond == 0}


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
            listed = await cmd("element.list", {})
            listed = listed.get("elements") if isinstance(listed, dict) else listed
            everything = [e["id"] for e in listed or [] if e.get("type") != "camera"]
            await cmd("element.visibility.set", {"elementIds": everything, "scope": "scene", "visible": False})

            async def vector_skin(colour):
                el = (await cmd("element.create", {"type": "drawing"})).get("elementIds")[0]
                await cmd("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
                await cmd("app.context.set", {"elementId": el, "frame": 1})
                await cmd("draw.rectangle.add", {"from": {"x": -100, "y": -200}, "to": {"x": 100, "y": 200},
                                                 "layer": "new"})
                await cmd("colour.paint.apply", {"points": [{"x": 0, "y": 0}], "colourId": colour,
                                                 "elementId": el, "frame": 1})
                return el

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
                        # The skin drawn: no notice line (pending or cancelled), and the view's summary settled.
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
                        view_png, clip = capture_frame(cdp)
                        w, h, _ = decode_png(view_png)
                        kernel = await cmd("render.frame.run", {"frame": 1, "width": w, "height": h, "output": "inline"})
                        kernel_png = base64.b64decode(kernel["data"])
                        name = f"{backend}-{kind}-{quality}-{pose}"
                        (out / f"{name}-view.png").write_bytes(view_png)
                        (out / f"{name}-kernel.png").write_bytes(kernel_png)
                        result = compare(view_png, kernel_png)
                        cases.append({"backend": backend, "skin": kind, "quality": quality, "pose": pose, "clip": clip,
                                      **result})
                        print(json.dumps(cases[-1]), flush=True)
                await cmd("anim.skeleton.delete", {"skeletonId": sk, "keepSkin": True})
                await cmd("element.visibility.set", {"elementIds": [el], "scope": "scene", "visible": False})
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
    rec["pass"] = all(c.get("pass") for c in rec["cases"] if c["skin"] != "translucent")
    (out / f"raster-{a.backend}.json").write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: rec[k] for k in ("backend", "backendSeen", "pass")}))
    return 0 if rec["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
