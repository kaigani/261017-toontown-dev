"""M7 C7.2b: what effects cost the Camera view in the running application (design note
reviews/M7-design-effects-window.md §7.6; rulings F-39, G-21 item 2).

Usage: python scripts/c72b-window-measure.py <toontown binary> <out dir> [--backend webgl2|webgpu] [--moves N]

Windows, a release build, real input. Pinned both ways (F-39), `{cores}` in the out dir naming the core type:
  scripts/pinned-receipt.ps1 -Exe python -Arguments '-X utf8 scripts/c72b-window-measure.py target/release/toontown.exe
    "<out>-{cores}"' -Out <log prefix>

The scene: an opaque square, a half-clear one and 24 brush strokes over the whole camera frame, as in
`examples/c72_budgets.rs`; the Camera view as large as the window gives it (its size in device pixels is in the receipt).
Each case is one set of effects over all three: none, each scope alone, and every scope nested.

- `redraw`: a drag of the Grabber over 6 s. Every frame of it draws the whole picture again. From the canvas's own
  metrics: the interval between frames (a device that cannot keep up makes it longer than the display's) and the page's
  work in each. Bounds (§7.6): a frame in 16.7 ms for each scope alone and in 33 ms nested, at p95. The display's own
  interval is measured beside them, and a frame is late when it took more than one and a half of it.
- `move`: a slider's held value (`fx_preview`, the call each move of a slider makes) to the frame that draws the answer
  with it, each sent after the one before was drawn. Bound: 33 ms for 95 % of the moves.

The receipt is `measurements.json` (kind `toontown.c72b.window-measure`) with the core type (`cores`, from `TT_CORES`).
Exit 0 when every bound holds.
"""

from __future__ import annotations

import argparse
import asyncio
import contextlib
import importlib.util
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
    "clip": [("clipping", {})],
    "shadow": [("dropShadow", {"opacity": 60})],
    "blur 10": [("blur", {"radius": 10})],
    "blur 100": [("blur", {"radius": 100})],
    "line blur 100": [("blur", {"radius": 100, "radial": False, "angle": 30})],
    "nested": [("clipping", {}), ("blur", {"radius": 30}), ("dropShadow", {"opacity": 60}),
               ("colourTransform", {"multAlpha": 0.8, "flatten": True}), ("shake", {"axis": "xy", "amplitude": 0.2, "waveTime": 8})],
}
#: The parameter a case's moves change: the outermost effect's, between two values.
MOVED = {"colourTransform": ("multRed", 0.2, 0.9), "clipping": None, "dropShadow": ("opacity", 20, 90),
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
  try { await raw('fx_preview', { value, generation: was.generation }); } catch (e) { return { error: JSON.stringify(e) }; }
  const answered = performance.now() - t0;
  const ms = await drawn;
  return ms === null ? { error: 'no frame drew the move' } : { ms, answered };
})"""

DISPLAY = r"""new Promise((resolve) => {
  const at = [];
  const tick = (t) => { at.push(t); if (at.length < 121) requestAnimationFrame(tick); else {
    const d = at.slice(1).map((v, i) => v - at[i]).sort((a, b) => a - b); resolve(d[60]); } };
  requestAnimationFrame(tick);
})"""


async def session(endpoint: str, token: str, backend: str, moves: int) -> dict:
    async with contextlib.AsyncExitStack() as stack:
        client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
            headers={"Authorization": f"Bearer {token}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(endpoint, http_client=client))
        s = await stack.enter_async_context(d39.ClientSession(streams[0], streams[1]))
        await s.initialize()

        async def cmd(name: str, params: dict | None = None) -> dict:
            env = await e2e.run_cmd(s, name, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{name}: {json.dumps(env)[:400]}")
            return env.get("result") or {}

        page = d39.Cdp(PORT)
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
        for p in ("timeline", "xsheet", "colour", "properties", "drawingView"):
            await e2e.run_cmd(s, "window.panel.set", {"panelId": p, "visible": False})
        await cmd("window.panel.set", {"panelId": VIEW, "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": VIEW})
        await cmd("tool.active.set", {"toolId": "grabber"})
        await asyncio.sleep(2.0)

        def summary() -> dict:
            return json.loads(page.js("document.querySelector('[data-tt-id=\"%s.canvas\"]').getAttribute('data-tt-value') || '{}'" % VIEW))

        rect = page.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
                       " return {x: b.x, y: b.y, w: b.width, h: b.height, dpr: window.devicePixelRatio || 1}; })()" % VIEW)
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
            if shown != ("tree" if effects else None):
                raise RuntimeError(f"{name}: the view shows {summary().get('effects')}")
            # 6 s of a pan back and forth: more frames than the metrics keep (300), so a case's are its own.
            k, cx, cy = rect["dpr"], rect["x"] + rect["w"] / 2, rect["y"] + rect["h"] / 2
            path = [((cx + 40 * ((i % 40) - 20 if (i // 40) % 2 == 0 else 20 - (i % 40)) / 20) * k, cy * k) for i in range(400)]
            times: dict = {}
            th = threading.Thread(target=e6.os_drag, args=(e2e.APP_PID["pid"], path, 6.0, 0.05, times))
            th.start()
            while th.is_alive():
                await asyncio.sleep(0.1)
            if "error" in times:
                raise RuntimeError(f"{name}: {times['error']}")
            await asyncio.sleep(0.8)
            m = summary().get("metrics") or {}
            row: dict = {"intervalMs": m.get("gestureFrameMs"), "workMs": m.get("gestureWorkMs")}
            moved = MOVED[effects[-1][0]] if effects else None
            if moved:
                param, lo, hi = moved
                got = []
                for i in range(moves):
                    value = {"effectId": last, "frame": 4, "values": {param: round(lo + (hi - lo) * ((i * 7) % 30 + 1) / 31, 4)}}
                    r = page.js("%s(%s, %s)" % (MOVE, json.dumps(VIEW), json.dumps(value)))
                    if "error" in r:
                        raise RuntimeError(f"{name}: {r['error'][:300]}")
                    got.append(r)
                page.js("window.__TAURI_INTERNALS__.invoke('fx_preview', { value: null, generation: %s }).then(() => true)"
                        % json.dumps(summary().get("generation")))
                row["move"], row["moveAnswer"] = stats([r["ms"] for r in got]), stats([r["answered"] for r in got])
            out["cases"][name] = row
            for _ in range((await cmd("edit.history.get", {}))["position"] - start):
                await cmd("edit.undo", {})
        return out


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
    user = Path(tempfile.mkdtemp(prefix="tt-c72b-measure-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}",
           "WEBVIEW2_USER_DATA_FOLDER": str(user / "webview2")}
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen([a.app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                                 "--canvas-backend", a.backend, "--canvas-metrics"], stdout=log, stderr=subprocess.STDOUT, env=env)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            got = asyncio.run(session(d["endpoint"], d["token"], a.backend, a.moves))
        finally:
            e2e.stop(proc)
    late = []
    for name, row in got["cases"].items():
        bound = BOUNDS["redrawNestedMs" if name == "nested" else "redrawMs"]
        interval = (row.get("intervalMs") or {}).get("p95")
        # The display gives frames at its own interval: a frame is late by more than half of one.
        row["redrawBoundMs"] = bound
        row["redrawOk"] = interval is not None and interval <= max(bound, got["displayMs"] * 1.5)
        if not row["redrawOk"]:
            late.append(f"{name}: redraw {interval}")
        if "move" in row:
            row["moveOk"] = row["move"]["p95Ms"] <= BOUNDS["moveMs"]
            if not row["moveOk"]:
                late.append(f"{name}: move {row['move']['p95Ms']}")
    receipt = {"kind": "toontown.c72b.window-measure", "cores": cores, "bounds": BOUNDS, **got, "late": late}
    (out / "measurements.json").write_text(json.dumps(receipt, indent=1) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in receipt.items() if k != "cases"}, indent=1))
    for name, row in got["cases"].items():
        print(f"{name}: interval {row['intervalMs']}, work {row['workMs']}, move {row.get('move')}, answer {row.get('moveAnswer')}")
    return 1 if late else 0


if __name__ == "__main__":
    sys.exit(main())
