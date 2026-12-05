"""M6 C6.1c, rulings F-78 item 4 and F-79: what a lost WebGL2 context does in the running application.

Usage: python scripts/c61c-context-loss.py <toontown binary> <out dir>

Launches the product with the WebGL2 back end (`--canvas-backend webgl2`) and the webview's debugging port, opens the
sample project (a new project with one drawing element and a stroke), and through the port loses the Drawing view's
context with `WEBGL_lose_context`. It records the canvas summary's `lastError` (the loss is told by its event, not by
the error read) and captures of the view before and after the loss, then draws a stroke through the agent and captures
again: as built nothing is restored (F-79: M11 C11.1), so the view shows what the browser leaves on a lost canvas.
Output: `context-loss.json` and the captures (`before.png`, `after.png`, `after-edit.png`).
"""

from __future__ import annotations

import asyncio
import base64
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
spec = importlib.util.spec_from_file_location("d39", ROOT / "scripts" / "c43-d39-bindings.py")
d39 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d39)
e2e = d39.e2e

VIEW = "drawingView"


def summary(cdp) -> dict:
    v = cdp.js("document.querySelector('[data-tt-id=\"%s.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'" % VIEW)
    try:
        return json.loads(v or "{}")
    except ValueError:
        return {}


def capture(cdp, path: Path) -> str:
    r = cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
               " return {x: b.x, y: b.y, width: b.width, height: b.height}; })()" % VIEW)
    raw = cdp.call("Page.captureScreenshot", {"format": "png", "clip": {**r, "scale": 1}})["result"]["data"]
    data = base64.b64decode(raw)
    path.write_bytes(data)
    import hashlib
    return hashlib.sha256(data).hexdigest()


async def run(app: str, out: Path) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c61c-loss-"))
    user = work / "user"
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000,
                                      "maxInlineImagePx": 2048, "maxInlineBytes": 52428800, "askInApp": True,
                                      "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = work / "discovery.json"
    os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={d39.CDP_PORT}"
    os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(work / "webview2")
    log = open(work / "app.log", "ab")
    proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery),
                             "--canvas-backend", "webgl2"], stdout=log, stderr=subprocess.STDOUT)
    e2e.APP_PID["pid"] = proc.pid
    record: dict = {}
    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
                headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
            await s.initialize()
            rc = e2e.run_cmd
            await rc(s, "project.create", {"name": "Loss", "onUnsaved": "fail"})
            el = ((await rc(s, "element.create", {"type": "drawing", "name": "A"})).get("result") or {})["elementIds"][0]
            await rc(s, "element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            await rc(s, "app.context.set", {"elementId": el, "frame": 1})
            await rc(s, "draw.rectangle.add", {"from": {"x": -80, "y": -50}, "to": {"x": 80, "y": 50}, "layer": "new"})
            await rc(s, "window.panel.set", {"panelId": VIEW, "visible": True})
            await rc(s, "view.active.set", {"viewId": VIEW})
            await asyncio.sleep(3)
            cdp = d39.Cdp(d39.CDP_PORT)
            first = summary(cdp)
            record["backend"] = first.get("backend")
            record["lastErrorBefore"] = first.get("lastError")
            record["before"] = capture(cdp, out / "before.png")
            # The loss: the extension on the canvas's own context (the same object the back end holds).
            record["lost"] = cdp.js(
                # The view's drawing surface inside its `<view>.canvas` element (the element the summary is on).
                "(() => { const c = document.querySelector('[data-tt-id=\"%s.canvas\"] canvas.view-canvas-surface');"
                " const gl = c && c.getContext('webgl2'); const x = gl && gl.getExtension('WEBGL_lose_context');"
                " if (!x) return 'no extension'; x.loseContext(); return gl.isContextLost(); })()" % VIEW)
            start = time.monotonic()
            seen = None
            while time.monotonic() - start < 5:
                seen = summary(cdp).get("lastError")
                if seen:
                    break
                await asyncio.sleep(0.05)
            record["lastErrorAfterMs"] = round((time.monotonic() - start) * 1000)
            record["lastErrorAfter"] = seen
            await asyncio.sleep(1)
            # What the summary reports once the event and the error read have both run.
            record["lastErrorFinal"] = summary(cdp).get("lastError")
            record["after"] = capture(cdp, out / "after.png")
            await rc(s, "draw.rectangle.add", {"from": {"x": -20, "y": -20}, "to": {"x": 20, "y": 20}, "layer": "new"})
            await asyncio.sleep(2)
            record["afterEdit"] = capture(cdp, out / "after-edit.png")
            record["statusLine"] = cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? ''")
            record["messages"] = cdp.js("[...document.querySelectorAll('[role=\"alert\"],[role=\"status\"]')]"
                                        ".map(e => e.textContent).filter(Boolean).slice(0, 5)")
    finally:
        e2e.stop(proc)
    return record


def main() -> int:
    d39.e6.dpi_aware()
    app, out = sys.argv[1], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    rec = asyncio.run(run(app, out))
    (out / "context-loss.json").write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(rec, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
