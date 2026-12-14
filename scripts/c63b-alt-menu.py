"""M6 C6.3b, ruling F-138 item 3 (C63B-R2L-02; design note 13 §2): Alt alone wakes the native menu bar after an Alt
drag, the first time and every time after. OS form only (Windows): only real keys reach the native menu.

Usage: python scripts/c63b-alt-menu.py <toontown binary> <out dir>

The live session's step 10 sequence, with real input throughout (keys through `keybd_event` with their scan codes, the
mouse through `SetCursorPos` and `SendInput`):

1. Alt alone: the menu bar wakes (`GetGUIThreadInfo`'s `GUI_INMENUMODE`); Escape leaves it.
2. The Bone creator's plain drag makes the skeleton and its first bone (a drawing selected, none active).
3. An Alt drag with the Bone creator makes a freestanding bone (the new-chain modifier, SI-246); the menu bar stays
   asleep (Windows cancels the Alt-alone activation when a mouse button goes down or up while Alt is held).
4. Alt alone, three times, directly after: the menu bar wakes each time, the first among them (the finding: it did
   not), Escape after. A key between (Shift+R) would hide the finding: any key resets the stale state.
5. A second Alt drag, then Shift+R reaches the view: the tool becomes Rotate (the menu bar did not take the key; the
   D-39 Alt row's check).

The page's key events are logged by a listener the script adds through the debugging port. Every Alt key-up reaches
the page with `defaultPrevented` false: the canvas consumes no Alt release (a consumed release left the window's
default handling holding a half-done Alt-alone state, which the next Alt press cleared instead of starting).

Output: `alt-menu.json` (kind `toontown.c63b.alt-menu`).
"""

from __future__ import annotations

import argparse
import asyncio
import contextlib
import ctypes
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("d39", ROOT / "scripts" / "c43-d39-bindings.py")
d39 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d39)
e2e = d39.e2e

VIEW = "cameraView"
VK_MENU, VK_ESCAPE, VK_SHIFT, VK_R = 0x12, 0x1B, 0x10, 0x52
GUI_INMENUMODE = 0x4

KEY_LOG = r"""(() => {
  if (window.__altMenuLog) return true;
  window.__altMenuLog = [];
  for (const t of ['keydown', 'keyup']) {
    window.addEventListener(t, (e) => {
      window.__altMenuLog.push({type: t, key: e.key, repeat: e.repeat, prevented: e.defaultPrevented});
    }, false);
  }
  return true;
})()"""


class GUITHREADINFO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD), ("hwndActive", wintypes.HWND),
                ("hwndFocus", wintypes.HWND), ("hwndCapture", wintypes.HWND), ("hwndMenuOwner", wintypes.HWND),
                ("hwndMoveSize", wintypes.HWND), ("hwndCaret", wintypes.HWND), ("rcCaret", wintypes.RECT)]


def menu_awake() -> bool:
    """Whether the foreground thread is in menu mode (the menu bar woken by Alt)."""
    g = GUITHREADINFO(cbSize=ctypes.sizeof(GUITHREADINFO))
    if not d39.u32.GetGUIThreadInfo(0, ctypes.byref(g)):
        raise RuntimeError("GetGUIThreadInfo failed")
    return bool(g.flags & GUI_INMENUMODE)


def press(vk: int, up: bool) -> None:
    d39.u32.keybd_event(vk, d39.u32.MapVirtualKeyW(vk, 0), 2 if up else 0, 0)


def alt_alone() -> None:
    press(VK_MENU, False)
    time.sleep(0.05)
    press(VK_MENU, True)
    time.sleep(0.6)


async def run(app: str, out: Path) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c63b-alt-"))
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
    proc = subprocess.Popen([app, "--user-dir", str(user), "--mcp-http", "127.0.0.1:0", "--mcp-discovery", str(discovery)],
                            stdout=log, stderr=subprocess.STDOUT)
    e2e.APP_PID["pid"] = proc.pid
    rec: dict = {"checks": [], "steps": []}

    def check(name, ok, detail=None):
        rec["checks"].append({"name": name, "ok": bool(ok), "detail": detail})
        print(("ok   " if ok else "FAIL ") + name, "" if ok else detail, flush=True)

    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(e2e.httpx2.AsyncClient(
                headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
            await s.initialize()

            async def cmd(n, p):
                env = await e2e.run_cmd(s, n, p)
                if env.get("status") != "ok":
                    raise RuntimeError(f"{n} {p}: {json.dumps(env)[:600]}")
                return env.get("result") if env.get("result") is not None else {}

            async def bones() -> list:
                listed = (await cmd("element.list", {})).get("elements") or []
                out = []
                for e in listed:
                    if e.get("type") == "skeleton":
                        out += (await cmd("anim.skeleton.get", {"skeletonId": e["id"]})).get("bones") or []
                return out

            await cmd("project.create", {"name": "AltMenu", "onUnsaved": "fail"})
            body = (await cmd("element.create", {"type": "drawing", "name": "Body"}))["elementIds"][0]
            await cmd("element.drawing.create", {"elementId": body, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            await cmd("window.panel.set", {"panelId": VIEW, "visible": True})
            await cmd("view.active.set", {"viewId": VIEW})
            await cmd("app.context.set", {"elementId": body, "frame": 1})
            await cmd("edit.selection.set", {"context": "staging", "ids": [body]})
            await cmd("anim.tool.set", {"tool": "boneCreate"})
            await asyncio.sleep(2.0)
            cdp = d39.Cdp(d39.CDP_PORT)
            cdp.js(KEY_LOG)
            box = cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]')"
                         ".getBoundingClientRect(); return {x: b.x, y: b.y, w: b.width, h: b.height,"
                         " dpr: window.devicePixelRatio || 1}; })()" % VIEW)
            h = d39.front()
            origin = wintypes.POINT(0, 0)
            d39.u32.ClientToScreen(h, ctypes.byref(origin))

            def at(fx: float, fy: float) -> tuple:
                return (int(origin.x + (box["x"] + box["w"] * fx) * box["dpr"]),
                        int(origin.y + (box["y"] + box["h"] * fy) * box["dpr"]))

            def step(name: str) -> bool:
                """The menu's state after a step, then (the menu left by Escape when awake: the page answers nothing
                while the menu's loop runs) the page's key events since the last step."""
                time.sleep(0.2)
                awake = menu_awake()
                if awake:
                    press(VK_ESCAPE, False)
                    time.sleep(0.03)
                    press(VK_ESCAPE, True)
                    time.sleep(0.4)
                keys = cdp.js("(() => { const l = window.__altMenuLog.slice(); window.__altMenuLog.length = 0;"
                              " return l; })()")
                rec["steps"].append({"step": name, "menuAwake": awake, "keys": keys})
                print(f"  {name}: menu {'awake' if awake else 'asleep'}", flush=True)
                return awake

            def drag(a: tuple, b: tuple, alt: bool) -> None:
                d39.u32.SetCursorPos(*a)
                time.sleep(0.15)
                if alt:
                    press(VK_MENU, False)
                    time.sleep(0.1)
                d39.e6._send_button(True)
                time.sleep(0.05)
                for i in range(1, 11):
                    d39.u32.SetCursorPos(a[0] + (b[0] - a[0]) * i // 10, a[1] + (b[1] - a[1]) * i // 10)
                    time.sleep(0.03)
                d39.e6._send_button(False)
                time.sleep(0.1)
                if alt:
                    press(VK_MENU, True)
                time.sleep(0.8)

            # The view focused by a press in it (a click with a bone tool clears the selection: the drawing is selected
            # again for the first drag).
            d39.click_screen(*at(0.5, 0.5))
            await cmd("edit.selection.set", {"context": "staging", "ids": [body]})
            await asyncio.sleep(0.5)
            step("focus")
            alt_alone()
            check("1. Alt alone wakes the menu bar (the baseline)", step("Alt alone"))
            drag(at(0.5, 0.6), at(0.55, 0.4), alt=False)
            first = await bones()
            check("2. the Bone creator's drag makes the skeleton's first bone", len(first) == 1, first)
            step("plain drag")
            drag(at(0.3, 0.6), at(0.25, 0.45), alt=True)
            after = await bones()
            free = [b for b in after if not b.get("parentBoneId") and b not in first]
            asleep = not step("Alt drag")
            check("3. the Alt drag makes a freestanding bone", len(after) == 2 and len(free) == 1, after)
            check("3. after the Alt drag the menu bar stays asleep", asleep)
            for i in range(1, 4):
                alt_alone()
                check(f"4. Alt alone #{i} after the Alt drag wakes the menu bar", step(f"Alt alone #{i}"))
            drag(at(0.7, 0.6), at(0.75, 0.45), alt=True)
            asleep = not step("second Alt drag")
            d39.key(VK_R, VK_SHIFT)
            time.sleep(0.6)
            tool = (await cmd("anim.tool.get", {})).get("tool")
            step("Shift+R")
            check("5. after a second Alt drag the menu bar stays asleep and Shift+R reaches the view (Rotate)",
                  asleep and tool == "rotate", {"asleep": asleep, "tool": tool})
            ups = [k for st in rec["steps"] for k in st["keys"] if k["type"] == "keyup" and k["key"] == "Alt"]
            check("every Alt key-up reaches the page unprevented", ups and not any(k["prevented"] for k in ups), ups)
    finally:
        e2e.stop(proc)
    rec["pass"] = len(rec["checks"]) == 9 and all(c["ok"] for c in rec["checks"])
    return rec


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    a = ap.parse_args()
    if sys.platform != "win32":
        print("c63b-alt-menu: Windows only (the native menu bar's Alt)")
        return 2
    d39.e6.dpi_aware()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    rec = asyncio.run(run(a.app, out))
    rec = {"kind": "toontown.c63b.alt-menu", "when": time.strftime("%Y-%m-%dT%H:%M:%S"), **rec}
    (out / "alt-menu.json").write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"pass": rec["pass"]}))
    return 0 if rec["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
