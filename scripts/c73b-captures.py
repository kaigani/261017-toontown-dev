"""M7 C7.3b (ruling G-42): pictures of the particle effects in the window, for a person to look at.

Usage: python scripts/c73b-captures.py <toontown binary, absolute> <out dir>

Windows only: a particle effect's page for every type, with a refused value, outside its blocks, and in a float 330 and
160 wide; its blocks on the Timeline with both menus; the Camera view with each type; the Effect preview panel with
nothing kept, with a kept frame and while it renders. Judges nothing: `c71b-layout-check.py` does.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("captures72", ROOT / "scripts" / "c72b-captures.py")
fx72 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fx72)
base, press, enter = fx72.base, fx72.press, fx72.enter
d39, e2e, shot, wait = base.d39, base.e2e, base.shot, base.wait

TYPES = {"natureParticles": ("rain", "snow", "hail", "fog", "cloud", "eruption"),
         "actionParticles": ("shatter", "magic", "explosion", "splash", "fire", "celestial")}
PAGE = "properties.effect"


async def session(d: dict, out: Path) -> None:
    async with contextlib.AsyncExitStack() as stack:
        client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
            headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))

        async def roots(_ctx):
            return base.ListRootsResult(roots=[base.Root(uri=out.as_uri())])

        s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1], list_roots_callback=roots))
        await s.initialize()

        async def cmd(name: str, params: dict | None = None) -> dict:
            env = await e2e.run_cmd(s, name, params or {})
            if env.get("status") != "ok":
                raise RuntimeError(f"{name}: {str(env)[:500]}")
            return env.get("result") or {}

        page = base.Page()
        await cmd("project.create", {"name": "Captures", "onUnsaved": "fail"})
        made = {}
        for kind, types in TYPES.items():
            made[kind] = (await cmd("fx.create", {"type": kind, "startFrame": 1, "duration": 24 * len(types)}))["effectIds"][0]
            for i, type_ in enumerate(types):
                at = {"effectId": made[kind], "frame": 24 * i + 1}
                if i:
                    await cmd("fx.block.add", {**at, "type": type_})
                else:
                    first = (await cmd("fx.block.get", at))["id"]
                    await cmd("fx.block.type.set", {"blockId": first, "type": type_})
        await cmd("fx.keyframe.add", {"effectId": made["natureParticles"], "frame": 30})
        await cmd("fx.keyframe.add", {"effectId": made["natureParticles"], "frame": 40})
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
        await cmd("view.active.set", {"viewId": "cameraView"})
        await wait(page, "properties.page.element")
        press(page.cdp, "properties.page.element")

        for kind, types in TYPES.items():
            other = next(k for k in TYPES if k != kind)
            await cmd("element.visibility.set", {"elementIds": [made[other]], "scope": "scene", "visible": False})
            await cmd("element.visibility.set", {"elementIds": [made[kind]], "scope": "scene", "visible": True})
            for i, type_ in enumerate(types):
                await cmd("app.context.set", {"elementId": made[kind], "frame": 24 * i + 16})
                await asyncio.sleep(1.6)
                shot(page.cdp, out / f"page-{type_}.png")
        snow = {"elementId": made["natureParticles"], "frame": 40}
        await cmd("app.context.set", snow)
        await asyncio.sleep(1.0)
        enter(page.cdp, f"{PAGE}.areaWidth", "99999")
        await asyncio.sleep(0.5)
        shot(page.cdp, out / "page-refused.png")
        await cmd("app.context.set", {**snow, "frame": 200})
        await asyncio.sleep(1.2)
        shot(page.cdp, out / "page-outside.png")

        # The blocks on the Timeline, and the menus over them.
        await cmd("app.context.set", snow)
        await cmd("window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})
        await asyncio.sleep(1.0)
        shot(page.cdp, out / "timeline-blocks.png")
        page.cdp.js("(() => { const r = document.querySelector('[data-tt-id=\"timeline.row.%s\"]'), b = r.getBoundingClientRect();"
                    " r.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: b.x + 30, clientY: b.y + 8 }));"
                    " return true })()" % made["natureParticles"])
        await wait(page, "timeline.rowMenu")
        await asyncio.sleep(0.6)
        shot(page.cdp, out / "timeline-row-menu.png")
        page.cdp.js("(() => { document.activeElement.dispatchEvent(new KeyboardEvent('keydown', "
                    "{ key: 'Escape', bubbles: true, cancelable: true })); return true })()")

        # The Effect preview panel.
        await cmd("fx.preview.open")
        await asyncio.sleep(1.0)
        shot(page.cdp, out / "preview-nothing.png")
        await cmd("fx.preview.options.set", {"size": "half"})
        await cmd("fx.preview.render", {})
        await asyncio.sleep(3.0)
        shot(page.cdp, out / "preview-kept.png")
        await cmd("fx.preview.render", {"startFrame": 1, "endFrame": 5000, "size": "full"})
        await asyncio.sleep(1.5)
        shot(page.cdp, out / "preview-rendering.png")
        await cmd("fx.preview.stop", {})
        await cmd("window.panel.set", {"panelId": "effectPreview", "visible": False})

        for width in (330, 160):
            await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": True,
                                           "geometry": {"x": 120, "y": 120, "width": width, "height": 900}})
            await asyncio.sleep(2.0)
            float_page = base.float_window("properties")
            press(float_page, "properties.page.element")
            await asyncio.sleep(1.2)
            shot(float_page, out / f"float-{width}-snow.png")


base.session = session

if __name__ == "__main__":
    base.__doc__ = __doc__
    sys.exit(base.main())
