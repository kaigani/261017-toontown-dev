"""M7 C7.2b (ruling G-42): pictures of the effects' pages, palette, rows and dialogs, for a person to look at.

Usage: python scripts/c72b-captures.py <toontown binary, absolute> <out dir>

Windows only: the Effect tools palette; the page of each effect type, animated where it can be, with a refused value; the
page in a float 260 and 160 wide; the effects' rows in the Timeline; the preset dialogs; the renderer's options.
Judges nothing: `c71b-layout-check.py` does.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("captures", ROOT / "scripts" / "c71b-captures.py")
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)
d39, e2e, shot, wait = base.d39, base.e2e, base.shot, base.wait

TYPES = {"colourTransform": "multRed", "clipping": None, "dropShadow": "opacity", "blur": "radius", "shake": "amplitude"}

PRESETS = "properties.effect.presets"


def press(cdp, ident: str) -> None:
    cdp.js("(() => { const e = document.querySelector('[data-tt-id=%s]'); e.scrollIntoView({ block: 'nearest' }); "
           "e.click(); return true })()" % json.dumps(ident))


def enter(cdp, ident: str, text: str) -> None:
    cdp.js("""(() => { const f = document.querySelector('[data-tt-id=%s]'); f.focus();
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(f, %s);
        f.dispatchEvent(new Event('input', { bubbles: true }));
        f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return true })()"""
           % (json.dumps(ident), json.dumps(text)))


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
                raise RuntimeError(f"{name}: {json.dumps(env)[:500]}")
            return env.get("result") or {}

        page = base.Page()
        await cmd("project.create", {"name": "Captures", "onUnsaved": "fail"})
        made = {}
        for kind, field in TYPES.items():
            made[kind] = (await cmd("fx.create", {"type": kind, "startFrame": 1, "duration": 24}))["effectIds"][0]
            if field and kind != "dropShadow":
                await cmd("fx.keyframe.add", {"effectId": made[kind], "frame": 1})
                await cmd("fx.keyframe.add", {"effectId": made[kind], "frame": 12})
        await cmd("fx.preset.create", {"name": "Soft glow", "effectId": made["blur"]})
        await cmd("window.toolbar.set", {"toolbarId": "effectTools", "visible": True, "floating": False})
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
        await wait(page, "properties.page.element")
        press(page.cdp, "properties.page.element")

        for kind, field in TYPES.items():
            await cmd("app.context.set", {"elementId": made[kind], "frame": 1})
            await asyncio.sleep(1.2)
            shot(page.cdp, out / f"page-{kind}.png")
            if field:
                enter(page.cdp, f"properties.effect.{field}", "99999")
                await asyncio.sleep(0.5)
                shot(page.cdp, out / f"page-{kind}-refused.png")

        # The Timeline's two lists (ruling G-47 item 5).
        for opener, menu in (("timeline.add", "timeline.addMenu"), ("timeline.addEffect", "timeline.addEffectMenu")):
            press(page.cdp, opener)
            await wait(page, menu)
            await asyncio.sleep(0.4)
            shot(page.cdp, out / f"{menu}.png")
            page.cdp.js("(() => { document.activeElement.dispatchEvent(new KeyboardEvent('keydown', "
                        "{ key: 'Escape', bubbles: true, cancelable: true })); return true })()")
            await asyncio.sleep(0.4)

        await cmd("app.context.set", {"elementId": made["blur"], "frame": 1})
        await asyncio.sleep(0.8)
        press(page.cdp, PRESETS + ".save")
        await wait(page, "fx.savePreset")
        shot(page.cdp, out / "dialog-save-preset.png")
        press(page.cdp, "fx.savePreset.cancel")
        await asyncio.sleep(0.5)

        for width in (260, 160):
            await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": True,
                                           "geometry": {"x": 120, "y": 120, "width": width, "height": 640}})
            await asyncio.sleep(2.0)
            float_page = base.float_window("properties")
            press(float_page, "properties.page.element")
            for kind in ("colourTransform", "dropShadow", "blur"):
                await cmd("app.context.set", {"elementId": made[kind], "frame": 1})
                await asyncio.sleep(1.0)
                shot(float_page, out / f"float-{width}-{kind}.png")
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False})
        await asyncio.sleep(1.0)

        d39.choose_menu(["File", "Preferences"])
        await wait(page, "preferences.category.display")
        press(page.cdp, "preferences.category.display")
        await wait(page, "preferences.renderer")
        page.cdp.js("(() => { document.querySelector('[data-tt-id=\"preferences.renderer\"]')"
                    ".scrollIntoView({ block: 'center' }); return true })()")
        await asyncio.sleep(0.4)
        shot(page.cdp, out / "preferences-renderer.png")
        press(page.cdp, "preferences.cancel")


base.session = session

if __name__ == "__main__":
    base.__doc__ = __doc__
    sys.exit(base.main())
