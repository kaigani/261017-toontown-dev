"""M7 C7.1b: the colour window's budgets in the running application (plan §6; rulings G-6, F-39).

Usage: python scripts/c71b-window-measure.py <toontown binary> <out dir> [--runs N] [--panel] [--bounds workstation|ci]

Pinned both ways (F-39), `{cores}` in the out dir naming the core type:
  scripts/pinned-receipt.ps1 -Exe python -Arguments '-X utf8 scripts/c71b-window-measure.py target/release/toontown.exe
    "reviews/evidence/M7-C7.1b/window-1-{cores}"' -Out <log prefix>

Launches the product with the webview's debugging port, builds the scenes over the MCP connection, and times each trip
inside the main window's page: `performance.now()` from the page's own IPC call to the frame that draws its result. A
frame is "drawn" when the Drawing view's summary (`data-tt-value`) reports a higher `coloursDrawn`, the count of frames
that applied new colours or colour previews; a MutationObserver on the attribute resolves it (the summary is written
at the end of the frame callback that drew). The application runs without `--canvas-metrics`, so the summary is
written every frame it changes. Each population has N runs (default 60):

- `previewMove`: the colour editor's drag move: `colour_preview` (the host relay the editor's every move sends) of a
  new value of a swatch painted in 2,000 zones of one drawing, to the frame that draws it (plan §6: 16.7 ms p95). Each
  move is sent right after the previous one's frame, as a drag's moves follow one another. Every timed trip also
  counts the display frames from its start to its draw (`frames`: how many trips drew in their first, second, ...).
- `commitSample`: `colour.swatch.set` of the colour Bob's rectangle is painted with, on the sample scene (Bob, a painted
  rectangle; Ann, an ellipse), to the frame that draws it (plan §6: 50 ms p95). Each commit starts 0.3 s after the
  previous one's draw, from a quiet engine; its answer's time is beside it.
- `commitFixture`: the same on the 2,000-zone drawing (reported, not claimed).
- `commitDrawing`: beside them, a drawing commit (`draw.rectangle.add` on Bob's drawing) to the frame that draws it,
  the host's commit path without colour (reported).
- `editTexture`: the Edit Texture tool's drag move on a texture-filled zone: `fill_press` on a corner handle of the
  drawn manipulator, then `fill_preview` at a new point each run (the read each pointer move makes; plan §6: 16.7 ms
  p95, as M6 C6.2b's `previewMove`); the press is dropped afterwards.
- Ruling G-6, figures without bounds, with a 10,000-swatch palette current and names shown (one swatch a row):
  `panelMount` (`window.panel.set` showing the Colour panel to the frame after its first rows exist; 20 runs),
  `panelScroll` (the list's `scrollTop` set to a far row to the frame after that row exists) and `panelCommit`
  (`colour.swatch.set` of a swatch in view to the frame after its row changed; beside it the canvas frame).

The receipt is `measurements.json` (kind `toontown.c71b.window-measure`) with every population and the core type it
ran on (`cores`, from `TT_CORES`; `scripts/pinned-receipt.ps1` runs it pinned both ways, F-39).
"""

from __future__ import annotations

import argparse
import asyncio
import contextlib
import importlib.util
import json
import os
import platform
import struct
import sys
import tempfile
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def _load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


d39 = _load("c71bd39", "c43-d39-bindings.py")
e2e = d39.e2e

BOUNDS = {"workstation": {"previewMove": 16.7, "commitSample": 50.0, "editTexture": 16.7}}
BOUNDS["ci"] = {k: v * 10 for k, v in BOUNDS["workstation"].items()}
GRID = (50, 40)  # 2,000 rectangles
BIG = 10_000  # swatches in the G-6 palette
MOUNTS = 20
IDLE_S = 0.3  # between two commits (a person's commits are seconds apart)

# The page's own IPC calls, timed in the page. `inv(command, request)` answers {ms, value} or {ms, error};
# `drawn(view, before, start)` resolves when the view's summary reports more than `before` colour frames, with the time
# from `start`; `appear(selector, start)` when an element matching the selector exists, then one animation frame.
PAGE = r"""
window.__ttColour = window.__ttColour || (() => {
  const raw = window.__TAURI_INTERNALS__.invoke;
  const dec = (r) => {
    if (typeof r === 'string') return JSON.parse(r);
    if (r instanceof ArrayBuffer) return JSON.parse(new TextDecoder().decode(r));
    if (ArrayBuffer.isView(r)) return JSON.parse(new TextDecoder().decode(r));
    return r;
  };
  const call = (command, request) => raw(command, { json: JSON.stringify(request) }).then(dec);
  const inv = async (command, request) => {
    const t0 = performance.now();
    try {
      const v = await call(command, request);
      return { ms: performance.now() - t0, value: v };
    } catch (e) {
      return { ms: performance.now() - t0, error: String(e) };
    }
  };
  const canvas = (view) => document.querySelector('[data-tt-id="' + view + '.canvas"]');
  const summary = (view) => JSON.parse(canvas(view)?.getAttribute('data-tt-value') || '{}');
  const drawnCount = (view) => summary(view).coloursDrawn ?? -1;
  const drawn = (view, before, start, limit = 5000) => new Promise((resolve) => {
    const el = canvas(view);
    let done = false;
    const finish = (v) => { if (!done) { done = true; obs.disconnect(); clearTimeout(timer); resolve(v); } };
    const check = () => { if (drawnCount(view) > before) finish(performance.now() - start); };
    const obs = new MutationObserver(check);
    obs.observe(el, { attributes: true, attributeFilter: ['data-tt-value'] });
    const timer = setTimeout(() => finish(null), limit);
    check();
  });
  const frame = () => new Promise((r) => requestAnimationFrame(() => r()));
  // The display frames: `frames()` counts every frame begun, the one whose callbacks are running included (the
  // canvas's callback may run before this counter's in a frame: then the frame's timestamp is not yet the counter's).
  // A trip's frames are `frames()` at its draw less at its start: 1 for a draw in the first frame after the start.
  let ticks = 0;
  let tickAt = -1;
  const tick = (t) => { ticks += 1; tickAt = t; requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  const frames = () => ticks + (document.timeline.currentTime !== tickAt ? 1 : 0);
  const appear = (selector, start, limit = 10000) => new Promise((resolve) => {
    let done = false;
    const finish = async (ok) => {
      if (done) return;
      done = true; obs.disconnect(); clearTimeout(timer);
      if (!ok) { resolve(null); return; }
      await frame();
      resolve(performance.now() - start);
    };
    const check = () => { if (document.querySelector(selector)) finish(true); };
    const obs = new MutationObserver(check);
    obs.observe(document.body, { childList: true, subtree: true, attributes: true });
    const timer = setTimeout(() => finish(false), limit);
    check();
  });
  const changed = (selector, start, limit = 10000) => new Promise((resolve) => {
    const el = document.querySelector(selector);
    if (!el) { resolve(null); return; }
    let done = false;
    const obs = new MutationObserver(async () => {
      if (done) return;
      done = true; obs.disconnect(); clearTimeout(timer);
      await frame();
      resolve(performance.now() - start);
    });
    obs.observe(el, { childList: true, subtree: true, attributes: true, characterData: true });
    const timer = setTimeout(() => { if (!done) { done = true; obs.disconnect(); resolve(null); } }, limit);
  });
  // The window's own commands between `trips(t0)` and the function it answers (G-21 item 4: where a mount's time goes):
  // each with its start and end from `t0`, its answer's size, and the time one decode of that answer takes.
  const trips = (t0) => {
    const was = window.fetch;
    const out = [];
    const bodies = [];
    window.fetch = (url, options) => {
      const p = was.call(window, url, options);
      const at = String(url?.url ?? url);
      if (!at.includes('ipc')) return p;
      const start = performance.now() - t0;
      let name = at.split('/').pop();
      try { name = JSON.parse(JSON.parse(options.body).json).command ?? name; } catch { /* a host call */ }
      bodies.push(p.then(async (r) => {
        const b = await r.clone().arrayBuffer();
        out.push({ name, start, end: performance.now() - t0, bytes: b.byteLength, raw: b });
      }, () => undefined));
      return p;
    };
    return async () => {
      window.fetch = was;
      await Promise.all(bodies);
      return out.map(({ raw: r, ...x }) => {
        if (x.bytes < 100000 || !x.name.startsWith('colour.')) return x;
        const d0 = performance.now();
        const text = JSON.parse(new TextDecoder().decode(r));
        if (typeof text === 'string') JSON.parse(text);
        return { ...x, decodeMs: performance.now() - d0 };
      });
    };
  };
  return { call, inv, summary, drawnCount, drawn, appear, changed, frame, frames, trips };
})();
true
"""

# One run of each timed trip, in the page. Each answers {ms} or {error}.
PREVIEW = r"""(async (view, colourId, styleId, i) => {
  const m = window.__ttColour;
  const before = m.drawnCount(view);
  const g = (40 + (i * 37) % 200).toString(16).padStart(2, '0');
  const f0 = m.frames();
  const t0 = performance.now();
  const p = m.drawn(view, before, t0);
  const r = await m.inv('colour_preview', { colourId, styleId, value: { rgba: '#' + g + '30C0FF' } });
  if (r.error) return { error: r.error };
  const ms = await p;
  return ms === null ? { error: 'no frame drew the preview' } : { ms, frames: m.frames() - f0 };
})"""

COMMIT = r"""(async (view, colourId, i, row) => {
  const m = window.__ttColour;
  const before = m.drawnCount(view);
  const g = (40 + (i * 53) % 200).toString(16).padStart(2, '0');
  const f0 = m.frames();
  const t0 = performance.now();
  const p = m.drawn(view, before, t0);
  const q = row ? m.changed(row, t0) : Promise.resolve(null);
  const r = await m.inv('run_command', { command: 'colour.swatch.set', params: { colourId, rgba: '#C0' + g + '40FF' } });
  if (r.error || r.value?.status !== 'ok') return { error: r.error || JSON.stringify(r.value).slice(0, 400) };
  const ms = await p;
  const rowMs = await q;
  return ms === null ? { error: 'no frame drew the commit' } : { ms, rowMs, answerMs: r.ms, frames: m.frames() - f0 };
})"""


# A drawing commit beside the colour ones (the host's commit path without colour): `draw.rectangle.add` on the view's
# drawing, to the frame whose summary shows a new revision of it.
DRAW = r"""(async (view, i) => {
  const m = window.__ttColour;
  const revs = () => JSON.stringify((m.summary(view).drawings || []).map((d) => [d.id, String(d.rev)]));
  const before = revs();
  const el = document.querySelector('[data-tt-id="' + view + '.canvas"]');
  const f0 = m.frames();
  const t0 = performance.now();
  const p = new Promise((resolve) => {
    let done = false;
    const check = () => { if (!done && revs() !== before) { done = true; obs.disconnect(); resolve(performance.now() - t0); } };
    const obs = new MutationObserver(check);
    obs.observe(el, { attributes: true, attributeFilter: ['data-tt-value'] });
    setTimeout(() => { if (!done) { done = true; obs.disconnect(); resolve(null); } }, 5000);
  });
  const x = -100 + (i % 20) * 10;
  const r = await m.inv('run_command', { command: 'draw.rectangle.add', params: { from: { x, y: 70 }, to: { x: x + 6, y: 76 } } });
  if (r.error || r.value?.status !== 'ok') return { error: r.error || JSON.stringify(r.value).slice(0, 400) };
  const ms = await p;
  return ms === null ? { error: 'no frame drew the drawing' } : { ms, answerMs: r.ms, frames: m.frames() - f0 };
})"""


def png(w: int, h: int) -> bytes:
    """A w x h RGBA PNG of a two-colour check (standard library only)."""
    rows = b"".join(b"\x00" + b"".join((b"\xE0\x40\x40\xFF" if ((x // 4) + (y // 4)) % 2 else b"\x40\x40\xE0\xFF")
                                       for x in range(w)) for y in range(h))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def pct(xs: list, q: float) -> float | None:
    if not xs:
        return None
    s = sorted(xs)
    return round(s[min(len(s) - 1, max(0, int(-(-len(s) * q // 1)) - 1))], 3)


def stats(xs: list) -> dict:
    return {"n": len(xs), "p50Ms": pct(xs, 0.5), "p95Ms": pct(xs, 0.95), "maxMs": round(max(xs), 3) if xs else None}


async def measure(s, cdp, runs: int, work: Path, panel_only: bool = False) -> dict:
    async def cmd(name: str, params: dict | None = None) -> dict:
        env = await e2e.run_cmd(s, name, params or {})
        if env.get("status") != "ok":
            raise RuntimeError(f"{name}: {env.get('error')}")
        return env.get("result") or {}

    async def batch(steps: list, label: str) -> None:
        for i in range(0, len(steps), 200):
            env = await e2e.call(s, "batch", {"steps": steps[i:i + 200], "label": label})
            if env.get("status") not in ("ok", None):
                raise RuntimeError(f"batch {label}: {json.dumps(env)[:400]}")

    def js(expr: str):
        return cdp.js(expr)

    def page(fn: str, *args):
        r = js("%s(%s)" % (fn, ", ".join(json.dumps(a) for a in args)))
        if not isinstance(r, dict) or "error" in r:
            raise RuntimeError(f"page: {json.dumps(r)[:400]}")
        return r

    async def until(pred, what: str, bound: float = 20.0):
        start = time.monotonic()
        last = None
        while time.monotonic() - start < bound:
            last = js(pred)
            if last:
                return last
            await asyncio.sleep(0.25)
        raise RuntimeError(f"{what}: {json.dumps(last)[:400]}")

    def spread(fs: list) -> dict:
        """How many trips drew in their first, second, ... display frame."""
        return {str(k): fs.count(k) for k in sorted(set(fs))}

    async def commits(colour: str, row: str | None = None) -> dict:
        """`runs` commits of `colour`, each from a quiet engine: the previous commit's reactions (the views' scene pulls,
        the panel's reads) are done before the next is sent, as between a person's commits."""
        ms, answers, frames, rows_ms = [], [], [], []
        for i in range(runs):
            await asyncio.sleep(IDLE_S)
            r = page(COMMIT, view, colour, i, row)
            ms.append(r["ms"])
            answers.append(r["answerMs"])
            frames.append(r["frames"])
            if row is not None:
                if r.get("rowMs") is None:
                    raise RuntimeError("the swatch's row did not change")
                rows_ms.append(r["rowMs"])
        return {**stats(ms), "samples": ms, "answer": stats(answers), "frames": spread(frames),
                **({"row": {**stats(rows_ms), "samples": rows_ms}} if row is not None else {})}

    view = "drawingView"
    out: dict = {}
    # ----- the palette and the sample scene: Bob, a rectangle painted with Paint; Ann, an ellipse ----------------------
    await cmd("project.create", {"name": "Colour measure", "onUnsaved": "discard"})
    made = await cmd("colour.palette.create", {"name": "Measure", "makeCurrent": True, "swatches": [
        {"name": "Paint", "value": {"rgba": "#C08040FF"}}, {"name": "Field", "value": {"rgba": "#4080C0FF"}},
        {"name": "Line", "value": {"rgba": "#202020FF"}}]})
    pal = made["paletteId"]
    style = (made.get("styleIds") or [None])[0]
    paint, field, line = made["colourIds"][:3]
    await cmd("colour.current.set", {"colourId": line})
    bob = (await cmd("element.create", {"type": "drawing", "name": "Bob"}))["elementIds"][0]
    await cmd("element.drawing.create", {"elementId": bob, "name": "1", "exposeFrom": 1, "exposeTo": 48})
    ann = (await cmd("element.create", {"type": "drawing", "name": "Ann"}))["elementIds"][0]
    await cmd("element.drawing.create", {"elementId": ann, "name": "1", "exposeFrom": 1, "exposeTo": 48})
    await cmd("app.context.set", {"elementId": ann, "frame": 1})
    await cmd("draw.ellipse.add", {"from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40}})
    await cmd("app.context.set", {"elementId": bob, "frame": 1})
    rect = await cmd("draw.rectangle.add", {"from": {"x": -80, "y": -60}, "to": {"x": 80, "y": 60}})
    await cmd("colour.paint.apply", {"objectIds": rect.get("zoneIds") or [], "colourId": paint})
    await cmd("window.panel.set", {"panelId": "drawingView", "visible": True, "focus": True})
    await cmd("view.active.set", {"viewId": view})
    js(PAGE)
    await until("window.__ttColour.drawnCount(%s) >= 0" % json.dumps(view), "the Drawing view's summary")
    await asyncio.sleep(1.0)

    async def panel() -> None:
        # ----- G-6: the Colour panel with a 10,000-swatch palette --------------------------------------------------------
        big = await cmd("colour.palette.create", {"name": "Ten thousand", "makeCurrent": True, "swatches": [
            {"name": f"S{i:05d}", "value": {"rgba": "#%02X%02X%02XFF" % (i % 256, (i // 256) % 256, (i * 7) % 256)}}
            for i in range(BIG)]})
        ids = big["colourIds"]
        await cmd("colour.swatchNames.set", {"visible": True})
        await cmd("window.panel.set", {"panelId": "colour", "visible": True, "floating": False})
        await until("!!document.querySelector('[data-tt-id^=\"colour.swatch.\"]')", "the panel's rows")
        async def mount(traced: bool) -> dict:
            js("window.__ttColour.call('run_command', %s)" % json.dumps(
                {"command": "window.panel.set", "params": {"panelId": "colour", "visible": False}}))
            await until("!document.querySelector('[data-tt-id=\"colour\"]')", "the panel hidden")
            await asyncio.sleep(0.5)
            r = js("(async (traced) => { const m = window.__ttColour; const t0 = performance.now();"
                   " const done = traced ? m.trips(t0) : null;"
                   " const p = m.appear('[data-tt-id^=\"colour.swatch.\"]', t0); const r = await m.inv('run_command', "
                   "{command: 'window.panel.set', params: {panelId: 'colour', visible: true, floating: false}});"
                   " if (r.error) return {error: r.error}; const ms = await p; if (ms === null) return {error: 'no rows'};"
                   " await new Promise((s) => setTimeout(s, traced ? 1500 : 0));"
                   " return {ms, trips: done ? await done() : []}; })(%s)" % json.dumps(traced))
            if "error" in r:
                raise RuntimeError(f"panel mount: {r['error'][:400]}")
            return r

        # The same mount with the 3-swatch palette first: docking a panel mounts the whole dock again, whatever it shows.
        await cmd("colour.palette.select", {"paletteId": pal})
        await asyncio.sleep(1.0)
        small = [(await mount(False))["ms"] for _ in range(MOUNTS)]
        out["panelMountSmall"] = {**stats(small), "samples": small, "swatches": 3}
        await cmd("colour.palette.select", {"paletteId": big["paletteId"]})
        await asyncio.sleep(1.0)
        mounts = [(await mount(False))["ms"] for _ in range(MOUNTS)]
        # One more mount with its commands recorded (their answers are copied to size them, so it is not in the timed
        # runs): a read that begins after the rows are up is the read after the event subscription.
        traced = await mount(True)
        # And one under the profiler: the page's own time by function, the idle time apart.
        cdp.call("Profiler.enable", {})
        cdp.call("Profiler.start", {})
        profiled = await mount(False)
        prof = (cdp.call("Profiler.stop", {}).get("result") or {}).get("profile") or {}
        own: dict = {}
        names = {n["id"]: n["callFrame"] for n in prof.get("nodes") or []}
        for node, us in zip(prof.get("samples") or [], prof.get("timeDeltas") or []):
            f = names.get(node) or {}
            key = f"{f.get('functionName') or '(anonymous)'}:{f.get('lineNumber')}:{f.get('columnNumber')}"
            own[key] = own.get(key, 0) + us / 1000
        out["panelMount"] = {**stats(mounts), "samples": mounts, "swatches": BIG,
                             "traced": {"ms": traced["ms"], "allCalls": len(traced["trips"]), "colourCalls": sorted(
                                 (x for x in traced["trips"] if x["name"].startswith("colour.")),
                                 key=lambda x: x["start"])},
                             "profiled": {"ms": profiled["ms"], "selfMs": dict(sorted(
                                 ((k, round(v, 1)) for k, v in own.items()), key=lambda x: -x[1])[:15])}}

        scrolls = []
        for i in range(runs):
            row = (i * 2654435761) % BIG
            r = js("(async (id, row) => { const m = window.__ttColour; const el = document.querySelector("
                   "'[data-tt-id=\"colour.swatches\"]'); const h = el.scrollHeight / %d; const t0 = performance.now();"
                   " const p = m.appear('[data-tt-id=\"colour.swatch.' + id + '\"]', t0); el.scrollTop = row * h;"
                   " const ms = await p; return ms === null ? {error: 'row ' + row + ' not shown'} : {ms}; })(%s, %d)"
                   % (BIG, json.dumps(ids[row]), row))
            if "error" in r:
                raise RuntimeError(f"panel scroll: {r['error'][:400]}")
            scrolls.append(r["ms"])
        out["panelScroll"] = {**stats(scrolls), "samples": scrolls, "swatches": BIG}

        # A swatch in view: the list scrolled to its row; the canvas draws Bob (no zone uses it), so the frame is the panel's.
        target = ids[BIG // 2]
        js("(() => { const el = document.querySelector('[data-tt-id=\"colour.swatches\"]'); el.scrollTop = %d * "
           "el.scrollHeight / %d; return true; })()" % (BIG // 2, BIG))
        await until("!!document.querySelector('[data-tt-id=\"colour.swatch.%s\"]')" % target, "the target row")
        pc = await commits(target, f'[data-tt-id="colour.swatch.{target}"]')
        one = js("(async () => { const m = window.__ttColour; const t0 = performance.now(); const done = m.trips(t0); const r ="
                 " await m.inv('run_command', {command: 'colour.swatch.set', params: {colourId: %s, rgba: '#123456FF'}});"
                 " await new Promise((s) => setTimeout(s, 2000)); return {answer: r.ms, trips: await done()}; })()" % json.dumps(target))
        # The panel's figure is the row's; the canvas frame (no zone uses the swatch) is beside it.
        row = pc.pop("row")
        out["panelCommit"] = {**row, "canvasFrame": {k: pc[k] for k in ("n", "p50Ms", "p95Ms", "maxMs")},
                              "answer": pc["answer"], "swatches": BIG, "oneCommitAnswerMs": one["answer"],
                              "oneCommitColourCalls": sorted(
                                  (x for x in one["trips"] if x["name"].startswith("colour.")),
                                  key=lambda x: x["start"])}

    if panel_only:
        await panel()
        return out
    out["commitSample"] = {**await commits(paint), "scene": "Bob (a painted rectangle) and Ann (an ellipse)"}
    ms, answers, frames = [], [], []
    for i in range(runs):
        await asyncio.sleep(IDLE_S)
        r = page(DRAW, view, i)
        ms.append(r["ms"])
        answers.append(r["answerMs"])
        frames.append(r["frames"])
        await cmd("edit.undo", {})
    out["commitDrawing"] = {**stats(ms), "samples": ms, "answer": stats(answers), "frames": spread(frames),
                            "command": "draw.rectangle.add on Bob's drawing (undone after each, not timed)"}

    # ----- the colour fixture: one drawing whose 2,000 zones are painted with Field ------------------------------------
    fix = (await cmd("element.create", {"type": "drawing", "name": "Fixture"}))["elementIds"][0]
    await cmd("element.drawing.create", {"elementId": fix, "name": "1", "exposeFrom": 1, "exposeTo": 48})
    await cmd("app.context.set", {"elementId": fix, "frame": 1})
    cols, rows = GRID
    steps = [{"id": "draw.rectangle.add", "params": {
        "from": {"x": -250 + 10 * c, "y": -200 + 10 * r}, "to": {"x": -242 + 10 * c, "y": -192 + 10 * r}}}
        for r in range(rows) for c in range(cols)]
    t0 = time.monotonic()
    await batch(steps, "fixture")
    painted = await cmd("colour.paintUnpainted.apply", {"all": True, "colourId": field})
    zones = len(painted.get("painted") or [])
    out["fixture"] = {"rectangles": cols * rows, "zonesPainted": zones, "buildS": round(time.monotonic() - t0, 1)}
    if zones < cols * rows:
        raise RuntimeError(f"the fixture painted {zones} zones")
    await asyncio.sleep(1.5)

    samples, frames = [], []
    for i in range(runs):
        r = page(PREVIEW, view, field, style, i)
        samples.append(r["ms"])
        frames.append(r["frames"])
    js("window.__ttColour.call('colour_preview', %s)" % json.dumps({"colourId": field, "styleId": style, "value": None}))
    out["previewMove"] = {**stats(samples), "samples": samples, "frames": spread(frames), "zones": zones}
    await asyncio.sleep(0.5)

    out["commitFixture"] = {**await commits(field), "zones": zones}

    # ----- Edit Texture: a texture-filled zone of Bob's drawing, a corner handle dragged ------------------------------
    img = work / "check.png"
    img.write_bytes(png(64, 64))
    tex = (await cmd("colour.swatch.create", {"paletteId": pal, "name": "Check", "kind": "texture",
                                              "value": {"image": str(img), "tile": True}}))["colourId"]
    await cmd("app.context.set", {"elementId": bob, "frame": 1})
    zone = await cmd("draw.rectangle.add", {"from": {"x": -40, "y": -30}, "to": {"x": 40, "y": 30}, "layer": "new"})
    done = (await cmd("colour.paint.apply", {"objectIds": (zone.get("zoneIds") or [])[:1], "colourId": tex})).get(
        "painted") or []
    if not done:
        raise RuntimeError("the texture zone was not painted")
    await cmd("tool.active.set", {"toolId": "editTexture"})
    await cmd("draw.selection.set", {"by": "ids", "ids": [done[0]["objectId"]], "mode": "replace"})
    handles = await until("window.__ttColour.summary(%s).fillHandles" % json.dumps(view), "the manipulator's handles")
    gen = js("window.__ttColour.summary(%s).generation" % json.dumps(view))
    hx, hy = handles[0]
    press = js("window.__ttColour.inv('fill_press', %s)" % json.dumps(
        {"generation": gen, "view": view, "x": hx, "y": hy, "modifiers": []}))
    grab = (press.get("value") or {}).get("grabId")
    if not isinstance(grab, int):
        raise RuntimeError(f"the press did not grab a handle: {json.dumps(press)[:400]}")
    moves = js("(async () => { const out = []; for (let i = 0; i < %d; i++) { const r = await window.__ttColour.inv("
               "'fill_preview', {generation: %d, view: %s, grabId: %d, x: %f + 6 + (i %% 40), y: %f + 3 + (i %% 7)});"
               " if (r.error) return {error: r.error}; out.push(r.ms); } return out; })()"
               % (runs, gen, json.dumps(view), grab, hx, hy))
    if isinstance(moves, dict):
        raise RuntimeError(f"fill_preview: {moves['error'][:400]}")
    js("window.__ttColour.inv('scene_gesture', %s)" % json.dumps({"generation": gen, "phase": "abort", "grabId": grab}))
    out["editTexture"] = {**stats(moves), "samples": moves, "handle": [hx, hy]}
    await cmd("tool.active.set", {"toolId": "select"})

    await panel()
    return out


async def session(app: str, out: Path, runs: int, panel_only: bool) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c71b-measure-"))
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
    proc = e2e.launch(app, user, discovery)
    run = e2e.Run(out)
    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
                headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            from mcp import types

            # The session's roots: the work folder, where the texture's image is written (11 §6.2).
            async def roots(_ctx):
                return types.ListRootsResult(roots=[types.Root(uri=work.resolve().as_uri(), name="work")])
            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1], list_roots_callback=roots))
            await s.initialize()
            await e2e.gui_tree(s, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the GUI is up")
            cdp = d39.Cdp(d39.CDP_PORT)
            return await measure(s, cdp, runs, work, panel_only)
    finally:
        with contextlib.suppress(Exception):
            e2e.stop(proc)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--runs", type=int, default=60)
    ap.add_argument("--panel", action="store_true", help="the Colour panel's populations alone")
    ap.add_argument("--bounds", choices=sorted(BOUNDS), default="workstation")
    a = ap.parse_args()
    if sys.platform != "win32":
        print("the window measurements read the webview through its debugging port (Windows)")
        return 0
    # `{cores}` in the folder names the core type, so the two pinned runs of one command keep both receipts.
    out = Path(a.out.replace("{cores}", os.environ.get("TT_CORES", "unpinned")))
    out.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    pops = asyncio.run(session(str(Path(a.app).resolve()), out, a.runs, a.panel))
    bounds = BOUNDS[a.bounds]
    checks = {k: {"p95Ms": pops[k]["p95Ms"], "boundMs": v, "met": pops[k]["p95Ms"] is not None and pops[k]["p95Ms"] <= v}
              for k, v in bounds.items() if k in pops}
    record = {"kind": "toontown.c71b.window-measure", "cores": os.environ.get("TT_CORES", "unpinned"),
              "machine": platform.processor(), "runs": a.runs, "bounds": a.bounds, "checks": checks,
              "seconds": round(time.monotonic() - started, 1), "populations": pops}
    (out / "measurements.json").write_bytes(json.dumps(record, indent=1).encode())
    print(json.dumps({"cores": record["cores"], "checks": checks}, indent=1))
    return 0 if all(c["met"] for c in checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
