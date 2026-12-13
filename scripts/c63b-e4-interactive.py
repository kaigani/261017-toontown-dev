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
within 1e-6 degrees. Output: `e4-interactive.json` (kind `toontown.c63b.e4-interactive`).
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


async def run(app: str, mode: str) -> dict:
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
    rec = asyncio.run(run(a.app, a.mode))
    rec = {"kind": "toontown.c63b.e4-interactive", "tolerance": TOLERANCE, "when": time.strftime("%Y-%m-%dT%H:%M:%S"),
           **rec}
    (out / f"e4-interactive-{a.mode}.json").write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"mode": a.mode, "pass": rec["pass"]}))
    return 0 if rec["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
