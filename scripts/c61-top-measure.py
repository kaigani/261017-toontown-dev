"""M6 C6.1b: the Top view's frame budget in the running application (plan §11 row 1; design note 4 §6; ruling D-33).

Usage: python scripts/c61-top-measure.py <toontown binary> <out dir> [--bounds workstation|ci] [--drags N]
       [--scene plan|sample] [--profile] [--input agent|os]

`--input os` (M6 C6.1c's fix round, ruling F-75): the drags are the person's real input (real OS drags through the
canvas, found through the webview's debugging port) and each undo is the real Ctrl+Z through the window's key path, so
the window's own commit and undo bring the scene answer in their trip; the agent's gestures and `edit.undo` (the
default) go by the change notice, as F-75 leaves them. The undo's frame is then the window's own command to its frame
(`commandFrameMs`).

`--scene sample` (M6 C6.1c, ruling F-49 item 3: the sample scene's figures beside the plan scene's): 10 drawing elements
in a row at the table's centre and 2 pegs keyed the same way, the plan §11 CI shape's 10-element answer; the drags move
G5. Its release to frame has plan §11 row 5's bound (50 ms p95); its other phases are reported beside the plan scene's.

Launches the product with `--canvas-metrics`, drives it over attached mode and reads the Top view canvas's own
measurements from its UI-tree value (desktop/src/canvas/metrics.ts) on plan §11's scene: 1,000 drawing elements spread
over the table (X and Z) and 200 pegs keyed every 4 frames over 48 frames, every peg's path shown (`anim.display.allPegs.set`).
The Top view is the active view window and the scene tool is Select.

Phases, each read from the canvas's rings of its last 300 frames:
- idle: no change (6 s);
- navigate: 60 zoom steps and pans of the Top view (`view.zoom.set`, `view.pan.set`), each followed by its redraw;
- drags: N agent gestures (default 20, 1,600 samples each, about 100 frames) moving a selected element (G500, at the
  table's centre) from inside its furniture box (the box the canvas publishes in its summary), each committed and
  undone.

The control (ruling D-33): the webview's own `requestAnimationFrame` cadence on the start screen (`metrics.cadence`).
`--bounds workstation` asserts plan §11's bound for every phase: work per frame p95 at most 8 ms and at most 1 % of
intervals longer than twice the control's median; `--bounds ci` loose sanity bounds (D-5: no GPU on CI runners). The
receipt is `measurements.json` (kind `toontown.c61.top-measure`) with every population.
"""

from __future__ import annotations

import argparse
import asyncio
import importlib.util
import json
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


measure42 = _load("c42measure", "c42-canvas-measure.py")
e6 = _load("c43e6", "c43-e6-coexistence.py")
cam = _load("c43camera", "c43-camera-e2e.py")
d39 = _load("c43d39", "c43-d39-bindings.py")
e2e, c42 = e6.e2e, e6.c42

BOUNDS = {
    "workstation": {"workP95Ms": 8.0, "longIntervals": 0.01, "minFrames": 100},
    "ci": {"workP95Ms": 200.0, "longIntervals": 1.0, "minFrames": 1},
}
VIEW = "topView"


def p95(xs: list) -> float | None:
    """Nearest-rank 95th percentile (the assessors' rule)."""
    if not xs:
        return None
    s = sorted(xs)
    return s[min(len(s) - 1, max(0, int(round(0.95 * len(s) + 0.5)) - 1))]


async def summary(session) -> dict:
    return await cam.canvas_summary(session, VIEW)


async def metrics(session) -> dict:
    return (await summary(session)).get("metrics") or {}


async def wait_for(session, pred, bound: float, what: str, run) -> dict:
    start = time.monotonic()
    s: dict = {}
    while time.monotonic() - start < bound:
        s = await summary(session)
        if pred(s):
            return s
        await asyncio.sleep(0.5)
    run.check(False, what, {k: s.get(k) for k in ("viewType", "furniture", "drawn", "lastError")})
    return s


async def build(session, run, sample: bool = False) -> str | None:
    """The plan's §11 scene (or, `sample`, the sample scene: 10 elements and 2 pegs); answers the dragged element's id
    (G500, the sample scene's G5)."""
    rc = e2e.run_cmd
    await rc(session, "project.create", {"name": "TopMeasure", "onUnsaved": "fail"})
    first = None
    groups, per, pegs, dragged = (1, 10, 2, "G5") if sample else (10, 100, 200, "G500")
    for g in range(groups):
        steps = []
        for i in range(per):
            n = g * 100 + i
            x, z = ((n - 5) * 0.6, 0.0) if sample else ((n % 40 - 20) * 0.6, (n // 40 - 12) * 0.6)
            steps += [
                {"id": "element.create", "params": {"type": "drawing", "name": f"G{n}"}, "as": f"e{i}"},
                {"id": "element.drawing.create", "params": {"elementId": f"$e{i}.result.elementIds.0", "name": "1",
                                                            "exposeFrom": 1, "exposeTo": 48}, "as": f"d{i}"},
                {"id": "draw.ellipse.add", "params": {"drawingId": f"$d{i}.result.drawingId",
                                                      "from": {"x": -20, "y": -20}, "to": {"x": 20, "y": 20}}},
                {"id": "anim.transform.set", "params": {"nodeIds": [f"$e{i}.result.elementIds.0"], "target": "static",
                                                        "position": {"x": x, "y": 0, "z": z}}},
            ]
        env = await e2e.call(session, "batch", {"steps": steps, "label": "elements"})
        if env.get("status") not in ("ok", None):
            run.check(False, "the 1,000 elements build", env.get("error"))
            return None
        if first is None and g == (0 if sample else 5):
            found = (await rc(session, "element.list", {})).get("result") or {}
            els = found.get("elements") if isinstance(found, dict) else found
            first = next((e.get("id") for e in els or [] if e.get("name") == dragged), None)
    # 200 pegs, each keyed every 4 frames over 48 frames (12 position keys), 25 pegs a batch (13 steps each: a batch of
    # 70 once passed the 30 s command budget).
    for start in range(0, pegs, 25):
        steps = []
        for k in range(start, min(pegs, start + 25)):
            j = k - start
            steps.append({"id": "element.create", "params": {"type": "peg", "name": f"P{k}"}, "as": f"p{j}"})
            for f in range(1, 49, 4):
                steps.append({"id": "anim.transform.set",
                              "params": {"nodeIds": [f"$p{j}.result.elementIds.0"], "frame": f,
                                         "position": {"x": (k % 20 - 10) * 1.2 + f * 0.05, "y": 0,
                                                      "z": (k // 20 - 5) * 1.2 + (f % 8) * 0.1}}})
        env = await e2e.call(session, "batch", {"steps": steps, "label": "pegs"})
        if env.get("status") not in ("ok", None):
            run.check(False, "the 200 keyed pegs build", env.get("error"))
            return None
    await rc(session, "anim.display.allPegs.set", {"enabled": True})
    await rc(session, "window.panel.set", {"panelId": VIEW, "visible": True})
    await rc(session, "view.active.set", {"viewId": VIEW})
    await rc(session, "anim.tool.set", {"tool": "select"})
    return first


_trip_seen = [0.0]


def trip_phase(m: dict) -> dict:
    """The trips asked since the previous phase's read (the canvas keeps its last 300; each has its ask time `at`), and
    each part's p50 / p95 over them (M6 C6.1c step (b))."""
    trips = [t for t in (m.get("sceneTrips") or []) if (t.get("at") or 0) > _trip_seen[0]]
    if trips:
        _trip_seen[0] = max(t.get("at") or 0 for t in trips)
    parts = sorted({k for t in trips for k in t if k != "at"})
    def q(xs: list, f: float):
        xs = sorted(xs)
        return xs[min(len(xs) - 1, int(round((len(xs) - 1) * f)))] if xs else None
    return {"n": len(trips), "parts": {k: {"p50": q([t[k] for t in trips if k in t], 0.5),
                                           "p95": q([t[k] for t in trips if k in t], 0.95)} for k in parts},
            "trips": trips}


def phase(m: dict, work_key: str, interval_key: str) -> dict:
    work = m.get(work_key) or []
    intervals = m.get(interval_key) or []
    return {"work": work, "intervals": intervals, "workP95": p95(work), "frames": len(work),
            "sceneMs": m.get("sceneMs"), "sceneParseMs": m.get("sceneParseMs"),
            # M6 C6.1c step (b) (design note 4 §8.4): the scene answer's trip in its parts, p50 / p95 per part, and
            # the raw trips (the canvas's ring of its last 300 answers).
            "sceneTrip": trip_phase(m)}


def profile_summary(profile: dict, top: int = 30) -> list:
    """A CPU profile's self time by function (`Profiler.stop`'s nodes, samples and time deltas), largest first."""
    nodes = {n["id"]: n for n in profile.get("nodes") or []}
    self_us: dict = {}
    for node_id, dt in zip(profile.get("samples") or [], profile.get("timeDeltas") or []):
        n = nodes.get(node_id) or {}
        f = n.get("callFrame") or {}
        # The column too: a minified bundle is a few long lines (mapped back through its source map by the reader).
        key = (f"{f.get('functionName') or '(anonymous)'} {Path(f.get('url') or '').name}:{f.get('lineNumber', -1) + 1}"
               f":{f.get('columnNumber', -1) + 1}")
        self_us[key] = self_us.get(key, 0) + max(0, dt)
    total = sum(self_us.values()) or 1
    return [{"function": k, "ms": round(v / 1000, 1), "share": round(v / total, 3)}
            for k, v in sorted(self_us.items(), key=lambda kv: -kv[1])[:top]]


async def measure(url, token, run, record: dict, bounds: dict, drags: int, cdp_port: int | None = None,
                  sample: bool = False, user_input: bool = False, profile: bool = False) -> None:
    from contextlib import AsyncExitStack

    async with AsyncExitStack() as stack:
        client = await stack.enter_async_context(
            e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {token}"}, timeout=e2e.httpx2.Timeout(60.0, read=600.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(url, http_client=client))
        session = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
        await session.initialize()
        rc = e2e.run_cmd
        await e2e.gui_tree(session, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the GUI is up")
        # The control (D-33): the webview's cadence on the start screen.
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
        first = await build(session, run, sample)
        record["buildSeconds"] = round(time.monotonic() - started, 1)
        if not first:
            return
        await wait_for(session, lambda s: s.get("viewType") == "top" and s.get("metrics"), 180,
                       "the Top view draws the scene with its metrics", run)
        # Idle.
        await asyncio.sleep(6.0)
        m = await metrics(session)
        record["idle"] = phase(m, "idleWork", "frameIntervals")
        # Navigate: zoom steps about the centre and pans, each with its redraw (with `--profile`, the page's CPU profile
        # over this phase: where the time between frames goes).
        cdp = None
        if cdp_port is not None:
            cdp = d39.Cdp(cdp_port)
        if cdp is not None and profile:
            cdp.call("Profiler.enable", {})
            cdp.call("Profiler.setSamplingInterval", {"interval": 250})
            cdp.call("Profiler.start", {})
        for k in range(60):
            if k % 3 == 2:
                await rc(session, "view.pan.set", {"viewId": VIEW, "by": {"x": 24 if k % 2 else -24, "y": 12}})
            else:
                await rc(session, "view.zoom.set", {"viewId": VIEW, "steps": 1 if (k // 3) % 2 == 0 else -1})
            await asyncio.sleep(0.1)
        m = await metrics(session)
        record["navigate"] = phase(m, "idleWork", "frameIntervals")
        if cdp is not None and profile:
            prof = ((cdp.call("Profiler.stop", {}).get("result") or {}).get("profile")) or {}
            record["navigateProfile"] = profile_summary(prof)
            # The whole profile beside the receipt (call trees: who a hot function's time is spent for).
            (run.out / "navigate.cpuprofile").write_text(json.dumps(prof), encoding="utf-8")
        await rc(session, "view.transform.reset", {"viewId": VIEW})
        # Drags of the first element, selected, from inside its furniture box.
        await rc(session, "edit.selection.set", {"context": "staging", "ids": [first]})
        s = await wait_for(session, lambda x: (x.get("furniture") or {}).get("box"), 30,
                           "the Top view publishes the selection's furniture box", run)
        box = (s.get("furniture") or {}).get("box")
        committed = 0
        # The page's CPU profile over the drags too (ruling F-40: where a drag's frame goes), with --profile.
        if cdp is not None and profile:
            cdp.call("Profiler.start", {})
        if box:
            for _ in range(drags):
                s = await summary(session)
                box = (s.get("furniture") or {}).get("box") or box
                cx, cy = (box[0] + box[2]) / 2, (box[1] + box[3]) / 2
                # The window plays an agent's gesture at 16 events a frame or more (P3): 1,600 samples are about 100
                # frames of drag, out and back.
                # Out, back and out again: the drag ends 40 pixels left of its start (a drag back to its start moves
                # nothing and makes no step).
                pts = [(cx + 40.0 * abs(((i / 400.0) % 2) - 1) - 40.0, cy + (i % 5) * 0.5) for i in range(1201)]
                pos0 = ((await rc(session, "edit.history.get", {"limit": 1000})).get("result") or {}).get("position", 0)
                sent = time.monotonic()
                if user_input and cdp is not None:
                    # The person's real drag (F-75): 40 pixels left from the box's centre, through the canvas.
                    r = cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]')"
                               ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1};"
                               " })()" % VIEW)
                    client = [((r["x"] + cx - 2.0 * i) * r["dpr"], (r["y"] + cy) * r["dpr"]) for i in range(21)]
                    times: dict = {}
                    d39.front()
                    e6.os_drag(e2e.APP_PID["pid"], client, 0.4, 0.05, times)
                    answer = {"status": "error" if "error" in times else "ok", "input": "os", **times}
                else:
                    answer = await e2e.call(session, "pointer", {"view": VIEW, "events": c42.drag(pts)})
                answered = time.monotonic() - sent
                record.setdefault("firstDrag", {"box": box, "answer": json.dumps(answer)[:3000]})
                # The step is awaited, not assumed after a fixed pause: the window may still be playing the gesture's
                # samples when the call answers (each drag's outcome and delay are recorded).
                after = pos0
                while time.monotonic() - sent < 5.0:
                    after = ((await rc(session, "edit.history.get", {"limit": 1000})).get("result") or {}).get(
                        "position", 0)
                    if after != pos0:
                        break
                    await asyncio.sleep(0.05)
                await asyncio.sleep(0.3)
                final = ((await rc(session, "edit.history.get", {"limit": 1000})).get("result") or {}).get("position", 0)
                record.setdefault("dragSteps", []).append({"answeredS": round(answered, 3),
                                                           "stepS": round(time.monotonic() - sent - 0.3, 3),
                                                           "steps": final - pos0, "box": box,
                                                           "answer": json.dumps(answer)[:400]})
                if final == pos0 + 1:
                    committed += 1
                if final > pos0:
                    undone = time.monotonic()
                    for _ in range(final - pos0):
                        if user_input:
                            # The person's real Ctrl+Z through the window's key path (its undo's trip, F-75).
                            d39.front()
                            d39.key(0x5A, 0x11)
                            await asyncio.sleep(0.05)
                        else:
                            await rc(session, "edit.undo", {})
                    # The next drag starts from the box the canvas publishes, so the undo's redraw is awaited (found:
                    # a box read 0.3 s after the undo could still be the dragged one, and the next press then landed
                    # on a neighbour, selecting it); the delay until the canvas shows the box back is recorded.
                    back = None
                    while time.monotonic() - undone < 5.0:
                        b_ = ((await summary(session)).get("furniture") or {}).get("box")
                        if b_ == box:
                            back = round(time.monotonic() - undone, 3)
                            break
                        await asyncio.sleep(0.05)
                    record["dragSteps"][-1]["undoShownS"] = back
        await asyncio.sleep(1.0)
        m = await metrics(session)
        if cdp is not None and profile:
            prof = ((cdp.call("Profiler.stop", {}).get("result") or {}).get("profile")) or {}
            record["dragsProfile"] = profile_summary(prof)
            (run.out / "drags.cpuprofile").write_text(json.dumps(prof), encoding="utf-8")
        record["drags"] = {**phase(m, "gestureWork", "gestureIntervals"), "asked": drags, "committed": committed,
                           # Release to the frame drawing the committed scene (plan §11 row 5), and its parts.
                           "commitMs": m.get("commitMs"), "commitParts": m.get("commitParts"),
                           # A document change's notice to its drawn frame (the undos and the commits; F-40's 150 ms).
                           "changeMs": m.get("changeMs"),
                           # The window's own undo to its frame (F-75; `--input os`).
                           "commandFrameMs": m.get("commandFrameMs"), "input": "os" if user_input else "agent"}


def assess(record: dict, bounds: dict, run) -> None:
    control = (record.get("control") or {}).get("frameMs") or {}
    median = control.get("p50")
    run.check(isinstance(median, (int, float)) and control.get("n", 0) >= 300,
              "D-33 control: 300 frames of the webview's cadence on the start screen", control)
    for name in ("idle", "navigate", "drags"):
        r = record.get(name) or {}
        work, intervals = r.get("work") or [], r.get("intervals") or []
        long_share = (sum(1 for x in intervals if median and x > 2 * median) / len(intervals)) if intervals else None
        r["longIntervalShare"] = long_share
        run.check(r.get("frames", 0) >= bounds["minFrames"], f"{name}: at least {bounds['minFrames']} frames measured",
                  r.get("frames"))
        run.check(r.get("workP95") is not None and r["workP95"] <= bounds["workP95Ms"],
                  f"{name}: work per frame p95 <= {bounds['workP95Ms']} ms (plan §11)", r.get("workP95"))
        run.check(long_share is not None and long_share <= bounds["longIntervals"],
                  f"{name}: at most {bounds['longIntervals']:.0%} of intervals over twice the control's median",
                  long_share)
    d = record.get("drags") or {}
    run.check(d.get("committed") == d.get("asked") and d.get("asked", 0) > 0, "every drag committed one step",
              {"asked": d.get("asked"), "committed": d.get("committed")})


def main() -> int:
    e6.dpi_aware()
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--bounds", choices=["workstation", "ci"], default="ci")
    ap.add_argument("--drags", type=int, default=20)
    ap.add_argument("--scene", choices=["plan", "sample"], default="plan")
    ap.add_argument("--input", choices=["agent", "os"], default="agent")
    ap.add_argument("--profile", action="store_true",
                    help="record the page's CPU profile over the navigation (the webview's debugging port, this run only)")
    a = ap.parse_args()
    if a.profile or a.input == "os":
        os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={d39.CDP_PORT}"
    out = Path(a.out)
    # Pinned twice into one folder (scripts/pinned-receipt.ps1 sets TT_CORES): each core type its own receipt folder.
    if os.environ.get("TT_CORES"):
        out = out.with_name(f"{out.name}-{os.environ['TT_CORES']}")
    out.mkdir(parents=True, exist_ok=True)
    run = e2e.Run(out)
    user = Path(tempfile.mkdtemp(prefix="tt-c61-top-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 2048,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True,
                                      "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = out / "discovery.json"
    record: dict = {"bounds": a.bounds, "scene": a.scene}
    started = time.monotonic()
    try:
        proc = measure42.launch(a.app, user, discovery, None)
        e2e.APP_PID["pid"] = proc.pid
        # The D-39 module's own copy of the e2e helpers finds the window by it too (`--input os`).
        d39.e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            asyncio.run(measure(d["endpoint"], d["token"], run, record, BOUNDS[a.bounds], a.drags,
                                d39.CDP_PORT if a.profile or a.input == "os" else None, a.scene == "sample",
                                a.input == "os", a.profile))
        finally:
            e2e.stop(proc)
        assess(record, BOUNDS[a.bounds], run)
    except Exception as ex:  # noqa: BLE001 - reported as a failure with its text
        run.check(False, "the measurement ran", repr(ex))
    finally:
        shutil.rmtree(user, ignore_errors=True)
        if discovery.exists():
            discovery.unlink()
    # The core type the run was pinned to (ruling F-39: scripts/pinned-receipt.ps1 sets TT_CORES), else unpinned.
    receipt = {"kind": "toontown.c61.top-measure", "cores": os.environ.get("TT_CORES", "unpinned"), "machine": {"platform": sys.platform, "machine": platform.machine(),
               "processor": platform.processor(), "release": platform.release()},
               "seconds": round(time.monotonic() - started, 1), "record": record, "bounds": BOUNDS[a.bounds],
               "failures": run.failures}
    run.save("measurements.json", receipt)
    run.save("transcript.json", run.transcript)
    print(json.dumps({k: receipt[k] for k in ("kind", "seconds", "failures")}, indent=1))
    for name in ("idle", "navigate", "drags"):
        r = record.get(name) or {}
        print(name, "frames", r.get("frames"), "work p95", r.get("workP95"), "long", r.get("longIntervalShare"),
              "scene", r.get("sceneMs"), "parse", r.get("sceneParseMs"))
        trip = (r.get("sceneTrip") or {}).get("parts") or {}
        if trip:
            print(f"  trip ({(r.get('sceneTrip') or {}).get('n')} answers) p50/p95 ms:",
                  ", ".join(f"{k} {v.get('p50')}/{v.get('p95')}" for k, v in trip.items()))
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
