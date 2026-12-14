"""M6 C6.3b: skinned playback in the Camera view (design note 13 §8; plan §12; rulings D-33, F-39, F-96).

Usage: python scripts/c63b-skin-playback-measure.py <toontown binary> <out dir> [--bounds workstation|ci] [--seconds N]
       [--filled] [--quality medium|highest]

Launches the product with `--canvas-metrics` and, over attached mode, builds C6.3a's receipt character
(`crates/executor/examples/c63_budgets.rs`): a pencil line of 480 points (about 10,000 skin vertices) on a drawing
element in a skeleton of 30 freestanding bones along it, posed in a 48-frame cycle (every bone keyed at frames 1, 13,
25, 37 and 48, a travelling wave). The skin's payload is loaded once (its job ends before the measurement). Then the
scene plays at 24 fps, looping frames 1 to 48, for N seconds (default 15: more than the canvas's 300-frame rings at 24 fps, so they hold playback frames only) in the Camera view, the active view.

`--filled` (ruling F-140 item 3, a target, F-96): the skin is instead the filled receipt of
`crates/executor/examples/c63b_filled_budgets.rs`, a closed pencil band of 2 x 240 points along the same centre line,
80 units thick, painted inside (its fill cut by the skin's fill grid, design note 12 §13), at `--quality` (default
medium); the same 30 bones and wave.

Each frame's work is the canvas's own measurement (desktop/src/canvas/metrics.ts): from the frame callback's start to
its end, which includes the scene answer applied and the skin deformed on the CPU (`Σ w_i · D_i · p`, design note 13
§4) and the draw. Playback frames are the canvas's idle population (`idleWork`, `frameIntervals`: playback is not a
gesture), read while still playing; the receipt checks that the ring's intervals span less than the play time, so every
frame in it was drawn while playing. The control (D-33): the webview's own `requestAnimationFrame` cadence on the start screen.

Bounds: `workstation` asserts work per frame p95 at most 8 ms (plan §12) and at most 1 % of intervals longer than twice
the control's median; `ci` loose sanity bounds (D-5). The receipt is `measurements.json` (kind
`toontown.c63b.skin-playback`) with the populations, the skin's vertex count and the core type (`TT_CORES`;
`scripts/pinned-receipt.ps1` runs it pinned both ways, F-39).
"""

from __future__ import annotations

import argparse
import asyncio
import importlib.util
import json
import math
import os
import platform
import shutil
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


top = _load("c61top", "c61-top-measure.py")
measure42, e6, cam, c42 = top.measure42, top.e6, top.cam, top.c42
e2e = e6.e2e

BOUNDS = {
    "workstation": {"workP95Ms": 8.0, "longIntervals": 0.01, "minFrames": 100},
    "ci": {"workP95Ms": 200.0, "longIntervals": 1.0, "minFrames": 1},
}
VIEW = "cameraView"
LINE = 480
SIDE = 240
BONES = 30
KEYS = (1, 13, 25, 37, 48)


async def summary(session) -> dict:
    return await cam.canvas_summary(session, VIEW)


async def measure(url, token, run, record: dict, seconds: float, filled: bool = False, quality: str = "medium") -> None:
    from contextlib import AsyncExitStack

    async with AsyncExitStack() as stack:
        client = await stack.enter_async_context(
            e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {token}"}, timeout=e2e.httpx2.Timeout(60.0, read=600.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(url, http_client=client))
        session = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
        await session.initialize()

        async def cmd(n, p):
            env = await e2e.run_cmd(session, n, p)
            res = env.get("result")
            jid = res.get("jobId") if isinstance(res, dict) else None
            if jid and env.get("status") == "ok":
                env = await e2e.call(session, "job_wait", {"jobId": jid, "timeoutMs": 120000})
            if env.get("status") != "ok":
                raise RuntimeError(f"{n}: {json.dumps(env)[:600]}")
            return env.get("result") if env.get("result") is not None else {}

        await e2e.gui_tree(session, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the GUI is up")
        await asyncio.sleep(7.0)
        control: dict = {}
        for _ in range(20):
            res = (await e2e.tree(session)).get("result") or {}
            node = c42.find(res.get("root") or {}, lambda n: n.get("id") == "metrics.cadence") or {}
            try:
                control = json.loads(node.get("value") or "{}")
            except json.JSONDecodeError:
                control = {}
            if (control.get("frameMs") or {}).get("n", 0) >= 300:
                break
            await asyncio.sleep(0.5)
        record["control"] = control

        started = time.monotonic()
        await cmd("project.create", {"name": "SkinPlayback", "onUnsaved": "fail"})
        el = (await cmd("element.create", {"type": "drawing", "name": "Skin"}))["elementIds"][0]
        await cmd("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 48})
        if filled:
            def centre(t: float) -> tuple:
                return -300.0 + 600.0 * t, 80.0 * math.sin(23.0 * t)
            top_ = [centre(i / (SIDE - 1)) for i in range(SIDE)]
            points = ([{"x": x, "y": y + 40.0} for x, y in top_]
                      + [{"x": x, "y": y - 40.0} for x, y in reversed(top_)])
            made = await cmd("draw.stroke.add", {"elementId": el, "frame": 1, "kind": "pencil", "points": points,
                                                 "closed": True, "fit": False, "thickness": 2,
                                                 "colourId": 'palette:"Default"/swatch:"Colour 2"'})
            x, y = centre(0.5)
            await cmd("colour.paint.apply", {"drawingId": made["drawingId"], "points": [{"x": x, "y": y}],
                                             "colourId": 'palette:"Default"/swatch:"Colour 14"'})
        else:
            points = [{"x": -300.0 + 600.0 * (i / (LINE - 1)), "y": 80.0 * math.sin(23.0 * i / (LINE - 1))}
                      for i in range(LINE)]
            await cmd("draw.stroke.add", {"elementId": el, "frame": 1, "kind": "pencil", "points": points, "fit": False,
                                          "thickness": 8,
                                          # Black, the default palette's second swatch: the first (a new project's
                                          # current colour) is transparent, so the line would be drawn unseen.
                                          "colourId": 'palette:"Default"/swatch:"Colour 2"'})
        sk = (await cmd("anim.skeleton.create", {"name": "Body", "skinIds": [el]}))["skeletonId"]
        if filled:
            await cmd("anim.skeleton.set", {"skeletonId": sk, "vectorQuality": quality})
        bones = []
        for i in range(BONES):
            x = -3.0 + 0.2 * i
            bones.append((await cmd("anim.bone.create", {"skeletonId": sk, "root": {"x": x, "y": 0},
                                                         "tip": {"x": x + 0.18, "y": 0}}))["boneId"])
        for f in KEYS:
            phase_ = 2 * math.pi * (f - 1) / 47
            await cmd("anim.bone.pose.set", {"frame": f, "bones": [
                {"boneId": b, "rotation": round(25.0 * math.sin(phase_ + 0.4 * i), 3)} for i, b in enumerate(bones)]})
        await cmd("anim.skeleton.set", {"skeletonId": sk, "showBones": False, "showRoot": False})
        await cmd("edit.selection.set", {"context": "staging", "ids": []})
        record["range"] = await cmd("playback.range.set", {"start": 1, "end": 48})
        await cmd("playback.loop.set", {"enabled": True})
        await cmd("window.panel.set", {"panelId": VIEW, "visible": True})
        await cmd("view.active.set", {"viewId": VIEW})
        await cmd("app.context.set", {"frame": 1})
        record["buildSeconds"] = round(time.monotonic() - started, 1)
        # The payload loaded once: the skin entry ready and drawn (no notice line), the summary settled.
        settled = None
        for _ in range(240):
            s = await summary(session)
            tree = (await e2e.tree(session)).get("result") or {}
            notice = c42.find(tree.get("root") or {}, lambda n: n.get("id") == f"{VIEW}.skinNotice")
            if s.get("viewType") == "camera" and s.get("metrics") and (s.get("drawn") or 0) > 0 and not notice:
                settled = s
                break
            await asyncio.sleep(0.5)
        run.check(settled is not None, "the Camera view draws the skin with its metrics", None)
        # The skin's job is the window's (canvas_skin), which an agent session may not list (11 §15.2): the settled
        # summary above (the skin drawn, deformed) is the evidence that it ended.
        await asyncio.sleep(3.0)
        # Playback is not a gesture: its frames join the canvas's idle population (`idleWork`, `frameIntervals`; rings
        # of the last 300 frames). Read while still playing, the ring holds playback frames only when its intervals
        # sum to less than the time since playback started (checked in `assess`).
        t0 = time.monotonic()
        await cmd("playback.start", {})
        await asyncio.sleep(seconds)
        m = (await summary(session)).get("metrics") or {}
        record["playedMs"] = round((time.monotonic() - t0) * 1000, 1)
        await cmd("playback.stop", {})
        record["playback"] = top.phase(m, "idleWork", "frameIntervals")
        record["skin"] = ({"filledBand": 2 * SIDE, "quality": quality, "bones": BONES, "keys": list(KEYS)} if filled
                          else {"line": LINE, "bones": BONES, "keys": list(KEYS)})


def assess(record: dict, bounds: dict, run) -> None:
    control = (record.get("control") or {}).get("frameMs") or {}
    median = control.get("p50")
    run.check(isinstance(median, (int, float)) and control.get("n", 0) >= 300,
              "D-33 control: 300 frames of the webview's cadence on the start screen", control)
    r = record.get("playback") or {}
    work, intervals = r.get("work") or [], r.get("intervals") or []
    long_share = (sum(1 for x in intervals if median and x > 2 * median) / len(intervals)) if intervals else None
    r["longIntervalShare"] = long_share
    run.check(r.get("frames", 0) >= bounds["minFrames"], f"playback: at least {bounds['minFrames']} frames measured",
              r.get("frames"))
    span = sum(intervals)
    run.check(bool(intervals) and span < (record.get("playedMs") or 0),
              "playback: every measured frame was drawn while playing (the intervals span less than the play time)",
              {"intervalsMs": round(span, 1), "playedMs": record.get("playedMs")})
    run.check(r.get("workP95") is not None and r["workP95"] <= bounds["workP95Ms"],
              f"playback: work per frame p95 <= {bounds['workP95Ms']} ms (plan §12)", r.get("workP95"))
    run.check(long_share is not None and long_share <= bounds["longIntervals"],
              f"playback: at most {bounds['longIntervals']:.0%} of intervals over twice the control's median", long_share)


def main() -> int:
    e6.dpi_aware()
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--bounds", choices=["workstation", "ci"], default="ci")
    ap.add_argument("--seconds", type=float, default=15.0)
    ap.add_argument("--filled", action="store_true")
    ap.add_argument("--quality", choices=["medium", "highest"], default="medium")
    a = ap.parse_args()
    out = Path(a.out)
    if os.environ.get("TT_CORES"):
        out = out.with_name(f"{out.name}-{os.environ['TT_CORES']}")
    out.mkdir(parents=True, exist_ok=True)
    run = e2e.Run(out)
    user = Path(tempfile.mkdtemp(prefix="tt-c63b-play-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 2048,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True,
                                      "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = out / "discovery.json"
    record: dict = {"bounds": a.bounds}
    started = time.monotonic()
    try:
        proc = measure42.launch(a.app, user, discovery, None)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            asyncio.run(measure(d["endpoint"], d["token"], run, record, a.seconds, a.filled, a.quality))
        finally:
            e2e.stop(proc)
        assess(record, BOUNDS[a.bounds], run)
    except Exception as ex:  # noqa: BLE001 - reported as a failure with its text
        run.check(False, "the measurement ran", repr(ex))
    finally:
        shutil.rmtree(user, ignore_errors=True)
        if discovery.exists():
            discovery.unlink()
    receipt = {"kind": "toontown.c63b.skin-playback", "cores": os.environ.get("TT_CORES", "unpinned"),
               "machine": {"platform": sys.platform, "machine": platform.machine(), "processor": platform.processor(),
                           "release": platform.release()},
               "seconds": round(time.monotonic() - started, 1), "record": record, "bounds": BOUNDS[a.bounds],
               "failures": run.failures}
    run.save("measurements.json", receipt)
    run.save("transcript.json", run.transcript)
    r = record.get("playback") or {}
    print(json.dumps({"frames": r.get("frames"), "workP95": r.get("workP95"), "long": r.get("longIntervalShare"),
                      "failures": run.failures}, indent=1))
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
