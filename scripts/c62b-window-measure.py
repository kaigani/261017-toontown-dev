"""M6 C6.2b: the window's budgets in the running application (design note 10 §8; plan §12; rulings D-33, F-39).

Usage: python scripts/c62b-window-measure.py <toontown binary> <out dir> [--runs N] [--bounds workstation|ci]

Launches the product with the webview's debugging port, builds the scene over the MCP connection, and times each
window trip inside the page: `performance.now()` around the page's own IPC call to the host, as the window makes it.
Each population has N runs (default 60):

- `plot`: `function_plot` of a 1,000-key rotation channel at 1,000 x 300 plot pixels: the function editor's read
  (plan §12: the kernel's answer at most 20 ms p95; here with the host and the IPC). Beside it the answer's size and
  the page's parse of its text alone.
- `plotPreview`, `plotPreview10`: the plot's drag preview, the read each move of a key drag makes (`preview`: the
  dragged key's new value), on that channel and on a 10-key one (plan §12: the next display frame).
- `previewMove`: `scene_path_preview` for a Motion tool press on the middle keyframe of a three-key path in the Top
  view, at a new position each run: the read each pointer move of a point drag makes.
- `dots`: `record_dots` for a Camera view recording press with 2,400 samples (10 s of input at 240 Hz): the read the
  Record tool makes while dragging.
- `release`: `gesture_commit` of that recording (2,400 events at 240 Hz) to its answer: the release's commit, which
  records the motion (one `anim.record.run`). Each is undone afterwards (not timed).

Bounds (the handoff proposes them; D-33 form): plot at most 33 ms p95 (ruling F-85: the window plot bound); plotPreview10, previewMove and dots at most
16 ms p95 (one display frame); release at most 250 ms p95. plotPreview (1,000 keys) is reported without a bound. `--bounds ci` takes ten times each (D-5: CI runners have
no GPU and are shared). The receipt is `measurements.json` (kind `toontown.c62b.window-measure`) with every population
and the core type it ran on (`cores`, from `TT_CORES`; `scripts/pinned-receipt.ps1` runs it pinned both ways, F-39).
"""

from __future__ import annotations

import argparse
import asyncio
import contextlib
import importlib.util
import json
import os
import platform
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


d39 = _load("c62bd39", "c43-d39-bindings.py")
e2e = d39.e2e

BOUNDS = {"workstation": {"plot": 33.0, "plotPreview10": 16.0, "previewMove": 16.0, "dots": 16.0, "release": 250.0}}
BOUNDS["ci"] = {k: v * 10 for k, v in BOUNDS["workstation"].items()}
SAMPLES = 2400  # 10 s at 240 Hz
STEP_MS = 4  # 240 Hz, whole milliseconds as the window's collector sends `dt`

# The page's own IPC call, timed in the page: `inv(command, request)` answers {ms, value} or {ms, error}.
PAGE = r"""
window.__ttMeasure = window.__ttMeasure || (() => {
  const raw = window.__TAURI_INTERNALS__.invoke;
  const dec = (r) => {
    if (typeof r === 'string') return JSON.parse(r);
    if (r instanceof ArrayBuffer) return JSON.parse(new TextDecoder().decode(r));
    if (ArrayBuffer.isView(r)) return JSON.parse(new TextDecoder().decode(r));
    return r;
  };
  const inv = async (command, request) => {
    const t0 = performance.now();
    try {
      const v = await raw(command, { json: JSON.stringify(request) });
      return { ms: performance.now() - t0, value: dec(v) };
    } catch (e) {
      return { ms: performance.now() - t0, error: String(e) };
    }
  };
  const summary = (view) =>
    JSON.parse(document.querySelector('[data-tt-id="' + view + '.canvas"]')?.getAttribute('data-tt-value') || '{}');
  return { inv, summary };
})();
true
"""


def pct(xs: list, q: float) -> float | None:
    if not xs:
        return None
    s = sorted(xs)
    return round(s[min(len(s) - 1, max(0, int(-(-len(s) * q // 1)) - 1))], 3)


def stats(xs: list) -> dict:
    return {"n": len(xs), "p50Ms": pct(xs, 0.5), "p95Ms": pct(xs, 0.95), "maxMs": round(max(xs), 3) if xs else None}


async def measure(s, cdp, runs: int) -> dict:
    async def cmd(name: str, params: dict | None = None) -> dict:
        env = await e2e.run_cmd(s, name, params or {})
        if env.get("status") != "ok":
            raise RuntimeError(f"{name}: {env.get('error')}")
        return env.get("result") or {}

    def js(expr: str):
        return cdp.js(expr)

    async def wait_summary(view: str, pred, what: str, bound: float = 20.0) -> dict:
        start = time.monotonic()
        last: dict = {}
        while time.monotonic() - start < bound:
            last = js(f"window.__ttMeasure.summary({json.dumps(view)})") or {}
            if pred(last):
                return last
            await asyncio.sleep(0.25)
        raise RuntimeError(f"{what}: {json.dumps(last)[:400]}")

    # ----- the scene ---------------------------------------------------------------------------------------------------
    await cmd("project.create", {"name": "Measure", "onUnsaved": "discard"})
    bob = (await cmd("element.create", {"type": "drawing", "name": "Bob"})).get("elementIds")[0]
    await cmd("element.drawing.create", {"elementId": bob, "name": "1", "exposeFrom": 1, "exposeTo": 48})
    await cmd("app.context.set", {"elementId": bob, "frame": 1})
    await cmd("draw.rectangle.add", {"from": {"x": -80, "y": -60}, "to": {"x": 80, "y": 60}})
    keys = (await cmd("element.create", {"type": "peg", "name": "Keys1000"})).get("elementIds")[0]
    await cmd("element.timing.set", {"elementIds": [keys], "start": 1, "duration": 1000})
    await cmd("anim.function.set", {"nodeId": keys, "channel": "rotation", "curveType": "spline",
                                    "keys": [{"frame": f, "value": (f * 37) % 90 - 45} for f in range(1, 1001)]})
    ten = (await cmd("element.create", {"type": "peg", "name": "Keys10"})).get("elementIds")[0]
    await cmd("element.timing.set", {"elementIds": [ten], "start": 1, "duration": 48})
    await cmd("anim.function.set", {"nodeId": ten, "channel": "rotation", "curveType": "spline",
                                    "keys": [{"frame": f, "value": (f * 37) % 90 - 45} for f in range(1, 11)]})
    path = (await cmd("element.create", {"type": "peg", "name": "Path"})).get("elementIds")[0]
    await cmd("element.timing.set", {"elementIds": [path], "start": 1, "duration": 48})
    await cmd("anim.path.set", {"nodeId": path, "points": [
        {"kind": "key", "frame": 1, "x": -3, "y": 0, "z": -2}, {"kind": "key", "frame": 24, "x": 0, "y": 0, "z": 2},
        {"kind": "key", "frame": 48, "x": 3, "y": 0, "z": -2}]})
    js(PAGE)
    gen = (await wait_summary("cameraView", lambda v: isinstance(v.get("generation"), int), "the canvas summary"))[
        "generation"]
    out: dict = {"generation": gen}

    # ----- plot ----------------------------------------------------------------------------------------------------------
    req = {"generation": gen, "nodeId": keys, "channel": "rotation", "width": 1000, "height": 300}
    r = js("window.__ttMeasure.inv('function_plot', %s)" % json.dumps(req))
    if "error" in r:
        raise RuntimeError(f"function_plot: {r['error'][:400]}")
    plot = js("(async () => { const out = []; for (let i = 0; i < %d; i++) out.push((await window.__ttMeasure.inv("
              "'function_plot', %s)).ms); return out; })()" % (runs, json.dumps(req)))
    # Where the window's time goes beside the kernel's: the answer's size, and the page's parse of its text alone.
    parse = js("(async () => { const raw = await window.__TAURI_INTERNALS__.invoke('function_plot', {json: "
               "JSON.stringify(%s)}); const text = typeof raw === 'string' ? raw : new TextDecoder().decode(raw);"
               " const out = []; for (let i = 0; i < %d; i++) { const t0 = performance.now(); JSON.parse(text);"
               " out.push(performance.now() - t0); } return {bytes: text.length, ms: out}; })()" % (json.dumps(req), runs))
    out["plot"] = {**stats(plot), "samples": plot, "keys": 1000, "columns": 1000, "answerBytes": parse["bytes"],
                   "pageParse": stats(parse["ms"])}

    # The plot's drag preview (plan §12: the next display frame): the read a key drag makes each move, `preview` with
    # the dragged key's new value (`anim.function.key.set` as a dry run), on the 1,000-key channel and on a 10-key one.
    for name, node, frame in (("plotPreview", keys, 500), ("plotPreview10", ten, 5)):
        pre = js("(async () => { const out = []; for (let i = 0; i < %d; i++) { const r = await window.__ttMeasure.inv("
                 "'function_plot', {...%s, nodeId: %s, preview: {frame: %d, value: 10 + (i %% 20)}}); if (r.error)"
                 " return {error: r.error}; out.push(r.ms); } return out; })()"
                 % (runs, json.dumps(req), json.dumps(node), frame))
        if isinstance(pre, dict):
            raise RuntimeError(f"{name}: {pre['error'][:400]}")
        out[name] = {**stats(pre), "samples": pre, "keys": 1000 if node == keys else 10, "columns": 1000}

    # ----- previewMove: the Motion tool on the path's middle keyframe in the Top view ------------------------------------
    # Each preview a few pixels from the press (a drag that goes nowhere builds no command to preview).
    await cmd("app.mode.set", {"mode": "staging"})
    await cmd("window.panel.set", {"panelId": "topView", "visible": True})
    await cmd("view.active.set", {"viewId": "topView"})
    await cmd("app.context.set", {"elementId": path, "frame": 1})
    await cmd("edit.selection.set", {"context": "staging", "ids": [path]})
    await cmd("anim.node.pathDisplay.set", {"nodeIds": [path], "visible": True})
    await cmd("anim.tool.set", {"tool": "motion"})
    top = await wait_summary("topView", lambda v: any(q.get("nodeId") == path and q.get("frame") == 24
                                                      for q in v.get("motionPoints") or []), "the path's keyframe")
    at = next(q["at"] for q in top["motionPoints"] if q.get("nodeId") == path and q.get("frame") == 24)
    press = js("window.__ttMeasure.inv('scene_gesture', %s)" % json.dumps(
        {"generation": gen, "phase": "press", "view": "topView", "x": at[0], "y": at[1], "modifiers": []}))
    grab = (press.get("value") or {}).get("grabId")
    if not isinstance(grab, int) or (press.get("value") or {}).get("grab", {}).get("kind") != "motionPoint":
        raise RuntimeError(f"the press did not grab the keyframe: {json.dumps(press)[:400]}")
    moves = js("(async () => { const out = []; for (let i = 0; i < %d; i++) { const r = await window.__ttMeasure.inv("
               "'scene_path_preview', {generation: %d, view: 'topView', grabId: %d, x: %f + 6 + (i %% 40), y: %f + 3 + (i %% 7)});"
               " if (r.error) return {error: r.error}; out.push(r.ms); } return out; })()"
               % (runs, gen, grab, at[0], at[1]))
    if isinstance(moves, dict):
        raise RuntimeError(f"scene_path_preview: {moves['error'][:400]}")
    js("window.__ttMeasure.inv('scene_gesture', %s)" % json.dumps(
        {"generation": gen, "phase": "abort", "grabId": grab}))
    out["previewMove"] = {**stats(moves), "samples": moves, "pathKeys": 3}

    # ----- dots and release: a recording of Bob in the Camera view ------------------------------------------------------
    await cmd("view.active.set", {"viewId": "cameraView"})
    await cmd("app.context.set", {"elementId": bob, "frame": 1})
    await cmd("edit.selection.set", {"context": "staging", "ids": [bob]})
    await cmd("anim.tool.set", {"tool": "record"})
    cam = await wait_summary("cameraView", lambda v: (v.get("furniture") or {}).get("tool") == "scene:record",
                             "Bob's recording box")
    b = cam["furniture"]["box"]
    cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
    samples = [{"t": i * STEP_MS / 1000, "x": cx + 60 * (i / SAMPLES), "y": cy + 10 * ((i % 50) / 50)}
               for i in range(SAMPLES)]
    events = [{"type": "down" if i == 0 else ("up" if i == SAMPLES - 1 else "move"), "x": q["x"], "y": q["y"],
               "modifiers": [], "dt": 0 if i == 0 else STEP_MS, "pressure": 1, **({"button": "left"} if i == 0 else {})}
              for i, q in enumerate(samples)]
    press_req = {"generation": gen, "phase": "press", "view": "cameraView", "x": cx, "y": cy, "modifiers": []}
    js("window.__ttSamples = %s; window.__ttEvents = %s; true" % (json.dumps(samples), json.dumps(events)))
    first = js("window.__ttMeasure.inv('scene_gesture', %s)" % json.dumps(press_req))
    grab = (first.get("value") or {}).get("grabId")
    if not isinstance(grab, int) or (first.get("value") or {}).get("tool") != "scene:record":
        raise RuntimeError(f"the press did not start a recording: {json.dumps(first)[:400]}")
    dots = js("(async () => { const out = []; let n = 0; for (let i = 0; i < %d; i++) { const r = await "
              "window.__ttMeasure.inv('record_dots', {generation: %d, view: 'cameraView', grabId: %d, samples: "
              "window.__ttSamples}); if (r.error) return {error: r.error}; n = r.value.dots.length; out.push(r.ms); }"
              " return {ms: out, dots: n}; })()" % (runs, gen, grab))
    if "error" in dots:
        raise RuntimeError(f"record_dots: {dots['error'][:400]}")
    js("window.__ttMeasure.inv('scene_gesture', %s)" % json.dumps({"generation": gen, "phase": "abort", "grabId": grab}))
    out["dots"] = {**stats(dots["ms"]), "samples": dots["ms"], "inputSamples": SAMPLES, "dotsAnswered": dots["dots"]}

    release: list = []
    keyed = []
    for _ in range(runs):
        # A recording leaves the current frame at its last recorded frame (05 §14.4) and the undo keeps it there: each
        # press starts from frame 1 again (else it lands past Bob's exposure and grabs nothing: the first trial run).
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
        p = js("window.__ttMeasure.inv('scene_gesture', %s)" % json.dumps(press_req))
        g = (p.get("value") or {}).get("grabId")
        if not isinstance(g, int):
            raise RuntimeError(f"a recording press: {json.dumps(p)[:400]}")
        r = js("window.__ttMeasure.inv('gesture_commit', {view: 'cameraView', pointerType: 'mouse', events: "
               "window.__ttEvents, grabId: %d, generation: %d})" % (g, gen))
        # The answer is the commit's envelope: a refusal is a value, not a failed call.
        if "error" in r or (r.get("value") or {}).get("status") != "ok":
            raise RuntimeError(f"gesture_commit: {json.dumps(r)[:600]}")
        release.append(r["ms"])
        keyed.append(len((await cmd("anim.key.list", {"nodeId": bob})).get("keys") or []))
        if keyed[-1] != dots["dots"]:
            raise RuntimeError(f"a release keyed {keyed[-1]} frames, the dots said {dots['dots']}")
        await cmd("edit.undo", {})
    out["release"] = {**stats(release), "samples": release, "inputEvents": SAMPLES,
                      "keysAfterEachRelease": keyed}
    await cmd("anim.tool.set", {"tool": "select"})
    return out


async def session(app: str, out: Path, runs: int) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c62b-measure-"))
    user = work / "user"
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000,
                                      "maxInlineImagePx": 2048, "maxInlineBytes": 52428800, "askInApp": True,
                                      "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_bytes(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}).encode())
    discovery = work / "discovery.json"
    os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={d39.CDP_PORT}"
    os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(work / "webview2")
    run = e2e.Run(out)
    proc = e2e.launch(app, user, discovery)
    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
                headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
            await s.initialize()
            await e2e.gui_tree(s, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the GUI is up")
            cdp = d39.Cdp(d39.CDP_PORT)
            return await measure(s, cdp, runs)
    finally:
        with contextlib.suppress(Exception):
            e2e.stop(proc)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--runs", type=int, default=60)
    ap.add_argument("--bounds", choices=sorted(BOUNDS), default="workstation")
    a = ap.parse_args()
    if sys.platform != "win32":
        print("the window measurements read the webview through its debugging port (Windows)")
        return 0
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    pops = asyncio.run(session(str(Path(a.app).resolve()), out, a.runs))
    bounds = BOUNDS[a.bounds]
    checks = {k: {"p95Ms": pops[k]["p95Ms"], "boundMs": v, "met": pops[k]["p95Ms"] is not None and pops[k]["p95Ms"] <= v}
              for k, v in bounds.items()}
    record = {"kind": "toontown.c62b.window-measure", "cores": os.environ.get("TT_CORES", "unpinned"),
              "machine": platform.processor(), "runs": a.runs, "bounds": a.bounds, "checks": checks,
              "seconds": round(time.monotonic() - started, 1), "populations": pops}
    (out / "measurements.json").write_bytes(json.dumps(record, indent=1).encode())
    print(json.dumps({"cores": record["cores"], "checks": checks}, indent=1))
    return 0 if all(c["met"] for c in checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
