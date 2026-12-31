"""M7 C7.3b: what particles cost the Camera view in the running application (design note
reviews/M7-design-particles-window.md §10; rulings F-39, G-58 condition 11).

Usage: python scripts/c73b-window-measure.py <toontown binary> <out dir> [--backend webgl2|webgpu] [--seeks N]

Windows, a release build. Pinned both ways (F-39), `{cores}` in the out dir naming the core type:
  scripts/pinned-receipt.ps1 -Exe python -Arguments '-X utf8 scripts/c73b-window-measure.py target/release/toontown.exe
    "<out>-{cores}"' -Out <log prefix>

The scene: one block of 3,000 snowflakes over 480 frames at 1920 x 1080; the Camera view at least that large in device
pixels. An observer in the page sees every frame the canvas says it drew: the scene's frame, and whether each block had its own places and
pictures in it. A wrapper around the page's `fetch` times the window's own requests for places, from the call to the
answer's bytes.

- `places, one step`: the frame goes on by one, so the state is one step away and nothing was made ahead. Bound 8 ms p95.
- `playback`: 10 s at 24 frames a second, the block's frames 24 to 263, once through. A frame is due when its time of the playback clock begins: the
  clock's zero is the earliest the notice of a frame came, less that frame's time. It is in time when it is shown
  complete before the next one is due, and *k* frames late when *k* more have become due. Bound: 99 of 100 in time, none over 2 late. The
  requests of these frames are in `playbackPlaces`.
- `work`: the canvas's own time a frame (`--canvas-metrics`) while the same scene plays with the block and with it hidden; the
  difference at p95 is the particles'. Bound 1 ms.
- `seek`: from frame 1 to frame 240 of a block that was never simulated (another seed each time), the command sent to the frame that shows
  it complete. Bound 100 ms p95.
- `gpu`: a redraw of the block alone, with a slider's held values on a Colour Transform over it that changes no pixel's cost; a timer query on the WebGL2
  back end. Bound 2 ms p95 for the block, the same scene without it subtracted.
- `nested`: the block under every scope of `c72b-window-measure.py`'s nested case, redrawn the same way. Bound 33 ms p95, the interval and the GPU's time.

The receipt is `measurements.json` (kind `toontown.c73b.window-measure`) with the core type (`cores`, from `TT_CORES`).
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
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def _load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


base = _load("c72bmeasure", "c72b-window-measure.py")
d39, e2e, e6, stats = base.d39, base.e2e, base.e6, base.stats
VIEW, PORT = base.VIEW, base.PORT
BOUNDS = {"placesMs": 8.0, "inTime": 0.99, "framesLate": 2, "workMs": 1.0, "seekMs": 100.0, "gpuMs": 2.0, "nestedMs": 33.0}
FPS = 24
PLAYED = (24, 263)
NESTED = [("blur", {"radius": 30}), ("dropShadow", {"opacity": 60}), ("colourTransform", {"multAlpha": 0.8, "flatten": True}),
          ("shake", {"axis": "xy", "amplitude": 0.2, "waveTime": 8})]

WATCH = r"""(() => {
  const w = (window.__ttPlaces = { asks: [], shown: [], told: [] });
  const real = window.fetch;
  window.fetch = function (url, ...rest) {
    const mine = String(url?.url ?? url).includes('canvas_particles');
    const t0 = performance.now();
    const out = real.call(this, url, ...rest);
    if (!mine) return out;
    return out.then((r) => {
      for (const k of ['arrayBuffer', 'json', 'text']) {
        const was = r[k].bind(r);
        r[k] = async () => { const v = await was(); w.asks.push([t0, performance.now() - t0, v?.byteLength ?? 0]); return v; };
      }
      return r;
    });
  };
  const el = document.querySelector('[data-tt-id="cameraView.canvas"]');
  let last = '';
  new MutationObserver(() => {
    const p = JSON.parse(el.getAttribute('data-tt-value') || '{}').particles;
    const key = JSON.stringify(p ?? null);
    if (key !== last) { last = key; w.shown.push([performance.now(), p?.frame ?? null, p?.settled ?? null]); }
  }).observe(el, { attributes: true, attributeFilter: ['data-tt-value'] });
  return true;
})()"""

#: When the window is told of each played frame.
TOLD = r"""(async () => {
  const w = window.__ttPlaces;
  const id = window.__TAURI_INTERNALS__.transformCallback((e) => {
    const p = typeof e?.payload === 'string' ? JSON.parse(e.payload) : e?.payload;
    for (const x of Array.isArray(p) ? p : [p]) if (x?.name === 'shell.playbackFrame') w.told.push([performance.now(), x.payload?.frame, x.payload?.playing]);
  });
  await window.__TAURI_INTERNALS__.invoke('plugin:event|listen', { event: 'engine-event', target: { kind: 'Any' }, handler: id });
  return true;
})()"""


#: `c72b-window-measure.py` holds its values at frame 4; the block is full at frame 240.
REDRAW = base.REDRAW.replace("frame: 4,", "frame: 240,")


def late(told: list, shown: list, first: int, last: int) -> dict:
    """Each played frame's lateness: 0 when it was complete before the next one was due."""
    period = 1000.0 / FPS
    whole: dict = {}
    for t, f, settled in shown:
        if settled and f is not None:
            whole.setdefault(f, t)
    at = {f: t for t, f, _playing in told if f is not None}
    zero = min(t - (f - first) * period for f, t in at.items() if first <= f <= last)
    frames = range(first, last + 1)
    by = []
    for f in frames:
        due = zero + (f - first) * period
        # A frame that was never complete alone is late until a later one was.
        t = min((whole[g] for g in range(f, last + 1) if g in whole), default=None)
        by.append(None if t is None else max(0, int((t - due) // period)))
    n = len(by)
    never = [f for f in frames if f not in whole]
    return {"frames": n, "inTime": round(sum(1 for b in by if b == 0) / n, 4), "latestFrames": max((b for b in by if b is not None), default=None),
            "withoutOne": sum(1 for b in by if b is None), "notCompleteAlone": len(never), "which": never[:20],
            "afterDue": stats([whole[f] - (zero + (f - first) * period) for f in frames if f in whole])}


async def session(endpoint: str, token: str, seeks: int, metrics: bool) -> dict:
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

        for attempt in range(30):
            try:
                page = d39.Cdp(PORT)
                break
            except RuntimeError:
                if attempt == 29:
                    raise
                await asyncio.sleep(1.0)
        await cmd("project.create", {"name": "Particles measure", "onUnsaved": "discard"})
        fx = (await cmd("fx.create", {"type": "natureParticles", "name": "Snow", "startFrame": 1,
                                      "blocks": [{"type": "snow", "seed": 1, "static": {"duration": 480, "maxParticles": 3000},
                                                  "dynamic": {"intensity": 60}}]}))["effectIds"][0]
        blk = (await cmd("fx.block.get", {"effectId": fx, "frame": 1}))["id"]
        for p in ("timeline", "xsheet", "functionEditor", "storyline", "colour", "properties", "library", "pen", "text", "cells", "drawingView"):
            await e2e.run_cmd(s, "window.panel.set", {"panelId": p, "visible": False})
        await cmd("window.panel.set", {"panelId": VIEW, "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": VIEW})
        await cmd("tool.active.set", {"toolId": "grabber"})
        await asyncio.sleep(2.0)
        rect = await base.grow(page)
        await cmd("view.transform.reset", {"viewId": VIEW})

        def summary() -> dict:
            return json.loads(page.js("document.querySelector('[data-tt-id=\"%s.canvas\"]').getAttribute('data-tt-value') || '{}'" % VIEW))

        async def whole(frame: int | None = None, within: float = 30.0) -> None:
            end = time.monotonic() + within
            while time.monotonic() < end:
                p = summary().get("particles") or {}
                if p.get("settled") and (frame is None or p.get("frame") == frame):
                    return
                await asyncio.sleep(0.03)
            raise RuntimeError(f"not settled at {frame}: {summary().get('particles')}")

        await cmd("app.context.set", {"elementId": fx, "frame": 24})
        await whole(24)
        page.js(WATCH)
        page.js(TOLD)
        page.js(base.COUNT)
        take = lambda: json.loads(page.js("JSON.stringify(window.__ttPlaces)"))  # noqa: E731
        clear = lambda: page.js("(() => { const w = window.__ttPlaces; w.asks.length = w.shown.length = w.told.length = 0; return true; })()")  # noqa: E731
        out: dict = {"view": [round(rect["w"] * rect["dpr"]), round(rect["h"] * rect["dpr"])], "displayMs": round(page.js(base.DISPLAY), 2),
                     "backend": summary().get("backend")}

        async def play() -> dict:
            first, last = PLAYED
            await cmd("playback.stop", {})
            await cmd("playback.range.set", {"start": first, "end": last})
            await cmd("playback.loop.set", {"enabled": False})
            await cmd("app.context.set", {"frame": first})
            await asyncio.sleep(2.0)
            clear()
            await cmd("playback.start", {})
            await asyncio.sleep((last - first + 1) / FPS - 0.6)
            m = (summary().get("metrics") or {})
            await asyncio.sleep(1.6)
            await cmd("playback.stop", {})
            return {"work": stats(m.get("idleWork") or []), **take()}

        if metrics:
            # The metrics keep the summary back, two a second: nothing else is measured with them.
            played = await play()
            await cmd("element.visibility.set", {"elementIds": [fx], "scope": "scene", "visible": False})
            still = await play()
            return {"work": {"with": played["work"], "without": still["work"]}}

        # One step away, the frame set by a command.
        clear()
        for f in range(25, 145):
            await cmd("app.context.set", {"frame": f})
            await whole(f)
        asks = take()["asks"]
        out["places"] = {**stats([a[1] for a in asks]), "bytes": max(a[2] for a in asks)}

        got = await play()
        out["played"] = late(got["told"], got["shown"], *PLAYED)
        out["playedPlaces"] = stats([a[1] for a in got["asks"]])

        # A block never simulated, seen first at frame 240.
        took = []
        for i in range(seeks):
            await cmd("app.context.set", {"frame": 1})
            await cmd("fx.block.seed.set", {"blockId": blk, "seed": 1000 + i})
            await whole(1)
            await asyncio.sleep(0.3)
            clear()
            # Sent by the page, as a click on the ruler sends it.
            told = page.js("(() => { const t = performance.now(); window.__TAURI_INTERNALS__.invoke('run_command', "
                           "{ json: JSON.stringify({ command: 'timeline.currentFrame.set', params: { frame: 240 } }) }); return t; })()")
            await whole(240)
            w = take()
            shown = min(t for t, f, settled in w["shown"] if f == 240 and settled)
            took.append(shown - told)
        out["seek"] = stats(took)

        # The GPU's time: the block, and the scene without it.
        async def redraw(name: str, effects: list, hidden: bool = False) -> dict:
            start = (await cmd("edit.history.get", {}))["position"]
            inner, last = [fx], None
            for ty, params in effects:
                last = (await cmd("fx.create", {"type": ty, "childIds": inner, "startFrame": 1, "duration": 480, "params": params}))["effectIds"][0]
                inner = [last]
            if hidden:
                await cmd("element.visibility.set", {"elementIds": [fx], "scope": "scene", "visible": False})
            await cmd("app.context.set", {"elementId": last, "frame": 240})
            await asyncio.sleep(1.5)
            shown = (summary().get("effects") or {}).get("shows")
            if shown != "tree" and not hidden:
                raise RuntimeError(f"{name}: the view shows {summary().get('effects')}")
            param, lo, hi = base.MOVED[effects[-1][0]]
            values = [round(lo + (hi - lo) * ((i * 7) % 30 + 1) / 31, 4) for i in range(30)]
            r = page.js("%s(%s, %s, %s, %s, 6000)" % (REDRAW, *(json.dumps(v) for v in (VIEW, last, param, values))))
            page.js("window.__TAURI_INTERNALS__.invoke('fx_preview', { json: JSON.stringify({ value: null, generation: %s }) }).then(() => { window.dispatchEvent(new CustomEvent('tt-effect-held', { detail: { newest: true } })); return true; })"
                    % json.dumps(summary().get("generation")))
            for _ in range((await cmd("edit.history.get", {}))["position"] - start):
                await cmd("edit.undo", {})
            return {"redraws": stats(r["redraws"]), "drawCalls": stats(r["calls"]), "gpu": stats(r["gpu"]) if r["timed"] and r["gpu"] else None}

        colour = [("colourTransform", {"multAlpha": 0.8, "flatten": False})]
        out["gpu"] = {"with": await redraw("block", colour), "without": await redraw("no block", colour, hidden=True)}
        out["nested"] = await redraw("nested", NESTED)
        return out


def run(app: str, backend: str, seeks: int, metrics: bool = False) -> dict:
    user = Path(tempfile.mkdtemp(prefix="tt-c73b-measure-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(
        json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = user / "discovery.json"
    env = {**os.environ, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}",
           "WEBVIEW2_USER_DATA_FOLDER": str(user / "webview2")}
    args = [app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery), "--canvas-backend", backend, *(["--canvas-metrics"] if metrics else [])]
    with open(user / "app.log", "ab") as log:
        proc = subprocess.Popen(args, stdout=log, stderr=subprocess.STDOUT, env=env)
        e2e.APP_PID["pid"] = proc.pid
        try:
            d = e2e.wait_discovery(discovery, proc)
            return asyncio.run(session(d["endpoint"], d["token"], seeks, metrics))
        finally:
            e2e.stop(proc)


def judge(got: dict) -> list:
    over = []

    def check(name: str, value, bound, ok: bool) -> None:
        if not ok:
            over.append(f"{name}: {value}, bound {bound}")

    check("places p95", got["places"]["p95Ms"], BOUNDS["placesMs"], got["places"]["p95Ms"] <= BOUNDS["placesMs"])
    p = got["played"]
    check("played in time", p["inTime"], BOUNDS["inTime"], p["inTime"] >= BOUNDS["inTime"])
    check("played, the latest", p["latestFrames"], BOUNDS["framesLate"], p["withoutOne"] == 0 and (p["latestFrames"] or 0) <= BOUNDS["framesLate"])
    w = got["work"]
    if w["with"]["n"] and w["without"]["n"]:
        more = round(w["with"]["p95Ms"] - w["without"]["p95Ms"], 3)
        w["more"] = more
        check("work p95", more, BOUNDS["workMs"], more <= BOUNDS["workMs"])
    else:
        check("work", w, BOUNDS["workMs"], False)
    check("seek p95", got["seek"]["p95Ms"], BOUNDS["seekMs"], got["seek"]["p95Ms"] <= BOUNDS["seekMs"])
    g = got["gpu"]
    if g["with"]["gpu"] and g["without"]["gpu"]:
        more = round(g["with"]["gpu"]["p95Ms"] - g["without"]["gpu"]["p50Ms"], 3)
        g["more"] = more
        check("GPU", more, BOUNDS["gpuMs"], more <= BOUNDS["gpuMs"])
    n = got["nested"]
    check("nested, the interval", n["redraws"]["p95Ms"], BOUNDS["nestedMs"], n["redraws"]["p95Ms"] <= max(BOUNDS["nestedMs"], got["displayMs"] * 1.5))
    if n["gpu"]:
        check("nested, the GPU", n["gpu"]["p95Ms"], BOUNDS["nestedMs"], n["gpu"]["p95Ms"] <= BOUNDS["nestedMs"])
    return over


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--backend", default="webgl2", choices=["webgl2", "webgpu"])
    ap.add_argument("--seeks", type=int, default=30)
    a = ap.parse_args()
    cores = os.environ.get("TT_CORES", "unpinned")
    out = Path(a.out.replace("{cores}", cores)).resolve()
    out.mkdir(parents=True, exist_ok=True)
    e6.dpi_aware()
    got = {**run(a.app, a.backend, a.seeks), **run(a.app, a.backend, a.seeks, metrics=True)}
    (out / "measurements.json").write_text(json.dumps(got, indent=1) + "\n", encoding="utf-8")
    over = judge(got)
    receipt = {"kind": "toontown.c73b.window-measure", "cores": cores, "bounds": BOUNDS, **got, "over": over}
    (out / "measurements.json").write_text(json.dumps(receipt, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(receipt, indent=1))
    return 1 if over else 0


if __name__ == "__main__":
    sys.exit(main())
