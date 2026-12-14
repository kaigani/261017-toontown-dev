"""M6 C6.3b, ruling F-95 (plan §9; design note 13 §8): E4's bone part built and posed interactively, in both forms.

Usage: python scripts/c63b-e4-interactive.py <toontown binary> <out dir> [--mode os|mcp]

`--mode os` (Windows workstation): every gesture is real OS input (a real drag through the Camera view's canvas, Alt
held for the new chain), found through the webview's debugging port. `--mode mcp`: every gesture is an agent's
`pointer` gesture played by the window (attached mode). The tool is chosen with `anim.tool.set` in both (the palette's
clicks are D-39 rows).

E4's rig (C6.3a's bone part: a chain Upper -> Lower and a freestanding Tail) made by the person's gestures:

1. A drawing "Body" selected; the Bone creator's first drag P0 -> P1 makes the skeleton (05 line 971: none active, a
   drawing selected) and Upper from P0 to P1.
2. The second drag, released at Q2, chains Lower to Upper (root at Upper's tip, tip at Q2).
3. A drag P3 -> Q3 with Alt held (the new-chain modifier, SI-246) makes the freestanding Tail.
4. At frame 12, the Bone manipulator: Lower's body dragged from its middle A to B (A turned 30 degrees about Lower's
   root), and Tail's tip handle dragged to R.

The expected angles come from the gesture's own geometry, computed here (F-95: not from the product's answer): an angle
seen from c to p in view pixels is atan2(-(p.y - c.y), p.x - c.x) (the view's y runs down; the Camera view maps the
skeleton's plane by a uniform scale, so angles in view pixels are angles in skeleton space). Upper's rest rotation is
angle(P0, P1); Lower's direction angle(P1, Q2); Tail's angle(P3, Q3) (read as each bone's world rotation: unkeyed
channels are the rest values). The manipulator's body
drag adds angle(r, B) - angle(r, A) to the bone's direction (05 line 973: the body's drag rotates); its tip drag points
the bone at the release: angle(root, R). In the OS form each point is placed on a device pixel, so the page receives it
exactly (the expected values use the placed points). Checked through `anim.evaluate` (each bone's animated rotation)
within 1e-6 degrees.

The C6.3 fix pass's rows (ruling F-131 items 1 and 2):
- **Mid-drag captures, OS form** (item 1: views update live during a drag). Body carries a pencil line along Upper and
  Lower (the skin). Three drags are held before their release: the Bone creator's second drag (the bone being drawn),
  the manipulator's body drag of Lower and a natural movement (inverse: Lower's tip dragged). Each held drag captures
  the Camera view before the press, at the drag's middle (held 0.8 s) and after the commit. A drag is live when the
  middle differs from both the before and the after captures: more than 50 pixels apart by more than 32 in a channel.
  The skin follows when the near-black pixels (the line's colour) differ too: more than 30 pixels.
- **Click-select, both forms** (item 2): with the manipulator, a click on Tail's body selects Tail alone, and a click in
  empty space clears the selection; neither adds an undo step.

Round 3's rows (ruling F-145 item 1, C63B-R3L-02; design note 13 §12), OS form: with box highlighting and Show outline
on selection on, Lower and the skin Body selected together, a manipulator body drag of Lower and a natural movement
(inverse) drag of Lower's tip are each held at their last point and then released without moving the pointer. The held
and the released Camera view are equal: 0 pixels differ in any channel (the fill, the bones, Body's outline and its
box). (The Bone creator's drag is not among them: a new bone changes the skin's weights, so the skin is weighed again
after its release by design; design note 13 §11.)

Output: `e4-interactive-<mode>.json` (kind `toontown.c63b.e4-interactive`) and, in the OS form, the captures.
"""

from __future__ import annotations

import argparse
import asyncio
import contextlib
import importlib.util
import json
import math
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("d39", ROOT / "scripts" / "c43-d39-bindings.py")
d39 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d39)
e2e = d39.e2e

VIEW = "cameraView"
TOLERANCE = 1e-6


def angle(c, p) -> float:
    return math.degrees(math.atan2(-(p[1] - c[1]), p[0] - c[0]))


def wrap(a: float) -> float:
    return (a + 180.0) % 360.0 - 180.0


raster_spec = importlib.util.spec_from_file_location("raster", ROOT / "scripts" / "c63b-skin-raster.py")
raster = importlib.util.module_from_spec(raster_spec)
raster_spec.loader.exec_module(raster)

LIVE_PIXELS = 50
LIVE_DIFF = 32
SKIN_PIXELS = 30


def exact(a: bytes, b: bytes) -> int:
    """Pixels that differ in any channel at all (-1 when the sizes differ)."""
    aw, ah, ar = raster.decode_png(a)
    bw, bh, br = raster.decode_png(b)
    if (aw, ah) != (bw, bh):
        return -1
    return sum(1 for y in range(ah) for x in range(4 * aw) if x % 4 != 3 and ar[y][x] != br[y][x])


def differ(a: bytes, b: bytes) -> dict:
    """Pixels more than LIVE_DIFF apart in a channel, and near-black pixels (the skin's line) in one image only."""
    aw, ah, ar = raster.decode_png(a)
    bw, bh, br = raster.decode_png(b)
    if (aw, ah) != (bw, bh):
        return {"error": "sizes differ", "pixels": 0, "skin": 0}
    n = k = 0
    for y in range(ah):
        ra, rb = ar[y], br[y]
        for x in range(aw):
            i = 4 * x
            if max(abs(ra[i + c] - rb[i + c]) for c in range(3)) > LIVE_DIFF:
                n += 1
            if (max(ra[i:i + 3]) < 60) != (max(rb[i:i + 3]) < 60):
                k += 1
    return {"pixels": n, "skin": k}


class Input:
    """The gesture's input in one form: real OS input (through the D-39 table's own drag) or an agent's pointer."""

    def __init__(self, mode: str, session):
        self.mode = mode
        self.s = session
        self.cdp = d39.Cdp(d39.CDP_PORT) if mode == "os" else None
        self.gesture_answer = None

    def snap(self, q):
        """The point the page receives: in the OS form, the nearest device pixel."""
        if self.cdp is None:
            return q
        box = self.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]')"
                          ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()"
                          % VIEW)
        return tuple(round((box[k] + v) * box["dpr"]) / box["dpr"] - box[k] for k, v in zip(("x", "y"), q))

    async def drag(self, tool: str, pts: list, mods: list) -> str:
        if self.mode == "os":
            return await d39.Table.input_gesture(self, VIEW, tool, pts, mods)
        return await d39.McpTable.input_gesture(self, VIEW, tool, pts, mods)

    def capture(self) -> bytes:
        r = self.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
                        " return {x: b.x, y: b.y, width: b.width, height: b.height}; })()" % VIEW)
        raw = self.cdp.call("Page.captureScreenshot", {"format": "png", "clip": {**r, "scale": 1}})["result"]["data"]
        import base64
        return base64.b64decode(raw)

    def held_drag(self, pts: list, mid: int, on_mid) -> str:
        """A real left drag through view points, held 0.8 s at point `mid` while `on_mid()` runs (OS form only)."""
        box = self.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]')"
                          ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()"
                          % VIEW)
        client = [((box["x"] + q[0]) * box["dpr"], (box["y"] + q[1]) * box["dpr"]) for q in pts]
        h = d39.front()
        origin = d39.wintypes.POINT(0, 0)
        d39.u32.ClientToScreen(h, d39.ctypes.byref(origin))
        d39.u32.SetCursorPos(int(origin.x + client[0][0]), int(origin.y + client[0][1]))
        time.sleep(0.1)
        d39.e6._send_button(True)
        try:
            for i, (x, y) in enumerate(client[1:], 1):
                time.sleep(0.03)
                d39.u32.SetCursorPos(int(origin.x + x), int(origin.y + y))
                if i == mid:
                    time.sleep(0.8)
                    on_mid()
            time.sleep(0.05)
        finally:
            d39.e6._send_button(False)
        return f"a real drag through {len(pts)} points, held at point {mid}"


async def run(app: str, mode: str, out: Path) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c63b-e4-"))
    user = work / "user"
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000,
                                      "maxInlineImagePx": 2048, "maxInlineBytes": 52428800, "askInApp": True,
                                      "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = work / "discovery.json"
    if mode == "os":
        os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={d39.CDP_PORT}"
        os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(work / "webview2")
    log = open(work / "app.log", "ab")
    proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery)],
                            stdout=log, stderr=subprocess.STDOUT)
    e2e.APP_PID["pid"] = proc.pid
    rec: dict = {"mode": mode, "checks": []}

    def check(name, ok, detail=None):
        rec["checks"].append({"name": name, "ok": bool(ok), "detail": detail})
        print(("ok   " if ok else "FAIL ") + name, detail if not ok else "", flush=True)

    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
                headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
            await s.initialize()

            async def cmd(n, p):
                env = await e2e.run_cmd(s, n, p)
                if env.get("status") != "ok":
                    raise RuntimeError(f"{n} {p}: {json.dumps(env)[:600]}")
                return env.get("result") if env.get("result") is not None else {}

            async def summary():
                answer = await e2e.call(s, "inspect_ui", {"target": "window", "depth": 32})
                root = (answer.get("result") or answer).get("root") or {}
                try:
                    return json.loads((d39.McpTable.node(root, f"{VIEW}.canvas") or {}).get("value") or "{}")
                except ValueError:
                    return {}

            async def skeletons():
                listed = await cmd("element.list", {})
                listed = listed.get("elements") if isinstance(listed, dict) else listed
                return [e["id"] for e in listed or [] if e.get("type") == "skeleton"]

            async def committed(before, read, what):
                for _ in range(80):
                    now = await read()
                    if now != before:
                        return now
                    await asyncio.sleep(0.25)
                raise RuntimeError(f"no commit after {what}")

            await cmd("project.create", {"name": "E4i", "onUnsaved": "fail"})
            body = (await cmd("element.create", {"type": "drawing", "name": "Body"}))["elementIds"][0]
            await cmd("element.drawing.create", {"elementId": body, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            await cmd("window.panel.set", {"panelId": VIEW, "visible": True})
            await cmd("view.active.set", {"viewId": VIEW})
            await cmd("app.context.set", {"elementId": body, "frame": 1})
            await cmd("edit.selection.set", {"context": "staging", "ids": [body]})
            await cmd("anim.tool.set", {"tool": "boneCreate"})
            await asyncio.sleep(1.5)
            frame_ = None
            for _ in range(40):
                frame_ = (await summary()).get("cameraFrame")
                if frame_:
                    break
                await asyncio.sleep(0.25)
            (x0, y0), (x1, y1) = frame_
            cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
            inp = Input(mode, s)
            sn = inp.snap
            p0, p1 = sn((cx + 3.3, cy + 70.6)), sn((cx + 21.7, cy - 38.2))
            q2 = sn((cx + 88.4, cy - 97.1))
            p3, q3 = sn((cx - 131.2, cy + 52.9)), sn((cx - 183.6, cy + 11.4))
            rec["points"] = {"P0": p0, "P1": p1, "Q2": q2, "P3": p3, "Q3": q3}

            def line(a, b, n=10):
                return [(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n) for i in range(n + 1)]

            # 1-2: Upper (the skeleton made with it), Lower chained.
            before = await skeletons()
            rec["upperInput"] = await inp.drag("boneCreate", [p0] + line(p0, p1)[1:-1] + [p1], [])
            sks = await committed(before, skeletons, "the first Bone creator drag")
            check("the first drag made one skeleton (none active, a drawing selected)", len(sks) == 1, sks)
            sk = sks[0]

            async def bones():
                return [b["id"] for b in (await cmd("anim.skeleton.get", {"skeletonId": sk})).get("bones") or []]

            b1 = await bones()
            start2 = sn((p1[0] + 12.0, p1[1] - 4.0))
            live: dict = {}
            rec["live"] = live

            async def held(name: str, tool: str, pts: list, commit, at: int | None = None) -> None:
                """Item 1's row: the drag held at point `at` (its middle by default), the view captured before, then
                and after the commit."""
                await asyncio.sleep(1.0)
                before = inp.capture()
                shots: dict = {}
                mid = len(pts) // 2 if at is None else at
                rec[f"{name}Input"] = inp.held_drag(pts, mid, lambda: shots.update(mid=inp.capture()))
                await commit()
                await asyncio.sleep(1.5)
                after = inp.capture()
                for k, v in (("before", before), ("mid", shots.get("mid") or b""), ("after", after)):
                    (out / f"live-{name}-{k}.png").write_bytes(v)
                r = {"midVsBefore": differ(before, shots["mid"]), "midVsAfter": differ(shots["mid"], after)}
                r["live"] = r["midVsBefore"]["pixels"] > LIVE_PIXELS and r["midVsAfter"]["pixels"] > LIVE_PIXELS
                r["skinFollows"] = r["midVsBefore"]["skin"] > SKIN_PIXELS
                live[name] = r
                print(name, json.dumps(r), flush=True)

            if mode == "os":
                await held("creator", "boneCreate", line(start2, q2),
                           lambda: committed(b1, bones, "the second Bone creator drag"))
                b2 = await bones()
                check("mid-drag, the Bone creator: the bone being drawn is shown before the release",
                      live["creator"]["live"], live["creator"])
            else:
                rec["lowerInput"] = await inp.drag("boneCreate", line(start2, q2), [])
                b2 = await committed(b1, bones, "the second Bone creator drag")
            rec["tailInput"] = await inp.drag("boneCreate", line(p3, q3), ["alt"])
            b3 = await committed(b2, bones, "the Alt drag")
            check("three bones, in creation order", len(b3) == 3, b3)
            upper, lower, tail = b3[0], b3[1], b3[2]
            got = await cmd("anim.skeleton.get", {"skeletonId": sk})
            parents = {b["id"]: b.get("parentBoneId") for b in got.get("bones") or []}
            check("Lower is chained to Upper; Tail is freestanding (Alt)",
                  parents.get(lower) == upper and parents.get(tail) is None, parents)

            # Unkeyed, a bone's channels are its rest values (05 §13.2); its world direction is the sum of its own
            # and its parents' rotations: Upper's angle(P0, P1), Lower's angle(P1, Q2), Tail's angle(P3, Q3).
            want_rest = {upper: angle(p0, p1), lower: angle(p1, q2), tail: angle(p3, q3)}
            ev = await cmd("anim.evaluate", {"nodeIds": [upper, lower, tail], "frames": [1]})
            nodes = dict(zip([upper, lower, tail], ev["frames"][0]["nodes"]))
            rest_rows = {b: (nodes[b]["world"]["rotation"], want_rest[b]) for b in (upper, lower, tail)}
            worst = max(abs(wrap(g - w)) for g, w in rest_rows.values())
            rec["rest"] = {"rows": rest_rows, "worst": worst}
            check(f"the rest rotations made by the drags read back within {TOLERANCE} degrees", worst <= TOLERANCE,
                  rest_rows)

            # The skin (item 1's rows): a pencil line along Upper and Lower in Body's drawing units (a field is 100 units,
            # y up: the skeleton's and the drawing's spaces at their default placement).
            chain = {b["id"]: b["current"] for b in (await cmd("anim.skeleton.get", {"skeletonId": sk})).get("bones") or []}
            ends = [chain[upper]["rootWorld"], chain[upper]["tipWorld"], chain[lower]["tipWorld"]]
            line_pts = []
            for u, v in zip(ends, ends[1:]):
                for i in range(30):
                    t = i / 30
                    line_pts.append({"x": 100 * (u["x"] + (v["x"] - u["x"]) * t),
                                     "y": 100 * (u["y"] + (v["y"] - u["y"]) * t)})
            line_pts.append({"x": 100 * ends[-1]["x"], "y": 100 * ends[-1]["y"]})
            await cmd("draw.stroke.add", {"elementId": body, "frame": 1, "kind": "pencil", "points": line_pts,
                                          "fit": False, "thickness": 6,
                                          "colourId": 'palette:"Default"/swatch:"Colour 2"'})
            await cmd("edit.selection.set", {"context": "staging", "ids": []})

            # 4: the manipulator at frame 12.
            await cmd("app.context.set", {"frame": 12})
            await cmd("anim.tool.set", {"tool": "boneManipulate"})
            await cmd("edit.selection.set", {"context": "staging", "ids": [lower]})
            await asyncio.sleep(0.8)
            a = sn(((p1[0] + q2[0]) / 2, (p1[1] + q2[1]) / 2))
            # B: A turned 30 degrees (counter-clockwise on screen) about Lower's root P1.
            rad = math.radians(30.0)
            dx, dy = a[0] - p1[0], -(a[1] - p1[1])
            b = sn((p1[0] + dx * math.cos(rad) - dy * math.sin(rad), p1[1] - (dx * math.sin(rad) + dy * math.cos(rad))))
            keys_before = json.dumps(await cmd("anim.evaluate", {"nodeIds": [lower, tail], "frames": [12]}))

            async def posed():
                return json.dumps(await cmd("anim.evaluate", {"nodeIds": [lower, tail], "frames": [12]}))

            if mode == "os":
                await held("manipulator", "boneManipulate", line(a, b),
                           lambda: committed(keys_before, posed, "the manipulator's body drag"))
                after_lower = await posed()
                check("mid-drag, the manipulator: the bones and the skin follow the pointer before the release",
                      live["manipulator"]["live"] and live["manipulator"]["skinFollows"], live["manipulator"])
            else:
                rec["lowerPoseInput"] = await inp.drag("boneManipulate", line(a, b), [])
                after_lower = await committed(keys_before, posed, "the manipulator's body drag")
            await cmd("edit.selection.set", {"context": "staging", "ids": [tail]})
            await asyncio.sleep(0.8)
            r = sn((q3[0] - 20.4, q3[1] - 61.7))
            rec["tailPoseInput"] = await inp.drag("boneManipulate", line(q3, r), [])
            await committed(after_lower, posed, "the manipulator's tip drag")
            lower_abs = angle(p1, q2) + angle(p1, b) - angle(p1, a)
            want_pose = {lower: wrap(lower_abs - angle(p0, p1)), tail: angle(p3, r)}
            ev = await cmd("anim.evaluate", {"nodeIds": [lower, tail], "frames": [12]})
            nodes = dict(zip([lower, tail], ev["frames"][0]["nodes"]))
            pose_rows = {k: (nodes[k]["animated"]["rotation"], want_pose[k]) for k in (lower, tail)}
            worst = max(abs(wrap(g - w)) for g, w in pose_rows.values())
            rec["pose"] = {"rows": pose_rows, "worst": worst}
            check(f"the poses made by the manipulator's drags read back within {TOLERANCE} degrees at frame 12",
                  worst <= TOLERANCE, pose_rows)

            # Item 2: a click with a bone tool selects the bone under it; a click in empty space clears the selection;
            # neither is an undo step. Tail's body middle at frame 12: from P3 along angle(P3, R), half its length.
            async def steps_n():
                return len((await cmd("edit.history.get", {"limit": 1000})).get("entries") or [])

            async def selected():
                return (await cmd("edit.selection.get", {"context": "staging"})).get("ids") or []

            await cmd("edit.selection.set", {"context": "staging", "ids": [lower]})
            await asyncio.sleep(0.8)
            n0 = await steps_n()
            half = math.dist(p3, q3) / 2
            ta = math.radians(angle(p3, r))
            tail_mid = sn((p3[0] + half * math.cos(ta), p3[1] - half * math.sin(ta)))
            rec["clickTailInput"] = await inp.drag("boneManipulate", [tail_mid, tail_mid], [])
            got = []
            for _ in range(20):
                got = await selected()
                if got == [tail]:
                    break
                await asyncio.sleep(0.25)
            n1 = await steps_n()
            check("a click on a bone with the manipulator selects it alone, with no undo step",
                  got == [tail] and n1 == n0, {"selection": got, "steps": [n0, n1]})
            # Empty space: 24 px inside the view's top-left corner (the camera frame may pass the view's edges, so its
            # corner is not a point in the view), far from the skin and the bones at the centre.
            empty = sn((24.0, 24.0))
            rec["clickEmptyInput"] = await inp.drag("boneManipulate", [empty, empty], [])
            for _ in range(20):
                got = await selected()
                if not got:
                    break
                await asyncio.sleep(0.25)
            n2 = await steps_n()
            check("a click in empty space with the manipulator clears the selection, with no undo step",
                  not got and n2 == n0, {"selection": got, "steps": [n0, n2]})

            # Item 1's third row (OS form): a natural movement, inverse, Lower's tip dragged.
            if mode == "os":
                await cmd("anim.tool.set", {"tool": "boneInverse"})
                await cmd("edit.selection.set", {"context": "staging", "ids": [lower]})
                la = math.radians(lower_abs)
                ln = math.dist(p1, q2)
                tip = sn((p1[0] + ln * math.cos(la), p1[1] - ln * math.sin(la)))
                goal = sn((tip[0] - 42.0, tip[1] + 27.0))
                before_nm = await posed()
                await held("natural", "boneInverse", line(tip, goal),
                           lambda: committed(before_nm, posed, "the natural movement's drag"))
                check("mid-drag, natural movement (inverse): the bones and the skin follow the pointer before the release",
                      live["natural"]["live"] and live["natural"]["skinFollows"], live["natural"])

                # Ruling F-137 item 2: Scale on a bone, Lower's tip dragged outward along the bone by a quarter of its
                # length and held at its last point. Mid-drag the handle and the bone are drawn where the release puts
                # them (once transformed): the held view differs from the view before and matches the committed one.
                # Drawn twice transformed, the handle would sit a further quarter out. (The skin is recorded, not
                # required: Lower has no children, and a length alone need not move it.)
                await cmd("anim.tool.set", {"tool": "scale"})
                await cmd("edit.selection.set", {"context": "staging", "ids": [lower]})
                await asyncio.sleep(0.8)
                drawn = {}
                for _ in range(40):
                    drawn = {d["boneId"]: d for d in (await summary()).get("bones") or []}
                    if drawn.get(lower, {}).get("selected"):
                        break
                    await asyncio.sleep(0.25)
                root_v, tip_v = sn(tuple(drawn[lower]["root"])), sn(tuple(drawn[lower]["tip"]))
                out_v = sn((tip_v[0] + (tip_v[0] - root_v[0]) * 0.25, tip_v[1] + (tip_v[1] - root_v[1]) * 0.25))
                before_sc = await posed()
                pts = line(tip_v, out_v)
                await held("scale", "scale", pts + [pts[-1]],
                           lambda: committed(before_sc, posed, "the Scale tool's drag on a bone"), at=len(pts))
                sc = live["scale"]
                sc["once"] = sc["midVsBefore"]["pixels"] > LIVE_PIXELS and sc["midVsAfter"]["pixels"] <= LIVE_PIXELS
                check("mid-drag, Scale on a bone: the handle and the bone are drawn once transformed, where the"
                      " release puts them", sc["once"], sc)

                # Round 3 (ruling F-145 item 1): the skin selected with its outline and box shown; a pose drag held at
                # its last point equals its release, outline and box included.
                await cmd("drawAid.selectionDisplay.set", {"outlineOnSelection": True, "boxHighlighting": True})
                for name, tool, grab in (("outlineManipulator", "boneManipulate", "body"),
                                         ("outlineNatural", "boneInverse", "tip")):
                    await cmd("anim.tool.set", {"tool": tool})
                    await cmd("edit.selection.set", {"context": "staging", "ids": [lower, body]})
                    await asyncio.sleep(0.8)
                    drawn = {}
                    for _ in range(40):
                        drawn = {d["boneId"]: d for d in (await summary()).get("bones") or []}
                        if drawn.get(lower, {}).get("selected"):
                            break
                        await asyncio.sleep(0.25)
                    root_v, tip_v = sn(tuple(drawn[lower]["root"])), sn(tuple(drawn[lower]["tip"]))
                    if grab == "body":
                        a_ = sn(((root_v[0] + tip_v[0]) / 2, (root_v[1] + tip_v[1]) / 2))
                        rad = math.radians(-20.0)
                        dx, dy = a_[0] - root_v[0], -(a_[1] - root_v[1])
                        b_ = sn((root_v[0] + dx * math.cos(rad) - dy * math.sin(rad),
                                 root_v[1] - (dx * math.sin(rad) + dy * math.cos(rad))))
                    else:
                        a_, b_ = tip_v, sn((tip_v[0] + 30.0, tip_v[1] + 24.0))
                    before_o = await posed()
                    pts = line(a_, b_)
                    await held(name, tool, pts + [pts[-1]],
                               lambda: committed(before_o, posed, f"the {name} drag"), at=len(pts))
                    shots = {k: (out / f"live-{name}-{k}.png").read_bytes() for k in ("before", "mid", "after")}
                    o = live[name]
                    o["heldVsReleasedExact"] = exact(shots["mid"], shots["after"])
                    o["selection"] = await selected()
                    check(f"held equals released with the skin's outline and box shown ({tool}): 0 pixels differ",
                          o["heldVsReleasedExact"] == 0 and o["midVsBefore"]["pixels"] > LIVE_PIXELS
                          and set(o["selection"]) == {lower, body}, o)
            hist = await cmd("edit.history.get", {"limit": 10})
            rec["steps"] = [(e.get("label"), e.get("source")) for e in (hist.get("entries") or [])][-6:]
    except Exception as ex:  # noqa: BLE001 - reported as a failure with its text
        check("the run completed", False, repr(ex))
    finally:
        e2e.stop(proc)
    rec["pass"] = all(c["ok"] for c in rec["checks"]) and len(rec["checks"]) >= 5
    return rec


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--mode", choices=("os", "mcp"), default="mcp")
    a = ap.parse_args()
    d39.e6.dpi_aware()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    rec = asyncio.run(run(a.app, a.mode, out))
    rec = {"kind": "toontown.c63b.e4-interactive", "tolerance": TOLERANCE, "when": time.strftime("%Y-%m-%dT%H:%M:%S"),
           **rec}
    (out / f"e4-interactive-{a.mode}.json").write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"mode": a.mode, "pass": rec["pass"]}))
    return 0 if rec["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
