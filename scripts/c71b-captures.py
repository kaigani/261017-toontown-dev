"""M7 C7.1b (ruling G-28 item 4): pictures of the colour windows and dialogs, for a person to look at.

Usage: python scripts/c71b-captures.py <toontown binary, absolute> <out dir>

Windows only, real clicks: the colour editor on a solid, a linear and a radial gradient and a texture, the colour
chooser in Element Colours, Preferences and the Properties page (in a float 260 and 160 wide too), both tint dialogs, and both forms of the editor with
a refused name. Judges nothing: `c71b-layout-check.py` does.
"""

from __future__ import annotations

import asyncio
import base64
import contextlib
import importlib.util
import json
import os
import struct
import subprocess
import sys
import tempfile
import threading
import urllib.request
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("d39", ROOT / "scripts" / "c43-d39-bindings.py")
d39 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d39)
e2e = d39.e2e

from mcp.types import ListRootsResult, Root  # noqa: E402


class Page:
    """The main window, clicked as the D-39 table clicks."""

    def __init__(self) -> None:
        self.cdp = d39.Cdp(d39.CDP_PORT)

    def click(self, ident: str) -> str:
        return d39.Table.click(self, ident)

    def rect(self, ident: str):
        return d39.Table.rect(self, ident)


def shot(cdp, path: Path) -> None:
    path.write_bytes(base64.b64decode(cdp.call("Page.captureScreenshot", {"format": "png"})["result"]["data"]))
    print(path.name, flush=True)


def cloth(path: Path) -> None:
    """A 32 by 20 checked picture."""
    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
    px = b"".join(b"\x00" + b"".join(bytes([200, 60, 40, 255] if (x // 4 + y // 4) % 2 else [240, 220, 150, 255])
                                     for x in range(32)) for y in range(20))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 32, 20, 8, 6, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(px)) + chunk(b"IEND", b""))


def float_window(panel: str):
    """The page of a floating panel (`?panel=<id>`): `Cdp` itself finds the main window or a `?surface=` one."""
    at = next(p for p in json.load(urllib.request.urlopen(f"http://127.0.0.1:{d39.CDP_PORT}/json", timeout=5))
              if p.get("type") == "page" and f"panel={panel}" in (p.get("url") or ""))
    page = d39.Cdp.__new__(d39.Cdp)
    page.lock, page.answers, page.waiting, page.n, page.calls, page.bodies = threading.Lock(), {}, {}, 0, [], set()
    page.ws = d39.WebSocket(at["webSocketDebuggerUrl"])
    page.reader = threading.Thread(target=page._read, daemon=True)
    page.reader.start()
    return page


async def wait(page, ident: str) -> None:
    for _ in range(60):
        if page.cdp.js("!!document.querySelector('[data-tt-id=%s]')" % json.dumps(ident)):
            await asyncio.sleep(0.8)
            return
        await asyncio.sleep(0.1)
    raise RuntimeError(f"{ident} is not shown")


# The layout before ruling G-37 item 3: everything in the window scrolls, the buttons too.
BEFORE = (".colour-editor-window .float-body { overflow: auto !important } .colour-editor { height: auto !important } "
          ".colour-editor-body { flex: none !important; overflow: visible !important }")


async def refused(editor, form: str, path: Path) -> None:
    """An empty name refused: the picture, and where the buttons are, in this layout and in the one before G-37 item 3."""
    editor.js("""(() => { const f = document.querySelector('[data-tt-id="%s.name"]');
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(f, '');
        f.dispatchEvent(new Event('input', { bubbles: true })); return true })()""" % form)
    await asyncio.sleep(0.3)
    editor.js("(() => { document.querySelector('[data-tt-id=\"%s.ok\"]').click(); return true })()" % form)
    await asyncio.sleep(0.8)
    shot(editor, path)
    below = """(() => innerHeight - document.querySelector('[data-tt-id="%s.ok"]').getBoundingClientRect().bottom)()""" % form
    now = editor.js(below)
    editor.js("(() => { const s = document.createElement('style'); s.id = 'before'; s.textContent = %s; "
              "document.head.append(s); return true })()" % json.dumps(BEFORE))
    before = editor.js(below)
    editor.js("(() => { document.getElementById('before').remove(); return true })()")
    print(f"{form}: OK ends {now:.0f} px above the window's lower edge; in the layout before, {before:.0f}", flush=True)


async def session(d: dict, out: Path) -> None:
    async with contextlib.AsyncExitStack() as stack:
        client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
            headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))

        async def roots(_ctx):
            return ListRootsResult(roots=[Root(uri=out.as_uri())])

        s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1], list_roots_callback=roots))
        await s.initialize()

        async def cmd(name: str, params: dict | None = None) -> dict:
            env = await e2e.run_cmd(s, name, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{name}: {json.dumps(env)[:500]}")
            return env.get("result") or {}

        page = Page()
        await cmd("project.create", {"name": "Captures", "onUnsaved": "fail"})
        pal = (await cmd("colour.palette.list"))["palettes"][0]["id"]
        cloth(out / "cloth.png")
        made = {}
        stops = [{"position": 0, "rgba": "#C02020FF"}, {"position": 0.5, "rgba": "#F0E040FF"}, {"position": 1, "rgba": "#2040C080"}]
        for name, kind, value in (("Ink", "solid", {"rgba": "#000000FF"}), ("Coat", "solid", {"rgba": "#3A7BD5A0"}),
                                  ("Sky", "linearGradient", {"stops": stops}),
                                  ("Glow", "radialGradient", {"stops": stops}),
                                  ("Cloth", "texture", {"image": str(out / "cloth.png")})):
            made[name] = (await cmd("colour.swatch.create", {"paletteId": pal, "name": name, "kind": kind, "value": value}))["colourId"]
        sk = (await cmd("anim.skeleton.create"))["skeletonId"]
        await cmd("window.panel.set", {"panelId": "colour", "visible": True, "focus": True})

        for name, colour in made.items():
            await cmd("colour.editor.open", {"colourId": colour})
            await asyncio.sleep(1.5)
            editor = d39.Cdp(d39.CDP_PORT, surface="colourEditor")
            await asyncio.sleep(0.5)
            shot(editor, out / f"editor-{name.lower()}.png")
            if name in ("Coat", "Cloth"):
                await refused(editor, "colourEditor" if name == "Coat" else "textureProperties",
                              out / f"editor-{name.lower()}-name-refused.png")
        await cmd("colour.editor.close", {"commit": False})

        for item, ident in (("tintOffset", "colour.tintOffset"), ("tintBlend", "colour.tintBlend")):
            page.click("colour.menuButton")
            await wait(page, f"colour.contextMenu.{item}")
            page.click(f"colour.contextMenu.{item}")
            await wait(page, ident)
            shot(page.cdp, out / f"{item}.png")
            page.click(f"{ident}.cancel")
            await asyncio.sleep(0.5)

        await cmd("xsheet.currentCell.set", {"elementId": sk, "frame": 1})
        d39.choose_menu(["Element", "Element Colours"])
        await wait(page, "timelineColours")
        page.click("timelineColours.marker.chooser")
        await wait(page, "colourChooser")
        shot(page.cdp, out / "chooser-element-colours.png")
        page.click("colourChooser.cancel")
        await asyncio.sleep(0.4)
        page.click("timelineColours.cancel")

        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "focus": True})
        await wait(page, "properties.page.element")
        page.click("properties.page.element")
        await wait(page, "properties.skeleton.boneColour")
        page.click("properties.skeleton.boneColour")
        await wait(page, "colourChooser")
        shot(page.cdp, out / "chooser-properties.png")
        page.click("colourChooser.cancel")
        await asyncio.sleep(0.4)

        for width in (260, 160):
            await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": True,
                                           "geometry": {"x": 120, "y": 120, "width": width, "height": 480}})
            await asyncio.sleep(2.0)
            float_page = float_window("properties")
            for ident in ("properties.page.element", "properties.skeleton.boneColour"):
                float_page.js("(() => { const e = document.querySelector('[data-tt-id=%s]'); "
                              "e.scrollIntoView({ block: 'nearest' }); e.click(); return true })()" % json.dumps(ident))
                await asyncio.sleep(0.8)
            shot(float_page, out / f"chooser-float-{width}.png")
            float_page.js("""(() => { document.querySelector('[data-tt-id="colourChooser.cancel"]').click(); return 1 })()""")
            await asyncio.sleep(0.4)
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False})
        await asyncio.sleep(1.0)

        d39.choose_menu(["File", "Preferences"])
        await wait(page, "preferences.category.drawingAids")
        page.click("preferences.category.drawingAids")
        chip = "pref.drawing.onionSkin.previousColour.chooser"
        await wait(page, chip)
        page.click(chip)
        await wait(page, "colourChooser")
        shot(page.cdp, out / "chooser-preferences.png")
        page.click("colourChooser.cancel")
        await asyncio.sleep(0.4)
        page.click("preferences.cancel")


def main() -> int:
    if len(sys.argv) != 3 or sys.platform != "win32":
        print(__doc__)
        return 2
    app, out = sys.argv[1], Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="tt-c71b-captures-"))
    (work / "user" / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 2048,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True,
                                      "highlightAgentChanges": True}}
    (work / "user" / "Settings" / "preferences.json").write_text(json.dumps(
        {"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={d39.CDP_PORT}"
    os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(work / "webview2")
    discovery = work / "discovery.json"
    with open(work / "app.log", "ab") as log:
        proc = subprocess.Popen([app, "--user-dir", str(work / "user"), "--mcp-http", "127.0.0.1:0", "--mcp-discovery",
                                 str(discovery)], stdout=log, stderr=subprocess.STDOUT)
        e2e.APP_PID["pid"] = proc.pid
        try:
            asyncio.run(session(e2e.wait_discovery(discovery, proc), out))
        finally:
            e2e.stop(proc)
    return 0


if __name__ == "__main__":
    sys.exit(main())
