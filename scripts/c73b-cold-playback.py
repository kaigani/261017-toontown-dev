"""M7 C7.3b (ruling G-64 item 3): which frames of a first, cold playback come late, and why.

Usage: python scripts/c73b-cold-playback.py <toontown binary> <out dir> [--backend webgl2|webgpu]

The live review's scene (step 11): one natural-phenomena effect of three blocks of 32 frames, Snow, Rain and a third,
over a 96-frame scene, in the default window. Each case starts the application anew, so nothing is simulated and no
picture is made before the first playback; the second playback of the same case is the warm one.

- `fog`: the third block is Fog, whose sprites are the largest pictures a block has.
- `rain`: the third block is Rain with another seed: the same artwork as the second block, so its pictures are there.

For each run the page records when it is told of each played frame (the engine's playback notice), when the Camera view's
summary says the frame is shown whole (`particles.settled`), each request for places (`canvas_particles`) and for
pictures (`canvas_sprites`) with its time and bytes, and every task of the page's main thread over 50 ms. A frame is
late as `c73b-window-measure.py` counts it. The receipt is `cold-playback.json` (kind `toontown.c73b.cold-playback`).
Exit 0 always: this is a finding's evidence, not a gate.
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


measure = _load("c73bmeasure", "c73b-window-measure.py")
base = measure.base
e2e, e6, stats = base.e2e, base.e6, base.stats
VIEW, PORT = base.VIEW, base.PORT
FPS = 24
FIRST, LAST = 1, 96

WATCH = r"""(() => {
  const w = (window.__ttCold = { asks: [], shown: [], told: [], long: [] });
  const real = window.fetch;
  window.fetch = function (url, ...rest) {
    const u = String(url?.url ?? url);
    const kind = u.includes('canvas_particles') ? 'places' : u.includes('canvas_sprites') ? 'sprites' : null;
    const t0 = performance.now();
    const out = real.call(this, url, ...rest);
    if (!kind) return out;
    return out.then((r) => {
      for (const k of ['arrayBuffer', 'json', 'text']) {
        const was = r[k].bind(r);
        r[k] = async () => {
          const v = await was();
          let head = null;
          if (kind === 'sprites' && v?.byteLength >= 48) {
            const d = new DataView(v);
            head = { step: d.getInt32(32, true), soft: (d.getUint32(36, true) & 1) === 1, width: d.getUint32(40, true), height: d.getUint32(44, true) };
          }
          w.asks.push([kind, t0, performance.now() - t0, v?.byteLength ?? 0, head]);
          return v;
        };
      }
      return r;
    }, (e) => { w.asks.push([kind, t0, performance.now() - t0, -1, null]); throw e; });
  };
  const el = document.querySelector('[data-tt-id="cameraView.canvas"]');
  let last = '';
  new MutationObserver(() => {
    const p = JSON.parse(el.getAttribute('data-tt-value') || '{}').particles;
    const key = JSON.stringify(p ?? null);
    if (key !== last) { last = key; w.shown.push([performance.now(), p?.frame ?? null, p?.settled ?? null]); }
  }).observe(el, { attributes: true, attributeFilter: ['data-tt-value'] });
  try {
    new PerformanceObserver((l) => { for (const e of l.getEntries()) w.long.push([e.startTime, e.duration]); })
      .observe({ type: 'longtask', buffered: false });
  } catch { w.long.push([-1, -1]); }
  return true;
})()"""

TOLD = measure.TOLD.replace("window.__ttPlaces", "window.__ttCold")


def analyse(got: dict) -> dict:
    """The late frames, and what the page and the engine did around them."""
    period = 1000.0 / FPS
    lateness = measure.late(got["told"], got["shown"], FIRST, LAST)
    told = {f: t for t, f, _p in got["told"] if f is not None}
    whole: dict = {}
    for t, f, settled in got["shown"]:
        if settled and f is not None:
            whole.setdefault(f, t)
    zero = min(t - (f - FIRST) * period for f, t in told.items())
    frames = []
    for f in range(FIRST, LAST + 1):
        due = zero + (f - FIRST) * period
        frames.append({"frame": f, "toldAfterDue": None if f not in told else round(told[f] - due, 1),
                       "wholeAfterDue": None if f not in whole else round(whole[f] - due, 1)})
    late = [x for x in frames if x["wholeAfterDue"] is None or x["wholeAfterDue"] > period]
    gaps = []
    ordered = sorted((t, f) for f, t in told.items())
    for (t0, f0), (t1, f1) in zip(ordered, ordered[1:]):
        if t1 - t0 > 2 * period:
            gaps.append({"after": f0, "next": f1, "ms": round(t1 - t0, 1)})
    to_frame = lambda t: round((t - zero) / period + FIRST, 1)  # noqa: E731
    asks = [{"kind": k, "atFrame": to_frame(t), "ms": round(d, 1), "bytes": b, **({"sheet": h} if h else {})}
            for k, t, d, b, h in got["asks"]]
    long = [{"atFrame": to_frame(t), "ms": round(d, 1)} for t, d in got["long"] if t >= 0]
    return {"lateness": lateness, "late": late, "toldGaps": gaps, "sprites": [a for a in asks if a["kind"] == "sprites"],
            "placesSlow": [a for a in asks if a["kind"] == "places" and a["ms"] > period],
            "places": stats([a["ms"] for a in asks if a["kind"] == "places"]), "longTasks": long}


async def session(endpoint: str, token: str, third: str) -> dict:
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
                page = base.d39.Cdp(PORT)
                break
            except RuntimeError:
                if attempt == 29:
                    raise
                await asyncio.sleep(1.0)
        await cmd("project.create", {"name": "Cold playback", "onUnsaved": "discard"})
        blocks = [{"type": t, "seed": seed, "static": {"duration": 32}}
                  for t, seed in (("snow", 11), ("rain", 12), (third, 13))]
        fx = (await cmd("fx.create", {"type": "natureParticles", "name": "Nature", "startFrame": 1, "blocks": blocks}))["effectIds"][0]
        await cmd("window.panel.set", {"panelId": VIEW, "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": VIEW})
        await cmd("app.context.set", {"elementId": fx, "frame": FIRST})
        await asyncio.sleep(2.0)

        def summary() -> dict:
            return json.loads(page.js("document.querySelector('[data-tt-id=\"%s.canvas\"]').getAttribute('data-tt-value') || '{}'" % VIEW))

        end = time.monotonic() + 30
        while not ((summary().get("particles") or {}).get("settled")) and time.monotonic() < end:
            await asyncio.sleep(0.05)
        page.js(WATCH)
        page.js(TOLD)
        take = lambda: json.loads(page.js("JSON.stringify(window.__ttCold)"))  # noqa: E731
        clear = lambda: page.js("(() => { const w = window.__ttCold; w.asks.length = w.shown.length = w.told.length = w.long.length = 0; return true; })()")  # noqa: E731
        out: dict = {"third": third, "backend": summary().get("backend"), "view": page.js(
            "(() => { const r = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect(); return [Math.round(r.width * devicePixelRatio), Math.round(r.height * devicePixelRatio)]; })()" % VIEW)}
        await cmd("playback.range.set", {"start": FIRST, "end": LAST})
        await cmd("playback.loop.set", {"enabled": False})
        for name in ("cold", "warm"):
            await cmd("playback.stop", {})
            await cmd("app.context.set", {"frame": FIRST})
            await asyncio.sleep(1.5)
            clear()
            await cmd("playback.start", {})
            await asyncio.sleep((LAST - FIRST + 1) / FPS + 1.5)
            await cmd("playback.stop", {})
            out[name] = analyse(take())
        return out


def run(app: str, backend: str, third: str) -> dict:
    user = Path(tempfile.mkdtemp(prefix="tt-c73b-cold-"))
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 4096,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": False}}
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
            return asyncio.run(session(d["endpoint"], d["token"], third))
        finally:
            e2e.stop(proc)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--backend", default="webgl2", choices=["webgl2", "webgpu"])
    ap.add_argument("--cases", default="fog,rain")
    a = ap.parse_args()
    out = Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    e6.dpi_aware()
    got = {"kind": "toontown.c73b.cold-playback", "cores": os.environ.get("TT_CORES", "unpinned"),
           "cases": {third: run(a.app, a.backend, third) for third in a.cases.split(",")}}
    (out / "cold-playback.json").write_text(json.dumps(got, indent=1) + "\n", encoding="utf-8")
    for third, c in got["cases"].items():
        for name in ("cold", "warm"):
            r = c[name]
            print(third, name, json.dumps({k: r["lateness"][k] for k in ("inTime", "latestFrames", "notCompleteAlone", "which")}),
                  "gaps", r["toldGaps"], "long", [x for x in r["longTasks"] if x["ms"] > 100][:8],
                  "sprites", r["sprites"][:6])
    return 0


if __name__ == "__main__":
    sys.exit(main())
