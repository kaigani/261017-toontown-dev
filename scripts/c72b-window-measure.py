"""M7 C7.2b: what effects cost the Camera view in the running application (design note
reviews/M7-design-effects-window.md §7.6; rulings F-39, G-21 item 2).

Usage: python scripts/c72b-window-measure.py <toontown binary> <out dir> [--backend webgl2|webgpu] [--moves N]

Windows, a release build, real input. Pinned both ways (F-39), `{cores}` in the out dir naming the core type:
  scripts/pinned-receipt.ps1 -Exe python -Arguments '-X utf8 scripts/c72b-window-measure.py target/release/toontown.exe
    "<out>-{cores}"' -Out <log prefix>

The scene: an opaque square, a half-clear one and 24 brush strokes over the whole camera frame, as in
`examples/c72_budgets.rs`; the Camera view at least 1920 x 1080 device pixels, the size the bounds are stated for: the
window is made larger than the screen where it has to be (the view's size is in the receipt).
Each case is one set of effects over all three: none, each scope alone, and every scope nested.

- `redraw`: 6 s of held values one after another, as a slider's drag sends them (`none`: the window at rest, for
  comparison; nothing is redrawn). Each answer draws the whole picture anew: the receipt has how many frames did, their
  draw calls and the GPU's own time in each (a timer query, the WebGL2 back end). Bounds (§7.6): the GPU's time and the interval between
  one redraw and the next at p95, 16.7 ms for each scope alone and 33 ms nested. The display's own interval at rest is
  measured beside them, and a redraw is late when it came more than one and a half of it after the last. (A pan is no measure: it moves the finished
  picture, three draw calls a frame.)
- `move`: a slider's held value (`fx_preview` and the view's notice, as each move of a slider makes them) to the frame
  that draws the answer with it, each sent after the one before was drawn. Bound: 33 ms for 95 % of the moves.

The receipt is `measurements.json` (kind `toontown.c72b.window-measure`) with the core type (`cores`, from `TT_CORES`).
Exit 0 when every bound holds.
"""

from __future__ import annotations

import argparse
import asyncio
import contextlib
import ctypes
import ctypes.wintypes
import importlib.util
import json
import os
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


colour = _load("c71bmeasure", "c71b-window-measure.py")
d39, e2e = colour.d39, colour.e2e
e6, stats = d39.e6, colour.stats
VIEW = "cameraView"
PORT = 9243

#: name -> the effects, the first innermost; `M` stands for the mask, every other child for the body.
CASES = {
    "none": [],
    "colour": [("colourTransform", {"multAlpha": 0.8, "flatten": False})],
    "flatten": [("colourTransform", {"multAlpha": 0.8, "flatten": True})],
    "clip under a colour": [("clipping", {}), ("colourTransform", {"multAlpha": 0.8, "flatten": False})],
    "shadow": [("dropShadow", {"opacity": 60})],
    "blur": [("blur", {"radius": 100})],
    "line blur": [("blur", {"radius": 100, "radial": False, "angle": 30})],
    "nested": [("clipping", {}), ("blur", {"radius": 30}), ("dropShadow", {"opacity": 60}),
               ("colourTransform", {"multAlpha": 0.8, "flatten": True}), ("shake", {"axis": "xy", "amplitude": 0.2, "waveTime": 8})],
}
#: The parameter a case's moves change: the outermost effect's, between two values.
MOVED = {"colourTransform": ("multRed", 0.2, 0.9), "dropShadow": ("opacity", 20, 90),
         "blur": ("radius", 5, 95), "shake": ("amplitude", 0.05, 0.4)}
BOUNDS = {"redrawMs": 16.7, "redrawNestedMs": 33.0, "moveMs": 33.0}

MOVE = r"""(async (view, value) => {
  const raw = window.__TAURI_INTERNALS__.invoke;
  const el = document.querySelector('[data-tt-id="' + view + '.canvas"]');
  const at = () => JSON.parse(el.getAttribute('data-tt-value') || '{}');
  const was = at();
  const before = was.effects?.drawn ?? -1;
  const t0 = performance.now();
  const drawn = new Promise((resolve) => {
    let done = false;
    const end = (v) => { if (!done) { done = true; obs.disconnect(); clearTimeout(timer); resolve(v); } };
    const obs = new MutationObserver(() => { if ((at().effects?.drawn ?? -1) > before) end(performance.now() - t0); });
    obs.observe(el, { attributes: true, attributeFilter: ['data-tt-value'] });
    const timer = setTimeout(() => end(null), 5000);
  });
  try { await raw('fx_preview', { json: JSON.stringify({ value, generation: was.generation }) }); } catch (e) { return { error: JSON.stringify(e) }; }
  const answered = performance.now() - t0;
  window.dispatchEvent(new CustomEvent('tt-effect-held', { detail: { newest: true } }));
  const ms = await drawn;
  return ms === null ? { error: 'no frame drew the move' } : { ms, answered };
})"""

#: Counts the canvas's draw calls and asks the GPU how long each frame of them took.
COUNT = r"""(() => {
  const n = (window.__ttDraws = { calls: 0, gpu: [], timed: false, open: null, left: [] });
  const p = WebGL2RenderingContext.prototype;
  for (const k of ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced']) {
    const was = p[k];
    p[k] = function (...a) {
      n.calls += 1;
      const ext = this.getExtension('EXT_disjoint_timer_query_webgl2');
      if (ext && !n.open) {
        n.timed = true;
        const q = (n.open = this.createQuery());
        this.beginQuery(ext.TIME_ELAPSED_EXT, q);
        queueMicrotask(() => { this.endQuery(ext.TIME_ELAPSED_EXT); n.open = null; n.left.push([this, q, n.calls]); });
      }
      return was.apply(this, a);
    };
  }
  return true;
})()"""

#: Held values for `ms` milliseconds, the next when the one before has arrived, as `HeldEffect` sends them.
REDRAW = r"""(async (view, effectId, param, values, ms) => {
  const raw = window.__TAURI_INTERNALS__.invoke;
  const el = document.querySelector('[data-tt-id="' + view + '.canvas"]');
  const n = window.__ttDraws;
  const at = () => JSON.parse(el.getAttribute('data-tt-value') || '{}');
  const { generation } = at();
  const frames = [], redraws = [], calls = [], gpu = [];
  let last = null, drawn = at().effects?.drawn, was = n.calls, on = true, end = null;
  const closed = new Promise((resolve) => { end = resolve; });
  n.left.length = 0;
  const tick = (t) => {
    if (last !== null) frames.push(t - last);
    last = t;
    while (n.left.length && n.left[0][0].getQueryParameter(n.left[0][1], WebGL2RenderingContext.QUERY_RESULT_AVAILABLE)) {
      const [gl, q] = n.left.shift();
      gpu.push(gl.getQueryParameter(q, gl.QUERY_RESULT) / 1e6);
      gl.deleteQuery(q);
    }
    const now = at().effects?.drawn;
    if (now !== drawn) { redraws.push(t); calls.push(n.calls - was); drawn = now; }
    was = n.calls;
    if (on || (n.left.length && t < until + 1500)) requestAnimationFrame(tick); else end();
  };
  const until = performance.now() + ms;
  requestAnimationFrame(tick);
  let i = 0;
  while (performance.now() < until) {
    if (param) await raw('fx_preview', { json: JSON.stringify({ value: { effectId, frame: 4, values: { [param]: values[i++ % values.length] } }, generation }) });
    window.dispatchEvent(new CustomEvent('tt-effect-held', { detail: { newest: true } }));
    await new Promise((resolve) => requestAnimationFrame(resolve));
  }
  on = false;
  await closed;
  return { frames, calls, gpu, timed: n.timed, redraws: redraws.slice(1).map((t, j) => t - redraws[j]),
           held: i > 0 ? values[(i - 1) % values.length] : null };
})"""

DISPLAY = r"""new Promise((resolve) => {
  const at = [];
  const tick = (t) => { at.push(t); if (at.length < 121) requestAnimationFrame(tick); else {
    const d = at.slice(1).map((v, i) => v - at[i]).sort((a, b) => a - b); resolve(d[60]); } };
  requestAnimationFrame(tick);
})"""


def view_rect(page) -> dict:
    return page.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
                   " return {x: b.x, y: b.y, w: b.width, h: b.height, dpr: window.devicePixelRatio || 1}; })()" % VIEW)


async def grow(page, width: int = 1920, height: int = 1080) -> dict:
    """The window as large as a view of `width` x `height` device pixels needs, from the screen's corner."""
    u = ctypes.windll.user32
    box = (ctypes.c_long * 4)()
    for _ in range(4):
        got = view_rect(page)
        dw, dh = width - round(got["w"] * got["dpr"]), height - round(got["h"] * got["dpr"])
        if dw <= 0 and dh <= 0:
            return got
        hwnd = d39.front()
        u.GetWindowRect(ctypes.wintypes.HWND(hwnd), ctypes.byref(box))
        # SWP_NOSENDCHANGING: without it the system holds a window to the screen's size.
        u.SetWindowPos(ctypes.wintypes.HWND(hwnd), None, 0, 0, box[2] - box[0] + max(dw, 0), box[3] - box[1] + max(dh, 0), 0x0004 | 0x0400)
        await asyncio.sleep(1.5)
    raise RuntimeError(f"the view stays at {view_rect(page)}")


async def session(endpoint: str, token: str, moves: int) -> dict:
    async with contextlib.AsyncExitStack() as stack:
        client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
            headers={"Authorization": f"Bearer {token}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(endpoint, http_client=client))
        s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
        await s.initialize()

        async def cmd(name: str, params: dict | None = None) -> dict:
            env = await e2e.run_cmd(s, name, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{name}: {json.dumps(env)[:400]}")
            return env.get("result") or {}

        # On the efficiency cores the page is there before its controls are.
        for attempt in range(30):
            try:
                page = d39.Cdp(PORT)
                break
            except RuntimeError:
                if attempt == 29:
                    raise
                await asyncio.sleep(1.0)
        await cmd("project.create", {"name": "Effects measure", "onUnsaved": "discard"})
        pal = (await cmd("colour.palette.list"))["palettes"][0]["id"]
        paint = [(await cmd("colour.swatch.create", {"paletteId": pal, "name": n, "kind": "solid", "value": {"rgba": v}}))["colourId"]
                 for n, v in (("back", "#C04020FF"), ("glass", "#2040E080"), ("ink", "#102010FF"))]
        await cmd("colour.current.set", {"colourId": paint[2]})

        async def element(name: str) -> str:
            el = (await cmd("element.create", {"type": "drawing", "name": name}))["elementIds"][0]
            await cmd("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            return el

        async def box(el: str, x0: float, y0: float, x1: float, y1: float, fill: str) -> None:
            await cmd("app.context.set", {"elementId": el, "frame": 1})
            z = await cmd("draw.rectangle.add", {"elementId": el, "frame": 1, "from": {"x": x0, "y": y0}, "to": {"x": x1, "y": y1}, "layer": "new"})
            await cmd("colour.paint.apply", {"objectIds": z["zoneIds"], "colourId": fill})

        back, glass, lines, mask = [await element(n) for n in ("Back", "Glass", "Lines", "Mask")]
        await box(back, -900, -600, 900, 600, paint[0])
        await box(glass, -900, -600, 0, 600, paint[1])
        await box(mask, -500, -300, 500, 300, paint[0])
        for i in range(24):
            x = i * 48 - 552
            await cmd("draw.stroke.add", {"elementId": lines, "frame": 1, "kind": "brush", "colourId": paint[2],
                                          "points": [{"x": x, "y": -320, "pressure": 1}, {"x": x + 60, "y": 0, "pressure": 0.4}, {"x": x - 20, "y": 320, "pressure": 1}],
                                          "pen": {"tipShape": "round", "minSize": 4, "maxSize": 26, "tipAngle": 0}})
        await cmd("element.visibility.set", {"elementIds": [mask], "scope": "scene", "visible": False})
        for p in ("timeline", "xsheet", "functionEditor", "storyline", "colour", "properties", "library", "pen", "text", "cells", "drawingView"):
            await e2e.run_cmd(s, "window.panel.set", {"panelId": p, "visible": False})
        await cmd("window.panel.set", {"panelId": VIEW, "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": VIEW})
        await cmd("tool.active.set", {"toolId": "grabber"})
        await asyncio.sleep(2.0)

        def summary() -> dict:
            return json.loads(page.js("document.querySelector('[data-tt-id=\"%s.canvas\"]').getAttribute('data-tt-value') || '{}'" % VIEW))

        rect = await grow(page)
        page.js(COUNT)
        out: dict = {"view": [round(rect["w"] * rect["dpr"]), round(rect["h"] * rect["dpr"])], "displayMs": round(page.js(DISPLAY), 2),
                     "backend": summary().get("backend"), "cases": {}}
        for name, effects in CASES.items():
            start = (await cmd("edit.history.get", {}))["position"]
            inner, last = [back, glass, lines], None
            for ty, params in effects:
                last = (await cmd("fx.create", {"type": ty, "childIds": inner, "startFrame": 1, "duration": 24, "params": params}))["effectIds"][0]
                if ty == "clipping":
                    await cmd("fx.paramElement.add", {"effectId": last, "slot": "mask", "elementIds": [mask]})
                    await cmd("element.visibility.set", {"elementIds": [mask], "scope": "scene", "visible": True})
                inner = [last]
            await cmd("app.context.set", {"elementId": last or back, "frame": 4})
            await cmd("tool.active.set", {"toolId": "grabber"})
            await cmd("view.transform.reset", {"viewId": VIEW})
            await asyncio.sleep(1.0)
            shown = (summary().get("effects") or {}).get("shows")
            if shown != "tree":
                raise RuntimeError(f"{name}: the view shows {summary().get('effects')}")
            moved = MOVED[effects[-1][0]] if effects else None
            param, lo, hi = moved or (None, 0, 0)
            values = [lo + (hi - lo) * ((i * 7) % 30 + 1) / 31 for i in range(30)]
            values = [round(v) if isinstance(lo, int) else round(v, 4) for v in values]
            r = page.js("%s(%s, %s, %s, %s, 6000)" % (REDRAW, *(json.dumps(v) for v in (VIEW, last, param, values))))
            if effects and len(r["redraws"]) < 10:
                raise RuntimeError(f"{name}: only {len(r['redraws'])} frames drew the picture again")
            row: dict = {"displayFrames": stats(r["frames"]), "redraws": stats(r["redraws"]), "drawCalls": stats(r["calls"]),
                         "gpu": stats(r["gpu"]) if r["timed"] and r["gpu"] else None}
            if moved:
                got, held, k = [], r.get("held"), 0
                for i in range(moves):
                    # A value the kernel holds already moves nothing (how far the redraws went decides which that is).
                    if values[k % 30] == held:
                        k += 1
                    held = values[k % 30]
                    k += 1
                    value = {"effectId": last, "frame": 4, "values": {param: held}}
                    r = page.js("%s(%s, %s)" % (MOVE, json.dumps(VIEW), json.dumps(value)))
                    if "error" in r:
                        raise RuntimeError(f"{name}: {r['error'][:300]}")
                    got.append(r)
                row["move"], row["moveAnswer"] = stats([r["ms"] for r in got]), stats([r["answered"] for r in got])
                page.js("window.__TAURI_INTERNALS__.invoke('fx_preview', { json: JSON.stringify({ value: null, generation: %s }) }).then(() => { window.dispatchEvent(new CustomEvent('tt-effect-held', { detail: { newest: true } })); return true; })"
                        % json.dumps(summary().get("generation")))
            out["cases"][name] = row
            for _ in range((await cmd("edit.history.get", {}))["position"] - start):
                await cmd("edit.undo", {})
        return out


def run(app: str, backend: str, moves: int) -> dict:
    user = Path(tempfile.mkdtemp(prefix="tt-c72b-measure-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}",
           "WEBVIEW2_USER_DATA_FOLDER": str(user / "webview2")}
    args = [app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery), "--canvas-backend", backend]
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen(args, stdout=log, stderr=subprocess.STDOUT, env=env)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            return asyncio.run(session(d["endpoint"], d["token"], moves))
        finally:
            e2e.stop(proc)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--backend", default="webgl2", choices=["webgl2", "webgpu"])
    ap.add_argument("--moves", type=int, default=100)
    a = ap.parse_args()
    cores = os.environ.get("TT_CORES", "unpinned")
    out = Path(a.out.replace("{cores}", cores)).resolve()
    out.mkdir(parents=True, exist_ok=True)
    e6.dpi_aware()
    got = run(a.app, a.backend, a.moves)
    late = []
    for name, row in got["cases"].items():
        bound = BOUNDS["redrawNestedMs" if name == "nested" else "redrawMs"]
        interval, gpu = row["redraws" if row["redraws"]["n"] else "displayFrames"]["p95Ms"], (row["gpu"] or {}).get("p95Ms")
        # The display gives frames at its own interval: a frame is late by more than half of one.
        row["redrawBoundMs"] = bound
        row["redrawOk"] = interval <= max(bound, got["displayMs"] * 1.5) and (gpu is None or gpu <= bound)
        if not row["redrawOk"]:
            late.append(f"{name}: redraw {interval}, GPU {gpu}")
        if "move" in row:
            row["moveOk"] = row["move"]["p95Ms"] <= BOUNDS["moveMs"]
            if not row["moveOk"]:
                late.append(f"{name}: move {row['move']['p95Ms']}")
    receipt = {"kind": "toontown.c72b.window-measure", "cores": cores, "bounds": BOUNDS, **got, "late": late}
    (out / "measurements.json").write_text(json.dumps(receipt, indent=1) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in receipt.items() if k != "cases"}, indent=1))
    for name, row in got["cases"].items():
        print(f"{name}: " + ", ".join(f"{k} {json.dumps(v)}" for k, v in row.items()))
    return 1 if late else 0


if __name__ == "__main__":
    sys.exit(main())
