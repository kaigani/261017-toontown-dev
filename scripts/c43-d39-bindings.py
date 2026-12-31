"""M4 C4.3b ruling D-39: every GUI binding added in C4.3b exercised once through the real window (Windows).

Usage: python scripts/c43-d39-bindings.py <toontown binary> <out dir> [--mode os|mcp] [--only NAME[,NAME...]]
       [--share all|xsheet|scene|colour|effects|sound|rest]  (M5 ruling E-81, M6 ruling F-8, M7 rulings G-4 and
       G-30, M8 C8.1b: CI runs the sheet's rows, the scene views' rows, the colour and effects rows and the sound rows,
       by their family, each in their own job)

Two forms of the same table (rulings D-39, D-40). `--mode os` (Windows workstation): real OS input, the page's IPC
requests observed through the webview's debugging port. `--mode mcp` (CI, both OSes): the attached MCP interface, see
`McpTable`.

D-27's "declared is not honoured", applied to GUI bindings (C43B-R1-07 and -08 were bindings declared and never
exercised). One table: each row is a person's action in the running application through the operating system's real
pointer or keyboard (a click on a rendered control, a native menu item, a key, a choice in a list, a typed path in a
file dialog), and the row records

- the exact command and parameters the window sent (read from the webview's IPC, recorded through its debugging
  port; the click itself is real OS input),
- the effect on the document or the session state, read back through MCP,
- the undo steps the action made and the spec's label where it makes one (none where the command is UI state),
- the disabled state where the precheck refuses: after the table, the project is closed and every control is checked
  disabled (or gone with the project), with a real click sending nothing and the native menu items disabled in the
  menu and in the window tree (ruling D-38).

A toggle's row clicks twice: the second click must send the opposite value and restore the state. Every row states its
spec lines. `scripts/c43_d39_coverage.py` maps every commanded control of the generated control inventory (the parity
manifest's DOM rows) to its rows here or to a reason (ruling D-59 item 2; `scripts/test_c43_d39_inventory.py` in CI); a
full run checks at the end that every row it names ran. Output: `rows.json`, `transcript.json`, `manifest.json` (kind
`toontown.c43b.d39-bindings`); the committed receipt is their summary (ruling D-42: `scripts/receipt-summary.py <out>
--command ... --delete`). Exit 0 when every row holds.

The webview's debugging port is opened for this run only (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`); the script carries
its own small WebSocket client (standard library), so it needs only the MCP SDK. The OS form is a workstation receipt
(reviews/evidence/M4-C4.3b/d39-bindings): on the CI runners the webview never opened the port (runs 43822938737 and
43830431401, with and without a data folder of its own); CI runs the MCP form.
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import contextlib
import ctypes
import importlib.util
import json
import math
import os
import shutil
import socket
import sys
import tempfile
import time
import urllib.parse
import urllib.request
try:  # Windows only (the OS form); the MCP form runs on every OS
    from ctypes import wintypes
except (ImportError, ValueError):
    wintypes = None
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[1]
CDP_PORT = 9237


def _load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


e6 = _load("c43e6", "c43-e6-coexistence.py")
e2e, c42 = e6.e2e, e6.c42
#: The types the window's add menus make (the coverage names their rows).
_COVERAGE = _load("c43d39tables", "c43_d39_coverage.py")
TL_ADD_TYPES, FX_TYPES, FX_ELEMENTS = _COVERAGE.TL_ADD_TYPES, _COVERAGE.FX_TYPES, _COVERAGE.FX_ELEMENTS


def clipboard_text() -> str | None:
    """The system clipboard's text (Windows), as the person would paste it (D-62 item 2's Copy row)."""
    if u32 is None:
        return None
    k32 = ctypes.windll.kernel32
    u32.GetClipboardData.restype = ctypes.c_void_p
    k32.GlobalLock.restype = ctypes.c_void_p
    k32.GlobalLock.argtypes = [ctypes.c_void_p]
    k32.GlobalUnlock.argtypes = [ctypes.c_void_p]
    if not u32.OpenClipboard(0):
        return None
    try:
        handle = u32.GetClipboardData(13)  # CF_UNICODETEXT
        if not handle:
            return None
        ptr = k32.GlobalLock(handle)
        try:
            return ctypes.wstring_at(ptr) if ptr else None
        finally:
            k32.GlobalUnlock(handle)
    finally:
        u32.CloseClipboard()


def _same_number(shown, value) -> bool:
    """A field's text shows `value` (D-61: the retained value after a refused entry)."""
    try:
        return value is not None and float(shown) == float(value)
    except (TypeError, ValueError):
        return False


def spec_line(command: str) -> str:
    """The spec table row that defines `command`: `<file>:<line>`."""
    for f in sorted((ROOT / "spec").glob("*.md")):
        for n, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            if line.startswith(f"| `{command}` |"):
                return f"spec/{f.name}:{n}"
    return f"(no spec row for {command})"


# ----- a small WebSocket client for the webview's debugging port (RFC 6455, text frames) ----------------------------

class WebSocket:
    def __init__(self, url: str):
        u = urllib.parse.urlparse(url)
        self.s = socket.create_connection((u.hostname, u.port), timeout=60)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (f"GET {u.path} HTTP/1.1\r\nHost: {u.hostname}:{u.port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
               f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n")
        self.s.sendall(req.encode())
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.s.recv(1)
            if not chunk:
                raise RuntimeError("the debugging port closed during the handshake")
            head += chunk
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise RuntimeError(f"no WebSocket upgrade: {head[:200]!r}")
        # The reader thread waits for the page's next message without a bound (M7 C7.1b: a page quiet for 60 s, the
        # main window's while rows acted in the colour editor's window, timed the read out and ended the reader, and
        # every later call went unanswered). A closed page still ends it; each call keeps its own 60 s bound.
        self.s.settimeout(None)

    def _exact(self, n: int) -> bytes:
        out = b""
        while len(out) < n:
            chunk = self.s.recv(n - len(out))
            if not chunk:
                raise RuntimeError("the debugging port closed")
            out += chunk
        return out

    def send(self, text: str) -> None:
        data = text.encode()
        head = bytearray([0x81])
        n = len(data)
        if n < 126:
            head.append(0x80 | n)
        elif n < 65536:
            head.append(0x80 | 126)
            head += n.to_bytes(2, "big")
        else:
            head.append(0x80 | 127)
            head += n.to_bytes(8, "big")
        mask = os.urandom(4)
        head += mask
        self.s.sendall(bytes(head) + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def recv(self) -> str:
        parts = b""
        while True:
            b0, b1 = self._exact(2)
            op, n = b0 & 0x0F, b1 & 0x7F
            if n == 126:
                n = int.from_bytes(self._exact(2), "big")
            elif n == 127:
                n = int.from_bytes(self._exact(8), "big")
            mask = self._exact(4) if b1 & 0x80 else None
            payload = self._exact(n)
            if mask:
                payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
            if op == 8:
                raise RuntimeError("the debugging port closed the connection")
            if op == 9:
                continue
            parts += payload
            if b0 & 0x80:
                return parts.decode("utf-8", "replace")


class Cdp:
    """The main window's page over the debugging port. A reader thread takes every message: answers go to their
    callers; a pause at the breakpoint on the page's `invoke` (the recorder) is answered at once, recording the call and
    resuming, so the page never waits for the script."""

    def __init__(self, port: int, surface: str | None = None):
        """`surface`: the page of that window (`?surface=<surface>`, M7 C7.1b's colour editor) instead of the main
        window's."""
        import threading
        pages = []
        for _ in range(120):
            try:
                pages = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json", timeout=5))
                if any(p.get("type") == "page" and (surface is None or f"surface={surface}" in (p.get("url") or ""))
                       for p in pages):
                    break
            except OSError:
                pass
            time.sleep(0.5)
        self.lock = threading.Lock()
        self.answers: dict = {}
        self.waiting: dict = {}
        self.n = 0
        self.calls: list = []
        self.bodies: set = set()
        self.ws = None
        for p in pages:
            if surface is not None:
                if p.get("type") != "page" or f"surface={surface}" not in (p.get("url") or ""):
                    continue
                self.ws = WebSocket(p["webSocketDebuggerUrl"])
                self.reader = threading.Thread(target=self._read, daemon=True)
                self.reader.start()
                return
            if p.get("type") != "page" or "float" in (p.get("url") or "") or "surface=" in (p.get("url") or ""):
                continue
            self.ws = WebSocket(p["webSocketDebuggerUrl"])
            self.reader = threading.Thread(target=self._read, daemon=True)
            self.reader.start()
            if self.js("!!document.querySelector('[data-tt-id=\"mainToolbar\"]') || !!document.querySelector('[data-tt-id=\"startScreen\"]')"):
                return
        raise RuntimeError(f"no main window page on the debugging port: {[p.get('url') for p in pages]}")

    def _send(self, method: str, params: dict) -> int:
        import threading
        with self.lock:
            self.n += 1
            ident = self.n
            self.waiting[ident] = threading.Event()
            self.ws.send(json.dumps({"id": ident, "method": method, "params": params}))
        return ident

    def _read(self) -> None:
        while True:
            try:
                r = json.loads(self.ws.recv())
            except Exception:  # noqa: BLE001 - the page went away
                return
            if r.get("method") == "Network.requestWillBeSent":
                req = r["params"].get("request") or {}
                if "/run_command" in (req.get("url") or ""):
                    if req.get("postData"):
                        self._ipc(req["postData"])
                    elif req.get("hasPostData"):
                        with self.lock:
                            self.n += 1
                            ident = self.n
                            self.bodies.add(ident)
                            self.ws.send(json.dumps({"id": ident, "method": "Network.getRequestPostData",
                                                     "params": {"requestId": r["params"]["requestId"]}}))
                continue
            if r.get("id") in self.bodies:
                self.bodies.discard(r["id"])
                self._ipc(((r.get("result") or {}).get("postData")) or "")
                continue
            if r.get("method") == "Debugger.paused":
                frame = r["params"]["callFrames"][0]["callFrameId"]
                self._send("Debugger.evaluateOnCallFrame", {
                    "callFrameId": frame, "returnByValue": True,
                    "expression": "JSON.stringify({cmd: cmd, json: payload && payload.json})"})
                self._send("Debugger.resume", {})
                continue
            ident = r.get("id")
            if ident is None:
                continue
            value = ((r.get("result") or {}).get("result") or {}).get("value")
            if isinstance(value, str) and value.startswith('{"cmd":'):
                try:
                    call = json.loads(value)
                    if call.get("cmd") == "run_command" and call.get("json"):
                        self.calls.append(self._sent(json.loads(call["json"])))
                except ValueError:
                    pass
            with self.lock:
                self.answers[ident] = r
                ev = self.waiting.pop(ident, None)
            if ev:
                ev.set()

    @staticmethod
    def _sent(req: dict) -> dict:
        """One command request as the rows read it; a check (the call's dry-run option) is marked as one."""
        call = {"command": req.get("command"), "params": req.get("params") or {}}
        return {**call, "dryRun": True} if (req.get("options") or {}).get("dryRun") else call

    def _ipc(self, body: str) -> None:
        """One IPC request's body: `{json: "<the command request>"}`."""
        try:
            outer = json.loads(body)
            req = json.loads(outer["json"]) if isinstance(outer, dict) and isinstance(outer.get("json"), str) else outer
            self.calls.append(self._sent(req))
        except (ValueError, TypeError, KeyError, AttributeError):
            self.calls.append({"unparsed": body[:200]})

    def call(self, method: str, params: dict) -> dict:
        ident = self._send(method, params)
        with self.lock:
            ev = self.waiting.get(ident)
        if ev and not ev.wait(60):
            raise RuntimeError(f"no answer to {method}")
        with self.lock:
            return self.answers.pop(ident, {})

    def js(self, expr: str):
        r = self.call("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
        res = r.get("result") or {}
        if res.get("exceptionDetails"):
            raise RuntimeError(f"page script failed: {res['exceptionDetails']}")
        return (res.get("result") or {}).get("value")

    def record(self) -> None:
        """Records every `run_command` the page sends from now on: Tauri's IPC is an HTTP request to `ipc.localhost`
        whose body is the call's arguments; the Network domain reports each request with its body (passive: the page
        never waits for the script)."""
        self.call("Network.enable", {"maxPostDataSize": 1048576})


# ----- OS input ------------------------------------------------------------------------------------------------------

u32 = ctypes.windll.user32 if sys.platform == "win32" else None
if u32:
    u32.GetMenu.restype = wintypes.HMENU
    u32.GetSubMenu.restype = wintypes.HMENU
    u32.FindWindowW.restype = wintypes.HWND


def window_handle() -> int:
    return e6._main_window(e2e.APP_PID["pid"])


def front() -> int:
    h = window_handle()
    u32.ShowWindow(h, 9)
    # D-49 item 5: verified, not assumed (SetForegroundWindow alone can leave another window in front).
    if not c42.ensure_foreground(h):
        raise RuntimeError("the application window is not in the foreground: no input is sent (D-49 item 5)")
    time.sleep(0.15)
    return h


def click_screen(x: int, y: int) -> None:
    u32.SetCursorPos(int(x), int(y))
    time.sleep(0.12)
    e6._send_button(True)
    time.sleep(0.05)
    e6._send_button(False)
    time.sleep(0.3)


def _send_right(down: bool) -> bool:
    """One secondary (right) button press or release through `SendInput`; whether it was injected."""
    class MOUSEINPUT(ctypes.Structure):
        _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD),
                    ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]

    class MINPUT(ctypes.Structure):
        _fields_ = [("type", wintypes.DWORD), ("mi", MOUSEINPUT)]

    i = MINPUT(type=0, mi=MOUSEINPUT(0, 0, 0, 0x0008 if down else 0x0010, 0, 0))
    return u32.SendInput(1, ctypes.byref(i), ctypes.sizeof(MINPUT)) == 1


def right_click_screen(x: int, y: int) -> None:
    u32.SetCursorPos(int(x), int(y))
    time.sleep(0.12)
    _send_right(True)
    time.sleep(0.05)
    _send_right(False)
    time.sleep(0.3)


# The rendered menus' declared references (the parity manifest's DOM rows, ruling D-35), by id without the view's
# prefix: the MCP form exercises a context menu's items through them (an agent has no secondary click).
PARITY_DOM = {r["id"].split(".", 1)[1]: r for r in json.loads(
    (Path(__file__).resolve().parent.parent / "desktop/src/ui-bindings/parity.json").read_text(encoding="utf-8"))["dom"]
    if ".drawingMenu." in r["id"] or ".sceneMenu." in r["id"]}


# The keys a keyboard sends with the extended flag (the arrows, Insert, Delete, Home, End, Page Up and Page Down).
EXTENDED_VK = {0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2D, 0x2E}


def key(vk: int, *mods: int) -> None:
    """A key pressed through the operating system as a keyboard sends it: with its scan code (M5 C5.2b round 1: without
    one the page reads an empty `code`, and a punctuation key such as `]` or `.`, which the window names by its code,
    reached no binding), and the extended flag where a keyboard sets it."""
    def press(k: int, up: bool) -> None:
        flags = (2 if up else 0) | (1 if k in EXTENDED_VK else 0)
        u32.keybd_event(k, u32.MapVirtualKeyW(k, 0), flags, 0)
    for m in mods:
        press(m, False)
    press(vk, False)
    time.sleep(0.03)
    press(vk, True)
    for m in reversed(mods):
        press(m, True)
    time.sleep(0.1)


if wintypes is not None:
    class KEYBDINPUT(ctypes.Structure):
        _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD),
                    ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong))]


    class INPUT(ctypes.Structure):
        class _U(ctypes.Union):
            _fields_ = [("ki", KEYBDINPUT), ("pad", ctypes.c_byte * 32)]
        _anonymous_ = ("u",)
        _fields_ = [("type", wintypes.DWORD), ("u", _U)]


def type_text(text: str) -> None:
    """Types `text` through the operating system's keyboard (Unicode key events into the focused control)."""
    for ch in text:
        for flags in (0x0004, 0x0004 | 0x0002):
            i = INPUT(type=1)
            i.ki = KEYBDINPUT(0, ord(ch), flags, 0, None)
            u32.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))
        time.sleep(0.005)


def file_name_field():
    """The file name's edit control of the system file dialog in front, or None."""
    top, found = u32.GetForegroundWindow(), []
    name = ctypes.create_unicode_buffer(64)
    u32.GetClassNameW(wintypes.HWND(top), name, 64)
    if name.value != "#32770":
        return None

    def each(h, _):
        u32.GetClassNameW(wintypes.HWND(h), name, 64)
        if name.value == "Edit" and u32.IsWindowVisible(wintypes.HWND(h)):
            u32.GetClassNameW(wintypes.HWND(u32.GetParent(wintypes.HWND(h))), name, 64)
            if name.value == "ComboBox":
                found.append(h)
        return True
    u32.EnumChildWindows(wintypes.HWND(top), ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)(each), 0)
    return found[0] if found else None


def type_path(path) -> None:
    """Types a path into the system file dialog in front and reads the field back: the dialog completes names while a
    person types, and at this speed it now and then loses a character ("AppDaa" for "AppData"). Then it is typed again,
    as a person would. (A wrong name gives the dialog's own "not found" box, and every later row failed behind it.)"""
    for attempt in range(4):
        type_text(str(path))
        time.sleep(0.25)
        field = file_name_field()
        if field is None:
            cls = ctypes.create_unicode_buffer(128)
            u32.GetClassNameW(wintypes.HWND(u32.GetForegroundWindow()), cls, 128)
            print(f"note no file dialog to read the path back from: in front is a window of class {cls.value!r}", flush=True)
            return
        got = ctypes.create_unicode_buffer(1024)
        u32.SendMessageW(wintypes.HWND(field), 0x000D, wintypes.WPARAM(1024), got)  # WM_GETTEXT
        if got.value == str(path):
            return
        print(f"note the file dialog holds {got.value!r} for {str(path)!r} (attempt {attempt + 1})", flush=True)
        u32.SendMessageW(wintypes.HWND(field), 0x00B1, wintypes.WPARAM(0), wintypes.LPARAM(-1))  # EM_SETSEL, all
    raise RuntimeError(f"the file dialog did not take the path {path}")


def menu_labels(handle) -> list[str]:
    out = []
    for i in range(u32.GetMenuItemCount(handle)):
        b = ctypes.create_unicode_buffer(256)
        u32.GetMenuStringW(handle, i, b, 256, 0x400)
        out.append(b.value.replace("&", "").split("\t")[0].rstrip("….").strip())
    return out


#: Why the rows of a secondary click during a drag have no agent form.
SECOND_REASON = "the secondary click during a drag is the person's; an agent's gesture is sent whole"


def native_item(path: list[str]):
    """The native menu item at `path`: (its menu handle, its index), or None."""
    h = window_handle()
    handle = u32.GetMenu(h)
    for depth, label in enumerate(path):
        labels = menu_labels(handle)
        if label not in labels:
            return None
        i = labels.index(label)
        if depth == len(path) - 1:
            return handle, i
        handle = u32.GetSubMenu(handle, i)
    return None


def native_enabled(path: list[str]) -> bool | None:
    found = native_item(path)
    if not found:
        return None
    flags = u32.GetMenuState(found[0], found[1], 0x400)
    return not bool(flags & 3)


def native_checked(path: list[str]) -> bool | None:
    """Whether the native menu item at `path` carries its check mark."""
    found = native_item(path)
    return bool(u32.GetMenuState(found[0], found[1], 0x400) & 8) if found else None


def choose_menu(path: list[str]) -> None:
    """Opens each menu of `path` with a real click and clicks the item."""
    h = front()
    handle = u32.GetMenu(h)
    for label in path:
        labels = menu_labels(handle)
        if label not in labels:
            raise RuntimeError(f"native menu label absent: {label} (have {labels})")
        i = labels.index(label)
        rect = wintypes.RECT()
        if not u32.GetMenuItemRect(h, handle, i, ctypes.byref(rect)):
            raise RuntimeError(f"native menu rectangle absent: {label}")
        click_screen((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
        handle = u32.GetSubMenu(handle, i)


# ----- the table -------------------------------------------------------------------------------------------------------

class Table:
    def __init__(self, session, run, out: Path, work: Path):
        self.s, self.run, self.out, self.work = session, run, out, work
        self.cdp: Cdp | None = None
        self.rows: list = []
        self.kinds = self._kinds()

    @staticmethod
    def _kinds() -> dict:
        text = (ROOT / "desktop/src/ipc/generated/commands.ts").read_text(encoding="utf-8")
        out, current = {}, None
        for line in text.splitlines():
            if line.startswith('  "') and line.rstrip().endswith(": {"):
                current = line.strip().split('"')[1]
            elif current and line.strip().startswith('kind: "'):
                out[current] = line.split('"')[1]
                current = None
        return out

    async def cmd(self, n: str, p: dict | None = None) -> dict:
        env = await e2e.run_cmd(self.s, n, p or {})
        res = env.get("result")
        jid = res.get("jobId") if isinstance(res, dict) else None
        if jid and env.get("status") == "ok":
            env = await e2e.call(self.s, "job_wait", {"jobId": jid, "timeoutMs": 120000})
        if env.get("status") != "ok":
            raise RuntimeError(f"setup {n} {p}: {json.dumps(env)[:600]}")
        return env.get("result") if env.get("result") is not None else {}

    async def _done_steps(self) -> list:
        """The last 200 steps up to the history's position (the steps an undo would undo), oldest first."""
        p = (await self.cmd("edit.history.get", {"limit": 1})).get("position", 0)
        h = await self.cmd("edit.history.get", {"offset": max(0, p - 200), "limit": 200})
        return [e for e in (h.get("entries") or []) if e.get("index", 0) <= p]

    async def position(self) -> list:
        """The step ids done before an action. Positions do not identify steps: past 1,000 steps a read from offset 0
        sees none of the newest (run 46521018119), and at the history's memory bound (E-51) each new step drops the
        oldest, so the position stays where it was (run 46538607187)."""
        return [e.get("stepId") for e in await self._done_steps()]

    async def steps_since(self, before: list) -> list:
        """The steps an action made: those done now that were not done before it."""
        old = set(before)
        return [(e.get("label"), e.get("source")) for e in await self._done_steps() if e.get("stepId") not in old]

    def recorded(self) -> list:
        """The page's commands since `clear`, without the canvas's own record of its back-end measurement (a
        `prefs.set` of `display.canvasBackendMeasured` the canvas writes after its back-end self-test; no person's
        action sends it)."""
        time.sleep(0.2)
        own = lambda c: c.get("command") == "prefs.set" and set((c.get("params") or {}).get("values") or {}) == {"display.canvasBackendMeasured"}  # noqa: E731
        editor = self.editor.calls if self.editor is not None else []
        return [c for c in [*self.cdp.calls, *editor] if not own(c)]

    def clear(self) -> None:
        self.cdp.calls.clear()
        if self.editor is not None:
            self.editor.calls.clear()

    #: The colour editor's page (M7 C7.1b), connected when a row first acts in it; a new window is a new page.
    editor = None

    def editor_page(self) -> "Cdp":
        """The colour editor window's page, recording its calls; connected again when the window was opened anew."""
        alive = False
        # A window that went took its page's connection with it: nothing is asked of that one.
        if self.editor is not None and self.editor.reader.is_alive():
            with contextlib.suppress(Exception):
                alive = bool(self.editor.js("!!document.querySelector('[data-tt-id=\"colourEditorWindow\"]')"))
        if not alive:
            self.editor = Cdp(CDP_PORT, surface="colourEditor")
            self.editor.record()
            start = time.monotonic()
            while not self.editor.js("!!document.querySelector('[data-tt-id=\"colourEditorWindow\"]')"):
                if time.monotonic() - start > 20.0:
                    raise RuntimeError("the colour editor's page shows no editor window")
                time.sleep(0.2)
        return self.editor

    def editor_click(self, ident: str) -> str:
        """A real click on a control of the colour editor's window, after a hit test at its centre (F-132)."""
        page = self.editor_page()
        r = page.js(
            "(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); if (!e) return null;"
            " e.scrollIntoView({block: 'center', inline: 'center'}); const b = e.getBoundingClientRect();"
            " if (!b.width) return {hidden: true}; const x = b.x + b.width / 2, y = b.y + b.height / 2;"
            " const top = document.elementFromPoint(x, y);"
            " return {x, y, dpr: window.devicePixelRatio || 1, reachable: !!top && (top === e || e.contains(top))}; })()"
            % json.dumps(ident))
        if not r or r.get("hidden"):
            raise RuntimeError(f"control absent or hidden in the colour editor: {ident}")
        if not r["reachable"]:
            raise RuntimeError(f"control covered at its centre in the colour editor: {ident}")
        h = u32.FindWindowW(None, "Colour Editor")
        if not h:
            raise RuntimeError("the colour editor's window is not open")
        u32.ShowWindow(h, 9)
        if not c42.ensure_foreground(h):
            raise RuntimeError("the colour editor's window is not in the foreground: no input is sent (D-49 item 5)")
        time.sleep(0.15)
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        click_screen(origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"])
        return "real OS click in the colour editor's window"

    def rect(self, ident: str):
        """The control's centre in screen pixels, scrolled into view, and whether it is enabled; None when absent."""
        r = self.cdp.js(
            "(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); if (!e) return null;"
            " e.scrollIntoView({block: 'center', inline: 'center'}); const b = e.getBoundingClientRect();"
            " if (!b.width) return {hidden: true}; const x = b.x + b.width / 2, y = b.y + b.height / 2;"
            " const top = document.elementFromPoint(x, y);"
            " return {x, y, dpr: window.devicePixelRatio || 1, disabled: !!e.disabled,"
            " reachable: !!top && (top === e || e.contains(top))}; })()" % json.dumps(ident))
        return r

    #: Whether the row that runs refuses a control which is not the top element at its centre (F-132), in place of the
    #: keyboard's way in (a row's `strict`).
    strict = False

    def click(self, ident: str) -> str:
        r = self.rect(ident)
        if not r or r.get("hidden"):
            raise RuntimeError(f"control absent or hidden: {ident}")
        if not r["reachable"] and self.strict:
            raise RuntimeError(f"control covered at its centre: {ident}")
        if not r["reachable"]:
            # Covered at its centre (a palette taller than the window): focused, then pressed with the real keyboard.
            front()
            self.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']').focus()" % json.dumps(ident))
            key(0x20)
            return "focus, then a real Space key"
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        click_screen(origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"])
        return "real OS click"

    def pressed(self, ident: str):
        return self.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.getAttribute('aria-pressed')"
                           % json.dumps(ident))

    async def do(self, action) -> str:
        kind = action[0]
        if kind == "dom":
            return self.click(action[1])
        if kind == "editor":
            # M7 C7.1b: a control of the colour editor's own window.
            return self.editor_click(action[1])
        if kind == "editorSelect":
            # A list of the colour editor: the option by its value, with the real keyboard after a real click.
            moves = self.editor_page().js(
                "(() => { const s = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                " return [...s.options].findIndex(o => o.value === %s) - s.selectedIndex; })()"
                % (json.dumps(action[1]), json.dumps(action[2])))
            self.editor_click(action[1])
            await asyncio.sleep(0.3)
            for _ in range(abs(moves)):
                key(0x28 if moves > 0 else 0x26)
            key(0x0D)
            return f"real click in the colour editor, {abs(moves)} arrow keys and Enter"
        if kind == "menu":
            key(0x1B)
            key(0x1B)
            enabled = native_enabled(action[1])
            choose_menu(action[1])
            return f"real native menu clicks (the item enabled before: {enabled})"
        if kind == "select":
            # C43B-R2-03: the row's option, by its value; the distance from the chosen option is read from the page.
            moves = self.cdp.js(
                "(() => { const s = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                " return [...s.options].findIndex(o => o.value === %s) - s.selectedIndex; })()"
                % (json.dumps(action[1]), json.dumps(action[2])))
            self.click(action[1])
            await asyncio.sleep(0.3)
            for _ in range(abs(moves)):
                key(0x28 if moves > 0 else 0x26)
            key(0x0D)
            return f"real click, {abs(moves)} arrow keys and Enter"
        if kind == "context":
            # An Escape first closes a menu a row before left open. A row whose state answers Escape itself (a one-shot
            # sound, 07 D12) opts out with `{"escape": False}` as the action's fifth item.
            if not (len(action) > 4 and action[4].get("escape") is False):
                key(0x1B)
            r = self.rect(action[1])
            if not r or r.get("hidden"):
                raise RuntimeError(f"control absent or hidden: {action[1]}")
            if len(action) > 3 and action[3] and "frame" in action[3]:
                # M5 C5.2b: an Exposure Sheet cell: its column's header gives x, the frame's row of the grid gives y
                # (`xsheet-layout.json`'s row height, the thumbnails off).
                at = self.cdp.js(
                    "(() => { const box = id => document.querySelector('[data-tt-id=' + JSON.stringify(id) + ']')"
                    "?.getBoundingClientRect(); const a = box(%s), b = box('xsheet.grid'); if (!a || !b) return null;"
                    " return {x: a.x + Math.min(20, a.width / 2), y: b.y + %d}; })()"
                    % (json.dumps(f"xsheet.header.{action[3]['elementId']}"),
                       (int(action[3]["frame"]) - 1) * XS_LAYOUT["rowHeight"] + XS_LAYOUT["rowHeight"] // 2))
                if not at:
                    raise RuntimeError(f"the sheet's grid or the column's header is absent: {action[3]}")
                r = {**r, **at}
            elif len(action) > 3 and action[3]:
                # M5 C5.1b: a point in a canvas, where the item depends on what lies under the click (the Timeline's
                # cells and ruler): `x` pixels in from the left of `x_of`, at the vertical centre of `y_of`.
                at = self.cdp.js(
                    "(() => { const box = id => document.querySelector('[data-tt-id=' + JSON.stringify(id) + ']')"
                    "?.getBoundingClientRect(); const a = box(%s), b = box(%s); if (!a || !b) return null;"
                    " return {x: a.x + %s, y: b.y + b.height / 2}; })()"
                    % (json.dumps(action[3]["x_of"]), json.dumps(action[3]["y_of"]), json.dumps(action[3]["x"])))
                if not at:
                    raise RuntimeError(f"the point's controls are absent: {action[3]}")
                r = {**r, **at}
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))
            right_click_screen(origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"])
            # The item shows enabled once the kernel's availability answered (a wait for a state, ruling D-45; the bound
            # only guards a hang).
            start = time.monotonic()
            state = None
            while time.monotonic() - start < 10.0:
                state = self.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.getAttribute('aria-disabled') ?? null"
                                    % json.dumps(action[2]))
                if state == "false":
                    break
                await asyncio.sleep(0.1)
            if state != "false":
                # Which menu opened, and its items, if any (a click that landed elsewhere names what it opened).
                shown_menu = self.cdp.js(
                    "(() => { const m = document.querySelector('[role=menu]'); return m ? {id: m.dataset.ttId ?? null,"
                    " items: [...m.querySelectorAll('[data-tt-id]')].map(e => e.dataset.ttId).slice(0, 12)} : null; })()")
                where = None
                if len(action) > 3 and action[3]:
                    where = self.cdp.js(
                        "[...document.querySelectorAll('[data-tt-id=' + JSON.stringify(%s) + ']')].map(e => {"
                        " const b = e.getBoundingClientRect(); return [e.tagName, Math.round(b.x), Math.round(b.y),"
                        " Math.round(b.width), Math.round(b.height), e.closest('[data-tt-id=timeline]') ? 'timeline' : 'other']; })"
                        % json.dumps(action[3].get("y_of", "xsheet.grid")))
                raise RuntimeError(f"menu item absent or disabled after the secondary click at {r.get('x')}, "
                                   f"{r.get('y')}: {action[2]} ({state}); the menu shown: {shown_menu}; the point's "
                                   f"row: {where}")
            # The menu is placed again while the kernel's availability answers change its size (D-60 item 1): the item
            # is clicked once its box reads the same twice in a row (a wait for a state, D-45).
            box = None
            for _ in range(50):
                now = self.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                                  " if (!e) return null; const b = e.getBoundingClientRect(); return [b.x, b.y, b.width, b.height]; })()"
                                  % json.dumps(action[2]))
                if now is not None and now == box:
                    break
                box = now
                await asyncio.sleep(0.1)
            how = self.click(action[2])
            return f"a real secondary click on {action[1]}, then {how} on the item"
        if kind == "gesture":
            return await self.gesture(action)
        if kind == "move":
            # ("move", screen point function): the real pointer moved there and left (F-83 item 3).
            x, y = action[1]()
            front()
            u32.SetCursorPos(int(x) + 1, int(y))
            time.sleep(0.1)
            u32.SetCursorPos(int(x), int(y))
            time.sleep(0.2)
            return "the real pointer moved"
        if kind == "key":
            return await self.press_key(action)
        if kind == "none":
            return "no input"
        raise ValueError(kind)

    # ----- C4.4b: canvas gestures and keys (design notes 3-5). A gesture row's `action` is ("gesture", view, tool,
    # points, modifiers): `points` an async function giving view pixels; the commands it sent are the window's record of
    # what it committed (the canvas summary's `lastGesture`), in both forms. A key row's is ("key", vk, keys).
    async def last_gesture(self, view: str):
        answer = await e2e.call(self.s, "inspect_ui", {"target": "window", "depth": 32})
        root = (answer.get("result") or answer).get("root") or {}
        n = McpTable.node(root, f"{view}.canvas") or {}
        try:
            return json.loads(n.get("value") or "{}").get("lastGesture")
        except json.JSONDecodeError:
            return None

    async def gesture(self, action) -> str:
        _, view, tool, points, mods = action[:5]
        # ("gesture", view, tool, points, mods, "double"): a double click at the first point (F-83 item 2).
        double = len(action) > 5 and action[5] == "double"
        before = json.dumps(await self.last_gesture(view))
        pts = await points()
        how = await self.input_gesture(view, tool, pts, mods, double)
        # A wait for a state (D-45): the window's record of the committed gesture; the bound only guards a hang.
        start = time.monotonic()
        rec = None
        answer = getattr(self, "gesture_answer", None)
        # An agent's gesture the kernel refused before the window played it answers here, not in the window's record.
        bound = 5.0 if (answer or {}).get("status") == "error" else 20.0
        while time.monotonic() - start < bound:
            now = await self.last_gesture(view)
            if now is not None and json.dumps(now) != before:
                rec = now
                break
            await asyncio.sleep(0.25)
        if rec is None and answer is not None:
            res = answer.get("result") or {}
            err = answer.get("error") or {}
            cmds = res.get("commands") or ([{"commandId": (err.get("details") or {}).get("gestureCommandId"), "params": {}}]
                                           if (err.get("details") or {}).get("gestureCommandId") else [])
            rec = {"commands": cmds, "code": err.get("code"), "status": answer.get("status"), "source": "the pointer answer",
                   "answer": {"error": err, "result": res}}
        self.gesture_record = rec
        self.gesture_answer = None
        return how

    async def input_gesture(self, view: str, tool: str, pts: list, mods: list, double: bool = False) -> str:
        """Real OS input: a left drag through the canvas's view pixels, the modifiers held (Windows); with `double`, a
        real double click at the first point (two presses within the system's double-click time, F-83 item 2)."""
        box = self.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                          " if (!e) return null; const b = e.getBoundingClientRect();"
                          " return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()" % json.dumps(f"{view}.canvas"))
        if not box:
            raise RuntimeError(f"no canvas {view}")
        client = [((box["x"] + q[0]) * box["dpr"], (box["y"] + q[1]) * box["dpr"]) for q in pts]
        # Space: the temporary-pan key held through the drag (01 line 831; C61C-R1-01).
        vks = [{"alt": 0x12, "shift": 0x10, "ctrl": 0x11, "space": 0x20}[m] for m in mods]
        if double:
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))
            u32.SetCursorPos(int(origin.x + client[0][0]), int(origin.y + client[0][1]))
            time.sleep(0.15)
            for vk in vks:
                u32.keybd_event(vk, 0, 0, 0)
            try:
                for i in range(2):
                    e6._send_button(True)
                    time.sleep(0.03)
                    e6._send_button(False)
                    if i == 0:
                        time.sleep(0.06)
            finally:
                for vk in reversed(vks):
                    u32.keybd_event(vk, 0, 2, 0)
            time.sleep(0.3)
            return "a real double click" + (f" with {'+'.join(mods)} held" if mods else "")
        for vk in vks:
            u32.keybd_event(vk, 0, 0, 0)
        times: dict = {}
        try:
            e6.os_drag(e2e.APP_PID["pid"], client, 0.03 * max(1, len(client) - 1), 0.05, times)
        finally:
            for vk in reversed(vks):
                u32.keybd_event(vk, 0, 2, 0)
        if "error" in times:
            raise RuntimeError(times["error"])
        return f"a real drag through {len(pts)} points" + (f" with {'+'.join(mods)} held" if mods else "")

    async def cancelled_gesture(self, view: str, by: tuple, at) -> str:
        """A real drag from `at` by `by` (view pixels), the secondary button clicked while the first is down, the drag
        moved on and let go (ruling G-46 item 5). Both buttons are let go whatever happens. Fails when a menu opens."""
        box = self.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                          " if (!e) return null; const b = e.getBoundingClientRect(), x = b.x + %f, y = b.y + %f;"
                          " return {x, y, dpr: window.devicePixelRatio || 1,"
                          " reachable: e.contains(document.elementFromPoint(x, y))}; })()" % (json.dumps(f"{view}.canvas"), *at))
        if not box or not box["reachable"]:
            raise RuntimeError(f"the point {at} of {view} is absent or covered: {box}")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        to = lambda f: u32.SetCursorPos(int(origin.x + (box["x"] + by[0] * f) * box["dpr"]),  # noqa: E731
                                        int(origin.y + (box["y"] + by[1] * f) * box["dpr"]))
        menu = lambda: self.cdp.js("document.querySelector('[role=menu]')?.getAttribute('data-tt-id') ?? null")  # noqa: E731
        to(0)
        time.sleep(0.15)
        e6._send_button(True)
        # A button is let go once: the system makes a menu event of a secondary release that follows no press.
        right = False
        try:
            for i in range(1, 7):
                time.sleep(0.04)
                to(i / 8)
            await asyncio.sleep(0.4)
            _send_right(True)
            right = True
            time.sleep(0.06)
            _send_right(False)
            right = False
            await asyncio.sleep(0.4)
            opened = menu() and f"{menu()} while the first button was down"
            for i in (7, 8):
                time.sleep(0.04)
                to(i / 8)
        finally:
            if right:
                _send_right(False)
            e6._send_button(False)
        await asyncio.sleep(0.4)
        opened = opened or menu()
        if opened:
            raise RuntimeError(f"the secondary click of a cancelled drag opened {opened}")
        return f"a real drag from {[round(c) for c in at]} in {view}, the secondary button clicked while it was held, then let go; no menu"

    async def press_key(self, action) -> str:
        # ("key", vk, keys) or ("key", vk, keys, view) or ("key", vk, keys, view, mods): the canvas focused before the
        # key (D-83 item 3: the Camera view), and the modifier keys held (M5 E-82 item 7: Alt+Shift+.).
        vk, keys = action[1], action[2]
        view = action[3] if len(action) > 3 else "drawingView"
        mods = tuple(action[4]) if len(action) > 4 else ()
        front()
        self.cdp.js("document.querySelector('[data-tt-id=\"%s.canvas\"]')?.focus()" % view)
        key(vk, *mods)
        return f"the real key {keys}"

    async def row(self, r: dict) -> None:
        name = r["name"]
        rec = {"name": name, "spec": r["spec"], "action": [] if callable(r["action"]) else list(r["action"])}
        # Each phase's duration (seconds), recorded with the row: a row that passes only after a long wait names the
        # phase that waited (M5 C5.2b round 1: the Windows `desktop gui` job's playStop row took 507 s in CI).
        phases: list = []
        rec["phases"] = phases
        began = time.monotonic()

        def phase(what: str, since: float) -> float:
            now = time.monotonic()
            phases.append([what, round(now - since, 2)])
            return now
        self.strict = bool(r.get("strict"))
        try:
            await self.settle_dialogs()
            at = phase("settleDialogs", began)
            if r.get("setup"):
                await r["setup"]()
            at = phase("setup", at)
            # An action known only after the setup (C4.4a: a pen's id) is resolved here.
            if callable(r["action"]):
                r = {**r, "action": r["action"]()}
                rec["action"] = list(r["action"])
            await asyncio.sleep(0.3)
            clicks = 2 if r.get("toggle") else 1
            rec["clicks"] = []
            ok_all = True
            for k in range(clicks):
                at = time.monotonic()
                before = await r["state"]()
                at = phase(f"{k}.stateBefore", at)
                want = r["expect"](before) if callable(r["expect"]) else r["expect"]
                pos = await self.position()
                at = phase(f"{k}.position", at)
                await self.mark()
                at = phase(f"{k}.mark", at)
                self.want = want
                self.gesture_record = None
                how = await self.do(r["action"])
                at = phase(f"{k}.do", at)
                await asyncio.sleep(r.get("wait", 0.8))
                sent = await self.observed(want)
                at = phase(f"{k}.observed", at)
                after = await r["state"]()
                at = phase(f"{k}.stateAfter", at)
                steps = await self.steps_since(pos)
                at = phase(f"{k}.steps", at)
                label = r.get("label")
                # A row whose flow includes an agent's change names its steps (`expectSteps`, M6 C6.1b round 1).
                expect_steps = r["expectSteps"] if "expectSteps" in r else [] if label is None else [[label, self.WHO]]
                got_steps = [list(s) for s in steps]
                effect = bool(r["effect"](before, after, k))
                # D-61: an expectation of None is a refused entry: nothing may be sent.
                expected = [] if want is None else [{"command": want[0], "params": want[1]}]
                click = {"input": how, "expected": expected[0] if expected else None, "sent": sent,
                         **({"gesture": self.gesture_record} if self.gesture_record is not None else {}),
                         "effect": effect, "steps": got_steps, "expectedSteps": expect_steps,
                         "before": before, "after": after}
                exact = sent == expected
                if r.get("match"):
                    # A gesture's parameters come from the person's samples: the spec's statement is a predicate
                    # (the command, and its parameters derived from the press and release; design notes 3-5).
                    exact = (len(sent) == 1 and want is not None and sent[0].get("command") == want[0]
                             and bool(r["match"](sent[0].get("params") or {}, before)))
                    click["match"] = exact
                if r.get("sentMatch"):
                    # A gesture that sends several commands (the Zoom tool's rectangle, F-83 item 1): a predicate over
                    # all of them.
                    exact = bool(r["sentMatch"](sent, before))
                    click["match"] = exact
                if self.WHO == "agent" and not r.get("match") and r["action"][0] not in ("key", "gesture"):
                    click["declared"] = self.declared
                    exact = exact and self.declared == (expected[0] if expected else None)
                    self.shown_after = None
                    shown = await self.shows(r, after)
                    click["shown"] = shown
                    click["shownAfter"] = self.shown_after
                    exact = exact and shown is not False
                ok = exact and effect and got_steps == expect_steps
                click["ok"] = ok
                rec["clicks"].append(click)
                ok_all = ok_all and ok
            total = time.monotonic() - began
            # A row's own bound (seconds): a row that passes only after a long wait is a regression to see, not time
            # to absorb (the playback rows: playStop took 18.5 s on Windows CI, then 385 s and 507 s after E-82).
            bound = r.get("bound")
            if bound is not None and total > bound:
                ok_all = False
                rec["boundExceeded"] = {"seconds": round(total, 1), "bound": bound}
            rec["ok"] = ok_all
            if total > 30.0:
                t0 = time.monotonic()
                await e2e.run_cmd(self.s, "app.info.get", {})
                print(f"note D-39 {name}: {total:.1f} s; phases {phases}; a trivial read now answers in "
                      f"{time.monotonic() - t0:.2f} s", flush=True)
            self.run.check(ok_all, f"D-39 {name}: {self.CLAIM} ({r['spec']})",
                           [{k: c[k] for k in ("expected", "sent", "effect", "steps", "expectedSteps")} for c in rec["clicks"]]
                           + ([{"boundExceeded": rec["boundExceeded"], "phases": phases}] if "boundExceeded" in rec else []))
            if r.get("after"):
                await r["after"]()
        except Exception as ex:  # noqa: BLE001 - the row fails with its text, the table goes on
            rec["ok"] = False
            rec["error"] = repr(ex)
            self.run.check(False, f"D-39 {name}: ran", repr(ex))
            await self.after_failure()
        rec["disabledTarget"] = r.get("disabled")
        self.rows.append(rec)
        self.run.save("rows.json", self.rows)

    # The OS form's hooks: real input, the page's IPC requests observed.
    WHO = "user"
    CLAIM = "the window sends exactly the command, changes the state and makes the spec's undo steps"

    async def shows(self, r: dict, after) -> bool | None:
        """In the MCP form: whether the window's tree shows the state after the call (None: nothing to show)."""
        return None

    async def settle_dialogs(self) -> None:
        # A dialog a row before left open (a refusal's message box) would hold every later command.
        for _ in range(3):
            if not self.cdp.js("!!document.querySelector('[role=alertdialog],[role=dialog][data-tt-id]:not([data-tt-id=startScreen])')"):
                break
            key(0x1B)
            await asyncio.sleep(0.3)

    async def mark(self) -> None:
        self.clear()

    #: References the page sends as reads (M5 C5.1b): `timeline.view.set {}` answers the Timeline's view (SI-210), which
    #: the Timeline panel reads after every change; no person's action.
    PAGE_READS = (("timeline.view.set", {}),)

    async def observed(self, want) -> list:
        if self.gesture_record is not None:
            return self.gesture_commands()
        wanted = want[0] if want else None
        read = lambda c: (c.get("command"), c.get("params") or {}) in self.PAGE_READS  # noqa: E731
        return [c for c in self.recorded() if not read(c)
                and (self.kinds.get(c.get("command")) != "query" or c.get("command") == wanted)]

    gesture_record = None
    #: The commands that choose a tool: not the gesture's (the person chose the tool before; an agent's `pointer` names it).
    TOOL_CHOICE = ("tool.active.set", "anim.tool.set")

    def gesture_commands(self) -> list:
        rec = self.gesture_record or {}
        return [{"command": c.get("commandId"), "params": c.get("params") or {}} for c in rec.get("commands") or []
                if c.get("commandId") not in self.TOOL_CHOICE]

    async def after_failure(self) -> None:
        with contextlib.suppress(Exception):
            key(0x1B)
            key(0x1B)

    async def disabled_checks(self) -> None:
        """After the project is closed (`project.none` refuses every control of the table): each is disabled or gone,
        a real click on it sends nothing and changes nothing; each native menu item is disabled in the menu and in the
        window tree (D-38)."""
        # A wait for the state (D-45), bounded, as the MCP form's: every target gone or disabled in the window's tree
        # (the window re-reads the availability after the close), then each is judged.
        async def read_tree() -> dict:
            answer = await e2e.call(self.s, "inspect_ui", {"target": "window", "depth": 32})
            return (answer.get("result") or answer).get("root") or {}

        targets = [r.get("disabledTarget") for r in self.rows if r.get("disabledTarget")]

        def settled(t: dict) -> bool:
            for target in targets:
                n = McpTable.menu_node(t, target[1]) if target[0] == "menu" else McpTable.node(t, target[1])
                if n is not None and n.get("enabled") is not False:
                    return False
            return True

        tree = await read_tree()
        start = time.monotonic()
        while not settled(tree) and time.monotonic() - start < 20.0:
            await asyncio.sleep(0.25)
            tree = await read_tree()
        bar = next((c for c in tree.get("children") or [] if c.get("id") == "menuBar"), {})

        def menu_node(path):
            node = bar
            for label in path:
                node = next((c for c in node.get("children") or []
                             if (c.get("label") or "").rstrip("….").strip() == label), None)
                if not node:
                    return None
            return node

        seen = set()
        for rec in self.rows:
            target = rec.get("disabledTarget")
            if not target or json.dumps(target) in seen:
                continue
            seen.add(json.dumps(target))
            out = {"target": target}
            if target[0] == "menu":
                out["nativeEnabled"] = native_enabled(target[1])
                node = menu_node(target[1])
                out["treeEnabled"] = node.get("enabled") if node else None
                ok = out["nativeEnabled"] is False and out["treeEnabled"] is False
            else:
                r = self.rect(target[1])
                out["control"] = r
                if not r or r.get("hidden"):
                    ok = True
                    out["note"] = "gone with the project"
                else:
                    self.clear()
                    before = await self.cmd("app.state.get")
                    with contextlib.suppress(RuntimeError):
                        self.click(target[1])
                    await asyncio.sleep(0.4)
                    sent = [c for c in self.recorded() if self.kinds.get(c.get("command")) != "query"]
                    out["sent"] = sent
                    out["unchanged"] = before == await self.cmd("app.state.get")
                    ok = r.get("disabled") is True and not sent and out["unchanged"]
            out["ok"] = ok
            rec["disabled"] = out
            self.run.check(ok, f"D-39 {rec['name']}: disabled while the precheck refuses (no project, 01 §1.3 lines 71-75)", out)
        self.run.save("rows.json", self.rows)


# The table's own row runners: a probe that replaces them runs a chosen subset of the rows, for which the coverage check
# at the end (D-59 item 2) does not apply.
_OWN_TABLE_ROW = Table.row


class McpTable(Table):
    """The CI form (ruling D-40): the attached MCP interface the other e2e scripts use. `inspect_ui` finds each control
    and reads the reference it declares (the command and the parameters its click sends: every control of the table
    declares them, and the menu bar's items carry the parameters a click runs, D-38); the row checks that reference
    against the spec's expectation, then invokes it through the application's command entry point (`key` with the
    item's shortcut where it has one), and observes the call in the activity record and its effect through document
    reads; after the call the window's tree must show the new state (an agent's change reflected). After the project is
    closed, every control is disabled or gone in the window's tree. Rows whose action is the operating system's own UI
    (a native file dialog) or a dialog only the native menu opens are named, with the reason, and run in the OS form."""

    WHO = "agent"
    CLAIM = "the window declares exactly the command, which changes the state and makes the spec's undo steps"

    def __init__(self, *a, **k):
        super().__init__(*a, **k)
        self.seq = 0
        self.declared = None

    async def tree(self) -> dict:
        answer = await e2e.call(self.s, "inspect_ui", {"target": "window", "depth": 32})
        return (answer.get("result") or answer).get("root") or {}

    @staticmethod
    def node(tree: dict, ident: str):
        stack = [tree]
        while stack:
            n = stack.pop()
            if n.get("id") == ident:
                return n
            stack.extend(n.get("children") or [])
        return None

    @staticmethod
    def menu_node(tree: dict, path: list):
        node = next((c for c in tree.get("children") or [] if c.get("id") == "menuBar"), {})
        for label in path:
            node = next((c for c in node.get("children") or [] if (c.get("label") or "").rstrip("\u2026.").strip() == label), None)
            if not node:
                return None
        return node

    async def settle_dialogs(self) -> None:
        return None

    async def after_failure(self) -> None:
        return None

    async def shows(self, r: dict, after) -> bool | None:
        """The window shows the state the call made: a toggle's pressed state, a list's value, the tools palette's
        pressed tool, the view's type (the agent's change reflected, C43B-R1S-09). Rows without a shown state: None."""
        show = r.get("shows")
        if not show:
            return None
        # A wait for a state, not a duration (ruling D-45): the window reports its tree after it has rendered the
        # kernel's event, and the row waits until the tree shows the state. The bound only guards a hang: 3 s was a
        # duration a macOS runner exceeded once (run 43867592907, tools palette › editTexture: command, effect and
        # steps right, the pressed state not yet reported), so a state never shown fails after 20 s. How long the
        # state took and the tree's rendered event numbers are recorded with the row.
        start = time.monotonic()
        seqs = []
        while True:
            await asyncio.sleep(0.25)
            answer = await e2e.call(self.s, "inspect_ui", {"target": "window", "depth": 32})
            res = answer.get("result") or answer
            seqs.append(res.get("renderedSeq"))
            n = self.node(res.get("root") or {}, show[0])
            if n is not None and show[1](n, after):
                self.shown_after = {"seconds": round(time.monotonic() - start, 2), "renderedSeq": seqs[-3:]}
                return True
            if time.monotonic() - start > 20.0:
                self.shown_after = {"seconds": None, "renderedSeq": seqs[-5:]}
                return False

    async def activity(self) -> list:
        res = (await e2e.run_cmd(self.s, "agent.activity.list", {"limit": 50})).get("result")
        return res if isinstance(res, list) else (res or {}).get("entries") or []

    async def mark(self) -> None:
        self.seq = max([e.get("seq", 0) for e in await self.activity()] or [0])

    async def observed(self, want) -> list:
        """The calls this row's action made, from the activity record (the declared reference's, or the key's)."""
        if self.gesture_record is not None:
            return self.gesture_commands()
        out = []
        for e in sorted(await self.activity(), key=lambda e: e.get("seq", 0)):
            if e.get("seq", 0) <= self.seq or e.get("tool") not in ("run_command", "key"):
                continue
            # A key whose command refused (`command.disabled`) sent nothing (C41-R2-09).
            if e.get("tool") == "key" and e.get("status") == "error":
                continue
            if self.kinds.get(e.get("commandId")) == "query" and e.get("commandId") != (want[0] if want else None):
                continue
            out.append({"command": e.get("commandId"), "params": e.get("params") or {}})
        return out

    async def do(self, action) -> str:
        kind = action[0]
        tree = await self.tree()
        if kind == "dom":
            n = self.node(tree, action[1])
            if not n:
                raise RuntimeError(f"control absent from the window's tree: {action[1]}")
            if n.get("enabled") is False:
                raise RuntimeError(f"control disabled in the window's tree: {action[1]}")
            ref = n.get("command") or {}
            self.declared = {"command": ref.get("commandId"), "params": ref.get("params") or {}}
        elif kind == "menu":
            # The menu (and the tree that carries it) refreshes after the events that change availability, a moment
            # after the setup's commands answered: the item is read again until it shows enabled (a wait for a state,
            # ruling D-45; the 20 s bound only guards a hang).
            n = self.menu_node(tree, action[1])
            start = time.monotonic()
            while not (n and n.get("enabled") is True) and time.monotonic() - start < 20.0:
                await asyncio.sleep(0.25)
                n = self.menu_node(await self.tree(), action[1])
            if not n:
                raise RuntimeError(f"menu item absent from the window's tree: {action[1]}")
            if n.get("enabled") is False:
                raise RuntimeError(f"menu item disabled in the window's tree: {action[1]}")
            ref = n.get("command") or {}
            self.declared = {"command": ref.get("commandId"), "params": ref.get("params") or {}}
            if n.get("shortcut") and self.declared == {"command": self.want[0], "params": self.want[1]}:
                env = await e2e.call(self.s, "key", {"keys": n["shortcut"]})
                return f"the menu item's shortcut {n['shortcut']} through `key` ({env.get('status')})"
        elif kind == "select":
            # C43B-R2-03: every option of a list is a child node with its label, selected state and the reference
            # choosing it sends; the row checks that declared reference against the spec's expectation.
            n = self.node(tree, action[1])
            if not n or n.get("enabled") is False:
                raise RuntimeError(f"list absent or disabled in the window's tree: {action[1]}")
            o = next((c for c in n.get("children") or [] if c.get("role") == "option" and c.get("value") == action[2]), None)
            if not o:
                raise RuntimeError(f"option {action[2]!r} absent from the list's node: {action[1]}")
            ref = o.get("command") or {}
            self.declared = {"command": ref.get("commandId"), "params": ref.get("params") or {}}
        elif kind == "context" and action[2].startswith(("timeline.", "xsheet.")):
            # M5 ruling E-48: the Timeline's context menus through the keyboard path an agent has, the `key` tool's
            # Shift+F10 on the surface (11 §7.6; D-66 item 3). A keyboard-opened menu acts on the current cell, so the
            # current cell is set to the row and frame the OS form clicks, then put back once the menu's item has been
            # read; the item's live reference (the clicked row's ids, the kernel's completed toggle state) is read from
            # the window's tree and run, as the other MCP rows run what their control declares.
            app = await e2e.run_cmd(self.s, "app.state.get", {})
            was = (app.get("result") or {}) if isinstance(app, dict) else {}
            where = action[3] if len(action) > 3 else None
            sheet = action[2].startswith("xsheet.")
            if where and sheet and "elementId" in where:
                # The Exposure Sheet (M5 C5.2b): the current cell is the clicked cell (its element and frame), and the
                # sheet shows it (its frame column's value) before the key: a wait for a state (D-45).
                await e2e.run_cmd(self.s, "xsheet.currentCell.set", {"elementId": where["elementId"],
                                                                       "frame": where["frame"]})
                want = f"{where['elementId']}@{where['frame']}"
                start = time.monotonic()
                while time.monotonic() - start < 20.0:
                    if (self.node(await self.tree(), "xsheet.frames") or {}).get("value") == want:
                        break
                    await asyncio.sleep(0.2)
            elif where and sheet:
                # The sheet's empty area: an element with no column made current (the keyboard opens the area's menu).
                await e2e.run_cmd(self.s, "app.context.set", {"elementId": where["current"], "frame": 1})
            elif where:
                view = (await e2e.run_cmd(self.s, "timeline.view.set", {})).get("result") or {}
                z = TL_LAYOUT["zoomLevels"][min(int(view.get("zoomLevel", 6)), len(TL_LAYOUT["zoomLevels"]) - 1)]
                frame = int(view.get("firstFrame", 1)) + int(where["x"] // max(1, z["cellWidth"])) * max(
                    1, z.get("framesPerCell", 1))
                row_of = where.get("y_of", "")
                if row_of.startswith("timeline.row."):
                    await e2e.run_cmd(self.s, "xsheet.currentCell.set",
                                      {"elementId": row_of[len("timeline.row."):], "frame": frame})
                else:
                    await e2e.run_cmd(self.s, "timeline.currentFrame.set", {"frame": frame})
            # The menu is built from the rows the window has read: wait until it has read them at the document's present
            # revision (the setup's changes; a wait for a state, D-45: the menu opened at once once named a key the
            # window had not read yet).
            rev = (await e2e.run_cmd(self.s, "doc.state.get", {})).get("documentRev") or 0
            start = time.monotonic()
            while time.monotonic() - start < 20.0:
                shown_rev = (self.node(await self.tree(), "xsheet.grid" if sheet else "timeline.tracks") or {}).get(
                    "value")
                if str(shown_rev).isdigit() and int(shown_rev) >= int(rev):
                    break
                await asyncio.sleep(0.2)
            pressed = await e2e.call(self.s, "key", {"keys": "shift+F10", "view": action[1]})
            # The item is shown enabled once its availability has answered. The window tree marks a disabled control
            # `enabled: false` and leaves the field out for an enabled one: waiting for `enabled: true` waited the whole
            # bound at every row (46 minutes of the Windows `desktop gui` job in run 45400525009, past its 65).
            n = self.node(await self.tree(), action[2])
            start = time.monotonic()
            while not (n and n.get("enabled") is not False) and time.monotonic() - start < 20.0:
                await asyncio.sleep(0.25)
                n = self.node(await self.tree(), action[2])
            if where:
                element = (was.get("element") or {}).get("id") if isinstance(was.get("element"), dict) else None
                if element and was.get("frame"):
                    await e2e.run_cmd(self.s, "xsheet.currentCell.set", {"elementId": element, "frame": was["frame"]})
                elif was.get("frame"):
                    await e2e.run_cmd(self.s, "timeline.currentFrame.set", {"frame": was["frame"]})
            if not n:
                # The key's answer in full (its code and details: run 45471231219 named only the status).
                err = pressed.get("error") or {}
                raise RuntimeError(f"menu item absent from the window's tree after Shift+F10 "
                                   f"({pressed.get('status')} {err.get('code')}: {err.get('message')} "
                                   f"{json.dumps(err.get('details'))[:300]}): {action[2]}")
            if n.get("enabled") is False:
                raise RuntimeError(f"menu item disabled in the window's tree: {action[2]}")
            ref = n.get("command") or {}
            self.declared = {"command": ref.get("commandId"), "params": ref.get("params") or {}}
            # The harness's own calls (the current cell set and put back, the key) are not the row's: the record of
            # what the row sends starts after them.
            await self.mark()
        elif kind == "context" and action[2].startswith(("colour.contextMenu.", "drawingView.drawingMenu.fillMapping.",
                                                          "soundEditor.contextMenu.")):
            # M7 C7.1b: the Colour panel's menu through the keyboard path an agent has (E-48), the `key` tool's
            # Shift+F10 on the panel; the menu acts on the current colour, palette and style, so nothing is set first.
            # The canvas's Fill Mapping items too: they name the object the Edit Texture tool selected, which only the
            # open menu knows (the parity manifest's static reference has none: run 49475062052, both systems).
            # The item's live reference is read from the window's tree once its availability has answered.
            pressed = await e2e.call(self.s, "key", {"keys": "shift+F10", "view": action[1]})
            n = self.node(await self.tree(), action[2])
            start = time.monotonic()
            while not (n and n.get("enabled") is not False) and time.monotonic() - start < 20.0:
                await asyncio.sleep(0.25)
                n = self.node(await self.tree(), action[2])
            if not n:
                err = pressed.get("error") or {}
                raise RuntimeError(f"menu item absent from the window's tree after Shift+F10 "
                                   f"({pressed.get('status')} {err.get('code')}): {action[2]}")
            if n.get("enabled") is False:
                raise RuntimeError(f"menu item disabled in the window's tree: {action[2]}")
            ref = n.get("command") or {}
            self.declared = {"command": ref.get("commandId"), "params": ref.get("params") or {}}
            await self.mark()
        elif kind == "context":
            # An agent has no secondary click: the item is exercised through the reference the rendered menu declares
            # for it (the parity manifest's DOM row, collected from the same menu; design note 1 §9, plan §4.10).
            row = PARITY_DOM.get(action[2].split(".", 1)[1])
            if not row:
                raise RuntimeError(f"menu item absent from the parity manifest: {action[2]}")
            self.declared = {"command": row["commands"][0], "params": row.get("params") or {}}
        elif kind == "gesture":
            return await self.gesture(action)
        elif kind == "none":
            self.declared = None
            return "no input"
        elif kind == "key":
            # The agent's `key` tool: the one key dispatch a real key takes (11 §7.6).
            env = await e2e.call(self.s, "key", {"keys": action[2]})
            self.key_answer = env
            return f"the key tool ({env.get('status')}, {(env.get('error') or {}).get('code')})"
        else:
            raise RuntimeError("an action the MCP form does not perform")
        env = await e2e.run_cmd(self.s, self.declared["command"], self.declared["params"])
        return f"the declared reference through run_command ({env.get('status')})"

    async def input_gesture(self, view: str, tool: str, pts: list, mods: list, double: bool = False) -> str:
        """An agent's `pointer` gesture, played by the window showing the view (design note 2 §6); with `double`, the
        two clicks and the double click at the first point, as the window sends them (F-83 item 2)."""
        events = []
        if double:
            x, y = pts[0]
            for _ in range(2):
                events.append({"type": "down", "x": x, "y": y, "modifiers": mods})
                events.append({"type": "up", "x": x, "y": y, "modifiers": mods})
            events.append({"type": "doubleClick", "x": x, "y": y, "modifiers": mods})
        for i, (x, y) in enumerate([] if double else pts):
            ty = "down" if i == 0 else "up" if i == len(pts) - 1 else "move"
            events.append({"type": ty, "x": x, "y": y, "modifiers": mods})
        env = await e2e.call(self.s, "pointer", {"view": view, "tool": tool, "events": events})
        self.gesture_answer = env
        return f"an agent's pointer gesture played by the window ({env.get('status')})"

    async def disabled_checks(self) -> None:
        # A wait for the state (D-45), bounded: the window re-reads the availability after the close and reports its
        # tree a frame or two later. Run 45490862349 (Windows) judged one tree read 1.5 s after the close, before the
        # Timeline toolbar's Add and Show All had been asked again.
        targets = [r.get("disabledTarget") for r in self.rows if r.get("disabledTarget")]

        def settled(t: dict) -> bool:
            for target in targets:
                n = self.menu_node(t, target[1]) if target[0] == "menu" else self.node(t, target[1])
                if n is not None and n.get("enabled") is not False:
                    return False
            return True

        tree = await self.tree()
        start = time.monotonic()
        while not settled(tree) and time.monotonic() - start < 20.0:
            await asyncio.sleep(0.25)
            tree = await self.tree()
        seen = set()
        for rec in self.rows:
            target = rec.get("disabledTarget")
            if not target or json.dumps(target) in seen:
                continue
            seen.add(json.dumps(target))
            n = self.menu_node(tree, target[1]) if target[0] == "menu" else self.node(tree, target[1])
            out = {"target": target, "present": n is not None, "enabled": (n or {}).get("enabled")}
            ok = n is None or n.get("enabled") is False
            if n is None:
                out["note"] = "gone with the project"
            out["ok"] = ok
            rec["disabled"] = out
            self.run.check(ok, f"D-39 {rec['name']}: disabled in the window's tree while the precheck refuses (no project, 01 §1.3 lines 71-75)", out)
        self.run.save("rows.json", self.rows)


# ----- the rows --------------------------------------------------------------------------------------------------------

async def build_and_run(t: Table, only: set, share: str = "all") -> None:
    cmd = t.cmd
    await cmd("prefs.set", {"values": {"files.backups.count": 5}})
    await cmd("project.create", {"name": "D39", "onUnsaved": "fail"})
    project = t.work / "D39.animpkg"
    await cmd("project.saveAs", {"path": str(project), "onExists": "overwrite"})
    bob = ((await cmd("element.create", {"type": "drawing", "name": "Bob"})).get("elementIds") or [None])[0]
    await cmd("element.drawing.create", {"elementId": bob, "name": "1", "exposeFrom": 1, "exposeTo": 24})
    await cmd("app.context.set", {"elementId": bob, "frame": 1})
    await cmd("workspace.select", {"name": "Default"})
    for p in ("drawingView", "cameraView"):
        await cmd("window.panel.set", {"panelId": p, "visible": True})
    await asyncio.sleep(1.0)
    if not isinstance(t, McpTable):
        t.cdp = Cdp(CDP_PORT)
        t.cdp.record()
        t.clear()
        # The recorder sees the page's calls: one read-only call made by the page itself.
        t.cdp.js("window.__TAURI_INTERNALS__.invoke('run_command', {json: JSON.stringify({command: 'app.info.get', params: {}})}).then(() => true)")
        t.run.check(any(c.get("command") == "app.info.get" for c in t.recorded()), "the IPC recorder sees the page's commands", t.recorded())

    async def drawing():
        return await cmd("draw.drawing.get", {})

    def nodes_of(d):
        out = []

        def walk(ns):
            for n in ns or []:
                out.append(n)
                walk(n.get("children"))
        walk(d.get("nodes"))
        return out

    def strokes_of(d):
        return [s for n in nodes_of(d) for s in n.get("strokes") or []]

    def ids_in_order(d):
        return [s["id"] for s in strokes_of(d)] + [n["id"] for n in nodes_of(d)]

    async def clean():
        # The drawing back to empty and unlocked, whatever the row before left (each step tolerated when it has
        # nothing to do).
        await e2e.run_cmd(t.s, "draw.lock.set", {"locked": False})
        d = await drawing()
        ids = [n["id"] for n in d.get("nodes") or []]
        if ids:
            await e2e.run_cmd(t.s, "draw.object.delete", {"ids": ids})
        await cmd("draw.selection.set", {"by": "none"})

    async def rect(x, y, layer="new"):
        return await cmd("draw.rectangle.add", {"from": {"x": x - 40, "y": y - 30}, "to": {"x": x + 40, "y": y + 30}, "layer": layer})

    async def select_all():
        await cmd("draw.selection.set", {"by": "all"})

    def setup(*steps):
        async def run():
            await clean()
            for s in steps:
                await s()
        return run

    def changed(before, after, _k):
        return before != after

    async def focus_view(view):
        await cmd("window.panel.set", {"panelId": view, "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": view})

    rows: list = []

    # 1. The Drawing menu (02 §4.4 lines 293-296; the commands' rows and labels in 02 §13.5).
    def menu_row(label, command, params, spec_label, steps, effect, path=None, item=None):
        rows.append({"name": f"Drawing › {label}", "spec": f"{spec_line(command)} (label \"{spec_label}\"); 02 §4.4 lines 293-296",
                     "action": ("menu", path or ["Drawing", label]), "expect": (command, params), "label": spec_label,
                     "setup": setup(*steps), "state": drawing, "effect": effect, "disabled": ("menu", path or ["Drawing", label])})
        if item:
            # C4.4a (design note 1 §9): the Drawing view's context menu sends the main menu's command (02 §4.4 line 296).
            rows.append({"name": f"Drawing view context menu › {label}",
                         "spec": f"{spec_line(command)} (label \"{spec_label}\"); 02 §4.4 lines 291-296",
                         "action": ("context", "drawingView.canvas", f"drawingView.drawingMenu.{item}"),
                         "expect": (command, params), "label": spec_label,
                         "setup": setup(lambda: focus_view("drawingView"), *steps), "state": drawing, "effect": effect,
                         "disabled": None})

    two = [lambda: rect(-150, 0), lambda: rect(150, 0), select_all]
    layers = lambda d: [n for n in nodes_of(d) if n.get("type") == "layer" and n.get("strokes")]  # noqa: E731
    menu_row("Flatten", "draw.flatten.apply", {}, "Flatten Drawing", two, lambda b, a, k: len(layers(a)) < len(layers(b)), item="flatten")
    menu_row("Optimize", "draw.optimize.apply", {}, "Optimize Drawing", two, lambda b, a, k: len(layers(a)) < len(layers(b)), item="optimize")

    async def wobbly():
        pts = [{"x": -200 + 10 * i, "y": (i % 2) * 0.2} for i in range(40)]
        await cmd("draw.stroke.add", {"kind": "pencil", "points": pts, "fit": False, "layer": "new"})
    anchors = lambda d: sum(len(s.get("bezier") or []) for s in strokes_of(d))  # noqa: E731
    menu_row("Smooth", "draw.smooth.apply", {}, "Smooth Selection", [wobbly, select_all], lambda b, a, k: anchors(a) < anchors(b), item="smooth")
    kinds = lambda d: sorted(s.get("kind") for s in strokes_of(d))  # noqa: E731
    menu_row("Convert Lines to Brush", "draw.linesToBrush.apply", {}, "Convert Lines to Brush",
             [lambda: rect(0, 0), select_all], lambda b, a, k: "brush" in kinds(a) and "brush" not in kinds(b), item="linesToBrush")

    async def text():
        await cmd("draw.text.add", {"position": {"x": -60, "y": 0}, "text": "Ab"})
    menu_row("Break Text Apart", "draw.breakApart.apply", {}, "Break Text Apart", [text, select_all],
             lambda b, a, k: any(n.get("type") == "text" for n in nodes_of(b)) and not any(n.get("type") == "text" for n in nodes_of(a)), item="breakApart")

    async def brush():
        await cmd("draw.stroke.add", {"kind": "brush", "points": [{"x": -100, "y": 0}, {"x": 0, "y": 40}, {"x": 100, "y": 0}], "layer": "new"})
    menu_row("Extract Centre Line", "draw.centreLine.apply", {}, "Extract Centre Line", [brush, select_all],
             lambda b, a, k: "pencil" in kinds(a) and "pencil" not in kinds(b), item="centreLine")

    async def select_first():
        d = await drawing()
        await cmd("draw.selection.set", {"by": "ids", "ids": [strokes_of(d)[0]["id"]]})

    async def select_last():
        d = await drawing()
        await cmd("draw.selection.set", {"by": "ids", "ids": [strokes_of(d)[-1]["id"]]})
    order = lambda b, a, k: ids_in_order(a) != ids_in_order(b)  # noqa: E731
    for label, to, sel in (("Bring to Front", "front", select_first), ("Bring Forward", "forward", select_first),
                           ("Send Backward", "backward", select_last), ("Send to Back", "back", select_last)):
        menu_row(label, "draw.arrange.apply", {"to": to}, label, [lambda: rect(-30, 0), lambda: rect(30, 10), sel], order,
                 path=["Drawing", "Arrange", label], item=f"arrange.{to}")
    geometry = lambda b, a, k: [s.get("bezier") for s in strokes_of(a)] != [s.get("bezier") for s in strokes_of(b)]  # noqa: E731
    one = [lambda: rect(120, 60), select_all]
    menu_row("Flip Horizontal", "draw.flip.apply", {"axis": "horizontal"}, "Flip Horizontal", one, geometry, item="flip.horizontal")
    menu_row("Flip Vertical", "draw.flip.apply", {"axis": "vertical"}, "Flip Vertical", one, geometry, item="flip.vertical")
    menu_row("Rotate 90° CW", "draw.rotate.apply", {"by": "90cw"}, "Rotate 90° CW", one, geometry, item="rotate.90cw")
    menu_row("Rotate 90° CCW", "draw.rotate.apply", {"by": "90ccw"}, "Rotate 90° CCW", one, geometry, item="rotate.90ccw")
    menu_row("Rotate 180°", "draw.rotate.apply", {"by": "180"}, "Rotate 180°", one, geometry, item="rotate.180")
    groups = lambda d: [n for n in nodes_of(d) if n.get("type") == "group"]  # noqa: E731
    menu_row("Group", "draw.group.create", {}, "Group Selection", two, lambda b, a, k: len(groups(a)) == len(groups(b)) + 1, item="group")

    async def grouped():
        d = await drawing()
        g = await cmd("draw.group.create", {"ids": [s["id"] for s in strokes_of(d)]})
        # The group itself selected (a person's click on it; `by: all` selects its strokes, not the group).
        await cmd("draw.selection.set", {"by": "ids", "ids": [g["groupId"]]})
    menu_row("Ungroup", "draw.group.delete", {}, "Ungroup Selection", two + [grouped],
             lambda b, a, k: len(groups(a)) == len(groups(b)) - 1, item="ungroup")
    menu_row("Delete Objects", "draw.object.delete", {}, "Delete Object", one, lambda b, a, k: len(strokes_of(a)) < len(strokes_of(b)))
    menu_row("Lock Drawing", "draw.lock.set", {"locked": True}, "Lock Drawing", [lambda: rect(0, 0)],
             lambda b, a, k: a.get("locked") is True and b.get("locked") is not True)

    async def locked():
        await rect(0, 0)
        await cmd("draw.lock.set", {"locked": True})
    rows.append({"name": "Drawing › Unlock Drawing", "spec": f"{spec_line('draw.lock.set')} (label \"Unlock Drawing\")",
                 "action": ("menu", ["Drawing", "Unlock Drawing"]), "expect": ("draw.lock.set", {"locked": False}),
                 "label": "Unlock Drawing", "setup": setup(locked), "state": drawing,
                 "effect": lambda b, a, k: b.get("locked") is True and a.get("locked") is False,
                 "disabled": ("menu", ["Drawing", "Unlock Drawing"])})

    # 2. Edit › Cut Special (01 §12 line 1099): the cells of the selection with the timeline edit options.
    async def drawing_cell():
        # Working in the Drawing view: the edit context is the focused panel's (01 §6.4).
        await focus_view("drawingView")
        await rect(0, 0)
        await select_all()
        sel = await cmd("draw.selection.get", {})
        await cmd("edit.selection.set", {"context": "drawing", "ids": sel.get("selectedIds") or sel.get("ids") or []})
    rows.append({"name": "Edit › Cut Special", "spec": f"{spec_line('edit.cutSpecial')} (label \"Cut Special\")",
                 "action": ("menu", ["Edit", "Cut Special"]), "expect": ("edit.cutSpecial", {}), "label": "Cut Special",
                 "setup": setup(drawing_cell), "state": drawing, "effect": changed, "disabled": ("menu", ["Edit", "Cut Special"])})

    # 3. File › Project Info, Check Project; Help › About: each a dialog showing its query's answer (no undo step).
    async def dialog_text():
        return t.cdp.js("Array.from(document.querySelectorAll('[role=dialog]')).map(d => d.getAttribute('data-tt-id') + ':' + d.textContent).join('|')") or ""

    async def close_dialogs():
        if isinstance(t, McpTable):
            return
        for _ in range(2):
            key(0x1B)
            await asyncio.sleep(0.2)

    async def answers():
        """In the MCP form: the activity record's calls (the query's answer stands for the dialog that shows it)."""
        return [(e.get("seq"), e.get("commandId"), e.get("status")) for e in await t.activity()]
    for label, command, dlg, path in (("Project Info", "project.info.get", "projectInfo", ["File", "Project Info"]),
                                      ("Check Project", "doc.validate", "checkProject", ["File", "Check Project"]),
                                      ("About Toontown", "app.info.get", "about", ["Help", "About Toontown"])):
        if isinstance(t, McpTable):
            state, effect = answers, (lambda c: lambda b, a, k: any(x[1] == c and x[2] == "ok" for x in a if x not in b))(command)
        else:
            state, effect = dialog_text, (lambda d: lambda b, a, k: (d + ":") in a and len(a) > len(d) + 1)(dlg)
        rows.append({"name": f"{path[0]} › {label}", "spec": f"{spec_line(command)}; 01 §12.2",
                     "action": ("menu", path), "expect": (command, {}), "label": None, "setup": None, "state": state,
                     "effect": effect, "after": close_dialogs, "disabled": ("menu", path) if command != "app.info.get" else None})

    # 4. The main toolbar's toggles and group items (01 §5.7; 02 §10), each toggle clicked twice.
    async def aids():
        return await cmd("drawAid.state.get", {})

    def toggle_row(ident, command, field, read, spec):
        rows.append({"name": f"main toolbar › {ident}", "spec": f"{spec_line(command)}; {spec}", "action": ("dom", f"mainToolbar.{ident}"),
                     "expect": lambda b: (command, {field: not read(b)}), "label": None, "setup": None, "state": aids, "toggle": True,
                     "effect": lambda b, a, k: read(a) == (not read(b)), "disabled": ("dom", f"mainToolbar.{ident}"),
                     "shows": (f"mainToolbar.{ident}", lambda n, a: n.get("checked") == read(a))})
    toggle_row("drawAid.grid.set", "drawAid.grid.set", "visible", lambda s: s["grid"]["visible"], "01 §5.7 lines 451-456 (Grid on/off)")
    toggle_row("gridOverlay", "drawAid.grid.set", "overlay", lambda s: s["grid"]["overlay"], "01 §5.7 line 451 (grid overlay)")
    toggle_row("drawAid.onionSkin.set", "drawAid.onionSkin.set", "enabled", lambda s: s["onionSkin"]["enabled"], "01 §5.7 line 452 (onion skin on/off)")
    toggle_row("drawAid.autoLightTable.set", "drawAid.autoLightTable.set", "enabled", lambda s: s["autoLightTable"], "01 §5.7 line 453 (auto light table)")
    # C43B-R2-03: one row per option of each list (01 §5.7 lines 457-458: group items list their members), each choosing
    # that option by its declared reference; the options in an order where each differs from the one chosen before it
    # (choosing the chosen option sends nothing), starting after the state's own.
    start = await aids()

    def rotated(values, current):
        i = values.index(current) if current in values else -1
        return values[i + 1:] + values[:i + 1]

    def option_row(ident, label, value, command, params, read, spec):
        shown = str(value)
        rows.append({"name": f"main toolbar › {label} › {shown}", "spec": f"{spec_line(command)}; {spec}",
                     "action": ("select", f"mainToolbar.{ident}", shown),
                     "expect": (command, params), "label": None, "setup": None, "state": aids,
                     "effect": lambda b, a, k: read(a) == value,
                     "disabled": ("dom", f"mainToolbar.{ident}"),
                     "shows": (f"mainToolbar.{ident}", lambda n, a: n.get("value") == shown and any(
                         c.get("value") == shown and c.get("selected") is True for c in n.get("children") or []))})

    for value in rotated(["normal", "field12", "field16"], start["grid"]["type"]):
        option_row("gridType", "Grid type", value, "drawAid.grid.set", {"type": value}, lambda s: s["grid"]["type"],
                   "01 §5.7 lines 457-458 (group items list their members)")
    for ident, label, field in (("onionSkinPrevious", "Previous drawings", "previous"), ("onionSkinNext", "Next drawings", "next")):
        for value in rotated([0, 1, 2, 3], start["onionSkin"][field]):
            option_row(ident, label, value, "drawAid.onionSkin.set", {field: value},
                       (lambda f: lambda s: s["onionSkin"][f])(field), "01 §5.7 lines 452, 457-458")

    # 5. The view chrome of both views (02 §10): every aid, symmetry, the type buttons.
    flag = lambda v: v is True  # noqa: E731
    readers = {
        "grid": ("visible", lambda s: s["grid"]["visible"]),
        "onionSkin": ("enabled", lambda s: s["onionSkin"]["enabled"]),
        "onionOutline": ("outline", lambda s: s["onionSkinStyle"]["outline"]),
        "autoLightTable": ("enabled", lambda s: flag(s["autoLightTable"])),
        "strokes": ("visible", lambda s: flag(s["strokes"])),
        "currentOnTop": ("enabled", lambda s: flag(s["currentOnTop"])),
        "boxHighlighting": ("boxHighlighting", lambda s: s["selectionDisplay"]["boxHighlighting"]),
        "outlineOnSelection": ("outlineOnSelection", lambda s: s["selectionDisplay"]["outlineOnSelection"]),
        "keepSelectionVisible": ("keepSelectionVisible", lambda s: s["selectionDisplay"]["keepSelectionVisible"]),
        "sceneBackground": ("useSceneColour", lambda s: s["background"]["useSceneColour"]),
    }
    commands = {"grid": "drawAid.grid.set", "onionSkin": "drawAid.onionSkin.set", "onionOutline": "drawAid.onionSkinStyle.set",
                "autoLightTable": "drawAid.autoLightTable.set", "strokes": "drawAid.strokes.set", "currentOnTop": "drawAid.currentOnTop.set",
                "boxHighlighting": "drawAid.selectionDisplay.set", "outlineOnSelection": "drawAid.selectionDisplay.set",
                "keepSelectionVisible": "drawAid.selectionDisplay.set", "sceneBackground": "drawAid.background.set"}
    for view in ("drawingView", "cameraView"):
        async def into(view=view):
            await focus_view(view)
        for aid, (field, read) in readers.items():
            rows.append({"name": f"{view} chrome › {aid}", "spec": f"{spec_line(commands[aid])}; 02 §10",
                         "action": ("dom", f"{view}.aid.{aid}"),
                         "expect": (lambda c, f, r: lambda b: (c, {f: not r(b)}))(commands[aid], field, read),
                         "label": None, "setup": into, "state": aids, "toggle": True,
                         "effect": (lambda r: lambda b, a, k: r(a) == (not r(b)))(read), "disabled": ("dom", f"{view}.aid.{aid}"),
                         "shows": (f"{view}.aid.{aid}", (lambda r: lambda n, a: n.get("checked") == r(a))(read))})
        rows.append({"name": f"{view} chrome › lightTableShade", "spec": f"{spec_line('drawAid.lightTableShade.set')}; 02 §10",
                     "action": ("dom", f"{view}.aid.lightTableShade"),
                     "expect": lambda b: ("drawAid.lightTableShade.set", {"auto": not b["lightTableShade"]["auto"], "static": not b["lightTableShade"]["auto"]}),
                     "label": None, "setup": into, "state": aids, "toggle": True,
                     "effect": lambda b, a, k: a["lightTableShade"]["auto"] == (not b["lightTableShade"]["auto"]),
                     "disabled": ("dom", f"{view}.aid.lightTableShade")})
        for aid, direction in (("onionPrevious", "previous"), ("onionNext", "next")):
            rows.append({"name": f"{view} chrome › {aid}", "spec": f"{spec_line('drawAid.onionSkinCycle.run')}; 02 §10",
                         "action": ("dom", f"{view}.aid.{aid}"), "expect": ("drawAid.onionSkinCycle.run", {"direction": direction}),
                         "label": None, "setup": into, "state": aids,
                         "effect": (lambda f: lambda b, a, k: a["onionSkin"][f] != b["onionSkin"][f])(direction),
                         "disabled": ("dom", f"{view}.aid.{aid}")})

        # The static light table's interim controls left the Drawing view (M5 ruling E-57): the panel is the
        # Exposure Sheet's, and its rows are the sheet's.
        async def symmetry():
            s = await cmd("tool.settings.get", {})
            return (s.get("symmetry") or {}).get("mode")
        rows.append({"name": f"{view} chrome › symmetry", "spec": f"{spec_line('tool.symmetry.set')}; 02 §6.2",
                     "action": ("dom", f"{view}.symmetry"),
                     "expect": lambda b: ("tool.symmetry.set", {"mode": "mirror" if b == "none" else "none"}),
                     "label": None, "setup": into, "state": symmetry, "toggle": True,
                     "effect": lambda b, a, k: a == ("mirror" if b == "none" else "none"), "disabled": ("dom", f"{view}.symmetry"),
                     "shows": (f"{view}.symmetry", lambda n, a: n.get("checked") == (a != "none"))})

        async def types(view=view):
            listed = await cmd("view.list", {})
            vs = listed if isinstance(listed, list) else listed.get("views") or []
            return next((v.get("type") for v in vs if v.get("viewId") == view), None)
        own = "drawing" if view == "drawingView" else "camera"
        other = "camera" if own == "drawing" else "drawing"
        for ty in (other, own):
            rows.append({"name": f"{view} toolbar › type {ty}", "spec": f"{spec_line('view.type.set')}; 01 §5.3",
                         "action": ("dom", f"{view}.type.{ty}"), "expect": ("view.type.set", {"viewId": view, "type": ty}),
                         "label": None, "setup": into, "state": types, "effect": (lambda x: lambda b, a, k: a == x)(ty),
                         "disabled": ("dom", f"{view}.type.{ty}"),
                         "shows": (f"{view}.type.{ty}", lambda n, a: n.get("checked") is True)})

        # M6 C6.1b: the slot switch (05 §3.1 lines 306-308): the other slot of the window, shown on the button.
        async def slot(view=view):
            return (await cmd("anim.view.get", {"viewId": view})).get("slot")
        rows.append({"name": f"{view} chrome › slot", "spec": f"{spec_line('anim.view.slot.select')}; 05 §3.1",
                     "action": ("dom", f"{view}.slot"), "expect": ("anim.view.slot.select", {"viewId": view}),
                     "label": None, "setup": into, "state": slot,
                     "effect": lambda b, a, k: a != b and a in ("A", "B"), "disabled": ("dom", f"{view}.slot"),
                     "shows": (f"{view}.slot", lambda n, a: n.get("value") == a), "family": "scene"})

    # 6. The Drawing tools palette: each tool (02 §1.3, §7).
    async def active_tool():
        return (await cmd("tool.active.get", {})).get("toolId")
    tools = [x.get("toolId") for x in (await cmd("tool.list", {})).get("tools") or []]
    for tool in tools:
        rows.append({"name": f"tools palette › {tool}", "spec": f"{spec_line('tool.active.set')}; 02 §7",
                     "action": ("dom", f"drawingTools.{tool}"), "expect": ("tool.active.set", {"toolId": tool}), "label": None,
                     "setup": None, "state": active_tool, "effect": (lambda x: lambda b, a, k: a == x)(tool),
                     "disabled": ("dom", f"drawingTools.{tool}"),
                     "shows": (f"drawingTools.{tool}", lambda n, a: n.get("checked") is True)})

    # 7. The shortcut editor's Export and Import (01 §8.3 item 8): a real save and open dialog, a typed path.
    exported = t.work / "keymap-export.json"
    edited = t.work / "keymap-import.json"

    async def open_keyboard():
        if exported.exists():
            exported.unlink()
        choose_menu(["File", "Preferences"])
        await asyncio.sleep(0.8)
        t.click("preferences.category.keyboard")
        await asyncio.sleep(0.5)

    async def file_state():
        return {"exists": exported.exists(), "bindings": len(json.loads(exported.read_text(encoding="utf-8")).get("bindings", [])) if exported.exists() else 0}

    async def choose_path(path: Path):
        await asyncio.sleep(1.5)
        type_path(path)
        key(0x0D)
        await asyncio.sleep(1.0)

    rows.append({"name": "shortcut editor › Export", "spec": f"{spec_line('keymap.export')}; 01 §8.3 item 8",
                 "action": ("dom", "keymap.export"), "expect": ("keymap.export", {"path": str(exported), "onExists": "overwrite"}),
                 "label": None, "setup": open_keyboard, "state": file_state, "wait": 0.1,
                 "effect": lambda b, a, k: a["exists"] and a["bindings"] > 0, "disabled": None,
                 "post_click": lambda: choose_path(exported), "after": close_dialogs})

    async def keys_of_save():
        return [b.get("keys") for b in await cmd("keymap.list", {"commandId": "project.save"})]

    async def prepare_import():
        await open_keyboard()
        await cmd("keymap.export", {"path": str(exported), "onExists": "overwrite"})
        data = json.loads(exported.read_text(encoding="utf-8"))
        for b in data.get("bindings", []):
            if b.get("commandId") == "project.save":
                b["keys"] = "Primary+Shift+F11"
        edited.write_text(json.dumps(data), encoding="utf-8")

    async def import_flow():
        t.click("keymap.import")
        await choose_path(edited)
        # The application's message box (C43B-R2-08): Merge is its default (ruling D-46), Replace its own button.
        await asyncio.sleep(1.0)
        t.click("message.replace")
        await asyncio.sleep(0.6)
        t.click("preferences.submit")
        await asyncio.sleep(1.0)
    rows.append({"name": "shortcut editor › Import", "spec": f"{spec_line('keymap.import')}; 01 §8.3 items 8-9 (applied by OK)",
                 "action": ("none",), "expect": ("keymap.import", {"path": str(edited), "mode": "replace"}), "label": None,
                 "setup": prepare_import, "state": keys_of_save, "custom": import_flow,
                 "effect": lambda b, a, k: "Primary+Shift+F11" in a, "disabled": None,
                 "after": lambda: cmd("keymap.reset", {"all": True})})
    # ----- C4.4a: the Preferences dialog's Tablet category (01 §7.3; 02 §6.3; D-40 answer 1, SI-165): each key edited,
    # then OK, which sends one `prefs.set` -----
    TABLET_KEYS = ("tablet.ignore", "tablet.portraitCorrection", "tablet.compatibilityMode", "tablet.alternativeInput")

    async def tablet_state():
        return (await cmd("prefs.get", {"keys": list(TABLET_KEYS)})).get("values") or {}

    def tablet_flow(k):
        async def flow():
            choose_menu(["File", "Preferences"])
            await asyncio.sleep(0.8)
            t.click("preferences.category.tablet")
            await asyncio.sleep(0.5)
            # Opening the dialog is the menu item's own command (`ui.preferences.open`, bound in the menu's row): the row
            # records what the Tablet edit and OK send.
            t.clear()
            t.click(f"pref.{k}")
            await asyncio.sleep(0.3)
            t.click("preferences.submit")
            await asyncio.sleep(1.0)
            return f"real clicks in Preferences › Tablet ({k}), then OK"
        return flow

    async def tablet_defaults():
        await cmd("prefs.reset", {"keys": list(TABLET_KEYS)})

    for k in TABLET_KEYS:
        value = True
        rows.append({"name": f"Preferences › Tablet › {k}", "spec": f"{spec_line('prefs.set')}; 01 §7.3 (Tablet); 02 §6.3",
                     "action": ("none",), "custom": tablet_flow(k),
                     "expect": (lambda k_, v_: lambda b: ("prefs.set", {"values": {k_: v_}}))(k, value), "label": None,
                     "setup": tablet_defaults, "state": tablet_state,
                     "effect": (lambda k_, v_: lambda b, a, kk: a.get(k_) == v_)(k, value), "disabled": None,
                     "after": tablet_defaults,
                     "mcpReason": "the Preferences dialog opens from the native menu, which only real input reaches"})

    # A Preferences dialog left open by a failed row would hold the native menu: closed before the next rows.
    rows.append({"name": "(close dialogs)", "spec": "", "action": ("none",), "expect": ("", {}), "skip": True,
                 "setup": close_dialogs})

    # 8. The status bar's jobs (01 §9.1): an agent's job shows while it runs and goes when it ends.
    # 9. File › Open Backup with Open (01 §12.2 lines 1083-1084; C43B-R1-07), last: it replaces the project.
    async def backups_ready():
        await rect(0, 0)
        await cmd("project.save", {})
        await rect(50, 50)
        await cmd("project.save", {})

    async def app_project():
        st = await cmd("app.state.get", {})
        return (st.get("project") or {}).get("path")
    backups: dict = {}

    async def open_backup_flow():
        choose_menu(["File", "Open Backup"])
        await asyncio.sleep(1.0)
        listed = await cmd("project.backup.list", {})
        backups["listed"] = listed
        backups["buttons"] = t.cdp.js("document.querySelectorAll('[data-tt-command=\"project.backup.open\"]').length")
        t.click("openBackup.open.0")
        await asyncio.sleep(2.0)

    rows.append({"name": "File › Open Backup › Open", "spec": f"{spec_line('project.backup.open')}; 01 §12.2 lines 1083-1084",
                 "action": ("none",), "custom": open_backup_flow,
                 "expect": lambda b: ("project.backup.open", {"backupId": (backups.get("listed") or [{}])[0].get("backupId")}),
                 "label": None, "setup": setup(backups_ready), "state": app_project, "late_expect": True,
                 "effect": lambda b, a, k: backups.get("buttons", 0) >= 2 and a != b, "disabled": None})

    # ----- C4.4a: the Pen panel (02 §6.1, §6.2; design note 1 §3), shown docked, the Brush active -----
    pen_target: dict = {}

    async def pens_state():
        return await cmd("tool.pen.list", {})

    def brush_pens(st):
        return [x for x in st.get("pens") or [] if x.get("type") == "brush"]

    async def pen_shown():
        await cmd("window.panel.set", {"panelId": "pen", "visible": True})
        await cmd("tool.active.set", {"toolId": "brush"})
        st = await pens_state()
        if len(brush_pens(st)) < 2:
            await cmd("tool.pen.create", {"type": "brush"})
            st = await pens_state()
        cur = st.get("currentBrushPenId")
        pen_target["other"] = next(x["penId"] for x in brush_pens(st) if x["penId"] != cur)
        shape = next((x.get("tipShape") for x in brush_pens(st) if x["penId"] == cur), "round")
        pen_target["shape"] = "square" if shape != "square" else "round"
        # A wait for a state (D-45): the panel shows the kernel's current pen (run 45035198984: the panel kept an older
        # read's current pen, a product defect fixed with the read gate; a panel that stays stale fails here).
        start = time.monotonic()
        shown = None
        while time.monotonic() - start < 15.0:
            answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
            shown = McpTable.node((answer.get("result") or answer).get("root") or {}, f"pen.row.{cur}") or {}
            if shown.get("checked") is True:
                break
            await asyncio.sleep(0.25)
        else:
            raise RuntimeError(f"the Pen panel does not show the current pen {cur}: {json.dumps(shown)[:300]}")

    async def settings_state():
        return await cmd("tool.settings.get", {})

    async def pen_shown_advanced():
        await pen_shown()
        if isinstance(t, McpTable):
            return  # the tree reports a closed disclosure's controls
        t.cdp.js("(() => { const d = document.querySelector('.pen-advanced'); if (d && !d.open) d.open = true; return true; })()")
        await asyncio.sleep(0.3)

    def cur_of(st):
        return st.get("currentBrushPenId")

    def pen_of(st, pid):
        return next((x for x in st.get("pens") or [] if x.get("penId") == pid), {})

    rows.append({"name": "Pen panel › select a pen", "spec": f"{spec_line('tool.pen.select')}; 02 §6.1",
                 "action": lambda: ("dom", f"pen.row.{pen_target['other']}"),
                 "expect": lambda b: ("tool.pen.select", {"penId": pen_target["other"]}), "label": None,
                 "setup": pen_shown, "state": pens_state,
                 "effect": lambda b, a, k: cur_of(a) == pen_target["other"] != cur_of(b), "disabled": None})
    rows.append({"name": "Pen panel › New", "spec": f"{spec_line('tool.pen.create')} (label \"New Pen\"); 02 §6.1",
                 "action": ("dom", "pen.new"),
                 "expect": lambda b: ("tool.pen.create", {"type": "brush", "fromPenId": cur_of(b)}), "label": "New Pen",
                 "setup": pen_shown, "state": pens_state,
                 "effect": lambda b, a, k: len(brush_pens(a)) == len(brush_pens(b)) + 1, "disabled": ("dom", "pen.new")})
    rows.append({"name": "Pen panel › tip shape", "spec": f"{spec_line('tool.pen.set')} (label \"Set Pen Style\"); 02 §6.1",
                 "action": lambda: ("select", "pen.tipShape", pen_target["shape"]),
                 "expect": lambda b: ("tool.pen.set", {"penId": cur_of(b), "tipShape": pen_target["shape"]}),
                 "label": "Set Pen Style", "setup": pen_shown, "state": pens_state,
                 "effect": lambda b, a, k: pen_of(a, cur_of(b)).get("tipShape") == pen_target["shape"], "disabled": None})
    rows.append({"name": "Pen panel › Draw Behind", "spec": f"{spec_line('tool.placeBehind.set')}; 02 §6.2",
                 "action": ("dom", "pen.placeBehind"),
                 "expect": lambda b: ("tool.placeBehind.set", {"enabled": not b.get("placeBehind")}), "label": None,
                 "setup": pen_shown_advanced, "state": settings_state, "toggle": True,
                 "effect": lambda b, a, k: a.get("placeBehind") == (not b.get("placeBehind")),
                 "disabled": ("dom", "pen.placeBehind")})

    async def max_size_flow():
        """A real key on the focused Maximum size slider: one step up, sent at the key's release (02 §6.1)."""
        front()
        t.cdp.js("document.querySelector('[data-tt-id=\"pen.maxSize\"]').focus()")
        key(0x27)  # Right arrow: one step
        return "focus, then a real Right arrow key (sent at its release)"

    rows.append({"name": "Pen panel › Maximum size (slider)", "spec": f"{spec_line('tool.pen.set')} (label \"Set Pen Style\"); 02 §6.1",
                 "action": ("none",), "custom": max_size_flow,
                 "expect": lambda b: ("tool.pen.set", {"penId": cur_of(b), "maxSize": pen_of(b, cur_of(b)).get("maxSize", 0) + 0.5}),
                 "label": "Set Pen Style", "setup": pen_shown, "state": pens_state,
                 "effect": lambda b, a, k: pen_of(a, cur_of(b)).get("maxSize") == pen_of(b, cur_of(b)).get("maxSize", 0) + 0.5,
                 "disabled": None,
                 "mcpReason": "a slider's value is chosen by the person's drag or key; the MCP form has no input to move it (its declared reference is the current value)"})

    # D-59 item 2 (C44A-R1S-02): every other slider at its release, and the numeric companion field of every slider
    # (typed, then Enter), each from known values so the expected parameters are exact. Each control is gone with the
    # project (the precheck's refusal: no project, no pen), which the disabled checks after the table assert.
    def field_refused(ident, retained):
        """D-61: the field shows the retained value again and says why (its `data-tt-problem`)."""
        got = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                       " return e ? {value: e.value, problem: e.dataset.ttProblem ?? null} : null; })()" % json.dumps(ident))
        return bool(got) and got["problem"] is not None and _same_number(got["value"], retained)

    PEN_START = {"minSize": 2, "maxSize": 20, "smoothness": 3, "tipAngle": 10}
    PEN_LABELS = {"minSize": "Minimum size", "maxSize": "Maximum size", "smoothness": "Smoothness", "tipAngle": "Tip angle"}

    async def pen_known():
        await pen_shown()
        cur = cur_of(await pens_state())
        for k_, v_ in PEN_START.items():
            await cmd("tool.pen.set", {"penId": cur, k_: v_})
        await asyncio.sleep(0.5)

    def slider_flow(setting):
        async def flow():
            front()
            t.cdp.js("document.querySelector('[data-tt-id=\"pen.%s\"]').focus()" % setting)
            key(0x27)  # Right arrow: one step, sent at the key's release
            return "focus, then a real Right arrow key (sent at its release)"
        return flow

    def pen_field_flow(setting, typed):
        async def flow():
            front()
            t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"pen.%s.field\"]'); e.focus(); e.select(); return true; })()"
                     % setting)
            type_text(typed)
            key(0x0D)
            return f"{typed!r} typed in the focused field, then a real Enter"
        return flow

    for setting, step in (("minSize", 0.5), ("smoothness", 1), ("tipAngle", 1)):
        value = PEN_START[setting] + step
        rows.append({"name": f"Pen panel › {PEN_LABELS[setting]} (slider)",
                     "spec": f"{spec_line('tool.pen.set')} (label \"Set Pen Style\"); 02 §6.1",
                     "action": ("none",), "custom": slider_flow(setting),
                     "expect": (lambda k_, v_: lambda b: ("tool.pen.set", {"penId": cur_of(b), k_: v_}))(setting, value),
                     "label": "Set Pen Style", "setup": pen_known, "state": pens_state,
                     "effect": (lambda k_, v_: lambda b, a, k: pen_of(a, cur_of(b)).get(k_) == v_)(setting, value),
                     "disabled": ("dom", f"pen.{setting}"),
                     "mcpReason": "a slider's value is chosen by the person's drag or key; the MCP form has no input to move it (its declared reference is the current value)"})
    for setting, typed, value in (("minSize", "4", 4), ("maxSize", "30", 30), ("smoothness", "6", 6), ("tipAngle", "45", 45)):
        rows.append({"name": f"Pen panel › {PEN_LABELS[setting]} (typed)",
                     "spec": f"{spec_line('tool.pen.set')} (label \"Set Pen Style\"); 02 §6.1",
                     "action": ("none",), "custom": pen_field_flow(setting, typed),
                     "expect": (lambda k_, v_: lambda b: ("tool.pen.set", {"penId": cur_of(b), k_: v_}))(setting, value),
                     "label": "Set Pen Style", "setup": pen_known, "state": pens_state,
                     "effect": (lambda k_, v_: lambda b, a, k: pen_of(a, cur_of(b)).get(k_) == v_)(setting, value),
                     "disabled": ("dom", f"pen.{setting}.field"),
                     "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})
    # D-61 (C44A-R1-20, -21): letters and an out-of-range value are refused at the field: nothing is sent, the pen
    # keeps its value, and the field shows it again with the reason.
    for setting, out_of_range in (("minSize", "-1"), ("maxSize", "101"), ("smoothness", "11"), ("tipAngle", "361")):
        for kind, typed in (("invalid", "abc"), ("out of range", out_of_range)):
            rows.append({"name": f"Pen panel › {PEN_LABELS[setting]} ({kind})",
                         "spec": f"{spec_line('tool.pen.set')}; 02 §6.1; D-61",
                         "action": ("none",), "custom": pen_field_flow(setting, typed),
                         "expect": None, "label": None, "setup": pen_known, "state": pens_state,
                         "effect": (lambda k_: lambda b, a, k: a == b and field_refused(
                             f"pen.{k_}.field", pen_of(b, cur_of(b)).get(k_)))(setting),
                         "disabled": None,
                         "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    async def rename_flow():
        """A real double click on the current pen, a typed name, Enter (02 §12.1 "Rename Pen")."""
        st = await pens_state()
        ident = f"pen.row.{cur_of(st)}"
        r = t.rect(ident)
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        x, y = int(origin.x + r["x"] * r["dpr"]), int(origin.y + r["y"] * r["dpr"])
        u32.SetCursorPos(x, y)
        time.sleep(0.1)
        for _ in range(2):
            e6._send_button(True)
            time.sleep(0.02)
            e6._send_button(False)
            time.sleep(0.05)
        time.sleep(0.4)
        type_text("Renamed D39")
        key(0x0D)
        return "a real double click on the pen, the name typed, Enter"

    rows.append({"name": "Pen panel › rename", "spec": f"{spec_line('tool.pen.rename')} (label \"Rename Pen\"); 02 §12.1",
                 "action": ("none",), "custom": rename_flow,
                 "expect": lambda b: ("tool.pen.rename", {"penId": cur_of(b), "name": "Renamed D39"}),
                 "label": "Rename Pen", "setup": pen_shown, "state": pens_state,
                 "effect": lambda b, a, k: pen_of(a, cur_of(b)).get("name") == "Renamed D39", "disabled": None,
                 "mcpReason": "the rename field opens on a double click or F2 on the pen, real input the MCP form does not perform"})
    # ----- D-66 item 2 (C44A-R2-01; 01 §8.4 "platform text-editing shortcuts act on the focused text field"): with the
    # focus in a text field, the real Ctrl+A then a typed key replaces the field's text, the real Ctrl+Z does not undo
    # the document, and a tool's letter (B, Brush) types the letter. Nothing is sent and no history step is made. One
    # numeric field (the pen's Maximum size), the pen rename field and a Preferences text field (its search). -----
    text_keys_case: dict = {}

    def field_text(ident):
        return t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                        " return e ? {value: e.value, start: e.selectionStart, end: e.selectionEnd,"
                        " focused: document.activeElement === e} : null; })()" % json.dumps(ident))

    async def focused_field(ident, timeout=5.0):
        # A wait for a state (D-45): the field has the focus.
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            got = field_text(ident)
            if got and got["focused"]:
                return got
            await asyncio.sleep(0.1)
        return None

    async def history_state():
        return await cmd("edit.history.get", {"limit": 1000})

    async def undoable_change():
        # A document change for Ctrl+Z to find: had the key reached the keymap, it would undo it.
        await e2e.run_cmd(t.s, "draw.rectangle.add", {"from": {"x": -30, "y": -20}, "to": {"x": 30, "y": 20}, "layer": "new"})
        h = await cmd("edit.history.get", {"limit": 1})
        if not h or not h.get("position"):
            raise RuntimeError(f"no undoable step to test Ctrl+Z against: {h}")

    def text_keys_flow(name, ident, open_field):
        async def flow():
            front()
            how = await open_field()
            got = await focused_field(ident)
            if not got:
                raise RuntimeError(f"the field did not take the focus: {ident}")
            case = {"field": ident, "opened": how, "initial": got["value"]}
            # Opening it is not this row's (the Preferences menu item has its own row): the row records the keys only.
            t.clear()
            if not got["value"]:
                # An empty field (the search): a known text typed first, with real keys, so select all has text to select.
                for vk in (0x51, 0x52, 0x53):
                    key(vk)
                await asyncio.sleep(0.2)
            # The real Ctrl+A selects the field's whole text.
            key(0x41, 0x11)
            await asyncio.sleep(0.2)
            got = field_text(ident)
            case["afterSelectAll"] = got
            selected = bool(got) and got["start"] == 0 and got["end"] == len(got["value"]) and len(got["value"]) > 0
            # Typing replaces it (a real X key).
            key(0x58)
            await asyncio.sleep(0.2)
            got = field_text(ident)
            case["afterTyping"] = got
            replaced = bool(got) and got["value"].lower() == "x"
            # A tool's letter types the letter (a real B key; B is Brush in the keymap).
            key(0x42)
            await asyncio.sleep(0.3)
            got = field_text(ident)
            case["afterToolLetter"] = got
            letter = bool(got) and got["value"].lower() == "xb" and got["focused"]
            # The real Ctrl+Z is the field's: the document's history stays where it was.
            hist = await cmd("edit.history.get", {"limit": 1})
            key(0x5A, 0x11)
            await asyncio.sleep(0.5)
            hist_after = await cmd("edit.history.get", {"limit": 1})
            got = field_text(ident)
            case["afterUndo"] = got
            kept = (hist or {}).get("position") == (hist_after or {}).get("position") and bool(got) and got["focused"]
            case.update({"selectAllSelects": selected, "typingReplaces": replaced, "toolLetterTypes": letter,
                         "undoLeavesDocument": kept, "historyBefore": (hist or {}).get("position"),
                         "historyAfter": (hist_after or {}).get("position")})
            case["ok"] = selected and replaced and letter and kept
            text_keys_case[name] = case
            t.run.save("text-keys-" + ident + ".json", case)
            # Escape: the field's own rule (the numeric field and the rename restore; the dialog closes).
            key(0x1B)
            await asyncio.sleep(0.3)
            return ("real keys in the focused field: Ctrl+A, X, B, Ctrl+Z, then Escape (" + how + ")")
        return flow

    async def open_numeric():
        t.click("pen.maxSize.field")
        return "a real click on the field"

    async def open_rename():
        st = await pens_state()
        r = t.rect(f"pen.row.{cur_of(st)}")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        u32.SetCursorPos(int(origin.x + r["x"] * r["dpr"]), int(origin.y + r["y"] * r["dpr"]))
        time.sleep(0.1)
        for _ in range(2):
            e6._send_button(True)
            time.sleep(0.02)
            e6._send_button(False)
            time.sleep(0.05)
        await asyncio.sleep(0.4)
        return "a real double click on the pen"

    async def open_prefs_search():
        choose_menu(["File", "Preferences"])
        end = time.monotonic() + 10.0
        while time.monotonic() < end and not field_text("preferences.search"):
            await asyncio.sleep(0.1)
        t.click("preferences.search")
        return "File › Preferences, then a real click on its search field"

    async def numeric_setup():
        await pen_known()
        await undoable_change()

    async def rename_setup():
        await pen_shown()
        await undoable_change()

    for tk_name, tk_ident, tk_open, tk_setup in (
            ("Pen panel › Maximum size (text-editing keys)", "pen.maxSize.field", open_numeric, numeric_setup),
            ("Pen panel › rename (text-editing keys)", "pen.rename", open_rename, rename_setup),
            ("Preferences › search (text-editing keys)", "preferences.search", open_prefs_search, undoable_change)):
        rows.append({"name": tk_name, "spec": "01 §8.4; D-66 item 2 (C44A-R2-01)",
                     "action": ("none",), "custom": text_keys_flow(tk_name, tk_ident, tk_open),
                     "expect": None, "label": None, "setup": tk_setup, "state": history_state,
                     "effect": (lambda n_: lambda b, a, k: a == b and bool(text_keys_case.get(n_, {}).get("ok")))(tk_name),
                     "disabled": None, "osOnly": True, "after": close_dialogs,
                     "mcpReason": "real keys typed into a focused text field: an agent's `key` tool is refused while a text field has the focus"})
    rows.append({"name": "Pen panel › Delete", "spec": f"{spec_line('tool.pen.delete')} (label \"Delete Pen\"); 02 §6.1",
                 "action": ("dom", "pen.delete"),
                 "expect": lambda b: ("tool.pen.delete", {"penId": cur_of(b)}), "label": "Delete Pen",
                 "setup": pen_shown, "state": pens_state,
                 "effect": lambda b, a, k: len(brush_pens(a)) == len(brush_pens(b)) - 1, "disabled": ("dom", "pen.delete")})

    # ----- C4.4a: the Properties panel's Tool options page (02 §7.7, §8.8-§8.11; design note 1 §4) and Colour ›
    # Auto Close Gap (03 §8.8) -----
    opt_target: dict = {}

    def tool_page(tool):
        async def run():
            await cmd("window.panel.set", {"panelId": "properties", "visible": True})
            await cmd("tool.placeBehind.set", {"enabled": False})
            await cmd("tool.active.set", {"toolId": tool})
            if tool == "eraser":
                erasers = [x for x in (await pens_state()).get("pens") or [] if x.get("type") == "eraser"]
                if len(erasers) < 2:
                    await cmd("tool.pen.create", {"type": "eraser"})
            st = await pens_state()
            fam = [x for x in st.get("pens") or [] if x.get("type") == ("eraser" if tool == "eraser" else "brush")]
            cur = st.get("currentEraserPenId" if tool == "eraser" else "currentBrushPenId")
            opt_target["pen"] = next((x["penId"] for x in fam if x["penId"] != cur), None)
            opt = (await cmd("tool.options.get", {"toolId": tool})).get("options") or {}
            opt_target["rectRule"] = "intersect" if opt.get("rectRule") != "intersect" else "inside"
            opt_target["source"] = "fixed" if opt.get("thicknessSource") != "fixed" else "penMax"
            gap = (await cmd("colour.gapClosing.get", {})).get("mode")
            opt_target["gap"] = "medium" if gap != "medium" else "small"
            await asyncio.sleep(0.6)
        return run

    def options_of(tool):
        async def read():
            return (await cmd("tool.options.get", {"toolId": tool})).get("options") or {}
        return read

    async def gap_state():
        return await cmd("colour.gapClosing.get", {})

    rows.append({"name": "Tool options › Select: rectangle rule", "spec": f"{spec_line('tool.select.options.set')}; 02 §7.7",
                 "action": lambda: ("select", "toolOptions.rectRule", opt_target["rectRule"]),
                 "expect": lambda b: ("tool.select.options.set", {"rectRule": opt_target["rectRule"]}), "label": None,
                 "setup": tool_page("select"), "state": options_of("select"),
                 "effect": lambda b, a, k: a.get("rectRule") == opt_target["rectRule"], "disabled": None})
    for tool, command in (("brush", "tool.brush.options.set"), ("eraser", "tool.eraser.options.set")):
        rows.append({"name": f"Tool options › {tool.title()}: pen", "spec": f"{spec_line(command)}; 02 §7.7",
                     "action": lambda: ("select", "toolOptions.pen", opt_target["pen"]),
                     "expect": (lambda c: lambda b: (c, {"penId": opt_target["pen"]}))(command), "label": None,
                     "setup": tool_page(tool), "state": pens_state,
                     "effect": (lambda t: lambda b, a, k: a.get("currentEraserPenId" if t == "eraser" else "currentBrushPenId") == opt_target["pen"])(tool),
                     "disabled": None})
    rows.append({"name": "Tool options › Pencil: line thickness source", "spec": f"{spec_line('tool.pencil.options.set')}; 02 §7.7",
                 "action": lambda: ("select", "toolOptions.thicknessSource", opt_target["source"]),
                 "expect": lambda b: ("tool.pencil.options.set", {"thicknessSource": "fixed", "thickness": b.get("thickness") if isinstance(b.get("thickness"), (int, float)) else 1}
                                      if opt_target["source"] == "fixed" else {"thicknessSource": "penMax"}),
                 "label": None, "setup": tool_page("pencil"), "state": options_of("pencil"),
                 "effect": lambda b, a, k: a.get("thicknessSource") == opt_target["source"], "disabled": None})
    rows.append({"name": "Tool options › Polyline: snapping", "spec": f"{spec_line('tool.polyline.options.set')}; 02 §7.7",
                 "action": ("dom", "toolOptions.snap"),
                 "expect": lambda b: ("tool.polyline.options.set", {"snap": not b.get("snap", True)}), "label": None,
                 "setup": tool_page("polyline"), "state": options_of("polyline"), "toggle": True,
                 "effect": lambda b, a, k: a.get("snap") == (not b.get("snap", True)), "disabled": None})
    rows.append({"name": "Tool options › Paint: automatic gap closing", "spec": f"{spec_line('colour.gapClosing.set')}; 03 §8.8",
                 "action": lambda: ("select", "toolOptions.gapClosing", opt_target["gap"]),
                 "expect": lambda b: ("colour.gapClosing.set", {"mode": opt_target["gap"]}), "label": None,
                 "setup": tool_page("paint"), "state": gap_state,
                 "effect": lambda b, a, k: a.get("mode") == opt_target["gap"], "disabled": None})
    for tid, command, setting in (("drawTopLayer", "tool.drawTopLayer.set", "drawTopLayer"),
                              ("placeBehind", "tool.placeBehind.set", "placeBehind"),
                              ("snapToContour", "tool.snapToContour.set", "snapToContour")):
        rows.append({"name": f"Tool options › {tid}", "spec": f"{spec_line(command)}; 02 §8.9-§8.11",
                     "action": ("dom", f"toolOptions.{tid}"),
                     "expect": (lambda c, k_: lambda b: (c, {"enabled": not b.get(k_)}))(command, setting), "label": None,
                     "setup": tool_page("brush"), "state": settings_state, "toggle": True,
                     "effect": (lambda k_: lambda b, a, k: a.get(k_) == (not b.get(k_)))(setting),
                     "disabled": ("dom", f"toolOptions.{tid}")})

    async def thickness_flow():
        """A real typed value in the fixed thickness field, then Enter."""
        await cmd("tool.pencil.options.set", {"thicknessSource": "fixed", "thickness": 2})
        await asyncio.sleep(0.6)
        front()
        t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"toolOptions.thickness\"]'); e.focus(); e.select(); return true; })()")
        type_text("3.5")
        key(0x0D)
        return "the value typed in the focused field, then a real Enter"

    rows.append({"name": "Tool options › Pencil: fixed thickness", "spec": f"{spec_line('tool.pencil.options.set')}; 02 §7.7",
                 "action": ("none",), "custom": thickness_flow,
                 "expect": lambda b: ("tool.pencil.options.set", {"thicknessSource": "fixed", "thickness": 3.5}), "label": None,
                 "setup": tool_page("pencil"), "state": options_of("pencil"),
                 "effect": lambda b, a, k: a.get("thickness") == 3.5, "disabled": None,
                 "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    async def snap_radius_known():
        await cmd("tool.polyline.options.set", {"snap": True, "snapRadius": 8})
        await tool_page("polyline")()

    async def snap_radius_flow():
        """D-59 item 2: a real typed value in the snap radius field, then Enter."""
        front()
        t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"toolOptions.snapRadius\"]'); e.focus(); e.select(); return true; })()")
        type_text("12")
        key(0x0D)
        return "the value typed in the focused field, then a real Enter"

    def typed_flow(ident, typed):
        async def flow():
            front()
            t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); e.focus(); e.select(); return true; })()"
                     % json.dumps(ident))
            type_text(typed)
            key(0x0D)
            return f"{typed!r} typed in the focused field, then a real Enter"
        return flow

    async def thickness_known():
        await cmd("tool.pencil.options.set", {"thicknessSource": "fixed", "thickness": 2})
        await tool_page("pencil")()

    for ident, setup_, state_, read_, out_of_range, title in (
            ("toolOptions.thickness", thickness_known, options_of("pencil"), lambda st: st.get("thickness"), "101",
             "Pencil: fixed thickness"),
            ("toolOptions.snapRadius", snap_radius_known, options_of("polyline"), lambda st: st.get("snapRadius"), "51",
             "Polyline: snap radius")):
        for kind, typed in (("invalid", "abc"), ("out of range", out_of_range)):
            rows.append({"name": f"Tool options › {title} ({kind})", "spec": "02 §7.7; D-61",
                         "action": ("none",), "custom": typed_flow(ident, typed), "expect": None, "label": None,
                         "setup": setup_, "state": state_,
                         "effect": (lambda i_, r_: lambda b, a, k: a == b and field_refused(i_, r_(b)))(ident, read_),
                         "disabled": None,
                         "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    rows.append({"name": "Tool options › Polyline: snap radius", "spec": f"{spec_line('tool.polyline.options.set')}; 02 §7.7",
                 "action": ("none",), "custom": snap_radius_flow,
                 "expect": ("tool.polyline.options.set", {"snapRadius": 12}), "label": None,
                 "setup": snap_radius_known, "state": options_of("polyline"),
                 "effect": lambda b, a, k: b.get("snapRadius") == 8 and a.get("snapRadius") == 12,
                 "disabled": ("dom", "toolOptions.snapRadius"),
                 "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})
    for mode, label in (("small", "Small"), ("large", "Large"), ("off", "Off")):
        rows.append({"name": f"Colour › Auto Close Gap › {label}", "spec": f"{spec_line('colour.gapClosing.set')}; 03 §8.8 (\"from the main menu\")",
                     "action": ("menu", ["Colour", "Auto Close Gap", label]),
                     "expect": (lambda m: lambda b: ("colour.gapClosing.set", {"mode": m}))(mode), "label": None,
                     "setup": (lambda m: (lambda: cmd("colour.gapClosing.set", {"mode": "medium" if m != "medium" else "off"})))(mode),
                     "state": gap_state, "effect": (lambda m: lambda b, a, k: a.get("mode") == m)(mode), "disabled": None})

    # ----- C4.4a: the Text panel as the defaults for new text (02 §7.6.1; design note 1 §5) -----
    async def text_state():
        return (await cmd("tool.options.get", {"toolId": "text"})).get("options") or {}

    async def text_shown():
        await cmd("window.panel.set", {"panelId": "text", "visible": True})
        await asyncio.sleep(0.5)

    async def text_outlined():
        await cmd("tool.text.options.set", {"outlineColourId": "D39 outline"})
        await text_shown()

    for text_flag in ("bold", "italic", "autoKern"):
        rows.append({"name": f"Text panel › {text_flag}", "spec": f"{spec_line('tool.text.options.set')}; 02 §7.6.1",
                     "action": ("dom", f"text.{text_flag}"),
                     "expect": (lambda f: lambda b: ("tool.text.options.set", {f: not b.get(f)}))(text_flag), "label": None,
                     "setup": text_shown, "state": text_state, "toggle": True,
                     "effect": (lambda f: lambda b, a, k: a.get(f) == (not b.get(f)))(text_flag), "disabled": None})
    for key_, value in (("align", "centre"), ("baseline", "superscript")):
        rows.append({"name": f"Text panel › {key_}", "spec": f"{spec_line('tool.text.options.set')}; 02 §7.6.1",
                     "action": ("select", f"text.{key_}", value),
                     "expect": (lambda k_, v_: lambda b: ("tool.text.options.set", {k_: v_}))(key_, value), "label": None,
                     "setup": text_shown, "state": text_state,
                     "effect": (lambda k_, v_: lambda b, a, k: a.get(k_) == v_)(key_, value), "disabled": None})
    rows.append({"name": "Text panel › Remove outline", "spec": f"{spec_line('tool.text.options.set')}; 02 §7.6.1",
                 "action": ("dom", "text.removeOutline"),
                 "expect": lambda b: ("tool.text.options.set", {"outlineColourId": None}), "label": None,
                 "setup": text_outlined, "state": text_state,
                 "effect": lambda b, a, k: b.get("outlineColourId") is not None and a.get("outlineColourId") is None,
                 "disabled": None})

    def text_field_flow(ident, typed):
        async def flow():
            front()
            t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"%s\"]'); e.focus(); e.select(); return true; })()" % ident)
            type_text(typed)
            key(0x0D)
            return f"{typed!r} typed in the focused field, then a real Enter"
        return flow

    for ident, typed, expect_params, read in (("text.size", "48", {"size": 48}, lambda a: a.get("size") == 48),
                                              ("text.font", "Arial", {"font": "Arial"}, lambda a: a.get("font") == "Arial")):
        rows.append({"name": f"Text panel › {ident[5:]} (typed)", "spec": f"{spec_line('tool.text.options.set')}; 02 §7.6.1",
                     "action": ("none",), "custom": text_field_flow(ident, typed),
                     "expect": (lambda e_: lambda b: ("tool.text.options.set", e_))(expect_params), "label": None,
                     "setup": text_shown, "state": text_state,
                     "effect": (lambda r_: lambda b, a, k: r_(a))(read), "disabled": None,
                     "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    # D-59 item 2 (C44A-R1S-02): Kerning, the margins, Indent and Line spacing, each typed then Enter from a known value
    # (kerning is sent rounded). Each field is gone with the project (the precheck's refusal), asserted after the table.
    def text_known(field):
        async def run():
            await cmd("tool.text.options.set", {field: 0})
            await text_shown()
        return run

    for field, typed, value in (("kerning", "5", 5), ("leftMargin", "12", 12), ("rightMargin", "8", 8),
                                ("indent", "4", 4), ("lineSpacing", "3", 3)):
        rows.append({"name": f"Text panel › {field} (typed)", "spec": f"{spec_line('tool.text.options.set')}; 02 §7.6.1",
                     "action": ("none",), "custom": text_field_flow(f"text.{field}", typed),
                     "expect": (lambda f_, v_: lambda b: ("tool.text.options.set", {f_: v_}))(field, value), "label": None,
                     "setup": text_known(field), "state": text_state,
                     "effect": (lambda f_, v_: lambda b, a, k: b.get(f_) == 0 and a.get(f_) == v_)(field, value),
                     "disabled": ("dom", f"text.{field}"),
                     "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    # D-61: each Text number refuses letters and an out-of-range value at the field (the values the review typed).
    for field, out_of_range in (("size", "513"), ("kerning", "61"), ("leftMargin", "-1"), ("rightMargin", "1001"),
                                ("indent", "-100"), ("lineSpacing", "1001")):
        for kind, typed in (("invalid", "abc"), ("out of range", out_of_range)):
            rows.append({"name": f"Text panel › {field} ({kind})", "spec": f"{spec_line('tool.text.options.set')}; 02 §7.6.1; D-61",
                         "action": ("none",), "custom": text_field_flow(f"text.{field}", typed),
                         "expect": None, "label": None, "setup": text_shown, "state": text_state,
                         "effect": (lambda f_: lambda b, a, k: a == b and field_refused(f"text.{f_}", b.get(f_, 0)))(field),
                         "disabled": None,
                         "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    # ----- C4.4b: the four drawing tools (design notes 3-5) and the Contour Editor's selected line (SI-196) -----
    # Gesture rows: the window's record of the committed gesture gives the commands (both forms); the parameters come
    # from the samples, so the spec's statement is a predicate (`match`) on them. Every drag is in the Drawing view.
    c44b: dict = {}
    near = lambda a, b: abs(a - b) < 1e-6  # noqa: E731

    async def view_map():
        return (await cmd("draw.viewMapping.get", {"view": "drawingView"})).get("drawingToView") or [1, 0, 0, 1, 0, 0]

    def to_view(m, x, y):
        return (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])

    async def current_drawing_id():
        return (await cmd("draw.drawing.get", {})).get("drawingId")

    async def anchors_of(sid):
        d = await cmd("draw.drawing.get", {"flatten": True})
        n = next((x for x in d.get("nodes") or [] if x.get("id") == sid), {}) or {}
        b = n.get("bezier") or []
        return [(b[k * 3]["x"], b[k * 3]["y"]) for k in range((len(b) + 2) // 3)]

    async def tool_fixture(tool, snap=False, locked=False, lock_all=False, points=False):
        """Bob's drawing at frame 1 in the Drawing view at 100 %, a selected square on its own layer, `tool` active."""
        await cmd("window.panel.set", {"panelId": "drawingView", "visible": True})
        await cmd("view.active.set", {"viewId": "drawingView"})
        await cmd("view.transform.reset", {"viewId": "drawingView"})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
        ids = [x.get("id") for x in (await cmd("element.drawing.list", {"elementId": bob})).get("drawings") or []]
        await cmd("element.drawingLock.set", {"drawingIds": ids, "locked": False})
        await cmd("tool.snapToContour.set", {"enabled": snap})
        r = await cmd("draw.rectangle.add", {"from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40}, "layer": "new"})
        c44b["sid"] = (r.get("strokeIds") or [None])[0]
        c44b["drawing"] = await current_drawing_id()
        await cmd("draw.selection.set", {"by": "ids", "ids": [c44b["sid"]], "mode": "replace"})
        await cmd("draw.pointSelection.set", {"points": [{"strokeId": c44b["sid"], "anchor": 1}] if points else []})
        c44b["box"] = (await cmd("draw.selection.get", {})).get("bounds") or {}
        # Reposition All's box is the drawing's (SI-189): earlier rows leave other strokes in it.
        if tool == "repositionAll":
            c44b["box"] = (await cmd("draw.bounds.get", {})).get("bounds") or c44b["box"]
        if locked:
            await cmd("element.drawingLock.set", {"drawingIds": [c44b["drawing"]], "locked": True})
        if lock_all:
            await cmd("element.drawingLock.set", {"drawingIds": ids, "locked": True})
        await cmd("tool.active.set", {"toolId": tool})
        await asyncio.sleep(0.8)

    async def summary_state():
        answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
        n = McpTable.node((answer.get("result") or answer).get("root") or {}, "drawingView.canvas") or {}
        try:
            v = json.loads(n.get("value") or "{}")
        except json.JSONDecodeError:
            v = {}
        return {"drawing": await cmd("draw.drawing.get", {}), "toolBox": v.get("toolBox")}

    async def square_state():
        return {"anchors": await anchors_of(c44b["sid"]), "drawing": await cmd("draw.drawing.get", {})}

    def corner_pts(dx, dy, out=0.0):
        async def pts():
            m = await view_map()
            b = c44b["box"]
            x, y = to_view(m, b["x"] + b["width"], b["y"] + b["height"])
            x, y = x + out, y - out
            return [(x, y), (x + dx / 2, y + dy / 2), (x + dx, y + dy)]
        return pts

    def anchor_pts(k, dx, dy):
        async def pts():
            m = await view_map()
            a = (await anchors_of(c44b["sid"]))[k]
            x, y = to_view(m, *a)
            return [(x, y), (x + dx / 2, y + dy / 2), (x + dx, y + dy)]
        return pts

    def gesture_failed(code):
        return lambda: (t.gesture_record or {}).get("code") == code

    rows.append({"name": "Contour Editor › Snap to Contour on, then a drag",
                 "spec": f"{spec_line('draw.point.move')}; 02 §7.1.2 lines 450, 461; §8.9 (SI-187: the setting made explicit)",
                 "action": ("gesture", "drawingView", "contourEditor", anchor_pts(0, 14.0, -5.0), []),
                 "expect": ("draw.point.move", "points [square, 0], delta (14, 5) du, snap true"), "label": "Contour Editing",
                 "match": lambda prm, b: (prm.get("points") == [{"strokeId": c44b["sid"], "anchor": 0}] and prm.get("snap") is True
                                          and near((prm.get("delta") or {}).get("x", 0), 14.0)
                                          and near((prm.get("delta") or {}).get("y", 0), 5.0)),
                 "setup": lambda: tool_fixture("contourEditor", snap=True), "state": square_state,
                 "effect": lambda b, a, k: a["anchors"][0] != b["anchors"][0], "disabled": None})
    rows.append({"name": "Contour Editor › Delete", "spec": f"{spec_line('draw.point.delete')}; 02 §7.1.2 line 457 (SI-184)",
                 "action": ("key", 0x2E, "Delete"), "expect": ("draw.point.delete", {}), "label": "Contour Editing",
                 "setup": lambda: tool_fixture("contourEditor", points=True), "state": square_state,
                 "effect": lambda b, a, k: len(a["anchors"]) == len(b["anchors"]) - 1, "disabled": None})
    # Ruling D-83 item 3 (C44B-R2S-03): the person's key and Tool options edits follow the gesture path's rule. The
    # element is locked in the Camera view, the active view: refused, nothing changes.
    async def camera_locked(setup):
        await setup()
        await cmd("window.panel.set", {"panelId": "cameraView", "visible": True})
        await cmd("view.active.set", {"viewId": "cameraView"})
        await cmd("element.lock.set", {"elementIds": [bob], "locked": True})
        await asyncio.sleep(0.5)

    async def camera_unlocked():
        await close_dialogs()
        await cmd("element.lock.set", {"elementIds": [bob], "locked": False})
        await cmd("view.active.set", {"viewId": "drawingView"})

    rows.append({"name": "Contour Editor › Delete in the Camera view, element locked",
                 "spec": f"{spec_line('draw.point.delete')}; 05 §6.6, 04 §10.4; D-80; D-83 item 3 (refused, nothing sent, nothing changes)",
                 "action": ("key", 0x2E, "Delete", "cameraView"), "expect": None, "label": None,
                 "setup": lambda: camera_locked(lambda: tool_fixture("contourEditor", points=True)), "state": square_state,
                 "effect": lambda b, a, k: a == b, "disabled": None, "after": camera_unlocked})
    # Ruling D-87 (C44B-R3-01): the person is told why, on the status line, for a key and for a native menu item as for
    # a gesture or a panel. The status line is cleared first, so the row reads what this action put there.
    def status_cleared(setup):
        async def run():
            await setup()
            t.cdp.js("window.dispatchEvent(new CustomEvent('tt-status-line', { detail: null }))")
            await asyncio.sleep(0.3)
        return run

    async def square_and_status():
        st = await square_state()
        st["status"] = t.cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? ''")
        return st

    def told(b, a, k):
        return a["anchors"] == b["anchors"] and a["drawing"] == b["drawing"] and "element is locked" in (a["status"] or "")

    rows.append({"name": "Contour Editor › Delete by key in the Camera view, element locked: the status line says why",
                 "spec": f"{spec_line('draw.point.delete')}; D-83 item 3; D-87 (the refusal's reason on the status line)",
                 "action": ("key", 0x2E, "Delete", "cameraView"), "expect": None, "label": None,
                 "setup": status_cleared(lambda: camera_locked(lambda: tool_fixture("contourEditor", points=True))),
                 "state": square_and_status, "effect": told, "disabled": None, "osOnly": True, "after": camera_unlocked,
                 "mcpReason": "the status line is the window's: an agent's key answers the refusal to the agent"})
    rows.append({"name": "Edit › Delete (native menu) in the Camera view, element locked: the status line says why",
                 "spec": f"{spec_line('edit.delete')}; SI-148 (the drawing tools act on the drawing's selection); D-83 item 3; D-87",
                 "action": ("menu", ["Edit", "Delete"]), "expect": ("edit.delete", "the drawing's selection; refused"),
                 "match": lambda prm, b: True, "label": None,
                 "setup": status_cleared(lambda: camera_locked(lambda: tool_fixture("select"))),
                 "state": square_and_status, "effect": told, "disabled": None, "osOnly": True, "after": camera_unlocked,
                 "mcpReason": "the status line is the window's: an agent's call answers the refusal to the agent"})
    rows.append({"name": "Contour Editor › Delete with no anchor selected",
                 "spec": f"{spec_line('draw.point.delete')}; 02 §7.1.2 line 457; C41-R2-09 (a refused key is consumed silently)",
                 "action": ("key", 0x2E, "Delete"), "expect": None, "label": None,
                 "setup": lambda: tool_fixture("contourEditor"), "state": square_state,
                 "effect": lambda b, a, k: a == b, "disabled": None})
    rows.append({"name": "Perspective › corner drag", "spec": f"{spec_line('draw.envelope.apply')}; 02 §7.1.3 lines 468-473 (SI-188)",
                 "action": ("gesture", "drawingView", "perspective", corner_pts(-20.0, 0.0), []),
                 "expect": ("draw.envelope.apply", "the top-right corner 20 du left, the others kept, mapping auto"),
                 "label": "Perspective Tool",
                 "match": lambda prm, b: (prm.get("mapping") == "auto" and len(prm.get("corners") or []) == 4
                                          and near(prm["corners"][2]["x"], prm["corners"][1]["x"] - 20.0)
                                          and near(prm["corners"][2]["y"], prm["corners"][3]["y"])
                                          and near(prm["corners"][0]["y"], prm["corners"][1]["y"])),
                 "setup": lambda: tool_fixture("perspective"), "state": square_state,
                 "effect": lambda b, a, k: a["drawing"] != b["drawing"], "disabled": None})

    def side_pts(dx, dy):
        async def pts():
            m = await view_map()
            b = c44b["box"]
            x, y = to_view(m, b["x"] + b["width"] / 2, b["y"] + b["height"])
            return [(x, y), (x + dx / 2, y + dy / 2), (x + dx, y + dy)]
        return pts

    rows.append({"name": "Perspective › alternate side drag",
                 "spec": f"{spec_line('draw.envelope.apply')}; 02 §7.1.3 line 470 (SI-188: symmetric about the side's middle)",
                 "action": ("gesture", "drawingView", "perspective", side_pts(15.0, -4.0), ["alt"]),
                 "expect": ("draw.envelope.apply", "the top corners spread 15 du each way and rise 4 du"), "label": "Perspective Tool",
                 "match": lambda prm, b: (len(prm.get("corners") or []) == 4
                                          and near(prm["corners"][2]["x"] - prm["corners"][1]["x"], 15.0)
                                          and near(prm["corners"][3]["x"] - prm["corners"][0]["x"], -15.0)
                                          and near(prm["corners"][2]["y"], prm["corners"][3]["y"])),
                 "setup": lambda: tool_fixture("perspective"), "state": square_state,
                 "effect": lambda b, a, k: a["drawing"] != b["drawing"], "disabled": None})
    async def missed_then_marquee():
        """D-76 item 3: a press off the box (a marquee with nothing inside: the selection empties, the box goes), then a
        marquee around the square with Perspective still active (the square selected again, the box back)."""
        await tool_fixture("perspective")
        m = await view_map()
        b = c44b["box"]
        x0, y0 = to_view(m, b["x"] + b["width"] + 40, b["y"] + b["height"] + 30)
        await t.input_gesture("drawingView", "perspective", [(x0, y0), (x0 - 5, y0), (x0 - 10, y0)], [])
        await asyncio.sleep(0.8)
        c44b["afterMiss"] = (await cmd("draw.selection.get", {})).get("selectedIds") or []
        (ax, ay), (bx, by) = to_view(m, b["x"] - 20, b["y"] - 20), to_view(m, b["x"] + b["width"] + 20, b["y"] + b["height"] + 20)
        await t.input_gesture("drawingView", "perspective", [(ax, ay), ((ax + bx) / 2, (ay + by) / 2), (bx, by)], [])
        await asyncio.sleep(0.8)
        sel = await cmd("draw.selection.get", {})
        c44b["afterMarquee"] = sel.get("selectedIds") or []
        # The marquee also takes the earlier rows' strokes inside it: the handles are on the new selection's box.
        c44b["box"] = sel.get("bounds") or c44b["box"]

    rows.append({"name": "Perspective › a missed press, then a marquee and a corner drag",
                 "spec": f"{spec_line('draw.envelope.apply')}; 02 §7.1.3 lines 468-473; SI-188 (a drag off the handles selects); D-76 item 3",
                 "action": ("gesture", "drawingView", "perspective", corner_pts(-20.0, 0.0), []),
                 "expect": ("draw.envelope.apply", "after the miss emptied the selection and the marquee selected the square again: the corner drag"),
                 "label": "Perspective Tool",
                 "match": lambda prm, b: prm.get("mapping") == "auto" and len(prm.get("corners") or []) == 4,
                 "setup": missed_then_marquee, "state": square_state,
                 "effect": lambda b, a, k: (a["drawing"] != b["drawing"] and c44b.get("afterMiss") == []
                                            and c44b["sid"] in (c44b.get("afterMarquee") or [])),
                 "disabled": None})
    rows.append({"name": "Perspective › locked drawing",
                 "spec": f"{spec_line('draw.envelope.apply')}; 02 line 414; design note 4 §7 (grey handles, the kernel's refusal)",
                 "action": ("gesture", "drawingView", "perspective", corner_pts(-20.0, 0.0), []),
                 # The refused gesture commits nothing: the window's record holds the refusal (`drawing.locked`).
                 "expect": None, "label": None,
                 "setup": lambda: tool_fixture("perspective", locked=True), "state": summary_state,
                 "effect": lambda b, a, k: (a["drawing"] == b["drawing"] and (b.get("toolBox") or {}).get("locked") is True
                                            and gesture_failed("drawing.locked")()),
                 "disabled": None})

    def inside_pts(dx, dy):
        async def pts():
            m = await view_map()
            b = c44b["box"]
            x, y = to_view(m, b["x"] + b["width"] / 3, b["y"] + b["height"] / 3)
            return [(x, y), (x + dx / 2, y + dy / 2), (x + dx, y + dy)]
        return pts

    rows.append({"name": "Reposition All Drawings › offset drag",
                 "spec": f"{spec_line('draw.repositionAll.apply')}; 02 §7.1.4 lines 478-481 (SI-189)",
                 "action": ("gesture", "drawingView", "repositionAll", inside_pts(30.0, -10.0), []),
                 "expect": ("draw.repositionAll.apply", "translate (30, 10) du"), "label": "Reposition All Drawings",
                 "match": lambda prm, b: (set(prm) == {"translate"} and near(prm["translate"]["x"], 30.0)
                                          and near(prm["translate"]["y"], 10.0)),
                 "setup": lambda: tool_fixture("repositionAll"), "state": square_state,
                 "effect": lambda b, a, k: a["drawing"] != b["drawing"], "disabled": None})
    rows.append({"name": "Reposition All Drawings › rotation drag",
                 "spec": f"{spec_line('draw.repositionAll.apply')}; 02 §7.1.4 line 479 (SI-141 item 3: the rotation zone)",
                 "action": ("gesture", "drawingView", "repositionAll", corner_pts(-30.0, -20.0, out=10.0), []),
                 "expect": ("draw.repositionAll.apply", "rotate about the box's centre"), "label": "Reposition All Drawings",
                 "match": lambda prm, b: set(prm) == {"rotate", "pivot"} and abs(prm["rotate"]) > 0.0,
                 "setup": lambda: tool_fixture("repositionAll"), "state": square_state,
                 "effect": lambda b, a, k: a["drawing"] != b["drawing"], "disabled": None})
    rows.append({"name": "Reposition All Drawings › every drawing locked",
                 "spec": f"{spec_line('draw.repositionAll.apply')}; 02 line 414; SI-189 (refused only when nothing can move)",
                 "action": ("gesture", "drawingView", "repositionAll", inside_pts(30.0, -10.0), []),
                 "expect": None, "label": None,
                 "setup": lambda: tool_fixture("repositionAll", lock_all=True), "state": summary_state,
                 "effect": lambda b, a, k: (a["drawing"] == b["drawing"] and (b.get("toolBox") or {}).get("locked") is True
                                            and gesture_failed("drawing.nothingToDo")()),
                 "disabled": None})

    # The Contour Editor's selected line (SI-196): one pencil line selected, the Tool options page shows its properties.
    async def line_shown():
        await tool_fixture("contourEditor")
        r = await cmd("draw.line.add", {"from": {"x": -80, "y": 60}, "to": {"x": 80, "y": 70}, "layer": "new"})
        c44b["line"] = (r.get("strokeIds") or [None])[0]
        await cmd("draw.selection.set", {"by": "ids", "ids": [c44b["line"]], "mode": "replace"})
        await cmd("window.panel.set", {"panelId": "properties", "visible": True})
        await asyncio.sleep(0.8)

    async def line_state():
        d = await cmd("draw.drawing.get", {"flatten": True})
        n = next((x for x in d.get("nodes") or [] if x.get("id") == c44b.get("line")), {}) or {}
        return {"kind": n.get("kind"), "thickness": (n.get("lineStyle") or {}).get("thickness")}

    rows.append({"name": "Tool options › Contour Editor: line invisible",
                 "spec": f"{spec_line('draw.stroke.set')} (label \"Edit Stroke\"); 02 §8 line properties (SI-196)",
                 "action": ("dom", "toolOptions.selectedLine.invisible"),
                 "expect": lambda b: ("draw.stroke.set", {"strokeId": f"{c44b['drawing']}/{c44b['line']}",
                                                          "kind": "pencil" if b.get("kind") == "invisible" else "invisible"}),
                 "label": "Edit Stroke", "setup": line_shown, "state": line_state, "toggle": True,
                 "effect": lambda b, a, k: a.get("kind") != b.get("kind"), "disabled": None})
    rows.append({"name": "Tool options › Contour Editor: line thickness",
                 "spec": f"{spec_line('draw.stroke.set')} (label \"Edit Stroke\"); 02 §8 line properties (SI-196); D-61",
                 "action": ("none",), "custom": typed_flow("toolOptions.selectedLine.thickness", "4.5"),
                 "expect": lambda b: ("draw.stroke.set", {"strokeId": f"{c44b['drawing']}/{c44b['line']}", "thickness": 4.5}),
                 "label": "Edit Stroke", "setup": line_shown, "state": line_state,
                 "effect": lambda b, a, k: a.get("thickness") == 4.5, "disabled": None,
                 "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})
    rows.append({"name": "Tool options › Contour Editor: line invisible in the Camera view, element locked",
                 "spec": f"{spec_line('draw.stroke.set')}; 05 §6.6, 04 §10.4; D-80; D-83 item 3 (refused, no undo step, nothing changes)",
                 "action": ("dom", "toolOptions.selectedLine.invisible"),
                 "expect": lambda b: ("draw.stroke.set", {"strokeId": f"{c44b['drawing']}/{c44b['line']}", "kind": "invisible"}),
                 "label": None, "setup": lambda: camera_locked(line_shown), "state": line_state,
                 "effect": lambda b, a, k: a == b, "disabled": None, "osOnly": True, "after": camera_unlocked,
                 "mcpReason": "an agent's direct call addresses the element by id and still acts (05 §6.6): the rule is the person's"})

    # The Text panel formatting the text the Text tool highlights (design note 5 §6): a session opened by the table's
    # agent connection (a Text tool click, `type_text`, then Shift+Home), so in the OS form the person's clicks format
    # the agent's session's highlight; the caret-only rows need the session's own origin and run in the MCP form.
    async def dock_settled(panel_id, visible):
        """A wait for a state (D-45): the dock shows `panel_id`'s tab or not, as just set, and the Drawing view's canvas
        has drawn. The window rebuilds the dock's grid on every arrangement change (`applyPlan`), so hiding or showing a
        panel remounts the view's canvas, and a gesture sent meanwhile can reach the canvas being unmounted, which
        refuses it (`ui.viewNotFound`, `windowClosed`; SI-141): run 45020557010, macOS, where the 0.8 s pause of
        `tool_fixture` was not enough."""
        start = time.monotonic()
        last = {}
        while time.monotonic() - start < 15.0:
            answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
            root = (answer.get("result") or answer).get("root") or {}
            tab = McpTable.node(root, f"tab.{panel_id}")
            try:
                last = json.loads((McpTable.node(root, "drawingView.canvas") or {}).get("value") or "{}")
            except json.JSONDecodeError:
                last = {}
            if (tab is not None) == visible and (last.get("drawn") or 0) > 0:
                return
            await asyncio.sleep(0.25)
        raise RuntimeError(f"the dock did not settle (tab.{panel_id} shown: {visible}); {json.dumps(last)[:300]}")

    async def text_session(highlight=True, two_runs=False, panel_after=False):
        # A fresh session on a fresh object: the last row's session ends with its tool, its objects go.
        await cmd("tool.active.set", {"toolId": "select"})
        nodes = (await cmd("draw.drawing.get", {"flatten": True})).get("nodes") or []
        old = [n.get("id") for n in nodes if "text" in n and "runs" in n]
        if old:
            await cmd("draw.object.delete", {"ids": old})
        # The Text panel first: showing it after the view could take the view's place in the dock. With `panel_after`
        # (D-85 item 2) it is hidden while the session opens and shown once it is open, so it mounts after the session.
        await cmd("window.panel.set", {"panelId": "text", "visible": not panel_after})
        await tool_fixture("text")
        await dock_settled("text", not panel_after)
        m = await view_map()
        x, y = to_view(m, -50, 75)
        env = await e2e.call(t.s, "pointer", {"view": "drawingView", "tool": "text",
                                              "events": [{"type": "down", "x": x, "y": y}, {"type": "up", "x": x, "y": y}]})
        res = env.get("result") or {}
        add = next((c for c in res.get("commands") or [] if c.get("commandId") == "draw.text.add"), {}) or {}
        c44b["text"] = ((add.get("envelope") or {}).get("result") or {}).get("textId")
        if not c44b["text"]:
            nodes = (await cmd("draw.drawing.get", {"flatten": True})).get("nodes") or []
            c44b["text"] = next((n.get("id") for n in reversed(nodes) if "text" in n and "runs" in n), None)
        if not c44b["text"]:
            raise RuntimeError(f"the Text tool's click made no text object: {json.dumps(env)[:400]}")
        await e2e.call(t.s, "type_text", {"text": "Hello"})
        if two_runs:
            await cmd("draw.textFormat.set", {"textId": c44b["text"], "start": 0, "length": 2, "bold": True})
        if highlight:
            await e2e.call(t.s, "key", {"keys": "Shift+Home"})
        if panel_after:
            await cmd("window.panel.set", {"panelId": "text", "visible": True})
        # A wait for a state (D-45): the panel shows the session's role.
        want = "Selected text" if highlight else "Next typed text"
        start = time.monotonic()
        while time.monotonic() - start < 15.0:
            answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
            n = McpTable.node((answer.get("result") or answer).get("root") or {}, "text.role") or {}
            if n.get("label") == want:
                break
            await asyncio.sleep(0.25)
        await asyncio.sleep(0.3)

    async def text_runs():
        d = await cmd("draw.drawing.get", {"flatten": True})
        n = next((x for x in d.get("nodes") or [] if x.get("id") == c44b.get("text")), {}) or {}
        runs = n.get("runs") or [{}]
        paras = n.get("paragraphs") or [{}]
        r0, p0 = runs[0], paras[0]
        return {"bold": r0.get("bold"), "italic": r0.get("italic"), "autoKern": r0.get("autoKern"),
                "align": p0.get("align"), "baseline": r0.get("baseline"), "runs": runs, "paragraphs": paras,
                "text": n.get("text")}

    def fmt(field, value):
        return ("draw.textFormat.set", {"drawingId": c44b["drawing"], "textId": c44b["text"], "start": 0, "length": 5,
                                        field: value})

    for fmt_flag in ("bold", "italic", "autoKern"):
        rows.append({"name": f"Text panel (selected text) › {fmt_flag}",
                     "spec": f"{spec_line('draw.textFormat.set')} (\"Text Property Modified\"); 02 §7.6.1 lines 677-678",
                     "action": ("dom", f"text.{fmt_flag}"),
                     "expect": (lambda f: lambda b: fmt(f, not b.get(f)))(fmt_flag), "label": "Text Property Modified",
                     "setup": text_session, "state": text_runs, "toggle": True,
                     "effect": (lambda f: lambda b, a, k: a.get(f) == (not b.get(f)))(fmt_flag), "disabled": None})
    # A choice other than the current one (the defaults rows above may have left New text centred or superscript).
    def choice_session(key_, values):
        async def run():
            await text_session()
            cur = (await text_runs()).get(key_)
            c44b[f"target.{key_}"] = next(v for v in values if v != cur)
        return run

    for key_, values in (("align", ("centre", "right")), ("baseline", ("superscript", "subscript"))):
        rows.append({"name": f"Text panel (selected text) › {key_}",
                     "spec": f"{spec_line('draw.textFormat.set')} (\"Text Property Modified\"); 02 §7.6.1",
                     "action": (lambda k_: lambda: ("select", f"text.{k_}", c44b[f"target.{k_}"]))(key_),
                     "expect": (lambda k_: lambda b: fmt(k_, c44b[f"target.{k_}"]))(key_), "label": "Text Property Modified",
                     "setup": choice_session(key_, values), "state": text_runs,
                     "effect": (lambda k_: lambda b, a, k: a.get(k_) == c44b[f"target.{k_}"])(key_), "disabled": None})
    # Values other than those the defaults rows above type (new text takes the defaults).
    for ident, typed, field, value in (("text.size", "52", "size", 52), ("text.font", "Verdana", "font", "Verdana"),
                                       ("text.kerning", "7", "kerning", 7), ("text.leftMargin", "14", "leftMargin", 14),
                                       ("text.rightMargin", "9", "rightMargin", 9), ("text.indent", "6", "indent", 6),
                                       ("text.lineSpacing", "5", "lineSpacing", 5)):
        rows.append({"name": f"Text panel (selected text) › {field} (typed)",
                     "spec": f"{spec_line('draw.textFormat.set')} (\"Text Property Modified\"); 02 §7.6.1; D-61",
                     "action": ("none",), "custom": text_field_flow(ident, typed),
                     "expect": (lambda f_, v_: lambda b: fmt(f_, v_))(field, value), "label": "Text Property Modified",
                     "setup": text_session, "state": text_runs,
                     "effect": lambda b, a, k: a != b, "disabled": None,
                     "mcpReason": "a typed value is the person's input; the field's declared reference is the current value"})

    async def carried():
        # The next keystroke carries the pending field (SI-195): its run is bold.
        await e2e.call(t.s, "type_text", {"text": "!"})
        st = await text_runs()
        last = (st.get("runs") or [{}])[-1]
        t.run.check(last.get("bold") is True and last.get("length") == 1,
                    "D-39 Text panel (caret) › bold: the next typed character carries it (SI-195)", st.get("runs"))

    rows.append({"name": "Text panel (caret) › bold",
                 "spec": f"{spec_line('draw.textFormat.set')}; 02 §7.6.1 lines 677-679 (SI-195: no step; the next keystroke)",
                 "action": ("dom", "text.bold"),
                 "expect": lambda b: ("draw.textFormat.set", {"drawingId": c44b["drawing"], "textId": c44b["text"], "start": 5,
                                                              "length": 0, "bold": True}),
                 "label": None, "setup": lambda: text_session(highlight=False), "state": text_runs,
                 "effect": lambda b, a, k: a == b, "disabled": None, "after": carried,
                 "mcpOnly": True, "osReason": "the pending field belongs to the session's own origin (the table's agent "
                                             "connection opened it); the person's own session is the three-way script's"})

    rows.append({"name": "Text panel (caret) › opened while editing, then Bold, then a keystroke",
                 "spec": f"{spec_line('draw.textFormat.set')}; 02 §7.6.1 lines 677-679; D-85 item 2 (C44B-R2-02: a panel "
                         "that mounts after the session began reads it)",
                 "action": ("dom", "text.bold"),
                 "expect": lambda b: ("draw.textFormat.set", {"drawingId": c44b["drawing"], "textId": c44b["text"], "start": 5,
                                                              "length": 0, "bold": True}),
                 "label": None, "setup": lambda: text_session(highlight=False, panel_after=True), "state": text_runs,
                 "effect": lambda b, a, k: a == b, "disabled": None, "after": carried,
                 "mcpOnly": True, "osReason": "the pending field belongs to the session's own origin (the table's agent "
                                             "connection opened it); the person's own session is the three-way script's"})

    async def mixed_shown():
        answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
        root = (answer.get("result") or answer).get("root") or {}
        return {"bold": (McpTable.node(root, "text.bold") or {}).get("value"),
                "italic": (McpTable.node(root, "text.italic") or {}).get("value"),
                "role": (McpTable.node(root, "text.role") or {}).get("label")}

    async def typing_setup():
        """A real click on empty canvas with the Text tool: a new text object and its session (design note 5 §2)."""
        await cmd("tool.active.set", {"toolId": "select"})
        # The Text panel's rows leave a text object at the click's place: the canvas is emptied of text first.
        nodes = (await cmd("draw.drawing.get", {"flatten": True})).get("nodes") or []
        old = [n.get("id") for n in nodes if "text" in n and "runs" in n]
        if old:
            await cmd("draw.object.delete", {"ids": old})
        await tool_fixture("text")
        m = await view_map()
        x, y = to_view(m, -50, 75)
        await t.input_gesture("drawingView", "text", [(x, y), (x, y)], [])
        await asyncio.sleep(1.0)

    async def typing_flow():
        """Real typing into the canvas's editor (design note 5 §4)."""
        c44b["focus"] = t.cdp.js("(() => { const e = document.activeElement; return e ? (e.getAttribute('data-tt-id') || e.tagName) : null; })()")
        type_text("Hi")
        await asyncio.sleep(1.0)
        return f"'Hi' typed by real keys into the focused editor (focus: {c44b['focus']})"

    async def typed_texts():
        nodes = (await cmd("draw.drawing.get", {"flatten": True})).get("nodes") or []
        return sorted(n.get("text") for n in nodes if "text" in n and "runs" in n)

    rows.append({"name": "Text tool › click, then typing in the editor",
                 "spec": f"{spec_line('draw.text.set')} (\"Typing\"); 02 §7.6 lines 669-670; design note 5 §4; SI-191",
                 "action": ("none",), "custom": typing_flow,
                 # The keystrokes reach the kernel through `text_input` (not `run_command`): one "Typing" step.
                 "expect": None, "label": "Typing",
                 "setup": typing_setup, "state": typed_texts,
                 "effect": lambda b, a, k: "Hi" in a, "disabled": None,
                 "mcpReason": "real keys typed into the canvas's editor; an agent types with type_text (the Text panel rows)"})

    async def typed_hi():
        """A real click on empty canvas with the Text tool, then "Hi" typed by real keys (one Typing step)."""
        await typing_setup()
        type_text("Hi")
        await asyncio.sleep(1.0)

    async def undo_in_editor():
        """SI-193 (finding C44B-R1S-04, ruling D-78 item 5): Ctrl+Z pressed with the canvas's editor focused."""
        c44b["focus"] = t.cdp.js("(() => { const e = document.activeElement; return e ? (e.getAttribute('data-tt-id') || e.tagName) : null; })()")
        key(0x5A, 0x11)
        await asyncio.sleep(1.0)
        return f"Ctrl+Z pressed by real keys in the focused editor (focus: {c44b['focus']})"

    rows.append({"name": "Text tool › Primary+Z in the editor undoes the typing (the document's undo)",
                 "spec": "SI-193 (Primary+Z is the document's undo while text is edited in a view); 01 §8.4; finding C44B-R1S-04",
                 "action": ("none",), "custom": undo_in_editor,
                 # The keymap sends the document's undo (the editor's text area keeps no history of its own).
                 "expect": ("edit.undo", "the document's undo, sent by the keymap"), "label": None,
                 "match": lambda prm, b: True,
                 "setup": typed_hi, "state": typed_texts,
                 "effect": lambda b, a, k: any("Hi" in x for x in b) and not any("Hi" in x for x in a), "disabled": None,
                 "mcpReason": "real keys in the canvas's editor; the kernel's resolution of the chord in that field is "
                              "c44b_text.rs in_the_canvas_text_editor_undo_is_the_documents"})

    rows.append({"name": "Text panel (selected text) › a range over two runs shows Mixed",
                 "spec": "02 §7.6.1; design note 5 §6 (a field that differs over the range is Mixed)",
                 "action": ("none",), "expect": None, "label": None,
                 "setup": lambda: text_session(two_runs=True), "state": mixed_shown,
                 "effect": lambda b, a, k: a.get("bold") == "mixed" and a.get("italic") == "false" and a.get("role") == "Selected text",
                 "disabled": None})

    async def agent_bold():
        await text_session()
        await cmd("draw.textFormat.set", {"textId": c44b["text"], "start": 0, "length": 5, "italic": True})
        await asyncio.sleep(0.8)

    rows.append({"name": "Text panel (selected text) › an agent's change is shown",
                 "spec": "02 §7.6.1; D-40 (an agent's draw.textFormat.set shows in the panel)",
                 "action": ("none",), "expect": None, "label": None, "setup": agent_bold, "state": mixed_shown,
                 "effect": lambda b, a, k: a.get("italic") == "true", "disabled": None})

    # ----- C4.4a: the drawing inspector, the Properties panel's Drawing page (02 §9; design note 1 §6) -----
    async def inspector_shown():
        await cmd("window.panel.set", {"panelId": "properties", "visible": True})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
        await asyncio.sleep(0.6)
        t.click("properties.page.drawing")
        await asyncio.sleep(0.6)

    async def preview_state():
        return (await cmd("prefs.get", {"keys": ["drawing.inspectorPreview"]})).get("values") or {}

    async def drawings_of_bob():
        return await cmd("element.drawing.list", {"elementId": bob})

    def first_drawing(st):
        return ((st.get("drawings") or [{}])[0])

    rows.append({"name": "Drawing inspector › Show preview", "spec": f"{spec_line('draw.inspectorPreview.set')}; 02 §9",
                 "action": ("dom", "inspector.preview"),
                 "expect": lambda b: ("draw.inspectorPreview.set", {"visible": b.get("drawing.inspectorPreview") is False}),
                 "label": None, "setup": inspector_shown, "state": preview_state, "toggle": True,
                 "effect": lambda b, a, k: a.get("drawing.inspectorPreview") != b.get("drawing.inspectorPreview"),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the Drawing page opens with a click on its tab, the window's own state that real input sets"})

    async def rename_drawing_flow():
        front()
        t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"inspector.name\"]'); e.focus(); e.select(); return true; })()")
        type_text("D39 key")
        key(0x0D)
        return "the name typed in the focused field, then a real Enter"

    rows.append({"name": "Drawing inspector › rename", "spec": f"{spec_line('draw.drawing.rename')} (label \"Rename Drawing\"); 02 §9",
                 "action": ("none",), "custom": rename_drawing_flow,
                 "expect": lambda b: ("draw.drawing.rename", {"drawingId": first_drawing(b).get("id"), "name": "D39 key"}),
                 "label": "Rename Drawing", "setup": inspector_shown, "state": drawings_of_bob,
                 "effect": lambda b, a, k: first_drawing(a).get("name") == "D39 key", "disabled": None,
                 "mcpReason": "the Drawing page opens with a click on its tab, and the name is typed"})

    # ----- C4.4a: the main toolbar's camera list (01 §5.7; design note 1 §8) -----
    cam_target: dict = {}

    async def cameras_state():
        listed = (await cmd("anim.camera.list", {})).get("cameras") or []
        return {"cameras": listed, "current": (await cmd("anim.camera.current.get", {})).get("cameraId")}

    async def two_cameras():
        st = await cameras_state()
        if len(st["cameras"]) < 2:
            await cmd("anim.camera.create", {"name": "D39 Wide"})
            st = await cameras_state()
        cam_target["id"] = next(c["id"] for c in st["cameras"] if c["id"] != st["current"])
        await asyncio.sleep(0.6)

    rows.append({"name": "main toolbar › camera list", "spec": f"{spec_line('anim.camera.current.set')} (label \"Set Current Camera\"); 01 §5.7",
                 "action": lambda: ("select", "mainToolbar.cameraList", cam_target["id"]),
                 "expect": lambda b: ("anim.camera.current.set", {"cameraId": cam_target["id"]}), "label": "Set Current Camera",
                 "setup": two_cameras, "state": cameras_state,
                 "effect": lambda b, a, k: a["current"] == cam_target["id"] != b["current"], "disabled": None})

    # ----- C4.4a: Window › Customize Toolbar… (01 §5.7; design note 1 §7): the sheet's Apply sends the items -----
    async def toolbar_items():
        listed = await cmd("window.toolbar.list", {})
        listed = listed if isinstance(listed, list) else []
        return next((x.get("items") for x in listed if x.get("toolbarId") == "main"), [])

    async def toolbar_reset():
        await cmd("window.toolbar.items.reset", {})
        await asyncio.sleep(0.4)

    tb_before: dict = {}

    async def customize_flow():
        tb_before["items"] = await toolbar_items()
        choose_menu(["Window", "Customize Toolbar"])
        await asyncio.sleep(1.0)
        t.clear()
        t.click("toolbarSheet.item.0")
        t.click("toolbarSheet.remove")
        await asyncio.sleep(0.3)
        t.click("toolbarSheet.submit")
        await asyncio.sleep(1.0)
        return "real native menu Window › Customize Toolbar, the first item removed, a real click on Apply"

    rows.append({"name": "Window › Customize Toolbar", "spec": f"{spec_line('window.toolbar.items.set')}; 01 §5.7 lines 445-464",
                 "action": ("none",), "custom": customize_flow,
                 "expect": lambda b: ("window.toolbar.items.set", {"toolbarId": "main", "items": b[1:]}), "label": None,
                 "setup": toolbar_reset, "state": toolbar_items,
                 "effect": lambda b, a, k: a == b[1:], "disabled": None, "after": toolbar_reset,
                 "mcpReason": "the sheet opens from the native menu, which only real input reaches"})

    # ----- C4.4a: the views' context menus' edit items (01 §6; 02 §4.4; D-40 answer 12; design note 1 §9) -----
    def in_bob(*steps):
        # Bob's drawing current whatever the rows before chose (the drawing steps act on the current drawing).
        async def run():
            await cmd("app.context.set", {"elementId": bob, "frame": 1})
            await setup(*steps)()
        return run

    async def edit_state():
        d = await drawing()
        sel = await cmd("draw.selection.get", {})
        clip = (await e2e.run_cmd(t.s, "edit.clipboard.get", {})).get("result") or {}
        return {"strokes": len(strokes_of(d)), "selected": len(sel.get("ids") or sel.get("selectedIds") or []),
                "clipboard": json.dumps(clip, sort_keys=True)[:4000]}

    async def deselect():
        await cmd("draw.selection.set", {"by": "none"})

    async def copy_left_only():
        d = await drawing()
        await cmd("draw.selection.set", {"by": "ids", "ids": [strokes_of(d)[0]["id"]]})
        # The drawing's selection named: in the Camera view the focused context is the staging one (D-60 item 2).
        await cmd("edit.copy", {"context": "drawing"})

    async def copy_all():
        await select_all()
        await cmd("edit.copy", {"context": "drawing"})

    for item, label, command, spec_label, steps, eff in (
        ("cut", "Cut", "edit.cut", "Cut", [lambda: rect(0, 0), select_all], lambda b, a, k: a["strokes"] < b["strokes"]),
        ("copy", "Copy", "edit.copy", None, [lambda: rect(-150, 0), copy_left_only, lambda: rect(150, 0), select_all],
         lambda b, a, k: a["clipboard"] != b["clipboard"]),
        ("paste", "Paste", "edit.paste", "Paste", [lambda: rect(0, 0), copy_all], lambda b, a, k: a["strokes"] > b["strokes"]),
        ("selectAll", "Select All", "edit.selectAll", None, [lambda: rect(-100, 0), lambda: rect(100, 0), deselect],
         lambda b, a, k: b["selected"] == 0 and a["selected"] > 0),
        ("deselectAll", "Deselect All", "edit.deselectAll", None, [lambda: rect(0, 0), select_all],
         lambda b, a, k: b["selected"] > 0 and a["selected"] == 0),
    ):
        rows.append({"name": f"Drawing view context menu › {label}", "spec": f"{spec_line(command)}; 01 §6; 02 §4.4 lines 291-296",
                     "action": ("context", "drawingView.canvas", f"drawingView.drawingMenu.{item}"),
                     "expect": (command, {"context": "drawing"}),
                     "label": spec_label, "setup": in_bob(lambda: focus_view("drawingView"), *steps), "state": edit_state,
                     "effect": eff, "disabled": None})

    # D-60 item 2 (C44A-R1-02): the Camera view's Drawing family (a drawing tool active) acts on the drawing's
    # selection, never the staging one (01 §6.4). Each row starts with a staging selection the item must leave as it
    # was: Bob selected in staging (empty for Select All, which must not select the scene's elements).
    async def both_state():
        st = await edit_state()
        staging = await cmd("edit.selection.get", {"context": "staging"})
        els = (await e2e.run_cmd(t.s, "element.list", {})).get("result") or {}
        els = els.get("elements") if isinstance(els, dict) else els
        return {**st, "staging": sorted(staging.get("ids") or []), "elements": len(els or [])}

    async def camera_drawing_family():
        await focus_view("cameraView")
        # The family chosen last runs in the Camera view (SI-148): a drawing tool chosen now.
        await cmd("tool.active.set", {"toolId": "brush"})
        await cmd("tool.active.set", {"toolId": "select"})

    async def staging_bob():
        await cmd("edit.selection.set", {"context": "staging", "ids": [bob]})

    async def staging_none():
        await cmd("edit.selection.set", {"context": "staging", "ids": []})

    def kept(eff):
        return lambda b, a, k: eff(b, a, k) and a["staging"] == b["staging"] and a["elements"] == b["elements"]

    for item, label, command, spec_label, steps, eff in (
        ("cut", "Cut", "edit.cut", "Cut", [lambda: rect(0, 0), select_all, staging_bob],
         lambda b, a, k: a["strokes"] < b["strokes"]),
        ("copy", "Copy", "edit.copy", None, [lambda: rect(-150, 0), copy_left_only, lambda: rect(150, 0), select_all, staging_bob],
         lambda b, a, k: a["clipboard"] != b["clipboard"]),
        ("paste", "Paste", "edit.paste", "Paste", [lambda: rect(0, 0), copy_all, staging_bob],
         lambda b, a, k: a["strokes"] > b["strokes"]),
        ("selectAll", "Select All", "edit.selectAll", None, [lambda: rect(-100, 0), lambda: rect(100, 0), deselect, staging_none],
         lambda b, a, k: b["selected"] == 0 and a["selected"] > 0),
        ("deselectAll", "Deselect All", "edit.deselectAll", None, [lambda: rect(0, 0), select_all, staging_bob],
         lambda b, a, k: b["selected"] > 0 and a["selected"] == 0),
    ):
        rows.append({"name": f"Camera view context menu (drawing tool) › {label}",
                     "spec": f"{spec_line(command)}; 01 §6.4; 02 §4.4 lines 291-296; D-60 item 2",
                     "action": ("context", "cameraView.canvas", f"cameraView.drawingMenu.{item}"),
                     "expect": (command, {"context": "drawing"}),
                     "label": spec_label, "setup": in_bob(camera_drawing_family, *steps), "state": both_state,
                     "effect": kept(eff), "disabled": None})

    # The Camera view's scene family (a scene tool running): the same items act on the staging selection.
    ann = {}

    async def scene_state():
        els = (await e2e.run_cmd(t.s, "element.list", {})).get("result") or {}
        els = els.get("elements") if isinstance(els, dict) else els
        sel = await cmd("edit.selection.get", {"context": "staging"})
        clip = (await e2e.run_cmd(t.s, "edit.clipboard.get", {})).get("result") or {}
        return {"elements": len(els or []), "selected": len(sel.get("ids") or []),
                "clipboard": json.dumps(clip, sort_keys=True)[:4000]}

    async def scene_ready():
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
        await clean()
        await focus_view("cameraView")
        # The family chosen last runs in the Camera view (SI-148): a scene tool chosen now, so the change is announced
        # even when Select was the scene tool already (a row before ran the Drawing family).
        await cmd("anim.tool.set", {"tool": "transform"})
        await cmd("anim.tool.set", {"tool": "select"})
        if not ann.get("id"):
            ann["id"] = ((await cmd("element.create", {"type": "drawing", "name": "Ann"})).get("elementIds") or [None])[0]
            await cmd("element.drawing.create", {"elementId": ann["id"], "name": "1", "exposeFrom": 1, "exposeTo": 24})
        await cmd("edit.selection.set", {"context": "staging", "ids": []})

    async def select_ann():
        await cmd("edit.selection.set", {"context": "staging", "ids": [ann["id"]]})

    async def copy_ann():
        await select_ann()
        await cmd("edit.copy", {})

    async def ann_back():
        # The cut element is pasted back for the rows after it.
        ann["id"] = None

    def scene_setup(*steps):
        async def run():
            await scene_ready()
            for st in steps:
                await st()
        return run

    for item, label, command, spec_label, steps, eff, after in (
        ("copy", "Copy", "edit.copy", None, [select_ann], lambda b, a, k: a["clipboard"] != b["clipboard"], None),
        ("selectAll", "Select All", "edit.selectAll", None, [], lambda b, a, k: b["selected"] == 0 and a["selected"] > 0, None),
        ("deselectAll", "Deselect All", "edit.deselectAll", None, [select_ann],
         lambda b, a, k: b["selected"] > 0 and a["selected"] == 0, None),
        ("paste", "Paste", "edit.paste", "Paste", [copy_ann], lambda b, a, k: a["elements"] > b["elements"], None),
        ("cut", "Cut", "edit.cut", "Cut", [select_ann], lambda b, a, k: a["elements"] < b["elements"], ann_back),
    ):
        rows.append({"name": f"Camera view context menu (scene tool) › {label}", "spec": f"{spec_line(command)}; 01 §6; D-40 answer 12",
                     "action": ("context", "cameraView.canvas", f"cameraView.sceneMenu.{item}"),
                     "expect": (command, {"context": "staging"}),
                     "label": spec_label, "setup": scene_setup(*steps), "state": scene_state, "effect": eff,
                     "disabled": None, **({"after": after} if after else {})})

    # M6 C6.1b: the scene family's own items (05 §3.2 lines 326-328; design note 4 §3.5): stacking order, collapse and
    # expand, the hierarchy navigation, attach and detach, lock and unlock all, the display options. A peg FlowP with
    # two children (Ann and Ann2); each row selects what its item acts on. The click sends the reference the kernel
    # completes (the staging selection, a toggle's next state), so each row matches the command and its own members.
    tree = {}

    async def tree_ready():
        await scene_ready()
        # Names of their own (the sample has an Ann; a reopened project keeps what an earlier row made).
        listed = (await e2e.run_cmd(t.s, "element.list", {})).get("result") or {}
        listed = listed.get("elements") if isinstance(listed, dict) else listed
        by_name = {e.get("name"): e.get("id") for e in listed or [] if isinstance(e, dict)}
        for name in ("Ann", "Ann2", "FlowP"):
            own = f"Tree{name}"
            tree[name] = by_name.get(own)
            if not tree[name]:
                kind = "peg" if name == "FlowP" else "drawing"
                tree[name] = ((await cmd("element.create", {"type": kind, "name": own})).get("elementIds") or [None])[0]
        with contextlib.suppress(Exception):
            await cmd("anim.hierarchy.attach", {"childIds": [tree["Ann"], tree["Ann2"]], "parentId": tree["FlowP"]})
        with contextlib.suppress(Exception):
            await cmd("element.collapsed.set", {"elementIds": [tree["FlowP"]], "collapsed": False})
        await cmd("element.lock.set", {"locked": False, "apply": "all"})
        await cmd("edit.selection.set", {"context": "staging", "ids": []})

    def pick(*names):
        async def go():
            await cmd("edit.selection.set", {"context": "staging", "ids": [tree[n] for n in names]})
            await cmd("app.context.set", {"elementId": tree[names[0]], "frame": 1})
        return go

    def order_to(to):
        async def go():
            await cmd("element.order.move", {"elementIds": [tree["FlowP"]], "to": to, "order": "timeline"})
        return go

    async def lock_ann():
        await cmd("element.lock.set", {"elementIds": [tree["Ann"]], "locked": True})

    async def collapse_peg():
        await cmd("element.collapsed.set", {"elementIds": [tree["FlowP"]], "collapsed": True})

    async def detach_ann():
        with contextlib.suppress(Exception):
            await cmd("anim.hierarchy.detach", {"nodeIds": [tree["Ann"]]})

    async def tree_state():
        rows_ = ((await e2e.run_cmd(t.s, "timeline.rows.list", {"from": 1, "to": 24})).get("result") or {}).get("rows") or []
        sel = await cmd("edit.selection.get", {"context": "staging"})
        display = (await e2e.run_cmd(t.s, "anim.display.get", {})).get("result") or {}
        return {"order": [r.get("elementId") for r in rows_ if r.get("depth") == 0],
                "rows": {r.get("elementId"): {k: r.get(k) for k in ("parentId", "collapsed", "locked")} for r in rows_},
                "selected": sorted(sel.get("ids") or []),
                "display": json.dumps(display, sort_keys=True)}

    def row_of(state, name):
        return state["rows"].get(tree.get(name)) or {}

    def tree_setup(*steps):
        async def go():
            await tree_ready()
            for st in steps:
                await st()
        return go

    def has(members):
        return lambda params, before: all(params.get(k) == v for k, v in members.items())

    scene_items = [
        ("order.front", "Bring to Front", "element.order.move", {"to": "front", "order": "timeline"},
         [order_to("back"), pick("FlowP")], lambda b, a, k: a["order"] != b["order"]),
        ("order.forward", "Bring Forward", "element.order.move", {"to": "forward", "order": "timeline"},
         [order_to("back"), pick("FlowP")], lambda b, a, k: a["order"] != b["order"]),
        ("order.backward", "Send Backward", "element.order.move", {"to": "backward", "order": "timeline"},
         [order_to("front"), pick("FlowP")], lambda b, a, k: a["order"] != b["order"]),
        ("order.back", "Send to Back", "element.order.move", {"to": "back", "order": "timeline"},
         [order_to("front"), pick("FlowP")], lambda b, a, k: a["order"] != b["order"]),
        ("collapse", "Collapse", "element.collapsed.set", {"collapsed": True}, [pick("FlowP")],
         lambda b, a, k: row_of(a, "FlowP").get("collapsed") is True and row_of(b, "FlowP").get("collapsed") is False),
        ("expand", "Expand", "element.collapsed.set", {"collapsed": False}, [collapse_peg, pick("FlowP")],
         lambda b, a, k: row_of(a, "FlowP").get("collapsed") is False and row_of(b, "FlowP").get("collapsed") is True),
        ("select.parent", "Select Parent", "anim.hierarchy.select", {"relation": "parent"}, [pick("Ann")],
         lambda b, a, k: a["selected"] == [tree["FlowP"]]),
        # The children join the selection (the peg stays selected).
        ("select.children", "Select Children", "anim.hierarchy.select", {"relation": "children"}, [pick("FlowP")],
         lambda b, a, k: {tree["Ann"], tree["Ann2"]} <= set(a["selected"]) and len(a["selected"]) > len(b["selected"])),
        ("select.firstChild", "Select First Child", "anim.hierarchy.select", {"relation": "firstChild"},
         [pick("FlowP")], lambda b, a, k: len(a["selected"]) == 1 and a["selected"][0] in (tree["Ann"], tree["Ann2"])),
        ("select.prevSibling", "Select Previous Sibling", "anim.hierarchy.select", {"relation": "prevSibling"},
         [pick("Ann2")], lambda b, a, k: a["selected"] != b["selected"] and len(a["selected"]) == 1),
        ("select.nextSibling", "Select Next Sibling", "anim.hierarchy.select", {"relation": "nextSibling"},
         [pick("Ann")], lambda b, a, k: a["selected"] != b["selected"] and len(a["selected"]) == 1),
        ("attach", "Attach to Next Object", "anim.hierarchy.attach", {"parentId": "next"}, [detach_ann, pick("Ann")],
         lambda b, a, k: row_of(a, "Ann").get("parentId") != row_of(b, "Ann").get("parentId")),
        ("detach", "Detach from Parent", "anim.hierarchy.detach", {}, [pick("Ann")],
         lambda b, a, k: row_of(a, "Ann").get("parentId") is None and row_of(b, "Ann").get("parentId") == tree["FlowP"]),
        ("lock", "Lock", "element.lock.set", {"locked": True}, [pick("Ann")],
         lambda b, a, k: row_of(a, "Ann").get("locked") is True),
        ("unlockAll", "Unlock All", "element.lock.set", {"locked": False, "apply": "all"}, [lock_ann],
         lambda b, a, k: row_of(b, "Ann").get("locked") is True and row_of(a, "Ann").get("locked") is False),
        # M6 C6.2b step 4 (05 §12.2; design note 10 §5): Add camera, not current.
        ("addCamera", "Add Camera", "anim.camera.create", {}, [],
         lambda b, a, k: len(a["rows"]) == len(b["rows"]) + 1),
    ]
    for option_, label in (("allPegs", "Show All Pegs"), ("pivotPath", "Pivot Path"), ("pegGhosts", "Peg Ghosts"),
                           ("arms", "Element Arms"), ("frameMarkers", "Frame Markers"), ("envelopes", "Bone Envelopes"),
                           ("smoothPaths", "Smooth Paths"), ("antialiasToolOverlays", "Smooth Tool Furniture")):
        scene_items.append((f"display.{option_}", label, f"anim.display.{option_}.set", {}, [],
                            lambda b, a, k: a["display"] != b["display"]))
    # The kernel's labels: the operation, then the node kind (05 §17 line 1135; one drawing element here).
    undo = {"element.order.move": "Arrange", "anim.hierarchy.attach": "Attach Element",
            "anim.hierarchy.detach": "Detach Element", "element.lock.set": "Lock Elements",
            "anim.camera.create": "Add Camera"}
    # The items whose reference the open menu completes (the scene view's selection, a toggle's next state): the MCP
    # form runs the parity manifest's reference, collected without a selection or a completed state, so these run in
    # the OS form, where the real menu is opened on the selection.
    completed = {"lock", "attach", "detach", *(f"display.{o}" for o in ("allPegs", "pivotPath", "pegGhosts", "arms",
                                                                        "frameMarkers", "envelopes", "smoothPaths",
                                                                        "antialiasToolOverlays"))}
    menu_reason = ("the item's reference is completed by the menu the person opens (the scene view's selection, or a "
                   "toggle's next state, O-10); an agent names the targets or the state in the command itself")
    for item, label, command, members, steps, eff in scene_items:
        rows.append({"name": f"Camera view context menu (scene tool) › {label}",
                     "spec": f"{spec_line(command)}; 05 §3.2 lines 326-328; design note 4 §3.5",
                     "action": ("context", "cameraView.canvas", f"cameraView.sceneMenu.{item}"),
                     "expect": (command, members), "match": has(members),
                     "label": "Unlock Elements" if item == "unlockAll" else undo.get(command),
                     "setup": tree_setup(*steps), "state": tree_state, "effect": eff,
                     "disabled": None, "family": "scene",
                     **({"osOnly": True, "mcpReason": menu_reason} if item in completed else {})})

    # M6 C6.2b (05 §9.6; design note 10 §4): Previous / Next Motion Point step the selected node's motion points. Ann
    # gets a path of three points, its first selected; the menu completes the node from the scene view's selection.
    path_points: dict = {}

    async def ann_path():
        await cmd("anim.path.set", {"nodeId": tree["Ann"], "points": [
            {"kind": "key", "frame": 1, "x": 0, "y": 0, "z": 0}, {"kind": "control", "frame": 6, "x": 0.5, "y": 0.4, "z": 0},
            {"kind": "key", "frame": 12, "x": 1, "y": 0, "z": 0}]})
        pts = (await cmd("anim.path.get", {"nodeId": tree["Ann"]})).get("points") or []
        path_points["ids"] = [q.get("id") for q in pts]
        await cmd("anim.path.point.select", {"pointIds": [path_points["ids"][1]], "moveCurrentFrame": False})

    async def point_selection():
        sel = await cmd("edit.selection.get", {"context": "functionEditor"})
        return {"ids": sorted(sel.get("ids") or [])}

    for item, label, relation, want in (("motionPoint.previous", "Previous Motion Point", "prev", 0),
                                        ("motionPoint.next", "Next Motion Point", "next", 2)):
        rows.append({"name": f"Camera view context menu (scene tool) › {label}",
                     "spec": f"{spec_line('anim.path.point.select')}; 05 §9.6; design note 10 §4",
                     "action": ("context", "cameraView.canvas", f"cameraView.sceneMenu.{item}"),
                     "expect": ("anim.path.point.select", {"relation": relation}), "match": has({"relation": relation}),
                     "label": None, "setup": tree_setup(pick("Ann"), ann_path), "state": point_selection,
                     "effect": (lambda w: lambda b, a, k: a["ids"] == [path_points["ids"][w]] != b["ids"])(want),
                     "disabled": None, "family": "scene", "osOnly": True, "mcpReason": menu_reason})

    # M6 C6.3b (05 §13.1; design note 13 §7): Select Skeleton Root from a skin element selected in the view. A drawing
    # and a skeleton of their own (the tree's elements keep their places for the other rows).
    rig: dict = {}

    async def skin_selected():
        made = await cmd("element.create", {"type": "drawing"})
        rig["skin"] = (made.get("elementIds") or [None])[0]
        rig["sk"] = (await cmd("anim.skeleton.create", {"skinIds": [rig["skin"]]})).get("skeletonId")
        await cmd("edit.selection.set", {"context": "staging", "ids": [rig["skin"]]})
        await cmd("app.context.set", {"elementId": rig["skin"], "frame": 1})

    async def staging_selection():
        sel = await cmd("edit.selection.get", {"context": "staging"})
        return {"ids": sorted(sel.get("ids") or [])}

    rows.append({"name": "Camera view context menu (scene tool) › Select Skeleton Root",
                 "spec": f"{spec_line('anim.skeleton.root.select')}; 05 §13.1; design note 13 §7",
                 "action": ("context", "cameraView.canvas", "cameraView.sceneMenu.select.skeletonRoot"),
                 "expect": ("anim.skeleton.root.select", {}),
                 "match": lambda params, before: params.get("fromId") == rig.get("skin"),
                 "label": None, "setup": tree_setup(skin_selected), "state": staging_selection,
                 "effect": lambda b, a, k: a["ids"] == [rig["sk"]] != b["ids"],
                 "disabled": None, "family": "scene", "osOnly": True, "mcpReason": menu_reason})

    # M6 C6.2b step 4 (05 §6.2; design note 10 §5): Animation › Select Current Camera selects the scene's current camera.
    # Ruling F-102 item 6 (C62B-R1B-06; 05 line 480): after it the camera's row is the Timeline's selected row (drawn
    # on screen) and the Properties panel shows the camera's page (the Element page with the camera's fields).
    async def camera_page_ready():
        await cmd("cell.select", {"elementIds": [tree["Ann"]], "from": 1, "to": 2})
        await cmd("window.panel.set", {"panelId": "timeline", "visible": True})
        # Docked in the main window and its tab forward (an earlier row may have floated it or put another tab over it).
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
        if getattr(t, "cdp", None) is None:
            return
        for _ in range(30):
            r_ = t.rect("properties.page.toolOptions")
            if r_ and not r_.get("hidden"):
                break
            await asyncio.sleep(0.2)
        else:
            raise RuntimeError("the Properties panel shows no page tabs")
        t.click("properties.page.toolOptions")
        await asyncio.sleep(0.6)

    async def current_camera_selected():
        cur = await cmd("anim.camera.current.get", {})
        sel = await cmd("edit.selection.get", {"context": "staging"})
        cam = cur.get("cameraId")
        cells = await cmd("cell.selection.get", {})
        if getattr(t, "cdp", None) is None:
            # The MCP form: the kernel's facts (the camera the Timeline's selected row, the current element).
            return {"current": cam, "selected": sorted(sel.get("ids") or []),
                    "row": cells.get("elementIds") == [cam] and cells.get("rowsSelected") == 1,
                    "page": "true" if cells.get("currentElementId") == cam else "false", "fields": True,
                    "pageBefore": "n/a"}
        row = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"timeline.row.' + %s + '\"]');"
                       " return e ? e.classList.contains('selected') : null; })()" % json.dumps(cam))
        page = t.cdp.js("document.querySelector('[data-tt-id=\"properties.page.element\"]')"
                        "?.getAttribute('aria-selected') ?? null")
        fields = t.cdp.js("document.querySelector('[data-tt-id=\"properties.camera\"]') !== null")
        return {"current": cam, "selected": sorted(sel.get("ids") or []), "row": row, "page": page,
                "fields": fields, "pageBefore": page}

    rows.append({"name": "Animation › Select Current Camera (the Timeline row selected, the camera's page shown)",
                 "spec": f"{spec_line('anim.camera.select')}; 05 §6.2, line 480; design note 10 §5; F-102 item 6",
                 "action": ("menu", ["Animation", "Select Current Camera"]),
                 "expect": ("anim.camera.select", {}), "label": None,
                 "setup": tree_setup(pick("Ann"), camera_page_ready), "state": current_camera_selected,
                 "effect": lambda b, a, k: (a["selected"] == [a["current"]] and b["selected"] != a["selected"]
                                            and a["row"] is True and a["page"] == "true" and a["fields"] is True
                                            and (b["pageBefore"] == "n/a" or b["page"] != "true")),
                 "disabled": ("menu", ["Animation", "Select Current Camera"]), "family": "scene"})

    # Ruling F-102 item 5 (C62B-R1B-05; 01 §6.3 lines 570-571, 05 §15 line 1090): Edit › Paste Special Again repeats the
    # last paste special with the same choices, without asking. Ann's path's first key (tension 0.5) is copied and
    # pasted onto its last key with Tension alone; the last key's tension is set back to 0 and it stays selected. The
    # real menu click pastes the tension again (0.5), leaves its position (x 1), and no dialog opens.
    point_only = {k: k == "tension" for k in ("x", "y", "z", "tension", "continuity", "bias", "angle", "rotationPivot",
                                               "scaleX", "scaleY", "scalePivot")}

    async def pasted_once():
        ids = path_points["ids"]
        await cmd("anim.tool.set", {"tool": "motion"})
        await cmd("anim.path.point.set", {"pointIds": [ids[0]], "tension": 0.5})
        await cmd("anim.path.point.select", {"pointIds": [ids[0]], "moveCurrentFrame": False})
        clip = (await cmd("edit.copy", {})).get("clipboard") or {}
        if clip.get("kind") != "motionPoint":
            raise RuntimeError(f"the copy did not take the motion point: {clip}")
        await cmd("anim.path.point.select", {"pointIds": [ids[2]], "moveCurrentFrame": False})
        await cmd("edit.pasteSpecial", {"options": point_only})
        await cmd("anim.path.point.set", {"pointIds": [ids[2]], "tension": 0})
        await focus_view("cameraView")

    async def last_key():
        pts = (await cmd("anim.path.get", {"nodeId": tree["Ann"]})).get("points") or []
        k = next((q for q in pts if q.get("id") == path_points["ids"][2]), {})
        dialog = (t.cdp.js("document.querySelector('[role=\"dialog\"]') !== null")
                  if getattr(t, "cdp", None) is not None else False)
        return {"tension": k.get("tension"), "x": k.get("x"), "dialog": dialog}

    async def tool_back():
        with contextlib.suppress(Exception):
            await cmd("anim.tool.set", {"tool": "select"})

    rows.append({"name": "Edit › Paste Special Again (a motion point: the last choices, no dialog)",
                 "spec": f"{spec_line('edit.pasteSpecial')}; 01 §6.3 lines 570-571; 05 §15 line 1090; F-102 item 5",
                 "action": ("menu", ["Edit", "Paste Special Again"]),
                 "expect": ("edit.pasteSpecial", {"useLast": True}), "match": has({"useLast": True}),
                 "label": "Paste Special", "setup": tree_setup(pick("Ann"), ann_path, pasted_once), "state": last_key,
                 "effect": lambda b, a, k: (b["tension"] == 0 and a["tension"] == 0.5 and a["x"] == b["x"] == 1
                                            and a["dialog"] is False),
                 "after": tool_back, "disabled": ("menu", ["Edit", "Paste Special Again"]), "family": "scene"})

    # ----- M6 C6.1b round 1: the staging keys (ruling F-41, F-46 item 4), the camera wedge's press (F-46 item 2) and
    # Attach to Next Object disabled with its reason (F-47 item 3) -----
    async def staging_mode():
        await cmd("app.mode.set", {"mode": "staging"})

    async def drawing_mode():
        with contextlib.suppress(Exception):
            await cmd("app.mode.set", {"mode": "drawing"})

    async def depth_state():
        # Ann's static transform (its Z is the depth a nudge moves).
        g = await cmd("anim.node.get", {"nodeId": tree["Ann"]})
        return {"z": json.dumps(g.get("static"), sort_keys=True)}

    async def rows_elsewhere():
        # The Timeline has the peg's row selected: the key acts on the scene view's selection, not on the rows.
        await cmd("edit.selection.set", {"context": "timeline", "ids": [tree["FlowP"]]})

    for keys, vk, direction in (("Primary+Alt+Up", 0x26, "forward"), ("Primary+Alt+Down", 0x28, "backward")):
        rows.append({"name": f"Animation keys › Move {direction.title()} ({keys})",
                     "spec": f"{spec_line('anim.depth.move')}; 05 §6.4; ruling F-41 (the keys in the staging context)",
                     "action": ("key", vk, keys, "cameraView", (0x11, 0x12)),
                     "expect": ("anim.depth.move", {"direction": direction, "nodeIds": "the scene view's selection"}),
                     # The kernel completes the nodes from the scene view's selection (Ann), not the selected rows.
                     "match": lambda prm, b, d=direction: prm.get("direction") == d and prm.get("nodeIds") == [tree["Ann"]],
                     "label": f"Move {direction.title()} Element",
                     "setup": tree_setup(rows_elsewhere, staging_mode, pick("Ann")),
                     "state": depth_state, "effect": lambda b, a, k: a["z"] != b["z"], "after": drawing_mode,
                     "disabled": None, "family": "scene"})

    async def tool_state():
        return {"tool": (await cmd("anim.tool.get", {})).get("tool")}

    async def rotate_tool():
        await cmd("anim.tool.set", {"tool": "rotate"})

    rows.append({"name": "Animation keys › Cycle Rotate Tools (Shift+R)",
                 "spec": f"{spec_line('anim.tool.set')}; 05 §5.0 (cycle rotate tools); ruling F-41",
                 "action": ("key", 0x52, "Shift+R", "cameraView", (0x10,)),
                 "expect": ("anim.tool.set", {"tool": "rotate", "cycleRotate": True}),
                 "match": has({"cycleRotate": True}), "label": None,
                 "setup": tree_setup(staging_mode, rotate_tool), "state": tool_state,
                 "effect": lambda b, a, k: b["tool"] == "rotate" and a["tool"] == "skew", "after": drawing_mode,
                 "disabled": None, "family": "scene"})

    async def top_shown():
        await cmd("window.panel.set", {"panelId": "topView", "visible": True})
        await cmd("view.active.set", {"viewId": "topView"})
        await asyncio.sleep(0.5)

    def top_summary():
        v = t.cdp.js("document.querySelector('[data-tt-id=\"topView.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'")
        try:
            return json.loads(v or "{}")
        except ValueError:
            return {}

    def handle_inside():
        size = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"topView.canvas\"]')"
                        "?.getBoundingClientRect(); return b ? [b.width, b.height] : null; })()") or [0, 0]
        cams = top_summary().get("cameras") or []
        if not (cams and cams[0].get("handles")):
            return size, None, False
        hx, hy = cams[0]["handles"][0]
        return size, (hx, hy), 24 <= hx <= size[0] - 48 and 24 <= hy <= size[1] - 24

    async def top_framed():
        # The Top view shown, and panned so the camera's first field-of-view handle lies inside its canvas (the
        # sample's camera can lie outside the view as it opens): the state before the press reads the panned view.
        await top_shown()
        panned = False
        for _ in range(40):
            size, at, inside = handle_inside()
            if inside:
                return
            if at and not panned:
                await cmd("view.pan.set", {"viewId": "topView", "by": {"x": size[0] / 2 - at[0], "y": size[1] / 2 - at[1]}})
                panned = True
            await asyncio.sleep(0.25)
        raise RuntimeError(f"the Top view shows no camera handle inside its canvas: {top_summary().get('cameras')}")

    async def wedge_points():
        # The handle as the Top view draws it (its canvas summary, view pixels), then a short drag from it.
        _, at, inside = handle_inside()
        if not inside:
            raise RuntimeError(f"the camera handle is not inside the Top view: {at}")
        hx, hy = at
        return [(hx, hy), (hx + 8, hy), (hx + 16, hy + 2), (hx + 24, hy + 4)]

    async def wedge_state():
        return {"cameras": json.dumps(top_summary().get("cameras") or []),
                "status": t.cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? ''")}

    # M6 C6.2a (design note 9): the drag sets the field of view (anim.camera.set); before C6.2a the press named its
    # owner on the status line (F-46 item 2).
    rows.append({"name": "Top view › a drag of the camera's field-of-view handle: the wedge changes, no refusal on the "
                         "status line",
                 "spec": "05 §12.4 (line 903), §19.1 item 1 (lines 1174-1177); ruling F-3; design note 9",
                 # The drag sets the field of view (one "Change Camera" step; the row expected no command until the C6.2b
                 # round 2 fix round's run found it).
                 "action": ("gesture", "topView", "select", wedge_points, []),
                 "expect": ("anim.camera.set", {}), "match": lambda prm, b: isinstance(prm.get("fov"), (int, float)),
                 "label": "Change Camera",
                 "setup": status_cleared(tree_setup(top_framed)), "state": wedge_state,
                 "effect": lambda b, a, k: a["cameras"] != b["cameras"] and "M6 C6.2" not in (a["status"] or ""),
                 "disabled": None, "osOnly": True, "family": "scene",
                 "mcpReason": "the drag is the window's real input; an agent sets the field of view with anim.camera.set "
                              "(c62a_wedge's three-way row)"})

    # ----- M6 C6.1c round 1 (ruling F-81 item 1, C61C-R1-01): the navigation tools in the scene views. 02 line 660: the
    # Grabber's drag pans the view in all views, also by holding the temporary-pan key; 05 §3.1: the pan and zoom tools
    # operate on the scene canvas; 01 line 595: Centre on pointer. A pan or a zoom is view state: no step. -----
    def nav_state(view):
        async def st():
            tr = await cmd("view.transform.get", {"viewId": view})
            doc = await cmd("doc.state.get", {})
            return {"centre": json.dumps(tr.get("centre")), "zoom": tr.get("zoom"), "rev": doc.get("documentRev")}
        return st

    def canvas_mid(view):
        # The MCP form has no debugging port: any point inside the view serves the `pointer` tool there.
        if t.cdp is None:
            return 200.0, 150.0
        size = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                        "?.getBoundingClientRect(); return b ? [b.width, b.height] : null; })()"
                        % json.dumps(f"{view}.canvas")) or [0, 0]
        return size[0] / 2, size[1] / 2

    def nav_drag(view):
        async def pts():
            cx, cy = canvas_mid(view)
            return [(cx, cy), (cx + 12, cy + 6), (cx + 24, cy + 12), (cx + 36, cy + 18), (cx + 48, cy + 24)]
        return pts

    def nav_click(view):
        async def pts():
            cx, cy = canvas_mid(view)
            return [(cx, cy), (cx, cy)]
        return pts

    def view_shown(view):
        async def go():
            await cmd("app.mode.set", {"mode": "staging"})
            await cmd("window.panel.set", {"panelId": view, "visible": True})
            await cmd("view.active.set", {"viewId": view})
            await asyncio.sleep(0.5)
        return go

    def tool_chosen(tool):
        async def go():
            await cmd("tool.active.set", {"toolId": tool})
        return go

    async def scene_select():
        await cmd("anim.tool.set", {"tool": "select"})

    def pointer_over(view):
        async def go():
            # The real pointer rests over the canvas (its last position is what Centre on Pointer centres on).
            r = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                         "?.getBoundingClientRect(); return b && b.width ? {x: b.x, y: b.y, w: b.width, h: b.height,"
                         " dpr: window.devicePixelRatio || 1} : null; })()" % json.dumps(f"{view}.canvas"))
            if not r:
                raise RuntimeError(f"no {view} canvas")
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))
            # Off the centre, so centring on it moves the view.
            x = int(origin.x + (r["x"] + r["w"] * 0.7) * r["dpr"])
            y = int(origin.y + (r["y"] + r["h"] * 0.3) * r["dpr"])
            u32.SetCursorPos(x + 1, y)
            await asyncio.sleep(0.15)
            u32.SetCursorPos(x, y)
            await asyncio.sleep(0.3)
        return go

    def panned(b, a, k):
        return a["centre"] != b["centre"] and a["rev"] == b["rev"]

    def zoomed(b, a, k):
        return a["zoom"] != b["zoom"] and a["rev"] == b["rev"]

    for view, title in (("topView", "Top view"), ("sideView", "Side view"), ("cameraView", "Camera view (scene planning)")):
        rows.append({"name": f"{title} › the Grabber's drag pans the view (no step)",
                     "spec": "02 line 660; 05 §3.1; ruling F-81 item 1 (C61C-R1-01)",
                     "action": ("gesture", view, "grabber", nav_drag(view), []),
                     "expect": ("view.pan.set", {"viewId": view}), "match": has({"viewId": view}), "label": None,
                     "setup": tree_setup(view_shown(view), tool_chosen("grabber")), "state": nav_state(view),
                     "effect": panned, "after": drawing_mode, "disabled": None, "family": "scene"})
        rows.append({"name": f"{title} › holding the temporary-pan key (Space) with Select active pans (no step)",
                     "spec": "01 line 831; 02 lines 342, 660; 05 line 304; ruling F-81 item 1",
                     "action": ("gesture", view, "select", nav_drag(view), ["space"]),
                     "expect": ("view.pan.set", {"viewId": view}), "match": has({"viewId": view}), "label": None,
                     "setup": tree_setup(view_shown(view), scene_select), "state": nav_state(view),
                     "effect": panned, "after": drawing_mode, "disabled": None, "family": "scene", "osOnly": True,
                     "mcpReason": "a held key is the person's; an agent pans with view.pan.set"})
        rows.append({"name": f"{title} › the Zoom tool's click zooms the view (no step)",
                     "spec": "02 §7.5; 05 §3.1; ruling F-81 item 1",
                     "action": ("gesture", view, "zoom", nav_click(view), []),
                     "expect": ("view.zoom.set", {"viewId": view}), "match": has({"viewId": view}), "label": None,
                     "setup": tree_setup(view_shown(view), tool_chosen("zoom")), "state": nav_state(view),
                     "effect": zoomed, "after": drawing_mode, "disabled": None, "family": "scene"})
        rows.append({"name": f"{title} › View › Centre on Pointer pans to the point under the pointer (no step)",
                     "spec": "01 line 595; 05 line 304; ruling F-81 item 1",
                     "action": ("menu", ["View", "Centre on Pointer"]),
                     "expect": ("view.pan.set", {"atPointer": True}), "match": has({"atPointer": True}), "label": None,
                     "setup": tree_setup(view_shown(view), pointer_over(view)), "state": nav_state(view),
                     "effect": panned, "after": drawing_mode, "disabled": None, "family": "scene", "osOnly": True,
                     "mcpReason": "the pointer's position is the person's; an agent centres with view.pan.set {centre}"})

    # ----- M6 C6.1c fix round 3 (ruling F-83 items 1, 2, 3, 5). 02 line 658: "drag a rectangle zooms to fit it"; line
    # 659: "double-click resets zoom"; 02 §7.5: alternate + click zooms out; 01 line 876: the description is cleared
    # when the pointer leaves; 01 line 595: Centre on Pointer. Checked at a non-zero pan, a zoom of 1.5 and a view
    # rotated 37 degrees. A zoom or a pan is view state: no step. -----
    def navigated_view(view):
        async def go():
            await cmd("view.zoom.set", {"viewId": view, "zoom": 1.5})
            await cmd("view.rotation.set", {"viewId": view, "degrees": 37.0})
            await cmd("view.pan.set", {"viewId": view, "by": {"x": 40.0, "y": -25.0}})
            await asyncio.sleep(0.5)
        return go

    def off_mid(view):
        # A point off the canvas's middle by a tenth of its size, and a rectangle a quarter of its size around it: a
        # rectangle smaller than the view zooms in (the Side view's canvas can be short; one larger than the view zooms
        # out, as it should, run f83-os).
        cx, cy = canvas_mid(view)
        w, h = 2 * cx, 2 * cy
        # At most 40 by 16 view pixels: the MCP form does not know the canvas's size (`canvas_mid` is a fixed point).
        return cx + w / 10, cy + h / 10, min(w / 4, 40.0), min(h / 4, 16.0)

    def nav_rect(view):
        async def pts():
            mx, my, rw, rh = off_mid(view)
            x0, y0 = mx - rw / 2, my - rh / 2
            return [(x0 + rw * i / 4, y0 + rh * i / 4) for i in range(5)]
        return pts

    def nav_point(view):
        async def pts():
            mx, my, _, _ = off_mid(view)
            return [(mx, my), (mx, my)]
        return pts

    def fits_rect(view):
        # The two commands of a rectangle in a Top, Side or Camera view: the zoom about the rectangle's middle, then the
        # middle panned to the view's centre (C61C-R2-01; kernel test c61c_navigation.rs).
        def check(sent, before):
            if [c.get("command") for c in sent] != ["view.zoom.set", "view.pan.set"]:
                return False
            z, pn = sent[0].get("params") or {}, sent[1].get("params") or {}
            a, by = z.get("anchor") or {}, pn.get("by") or {}
            return (z.get("viewId") == view and isinstance(z.get("zoom"), (int, float)) and "x" in a and "y" in a
                    and pn.get("viewId") == view and "x" in by and "y" in by)
        return check

    def fitted(b, a, k):
        # Zoomed in, no step, and centred near where it was: the rectangle's middle is a tenth of the view from the
        # centre (round 2's defect centred on the middle's canvas pixels taken as a scene point, 808 fields away).
        cb, ca = json.loads(b["centre"]), json.loads(a["centre"])
        near = abs(ca["x"] - cb["x"]) < 5 and abs(ca["y"] - cb["y"]) < 5
        return a["zoom"] > b["zoom"] and a["rev"] == b["rev"] and near

    def zoom_step(steps):
        def check(params, before):
            a = params.get("anchor") or {}
            return params.get("steps") == steps and "x" in a and "y" in a
        return check

    def reset_zoom(sent, before):
        # The double click's reset is the last command; before it, the two clicks' steps (in the MCP form one agent
        # gesture carries the clicks and the double click; in the OS form the double click is a gesture of its own).
        last = sent[-1] if sent else {}
        p_ = last.get("params") or {}
        steps = all(c.get("command") == "view.zoom.set" and "steps" in (c.get("params") or {}) for c in sent[:-1])
        return last.get("command") == "view.zoom.set" and p_.get("zoom") == 1.0 and "anchor" in p_ and steps

    async def drawing_shown():
        await cmd("app.mode.set", {"mode": "drawing"})
        await cmd("window.panel.set", {"panelId": "drawingView", "visible": True})
        await cmd("view.active.set", {"viewId": "drawingView"})
        await asyncio.sleep(0.5)

    zoom_views = (("topView", "Top view", "scene"), ("sideView", "Side view", "scene"),
                  ("cameraView", "Camera view (scene planning)", "scene"), ("drawingView", "Drawing view", None))
    for view, title, family in zoom_views:
        shown = drawing_shown if view == "drawingView" else view_shown(view)
        fam = {"family": family} if family else {}
        if view != "drawingView":
            rows.append({"name": f"{title} › the Zoom tool's rectangle centres on its middle (pan, zoom 1.5, 37°; no step)",
                         "spec": "02 line 658; ruling F-83 item 1 (C61C-R2-01)",
                         "action": ("gesture", view, "zoom", nav_rect(view), []),
                         "expect": ("view.zoom.set", {"viewId": view}), "sentMatch": fits_rect(view), "label": None,
                         "setup": tree_setup(shown, tool_chosen("zoom"), navigated_view(view)), "state": nav_state(view),
                         "effect": fitted, "after": drawing_mode, "disabled": None, **fam})
            rows.append({"name": f"{title} › the Zoom tool's click zooms about the click (pan, zoom 1.5, 37°; no step)",
                         "spec": "02 §7.5; ruling F-83 item 1",
                         "action": ("gesture", view, "zoom", nav_point(view), []),
                         "expect": ("view.zoom.set", {"viewId": view}), "match": zoom_step(1), "label": None,
                         "setup": tree_setup(shown, tool_chosen("zoom"), navigated_view(view)), "state": nav_state(view),
                         "effect": zoomed, "after": drawing_mode, "disabled": None, **fam})
        rows.append({"name": f"{title} › a double click with the Zoom tool resets the zoom (no step)",
                     "spec": "02 line 659; ruling F-83 item 2 (C61C-R2-02)",
                     "action": ("gesture", view, "zoom", nav_point(view), [], "double"),
                     "expect": ("view.zoom.set", {"viewId": view}), "sentMatch": reset_zoom, "label": None,
                     "setup": tree_setup(shown, tool_chosen("zoom"), navigated_view(view)), "state": nav_state(view),
                     "effect": lambda b, a, k: a["zoom"] == 1.0 and a["rev"] == b["rev"], "after": drawing_mode,
                     "disabled": None, **fam})
        rows.append({"name": f"{title} › the alternate modifier and a click with the Zoom tool zooms out (no step)",
                     "spec": "02 §7.5; ruling F-83 item 2",
                     "action": ("gesture", view, "zoom", nav_point(view), ["alt"]),
                     "expect": ("view.zoom.set", {"viewId": view}), "match": zoom_step(-1), "label": None,
                     "setup": tree_setup(shown, tool_chosen("zoom"), navigated_view(view)), "state": nav_state(view),
                     "effect": lambda b, a, k: a["zoom"] < b["zoom"] and a["rev"] == b["rev"], "after": drawing_mode,
                     "disabled": None, **fam})

    # F-83 item 3: the drawn description after the pointer leaves a hovered control (01 line 876): empty, and the same
    # as the agent's read. The real pointer rests on the control until its description is drawn, then moves to the
    # canvas.
    def drawn_description():
        return t.cdp.js("document.querySelector('[data-tt-id=\"status.description\"]')?.textContent ?? ''") or ""

    def screen_of_element(ident):
        r = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                     "?.getBoundingClientRect(); return b && b.width ? {x: b.x + b.width / 2, y: b.y + b.height / 2,"
                     " dpr: window.devicePixelRatio || 1} : null; })()" % json.dumps(ident))
        if not r:
            raise RuntimeError(f"no {ident}")
        h = window_handle()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        return origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"]

    def hovered(ident):
        async def go():
            front()
            # An earlier row may have left the tools' panel scrolled, with the control outside it (F-147).
            t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                     "?.scrollIntoView({block: 'nearest'})" % json.dumps(ident))
            await asyncio.sleep(0.2)
            x, y = screen_of_element(ident)
            u32.SetCursorPos(int(x) + 1, int(y))
            await asyncio.sleep(0.1)
            u32.SetCursorPos(int(x), int(y))
            for _ in range(40):
                if drawn_description():
                    break
                await asyncio.sleep(0.1)
            # The status bar's slice read again while the control is hovered (as a frame notice would): it now holds
            # the description, the state round 2 found left drawn.
            await cmd("ui.statusBar.get", {})
        return go

    async def description_state():
        bar = await cmd("ui.statusBar.get", {})
        return {"drawn": drawn_description(), "kernel": bar.get("description")}

    for ident, label in (("mainToolbar.drawAid.grid.set", "the Grid button"), ("drawingTools.brush", "the Brush tool")):
        rows.append({"name": f"status bar › the description of {label} is cleared, as drawn, when the pointer leaves",
                     "spec": "01 line 876; ruling F-83 item 3 (C61C-R2-03)",
                     "action": ("move", lambda: screen_of_element("drawingView.canvas")),
                     "expect": None, "label": None,
                     "setup": tree_setup(drawing_shown, hovered(ident)), "state": description_state,
                     "effect": lambda b, a, k: b["drawn"] != "" and a["drawn"] == "" and a["kernel"] == "",
                     "disabled": None, "osOnly": True,
                     "mcpReason": "the pointer and the drawn status bar are the person's; the agent reads ui.statusBar.get"})

    # F-83 item 5: a key bound to Centre on Pointer centres on the point under the pointer (01 line 595), the pointer
    # resting over the Top view's canvas.
    async def bind_centre_key():
        await cmd("keymap.set", {"commandId": "view.pan.set", "params": {"atPointer": True}, "keys": "F9",
                                 "context": "global", "onConflict": "override"})

    async def unbind_centre_key():
        await cmd("keymap.remove", {"commandId": "view.pan.set", "keys": "F9", "context": "global"})
        await drawing_mode()

    rows.append({"name": "Top view › a key bound to Centre on Pointer centres on the point under the pointer (no step)",
                 "spec": "01 line 595; ruling F-83 item 5",
                 "action": ("key", 0x78, "F9", "topView"),
                 "expect": ("view.pan.set", {"atPointer": True}), "match": has({"atPointer": True}), "label": None,
                 "setup": tree_setup(view_shown("topView"), bind_centre_key, pointer_over("topView")),
                 "state": nav_state("topView"), "effect": panned, "after": unbind_centre_key, "disabled": None,
                 "family": "scene", "osOnly": True,
                 "mcpReason": "the pointer's position is the person's; an agent centres with view.pan.set {centre}"})

    async def unsqueezed(view):
        # Ruling F-147 (M6 handoff r4 §11): a row with real input sets the layout it needs. The rows before can leave a
        # scene view docked in the right area beside two others (a strip of 330 x 66 pixels on this layout), panned and
        # zoomed, and its targets then lie outside its canvas. The view goes to the central area, current, active and
        # in its first transform, and the scene views that would share its place are hidden.
        panels = {p.get("panelId"): p for p in (await cmd("window.panel.list", {})) or []}
        there = panels.get(view) or {}
        if there.get("area") != "central" or there.get("floating"):
            await cmd("window.panel.move", {"panelId": view, "area": "central", "position": "tab"})
        for other in ("topView", "sideView"):
            if other != view and (panels.get(other) or {}).get("visible"):
                await cmd("window.panel.set", {"panelId": other, "visible": False})
        await cmd("window.panel.set", {"panelId": view, "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": view})
        await cmd("view.transform.reset", {"viewId": view})
        await asyncio.sleep(0.6)

    async def camera_unsqueezed():
        await unsqueezed("cameraView")

    async def top_unsqueezed():
        await unsqueezed("topView")

    async def top_back():
        # As the rows after expect it: the Camera view in the middle again (the central area holds one view).
        await camera_unsqueezed()
        await drawing_mode()

    # F-81 item 3 (round 1's step 3): after a real pan and a real zoom of the Top view, the picked element moves by a real
    # Select drag from inside its furniture box: the drag's place is the panned and zoomed view's.
    async def real_pan_and_zoom():
        await top_shown()
        # From the view's reset transform: a row before this one (the F-107 Top view clicks) may leave it panned or
        # zoomed, and a further real zoom would take the box off the screen.
        await cmd("view.transform.reset", {"viewId": "topView"})
        await asyncio.sleep(0.5)
        await cmd("tool.active.set", {"toolId": "grabber"})
        cx, cy = canvas_mid("topView")
        await t.input_gesture("topView", "grabber", [(cx, cy), (cx + 30, cy + 12), (cx + 60, cy + 24)], [])
        await asyncio.sleep(0.8)
        await cmd("tool.active.set", {"toolId": "zoom"})
        await t.input_gesture("topView", "zoom", [(cx, cy), (cx, cy)], [])
        await asyncio.sleep(0.8)
        await cmd("anim.tool.set", {"tool": "select"})
        await asyncio.sleep(0.8)

    async def box_drag():
        box = None
        for _ in range(40):
            box = (top_summary().get("furniture") or {}).get("box")
            if box:
                break
            await asyncio.sleep(0.25)
        if not box:
            raise RuntimeError(f"no furniture box in the Top view: {top_summary().get('furniture')}")
        bx, by = (box[0] + box[2]) / 2, (box[1] + box[3]) / 2
        return [(bx, by), (bx + 10, by), (bx + 20, by + 4), (bx + 30, by + 8)]

    sample_ann: dict = {}

    async def pick_sample_ann():
        # TreeAnn with a drawing and a square of its own (as the Camera view rows give it), so it has a furniture box.
        drawings = (await cmd("element.drawing.list", {"elementId": tree["Ann"]})).get("drawings") or []
        if not drawings:
            await cmd("element.drawing.create", {"elementId": tree["Ann"], "name": "1", "exposeFrom": 1, "exposeTo": 24})
        await cmd("app.context.set", {"elementId": tree["Ann"], "frame": 1})
        strokes = await cmd("doc.object.find", {"type": "stroke", "within": tree["Ann"], "limit": 1})
        if not (strokes.get("items") or []):
            await cmd("draw.rectangle.add", {"from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40}, "layer": "new"})
        sample_ann["id"] = tree["Ann"]
        await cmd("edit.selection.set", {"context": "staging", "ids": [tree["Ann"]]})

    async def ann_state():
        node = await cmd("anim.node.get", {"nodeId": sample_ann.get("id") or tree["Ann"]})
        doc = await cmd("doc.state.get", {})
        tr = await cmd("view.transform.get", {"viewId": "topView"})
        return {"position": json.dumps(((node.get("static") or {}).get("position"))), "rev": doc.get("documentRev"),
                "view": json.dumps(tr)}

    rows.append({"name": "Top view › after a real pan and zoom, a Select drag from inside the box moves the picked element "
                         "(one step)",
                 "spec": "05 §5.1, §3.1; ruling F-81 item 3 (round 1's step 3)",
                 "action": ("gesture", "topView", "select", box_drag, []),
                 "expect": ("anim.transform.set", {}), "match": has({}), "label": "Move Element",
                 "setup": tree_setup(staging_mode, top_unsqueezed, real_pan_and_zoom, pick_sample_ann), "state": ann_state,
                 "effect": lambda b, a, k: a["position"] != b["position"] and a["rev"] == (b["rev"] or 0) + 1
                 and a["view"] == b["view"],
                 "after": top_back, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the pan, the zoom and the drag are the person's real input on the panned view; an agent "
                              "moves an element with anim.transform.set"})


    attach_seen: dict = {}

    async def attach_disabled_flow():
        # A real secondary click on the Camera view's canvas opens the scene menu; the item is read disabled with its
        # reason once the kernel's availability answered, then really clicked (a disabled item sends nothing).
        ident = "cameraView.sceneMenu.attach"
        r = t.rect("cameraView.canvas")
        if not r or r.get("hidden"):
            raise RuntimeError("no Camera view canvas")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        right_click_screen(origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"])
        read = f"document.querySelector('[data-tt-id=' + JSON.stringify({json.dumps(ident)}) + ']')"
        title = None
        for _ in range(50):
            title = t.cdp.js(read + "?.getAttribute('title') ?? null")
            if title:
                break
            await asyncio.sleep(0.1)
        attach_seen["disabled"] = t.cdp.js(read + "?.getAttribute('aria-disabled') ?? null")
        attach_seen["title"] = title or ""
        t.click(ident)
        key(0x1B)
        return "a real secondary click on cameraView.canvas, the item read, then a real click on it"

    async def attach_state():
        st = await tree_state()
        st["seen"] = dict(attach_seen)
        return st

    async def scene_tool_announced():
        # Select chosen after the mode, as `scene_ready` does: the Camera view has the scene menu then (SI-148).
        await cmd("anim.tool.set", {"tool": "transform"})
        await cmd("anim.tool.set", {"tool": "select"})
        await asyncio.sleep(0.4)

    async def first_top():
        # The first node at the top level: no peg or effect comes before it at its level (attach to next object).
        order = (await tree_state())["order"]
        if order:
            await cmd("edit.selection.set", {"context": "staging", "ids": [order[0]]})

    rows.append({"name": "Camera view context menu (scene tool) › Attach to Next Object with no next object: disabled "
                         "with its reason",
                 "spec": f"{spec_line('anim.hierarchy.attach')}; O-10 (disabled with the precheck's reason); "
                         "ruling F-47 item 3",
                 "action": ("none",), "custom": attach_disabled_flow, "expect": None, "label": None,
                 "setup": tree_setup(staging_mode, camera_unsqueezed, scene_tool_announced, first_top), "state": attach_state,
                 "effect": lambda b, a, k: a["rows"] == b["rows"] and a["seen"].get("disabled") == "true"
                 and " — " in (a["seen"].get("title") or ""),
                 "disabled": None, "osOnly": True, "family": "scene",
                 "mcpReason": "a disabled item's reason is the window's tooltip; an agent's call answers the refusal"})

    # ----- M6 C6.1b round 1 (ruling F-47 "now"): the paths the MCP form cannot reach, with real input. A press with
    # Peg-Only Mode on, on an element with no parent peg (F-46 item 1); a lost pointer capture while an agent's change
    # is asked (F-45 item 1). Ann gets a square of its own so a press can pick it.
    hand: dict = {}

    async def ann_square():
        drawings = (await cmd("element.drawing.list", {"elementId": tree["Ann"]})).get("drawings") or []
        if not drawings:
            await cmd("element.drawing.create", {"elementId": tree["Ann"], "name": "1", "exposeFrom": 1, "exposeTo": 24})
        await cmd("app.context.set", {"elementId": tree["Ann"], "frame": 1})
        if not hand.get("square"):
            await cmd("draw.rectangle.add", {"from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40}, "layer": "new"})
            hand["square"] = True

    def camera_summary():
        v = t.cdp.js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'")
        try:
            return json.loads(v or "{}")
        except ValueError:
            return {}

    async def ann_box_centre():
        # Ann selected in the Camera view (Select): the furniture box's centre, view pixels, as the window draws it.
        await cmd("anim.tool.set", {"tool": "select"})
        await cmd("edit.selection.set", {"context": "staging", "ids": [tree["Ann"]]})
        for _ in range(40):
            box = (camera_summary().get("furniture") or {}).get("box")
            if box:
                hand["centre"] = ((box[0] + box[2]) / 2, (box[1] + box[3]) / 2)
                return
            await asyncio.sleep(0.25)
        raise RuntimeError(f"the Camera view shows no furniture for Ann: {camera_summary()}")

    async def plain_display():
        # The display rows before these leave paths, ghosts and arms shown: a press on a peg ghost drags the ghost's
        # child (its own action, 05 §4), so the press would not reach the element. These rows start without them.
        for o in ("allPegs", "pivotPath", "pegGhosts", "arms"):
            await cmd(f"anim.display.{o}.set", {"enabled": False})

    async def peg_only_on():
        await cmd("anim.pegOnlyMode.set", {"enabled": True})
        await asyncio.sleep(0.3)

    async def peg_only_off():
        with contextlib.suppress(Exception):
            await cmd("anim.pegOnlyMode.set", {"enabled": False})

    async def ann_static_and_status():
        g = await cmd("anim.node.get", {"nodeId": tree["Ann"]})
        return {"static": json.dumps(g.get("static"), sort_keys=True),
                "status": t.cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? ''"),
                "seen": dict(hand.get("seen") or {})}

    async def ann_points():
        x, y = hand["centre"]
        return [(x, y), (x + 10, y), (x + 20, y + 3), (x + 30, y + 6)]

    rows.append({"name": "Camera view › a press with Peg-Only Mode on, on an element with no parent peg: refused, the "
                         "status line says why",
                 "spec": "05 lines 472-476 (peg-only mode); ruling F-46 item 1 (C61B-R1A-01); F-47 (by real input)",
                 "action": ("gesture", "cameraView", "select", ann_points, []), "expect": None, "label": None,
                 "setup": status_cleared(tree_setup(camera_unsqueezed, plain_display, detach_ann, ann_square,
                                                    ann_box_centre, peg_only_on)),
                 "state": ann_static_and_status,
                 "effect": lambda b, a, k: a["static"] == b["static"] and "no parent peg" in (a["status"] or ""),
                 "disabled": None, "osOnly": True, "family": "scene", "after": peg_only_off,
                 "mcpReason": "the status line is the window's: an agent's press answers the refusal to the agent"})

    # Ruling G-46 item 5 (M7 C7.2b): a secondary click while a scene tool holds something cancels it as Escape does. The
    # same press without it commits: the rows above and below, and the three-way rows, drag these same places.

    async def transform_tool():
        await cmd("anim.tool.set", {"tool": "transform"})
        await asyncio.sleep(0.4)

    async def box_cancelled():
        return await t.cancelled_gesture("cameraView", (40, -20), hand["centre"])

    rows.append({"name": "Camera view › the transform box held, a secondary click: cancelled, nothing sent, no menu",
                 "spec": "05 line 399 (cancel), 06 line 349; ruling G-46 item 5",
                 "action": ("none",), "custom": box_cancelled, "expect": None, "label": None,
                 "setup": tree_setup(camera_unsqueezed, plain_display, detach_ann, ann_square, ann_box_centre, transform_tool),
                 "state": ann_static_and_status, "effect": lambda b, a, k: a["static"] == b["static"],
                 "disabled": None, "osOnly": True, "family": "scene", "mcpReason": SECOND_REASON})

    # ----- M6 C6.3b (05 §13.4; design note 13 §8): the bone tools' gestures in the Camera view, in both forms: a real drag
    # (the OS form) and an agent's pointer gesture played by the window (the MCP form); the commands each commits are
    # the window's record (the canvas summary's lastGesture), checked against the gesture table's row for the tool
    # (the third leg: the parity battery checks the table against the kernel). A rig of its own per row: a drawing in
    # the skin group of a skeleton with Arm (-2, 0) -> (0, 0), Hand chained to (2, 0), and a freestanding Leg
    # (0, -3) -> (0, -1.5), in fields; removed after the row. The tool is chosen by a real click on the palette in the
    # OS form (the pointer gesture names it in the MCP form). -----
    bone_rig: dict = {}

    async def camera_view_summary():
        if getattr(t, "cdp", None) is not None:
            v = t.cdp.js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'")
        else:
            answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
            root_ = (answer.get("result") or answer).get("root") or {}
            v = (McpTable.node(root_, "cameraView.canvas") or {}).get("value")
        try:
            return json.loads(v or "{}")
        except ValueError:
            return {}

    def rigged(tool, selected="hand", zone=False, lock=None):
        async def go():
            bone_rig.clear()
            if getattr(t, "cdp", None) is not None:
                await camera_unsqueezed()
            made = await cmd("element.create", {"type": "drawing"})
            bone_rig["skin"] = (made.get("elementIds") or [None])[0]
            await cmd("element.drawing.create", {"elementId": bone_rig["skin"], "name": "1", "exposeFrom": 1, "exposeTo": 24})
            bone_rig["sk"] = (await cmd("anim.skeleton.create", {"skinIds": [bone_rig["skin"]]})).get("skeletonId")
            mk = lambda p: cmd("anim.bone.create", {"skeletonId": bone_rig["sk"], **p})  # noqa: E731
            bone_rig["arm"] = (await mk({"root": {"x": -2, "y": 0}, "tip": {"x": 0, "y": 0}})).get("boneId")
            bone_rig["hand"] = (await mk({"parentBoneId": bone_rig["arm"], "tip": {"x": 2, "y": 0}})).get("boneId")
            # Leg inside the view (a field is 160 view pixels at the view's zoom; at (0, −3) it lay below the canvas).
            bone_rig["leg"] = (await mk({"root": {"x": 0, "y": -1.3}, "tip": {"x": 0, "y": -0.5}})).get("boneId")
            if zone:
                await cmd("anim.bone.influence.set", {"boneId": bone_rig["arm"], "type": "elliptical",
                                                      "lengthRadius": 1.5, "widthRadius": 0.7})
            await cmd("app.context.set", {"elementId": bone_rig[selected], "frame": 1})
            await cmd("edit.selection.set", {"context": "staging", "ids": [bone_rig[selected]]})
            if lock:
                await cmd("element.lock.set", {"elementIds": [bone_rig[lock]], "locked": True})
            if getattr(t, "cdp", None) is not None:
                await cmd("window.toolbar.set", {"toolbarId": "animationTools", "visible": True})
                await asyncio.sleep(0.6)
                t.click(f"animationTools.{tool}")
            else:
                await cmd("anim.tool.set", {"tool": tool})
            # The overlay drawn (a wait for the state, D-45): the rig's bones in the view's summary.
            for _ in range(40):
                shown = {b.get("boneId") for b in (await camera_view_summary()).get("bones") or []}
                if {bone_rig["arm"], bone_rig["hand"], bone_rig["leg"]} <= shown:
                    break
                await asyncio.sleep(0.25)
            else:
                raise RuntimeError("the Camera view draws no rig")
        return go

    async def rig_gone():
        with contextlib.suppress(Exception):
            await cmd("element.lock.set", {"locked": False, "apply": "all"})
        with contextlib.suppress(Exception):
            await cmd("anim.skeleton.delete", {"skeletonId": bone_rig["sk"], "keepSkin": False})
        await cmd("anim.tool.set", {"tool": "select"})

    async def bone_at(name):
        b = next((x for x in (await camera_view_summary()).get("bones") or [] if x.get("boneId") == bone_rig[name]), None)
        if not b:
            raise RuntimeError(f"the Camera view does not draw {name}")
        return b

    async def handle_at(kind):
        for _ in range(20):
            h = next((x for x in (await camera_view_summary()).get("boneHandles") or [] if x.get("kind") == kind), None)
            if h:
                return h["at"]
            await asyncio.sleep(0.25)
        raise RuntimeError(f"no {kind} handle drawn")

    def path(a, b, n=8):
        return [(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n) for i in range(n + 1)]

    def body(b, f=0.5):
        return (b["root"][0] + (b["tip"][0] - b["root"][0]) * f, b["root"][1] + (b["tip"][1] - b["root"][1]) * f)

    async def rig_state():
        s_ = await cmd("anim.skeleton.get", {"skeletonId": bone_rig["sk"], "frame": 1})
        bones_ = {b.get("id"): b for b in s_.get("bones") or []}
        return {"count": len(bones_), "bones": json.dumps(bones_, sort_keys=True),
                "parents": {k: v.get("parentBoneId") for k, v in bones_.items()},
                "hand": bones_.get(bone_rig.get("hand")) or {}, "arm": bones_.get(bone_rig.get("arm")) or {},
                "tool": (await cmd("anim.tool.get", {})).get("tool")}

    async def created_chained():
        tip = (await bone_at("hand"))["tip"]
        return path((tip[0] + 10, tip[1] - 30), (tip[0] + 60, tip[1] - 70))

    async def created_free():
        leg = await bone_at("leg")
        start = (leg["tip"][0] + 80, leg["tip"][1])
        return path(start, (start[0] + 60, start[1] - 40))

    async def setup_tip():
        at = await handle_at("boneTip")
        return path(at, (at[0] + 30, at[1] - 40))

    async def manipulate_body():
        b = body(await bone_at("hand"), 0.6)
        return path(b, (b[0], b[1] - 50))

    async def inverse_tip():
        tip = (await bone_at("hand"))["tip"]
        return path(tip, (tip[0] - 30, tip[1] - 60))

    async def forward_body():
        b = body(await bone_at("arm"), 0.6)
        return path(b, (b[0], b[1] - 40))

    async def zone_length():
        at = await handle_at("zoneLength")
        arm = await bone_at("arm")
        dx, dy = arm["tip"][0] - arm["root"][0], arm["tip"][1] - arm["root"][1]
        n = math.hypot(dx, dy) or 1.0
        return path(at, (at[0] + 30 * dx / n, at[1] + 30 * dy / n))

    async def parent_drag():
        return path(body(await bone_at("leg")), body(await bone_at("arm")))

    sel = lambda name: lambda prm: prm.get("boneId") == bone_rig[name]  # noqa: E731
    bone_tool_rows = (
        ("Bone creator: a drag chains a new bone to the selected one", "boneCreate", "hand", False, created_chained, [],
         "anim.bone.create", lambda prm, b: prm.get("parentBoneId") == bone_rig["hand"],
         lambda b, a, k: a["count"] == b["count"] + 1),
        ("Bone creator with Alt (the new-chain modifier, SI-246): a freestanding bone at the press", "boneCreate", "hand",
         False, created_free, ["alt"], "anim.bone.create",
         lambda prm, b: not prm.get("parentBoneId") and isinstance(prm.get("root"), dict),
         lambda b, a, k: a["count"] == b["count"] + 1 and sum(1 for p in a["parents"].values() if not p) == 3),
        ("Bone setup: the tip handle's drag sets the rest length and rotation", "boneSetup", "hand", False, setup_tip, [],
         "anim.bone.rest.set", lambda prm, b: sel("hand")(prm),
         lambda b, a, k: (a["hand"].get("rest") or {}) != (b["hand"].get("rest") or {})),
        ("Bone manipulator: the body's drag keys the rotation at the current frame", "boneManipulate", "hand", False,
         manipulate_body, [], "anim.bone.pose.set",
         lambda prm, b: [x.get("boneId") for x in prm.get("bones") or []] == [bone_rig["hand"]],
         lambda b, a, k: (a["hand"].get("current") or {}).get("rotation") != (b["hand"].get("current") or {}).get("rotation")),
        ("Natural movement (inverse): the tip's drag turns the chain", "boneInverse", "hand", False, inverse_tip, [],
         "anim.bone.reach.apply", lambda prm, b: True,
         lambda b, a, k: a["bones"] != b["bones"]),
        ("Natural movement (forward): the body's drag turns the bone and its child", "boneForward", "arm", False,
         forward_body, [], "anim.bone.reach.apply", lambda prm, b: True,
         lambda b, a, k: (a["arm"].get("current") or {}).get("rotation") != (b["arm"].get("current") or {}).get("rotation")),
        ("Bone influence: the zone's length handle's drag sets the length radius", "boneInfluence", "arm", True,
         zone_length, [], "anim.bone.influence.set", lambda prm, b: sel("arm")(prm) and "lengthRadius" in prm,
         lambda b, a, k: (a["arm"].get("influence") or {}).get("lengthRadius")
         != (b["arm"].get("influence") or {}).get("lengthRadius")),
        ("Bone parent: a drag from Leg onto Arm chains Leg to Arm", "boneParent", "leg", False, parent_drag, [],
         "anim.bone.parent.set", lambda prm, b: sel("leg")(prm) and prm.get("parentBoneId") == bone_rig["arm"],
         lambda b, a, k: a["parents"].get(bone_rig["leg"]) == bone_rig["arm"]),
    )
    for name, tool, selected, zone, points, mods, command, match, effect in bone_tool_rows:
        rows.append({"name": f"Camera view › {name}",
                     "spec": f"{spec_line(command)}; 05 §13.4; design note 13 §8",
                     "action": ("gesture", "cameraView", tool, points, mods),
                     "expect": (command, {}), "match": match, "undoOf": command,
                     "setup": scene_setup(rigged(tool, selected, zone)), "state": rig_state, "effect": effect,
                     "after": rig_gone, "disabled": None, "family": "scene"})

    async def tip_cancelled():
        return await t.cancelled_gesture("cameraView", (30, -40), await handle_at("boneTip"))

    rows.append({"name": "Camera view › a bone's tip handle held (Bone setup), a secondary click: cancelled, nothing sent, no menu",
                 "spec": "05 §13.4; ruling G-46 item 5", "action": ("none",), "custom": tip_cancelled, "expect": None,
                 "label": None, "setup": scene_setup(rigged("boneSetup", "hand")), "state": rig_state,
                 "effect": lambda b, a, k: a["bones"] == b["bones"], "after": rig_gone, "disabled": None,
                 "osOnly": True, "family": "scene", "mcpReason": SECOND_REASON})

    # Ruling F-113 (SI-246): after an Alt drag with the Bone creator, Windows' menu bar does not take the next key: a real
    # Alt drag, then the real key Shift+R in the Camera view changes the tool (with the menu bar awake the key would go
    # to the menu and the tool would stay the Bone creator).
    async def alt_dragged():
        pts = await created_free()
        await t.input_gesture("cameraView", "boneCreate", pts, ["alt"])
        await asyncio.sleep(0.8)

    rows.append({"name": "Camera view › after an Alt drag with the Bone creator the next key reaches the view (Shift+R "
                         "chooses Rotate; the menu bar stays asleep)",
                 "spec": f"{spec_line('anim.tool.set')}; 05 §13.4 (the new-chain modifier); rulings F-113, SI-246; "
                         "design note 13 §2",
                 "action": ("key", 0x52, "Shift+R", "cameraView", (0x10,)),
                 "expect": ("anim.tool.set", {"tool": "rotate", "cycleRotate": True}),
                 "match": has({"cycleRotate": True}), "label": None,
                 "setup": scene_setup(rigged("boneCreate"), alt_dragged), "state": rig_state,
                 "effect": lambda b, a, k: b["tool"] == "boneCreate" and a["tool"] == "rotate",
                 "after": rig_gone, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the native menu bar's wake on Alt's release is the operating system's, which only real "
                              "keys reach"})

    # Ruling F-138 item 2 (C63B-R2L-01; 05 line 396: "Selecting a node in a view selects it in the Timeline and shows its
    # properties"): with Hand current and selected, the Bone manipulator's click on Leg's body makes Leg the Timeline's
    # selected row (drawn on screen) and the current element, and the person's click brings the Properties panel's
    # Element page forward (an agent's played click asks for no page: the MCP form reads the kernel's facts).
    async def view_click_ready():
        await cmd("window.panel.set", {"panelId": "timeline", "visible": True})
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
        if getattr(t, "cdp", None) is None:
            return
        for _ in range(30):
            r_ = t.rect("properties.page.toolOptions")
            if r_ and not r_.get("hidden"):
                break
            await asyncio.sleep(0.2)
        else:
            raise RuntimeError("the Properties panel shows no page tabs")
        t.click("properties.page.toolOptions")
        # The skeleton's row expanded, so Leg's row is drawn.
        for _ in range(12):
            closed = t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"timeline.\"][aria-expanded=\"false\"]')]"
                              ".map(e => e.dataset.ttId)")
            if not closed:
                break
            t.click(closed[0])
            await asyncio.sleep(0.3)
        await asyncio.sleep(0.4)
        await focus_view("cameraView")

    async def leg_click():
        b = body(await bone_at("leg"))
        return [b, b]

    async def view_click_state():
        rows_ = sorted((await cmd("edit.selection.get", {"context": "timeline"})).get("ids") or [])
        staging = sorted((await cmd("edit.selection.get", {"context": "staging"})).get("ids") or [])
        current = ((await cmd("app.state.get", {})).get("element") or {}).get("id")
        out = {"rows": rows_, "staging": staging, "current": current, "tool": (await cmd("anim.tool.get", {})).get("tool")}
        if getattr(t, "cdp", None) is None:
            return {**out, "rowDrawn": "n/a", "page": "n/a"}
        leg = bone_rig.get("leg")
        out["rowDrawn"] = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"timeline.row.' + %s + '\"]');"
                                   " return e ? e.classList.contains('selected') : null; })()" % json.dumps(leg))
        out["page"] = t.cdp.js("document.querySelector('[data-tt-id=\"properties.page.element\"]')"
                               "?.getAttribute('aria-selected') ?? null")
        return out

    def view_click_sent(sent, before):
        leg = bone_rig.get("leg")
        return [(c.get("command"), c.get("params")) for c in sent] == [
            ("element.select", {"elementIds": [leg], "mode": "replace"}),
            ("element.current.set", {"elementId": leg}),
            ("edit.selection.set", {"context": "staging", "ids": [leg], "mode": "replace"})]

    def view_click_effect(b, a, k):
        leg, hand = bone_rig.get("leg"), bone_rig.get("hand")
        return (b["current"] == hand and b["rows"] != [leg] and a["rows"] == [leg] and a["staging"] == [leg]
                and a["current"] == leg and a["rowDrawn"] in (True, "n/a")
                and (a["page"] == "n/a" or (a["page"] == "true" and b["page"] != "true")))

    rows.append({"name": "Camera view › a bone tool's click selects the bone in the Timeline, makes it current and "
                         "shows its page (F-138 item 2)",
                 "spec": f"{spec_line('element.current.set')}; 05 line 396; ruling F-138 item 2; design note 2 §6",
                 "action": ("gesture", "cameraView", "boneManipulate", leg_click, []),
                 "expect": ("element.select", {}), "sentMatch": view_click_sent, "label": None,
                 "setup": scene_setup(rigged("boneManipulate"), view_click_ready), "state": view_click_state,
                 "effect": view_click_effect, "after": rig_gone, "disabled": None, "family": "scene"})

    # Ruling F-120 (04 line 72: a locked element cannot be selected or edited in the scene views): a press on a locked
    # bone grabs nothing (the Bone manipulator on Hand's body; Bone setup on its tip), and the arrow nudge of a locked
    # selected node does nothing. The Properties fields and an agent's commands still act (c63a_locks).
    for name, tool, points in (("Bone manipulator", "boneManipulate", manipulate_body),
                               ("Bone setup", "boneSetup", inverse_tip)):
        rows.append({"name": f"Camera view › {name} on a locked bone: the press grabs nothing (F-120)",
                     "spec": "04 line 72; 05 §13.4; ruling F-120 items 1 and 4; design note 13 §8",
                     "action": ("gesture", "cameraView", tool, points, []),
                     "expect": None, "label": None,
                     "setup": scene_setup(rigged(tool, lock="hand")), "state": rig_state,
                     "effect": lambda b, a, k: a["bones"] == b["bones"],
                     "after": rig_gone, "disabled": None, "family": "scene"})

    async def ann_locked():
        await cmd("edit.selection.set", {"context": "staging", "ids": [tree["Ann"]]})
        await cmd("element.lock.set", {"elementIds": [tree["Ann"]], "locked": True})
        await asyncio.sleep(0.5)

    async def ann_static():
        g = await cmd("anim.node.get", {"nodeId": tree["Ann"]})
        return {"static": json.dumps(g.get("static"), sort_keys=True)}

    async def unlock_all():
        await cmd("element.lock.set", {"locked": False, "apply": "all"})

    rows.append({"name": "Camera view › the arrow nudge of a locked selected element does nothing (F-120)",
                 "spec": "04 line 72; 05 line 350; ruling F-120 item 3; design note 13 §8",
                 "action": ("key", 0x27, "Right", "cameraView"), "expect": None, "label": None,
                 "setup": tree_setup(plain_display, ann_square, ann_locked), "state": ann_static,
                 "effect": lambda b, a, k: a["static"] == b["static"], "after": unlock_all,
                 "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "a real arrow key in the focused scene view; an agent's commands act on a locked element "
                              "by id (D-80)"})

    # M6 C6.3b (design note 13 §7; 05 §13.1, §13.5): the Animation menu's skeleton items, from the current bone (Hand,
    # selected), each by the real menu. Copy Rest Pose: Hand posed at 40 degrees (frame 1) and 60 (frame 12) first.
    async def hand_posed():
        await cmd("anim.bone.pose.set", {"frame": 1, "bones": [{"boneId": bone_rig["hand"], "rotation": 40}]})
        await cmd("anim.bone.pose.set", {"frame": 12, "bones": [{"boneId": bone_rig["hand"], "rotation": 60}]})
        await cmd("app.context.set", {"elementId": bone_rig["hand"], "frame": 1})

    async def hand_poses():
        def rot(s_):
            b_ = next((b for b in s_.get("bones") or [] if b.get("id") == bone_rig["hand"]), {})
            return (b_.get("current") or {}).get("rotation"), (b_.get("rest") or {}).get("rotation")
        f1, rest = rot(await cmd("anim.skeleton.get", {"skeletonId": bone_rig["sk"], "frame": 1}))
        f12, _ = rot(await cmd("anim.skeleton.get", {"skeletonId": bone_rig["sk"], "frame": 12}))
        sel = await cmd("edit.selection.get", {"context": "staging"})
        return {"f1": f1, "f12": f12, "rest": rest, "selected": sorted(sel.get("ids") or []), "sk": bone_rig["sk"]}

    near = lambda x, y: x is not None and y is not None and abs(x - y) < 1e-6  # noqa: E731
    rows.append({"name": "Animation › Select Skeleton Root (from the current bone)",
                 "spec": f"{spec_line('anim.skeleton.root.select')}; 05 §13.1; design note 13 §7",
                 "action": ("menu", ["Animation", "Select Skeleton Root"]),
                 "expect": ("anim.skeleton.root.select", {}), "label": None,
                 "setup": scene_setup(rigged("boneManipulate")), "state": hand_poses,
                 "effect": lambda b, a, k: b["selected"] != [a["sk"]] and a["selected"] == [a["sk"]],
                 "after": rig_gone, "disabled": None, "family": "scene"})
    rows.append({"name": "Animation › Copy Rest Pose to Current Frame",
                 "spec": f"{spec_line('anim.skeleton.restPose.apply')}; 05 §13.5; design note 13 §7",
                 "action": ("menu", ["Animation", "Copy Rest Pose to Current Frame"]),
                 "expect": ("anim.skeleton.restPose.apply", {"scope": "frame"}),
                 "undoOf": "anim.skeleton.restPose.apply",
                 "setup": scene_setup(rigged("boneManipulate"), hand_posed), "state": hand_poses,
                 "effect": lambda b, a, k: (near(b["f1"], 40) and near(a["f1"], a["rest"]) and near(a["f12"], 60)),
                 "after": rig_gone, "disabled": None, "family": "scene"})
    rows.append({"name": "Animation › Copy Rest Pose to All Keyframes",
                 "spec": f"{spec_line('anim.skeleton.restPose.apply')}; 05 §13.5; design note 13 §7",
                 "action": ("menu", ["Animation", "Copy Rest Pose to All Keyframes"]),
                 "expect": ("anim.skeleton.restPose.apply", {"scope": "allKeyframes"}),
                 "undoOf": "anim.skeleton.restPose.apply",
                 "setup": scene_setup(rigged("boneManipulate"), hand_posed), "state": hand_poses,
                 "effect": lambda b, a, k: (near(b["f12"], 60) and near(a["f1"], a["rest"])
                                            and near(a["f12"], a["rest"])),
                 "after": rig_gone, "disabled": None, "family": "scene"})

    # M6 C6.2b (05 §14.3; design note 10 §6): the Record tool chosen by a real click on the Animation tools palette, then
    # a real drag from inside Ann's box in the Camera view (a recording acts there only: the Top and Side views refuse
    # it, `orthographicView`), about 0.75 s long: the release records one anim.record.run (one step, "Record Motion"),
    # a key on each recorded frame.
    async def record_tool_chosen():
        await cmd("window.toolbar.set", {"toolbarId": "animationTools", "visible": True})
        await asyncio.sleep(0.6)
        t.click("animationTools.record")
        await asyncio.sleep(0.8)

    # Ruling F-102 item 3 (05 line 1049): while a recording is held the window makes the newest dot's frame current
    # (`timeline.currentFrame.set`, view state, no step). What a row sees depends on its form: a gesture row's commands
    # are its commit's (the release's anim.record.run; the frame steps are not the commit's), a custom row's are the
    # page's invocations (the frame steps; the commit goes by the gesture channel, its undo step shows it). Either way
    # nothing else is sent, the recording is one anim.record.run of its kind when it is seen, and the frame steps
    # advance. The row of its own reads the kernel's frame mid-drag.
    def frame_steps(sent):
        return [(c.get("params") or {}).get("frame") for c in sent if c.get("command") == "timeline.currentFrame.set"]

    def recorded_once(kind):
        def check(sent, _before):
            rest = [c for c in sent if c.get("command") != "timeline.currentFrame.set"]
            steps = frame_steps(sent)
            seen_ok = rest == [] or (len(rest) == 1 and rest[0].get("command") == "anim.record.run"
                                     and (rest[0].get("params") or {}).get("kind") == kind)
            return seen_ok and steps == sorted(steps) and len(set(steps)) == len(steps)
        return check

    async def record_drag():
        x, y = hand["centre"]
        return [(x + 2 * i, y + (i % 5)) for i in range(26)]

    async def record_state():
        keys = (await cmd("anim.key.list", {"nodeId": tree["Ann"]})).get("keys") or []
        doc = await cmd("doc.state.get", {})
        return {"keys": len(keys), "rev": doc.get("documentRev"), "tool": (await cmd("anim.tool.get", {})).get("tool")}

    async def record_after():
        with contextlib.suppress(Exception):
            await cmd("anim.key.remove", {"nodeIds": [tree["Ann"]], "all": True})
        await cmd("anim.tool.set", {"tool": "select"})

    rows.append({"name": "Camera view › the Record tool (a real click on the palette) records a real drag from inside the "
                         "box (one step)",
                 "spec": f"05 §14.3; {spec_line('anim.record.run')}; design note 10 §6",
                 "action": ("gesture", "cameraView", "record", record_drag, []),
                 "expect": ("anim.record.run", {}), "sentMatch": recorded_once("translate"), "label": "Record Motion",
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen),
                 "state": record_state,
                 "effect": lambda b, a, k: (b["tool"] == "record" and a["keys"] > b["keys"] + 3
                                            and a["rev"] == (b["rev"] or 0) + 1),
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "a recording is the person's real drag in real time (its samples' times); an agent records "
                              "with anim.record.run and its samples"})

    # Ruling F-102 item 2 (C62B-R1B-02; 05 lines 1045, 1047): the Record tool's rotation handle, drawn from the
    # kernel's furniture (form 1.8; the Camera view's summary carries it as drawn); a real drag from it around the box
    # records rotation: the keys it adds are rotation keys only.
    async def rotate_handle_at():
        size = [0, 0]
        for _ in range(40):
            at = ((camera_summary().get("furniture") or {}).get("rotate"))
            size = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"cameraView.canvas\"]')"
                            "?.getBoundingClientRect(); return b ? [b.width, b.height] : null; })()") or [0, 0]
            if at and 0 <= at[0] <= size[0] and 0 <= at[1] <= size[1]:
                hand["rotate"] = (at[0], at[1])
                return
            await asyncio.sleep(0.25)
        # A press outside the canvas reaches nothing: say so rather than fail later with an empty send.
        raise RuntimeError(f"the rotation handle lies outside the Camera view ({size[0]} x {size[1]} pixels): "
                           f"{camera_summary().get('furniture')}")

    async def rotate_drag():
        x, y = hand["rotate"]
        cx, cy = hand["centre"]
        r = max(math.hypot(x - cx, y - cy), 10.0)
        a0 = math.atan2(y - cy, x - cx)
        return [(cx + r * math.cos(a0 + 0.05 * i), cy + r * math.sin(a0 + 0.05 * i)) for i in range(26)]

    async def added_channels():
        keys = (await cmd("anim.key.list", {"nodeId": tree["Ann"]})).get("keys") or []
        return {"keys": sorted([k.get("frame"), sorted(k.get("channels") or [])] for k in keys)}

    def rotation_only(b, a, _k):
        added = [k for k in a["keys"] if k not in b["keys"]]
        return len(added) > 3 and all(ch == ["rotation"] for _f, ch in added)

    rows.append({"name": "Camera view › the Record tool's rotation handle (drawn) records rotation keys only",
                 "spec": "05 §14.3 lines 1045, 1047; docs/canvas-format.md §17; ruling F-102 item 2",
                 "action": ("gesture", "cameraView", "record", rotate_drag, []),
                 "expect": ("anim.record.run", {}), "sentMatch": recorded_once("rotate"), "label": "Record Motion",
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen,
                                     rotate_handle_at),
                 "state": added_channels, "effect": rotation_only,
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "a recording is the person's real drag in real time; an agent records rotation with "
                              "anim.record.run {kind: rotate}"})

    # Ruling F-102 item 1 (C62B-R1B-01; 05 line 1032): the Motion recording panel hidden and the Select tool chosen; a
    # real click on the palette's Record shows the panel (the kernel's arrangement and the window's panel on screen).
    async def record_panel_hidden():
        await cmd("anim.tool.set", {"tool": "select"})
        await cmd("window.toolbar.set", {"toolbarId": "animationTools", "visible": True})
        await cmd("window.panel.set", {"panelId": "motionRecording", "visible": False})
        await asyncio.sleep(0.6)

    async def record_panel_state():
        panels = await cmd("window.panel.list", {})
        listed = panels if isinstance(panels, list) else panels.get("panels") or []
        kernel = any(p.get("panelId") == "motionRecording" and p.get("visible") is True for p in listed)
        on_screen = (t.cdp.js("document.querySelector('[data-tt-id=\"motionRecording\"]') !== null")
                     if getattr(t, "cdp", None) is not None else kernel)
        return {"kernel": kernel, "screen": on_screen, "tool": (await cmd("anim.tool.get", {})).get("tool")}

    rows.append({"name": "Animation tools › Record (a real click) shows the Motion recording panel",
                 "spec": f"05 line 1032; {spec_line('anim.tool.set')}; F-102 item 1",
                 "action": ("dom", "animationTools.record"),
                 "expect": ("anim.tool.set", {"tool": "record"}), "label": None,
                 "setup": tree_setup(record_panel_hidden), "state": record_panel_state,
                 "effect": lambda b, a, k: (not b["kernel"] and not b["screen"] and a["kernel"] and a["screen"]
                                            and a["tool"] == "record"),
                 "after": record_after, "disabled": None, "family": "scene"})

    # Ruling F-90 (05 line 1056: "During a recording other scene interaction is blocked"): a real recording press held,
    # then the frame-step key (.) and a scene tool key (Shift+R) pressed mid-drag: neither runs, and the release records
    # once. With Escape pressed before the release, the recording is cancelled and nothing is committed.
    def held_record_flow(escape, accelerators=False):
        async def flow():
            x, y = hand["centre"]
            box = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"cameraView.canvas\"]')"
                           ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()")
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))

            def at(px, py):
                return (origin.x + int((box["x"] + px) * box["dpr"]), origin.y + int((box["y"] + py) * box["dpr"]))

            u32.SetCursorPos(*at(x, y))
            time.sleep(0.15)
            if not e6._send_button(True):
                raise RuntimeError("SendInput refused the press")
            try:
                for i in range(1, 9):
                    u32.SetCursorPos(*at(x + 3 * i, y + (i % 3)))
                    time.sleep(0.03)
                # The press's answer arrives within this wait: the hold is set before the keys.
                time.sleep(0.5)
                if accelerators:
                    key(0x5A, 0x11)  # Ctrl+Z (Edit > Undo's accelerator)
                    key(0x5A, 0x11, 0x10)  # Ctrl+Shift+Z (Edit > Redo's accelerator)
                else:
                    key(0xBE)  # . (next frame)
                    key(0x52, 0x10)  # Shift+R (the Rotate tool, cycling)
                if escape:
                    key(0x1B)
                for i in range(9, 18):
                    u32.SetCursorPos(*at(x + 3 * i, y + (i % 3)))
                    time.sleep(0.03)
            finally:
                e6._send_button(False)
            await asyncio.sleep(1.2)
            pressed = "Ctrl+Z and Ctrl+Shift+Z (the menu's accelerators)" if accelerators else ". and Shift+R"
            return (f"a real recording press held, {pressed} pressed mid-drag" + (", then Escape" if escape else "")
                    + ", the real release")
        return flow

    # Ruling F-105 item 3 (case 10): the focus left in the Timeline before the press (on its first toolbar button),
    # then a real recording press held in the Camera view and the Right and Down arrows pressed: the Timeline's own key
    # handler moves nothing (no current-cell command), the release records once.
    def timeline_then_held_flow():
        async def flow():
            # The focus in the Timeline (its first toolbar button): a key from it reaches the Timeline's own handler.
            t.cdp.js("document.querySelector('[data-tt-id=\"timeline.toolbar\"] button')?.focus()")
            await asyncio.sleep(0.4)
            x, y = hand["centre"]
            box = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"cameraView.canvas\"]')"
                           ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()")
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))

            def at(px, py):
                return (origin.x + int((box["x"] + px) * box["dpr"]), origin.y + int((box["y"] + py) * box["dpr"]))

            u32.SetCursorPos(*at(x, y))
            time.sleep(0.15)
            if not e6._send_button(True):
                raise RuntimeError("SendInput refused the press")
            try:
                for i in range(1, 9):
                    u32.SetCursorPos(*at(x + 3 * i, y + (i % 3)))
                    time.sleep(0.03)
                time.sleep(0.5)
                key(0x27)  # Right
                key(0x28)  # Down
                for i in range(9, 18):
                    u32.SetCursorPos(*at(x + 3 * i, y + (i % 3)))
                    time.sleep(0.03)
            finally:
                e6._send_button(False)
            await asyncio.sleep(1.2)
            return "the focus in the Timeline, a real recording press held, Right and Down, the real release"
        return flow

    async def held_state():
        st = await record_state()
        st["frame"] = (await cmd("app.state.get", {})).get("frame")
        return st

    only_record = recorded_once("translate")

    rows.append({"name": "Camera view › keys pressed during a held recording do not run; the release records once",
                 "spec": "05 line 1056; ruling F-90", "action": ("none",), "custom": held_record_flow(False),
                 "expect": ("anim.record.run", {}), "sentMatch": only_record, "label": "Record Motion",
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen),
                 "state": held_state,
                 "effect": lambda b, a, k: (a["tool"] == "record" and a["keys"] > b["keys"] + 3
                                            and a["rev"] == (b["rev"] or 0) + 1),
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the held press and the keys are the person's real input; an agent's change waits for the "
                              "gesture (D-12)"})
    rows.append({"name": "Camera view › arrow keys left with the Timeline during a held recording move nothing",
                 "spec": "05 line 1056; rulings F-90, F-105 item 3", "action": ("none",),
                 "custom": timeline_then_held_flow(), "expect": ("anim.record.run", {}),
                 "sentMatch": lambda sent, before: (only_record(sent, before)
                                                    and not any(c.get("command") in ("xsheet.currentCell.set",
                                                                                     "app.frame.move") for c in sent)),
                 "label": "Record Motion",
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen),
                 "state": held_state,
                 "effect": lambda b, a, k: a["keys"] > b["keys"] + 3 and a["rev"] == (b["rev"] or 0) + 1,
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the held press and the keys are the person's real input"})
    # Ruling F-105 item 3: the native menu's accelerators (Undo, Redo) pressed during a held recording run nothing: no
    # undo or redo reaches the executor, and the release records once.
    rows.append({"name": "Camera view › the menu's accelerators during a held recording run nothing; the release "
                         "records once",
                 "spec": "05 line 1056; rulings F-90, F-105 item 3", "action": ("none",),
                 "custom": held_record_flow(False, True), "expect": ("anim.record.run", {}),
                 "sentMatch": lambda sent, before: (only_record(sent, before)
                                                    and not any(c.get("command") in ("edit.undo", "edit.redo")
                                                                for c in sent)),
                 "label": "Record Motion",
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen),
                 "state": held_state,
                 "effect": lambda b, a, k: a["keys"] > b["keys"] + 3 and a["rev"] == (b["rev"] or 0) + 1,
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the held press and the accelerators are the person's real input"})
    rows.append({"name": "Camera view › Escape during a held recording cancels it; nothing is committed",
                 "spec": "05 line 1056, line 399; ruling F-90", "action": ("none",), "custom": held_record_flow(True),
                 "expect": None,
                 "sentMatch": lambda sent, before: (all(c.get("command") == "timeline.currentFrame.set" for c in sent)
                                                    and len(frame_steps(sent)) >= 2
                                                    and frame_steps(sent)[-1] == before.get("frame")),
                 "label": None,
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen),
                 "state": held_state,
                 "effect": lambda b, a, k: a == b,
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the held press and the keys are the person's real input; an agent's change waits for the "
                              "gesture (D-12)"})

    mid: dict = {}

    async def advancing_flow():
        x, y = hand["centre"]
        box = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"cameraView.canvas\"]')"
                       ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))

        def at(px, py):
            return (origin.x + int((box["x"] + px) * box["dpr"]), origin.y + int((box["y"] + py) * box["dpr"]))

        mid.clear()
        u32.SetCursorPos(*at(x, y))
        time.sleep(0.15)
        if not e6._send_button(True):
            raise RuntimeError("SendInput refused the press")
        try:
            for i in range(1, 31):
                u32.SetCursorPos(*at(x + 2 * i, y + (i % 4)))
                time.sleep(0.04)
            # Mid-drag, the button still down: the kernel's current frame.
            mid["frame"] = (await cmd("app.state.get", {})).get("frame")
            for i in range(31, 41):
                u32.SetCursorPos(*at(x + 2 * i, y + (i % 4)))
                time.sleep(0.04)
        finally:
            e6._send_button(False)
        await asyncio.sleep(1.2)
        return f"a real recording press held about 1.6 s (the current frame read mid-drag: {mid.get('frame')}), the real release"

    async def advancing_state():
        st = await held_state()
        keys = (await cmd("anim.key.list", {"nodeId": tree["Ann"]})).get("keys") or []
        st["lastKey"] = max((k.get("frame") or 0 for k in keys), default=None)
        st["mid"] = mid.get("frame")
        return st

    rows.append({"name": "Camera view › the current frame advances while a recording is held",
                 "spec": "05 line 1049; design note 7 §2 step 6; ruling F-102 item 3", "action": ("none",),
                 "custom": advancing_flow, "expect": ("anim.record.run", {}), "sentMatch": recorded_once("translate"),
                 "label": "Record Motion",
                 "setup": tree_setup(plain_display, detach_ann, ann_square, camera_unsqueezed, ann_box_centre, record_tool_chosen),
                 "state": advancing_state,
                 "effect": lambda b, a, k: (a["mid"] is not None and b["frame"] is not None and a["mid"] > b["frame"]
                                            and a["lastKey"] is not None and a["frame"] >= a["lastKey"] > a["mid"] - 1),
                 "after": record_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the held press is the person's real input in real time; an agent records with "
                              "anim.record.run, whose answer is the frame after it"})

    async def lost_capture_flow():
        # A real press on Ann's furniture, held and moved; an agent asks to move Ann meanwhile (user priority: the
        # change waits while the person's gesture lasts, 11 §6.4, D-12); then the canvas loses its pointer capture
        # while the real button is still down (the browser's own `releasePointerCapture`: bringing another window to
        # the front leaves the capture with the webview, found on the workstation), and the button is released.
        # Recorded: whether the agent's call was waiting when the capture was lost, its answer, and the status line.
        seen: dict = {}
        hand["seen"] = seen
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        box = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"cameraView.canvas\"]')"
                       "?.getBoundingClientRect(); return b ? {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1} : null; })()")
        x, y = hand["centre"]
        sx, sy = origin.x + (box["x"] + x) * box["dpr"], origin.y + (box["y"] + y) * box["dpr"]
        u32.SetCursorPos(int(sx), int(sy))
        await asyncio.sleep(0.1)
        e6._send_button(True)
        for k in range(1, 6):
            await asyncio.sleep(0.05)
            u32.SetCursorPos(int(sx + 6 * k), int(sy + 2 * k))
        await asyncio.sleep(0.3)
        agent = asyncio.ensure_future(e2e.run_cmd(t.s, "anim.transform.set", {
            "nodeIds": [tree["Ann"]], "target": "static", "relative": True, "position": {"x": 5.0, "y": 0.0}}))
        await asyncio.sleep(0.8)
        seen["agentWaitingAtLoss"] = not agent.done()
        seen["captureReleased"] = t.cdp.js(
            "(() => { const c = document.querySelector('[data-tt-id=\"cameraView.canvas\"] canvas'); if (!c) return null;"
            " const had = c.hasPointerCapture(1); if (had) c.releasePointerCapture(1); return had; })()")
        await asyncio.sleep(0.6)
        e6._send_button(False)
        env = await asyncio.wait_for(agent, 30)
        seen["agentStatus"] = env.get("status")
        seen["agentCode"] = (env.get("error") or {}).get("code")
        await asyncio.sleep(0.5)
        return "a real press held on Ann's furniture; an agent's move asked; the canvas's capture released; the release"

    rows.append({"name": "Camera view › a lost pointer capture while an agent's change waits: nothing sent, the agent's "
                         "change applies after the gesture",
                 "spec": "11 §6.4 (user priority); D-12; plan lines 225-228; E-86 item 1; ruling F-45 item 1 "
                         "(C61B-R1S-01); F-47 (by real input)",
                 "action": ("none",), "custom": lost_capture_flow, "expect": None, "label": None,
                 # Only the agent's move: the person's drag commits nothing.
                 "expectSteps": [["Move Element", "agent"]],
                 "setup": status_cleared(tree_setup(plain_display, ann_square, ann_box_centre)), "state": ann_static_and_status,
                 "effect": lambda b, a, k: (a["static"] != b["static"] and a["seen"].get("agentWaitingAtLoss") is True
                                            and a["seen"].get("captureReleased") is True
                                            and a["seen"].get("agentStatus") == "ok"),
                 "disabled": None, "osOnly": True, "family": "scene",
                 "mcpReason": "a lost capture is the operating system's: an agent's gesture has no capture to lose"})

    # Ruling F-54 (F-53 item 1, C61B-R2S-01): the peg-only arrow nudge by a real key with the peg scaled, then scaled
    # and rotated: one press moves the peg (its box, view pixels) one view pixel along the view's axis.
    def peg_posed(scale, rotation):
        async def go():
            await cmd("anim.transform.set", {"nodeIds": [tree["FlowP"]], "target": "static",
                                             "scale": {"x": scale, "y": scale}, "rotation": rotation})
        return go

    async def peg_unposed():
        await peg_only_off()
        with contextlib.suppress(Exception):
            await cmd("anim.transform.set", {"nodeIds": [tree["FlowP"]], "target": "static",
                                             "scale": {"x": 1.0, "y": 1.0}, "rotation": 0.0})

    async def ann_selected_settled():
        # Ann selected (under its peg), then the box the window draws read until it is the peg's (peg-only mode on).
        await cmd("anim.tool.set", {"tool": "select"})
        await cmd("edit.selection.set", {"context": "staging", "ids": [tree["Ann"]]})
        await asyncio.sleep(0.8)

    async def box_state():
        for _ in range(20):
            box = (camera_summary().get("furniture") or {}).get("box")
            if box:
                return {"centre": [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2]}
            await asyncio.sleep(0.25)
        return {"centre": None}

    def moved_one_right(b, a, k):
        if not (b["centre"] and a["centre"]):
            return False
        return abs(a["centre"][0] - b["centre"][0] - 1.0) < 0.05 and abs(a["centre"][1] - b["centre"][1]) < 0.05

    for scale, rotation in ((2.0, 0.0), (2.0, 45.0)):
        rows.append({"name": f"Camera view › a peg-only arrow nudge, the peg scaled {scale:g} and rotated {rotation:g}°: "
                             "the peg moves one view pixel right",
                     "spec": "05 line 350 (one view pixel per press along the view's axes), lines 472-476; ruling F-53 "
                             "item 1 (C61B-R2S-01); F-54",
                     "action": ("key", 0x27, "Right", "cameraView"),
                     "expect": ("anim.transform.set", "the peg, relative, the peg's own one-pixel vector"),
                     "match": lambda prm, b: prm.get("nodeIds") == [tree["FlowP"]] and prm.get("relative") is True,
                     "label": "Move Peg",
                     "setup": tree_setup(plain_display, ann_square, peg_posed(scale, rotation), ann_selected_settled,
                                         peg_only_on, ann_selected_settled),
                     "state": box_state, "effect": moved_one_right, "after": peg_unposed,
                     "disabled": None, "osOnly": True, "family": "scene",
                     "mcpReason": "a real arrow key in the focused scene view; an agent sends the command with its vector"})


    # ----- C4.4a: the dock tab's panel checklist on the shared menu (01 §5.4 lines 387-388; design note 1 §9): each
    # panel's visibility toggled as the kernel completes the reference (shown and in front: hide; else show) -----
    async def panel_list():
        return {p["panelId"]: p for p in await cmd("window.panel.list", {}) or []}

    def front_shown(b, pid):
        e = b.get(pid) or {}
        return bool(e.get("visible") and (e.get("current") or e.get("floating")))

    checklist = sorted(i.split(".", 1)[1] for i in (r["id"] for r in json.loads(
        (ROOT / "desktop/src/ui-bindings/parity.json").read_text(encoding="utf-8"))["dom"]) if i.startswith("panelChecklist."))
    # The central view's item is disabled: it is never hidden or floated (prechecks.rs `window_panel_set`; the checklist
    # shows the kernel's reason), so its row is the Vitest's disabled item, not a toggle here. The rows put the Camera
    # view in the middle first: a row before may have left another view there.
    async def camera_central():
        camera = (await panel_list()).get("cameraView") or {}
        if camera.get("area") != "central" or camera.get("floating"):
            await cmd("window.panel.move", {"panelId": "cameraView", "area": "central", "position": "tab"})
        await cmd("window.panel.set", {"panelId": "cameraView", "visible": True})
        await asyncio.sleep(0.5)

    for pid in (p_ for p_ in checklist if p_ != "cameraView"):
        tab = "tab.cameraView"
        rows.append({"name": f"dock tab menu › {pid}", "spec": f"{spec_line('window.panel.set')}; 01 §5.4 lines 387-388",
                     "action": ("context", tab, f"panelChecklist.{pid}"),
                     "expect": (lambda p_: lambda b: ("window.panel.set", {"panelId": p_, "visible": not front_shown(b, p_)}))(pid),
                     "label": None, "setup": camera_central, "state": panel_list, "toggle": True,
                     "effect": (lambda p_: lambda b, a, k: (a.get(p_) or {}) != (b.get(p_) or {}))(pid), "disabled": None,
                     "osOnly": True,
                     "mcpReason": "the checklist opens with a secondary click on a tab; its reference is the Window menu's "
                                  "panel item's, completed by the kernel as a toggle"})

    # ----- C4.4a: Preferences › Agent access (01 §7.3; 11 §15.1; design note 2 §2): each control edited, then OK, which
    # sends that group's one command (never prefs.set). The server's own check box is not a row here: switching it off
    # ends this table's HTTP session (the agent e2e switches it off and on); Allow remote connections is disabled. -----
    SEED_POLICY = {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 2048,
                   "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}
    AGENT_KEYS = ["agent.server.port", "agent.policy.defaults", "agent.typedTools", "agent.activity.persist"]

    async def agent_prefs():
        return (await cmd("prefs.get", {"keys": AGENT_KEYS})).get("values") or {}

    async def user_cmd(command, params):
        # The person's call, from the page (scope `app` refuses an agent's): the setup's own, before the row records.
        t.cdp.js("window.__TAURI_INTERNALS__.invoke('run_command', {json: JSON.stringify({command: %s, params: %s})}).then(() => true)"
                 % (json.dumps(command), json.dumps(params)))
        await asyncio.sleep(0.3)

    async def agent_defaults():
        # The server runs from the launch flag; its preference on too, so the page's port field is enabled.
        await user_cmd("prefs.set", {"values": {"agent.server.enabled": True, "agent.server.port": 47215}})
        await user_cmd("agent.policy.defaults.set", SEED_POLICY)
        await user_cmd("agent.typedTools.set", {"enabled": False, "namespaces": []})
        await user_cmd("agent.activity.persist.set", {"enabled": False})

    async def shown_dom(ident, timeout=10.0):
        # A wait for a state (D-45): the element is in the page.
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % json.dumps(ident)):
                return True
            await asyncio.sleep(0.1)
        return False

    def agent_flow(edit, label):
        async def flow():
            choose_menu(["File", "Preferences"])
            if not await shown_dom("preferences.category.agent"):
                raise RuntimeError("the Preferences dialog did not open")
            t.click("preferences.category.agent")
            if not await shown_dom("agentAccess.status"):
                raise RuntimeError("the Agent access page did not show")
            # Opening the dialog is the menu item's own command (its own row): the row records what OK sends.
            t.clear()
            await edit()
            await asyncio.sleep(0.3)
            t.click("preferences.submit")
            await asyncio.sleep(1.2)
            return f"real input in Preferences › Agent access ({label}), then OK"
        return flow

    def typed_into(ident, text):
        async def edit():
            await shown_dom(ident)
            front()
            t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); e.focus(); e.select(); return true; })()"
                     % json.dumps(ident))
            type_text(text)
        return edit

    def clicked(ident):
        async def edit():
            t.click(ident)
        return edit

    async def choose_observe():
        # The policy list: a real click, then the arrow keys to Observe (the first option) and Enter.
        t.click("agentAccess.policy")
        await asyncio.sleep(0.3)
        for _ in range(3):
            key(0x26)
        key(0x0D)

    pol = lambda v: v.get("agent.policy.defaults") or {}  # noqa: E731
    agent_rows = [
        ("port", typed_into("agentAccess.port", "47300"), ("agent.server.set", {"enabled": True, "port": 47300}),
         lambda b, a, k: a.get("agent.server.port") == 47300),
        ("policy", choose_observe, ("agent.policy.defaults.set", {"policy": "observe"}),
         lambda b, a, k: pol(a).get("policy") == "observe"),
        ("maxJobs", typed_into("agentAccess.maxJobs", "3"), ("agent.policy.defaults.set", {"maxJobs": 3}),
         lambda b, a, k: pol(a).get("maxJobs") == 3),
        ("maxBatchSteps", typed_into("agentAccess.maxBatchSteps", "500"), ("agent.policy.defaults.set", {"maxBatchSteps": 500}),
         lambda b, a, k: pol(a).get("maxBatchSteps") == 500),
        ("maxInlineImagePx", typed_into("agentAccess.maxInlineImagePx", "1024"),
         ("agent.policy.defaults.set", {"maxInlineImagePx": 1024}), lambda b, a, k: pol(a).get("maxInlineImagePx") == 1024),
        ("maxInlineBytes", typed_into("agentAccess.maxInlineBytes", "8"), ("agent.policy.defaults.set", {"maxInlineBytes": 8388608}),
         lambda b, a, k: pol(a).get("maxInlineBytes") == 8388608),
        ("askInApp", clicked("agentAccess.askInApp"), ("agent.policy.defaults.set", {"askInApp": False}),
         lambda b, a, k: pol(a).get("askInApp") is False),
        ("letAgentMoveView", clicked("agentAccess.letAgentMoveView"), ("agent.policy.defaults.set", {"letAgentMoveView": False}),
         lambda b, a, k: pol(a).get("letAgentMoveView") is False),
        ("highlightAgentChanges", clicked("agentAccess.highlightAgentChanges"),
         ("agent.policy.defaults.set", {"highlightAgentChanges": False}), lambda b, a, k: pol(a).get("highlightAgentChanges") is False),
        ("typedTools", clicked("agentAccess.typedTools"), ("agent.typedTools.set", {"enabled": True, "namespaces": []}),
         lambda b, a, k: (a.get("agent.typedTools") or {}).get("enabled") is True),
        ("persist", clicked("agentAccess.persist"), ("agent.activity.persist.set", {"enabled": True}),
         lambda b, a, k: a.get("agent.activity.persist") is True),
    ]
    for a_ident, a_edit, a_expect, a_eff in agent_rows:
        rows.append({"name": f"Preferences › Agent access › {a_ident}", "spec": f"{spec_line(a_expect[0])}; 01 §7.3 (Agent access); 11 §15.1",
                     "action": ("none",), "custom": agent_flow(a_edit, a_ident), "expect": a_expect, "label": None,
                     "setup": agent_defaults, "state": agent_prefs, "effect": a_eff, "disabled": None, "after": agent_defaults,
                     "mcpReason": "the controls are staged in the Preferences dialog and sent by its OK"})

    # D-61: the dialog's numeric fields refuse letters and an out-of-range value at the field (read after a real Tab
    # moves the focus out of it); OK then sends nothing and the preferences keep their values.
    seen_fields: dict = {}

    def typed_then_tab(ident, text):
        async def edit():
            await typed_into(ident, text)()
            key(0x09)
            await asyncio.sleep(0.3)
            seen_fields[ident] = t.cdp.js(
                "(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                " return e ? {value: e.value, problem: e.dataset.ttProblem ?? null} : null; })()" % json.dumps(ident))
        return edit

    def staged_refused(ident, retained):
        got = seen_fields.get(ident) or {}
        return got.get("problem") is not None and _same_number(got.get("value"), retained)

    MB = 1048576
    for a_ident, a_bad, a_read in (
            ("port", "80", lambda v: v.get("agent.server.port")),
            ("maxJobs", "9", lambda v: pol(v).get("maxJobs")),
            ("maxBatchSteps", "100001", lambda v: pol(v).get("maxBatchSteps")),
            ("maxInlineImagePx", "100", lambda v: pol(v).get("maxInlineImagePx")),
            ("maxInlineBytes", "2000", lambda v: (pol(v).get("maxInlineBytes") or 0) / MB)):
        for a_kind, a_text in (("invalid", "abc"), ("out of range", a_bad)):
            f_ident = f"agentAccess.{a_ident}"
            rows.append({"name": f"Preferences › Agent access › {a_ident} ({a_kind})", "spec": "01 §7.3 (Agent access); D-61",
                         "action": ("none",), "custom": agent_flow(typed_then_tab(f_ident, a_text), a_ident),
                         "expect": None, "label": None, "setup": agent_defaults, "state": agent_prefs,
                         "effect": (lambda i_, r_: lambda b, a, k: a == b and staged_refused(i_, r_(b)))(f_ident, a_read),
                         "disabled": None, "after": agent_defaults,
                         "mcpReason": "the controls are staged in the Preferences dialog and sent by its OK"})

    # D-62 item 2 (C44A-R1-41): the agent token in Preferences. Copy puts it on the clipboard (read back and compared
    # with the discovery file's by hash); Show reveals it to the person while no surface an agent reads carries it: the
    # window tree reports it redacted, a capture made while it is shown has the mask painted (the field's pixels equal
    # those of the masked field), and neither the activity export nor the application's log contains it.
    token_case: dict = {}

    def discovery_token():
        return json.loads((t.work / "discovery.json").read_text(encoding="utf-8")).get("token") or ""

    def sha(text):
        import hashlib
        return hashlib.sha256((text or "").encode("utf-8")).hexdigest()

    async def open_agent_page():
        choose_menu(["File", "Preferences"])
        if not await shown_dom("preferences.category.agent"):
            raise RuntimeError("the Preferences dialog did not open")
        t.click("preferences.category.agent")
        if not await shown_dom("agentAccess.token"):
            raise RuntimeError("the Agent access page did not show")

    def token_field():
        return t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"agentAccess.token\"]'); if (!e) return null;"
                        " const b = e.getBoundingClientRect(); return {value: e.value, x: b.x, y: b.y, w: b.width, h: b.height,"
                        " vw: window.innerWidth}; })()")

    def crop(png, f):
        w, h, ch, rows_ = c42.png_rgba(png)
        k = w / f["vw"]
        x0, y0 = int(f["x"] * k), int(f["y"] * k)
        x1, y1 = min(w, int((f["x"] + f["w"]) * k)), min(h, int((f["y"] + f["h"]) * k))
        return [bytes(r[x0 * ch:x1 * ch]) for r in rows_[y0:y1]]

    def overpainted(png, f):
        """Every pixel of the field's rectangle is the host's overpaint colour (D-69 item 1: 0x80 grey)."""
        w, h, ch, rows_ = c42.png_rgba(png)
        k = w / f["vw"]
        x0, y0 = int(f["x"] * k), int(f["y"] * k)
        x1, y1 = min(w, int((f["x"] + f["w"]) * k)), min(h, int((f["y"] + f["h"]) * k))
        grey = bytes([0x80, 0x80, 0x80])
        return x1 > x0 and y1 > y0 and all(bytes(r[x * ch:x * ch + 3]) == grey
                                           for r in rows_[y0:y1] for x in range(x0, x1))

    async def token_copy_flow():
        await open_agent_page()
        t.clear()
        t.click("agentAccess.token.copy")
        await asyncio.sleep(0.6)
        token_case["clipboard"] = sha(clipboard_text())
        token_case["copyTree"] = json.dumps(await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32}))
        key(0x1B)
        await asyncio.sleep(0.5)
        return "real clicks in Preferences › Agent access: Copy"

    async def token_show_flow():
        await open_agent_page()
        before = token_field()
        masked = c42.png_of(await e2e.run_cmd(t.s, "inspect.screenshot", {"target": "window"}))
        t.clear()
        t.click("agentAccess.token.show")
        await asyncio.sleep(0.6)
        shown = token_field()
        token_case["shown"] = sha((shown or {}).get("value"))
        # What an agent reads while the person has it shown.
        token_case["tree"] = json.dumps(await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32}))
        shot = c42.png_of(await e2e.run_cmd(t.s, "inspect.screenshot", {"target": "window"}))
        await asyncio.sleep(0.3)
        token_case["afterCapture"] = (token_field() or {}).get("value")
        token_case["sameAsMasked"] = bool(masked and shot and before and crop(masked, before) == crop(shot, before))
        # D-69 item 1: the host painted the field's rectangle over in the capture taken while it is shown.
        token_case["overpainted"] = bool(shot and before and overpainted(shot, before))
        export = t.work / "token-activity.jsonl"
        await e2e.run_cmd(t.s, "agent.activity.export", {"path": str(export), "onExists": "overwrite"})
        await asyncio.sleep(0.5)
        token_case["export"] = export.read_text(encoding="utf-8") if export.exists() else ""
        log = t.work / "discovery.log"
        token_case["log"] = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
        key(0x1B)
        await asyncio.sleep(0.5)
        return "real clicks in Preferences › Agent access: Show, then an agent's inspect_ui, screenshot and export"

    def token_absent(text):
        tok = discovery_token()
        return bool(tok) and tok not in (text or "")

    async def nothing_state():
        return {}

    rows.append({"name": "Preferences › Agent access › token Copy", "spec": "11 §4 lines 107-108; D-62 item 2",
                 "action": ("none",), "custom": token_copy_flow, "expect": None, "label": None,
                 "setup": None, "state": nothing_state,
                 "effect": lambda b, a, k: token_case.get("clipboard") == sha(discovery_token())
                 and token_absent(token_case.get("copyTree")),
                 "disabled": None, "osOnly": True, "after": close_dialogs,
                 "mcpReason": "the Preferences dialog opens from the native menu, which only real input reaches"})
    rows.append({"name": "Preferences › Agent access › token Show", "spec": "11 §4 lines 107-108; D-62 item 2",
                 "action": ("none",), "custom": token_show_flow, "expect": None, "label": None,
                 "setup": None, "state": nothing_state,
                 "effect": lambda b, a, k: token_case.get("shown") == sha(discovery_token())
                 and token_absent(token_case.get("tree")) and '"redacted"' in (token_case.get("tree") or "")
                 and token_case.get("sameAsMasked") is True and token_case.get("overpainted") is True
                 and token_absent(token_case.get("afterCapture"))
                 and token_absent(token_case.get("export")) and token_absent(token_case.get("log")),
                 "disabled": None, "osOnly": True, "after": close_dialogs,
                 "mcpReason": "the Preferences dialog opens from the native menu, which only real input reaches"})

    async def typed_on():
        await agent_defaults()
        await user_cmd("agent.typedTools.set", {"enabled": True, "namespaces": []})
    rows.append({"name": "Preferences › Agent access › namespace", "spec": f"{spec_line('agent.typedTools.set')}; 11 §5",
                 "action": ("none",), "custom": agent_flow(clicked("agentAccess.namespace.doc"), "the doc namespace"),
                 "expect": ("agent.typedTools.set", {"enabled": True, "namespaces": ["doc"]}), "label": None,
                 "setup": typed_on, "state": agent_prefs,
                 "effect": lambda b, a, k: (a.get("agent.typedTools") or {}).get("namespaces") == ["doc"],
                 "disabled": None, "after": agent_defaults,
                 "mcpReason": "the controls are staged in the Preferences dialog and sent by its OK"})

    # ----- C4.4a: the Activity panel (11 §11, §6.4; design note 2 §3; SI-174). Its session controls are `app` scope (an
    # agent cannot grant, pause or disconnect: 11 §15.1), so the MCP form names them; the OS form acts on a second,
    # test-only session so this table's own session goes on. -----
    second = {}

    async def second_session():
        if second.get("id"):
            return second["id"]
        d = json.loads((t.work / "discovery.json").read_text(encoding="utf-8"))
        before = {x.get("sessionId") for x in (await cmd("agent.server.status", {})).get("sessions") or []}
        stack = contextlib.AsyncExitStack()
        client = await stack.enter_async_context(
            e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(30.0)))
        streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
        s2 = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1]))
        await s2.initialize()
        await asyncio.sleep(0.5)
        after = {x.get("sessionId") for x in (await cmd("agent.server.status", {})).get("sessions") or []}
        fresh = sorted(after - before)
        if not fresh:
            raise RuntimeError("the second session did not register")
        second.update({"id": fresh[0], "stack": stack})
        return fresh[0]

    async def activity_open():
        await cmd("window.panel.set", {"panelId": "activity", "visible": True, "focus": True})
        await asyncio.sleep(0.8)

    async def with_second():
        await second_session()
        await activity_open()

    async def session_state():
        sid = second.get("id")
        return next((x for x in (await cmd("agent.server.status", {})).get("sessions") or [] if x.get("sessionId") == sid), {})

    APP_SCOPE = "scope `app`: an agent cannot grant, pause or disconnect agent sessions (11 §15.1)"
    rows.append({"name": "Activity › session policy", "spec": f"{spec_line('agent.session.grant')}; 11 §11",
                 "action": lambda: ("select", f"activity.session.{second['id']}.policy", "observe"),
                 "expect": lambda b: ("agent.session.grant", {"sessionId": second["id"], "policy": "observe"}), "label": None,
                 "setup": with_second, "state": session_state, "effect": lambda b, a, k: a.get("policy") == "observe",
                 "disabled": None, "osOnly": True, "mcpReason": APP_SCOPE})

    async def scopes_flow():
        sid = second["id"]
        t.click(f"activity.session.{sid}.scopes")
        await asyncio.sleep(0.4)
        t.click(f"activity.session.{sid}.scope.ui")
        await asyncio.sleep(0.2)
        t.clear()
        t.click(f"activity.session.{sid}.scopes.ok")
        await asyncio.sleep(0.8)
        return "real clicks: Scopes…, the ui scope, OK"

    def scopes_after(b):
        order = ["read", "edit", "ui", "input", "files.read", "files.write", "prefs", "library.global", "network", "print"]
        have = set(b.get("scopes") or [])
        have ^= {"ui"}
        return [x for x in order if x in have]
    rows.append({"name": "Activity › session scopes", "spec": f"{spec_line('agent.session.grant')}; 01 §12 (per-session grant)",
                 "action": ("none",), "custom": scopes_flow,
                 "expect": lambda b: ("agent.session.grant", {"sessionId": second["id"], "scopes": scopes_after(b)}), "label": None,
                 "setup": with_second, "state": session_state,
                 "effect": lambda b, a, k: ("ui" in (a.get("scopes") or [])) != ("ui" in (b.get("scopes") or [])),
                 "disabled": None, "osOnly": True, "mcpReason": APP_SCOPE})
    for verb, session_cmd in (("pause", "agent.session.pause"), ("resume", "agent.session.resume")):
        rows.append({"name": f"Activity › session {verb}", "spec": f"{spec_line(session_cmd)}; 11 §6.4",
                     "action": (lambda v: lambda: ("dom", f"activity.session.{second['id']}.{v}"))(verb),
                     "expect": (lambda c: lambda b: (c, {"sessionId": second["id"]}))(session_cmd), "label": None,
                     "setup": with_second, "state": session_state,
                     "effect": (lambda v: lambda b, a, k: a.get("paused") is (v == "pause"))(verb),
                     "disabled": None, "osOnly": True, "mcpReason": APP_SCOPE})

    async def agent_step():
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
        await cmd("draw.rectangle.add", {"from": {"x": -20, "y": -20}, "to": {"x": 20, "y": 20}})
        log = await cmd("agent.activity.list", {"limit": 50})
        mine = [e for e in (log if isinstance(log, list) else []) if e.get("commandId") == "draw.rectangle.add" and e.get("undoStepId")]
        history = await cmd("edit.history.get", {"limit": 1000})
        second["seq"] = mine[-1]["seq"]
        second["index"] = next(h.get("index") for h in history.get("entries") or [] if h.get("stepId") == mine[-1]["undoStepId"])
        await activity_open()

    async def undo_back_flow():
        # The panel shows the entry once its log is read (a wait for a state, ruling D-45; the bound guards a hang).
        start = time.monotonic()
        while time.monotonic() - start < 10.0:
            r = t.rect(f"activity.entry.{second['seq']}")
            if r and not r.get("hidden"):
                break
            await asyncio.sleep(0.2)
        t.click(f"activity.entry.{second['seq']}")
        await asyncio.sleep(0.4)
        t.clear()
        t.click("activity.undoBack")
        await asyncio.sleep(0.8)
        return "real clicks: the agent's entry, then Undo back to before this entry (no step of yours after it: no question)"

    async def history_position():
        return (await cmd("edit.history.get", {"limit": 1})).get("position")
    rows.append({"name": "Activity › Undo back to before an entry", "spec": f"{spec_line('edit.history.move')}; 11 §11",
                 "action": ("none",), "custom": undo_back_flow,
                 "expect": lambda b: ("edit.history.move", {"position": second["index"] - 1}), "label": None,
                 "setup": agent_step, "state": history_position, "effect": lambda b, a, k: a == second["index"] - 1,
                 "disabled": None, "mcpReason": "the entry is selected in the panel first (window state a click sets)"})

    activity_log = t.work / "D39-activity.jsonl"

    async def export_flow():
        t.click("activity.export")
        await asyncio.sleep(1.8)
        type_path(activity_log)
        key(0x0D)
        await asyncio.sleep(1.5)
        return "a real click on Export…, the path typed in the platform's save dialog, Enter"

    async def activity_log_state():
        return activity_log.exists() and activity_log.stat().st_size > 0
    rows.append({"name": "Activity › Export", "spec": f"{spec_line('agent.activity.export')}; 11 §11",
                 "action": ("none",), "custom": export_flow,
                 "expect": ("agent.activity.export", {"path": str(activity_log), "format": "jsonl", "onExists": "overwrite"}),
                 "label": None, "setup": activity_open, "state": activity_log_state, "effect": lambda b, a, k: a is True,
                 "disabled": None, "mcpReason": "the path is chosen in the platform's save dialog"})

    async def panel_state():
        return next((x for x in await cmd("window.panel.list", {}) or [] if x.get("panelId") == "activity"), {})

    async def activity_hidden():
        await cmd("window.panel.set", {"panelId": "activity", "visible": False})
        await asyncio.sleep(0.5)

    async def indicator_flow():
        # Opened only when closed (a click on the indicator toggles it), then the item waited for (D-45).
        if not t.cdp.js("!!document.querySelector('[data-tt-id=\"agent.popover\"]')"):
            t.click("agent.toggle")
        for _ in range(100):
            if t.cdp.js("!!document.querySelector('[data-tt-id=\"agent.openActivity\"]')"):
                break
            await asyncio.sleep(0.1)
        t.clear()
        t.click("agent.openActivity")
        await asyncio.sleep(0.8)
        return "real clicks: the agent indicator, then Activity…"
    rows.append({"name": "agent indicator › Activity…", "spec": f"{spec_line('window.panel.set')}; 11 §6.4",
                 "action": ("none",), "custom": indicator_flow,
                 "expect": ("window.panel.set", {"panelId": "activity", "visible": True, "focus": True}), "label": None,
                 "setup": activity_hidden, "state": panel_state, "effect": lambda b, a, k: a.get("visible") is True,
                 "disabled": None, "mcpReason": "the popover opens with a click on the indicator (window state)"})
    rows.append({"name": "Window › Activity", "spec": f"{spec_line('window.panel.set')}; 11 §6.4 (SI-174)",
                 "action": ("menu", ["Window", "Panels", "Activity"]),
                 "expect": ("window.panel.set", {"panelId": "activity", "visible": True}), "label": None,
                 "setup": activity_hidden, "state": panel_state, "effect": lambda b, a, k: a.get("visible") is True,
                 "disabled": None})

    async def close_second():
        stack = second.pop("stack", None)
        if stack:
            with contextlib.suppress(Exception):
                await stack.aclose()

    async def disconnect_flow():
        t.clear()
        t.click(f"activity.session.{second['id']}.disconnect")
        await asyncio.sleep(1.0)
        return "a real click on Disconnect"

    async def second_gone():
        return any(x.get("sessionId") == second.get("id") for x in (await cmd("agent.server.status", {})).get("sessions") or [])
    rows.append({"name": "Activity › session disconnect", "spec": f"{spec_line('agent.session.disconnect')}; 11 §6.4",
                 "action": ("none",), "custom": disconnect_flow,
                 "expect": lambda b: ("agent.session.disconnect", {"sessionId": second["id"]}), "label": None,
                 "setup": with_second, "state": second_gone, "effect": lambda b, a, k: b is True and a is False,
                 "disabled": None, "osOnly": True, "mcpReason": APP_SCOPE, "after": close_second})

    # D-59 item 2: the indicator's popover acts on a session as the Activity panel does (a fresh second session: the
    # one above was disconnected). The popover opens with a real click on the indicator when it is not open.
    async def fresh_second():
        await close_second()
        second.pop("id", None)
        await second_session()
        await asyncio.sleep(0.5)

    async def live_second():
        if not second.get("stack"):
            await fresh_second()

    def popover_flow(verb):
        async def flow():
            # The popover open (the toggle's aria-expanded, clicked again while it reads closed) and the session's
            # button listed (waits for states, D-45); what was tried is recorded on failure.
            ident = json.dumps(f"agent.{second['id']}.{verb}")
            tried = []
            for _ in range(3):
                state = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"agent.toggle\"]');"
                                 " return {expanded: b && b.getAttribute('aria-expanded'),"
                                 " popover: !!document.querySelector('[data-tt-id=\"agent.popover\"]')}; })()")
                if state and state.get("expanded") == "true" and state.get("popover"):
                    break
                tried.append({"before": state, "click": t.click("agent.toggle"),
                              "rect": t.rect("agent.toggle")})
                await asyncio.sleep(0.5)
            for _ in range(100):
                if t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % ident):
                    break
                await asyncio.sleep(0.1)
            else:
                listed = t.cdp.js("[...document.querySelectorAll('[data-tt-id^=\"agent.\"]')].map(e => e.dataset.ttId)")
                raise RuntimeError(f"the popover does not list {second['id']}: {listed}; tried {tried}")
            t.clear()
            t.click(f"agent.{second['id']}.{verb}")
            await asyncio.sleep(1.0)
            return f"real clicks: the agent indicator (when closed), then {verb.title()}"
        return flow

    for verb, session_cmd, setup_, eff_ in (
            ("pause", "agent.session.pause", fresh_second, lambda b, a, k: b.get("paused") is not True and a.get("paused") is True),
            ("resume", "agent.session.resume", live_second, lambda b, a, k: b.get("paused") is True and a.get("paused") is False)):
        rows.append({"name": f"agent indicator › {verb.title()}", "spec": f"{spec_line(session_cmd)}; 11 §6.4",
                     "action": ("none",), "custom": popover_flow(verb),
                     "expect": (lambda c: lambda b: (c, {"sessionId": second["id"]}))(session_cmd), "label": None,
                     "setup": setup_, "state": session_state, "effect": eff_,
                     "disabled": None, "osOnly": True, "mcpReason": APP_SCOPE})

    async def forget_second():
        await close_second()
        second.pop("id", None)
        # A click on the indicator opens and closes its popover; left open it lies over the Timeline and the views, and
        # the rows after this one meet it instead.
        for _ in range(5):
            await asyncio.sleep(0.5)  # the indicator's text, and its place, change with the session that went
            if not t.cdp.js("!!document.querySelector('[data-tt-id=\"agent.popover\"]')"):
                return
            t.click("agent.toggle")
        raise RuntimeError("the agent popover stays open")
    rows.append({"name": "agent indicator › Stop", "spec": f"{spec_line('agent.session.disconnect')}; 11 §6.4",
                 "action": ("none",), "custom": popover_flow("stop"),
                 "expect": lambda b: ("agent.session.disconnect", {"sessionId": second["id"]}), "label": None,
                 "setup": live_second, "state": second_gone, "effect": lambda b, a, k: b is True and a is False,
                 "disabled": None, "osOnly": True, "mcpReason": APP_SCOPE, "after": forget_second})

    # M5 C5.1b: the Timeline panel and the main toolbar's playback items, last (each row makes its own elements).
    rows.extend(await timeline_rows(t, bob))
    # M5 C5.2b: the Exposure Sheet, the static light table panel and the Element page.
    rows.extend(await xsheet_rows(t, bob))
    # M7 C7.1b: the Colour panel (the colour family, ruling G-4).
    rows.extend(await colour_rows(t, bob))
    # M7 C7.2b: the effects in the window (the effects family, ruling G-30).
    rows.extend(await effects_rows(t, bob))
    # M8 C8.1b: sound in the window (the sound family, ruling E-81's share rule).
    rows.extend(await sound_rows(t, bob))

    # The undo step each command makes, for the rows defined here that name it (`undoOf`; M6 C6.3b's bone tool and
    # Animation menu rows): its label as the kernel declares it (`describe_command`'s `undoLabel`).
    undo_labels: dict = {}
    for r in rows:
        command = r.pop("undoOf", None)
        if command is not None:
            if command not in undo_labels:
                d = await e2e.call(t.s, "describe_command", {"id": command})
                undo_labels[command] = (d.get("result") or d).get("undoLabel")
            r["label"] = undo_labels[command]

    def in_share(r: dict) -> bool:
        """M5 ruling E-81, M6 ruling F-8: a row's family decides its job (a new sheet row lands in the sheet's job
        unedited, a scene row in the scene's); every other row is the rest's."""
        return share == "all" or share_of(r) == share

    for r in rows:
        if not in_share(r):
            continue
        if r.get("skip"):
            await r["setup"]()
            continue
        if only and not any(o in r["name"] for o in only):
            continue
        if not isinstance(t, McpTable) and r.get("mcpOnly"):
            t.rows.append({"name": r["name"], "spec": r["spec"], "ok": True, "notRun": r["osReason"]})
            t.run.check(True, f"D-39 {r['name']}: runs in the MCP form only ({r['osReason']})", None)
            continue
        if isinstance(t, McpTable) and (r.get("custom") or r.get("post_click") or r.get("osOnly")):
            reason = r.get("mcpReason") or (
                "its action is the operating system's own file dialog (a typed path), which only real input reaches"
                if "shortcut editor" in r["name"] else
                "the dialog that lists the backups opens only from the native menu, which only real input reaches")
            t.rows.append({"name": r["name"], "spec": r["spec"], "ok": True, "notRun": reason})
            t.run.check(True, f"D-39 {r['name']}: runs in the OS form only ({reason})", None)
            continue
        if r.get("custom"):
            await custom_row(t, r)
        else:
            if r.get("post_click"):
                act = r["action"]
                post = r["post_click"]

                async def chained(act=act, post=post):
                    # A row whose setup makes its target names it by then.
                    how = await Table.do(t, act() if callable(act) else act)
                    await post()
                    return how
                r = {**r, "custom": chained}
                await custom_row(t, r, own_action=True)
            else:
                await t.row(r)
        # D-60 item 3: a row that creates or selects something (a camera made current, an element created) leaves the
        # stated fixture behind it: the current element is Bob at frame 1 again, so a later row or a probe starts from
        # it. Tolerated when it has nothing to do (a row that replaced the project).
        await e2e.run_cmd(t.s, "app.context.set", {"elementId": bob, "frame": 1})

    # M5 ruling E-81: the rows outside the table's list (the menus' bounds, the layout, the browser chrome, the jobs, the
    # recent hint, the load report) are the rest's; the sheet's job (and the scene's, M6 ruling F-8) closes the project
    # and judges its own rows' disabled states as the rest's does.
    rest_share = share not in FAMILIES
    if rest_share and (not only or any("context menus" in o for o in only)):
        await menu_bounds_row(t, bob)
    if rest_share and (not only or any("Timeline" in o for o in only)):
        await e2e.run_cmd(t.s, "window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})
        await timeline_layout_row(t)
    if rest_share and (not only or any("Function editor" in o for o in only)):
        # M6 C6.2b: the function editor on a peg's rotation keys, the key at 9 selected (its values row shown).
        rc = e2e.run_cmd
        made = await rc(t.s, "element.create", {"type": "peg"})
        pg = ((made.get("result") or {}).get("elementIds") or [None])[0]
        if pg:
            for f, v in ((1, 0), (9, 30)):
                await rc(t.s, "anim.function.key.add", {"nodeId": pg, "channel": "rotation", "frame": f, "value": v})
            await rc(t.s, "anim.functionEditor.open", {"nodeId": pg, "channel": "rotation"})
            await rc(t.s, "app.context.set", {"elementId": pg, "frame": 9})
            await rc(t.s, "anim.functionEditor.syncFrame.set", {"enabled": True})
            await rc(t.s, "anim.functionEditor.syncFrame.set", {"enabled": False})
            await rc(t.s, "window.panel.set", {"panelId": "functionEditor", "visible": True, "focus": True})
        await function_editor_layout_row(t)
    if rest_share and (not only or any("browser" in o for o in only)):
        await browser_chrome_row(t)
    if rest_share:
        await jobs_row(t)
        await recent_hint_row(t)
        await menu_description_row(t)
    # Saved first: the agent's session may not discard (its policy), and the close must not ask.
    await e2e.run_cmd(t.s, "project.saveAs", {"path": str(t.work / "D39-final.animpkg"), "onExists": "overwrite"})
    await asyncio.sleep(1.0)
    if rest_share and (not only or any("load report" in o for o in only)):
        await load_report_row(t, t.work / "D39-final.animpkg")
    await cmd("project.close", {"onUnsaved": "fail"})
    await t.disabled_checks()
    # D-59 item 2: every row the control coverage names ran, or was named with its reason in the MCP form (a commanded
    # control cannot be listed and not exercised).
    own = Table.row is _OWN_TABLE_ROW and custom_row is _OWN_CUSTOM_ROW
    if not only and not own:
        # A probe replaced the row runners (the reviewer's c43b-r2-live.py a3 runs its own subset of the rows).
        print("note D-39 coverage: not checked, the row runners were replaced (a probe's subset of the rows)", flush=True)
    if not only and own:
        await share_check(t, rows, share, only)
    # A test-only session a failed row left open is closed here, in the task that opened it (left open, it ends the
    # table's own session with an error at its exit).
    await close_second()


# ----- M5 C5.1b: the Timeline panel (04 §9-§13, lines 600-710; reviews/M5-design-timeline-view.md) -----------------

# M5 ruling E-48: the context menus' items run in both forms; the MCP form opens each menu through the keyboard path
# (the `key` tool's Shift+F10 on the surface, the current cell where the OS form clicks), see `McpTable.do`.
TL_SLIDER = ("a slider's value is chosen by the person's drag or key; the MCP form has no input to move it (its declared "
             "reference is the current value)")
TL_LAYOUT = json.loads((ROOT / "desktop/src/timeline/timeline-layout.json").read_text(encoding="utf-8"))
XS_LAYOUT = json.loads((ROOT / "desktop/src/xsheet/xsheet-layout.json").read_text(encoding="utf-8"))


async def xsheet_rows(t: Table, bob: str) -> list:
    """Every commanded control of the Exposure Sheet (M5 C5.2b): the toolbar, the cell context of a drawing column, the
    column-header context, the grid's empty area, the static light table panel with its contexts, the in-cell editor
    and the Properties panel's Element page. The menus are opened as the Timeline's are (the OS form: a real secondary
    click on the cell, the header or the panel; the MCP form: the `key` tool's Shift+F10 on the surface with the current
    cell set to the clicked one, E-48). The dialog items are the D-44 rows' (scripts/c43-d44-flows.py `xsheet_rows`).
    Each row starts from Bob alone with the row's own elements (XsA, XsB, XsP), and the last row leaves Bob alone."""
    rows: list = []
    cmd = t.cmd
    ctx: dict = {}

    async def run(n, p):  # a step tolerated when it has nothing to do
        return await e2e.run_cmd(t.s, n, p)

    async def elements():
        return (await cmd("element.list", {})).get("elements") or []

    async def create(type_, name, **extra):
        res = await cmd("element.create", {"type": type_, "name": name, **extra})
        return (res.get("elementIds") or [None])[0]

    async def bob_alone():
        for _ in range(6):
            top = [e["id"] for e in await elements() if e["id"] != bob and not e.get("parentId")
                   and e.get("type") != "camera"]
            if not top:
                break
            for i in top:
                await run("element.delete", {"elementIds": [i]})
        await run("xsheet.lightTable.remove", {"all": True})
        await run("xsheet.columnWidth.set", {"reset": True})
        await run("xsheet.display.set", {"thumbnails": False, "exposureText": False, "elementNames": False,
                                         "notes": True})
        await run("xsheet.panel.set", {"elementList": False, "lightTable": False, "toolbar": True})
        await run("element.visibility.set", {"scope": "xsheet", "visible": True, "apply": "all"})
        await run("edit.selection.set", {"context": "xsheet", "ids": []})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})

    async def shown(ident, timeout=20.0):
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if isinstance(t, McpTable):
                if McpTable.node(await t.tree(), ident) is not None:
                    return True
            elif t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % json.dumps(ident)):
                return True
            await asyncio.sleep(0.2)
        raise RuntimeError(f"the Exposure Sheet does not show {ident}")

    async def fixture(kind):
        """`a`: XsA, a drawing exposing 1 on frames 1-6 and 2 on 7-12 (drawing 1 holds a rectangle); `three`: XsA
        between Bob and XsB; `peg`: XsA and a peg XsP (no column: the current element outside the sheet); `light`: XsA
        with two light-table items."""
        await bob_alone()
        ctx.clear()
        ctx["a"] = await create("drawing", "XsA")
        for name, a, b in (("1", 1, 6), ("2", 7, 12)):
            await cmd("element.drawing.create", {"elementId": ctx["a"], "name": name, "exposeFrom": a, "exposeTo": b})
        await cmd("app.context.set", {"elementId": ctx["a"], "frame": 2})
        await cmd("draw.rectangle.add", {"from": {"x": -20, "y": -20}, "to": {"x": 20, "y": 20}})
        if kind == "three":
            ctx["b"] = await create("drawing", "XsB")
        if kind == "peg":
            ctx["p"] = await create("peg", "XsP")
        if kind == "light":
            await cmd("xsheet.panel.set", {"lightTable": True})
            got = await cmd("xsheet.lightTable.add", {"items": [{"elementId": ctx["a"], "frame": 2},
                                                               {"elementId": ctx["a"], "frame": 8}]})
            ctx["lt1"], ctx["lt2"] = (got.get("itemIds") or [None, None])[:2]
        await cmd("window.panel.set", {"panelId": "xsheet", "visible": True, "focus": True})
        # The sheet's dock area given a known height (the same-place move that records an area's size), so the rows'
        # cells are on screen in both forms (round 3: on a short sheet the Paste row's cell lay below the grid).
        panels = await cmd("window.panel.list", {})
        area = next((p.get("area") for p in (panels if isinstance(panels, list) else []) if p.get("panelId") == "xsheet"), None)
        if area in ("bottom", "top", "left", "right"):
            await run("window.panel.move", {"panelId": "xsheet", "area": area, "relativeTo": "xsheet", "position": "tab",
                                            "size": 420})

    def setup(kind, *steps, wait=None):
        async def go():
            await fixture(kind)
            for st in steps:
                await st()
            await shown(wait(ctx) if wait else f"xsheet.header.{ctx['a']}")
            await asyncio.sleep(0.5)
        return go

    async def state():
        sheet = (await run("xsheet.exposures.get", {"elementIds": [ctx["a"]], "include": ["notes"]})).get(
            "result") or {}
        col = next(iter(sheet.get("columns") or []), {})
        els = []
        for e in await elements():
            g = await cmd("element.get", {"elementId": e["id"]})
            els.append({k: g.get(k) for k in ("id", "name", "elementType", "timelineIndex", "xsheetIndex",
                                               "visibleInXsheet", "markerColour", "columnWidth")})
        bank = (await run("element.drawing.list", {"elementId": ctx["a"]})).get("result") or {}
        clip = (await run("edit.clipboard.get", {})).get("result") or {}
        lt = (await run("xsheet.lightTable.list", {})).get("result") or {}
        return {"runs": [(r.get("drawing"), r.get("from"), r.get("to")) for r in col.get("exposures") or []],
                "els": els,
                "bank": sorted((d.get("name"), d.get("locked"), d.get("empty")) for d in bank.get("drawings") or []),
                "clip": json.dumps(clip, sort_keys=True)[:3000],
                "lt": [(i.get("itemId"), i.get("visible"), i.get("placement")) for i in lt.get("items") or []],
                "display": await cmd("xsheet.display.set", {}), "panels": await cmd("xsheet.panel.set", {}),
                # The elements selected (`element.select` fills the rows' selection, the `timeline` context).
                "sel": sorted(i for i in (await cmd("edit.selection.get", {"context": "timeline"})).get("ids") or []
                              if str(i).startswith("el_"))}

    def el(s, key):
        return next((e for e in s["els"] if e["id"] == ctx.get(key)), None)

    def new_of(b, a, type_=None):
        old = {e["id"] for e in b["els"]}
        return [e for e in a["els"] if e["id"] not in old and (type_ is None or e["elementType"] == type_)]

    def last(s):
        return max((r[2] for r in s["runs"]), default=0)

    runs_changed = lambda b, a, k: a["runs"] != b["runs"]  # noqa: E731

    def menu_row(menu, item, label, command, params, kind, effect, *steps, where=None, view=None, point=None,
                 spec="04 §12.8"):
        """A context menu's item: `menu` is cell, header, grid, lightTableItem or lightTablePanel."""
        menu_id = {"cell": "xsheet.cellMenu", "header": "xsheet.headerMenu", "grid": "xsheet.gridMenu",
                   "lightTableItem": "xsheet.lightTableItemMenu", "lightTablePanel": "xsheet.lightTablePanelMenu"}[menu]
        surface = view or (lambda: {"cell": "xsheet.grid", "grid": "xsheet.grid",
                                    "header": f"xsheet.header.{ctx['a']}",
                                    "lightTableItem": f"xsheet.lightTable.{ctx.get('lt1')}",
                                    "lightTablePanel": "xsheet.lightTable"}[menu])
        target = where or (lambda: {"elementId": ctx["a"], "frame": 2} if menu == "cell" else None)
        item_prefix = {"cell": "xsheet.cell", "header": "xsheet.header", "grid": "xsheet.grid",
                       "lightTableItem": "xsheet.lightTable", "lightTablePanel": "xsheet.lightTable"}[menu]
        rows.append({"name": f"Exposure Sheet {menu} menu › {label}", "spec": f"{spec_line(command)}; {spec}",
                     # The item's DOM id is the menu's id and the item's own (`xsheet.cell.addExposure`).
                     "action": lambda: ("context", surface(), f"{menu_id}.{item_prefix}.{item}", target()),
                     "expect": lambda b: (command, params() if callable(params) else params),
                     "undoOf": command, "setup": setup(kind, *steps), "state": state, "effect": effect,
                     "disabled": None, **({"match": point} if point else {})})

    ids = lambda key: (lambda: {"elementIds": [ctx[key]]})  # noqa: E731
    at2 = lambda: {"elementIds": [ctx["a"]], "from": 2, "to": 2}  # noqa: E731

    # ----- the toolbar (04 §12.2) ------------------------------------------------------------------------------------
    for type_, label in (("drawing", "Drawing"), ("image", "Image"), ("sound", "Sound"), ("media", "Media"),
                         ("annotation", "Annotation")):
        rows.append({"name": f"Exposure Sheet toolbar › Add {label} Element",
                     "spec": f"{spec_line('element.create')}; 04 §12.2",
                     "action": ("dom", f"xsheet.add.{type_}"), "expect": ("element.create", {"type": type_}),
                     # The registry's undo label of an element's creation (04 §3.1).
                     "label": "New Elements", "setup": setup("a"), "state": state,
                     "effect": (lambda ty: lambda b, a, k: len(new_of(b, a, ty)) == 1)(type_),
                     "disabled": ("dom", f"xsheet.add.{type_}")})
    for item, command, field, group in (("thumbnails", "xsheet.display.set", "thumbnails", "display"),
                                        ("lightTablePanel", "xsheet.panel.set", "lightTable", "panels"),
                                        ("elementList", "xsheet.panel.set", "elementList", "panels")):
        rows.append({"name": f"Exposure Sheet toolbar › {item}", "spec": f"{spec_line(command)}; 04 §12.2, §12.4",
                     "action": ("dom", f"xsheet.{item}"),
                     "expect": (lambda c, f, g: lambda b: (c, {f: not b[g][f]}))(command, field, group),
                     "label": None, "setup": setup("a"), "state": state, "toggle": True,
                     "effect": (lambda f, g: lambda b, a, k: a[g][f] == (not b[g][f]))(field, group),
                     "disabled": ("dom", f"xsheet.{item}")})

    # ----- the cell context of a drawing column (04 §12.8 line 892; 13.1 to 13.18) ---------------------------------
    menu_row("cell", "addExposure", "Add Exposure", "cell.exposure.add", at2, "a",
             lambda b, a, k: last(a) == last(b) + 1)
    menu_row("cell", "removeExposure", "Remove Exposure", "cell.exposure.remove", at2, "a",
             lambda b, a, k: last(a) == last(b) - 1)
    for n in (1, 2, 3):
        menu_row("cell", f"exposure{n}", f"Set Exposure to {n}", "cell.exposure.set",
                 (lambda m: lambda: {**at2(), "length": m})(n), "a", (lambda m: lambda b, a, k: last(a) == 6 + m)(n))

    async def blank_at_two():
        await cmd("cell.blank.add", {"elementIds": [ctx["a"]], "frame": 2, "count": 1})
    at_frame = lambda: {"elementIds": [ctx["a"]], "frame": 2}  # noqa: E731
    menu_row("cell", "insertBlank", "Insert Blank Cell", "cell.blank.add", at_frame, "a",
             lambda b, a, k: last(a) == last(b) + 1)
    menu_row("cell", "deleteBlank", "Delete Blank Cell", "cell.blank.remove", at_frame, "a",
             lambda b, a, k: last(a) == last(b) - 1, blank_at_two)
    menu_row("cell", "duplicateDrawing", "Duplicate Drawing", "cell.drawing.duplicate",
             lambda: {"elementId": ctx["a"], "from": 2, "to": 2}, "a", lambda b, a, k: len(a["bank"]) == len(b["bank"]) + 1)

    async def drawing_id(name):
        bank = await cmd("element.drawing.list", {"elementId": ctx["a"]})
        return next((d.get("id") for d in bank.get("drawings") or [] if d.get("name") == name), None)

    async def remember_one():
        ctx["d1"] = await drawing_id("1")
    menu_row("cell", "clearDrawing", "Clear Drawing", "element.drawingContent.delete",
             lambda: {"drawingIds": [ctx["d1"]]}, "a",
             lambda b, a, k: ("1", False, True) in a["bank"] and ("1", False, False) in b["bank"], remember_one)
    menu_row("cell", "lock", "Lock Drawing", "element.drawingLock.set",
             lambda: {"drawingIds": [ctx["d1"]], "locked": True}, "a",
             lambda b, a, k: any(n == "1" and lk for n, lk, _ in a["bank"]), remember_one)
    menu_row("cell", "lightTable", "Send to Static Light Table", "xsheet.lightTable.add",
             lambda: {"items": [{"elementId": ctx["a"], "frame": 2}]}, "a", lambda b, a, k: len(a["lt"]) == len(b["lt"]) + 1)

    async def cells_selected():
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 2, "to": 3})
        await cmd("xsheet.currentCell.set", {"elementId": ctx["a"], "frame": 2})

    async def cells_copied():
        await cells_selected()
        await cmd("edit.copy", {"context": "xsheet"})
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 15, "to": 15})
        await cmd("xsheet.currentCell.set", {"elementId": ctx["a"], "frame": 15})
    xs = {"context": "xsheet"}
    menu_row("cell", "cut", "Cut", "edit.cut", xs, "a", lambda b, a, k: runs_changed(b, a, k) and a["clip"] != b["clip"],
             cells_selected)
    async def element_on_clipboard_then_cells():
        # Another kind on the clipboard first (an element), so the copy's cells change it.
        await cmd("element.select", {"elementIds": [ctx["a"]]})
        await cmd("edit.copy", {"context": "timeline"})
        await cells_selected()
    menu_row("cell", "copy", "Copy", "edit.copy", xs, "a", lambda b, a, k: a["clip"] != b["clip"],
             element_on_clipboard_then_cells)
    menu_row("cell", "paste", "Paste", "edit.paste", xs, "a", runs_changed, cells_copied,
             where=lambda: {"elementId": ctx["a"], "frame": 15})

    # Ruling E-80: Paste as New Drawings, the copied cells (frames 2-3) as new drawings at the clicked cell (13.16).
    async def cells_on_clipboard():
        await cells_selected()
        await cmd("edit.copy", {"context": "xsheet"})
    menu_row("cell", "pasteNewDrawings", "Paste as New Drawings", "cell.clipboard.apply",
             lambda: {"elementId": ctx["a"], "frame": 2, "mode": "newDrawings"}, "a",
             lambda b, a, k: len(a["bank"]) > len(b["bank"]), cells_on_clipboard, spec="04 §12.8; 04 §13.16; ruling E-80")
    menu_row("cell", "delete", "Delete", "edit.delete", xs, "a", runs_changed, cells_selected)

    # ----- the column-header context (04 §12.8 lines 882-885) --------------------------------------------------------
    for to, label in (("front", "Bring to Front"), ("forward", "Bring Forward"), ("backward", "Send Backward"),
                      ("back", "Send to Back")):
        menu_row("header", f"arrange.{to}", label, "element.order.move",
                 (lambda to_: lambda: {"elementIds": [ctx["a"]], "to": to_, "order": "timeline"})(to), "three",
                 lambda b, a, k: el(a, "a")["timelineIndex"] != el(b, "a")["timelineIndex"],
                 spec="04 §12.8; 04 §9.1")

    async def hide_b():
        await cmd("element.visibility.set", {"elementIds": [ctx["b"]], "scope": "xsheet", "visible": False})
    menu_row("header", "hide", "Hide", "element.visibility.set",
             lambda: {"elementIds": [ctx["a"]], "scope": "xsheet", "visible": False}, "a",
             lambda b, a, k: el(a, "a")["visibleInXsheet"] is False, spec="04 §12.8; 04 §10.2")
    menu_row("header", "showAll", "Show All", "element.visibility.set",
             {"scope": "xsheet", "visible": True, "apply": "all"}, "three",
             lambda b, a, k: el(a, "b")["visibleInXsheet"] is True and el(b, "b")["visibleInXsheet"] is False, hide_b,
             spec="04 §12.8; 04 §10.2")
    menu_row("header", "hideOthers", "Hide All Others", "element.visibility.set",
             lambda: {"elementIds": [ctx["a"]], "scope": "xsheet", "visible": False, "apply": "others"}, "three",
             lambda b, a, k: el(a, "b")["visibleInXsheet"] is False, spec="04 §12.8; 04 §10.2")

    async def red_marker():
        await cmd("element.colour.set", {"elementIds": [ctx["a"]], "marker": "#FF0000"})
    menu_row("header", "defaultColour", "Default Colour", "element.colour.set",
             lambda: {"elementIds": [ctx["a"]], "marker": ""}, "a",
             lambda b, a, k: el(b, "a")["markerColour"] and not el(a, "a")["markerColour"], red_marker)

    async def a_selected():
        await cmd("element.select", {"elementIds": [ctx["a"]]})
    # The whole element (04 §12.8): the rows' selection a header click makes, in the `timeline` edit context.
    tl = {"context": "timeline"}
    menu_row("header", "cut", "Cut", "edit.cut", tl, "a",
             lambda b, a, k: el(a, "a") is None and a["clip"] != b["clip"], a_selected)
    async def cells_on_clipboard_then_a():
        # Another kind on the clipboard first (cells), so the copy's element changes it.
        await cells_selected()
        await cmd("edit.copy", {"context": "xsheet"})
        await a_selected()
    menu_row("header", "copy", "Copy", "edit.copy", tl, "a",
             lambda b, a, k: el(a, "a") is not None and a["clip"] != b["clip"], cells_on_clipboard_then_a)
    menu_row("header", "clone", "Clone", "element.clone", lambda: {"elementId": ctx["a"]}, "a",
             lambda b, a, k: len(new_of(b, a, "drawing")) == 1)
    menu_row("header", "duplicate", "Duplicate", "element.duplicate", ids("a"), "a",
             lambda b, a, k: len(new_of(b, a, "drawing")) == 1)
    menu_row("header", "delete", "Delete", "element.delete", ids("a"), "a", lambda b, a, k: el(a, "a") is None)
    # 06 line 138 (ruling G-47 item 6): an effect from the sheet, at the kernel's own place.
    menu_row("header", "add.dropShadow", "Add Drop Shadow", "element.create", {"type": "dropShadow"}, "a",
             lambda b, a, k: len(new_of(b, a, "dropShadow")) == 1, spec="06 line 138")
    menu_row("header", "lightTable", "Send to Static Light Table", "xsheet.lightTable.add",
             lambda: {"items": [{"elementId": ctx["a"], "frame": 2}]}, "a",
             lambda b, a, k: len(a["lt"]) == len(b["lt"]) + 1, spec="04 §12.8; 04 §13.18")

    # ----- the grid's empty area (04 §12.8 line 887): the current element outside the sheet (a peg) -------------------
    # The OS form: a real secondary click right of the last column; the MCP form: the peg made current (no column), so
    # the keyboard-opened menu is the empty area's.
    peg_cell = lambda: {"x_of": "xsheet.grid", "x": 400, "y_of": "xsheet.grid", "current": ctx["p"]}  # noqa: E731
    for type_, label in (("drawing", "Drawing"), ("image", "Image"), ("sound", "Sound"), ("media", "Media"),
                         ("annotation", "Annotation")):
        menu_row("grid", f"add.{type_}", f"Add {label} Element", "element.create", {"type": type_}, "peg",
                 (lambda ty: lambda b, a, k: len(new_of(b, a, ty)) == 1)(type_), where=peg_cell)
    menu_row("grid", "add.dropShadow", "Add Drop Shadow", "element.create", {"type": "dropShadow"}, "peg",
             lambda b, a, k: len(new_of(b, a, "dropShadow")) == 1, where=peg_cell, spec="06 line 138")
    for field, label in (("thumbnails", "Thumbnails"), ("exposureText", "Exposure"), ("elementNames", "Element Name"),
                         ("notes", "Notes")):
        menu_row("grid", field, label, "xsheet.display.set",
                 (lambda f: lambda: {f: not ctx["display0"][f]})(field), "peg",
                 (lambda f: lambda b, a, k: a["display"][f] == (not b["display"][f]))(field),
                 where=peg_cell, spec="04 §12.4")

    async def remember_display():
        ctx["display0"] = await cmd("xsheet.display.set", {})
    for r in rows[-4:]:
        r["setup"] = setup("peg", remember_display)
        r["label"] = None
        r.pop("undoOf", None)

    async def wide_a():
        await cmd("xsheet.columnWidth.set", {"elementId": ctx["a"], "width": 160})
    menu_row("grid", "resetWidths", "Reset Column Width", "xsheet.columnWidth.set", {"reset": True}, "peg",
             lambda b, a, k: el(b, "a")["columnWidth"] == 160 and el(a, "a")["columnWidth"] != 160, wide_a,
             where=peg_cell, spec="04 §12.4")
    rows[-1]["label"] = None
    rows[-1].pop("undoOf", None)

    # ----- the static light table panel (04 §15.3, §15.4) --------------------------------------------------------------
    lt_wait = lambda c: f"xsheet.lightTable.{c['lt1']}"  # noqa: E731
    rows.append({"name": "Exposure Sheet light table › item visibility", "spec": f"{spec_line('xsheet.lightTable.set')}; 04 §15.3",
                 "action": lambda: ("dom", f"xsheet.lightTable.{ctx['lt1']}.visible"),
                 "expect": lambda b: ("xsheet.lightTable.set", {"itemIds": [ctx["lt1"]], "visible": not b["lt"][0][1]}),
                 "label": None, "setup": setup("light", wait=lt_wait), "state": state, "toggle": True,
                 "effect": lambda b, a, k: a["lt"][0][1] == (not b["lt"][0][1]), "disabled": None})
    rows.append({"name": "Exposure Sheet light table › item over/under", "spec": f"{spec_line('xsheet.lightTable.set')}; 04 §15.3",
                 "action": lambda: ("dom", f"xsheet.lightTable.{ctx['lt1']}.placement"),
                 "expect": lambda b: ("xsheet.lightTable.set", {"itemIds": [ctx["lt1"]],
                                                                "placement": "under" if b["lt"][0][2] == "over" else "over"}),
                 "label": None, "setup": setup("light", wait=lt_wait), "state": state, "toggle": True,
                 "effect": lambda b, a, k: a["lt"][0][2] != b["lt"][0][2], "disabled": None})
    panel_items = (("showAll", "Show All", "xsheet.lightTable.set", {"apply": "all", "visible": True},
                    lambda b, a, k: all(v for _, v, _ in a["lt"])),
                   ("hideAll", "Hide All", "xsheet.lightTable.set", {"apply": "all", "visible": False},
                    lambda b, a, k: not any(v for _, v, _ in a["lt"])),
                   ("overlayAll", "Overlay All", "xsheet.lightTable.set", {"apply": "all", "placement": "over"},
                    lambda b, a, k: all(pl == "over" for _, _, pl in a["lt"])),
                   ("underlayAll", "Underlay All", "xsheet.lightTable.set", {"apply": "all", "placement": "under"},
                    lambda b, a, k: all(pl == "under" for _, _, pl in a["lt"])),
                   ("deleteAll", "Delete All", "xsheet.lightTable.remove", {"all": True}, lambda b, a, k: a["lt"] == []))

    async def all_hidden_over():
        await cmd("xsheet.lightTable.set", {"apply": "all", "visible": False, "placement": "over"})

    async def nothing():
        return None
    for menu in ("lightTableItem", "lightTablePanel"):
        for item, label, command, prm, eff in panel_items:
            before = all_hidden_over if item in ("showAll", "underlayAll") else nothing
            menu_row(menu, item, label, command, prm, "light", eff, before, spec="04 §15.4")
            rows[-1]["action"] = (lambda m, it: lambda: (
                "context", f"xsheet.lightTable.{ctx['lt1']}" if m == "lightTableItem" else "xsheet.lightTable",
                f"xsheet.{m}Menu.xsheet.lightTable.{it}", None))(menu, item)
            rows[-1]["setup"] = setup("light", before, wait=lt_wait)
            rows[-1]["label"] = None
            rows[-1].pop("undoOf", None)
    for item, label, prm, eff in (
        ("item.showHide", "Hide", lambda: {"itemIds": [ctx["lt1"]], "visible": False},
         lambda b, a, k: a["lt"][0][1] is False),
        ("item.hideOthers", "Hide All Others", lambda: {"itemIds": [ctx["lt1"]], "apply": "others", "visible": False},
         lambda b, a, k: a["lt"][1][1] is False and a["lt"][0][1] is True),
        ("item.delete", "Delete", lambda: {"itemIds": [ctx["lt1"]]}, lambda b, a, k: len(a["lt"]) == 1),
    ):
        command = "xsheet.lightTable.remove" if item == "item.delete" else "xsheet.lightTable.set"
        menu_row("lightTableItem", item, label, command, prm, "light", eff, spec="04 §15.4")
        rows[-1]["action"] = (lambda it: lambda: ("context", f"xsheet.lightTable.{ctx['lt1']}",
                                                  f"xsheet.lightTableItemMenu.xsheet.lightTable.{it}", None))(item)
        rows[-1]["setup"] = setup("light", wait=lt_wait)
        rows[-1]["label"] = None
        rows[-1].pop("undoOf", None)

    # ----- the element list panel (04 §12.6) ---------------------------------------------------------------------------
    async def list_shown():
        await cmd("xsheet.panel.set", {"elementList": True})
    list_wait = lambda c: f"xsheet.elementList.{c['a']}"  # noqa: E731
    rows.append({"name": "Exposure Sheet element list › visibility", "spec": f"{spec_line('element.visibility.set')}; 04 §12.6",
                 "action": lambda: ("dom", f"xsheet.elementList.{ctx['a']}.visible"),
                 "expect": lambda b: ("element.visibility.set", {"elementIds": [ctx["a"]], "scope": "xsheet",
                                                                 "visible": not el(b, "a")["visibleInXsheet"]}),
                 "undoOf": "element.visibility.set", "setup": setup("a", list_shown, wait=list_wait), "state": state,
                 "toggle": True,
                 "effect": lambda b, a, k: el(a, "a")["visibleInXsheet"] == (not el(b, "a")["visibleInXsheet"]),
                 "disabled": None})
    rows.append({"name": "Exposure Sheet element list › select", "spec": f"{spec_line('element.select')}; 04 §12.6",
                 "action": lambda: ("dom", f"xsheet.elementList.{ctx['a']}"),
                 "expect": lambda b: ("element.select", {"elementIds": [ctx["a"]]}), "label": None,
                 "setup": setup("a", list_shown, wait=list_wait), "state": state,
                 "effect": lambda b, a, k: a["sel"] == [ctx["a"]], "disabled": None})

    # ----- typed input and the Properties page: the OS form (the person types; the page is chosen by a tab) ---------
    def screen_of(x, y):
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        dpr = t.cdp.js("window.devicePixelRatio || 1")
        return int(origin.x + x * dpr), int(origin.y + y * dpr)

    def cell_point(frame):
        at = t.cdp.js("(() => { const h = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                      " const g = document.querySelector('[data-tt-id=\"xsheet.grid\"]'); if (!h || !g) return null;"
                      " const a = h.getBoundingClientRect(), b = g.getBoundingClientRect();"
                      " return [a.x + Math.min(20, a.width / 2), b.y + %d]; })()"
                      % (json.dumps(f"xsheet.header.{ctx['a']}"),
                         (frame - 1) * XS_LAYOUT["rowHeight"] + XS_LAYOUT["rowHeight"] // 2))
        if not at:
            raise RuntimeError("the sheet's grid or XsA's header is absent")
        return at

    async def wait_focused(ident, what):
        end = time.monotonic() + 5.0
        while time.monotonic() < end:
            if t.cdp.js("document.activeElement?.dataset?.ttId === %s" % json.dumps(ident)):
                return
            await asyncio.sleep(0.1)
        seen = t.cdp.js("({active: document.activeElement?.dataset?.ttId || document.activeElement?.tagName || null,"
                        " editor: !!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')})" % json.dumps(ident))
        raise RuntimeError(f"{what} did not open the editor {ident} (the focus and the editor then: {seen})")

    async def wait_closed(ident):
        end = time.monotonic() + 5.0
        while time.monotonic() < end and t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                                                  % json.dumps(ident)):
            await asyncio.sleep(0.1)

    async def menu_item(item):
        end = time.monotonic() + 10.0
        while time.monotonic() < end and t.cdp.js(
                "document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.getAttribute('aria-disabled') ?? null"
                % json.dumps(item)) != "false":
            await asyncio.sleep(0.1)
        t.click(item)

    async def typed_in_cell():
        """A real click on XsA's cell at frame 2, the name 3 typed (the editor opens with it), Enter."""
        click_screen(*screen_of(*cell_point(2)))
        await asyncio.sleep(0.4)
        t.clear()
        type_text("3")
        await wait_focused("xsheet.cellEditor", "typing in the cell")
        key(0x0D)
        await wait_closed("xsheet.cellEditor")
        return "a real click on the cell, a name typed, Enter"

    async def change_label():
        """A real secondary click on the cell, a real click on Change Label, the name typed over the label, Enter."""
        right_click_screen(*screen_of(*cell_point(2)))
        await menu_item("xsheet.cellMenu.xsheet.cell.changeLabel")
        await wait_focused("xsheet.cellEditor", "Change Label")
        t.clear()
        key(0x41, 0x11)
        type_text("3")
        key(0x0D)
        await wait_closed("xsheet.cellEditor")
        return "a real secondary click, Change Label, a name typed, Enter"

    async def header_double_click():
        """A real double click on XsA's header, the name typed, Enter."""
        r = t.rect(f"xsheet.header.{ctx['a']}.label")
        if not r or r.get("hidden"):
            raise RuntimeError("XsA's header is not shown")
        x, y = screen_of(r["x"], r["y"])
        u32.SetCursorPos(x, y)
        time.sleep(0.15)
        for _ in range(2):
            e6._send_button(True)
            time.sleep(0.02)
            e6._send_button(False)
            time.sleep(0.05)
        ident = f"xsheet.header.{ctx['a']}.name"
        await wait_focused(ident, "a double click on the header")
        t.clear()
        key(0x41, 0x11)
        type_text("XsRenamed")
        key(0x0D)
        await wait_closed(ident)
        return "a real double click on the header, the name typed, Enter"

    async def header_menu_rename():
        """A real secondary click on XsA's header, a real click on Rename, the name typed, Enter."""
        r = t.rect(f"xsheet.header.{ctx['a']}.label")
        right_click_screen(*screen_of(r["x"], r["y"]))
        await menu_item("xsheet.headerMenu.xsheet.header.rename")
        ident = f"xsheet.header.{ctx['a']}.name"
        await wait_focused(ident, "the header context's Rename")
        t.clear()
        key(0x41, 0x11)
        type_text("XsRenamed")
        key(0x0D)
        await wait_closed(ident)
        return "a real secondary click on the header, Rename, the name typed, Enter"

    label_3 = lambda b: ("cell.label.set", {"elementIds": [ctx["a"]], "from": 2, "to": 2, "drawing": "3",  # noqa: E731
                                            "createMissing": True})
    shows_3 = lambda b, a, k: ("3", 2, 2) in a["runs"] and "3" not in [r[0] for r in b["runs"]]  # noqa: E731
    renamed = lambda b, a, k: (el(a, "a") or {}).get("name") == "XsRenamed"  # noqa: E731
    rename_x = lambda b: ("element.rename", {"elementId": ctx["a"], "name": "XsRenamed"})  # noqa: E731
    typing = "the text is typed by the person into the editor the action opens"
    for name, flow, expect, label, effect, spec in (
        (("cell", "in-cell editor (typing, Enter)"), typed_in_cell, label_3, "Change Label", shows_3,
         "04 §12.5, §13.13; ruling E-54"),
        (("cell menu", "Change Label (in-cell editor)"), change_label, label_3, "Change Label", shows_3,
         "04 §12.8, §13.13; ruling E-54"),
        (("header", "rename (double click, Enter)"), header_double_click, rename_x,
         "Rename Drawing Element", renamed, "04 §12.2; ruling E-50"),
        (("header menu", "Rename (in place)"), header_menu_rename, rename_x, "Rename Drawing Element",
         renamed, "04 §12.8; ruling E-50"),
    ):
        command = "element.rename" if expect is rename_x else "cell.label.set"
        where_, what = name
        rows.append({"name": f"Exposure Sheet {where_} › {what}", "spec": f"{spec_line(command)}; {spec}",
                     "action": ("none",), "custom": flow,
                     # The step's label as the kernel names it (a rename names the element's type: "Rename Drawing
                     # Element"), stated in the tuple above.
                     "expect": expect, "label": label, "setup": setup("a"), "state": state, "effect": effect,
                     "disabled": None, "osOnly": True, "mcpReason": typing})

    # The Cells window (E-58): the drawing name typed, and the slider (a real click at its right end: one press and
    # release, the last drawing of the bank).
    def cells_shown():
        async def go():
            await fixture("a")
            await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 2, "to": 2})
            await cmd("xsheet.currentCell.set", {"elementId": ctx["a"], "frame": 2})
            await cmd("window.panel.set", {"panelId": "cells", "visible": True, "focus": True})
            await shown("cells.slider")
            await asyncio.sleep(0.6)
        return go

    def into_view(ident):
        # As a person would, the control is scrolled into view in its panel first (the panel scrolls when its area is
        # shorter than its content: round 3).
        t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.scrollIntoView({block: 'center'})"
                 % json.dumps(ident))
        time.sleep(0.3)

    async def cells_name():
        into_view("cells.drawing")
        t.click("cells.drawing")
        key(0x41, 0x11)
        type_text("2")
        key(0x0D)
        await asyncio.sleep(0.5)
        return "a real click on the drawing name, 2 typed, Enter"

    async def cells_slider_end():
        into_view("cells.slider")
        r = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"cells.slider\"]'); if (!e) return null;"
                     " const b = e.getBoundingClientRect(); return [b.x + b.width - 3, b.y + b.height / 2]; })()")
        if not r:
            raise RuntimeError("the Cells slider is absent")
        click_screen(*screen_of(*r))
        # A wait for the state (D-45): the release reads the bank again before it sends (ruling E-82 item 4), so the
        # substitution comes a read later; bounded, it only guards a hang.
        for _ in range(50):
            sheet = (await run("xsheet.exposures.get", {"elementIds": [ctx["a"]], "from": 2, "to": 2})).get("result") or {}
            col = next(iter(sheet.get("columns") or []), {})
            if any(x.get("drawing") == "2" and x.get("from") <= 2 <= x.get("to") for x in col.get("exposures") or []):
                break
            await asyncio.sleep(0.1)
        return "a real click at the slider's right end"

    sub_2 = lambda b: ("cell.label.set", {"elementIds": [ctx["a"]], "from": 2, "to": 2, "drawing": "2"})  # noqa: E731
    shows_2 = lambda b, a, k: ("2", 2, 2) in a["runs"] or any(r[0] == "2" and r[1] <= 2 <= r[2] for r in a["runs"])  # noqa: E731
    for what, flow in (("drawing name (typed, Enter)", cells_name), ("slider (to the last drawing)", cells_slider_end)):
        rows.append({"name": f"Cells panel › {what}", "spec": f"{spec_line('cell.label.set')}; 04 §6.2; ruling E-58",
                     "action": ("none",), "custom": flow, "expect": sub_2, "undoOf": "cell.label.set",
                     "setup": cells_shown(), "state": state, "effect": shows_2, "disabled": None, "osOnly": True,
                     "mcpReason": "a typed name and a slider's drag are the person's input"})

    # The Properties panel's Element page (E-59): the page chosen by a real click on its tab, then the control.
    def element_page(key_):
        async def go():
            await fixture("peg")
            await cmd("window.panel.set", {"panelId": "properties", "visible": True})
            await cmd("app.context.set", {"elementId": ctx[key_], "frame": 5})
            await cmd("xsheet.currentCell.set", {"elementId": ctx[key_], "frame": 5})
            if key_ == "p":
                await cmd("anim.key.add", {"nodeIds": [ctx["p"]], "frame": 1})
            await asyncio.sleep(0.6)
            t.click("properties.page.element")
            await asyncio.sleep(0.8)
        return go

    async def props(key_):
        g = await cmd("element.get", {"elementId": ctx[key_]})
        return {k: g.get(k) for k in ("role", "deformable", "loops")}

    async def a_props():
        return await props("a")

    async def p_props():
        out = await props("p")
        path = (await run("anim.path.get", {"nodeId": ctx["p"]})).get("result") or {}
        out["path"] = json.dumps(path, sort_keys=True)[:2000]
        return out

    def choose(ident, value):
        async def flow():
            t.click(ident)
            await asyncio.sleep(0.3)
            t.cdp.js("(() => { const s = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                     " s.focus(); })()" % json.dumps(ident))
            # The list opened by the click: Down to the next role, Enter (real keys).
            key(0x28)
            key(0x0D)
            return f"a real click on the list, Down, Enter ({value})"
        return flow

    def clicked_only(ident):
        async def flow():
            t.click(ident)
            return f"a real click on {ident}"
        return flow

    def typed_value(ident, text):
        async def flow():
            t.click(ident)
            key(0x41, 0x11)
            type_text(text)
            key(0x0D)
            return f"a real click on {ident}, {text} typed, Enter"
        return flow

    tab = "the Element page is chosen by a tab, which only real input reaches"
    page_rows = (
        (("Element", "Type"), choose("properties.element.type", "foreground"), "a",
         lambda b: ("element.properties.set", {"elementId": ctx["a"], "role": "foreground"}), a_props,
         lambda b, a, k: a["role"] == "foreground", None),
        (("Element", "Deformable"), clicked_only("properties.element.deformable"), "a",
         lambda b: ("element.properties.set", {"elementId": ctx["a"], "deformable": True}), a_props,
         lambda b, a, k: a["deformable"] is True, None),
        (("Peg", "loops"), typed_value("properties.peg.loops", "3"), "p",
         lambda b: ("anim.loop.set", {"nodeId": ctx["p"], "loops": 3}), p_props,
         lambda b, a, k: a["loops"] == 3, None),
        (("Peg", "loops (invalid)"), typed_value("properties.peg.loops", "x"), "p", None, p_props,
         lambda b, a, k: a == b, None),
        (("Peg", "loops (out of range)"), typed_value("properties.peg.loops", "20000"), "p", None, p_props,
         lambda b, a, k: a == b, None),
        (("Peg", "Constant Z"), clicked_only("properties.peg.constantZ"), "p",
         lambda b: ("anim.path.lockDepth.set", {"nodeId": ctx["p"], "frame": 1, "enabled": True}), p_props,
         lambda b, a, k: a["path"] != b["path"], None),
    )
    for name, flow, key_, expect, st, effect, label in page_rows:
        page, what = name
        command = {"Type": "element.properties.set", "Deformable": "element.properties.set",
                   "Constant Z": "anim.path.lockDepth.set"}.get(what, "anim.loop.set")
        rows.append({"name": f"Properties › {page} page {what}", "spec": f"{spec_line(command)}; 04 §6.1, §6.3; ruling E-59",
                     "action": ("none",),
                     "custom": flow, "expect": expect, **({"label": label} if label else {"undoOf": command} if expect
                                                          else {"label": None}),
                     "setup": element_page(key_), "state": st, "effect": effect, "disabled": None, "osOnly": True,
                     "mcpReason": tab})

    # M6 C6.1b: the transform fields and options of the Element and Peg pages (05 §8.1-§8.2; ruling F-5; design note 4
    # §3.7): static values (`anim.transform.set {target: "static"}`), distances typed with a direction suffix (05 §1.2).
    async def node_of(key_):
        g = await cmd("anim.node.get", {"nodeId": ctx[key_]})
        return {"static": g.get("static") or {}, "options": g.get("options") or {}}

    def node_state(key_):
        async def st():
            return await node_of(key_)
        return st

    def statics(key_, members):
        return lambda b: ("anim.transform.set", {"nodeIds": [ctx[key_]], "target": "static", **members})

    def moved(path, want):
        def get(v):
            for part in path:
                v = (v or {}).get(part)
            return v
        return lambda b, a, k: get(a["static"]) == want and get(b["static"]) != want

    transform_rows = []
    for page, key_, prefix in (("Element", "a", "properties.element"), ("Peg", "p", "properties.peg")):
        transform_rows += [
            ((page, "Offset EW"), typed_value(f"{prefix}.offsetEW", "1.5 W"), key_,
             statics(key_, {"position": {"x": -1.5}}), moved(("position", "x"), -1.5)),
            ((page, "Offset NS"), typed_value(f"{prefix}.offsetNS", "2 N"), key_,
             statics(key_, {"position": {"y": 2}}), moved(("position", "y"), 2)),
            ((page, "Offset FB"), typed_value(f"{prefix}.offsetFB", "1 B"), key_,
             statics(key_, {"position": {"z": -1}}), moved(("position", "z"), -1)),
            ((page, "Rotation"), typed_value(f"{prefix}.rotation", "30"), key_,
             statics(key_, {"rotation": 30}), moved(("rotation",), 30)),
            ((page, "Skew"), typed_value(f"{prefix}.skew", "10"), key_, statics(key_, {"skew": 10}),
             moved(("skew",), 10)),
            ((page, "Skew (invalid)"), typed_value(f"{prefix}.skew", "x"), key_, None, lambda b, a, k: a == b),
            ((page, "Skew (out of range)"), typed_value(f"{prefix}.skew", "95"), key_, None, lambda b, a, k: a == b),
            ((page, "Scale EW"), typed_value(f"{prefix}.scaleEW", "2"), key_, statics(key_, {"scale": {"x": 2}}),
             moved(("scale", "x"), 2)),
            ((page, "Scale NS"), typed_value(f"{prefix}.scaleNS", "3"), key_, statics(key_, {"scale": {"y": 3}}),
             moved(("scale", "y"), 3)),
        ]
    for name, member in (("Rotation pivot EW", ("rotationPivot", "x")), ("Rotation pivot NS", ("rotationPivot", "y")),
                         ("Scale pivot EW", ("scalePivot", "x")), ("Scale pivot NS", ("scalePivot", "y"))):
        ident = "properties.element." + member[0] + ("EW" if member[1] == "x" else "NS")
        transform_rows.append((("Element", name), typed_value(ident, "1 " + ("E" if member[1] == "x" else "N")), "a",
                               statics("a", {member[0]: {member[1]: 1}}), moved(member, 1)))
    for name, axis in (("Pivot EW", "x"), ("Pivot NS", "y")):
        transform_rows.append((("Peg", name), typed_value(f"properties.peg.pivot{name[-2:]}", "1 " + ("E" if axis == "x" else "N")),
                               "p", statics("p", {"pivot": {axis: 1}}), moved(("pivot", axis), 1)))

    def option(key_, name_, value):
        return lambda b: ("anim.node.options.set", {"nodeIds": [ctx[key_]], name_: value})

    def option_set(name_, value):
        return lambda b, a, k: a["options"].get(name_) == value and b["options"].get(name_) != value

    for page, key_, prefix, toggles in (
        ("Element", "a", "properties.element", (("Keep proportions", "keepProportions", "keepProportions"),
                                               ("Use rotation pivot", "useRotationPivot", "rotateAboutPivot"),
                                               ("Orient to path", "orientToPath", "orientToPath"))),
        ("Peg", "p", "properties.peg", (("Keep proportions", "keepProportions", "keepProportions"),
                                       ("Use child drawing pivot", "useChildDrawingPivot", "useChildDrawingPivot"),
                                       ("Orient to path", "orientToPath", "orientToPath"),
                                       ("Group on vector export", "groupOnExport", "groupOnExport"),
                                       ("Add composite for export group", "compositeForExportGroup",
                                        "compositeForExportGroup"))),
    ):
        for label_, ident, name_ in toggles:
            transform_rows.append(((page, label_), clicked_only(f"{prefix}.{ident}"), key_, option(key_, name_, True),
                                   option_set(name_, True)))
    transform_rows.append((("Peg", "Apply pivot to"), choose("properties.peg.pivotAppliesTo", "scaling"), "p",
                           option("p", "pivotAppliesTo", "scaling"), option_set("pivotAppliesTo", "scaling")))
    option_rows = {"Keep proportions", "Use rotation pivot", "Orient to path", "Use child drawing pivot",
                   "Group on vector export", "Add composite for export group", "Apply pivot to"}
    def undo_label(page, what):
        # The kernel's label (05 §17 line 1135, "the operation and the object kind"; SI-144): the one changed group's
        # operation, then the node kind (`anim_transform::label`, `anim_node`'s options).
        if what in option_rows:
            op = "Set Options"
        elif "pivot" in what.lower():
            op = "Move Pivot"
        elif what.startswith("Offset"):
            op = "Move"
        elif what == "Rotation":
            op = "Rotate"
        elif what.startswith("Skew"):
            op = "Skew"
        else:
            op = "Scale"
        return f"{op} {page}"

    for name, flow, key_, expect, effect in transform_rows:
        page, what = name
        command = "anim.node.options.set" if what in option_rows else "anim.transform.set"
        rows.append({"name": f"Properties › {page} page {what}",
                     "spec": f"{spec_line(command)}; 05 §8.1-§8.2, §1.2, §17; ruling F-5",
                     "action": ("none",), "custom": flow, "expect": expect,
                     "label": undo_label(page, what) if expect else None,
                     "setup": element_page(key_), "state": node_state(key_), "effect": effect, "disabled": None,
                     "osOnly": True, "mcpReason": tab, "family": "scene"})

    # M6 C6.2b step 4 (design note 10 §5; 05 §10.3): Velocity… opens the function editor on the node's velocity channel
    # and shows the panel (two commands, one click).
    async def editor_state():
        g = await cmd("anim.functionEditor.get", {})
        return {"nodeId": g.get("nodeId"), "channel": g.get("channel")}

    def opens_velocity(key_):
        def check(sent, before):
            return [(c.get("command"), c.get("params")) for c in sent] == [
                ("anim.functionEditor.open", {"nodeId": ctx[key_], "channel": "velocity"}),
                ("window.panel.set", {"panelId": "functionEditor", "visible": True}),
            ]
        return check

    for page, key_, prefix in (("Element", "a", "properties.element"), ("Peg", "p", "properties.peg")):
        rows.append({"name": f"Properties › {page} page Velocity…",
                     "spec": f"{spec_line('anim.functionEditor.open')}; 05 §10.3; design note 10 §5",
                     "action": ("none",), "custom": clicked_only(f"{prefix}.velocity"),
                     "expect": (lambda k: lambda b: ("anim.functionEditor.open", {"nodeId": ctx[k], "channel": "velocity"}))(key_),
                     "sentMatch": opens_velocity(key_), "label": None,
                     "setup": element_page(key_), "state": editor_state,
                     "effect": (lambda k: lambda b, a, _k: a["channel"] == "velocity" and a["nodeId"] == ctx[k])(key_),
                     "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})

    # ----- M6 C6.2b (design note 10 §3-§5): the function editor panel, the camera page and the motion point page. Each row
    # is the person's real input on the control; the references name the node and channel the panel shows, which the
    # MCP form's declared reference (collected on the parity fixture's node) does not, so they run in the OS form. -----
    c62b_reason = ("the reference names the node, channel or point the panel shows, completed by the panel the person "
                   "sees; an agent names them in the command itself")

    def choose_up(ident, value):
        async def flow():
            t.click(ident)
            await asyncio.sleep(0.3)
            t.cdp.js("(() => { const s = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                     " s.focus(); })()" % json.dumps(ident))
            key(0x26)
            key(0x0D)
            return f"a real click on the list, Up, Enter ({value})"
        return flow

    def seen(ident, flow):
        # The control scrolled into the panel's view first: a short panel (the values fields, the TCB sliders) keeps it
        # below the fold, and a real click there lands elsewhere (the first run of these rows).
        async def go():
            t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                     "?.scrollIntoView({block: 'center'})" % json.dumps(ident))
            await asyncio.sleep(0.3)
            return await flow()
        return go

    def slider_at(ident, fraction):
        async def flow():
            r = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                         " if (!e) return null; e.scrollIntoView({block: 'center', inline: 'center'});"
                         " const b = e.getBoundingClientRect();"
                         " return {x: b.x + b.width * %f, y: b.y + b.height / 2}; })()" % (json.dumps(ident), fraction))
            if not r:
                raise RuntimeError(f"no {ident}")
            front()
            click_screen(*screen_of(r["x"], r["y"]))
            return f"a real click on the slider {ident} at {fraction:.2f} of its width"
        return flow

    def editor_shown(selected):
        async def go():
            await fixture("peg")
            pg = ctx["p"]
            for f, v in ((1, 0), (9, 30)):
                await cmd("anim.function.key.add", {"nodeId": pg, "channel": "rotation", "frame": f, "value": v})
            await cmd("anim.functionEditor.open", {"nodeId": pg, "channel": "rotation"})
            await cmd("anim.functionEditor.view.set", {"zoomX": 1, "zoomY": 1, "grid": True})
            # The selected frame: the current frame through Sync (on, then off: the selection stays).
            await cmd("app.context.set", {"elementId": pg, "frame": selected})
            await cmd("anim.functionEditor.syncFrame.set", {"enabled": True})
            await cmd("anim.functionEditor.syncFrame.set", {"enabled": False})
            await cmd("window.panel.set", {"panelId": "functionEditor", "visible": True})
            await asyncio.sleep(1.0)
        return go

    async def editor_full():
        g = await cmd("anim.functionEditor.get", {})
        f = (await run("anim.function.get", {"nodeId": ctx["p"], "channel": "rotation"})).get("result") or {}
        return {"channel": g.get("channel"), "view": json.dumps(g.get("view"), sort_keys=True),
                "sync": g.get("syncFrame"), "selected": g.get("selectedFrames"), "curve": f.get("curveType"),
                "keys": [[k.get("frame"), k.get("value"), k.get("constantSegment"), k.get("preset")]
                         for k in f.get("keys") or []]}

    def one(command, check):
        return lambda sent, before: (len(sent) == 1 and sent[0].get("command") == command
                                     and bool(check(sent[0].get("params") or {})))

    on_p = lambda prm: prm.get("nodeId") == ctx["p"]  # noqa: E731
    editor_rows = (
        ("Channel", choose("functionEditor.channel", "the next channel"), 9,
         one("anim.functionEditor.open", lambda q: on_p(q) and q.get("channel") not in (None, "rotation")),
         lambda b, a, k: a["channel"] != b["channel"], None),
        # Keys added through anim.function.key.add are interpolated, and this rotation channel allows spline and
        # interpolation (velocityBased is disabled in the list): Up to spline.
        ("Curve type", choose_up("functionEditor.curveType", "spline"), 9,
         one("anim.function.curveType.set", lambda q: on_p(q) and q.get("curveType") == "spline"),
         lambda b, a, k: a["curve"] == "spline", "anim.function.curveType.set"),
        ("Grid", clicked_only("functionEditor.grid"), 9,
         one("anim.functionEditor.view.set", lambda q: q.get("grid") is False),
         lambda b, a, k: a["view"] != b["view"], None),
        ("Fit", clicked_only("functionEditor.fit"), 9,
         one("anim.functionEditor.view.set", lambda q: q.get("fit") is True),
         lambda b, a, k: True, None),
        ("Add key", clicked_only("functionEditor.addKey"), 5,
         one("anim.function.key.add", lambda q: on_p(q) and q.get("frame") == 5),
         lambda b, a, k: len(a["keys"]) == len(b["keys"]) + 1, "anim.function.key.add"),
        ("Delete key", clicked_only("functionEditor.deleteKey"), 9,
         one("anim.function.key.remove", lambda q: on_p(q) and q.get("frames") == [9]),
         lambda b, a, k: len(a["keys"]) == len(b["keys"]) - 1, "anim.function.key.remove"),
        ("Sync current frame", clicked_only("functionEditor.syncFrame"), 9,
         one("anim.functionEditor.syncFrame.set", lambda q: q.get("enabled") is True),
         lambda b, a, k: a["sync"] is True and b["sync"] is not True, None),
        # The segment after the selected key (frame 1 to 9): the last key starts none.
        ("Reshape", clicked_only("functionEditor.reshape"), 1,
         one("anim.function.preset.apply", lambda q: on_p(q) and isinstance(q.get("preset"), str) and q.get("frame") == 1),
         lambda b, a, k: a["keys"] != b["keys"], "anim.function.preset.apply"),
        ("Frame (typed)", seen("functionEditor.frame", typed_value("functionEditor.frame", "7")), 9,
         one("anim.function.key.set", lambda q: on_p(q) and q.get("frame") == 9 and q.get("newFrame") == 7),
         lambda b, a, k: any(x[0] == 7 for x in a["keys"]), "anim.function.key.set"),
        ("Value (typed)", seen("functionEditor.value", typed_value("functionEditor.value", "45")), 9,
         one("anim.function.key.set", lambda q: on_p(q) and q.get("frame") == 9 and q.get("value") == 45),
         lambda b, a, k: any(x[0] == 9 and x[1] == 45 for x in a["keys"]), "anim.function.key.set"),
        ("Constant segment", seen("functionEditor.constant", clicked_only("functionEditor.constant")), 9,
         one("anim.function.key.set", lambda q: on_p(q) and q.get("constantSegment") is True),
         lambda b, a, k: any(x[0] == 9 and x[2] is True for x in a["keys"]), "anim.function.key.set"),
    )
    for z, axis in (("zoomX", "X"), ("zoomY", "Y")):
        for d_, word in (("in", "in"), ("out", "out")):
            editor_rows += ((f"Zoom {axis} {word}", clicked_only(f"functionEditor.{z}.{d_}"), 9,
                             one("anim.functionEditor.view.set", (lambda zz: lambda q: isinstance(q.get(zz), (int, float)))(z)),
                             lambda b, a, k: a["view"] != b["view"], None),)
    for name, flow, selected, check, effect, undo_of in editor_rows:
        rows.append({"name": f"Function editor › {name}", "spec": "05 §11.2-§11.4; design note 10 §3",
                     "action": ("none",), "custom": flow, "expect": (lambda: ("anim.functionEditor.view.set", {}))(),
                     "sentMatch": check, **({"undoOf": undo_of} if undo_of else {"label": None}),
                     "setup": editor_shown(selected), "state": editor_full, "effect": effect, "disabled": None,
                     "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    # The plot's gestures (window-gestures.json `functionEditor:*`; 05 §11.3; SI-237, SI-241): real drags and clicks on the
    # plot at the points the plot publishes (its keys and a point on the curve between each pair, plot pixels), the
    # modifiers held. Keys at 1 (0) and 9 (30), the key at 9 selected.
    def plot_gesture(points_of, mods=(), what="a real drag"):
        async def flow():
            v = json.loads(t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')"
                                    "?.getAttribute('data-tt-value') ?? 'null'") or "null")
            if not v:
                raise RuntimeError("the plot publishes no points")
            pts = points_of(v)
            box = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"functionEditor.plot\"]');"
                           " const b = e.getBoundingClientRect(); return {x: b.x, y: b.y,"
                           " dpr: window.devicePixelRatio || 1}; })()")
            client = [((box["x"] + q[0]) * box["dpr"], (box["y"] + q[1]) * box["dpr"]) for q in pts]
            vks = [{"alt": 0x12, "shift": 0x10, "ctrl": 0x11}[m] for m in mods]
            for vk in vks:
                u32.keybd_event(vk, 0, 0, 0)
            times: dict = {}
            try:
                e6.os_drag(e2e.APP_PID["pid"], client, 0.03 * max(1, len(client) - 1), 0.05, times)
            finally:
                for vk in reversed(vks):
                    u32.keybd_event(vk, 0, 2, 0)
            if "error" in times:
                raise RuntimeError(times["error"])
            return f"{what} on the plot" + (f" with {'+'.join(mods)} held" if mods else "")
        return flow

    def key_at(v, frame):
        k = next((k for k in v.get("keys") or [] if k.get("frame") == frame), None)
        if not k:
            raise RuntimeError(f"the plot shows no key at {frame}: {v.get('keys')}")
        return k["at"]

    def vertical(v):
        x, y = key_at(v, 9)
        return [(x, y), (x, y - 10), (x, y - 20), (x, y - 30)]

    def horizontal(v):
        # Leftwards, between the keys at 1 and 9 (the key at 9 is the last: rightwards it meets the node's range).
        x, y = key_at(v, 9)
        x1, _ = key_at(v, 1)
        step = (x - x1) / 8
        return [(x, y), (x - step, y), (x - 2 * step, y), (x - 3 * step, y)]

    def on_key(v):
        x, y = key_at(v, 9)
        return [(x, y), (x, y)]

    def on_curve(v):
        m = next((m for m in v.get("mids") or [] if m.get("y") is not None), None)
        if not m:
            raise RuntimeError(f"the plot publishes no point on the curve: {v.get('mids')}")
        return [(m["x"], m["y"]), (m["x"], m["y"])]

    frames = lambda s_: [k[0] for k in s_["keys"]]  # noqa: E731
    value_at = lambda s_, f: next((k[1] for k in s_["keys"] if k[0] == f), None)  # noqa: E731
    plot_rows = (
        ("a key drag sets its value", plot_gesture(vertical), "anim.function.key.set",
         lambda q: on_p(q) and q.get("frame") == 9 and isinstance(q.get("value"), (int, float))
         and q.get("newFrame") in (None, 9),
         lambda b, a, k: frames(a) == frames(b) and value_at(a, 9) != value_at(b, 9)),
        ("a Shift drag moves the key in time", plot_gesture(horizontal, ("shift",)), "anim.function.key.set",
         lambda q: on_p(q) and q.get("frame") == 9 and isinstance(q.get("newFrame"), int) and 1 < q["newFrame"] < 9,
         lambda b, a, k: 9 not in frames(a) and len(frames(a)) == len(frames(b))
         and value_at(a, max(frames(a))) == value_at(b, 9)),
        ("a primary drag duplicates the key", plot_gesture(horizontal, ("ctrl",)), "anim.function.key.duplicate",
         lambda q: on_p(q) and q.get("frame") == 9 and isinstance(q.get("toFrame"), int) and 1 < q["toFrame"] < 9,
         lambda b, a, k: 9 in frames(a) and len(frames(a)) == len(frames(b)) + 1),
        ("an alternate click on the curve adds a key", plot_gesture(on_curve, ("alt",), "a real click"),
         "anim.function.key.add", lambda q: on_p(q) and isinstance(q.get("frame"), int) and 1 < q["frame"] < 9,
         lambda b, a, k: len(frames(a)) == len(frames(b)) + 1),
        ("an alternate click on a key removes it", plot_gesture(on_key, ("alt",), "a real click"),
         "anim.function.key.remove", lambda q: on_p(q) and q.get("frames") == [9],
         lambda b, a, k: 9 not in frames(a) and len(frames(a)) == len(frames(b)) - 1),
    )
    for name, flow, command, check, effect in plot_rows:
        rows.append({"name": f"Function editor › plot: {name}", "spec": f"{spec_line(command)}; 05 §11.3; SI-237, SI-241",
                     "action": ("none",), "custom": flow, "expect": (lambda c: (c, {}))(command),
                     "sentMatch": one(command, check), "undoOf": command, "setup": editor_shown(9),
                     "state": editor_full, "effect": effect, "disabled": None, "osOnly": True,
                     "mcpReason": "a drag or click on the plot is the person's real input at the plot's pixels; an agent "
                                  "names the key in anim.function.key.* itself",
                     "family": "scene"})

    # ----- C6.2b fix round (rulings F-99 items 1-8, F-101 item 1): the function editor's added controls and the plot's
    # cancel. The handle fields on a spline key; the panel's show / hide and side; a path projection's control point
    # (selected, its value typed, dragged, locked in time); Escape during each held drag; the pan tool. -----
    def spline_shown(selected):
        async def go():
            await editor_shown(selected)()
            await cmd("anim.function.curveType.set", {"nodeId": ctx["p"], "channel": "rotation", "curveType": "spline"})
            await asyncio.sleep(0.8)
        return go

    async def editor_handles():
        f = (await run("anim.function.get", {"nodeId": ctx["p"], "channel": "rotation"})).get("result") or {}
        k9 = next((k for k in f.get("keys") or [] if k.get("frame") == 9), {}) or {}
        return {"left": json.dumps(k9.get("left"), sort_keys=True), "right": json.dumps(k9.get("right"), sort_keys=True),
                "keys": len(f.get("keys") or [])}

    for side_, member, text in (("left", "Angle", "30"), ("left", "Length", "3"), ("right", "Angle", "-20"),
                                ("right", "Length", "2")):
        ident = f"functionEditor.{side_}{member}"
        rows.append({"name": f"Function editor › {side_.capitalize()} handle {member.lower()} (typed)",
                     "spec": f"{spec_line('anim.function.key.set')}; 05 lines 769-770, 834; ruling F-99 item 7",
                     "action": ("none",), "custom": seen(ident, typed_value(ident, text)),
                     "expect": (lambda: ("anim.function.key.set", {}))(),
                     "sentMatch": (lambda sd: one("anim.function.key.set",
                                                  lambda q: on_p(q) and q.get("frame") == 9 and isinstance(q.get(sd), dict)))(side_),
                     "undoOf": "anim.function.key.set", "setup": spline_shown(9), "state": editor_handles,
                     "effect": (lambda sd: lambda b, a, k: a[sd] != b[sd])(side_), "disabled": None, "osOnly": True,
                     "mcpReason": c62b_reason, "family": "scene"})

    async def editor_view():
        return (await cmd("anim.functionEditor.get", {})).get("view") or {}

    for ident, member, label in (("functionEditor.showPanel", "showPanel", "Editing panel"),
                                 ("functionEditor.showToolbars", "showToolbars", "Tool bars")):
        rows.append({"name": f"Function editor › {label}", "spec": f"{spec_line('anim.functionEditor.view.set')}; 05 line 838; ruling F-99 item 7",
                     "action": ("dom", ident),
                     "expect": (lambda m: lambda b: ("anim.functionEditor.view.set", {m: not b.get(m)}))(member),
                     "label": None, "setup": editor_shown(9), "state": editor_view, "toggle": True,
                     "effect": (lambda m: lambda b, a, k: a.get(m) == (not b.get(m)))(member), "disabled": None,
                     "shows": (ident, (lambda m: lambda n, a: n.get("checked") == a.get(m) or n.get("pressed") == a.get(m))(member))})
    rows.append({"name": "Function editor › Editing panel side", "spec": f"{spec_line('anim.functionEditor.view.set')}; 05 line 838; ruling F-99 item 7",
                 "action": ("none",), "custom": seen("functionEditor.panelSide", choose("functionEditor.panelSide", "the next side")),
                 "expect": (lambda: ("anim.functionEditor.view.set", {}))(),
                 "sentMatch": one("anim.functionEditor.view.set", lambda q: q.get("panelSide") in ("left", "right", "top", "bottom")),
                 "label": None, "setup": editor_shown(9), "state": editor_view,
                 "effect": lambda b, a, k: a.get("panelSide") != b.get("panelSide"), "disabled": None, "osOnly": True,
                 "mcpReason": "a list's option is the person's choice in the open list; each option declares its reference (the parity manifest)",
                 "family": "scene"})

    # A path projection (position, X) with a control point between keys at 1 and 12, the control point selected.
    def projection_shown(select_control=True):
        async def go():
            await fixture("peg")
            pg = ctx["p"]
            await cmd("anim.path.set", {"nodeId": pg, "points": [
                {"kind": "key", "frame": 1, "x": 0, "y": 0, "z": 0},
                {"kind": "control", "frame": 6, "x": 0.5, "y": 0.4, "z": 0},
                {"kind": "key", "frame": 12, "x": 1, "y": 0, "z": 0}]})
            pts = (await cmd("anim.path.get", {"nodeId": pg})).get("points") or []
            ctx["mp"] = next((q.get("id") for q in pts if q.get("kind") == "control"), None)
            await cmd("anim.functionEditor.open", {"nodeId": pg, "channel": "position", "projection": "x"})
            await cmd("anim.functionEditor.view.set", {"fit": True, "grid": True, "panelSide": "bottom"})
            if select_control:
                await cmd("anim.path.point.select", {"pointIds": [ctx["mp"]], "moveCurrentFrame": False})
            await cmd("window.panel.set", {"panelId": "functionEditor", "visible": True})
            await asyncio.sleep(1.0)
        return go

    async def projection_state():
        pts = (await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or []
        mine = next((q for q in pts if q.get("id") == ctx.get("mp")), None) or {}
        return {"kinds": [q.get("kind") for q in pts], "x": mine.get("x"), "kind": mine.get("kind")}

    rows.append({"name": "Function editor › Control point value (typed)",
                 "spec": f"{spec_line('anim.path.point.set')}; 05 lines 858-859; ruling F-99 items 3, 7",
                 "action": ("none",), "custom": seen("functionEditor.pointValue", typed_value("functionEditor.pointValue", "0.75")),
                 "expect": (lambda: ("anim.path.point.set", {}))(),
                 "sentMatch": one("anim.path.point.set", lambda q: q.get("pointIds") == [ctx["mp"]] and q.get("x") == 0.75),
                 "undoOf": "anim.path.point.set", "setup": projection_shown(), "state": projection_state,
                 "effect": lambda b, a, k: a["x"] == 0.75, "disabled": None, "osOnly": True, "mcpReason": c62b_reason,
                 "family": "scene"})
    rows.append({"name": "Function editor › Lock in time",
                 "spec": f"{spec_line('anim.path.point.set')}; 05 lines 832, 852; ruling F-99 item 7",
                 "action": ("none",), "custom": clicked_only("functionEditor.lockInTime"),
                 "expect": (lambda: ("anim.path.point.set", {}))(),
                 "sentMatch": one("anim.path.point.set", lambda q: q.get("pointIds") == [ctx["mp"]] and q.get("lockInTime") is True),
                 "undoOf": "anim.path.point.set", "setup": projection_shown(), "state": projection_state,
                 "effect": lambda b, a, k: b["kind"] == "control" and a["kind"] == "key", "disabled": None, "osOnly": True,
                 "mcpReason": c62b_reason, "family": "scene"})

    async def editor_projection():
        g = await cmd("anim.functionEditor.get", {})
        return {"channel": g.get("channel"), "projection": g.get("projection")}

    rows.append({"name": "Function editor › Projection",
                 "spec": f"{spec_line('anim.functionEditor.open')}; 05 line 831 (the projection selector)",
                 "action": ("none",), "custom": seen("functionEditor.projection", choose("functionEditor.projection", "Y")),
                 "expect": (lambda: ("anim.functionEditor.open", {}))(),
                 "sentMatch": one("anim.functionEditor.open", lambda q: q.get("channel") == "position" and q.get("projection") == "y"),
                 "label": None, "setup": projection_shown(), "state": editor_projection,
                 "effect": lambda b, a, k: b["projection"] == "x" and a["projection"] == "y", "disabled": None,
                 "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    def on_control(v):
        c = next((c for c in v.get("controls") or []), None)
        if not c:
            raise RuntimeError(f"the plot publishes no control point: {v.get('controls')}")
        x, y = c["at"]
        return [(x, y), (x, y - 8), (x, y - 16), (x, y - 24)]

    def plot_rect():
        return t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"functionEditor.plot\"]');"
                        " if (!e) return null; const b = e.getBoundingClientRect();"
                        " return [b.x, b.y, b.width, b.height, window.devicePixelRatio || 1]; })()")

    async def control_drag():
        r0 = plot_rect()
        how = await plot_gesture(on_control)()
        r1 = plot_rect()
        how = f"{how} (the plot's box before {r0}, after {r1})"
        await asyncio.sleep(0.4)
        line = t.cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? ''")
        outcome = t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')?.getAttribute('data-tt-gesture') ?? null")
        v = json.loads(t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')"
                                "?.getAttribute('data-tt-value') ?? 'null'") or "null") or {}
        return f"{how} (the release: {outcome}; the published controls: {v.get('controls')}; status line after: {line!r})"

    rows.append({"name": "Function editor › plot: a control point's drag moves only its value",
                 "spec": f"{spec_line('anim.path.point.set')}; 05 lines 858-859; ruling F-99 item 3",
                 "action": ("none",), "custom": control_drag,
                 "expect": (lambda: ("anim.path.point.set", {}))(),
                 "sentMatch": one("anim.path.point.set", lambda q: q.get("pointIds") == [ctx["mp"]]
                                  and isinstance(q.get("x"), (int, float)) and "frame" not in q),
                 "undoOf": "anim.path.point.set", "setup": projection_shown(select_control=False), "state": projection_state,
                 "effect": lambda b, a, k: a["x"] != b["x"] and a["kinds"] == b["kinds"], "disabled": None, "osOnly": True,
                 "mcpReason": "a drag on the plot is the person's real input at the plot's pixels; an agent moves the point "
                              "with anim.path.point.set itself",
                 "family": "scene"})

    # ----- Ruling F-101 item 3: the seven observations of live A, each reproduced with real input on the fixed build ----
    def header_text():
        return t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.header\"]')?.textContent ?? null")

    # Step 1 (05 line 823): the peg selected and shown, then deleted by an agent (the setup's last step). What the editor
    # shows then, and that its header names it (not an id).
    def peg_deleted_by_agent():
        async def go():
            await editor_shown(9)()
            await cmd("edit.selection.set", {"context": "staging", "ids": [ctx["p"]]})
            await asyncio.sleep(0.4)
            ctx["deletedName"] = (await cmd("element.get", {"elementId": ctx["p"]})).get("name")
            await cmd("element.delete", {"elementIds": [ctx["p"]]})
            await asyncio.sleep(1.0)
        return go

    async def after_delete_state():
        g = (await run("anim.functionEditor.get", {})).get("result") or {}
        node = g.get("nodeId")
        name = (await cmd("element.get", {"elementId": node})).get("name") if node else None
        sel = await cmd("edit.selection.get", {"context": "staging"})
        cur = (await cmd("app.state.get", {})).get("currentElement") or {}
        return {"header": header_text(), "node": node, "name": name, "deleted": ctx.get("deletedName"),
                "staging": sorted(sel.get("ids") or []), "current": cur.get("id") if isinstance(cur, dict) else cur}

    async def read_only(_ctx=None):
        await asyncio.sleep(0.2)
        return "nothing pressed: the state the setup left is read"

    rows.append({"name": "Function editor › after an agent deletes the selected peg, the header names the node shown",
                 "spec": "05 lines 822-823; design note 6 §4 (the current element when nothing is selected); F-101 step 1",
                 "action": ("none",), "custom": read_only, "expect": None,
                 "sentMatch": lambda sent, before: sent == [], "label": None, "setup": peg_deleted_by_agent(),
                 "state": after_delete_state,
                 # Nothing is selected after the deletion: the header marks the current element shown (F-103).
                 "effect": lambda b, a, k: (a["staging"] == [] and a["name"] is not None
                                            and a["header"] is not None
                                            and a["header"].endswith(" — " + a["name"] + " (current element)")
                                            and a["name"] != a["deleted"]),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the header is the window's text; an agent reads anim.functionEditor.get", "family": "scene"})

    # Step 7 (05 line 835), the reviewer's own sequence: the key at 9 selected; "abc" typed in Value (refused at the
    # field), 20 typed in Frame (refused: the key at 20 is there), then a real click on Constant segment. The click
    # must set the segment whatever the fields' refusals left on screen.
    def editor_three_keys():
        async def go():
            await editor_shown(9)()
            await cmd("anim.function.key.add", {"nodeId": ctx["p"], "channel": "rotation", "frame": 20, "value": 10})
            await asyncio.sleep(0.8)
        return go

    async def refusals_then_constant():
        await typed_value("functionEditor.value", "abc")()
        await asyncio.sleep(0.6)
        await typed_value("functionEditor.frame", "20")()
        await asyncio.sleep(0.8)
        seen_ = t.cdp.js("(() => { const v = document.querySelector('[data-tt-id=\"functionEditor.values\"]');"
                         " const f = document.querySelector('[data-tt-id=\"functionEditor.frame\"]');"
                         " return {values: v ? v.textContent : null, frame: f ? f.value : null}; })()")
        t.click("functionEditor.constant")
        await asyncio.sleep(0.8)
        return f"'abc' and Enter in Value, '20' and Enter in Frame (the panel then: {seen_}), a real click on Constant segment"

    rows.append({"name": "Function editor › Constant segment after refused field values (the reviewer's sequence)",
                 "spec": "05 line 835; 05 line 834 (values commit on confirm); E-53; F-101 step 7",
                 "action": ("none",), "custom": refusals_then_constant, "expect": None,
                 "sentMatch": lambda sent, before: any((c.get("params") or {}).get("constantSegment") is True
                                                       for c in sent if c.get("command") == "anim.function.key.set"),
                 "undoOf": "anim.function.key.set", "setup": editor_three_keys(), "state": editor_full,
                 "effect": lambda b, a, k: any(x[0] == 9 and x[2] is True for x in a["keys"]),
                 "disabled": None, "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    # Step 2 (05 line 830): the motion path's curve type selector is shown with every type disabled (the path has no
    # curve type: anim.function.list answers null and no allowed type).
    async def path_selector_state():
        sel = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"functionEditor.curveType\"]');"
                       " return e ? {disabled: e.disabled, value: e.value, options: [...e.options].map(o =>"
                       " [o.value, o.disabled])} : null; })()")
        listed = (await run("anim.function.list", {"nodeId": ctx["p"]})).get("result") or {}
        pos = next((c for c in listed.get("channels") or [] if c.get("channel") == "position"), {}) or {}
        return {"selector": sel, "curveType": pos.get("curveType"), "allowed": pos.get("allowedCurveTypes")}

    rows.append({"name": "Function editor › the motion path's curve type selector (shown, no type enabled)",
                 "spec": f"05 line 830; {spec_line('anim.function.list')}; F-101 step 2",
                 "action": ("none",), "custom": read_only, "expect": None,
                 "sentMatch": lambda sent, before: sent == [], "label": None,
                 "setup": projection_shown(select_control=False), "state": path_selector_state,
                 "effect": lambda b, a, k: (a["selector"] is not None and a["selector"]["disabled"] is True
                                            and a["curveType"] is None and a["allowed"] == []
                                            and [o[0] for o in a["selector"]["options"]] == [""]),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the selector is the window's control; an agent reads anim.function.list", "family": "scene"})

    # Step 8: with Sync off, a real click on the key at frame 1 selects it (the editor's selected frames).
    def on_key_1(v):
        x, y = key_at(v, 1)
        return [(x, y), (x, y)]

    rows.append({"name": "Function editor › plot: with Sync off, a click on a key selects it",
                 "spec": f"{spec_line('edit.selection.set')}; 05 §11.3 (Select tool: click a key); F-101 step 8",
                 "action": ("none",), "custom": plot_gesture(on_key_1, (), "a real click"),
                 "expect": (lambda: ("edit.selection.set", {}))(),
                 "sentMatch": one("edit.selection.set", lambda q: q.get("context") == "functionEditor"
                                  and len(q.get("ids") or []) == 1),
                 "label": None, "setup": editor_shown(9), "state": editor_full,
                 "effect": lambda b, a, k: b["sync"] is False and b["selected"] == [9] and a["selected"] == [1],
                 "disabled": None, "osOnly": True,
                 "mcpReason": "a click on the plot is the person's real input at the plot's pixels; an agent selects with "
                              "edit.selection.set",
                 "family": "scene"})

    # Ruling F-106 item 2 (05 line 846): on a spline channel whose key at 1 has zero-length handles, a real click with no
    # move on that key selects it (the handles' first-move rule is for drags).
    def zero_handles_shown():
        async def go():
            await editor_shown(9)()
            await cmd("anim.function.curveType.set", {"nodeId": ctx["p"], "channel": "rotation", "curveType": "spline"})
            await cmd("anim.function.key.set", {"nodeId": ctx["p"], "channel": "rotation", "frame": 1,
                                                "left": {"dt": 0, "dv": 0}, "right": {"dt": 0, "dv": 0}})
            await asyncio.sleep(0.8)
        return go

    rows.append({"name": "Function editor › plot: a click with no move on a key under zero-length handles selects it",
                 "spec": f"{spec_line('edit.selection.set')}; 05 line 846; ruling F-106 item 2",
                 "action": ("none",), "custom": plot_gesture(on_key_1, (), "a real click"),
                 "expect": (lambda: ("edit.selection.set", {}))(),
                 "sentMatch": one("edit.selection.set", lambda q: q.get("context") == "functionEditor"
                                  and len(q.get("ids") or []) == 1),
                 "label": None, "setup": zero_handles_shown(), "state": editor_full,
                 "effect": lambda b, a, k: b["curve"] == "spline" and b["selected"] == [9] and a["selected"] == [1],
                 "disabled": None, "osOnly": True,
                 "mcpReason": "a click on the plot is the person's real input at the plot's pixels; an agent selects with "
                              "edit.selection.set",
                 "family": "scene"})

    # Step 10 (05 line 858): a real vertical drag of the keyframe at 12 in the X projection moves its X.
    def key12_up(v):
        x, y = key_at(v, 12)
        return [(x, y), (x, y - 8), (x, y - 16), (x, y - 24)]

    async def key12_state():
        pts = (await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or []
        k = next((q for q in pts if q.get("kind") == "key" and q.get("frame") == 12), None) or {}
        return {"x": k.get("x"), "y": k.get("y"), "kinds": [q.get("kind") for q in pts]}

    rows.append({"name": "Function editor › plot: a keyframe's vertical drag in a path projection moves its coordinate",
                 "spec": "05 lines 857-858; F-101 step 10", "action": ("none",), "custom": plot_gesture(key12_up),
                 "expect": None,
                 "sentMatch": lambda sent, before: (len(sent) == 1 and sent[0].get("command") in
                                                    ("anim.function.key.set", "anim.path.point.set")),
                 "undoOf": "anim.function.key.set", "setup": projection_shown(select_control=False),
                 "state": key12_state,
                 "effect": lambda b, a, k: a["x"] != b["x"] and a["y"] == b["y"] and a["kinds"] == b["kinds"],
                 "disabled": None, "osOnly": True,
                 "mcpReason": "a drag on the plot is the person's real input; an agent sets the key with its command",
                 "family": "scene"})

    # F-101 item 1 (01 line 495: "Cancelling an interaction (for example Escape during a drag) records nothing"): a real
    # press held on the plot, a real move, a real Escape with the button down, the real release: nothing is sent.
    def plot_escape(points_of, mods=()):
        async def flow():
            v = json.loads(t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')"
                                    "?.getAttribute('data-tt-value') ?? 'null'") or "null")
            if not v:
                raise RuntimeError("the plot publishes no points")
            pts = points_of(v)
            box = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"functionEditor.plot\"]');"
                           " const b = e.getBoundingClientRect(); return {x: b.x, y: b.y,"
                           " dpr: window.devicePixelRatio || 1}; })()")
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))

            def at(px, py):
                return (origin.x + int((box["x"] + px) * box["dpr"]), origin.y + int((box["y"] + py) * box["dpr"]))

            vks = [{"alt": 0x12, "shift": 0x10, "ctrl": 0x11}[m] for m in mods]
            u32.SetCursorPos(*at(*pts[0]))
            time.sleep(0.15)
            for vk in vks:
                u32.keybd_event(vk, 0, 0, 0)
            try:
                if not e6._send_button(True):
                    raise RuntimeError("SendInput refused the press")
                try:
                    for q in pts[1:]:
                        u32.SetCursorPos(*at(*q))
                        time.sleep(0.04)
                    time.sleep(0.3)
                    key(0x1B)
                    time.sleep(0.2)
                finally:
                    e6._send_button(False)
            finally:
                for vk in reversed(vks):
                    u32.keybd_event(vk, 0, 2, 0)
            await asyncio.sleep(1.0)
            note = ""
            if "ctrl" in mods:
                # Windows takes Ctrl+Escape for its Start menu (the page sees a focus loss, which cancels the drag):
                # the menu is closed and the application brought back to the front for the rows after this one.
                key(0x1B)
                await asyncio.sleep(0.4)
                front()
                await asyncio.sleep(0.6)
                note = "; Windows took Ctrl+Escape (its Start menu), closed after"
            return "a real drag on the plot held, a real Escape with the button down, the real release" + (
                f" ({'+'.join(mods)} held)" if mods else "") + note
        return flow

    def handle_tip(v):
        k = next((k for k in v.get("keys") or [] if k.get("frame") == 9), None)
        tip = (k or {}).get("left")
        if not tip:
            raise RuntimeError(f"the key at 9 shows no left handle: {k}")
        return [(tip[0], tip[1]), (tip[0] - 6, tip[1] - 6), (tip[0] - 12, tip[1] - 12)]

    for gname, points_of, mods, setup_ in (("value", vertical, (), editor_shown(9)), ("timing", horizontal, ("shift",), editor_shown(9)),
                                           ("duplicate", horizontal, ("ctrl",), editor_shown(9)), ("handle", handle_tip, (), spline_shown(9))):
        rows.append({"name": f"Function editor › plot: Escape during a held {gname} drag commits nothing",
                     "spec": "01 line 495; 05 §11.3; ruling F-101 item 1",
                     "action": ("none",), "custom": plot_escape(points_of, mods), "expect": None,
                     "sentMatch": lambda sent, before: sent == [], "label": None, "setup": setup_, "state": editor_full,
                     "effect": lambda b, a, k: a["keys"] == b["keys"], "disabled": None, "osOnly": True,
                     "mcpReason": "Escape with the button held is the person's real input during the person's drag",
                     "family": "scene"})

    # 05 line 832's pan tool: a real click on Pan, then a real drag on the plot moves the window it shows (no command).
    async def plot_window():
        v = json.loads(t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')"
                                "?.getAttribute('data-tt-value') ?? 'null'") or "null") or {}
        return {"frames": v.get("frames"), "values": v.get("values")}

    def pressed(ident):
        return t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                        "?.getAttribute('aria-pressed') ?? null" % json.dumps(ident))

    async def pan_flow():
        t.click("functionEditor.tool.pan")
        await asyncio.sleep(0.4)
        on = pressed("functionEditor.tool.pan")
        r0 = plot_rect()
        # From the plot's middle, wherever its size puts it (a short plot left a fixed point on its edge).
        w_, h_ = (r0[2], r0[3]) if r0 else (400, 200)
        cx_, cy_ = w_ / 2, h_ / 2
        how = await plot_gesture(lambda v: [(cx_, cy_), (cx_ - 30, cy_ - 8), (cx_ - 60, cy_ - 16), (cx_ - 90, cy_ - 24)])()
        how = f"{how} (the plot's box before {r0})"
        await asyncio.sleep(0.6)
        outcome = t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')?.getAttribute('data-tt-gesture') ?? null")
        t.click("functionEditor.tool.select")
        return f"a real click on Pan (pressed: {on}), {how} (the release: {outcome})"

    rows.append({"name": "Function editor › the pan tool moves the plot's window",
                 "spec": "05 line 832 (Tools: pan); ruling F-99 item 7", "action": ("none",), "custom": pan_flow,
                 "expect": None, "sentMatch": lambda sent, before: sent == [], "label": None, "setup": editor_shown(9),
                 "state": plot_window, "effect": lambda b, a, k: a["frames"] != b["frames"] and a["values"] != b["values"],
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the pan is the person's view of the plot, not a command; an agent reads another window with "
                              "the plot read's frames and values",
                 "family": "scene"})

    # Ruling F-102 item 7 (C62B-R1B-07; design note 10 §3, 05 line 837): the function editor shown, Loop on; a real
    # click on Play, the plot's current-frame line read five times while playing, a real click on Stop. The line moved
    # with playback (at least three frames seen) and after stop it is at the kernel's current frame.
    seen_lines: dict = {}

    def plot_current():
        v = json.loads(t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')"
                                "?.getAttribute('data-tt-value') ?? 'null'") or "null") or {}
        return v.get("current")

    async def editor_playing():
        await editor_shown(9)()
        await cmd("playback.loop.set", {"enabled": True})
        await asyncio.sleep(0.4)

    async def play_flow():
        seen_lines["during"] = []
        t.click("mainToolbar.playStop")
        for _ in range(5):
            await asyncio.sleep(0.3)
            seen_lines["during"].append(plot_current())
        t.click("mainToolbar.playStop")
        await asyncio.sleep(1.0)
        return f"a real click on Play, the line read while playing ({seen_lines['during']}), a real click on Stop"

    async def line_state():
        st = await cmd("app.state.get", {})
        return {"line": plot_current(), "frame": st.get("frame"), "during": list(seen_lines.get("during") or [])}

    rows.append({"name": "Function editor › the current-frame line follows playback and is right after stop",
                 "spec": "design note 10 §3; 05 line 837; ruling F-102 item 7", "action": ("none",), "custom": play_flow,
                 "expect": None,
                 "sentMatch": lambda sent, before: [c.get("command") for c in sent
                                                    if str(c.get("command", "")).startswith("playback.")]
                 == ["playback.start", "playback.stop"],
                 "label": None, "setup": editor_playing, "state": line_state,
                 "effect": lambda b, a, k: (len({f for f in a["during"] if f is not None}) >= 3
                                            and a["line"] == a["frame"]),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the line is the window's drawing during the person's playback; an agent reads the frame "
                              "with app.state.get",
                 "family": "scene"})

    # The camera page (05 §12.3): a camera of the peg fixture, its Element page chosen by a real click on the tab.
    def camera_page():
        async def go():
            await fixture("peg")
            # Unnamed: the kernel gives a unique default (the fixture keeps earlier rows' cameras).
            made = await cmd("element.create", {"type": "camera"})
            ctx["cam"] = (made.get("elementIds") or [None])[0]
            await cmd("window.panel.set", {"panelId": "properties", "visible": True})
            await cmd("app.context.set", {"elementId": ctx["cam"], "frame": 5})
            await cmd("xsheet.currentCell.set", {"elementId": ctx["cam"], "frame": 5})
            await asyncio.sleep(0.6)
            t.click("properties.page.element")
            await asyncio.sleep(0.8)
        return go

    async def camera_state():
        c = await cmd("anim.camera.get", {"cameraId": ctx["cam"], "frame": 5})
        g = await cmd("anim.functionEditor.get", {})
        return {"position": c.get("position"), "roll": c.get("roll"), "fov": c.get("fov"), "fovMode": c.get("fovMode"),
                "editor": [g.get("nodeId"), g.get("channel")]}

    on_cam = lambda prm: prm.get("cameraId") == ctx["cam"]  # noqa: E731
    camera_rows = (
        ("Offset X (typed)", seen("properties.camera.offsetX", typed_value("properties.camera.offsetX", "2")),
         one("anim.camera.set", lambda q: on_cam(q) and (q.get("position") or {}).get("x") == 2),
         lambda b, a, k: (a["position"] or {}).get("x") == 2),
        ("Offset Y (typed)", seen("properties.camera.offsetY", typed_value("properties.camera.offsetY", "-1")),
         one("anim.camera.set", lambda q: on_cam(q) and (q.get("position") or {}).get("y") == -1),
         lambda b, a, k: (a["position"] or {}).get("y") == -1),
        ("Offset Z (typed)", seen("properties.camera.offsetZ", typed_value("properties.camera.offsetZ", "20")),
         one("anim.camera.set", lambda q: on_cam(q) and (q.get("position") or {}).get("z") == 20),
         lambda b, a, k: (a["position"] or {}).get("z") == 20),
        ("Roll (typed)", seen("properties.camera.roll", typed_value("properties.camera.roll", "15")),
         one("anim.camera.set", lambda q: on_cam(q) and q.get("roll") == 15), lambda b, a, k: a["roll"] == 15),
        ("FOV (typed)", seen("properties.camera.fov", typed_value("properties.camera.fov", "60")),
         one("anim.camera.set", lambda q: on_cam(q) and q.get("fov") == 60), lambda b, a, k: a["fov"] == 60),
        ("FOV mode", choose("properties.camera.fovMode", "dynamic"),
         one("anim.camera.set", lambda q: on_cam(q) and q.get("fovMode") == "dynamic"),
         lambda b, a, k: a["fovMode"] == "dynamic"),
    )
    for name, flow, check, effect in camera_rows:
        rows.append({"name": f"Properties › Camera page {name}", "spec": f"{spec_line('anim.camera.set')}; 05 §12.3",
                     "action": ("none",), "custom": flow, "expect": (lambda: ("anim.camera.set", {}))(),
                     "sentMatch": check, "undoOf": "anim.camera.set", "setup": camera_page(), "state": camera_state,
                     "effect": effect, "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})
    rows.append({"name": "Properties › Camera page Velocity…",
                 "spec": f"{spec_line('anim.functionEditor.open')}; 05 §10.3, §12.3; design note 10 §5",
                 "action": ("none",), "custom": clicked_only("properties.camera.velocity"),
                 "expect": (lambda: ("anim.functionEditor.open", {}))(),
                 "sentMatch": lambda sent, before: [(c.get("command"), c.get("params")) for c in sent] == [
                     ("anim.functionEditor.open", {"nodeId": ctx["cam"], "channel": "velocity"}),
                     ("window.panel.set", {"panelId": "functionEditor", "visible": True})],
                 "label": None, "setup": camera_page(), "state": camera_state,
                 "effect": lambda b, a, k: a["editor"] == [ctx["cam"], "velocity"], "disabled": None, "osOnly": True,
                 "mcpReason": tab, "family": "scene"})

    # ----- M6 C6.3b (05 §13.5, §13.6; design note 13 §5): the bone and skeleton pages. A skeleton of two chained bones
    # (Arm (0, 0) -> (1, 0), Hand to (2, 0)); the current element at frame 5, its Element page chosen by a real click on
    # the tab. The bone page edits the rest values under Bone setup (anim.bone.rest.set) and keys the values at the
    # current frame otherwise (anim.bone.pose.set). -----
    def bone_page(current="bone", tool="select", zone=None, keyed=False):
        async def go():
            await fixture("peg")
            ctx["sk"] = (await cmd("anim.skeleton.create", {})).get("skeletonId")
            ctx["bone"] = (await cmd("anim.bone.create", {"skeletonId": ctx["sk"], "root": {"x": 0, "y": 0},
                                                          "tip": {"x": 1, "y": 0}})).get("boneId")
            ctx["hand"] = (await cmd("anim.bone.create", {"skeletonId": ctx["sk"], "parentBoneId": ctx["bone"],
                                                          "tip": {"x": 2, "y": 0}})).get("boneId")
            if zone == "elliptical":
                await cmd("anim.bone.influence.set", {"boneId": ctx["bone"], "type": "elliptical",
                                                      "lengthRadius": 0.75, "widthRadius": 0.35})
            if zone == "region":
                await cmd("anim.bone.influence.set", {"boneId": ctx["bone"], "regionPath": [
                    {"x": -0.5, "y": -0.5}, {"x": 1.5, "y": -0.5}, {"x": 1.5, "y": 0.5}]})
            if keyed:
                await cmd("anim.bone.pose.set", {"frame": 5, "bones": [{"boneId": ctx["bone"], "rotation": 40}]})
            await cmd("anim.tool.set", {"tool": tool})
            await cmd("window.panel.set", {"panelId": "properties", "visible": True})
            el = ctx["bone"] if current == "bone" else ctx["sk"]
            await cmd("app.context.set", {"elementId": el, "frame": 5})
            await run("xsheet.currentCell.set", {"elementId": el, "frame": 5})
            await asyncio.sleep(0.6)
            t.click("properties.page.element")
            await asyncio.sleep(0.8)
        return go

    async def skeleton_state():
        s = await cmd("anim.skeleton.get", {"skeletonId": ctx["sk"], "frame": 5})
        bone = next((b for b in s.get("bones") or [] if b.get("id") == ctx["bone"]), {})
        g = await cmd("anim.functionEditor.get", {})
        return {"rest": bone.get("rest"), "current": bone.get("current"), "influence": bone.get("influence"),
                "fields": {k: s.get(k) for k in ("showTrack", "showRoot", "showBones", "showInfluence",
                                                  "deformationEnabled", "vectorQuality")},
                "editor": [g.get("nodeId"), g.get("channel")]}

    on_bone = lambda prm: prm.get("boneId") == ctx["bone"]  # noqa: E731

    def posed(member, value):
        return one("anim.bone.pose.set", lambda q: q.get("frame") == 5 and q.get("bones") == [
            {"boneId": ctx["bone"], member: value}])

    bone_rows = (
        ("Rotation (typed)", "rotation", "30", "select", None, posed("rotation", 30),
         lambda b, a, k: (a["current"] or {}).get("rotation") == 30, "anim.bone.pose.set"),
        ("Length (typed)", "length", "3", "select", None, posed("length", 3),
         lambda b, a, k: (a["current"] or {}).get("length") == 3, "anim.bone.pose.set"),
        ("X (typed)", "x", "0.5", "select", None, posed("x", 0.5),
         lambda b, a, k: (a["current"] or {}).get("x") == 0.5, "anim.bone.pose.set"),
        ("Y (typed)", "y", "-0.5", "select", None, posed("y", -0.5),
         lambda b, a, k: (a["current"] or {}).get("y") == -0.5, "anim.bone.pose.set"),
        ("Rotation under Bone setup (typed)", "rotation", "15", "boneSetup", None,
         one("anim.bone.rest.set", lambda q: on_bone(q) and q.get("rotation") == 15),
         lambda b, a, k: (a["rest"] or {}).get("rotation") == 15, "anim.bone.rest.set"),
        ("Length radius (typed)", "lengthRadius", "1.2", "select", "elliptical",
         one("anim.bone.influence.set", lambda q: on_bone(q) and q.get("lengthRadius") == 1.2),
         lambda b, a, k: (a["influence"] or {}).get("lengthRadius") == 1.2, "anim.bone.influence.set"),
        ("Width radius (typed)", "widthRadius", "0.4", "select", "elliptical",
         one("anim.bone.influence.set", lambda q: on_bone(q) and q.get("widthRadius") == 0.4),
         lambda b, a, k: (a["influence"] or {}).get("widthRadius") == 0.4, "anim.bone.influence.set"),
    )
    for name, field_, text, tool_, zone_, check, effect, undo_of in bone_rows:
        ident = f"properties.bone.{field_}"
        rows.append({"name": f"Properties › Bone page {name}",
                     "spec": f"{spec_line(undo_of)}; 05 §13.5; design note 13 §5",
                     "action": ("none",), "custom": seen(ident, typed_value(ident, text)),
                     "expect": (lambda c=undo_of: (c, {}))(), "sentMatch": check, "undoOf": undo_of,
                     "setup": bone_page(tool=tool_, zone=zone_), "state": skeleton_state, "effect": effect,
                     "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})
    rows.append({"name": "Properties › Bone page Zone type",
                 "spec": f"{spec_line('anim.bone.influence.set')}; 05 §13.5; design note 13 §5",
                 "action": ("none",), "custom": seen("properties.bone.influenceType",
                                                     choose("properties.bone.influenceType", "elliptical")),
                 "expect": ("anim.bone.influence.set", {}),
                 "sentMatch": one("anim.bone.influence.set", lambda q: on_bone(q) and q.get("type") == "elliptical"),
                 "undoOf": "anim.bone.influence.set", "setup": bone_page(), "state": skeleton_state,
                 "effect": lambda b, a, k: (a["influence"] or {}).get("type") == "elliptical" != (b["influence"] or {}).get("type"),
                 "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})
    rows.append({"name": "Properties › Bone page Clear (the zone's region)",
                 "spec": f"{spec_line('anim.bone.influence.set')}; 05 §13.5; design note 13 §5",
                 "action": ("none",), "custom": seen("properties.bone.regionClear", clicked_only("properties.bone.regionClear")),
                 "expect": ("anim.bone.influence.set", {}),
                 "sentMatch": one("anim.bone.influence.set", lambda q: on_bone(q) and q.get("regionPath") == []),
                 "undoOf": "anim.bone.influence.set", "setup": bone_page(zone="region"), "state": skeleton_state,
                 "effect": lambda b, a, k: not (a["influence"] or {}).get("region") and bool((b["influence"] or {}).get("region")),
                 "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})
    rows.append({"name": "Properties › Bone page Function editor…",
                 "spec": f"{spec_line('anim.functionEditor.open')}; 05 §10.3, §13.5; design note 13 §5",
                 "action": ("none",), "custom": seen("properties.bone.functionEditor",
                                                     clicked_only("properties.bone.functionEditor")),
                 "expect": ("anim.functionEditor.open", {}),
                 "sentMatch": lambda sent, before: [(c.get("command"), c.get("params")) for c in sent] == [
                     ("anim.functionEditor.open", {"nodeId": ctx["bone"], "channel": "rotation"}),
                     ("window.panel.set", {"panelId": "functionEditor", "visible": True})],
                 "label": None, "setup": bone_page(), "state": skeleton_state,
                 "effect": lambda b, a, k: a["editor"] == [ctx["bone"], "rotation"], "disabled": None,
                 "osOnly": True, "mcpReason": tab, "family": "scene"})

    on_sk = lambda prm: prm.get("skeletonId") == ctx["sk"]  # noqa: E731
    for field_, label in (("showTrack", "Show track"), ("showRoot", "Show root"), ("showBones", "Show bones"),
                          ("showInfluence", "Show influence"), ("deformationEnabled", "Deformation")):
        rows.append({"name": f"Properties › Skeleton page {label}",
                     "spec": f"{spec_line('anim.skeleton.set')}; 05 §13.6; design note 13 §5",
                     "action": ("none",), "custom": seen(f"properties.skeleton.{field_}",
                                                         clicked_only(f"properties.skeleton.{field_}")),
                     "expect": ("anim.skeleton.set", {}),
                     "sentMatch": (lambda f: lambda sent, before: len(sent) == 1
                                   and sent[0].get("command") == "anim.skeleton.set"
                                   and on_sk(sent[0].get("params") or {})
                                   and (sent[0].get("params") or {}).get(f) == (not before["fields"][f]))(field_),
                     "undoOf": "anim.skeleton.set", "setup": bone_page(current="skeleton"), "state": skeleton_state,
                     "effect": (lambda f: lambda b, a, k: a["fields"][f] == (not b["fields"][f]))(field_),
                     "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})
    rows.append({"name": "Properties › Skeleton page Vector quality",
                 "spec": f"{spec_line('anim.skeleton.set')}; 05 §13.3 item 5, §13.6; design note 13 §5",
                 "action": ("none",), "custom": seen("properties.skeleton.vectorQuality",
                                                     choose("properties.skeleton.vectorQuality", "high")),
                 "expect": ("anim.skeleton.set", {}),
                 "sentMatch": one("anim.skeleton.set", lambda q: on_sk(q) and q.get("vectorQuality") == "high"),
                 "undoOf": "anim.skeleton.set", "setup": bone_page(current="skeleton"), "state": skeleton_state,
                 "effect": lambda b, a, k: a["fields"]["vectorQuality"] == "high" != b["fields"]["vectorQuality"],
                 "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})
    for field_, label, scope in (("restPoseFrame", "Copy Rest Pose to Current Frame", "frame"),
                                 ("restPoseAll", "Copy Rest Pose to All Keyframes", "allKeyframes")):
        members = {"skeletonId": None, "scope": scope, **({"frame": 5} if scope == "frame" else {})}
        rows.append({"name": f"Properties › Skeleton page {label}",
                     "spec": f"{spec_line('anim.skeleton.restPose.apply')}; 05 §13.2, §13.6; design note 13 §5",
                     "action": ("none",), "custom": seen(f"properties.skeleton.{field_}",
                                                         clicked_only(f"properties.skeleton.{field_}")),
                     "expect": ("anim.skeleton.restPose.apply", {}),
                     "sentMatch": (lambda m: one("anim.skeleton.restPose.apply", lambda q: q == {**m, "skeletonId": ctx["sk"]}))(members),
                     "undoOf": "anim.skeleton.restPose.apply", "setup": bone_page(current="skeleton", keyed=True),
                     "state": skeleton_state,
                     # The key at frame 5 (rotation 40) takes the rest rotation (0).
                     "effect": lambda b, a, k: (b["current"] or {}).get("rotation") == 40
                     and (a["current"] or {}).get("rotation") == (a["rest"] or {}).get("rotation"),
                     "disabled": None, "osOnly": True, "mcpReason": tab, "family": "scene"})

    # M7 C7.1b: the skeleton page's bone colour (05 §13.6; M7 design note 3 §4.4): a real click on its chip opens the
    # colour chooser; R typed 255 and Tab, then a real click on the chooser's OK sends one anim.skeleton.set. The
    # colour family's row (ruling G-4).
    def chooser_shows(ident):
        return bool(t.cdp.js("!!document.querySelector('[data-tt-id=%s]')" % json.dumps(ident)))

    async def bone_colour_flow():
        t.click("properties.skeleton.boneColour")
        await asyncio.sleep(0.5)
        if not chooser_shows("colourChooser.field.r"):
            raise RuntimeError("the colour chooser did not open")
        t.click("colourChooser.field.r")
        key(0x24)
        key(0x23, 0x10)  # Home, Shift+End: the field's text selected
        type_text("255")
        key(0x09)
        await asyncio.sleep(0.4)
        t.click("colourChooser.ok")
        return "a real click on the bone colour's chip, R typed 255 and Tab, a real click on the chooser's OK"

    async def bone_colour_state():
        s_ = await cmd("anim.skeleton.get", {"skeletonId": ctx["sk"], "frame": 5})
        return {"boneColour": (s_.get("boneColour") or "").upper() or None,
                "chooser": chooser_shows("colourChooser.ok")}

    rows.append({"name": "Properties › Skeleton page Bone colour",
                 "spec": f"{spec_line('anim.skeleton.set')}; 05 §13.6; M7 design note 3 §4.4",
                 "action": ("none",), "custom": seen("properties.skeleton.boneColour", bone_colour_flow),
                 "expect": ("anim.skeleton.set", {}),
                 # The chip starts at the preference's colour #7FA3C8; R 255 makes it #FFA3C8.
                 "sentMatch": one("anim.skeleton.set", lambda q: on_sk(q)
                                  and str(q.get("boneColour") or "").upper() == "#FFA3C8"),
                 "undoOf": "anim.skeleton.set", "setup": bone_page(current="skeleton"), "state": bone_colour_state,
                 # The kernel answers every colour with its alpha (03 §1.1: #RRGGBBAA).
                 "effect": lambda b, a, k: b["boneColour"] is None and a["boneColour"] == "#FFA3C8FF"
                 and not a["chooser"],
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the chooser's colour is the person's typing in its fields; an agent sets the colour with "
                              "the command its OK sends (anim.skeleton.set {boneColour})",
                 "family": "colour"})

    # The motion point page (05 §9.4): the peg's path of three keyframes, the middle one selected; the page chosen by a
    # real click on its tab.
    def point_page(kind="key"):
        async def go():
            await fixture("peg")
            pg = ctx["p"]
            await cmd("anim.path.set", {"nodeId": pg, "points": [
                {"kind": "key", "frame": 1, "x": 0, "y": 0, "z": 0},
                {"kind": kind, "frame": 6, "x": 0.5, "y": 0.4, "z": 0},
                {"kind": "key", "frame": 12, "x": 1, "y": 0, "z": 0}]})
            pts = (await cmd("anim.path.get", {"nodeId": pg})).get("points") or []
            ctx["mp"] = pts[1].get("id")
            await cmd("anim.path.point.select", {"pointIds": [ctx["mp"]], "moveCurrentFrame": False})
            await cmd("window.panel.set", {"panelId": "properties", "visible": True})
            await asyncio.sleep(0.6)
            t.click("properties.page.motionPoint")
            await asyncio.sleep(0.8)
        return go

    async def point_state():
        pts = (await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or []
        mine = next((q for q in pts if q.get("id") == ctx.get("mp")), None) or {}
        ev = await cmd("anim.evaluate", {"nodeIds": [ctx["p"]], "frames": [6], "include": ["animated"]})
        an = ((((ev.get("frames") or [{}])[0].get("nodes") or [{}])[0]).get("animated")) or {}
        return {"kind": mine.get("kind"), "frame": mine.get("frame"), "x": mine.get("x"), "y": mine.get("y"),
                "z": mine.get("z"), "tension": mine.get("tension"), "continuity": mine.get("continuity"),
                "bias": mine.get("bias"), "constant": mine.get("constantSegment"),
                "rotation": an.get("rotation"), "scale": an.get("scale"), "pivot": an.get("pivot"),
                "count": len(pts)}

    on_mp = lambda prm: prm.get("pointIds") == [ctx["mp"]]  # noqa: E731
    point_rows = (
        ("X (typed)", typed_value("properties.motionPoint.x", "0.75"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("x") == 0.75), lambda b, a, k: a["x"] == 0.75),
        ("Y (typed)", typed_value("properties.motionPoint.y", "0.2"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("y") == 0.2), lambda b, a, k: a["y"] == 0.2),
        ("Z (typed)", typed_value("properties.motionPoint.z", "1"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("z") == 1), lambda b, a, k: a["z"] == 1),
        ("Frame (typed)", typed_value("properties.motionPoint.frame", "7"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("frame") == 7), lambda b, a, k: a["frame"] == 7),
        ("Lock in time", clicked_only("properties.motionPoint.lockInTime"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("lockInTime") is False),
         lambda b, a, k: b["kind"] == "key" and a["kind"] == "control"),
        ("Constant segment", clicked_only("properties.motionPoint.constantSegment"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("constantSegment") is True),
         lambda b, a, k: a["constant"] is True),
        ("Rotation (typed)", typed_value("properties.motionPoint.rotation", "30"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and q.get("rotation") == 30),
         lambda b, a, k: a["rotation"] == 30),
        ("Scale X (typed)", typed_value("properties.motionPoint.scaleX", "2"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and (q.get("scale") or {}).get("x") == 2),
         lambda b, a, k: (a["scale"] or {}).get("x") == 2),
        ("Scale Y (typed)", typed_value("properties.motionPoint.scaleY", "3"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and (q.get("scale") or {}).get("y") == 3),
         lambda b, a, k: (a["scale"] or {}).get("y") == 3),
        ("Pivot X (typed)", typed_value("properties.motionPoint.pivotX", "0.5"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and (q.get("pivot") or {}).get("x") == 0.5),
         lambda b, a, k: (a["pivot"] or {}).get("x") == 0.5),
        ("Pivot Y (typed)", typed_value("properties.motionPoint.pivotY", "-0.5"), "key",
         one("anim.path.point.set", lambda q: on_mp(q) and (q.get("pivot") or {}).get("y") == -0.5),
         lambda b, a, k: (a["pivot"] or {}).get("y") == -0.5),
    )
    for prop, label in (("tension", "Tension"), ("continuity", "Continuity"), ("bias", "Bias")):
        point_rows += ((f"{label} (slider)", seen(f"properties.motionPoint.{prop}",
                                                  slider_at(f"properties.motionPoint.{prop}", 0.75)), "control",
                        one("anim.path.point.set", (lambda pp: lambda q: on_mp(q) and isinstance(q.get(pp), (int, float))
                                                    and q.get(pp) > 0)(prop)),
                        (lambda pp: lambda b, a, k: (a[pp] or 0) > (b[pp] or 0))(prop)),)
    for name, flow, kind, check, effect in point_rows:
        rows.append({"name": f"Properties › Motion point page {name}",
                     "spec": f"{spec_line('anim.path.point.set')}; 05 §9.4; design note 10 §4",
                     "action": ("none",), "custom": flow, "expect": (lambda: ("anim.path.point.set", {}))(),
                     "sentMatch": check, "undoOf": "anim.path.point.set", "setup": point_page(kind),
                     "state": point_state, "effect": effect, "disabled": None, "osOnly": True,
                     "mcpReason": c62b_reason, "family": "scene"})

    # Step 13 (05 lines 696, 702): on the Motion point page, Lock in time unticked (the key becomes a control point),
    # then a real drag of the Tension slider: the point's tension changes.
    def unticked_page():
        async def go():
            await point_page("key")()
            # The reviewer's first step, by real input: a click on Lock in time (the key becomes a control point).
            t.click("properties.motionPoint.lockInTime")
            await asyncio.sleep(1.0)
        return go

    async def untick_then_tension():
        state_ = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"properties.motionPoint.tension\"]');"
                          " if (!e) return null; const b = e.getBoundingClientRect(); const top ="
                          " document.elementFromPoint(b.x + b.width * 0.8, b.y + b.height / 2);"
                          " return {disabled: !!e.disabled, value: e.value, w: b.width, top: top ? (top.getAttribute("
                          "'data-tt-id') || top.tagName) : null}; })()")
        ctx["sliderSeen"] = state_
        how = await slider_at("properties.motionPoint.tension", 0.8)()
        await asyncio.sleep(0.8)
        return f"(Lock in time unticked by a real click in the setup; the slider before: {ctx.get('sliderSeen')}) {how}"

    rows.append({"name": "Properties › Motion point page: Lock in time unticked, then the Tension slider changes the path",
                 "spec": f"{spec_line('anim.path.point.set')}; 05 lines 696, 702; F-101 step 13",
                 "action": ("none",), "custom": untick_then_tension, "expect": None,
                 "sentMatch": one("anim.path.point.set", lambda q: isinstance(q.get("tension"), (int, float))),
                 "undoOf": "anim.path.point.set", "setup": unticked_page(), "state": point_state,
                 "effect": lambda b, a, k: (b["kind"] == "control" and a["kind"] == "control"
                                            and (a["tension"] or 0) != (b["tension"] or 0)),
                 "disabled": None, "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    # 05 §9.4's last row (§9.5, §9.6), built in the fix round: the page's Add keyframe and Add control point (at the
    # current frame, 9: free), Remove (the selected middle keyframe), Previous and Next.
    def page_at_9():
        async def go():
            await point_page("key")()
            await cmd("app.context.set", {"elementId": ctx["p"], "frame": 9})
            await asyncio.sleep(0.6)
        return go

    async def page_points():
        st = await point_state()
        sel = await cmd("edit.selection.get", {"context": "functionEditor"})
        pts = (await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or []
        return {**st, "selectedIds": sorted(sel.get("ids") or []),
                "frames": [[q.get("kind"), q.get("frame")] for q in pts]}

    for item, label, command, check, effect, undo_ in (
        ("addKey", "Add keyframe", "anim.path.point.add",
         lambda q: q.get("nodeId") == ctx["p"] and q.get("kind") == "key",
         lambda b, a, k: a["count"] == b["count"] + 1 and ["key", 9.0] in a["frames"], True),
        ("addControl", "Add control point", "anim.path.point.add",
         lambda q: q.get("nodeId") == ctx["p"] and q.get("kind") == "control",
         lambda b, a, k: a["count"] == b["count"] + 1 and any(f[0] == "control" for f in a["frames"]), True),
        ("remove", "Remove", "anim.path.point.remove", lambda q: q.get("pointIds") == [ctx["mp"]],
         lambda b, a, k: a["count"] == b["count"] - 1, True),
        ("next", "Next", "anim.path.point.select", lambda q: q.get("relation") == "next",
         lambda b, a, k: a["selectedIds"] != b["selectedIds"] and len(a["selectedIds"]) == 1, False),
        ("previous", "Previous", "anim.path.point.select", lambda q: q.get("relation") == "prev",
         lambda b, a, k: a["selectedIds"] != b["selectedIds"] and len(a["selectedIds"]) == 1, False),
    ):
        rows.append({"name": f"Properties › Motion point page › {label}",
                     "spec": f"{spec_line(command)}; 05 §9.4 (the actions row), §9.5, §9.6",
                     "action": ("none",), "custom": clicked_only(f"properties.motionPoint.{item}"),
                     "expect": (command, {}), "sentMatch": one(command, check),
                     **({"undoOf": command} if undo_ else {"label": None}),
                     "setup": page_at_9(), "state": page_points, "effect": effect, "disabled": None,
                     "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    # ----- C6.2b round 2's fix round: F-103, F-104, F-105 item 2 -------------------------------------------------------
    # F-103 (05 line 823): nothing selected in the staging context, the peg the current element: the header marks it.
    def editor_nothing_selected():
        async def go():
            await editor_shown(9)()
            await cmd("edit.selection.set", {"context": "staging", "ids": []})
            await asyncio.sleep(0.8)
        return go

    async def header_state():
        return {"header": header_text(), "name": (await cmd("element.get", {"elementId": ctx["p"]})).get("name")}

    rows.append({"name": "Function editor › the header marks the current element when nothing is selected",
                 "spec": "05 line 823; design note 6 §4; ruling F-103", "action": ("none",), "custom": read_only,
                 "expect": None, "sentMatch": lambda sent, before: sent == [], "label": None,
                 "setup": editor_nothing_selected(), "state": header_state,
                 "effect": lambda b, a, k: (a["header"] or "").endswith(f" — {a['name']} (current element)"),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the header is the window's text; an agent reads anim.functionEditor.get and the selection",
                 "family": "scene"})

    # F-104 item 1 (05 lines 829, 831): the pivot path's projection: a real choice of Pivot Y opens pivot.y; the plot
    # is the effective pivot (the static pivot its offset).
    def pivot_shown():
        async def go():
            await fixture("peg")
            pg = ctx["p"]
            await cmd("anim.transform.set", {"nodeIds": [pg], "target": "static", "pivot": {"x": 1.5, "y": -0.5}})
            for f, v in ((1, 0), (9, 2)):
                await cmd("anim.function.key.add", {"nodeId": pg, "channel": "pivot.x", "frame": f, "value": v})
                await cmd("anim.function.key.add", {"nodeId": pg, "channel": "pivot.y", "frame": f, "value": v})
            await cmd("anim.functionEditor.open", {"nodeId": pg, "channel": "pivot.x"})
            await cmd("window.panel.set", {"panelId": "functionEditor", "visible": True})
            await asyncio.sleep(1.0)
        return go

    async def pivot_state():
        g = await cmd("anim.functionEditor.get", {})
        v = json.loads(t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.plot\"]')"
                                "?.getAttribute('data-tt-value') ?? 'null'") or "null") or {}
        return {"channel": g.get("channel"), "keys": [k.get("frame") for k in v.get("keys") or []]}

    rows.append({"name": "Function editor › Pivot projection (the pivot path's Y)",
                 "spec": f"{spec_line('anim.functionEditor.open')}; 05 lines 829, 831; ruling F-104 item 1",
                 "action": ("none",), "custom": choose("functionEditor.pivotProjection", "Pivot Y"),
                 "expect": (lambda: ("anim.functionEditor.open", {}))(),
                 "sentMatch": one("anim.functionEditor.open", lambda q: q.get("channel") == "pivot.y"),
                 "label": None, "setup": pivot_shown(), "state": pivot_state,
                 "effect": lambda b, a, k: b["channel"] == "pivot.x" and a["channel"] == "pivot.y",
                 "disabled": None, "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    # F-104 item 2 (05 line 851): a real wheel turn over the plot zooms it about the pointer (the window's own view,
    # no command); View › Zoom In with the function editor focused steps its zoom.
    async def wheel_flow():
        box = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=\"functionEditor.plot\"]');"
                       " const b = e.getBoundingClientRect(); return {x: b.x + b.width / 2, y: b.y + b.height / 2}; })()")
        front()
        u32.SetCursorPos(*screen_of(box["x"], box["y"]))
        time.sleep(0.2)
        u32.mouse_event(0x0800, 0, 0, 120, 0)  # MOUSEEVENTF_WHEEL, one notch forward
        await asyncio.sleep(0.8)
        return "the real pointer over the plot's middle, one real wheel notch forward"

    rows.append({"name": "Function editor › the mouse wheel zooms the plot about the pointer",
                 "spec": "05 line 851; 01 line 371; ruling F-104 item 2", "action": ("none",), "custom": wheel_flow,
                 "expect": None, "sentMatch": lambda sent, before: sent == [], "label": None, "setup": editor_shown(9),
                 "state": plot_window,
                 "effect": lambda b, a, k: (a["frames"][1] - a["frames"][0]) < (b["frames"][1] - b["frames"][0]),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the wheel is the person's view of the plot, not a command", "family": "scene"})

    def editor_focused():
        async def go():
            await editor_shown(9)()
            await cmd("window.panel.set", {"panelId": "functionEditor", "visible": True, "focus": True})
            await asyncio.sleep(0.6)
        return go

    rows.append({"name": "View › Zoom In with the function editor focused zooms its plot",
                 "spec": f"{spec_line('anim.functionEditor.view.set')}; 05 line 851; 01 §6.5; ruling F-104 item 2",
                 "action": ("menu", ["View", "Zoom In"]),
                 "expect": ("anim.functionEditor.view.set", {}),
                 "sentMatch": one("anim.functionEditor.view.set",
                                  lambda q: (q.get("zoomX") or 0) > 1 and (q.get("zoomY") or 0) > 1),
                 "label": None, "setup": editor_focused(), "state": editor_full,
                 "effect": lambda b, a, k: a["view"] != b["view"], "disabled": None, "osOnly": True,
                 "mcpReason": "the menu acts on the panel the person focused; an agent names the editor's command",
                 "family": "scene"})

    # Ruling F-108 item 1 (C62B-R3-01; design note 10 §3): a selected key moved in time stays the editor's selected key,
    # its Frame and Value fields still shown for it. The review's two routes: a typed Frame on a projection's keyframe
    # (12 → 10), and a Shift timing drag of a rotation key.
    def fields_now():
        return t.cdp.js("(() => { const f = document.querySelector('[data-tt-id=\"functionEditor.frame\"]');"
                        " const v = document.querySelector('[data-tt-id=\"functionEditor.value\"]');"
                        " return {frame: f ? f.value : null, value: v ? v.value : null}; })()")

    async def moved_state():
        g = await cmd("anim.functionEditor.get", {})
        sel = await cmd("edit.selection.get", {"context": "functionEditor"})
        return {"selected": g.get("selectedFrames"), "ids": len(sel.get("ids") or []), **(fields_now() or {})}

    def keyframe12_selected():
        async def go():
            await projection_shown(select_control=False)()
            pts = (await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or []
            k12 = next((q.get("id") for q in pts if q.get("kind") == "key" and q.get("frame") == 12), None)
            await cmd("anim.path.point.select", {"pointIds": [k12], "moveCurrentFrame": False})
            await asyncio.sleep(0.8)
        return go

    rows.append({"name": "Function editor › a projection keyframe's typed Frame: the moved key keeps its fields",
                 "spec": f"{spec_line('anim.function.key.set')}; 05 lines 834, 858; ruling F-108 item 1",
                 "action": ("none",), "custom": seen("functionEditor.frame", typed_value("functionEditor.frame", "10")),
                 "expect": (lambda: ("anim.function.key.set", {}))(),
                 "sentMatch": one("anim.function.key.set", lambda q: q.get("frame") == 12 and q.get("newFrame") == 10),
                 "undoOf": "anim.function.key.set", "setup": keyframe12_selected(), "state": moved_state,
                 "effect": lambda b, a, k: (b["selected"] == [12] and a["selected"] == [10] and a["ids"] == 1
                                            and a["frame"] == "10" and a["value"] is not None),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the typed Frame is the person's real input; the kernel's rule has its own test "
                              "(c62b_key_moves)",
                 "family": "scene"})

    rows.append({"name": "Function editor › a Shift timing drag: the moved key keeps its fields",
                 "spec": f"{spec_line('anim.function.key.set')}; 05 lines 834, 849; ruling F-108 item 1",
                 "action": ("none",), "custom": plot_gesture(horizontal, ("shift",)),
                 "expect": (lambda: ("anim.function.key.set", {}))(),
                 "sentMatch": one("anim.function.key.set", lambda q: q.get("frame") == 9
                                  and isinstance(q.get("newFrame"), int) and 1 < q["newFrame"] < 9),
                 "undoOf": "anim.function.key.set", "setup": editor_shown(9), "state": moved_state,
                 "effect": lambda b, a, k: (b["selected"] == [9] and len(a["selected"] or []) == 1
                                            and 1 < a["selected"][0] < 9 and a["ids"] == 1
                                            and a["frame"] == str(int(a["selected"][0])) and a["value"] is not None),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the timing drag is the person's real input at the plot's pixels; the kernel's rule has "
                              "its own test (c62b_key_moves)",
                 "family": "scene"})

    # Ruling F-108 item 2 (C62B-R3-02; 01 lines 584-585): the View commands go to the surface the person last acted in,
    # whatever the page's focused element is. Each pair in both orders, by real presses, then View › Zoom In (and once
    # the Zoom In key, Ctrl+=): only the last-pressed surface zooms.
    def press_surface(ident, fx=0.08, fy=0.12):
        box = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                       " if (!e) return null; e.scrollIntoView({block: 'nearest'}); const b = e.getBoundingClientRect();"
                       " return {x: b.x, y: b.y, w: b.width, h: b.height, dpr: window.devicePixelRatio || 1}; })()"
                       % json.dumps(ident))
        if not box:
            raise RuntimeError(f"no {ident} on the page")
        pt = ((box["x"] + box["w"] * fx) * box["dpr"], (box["y"] + box["h"] * fy) * box["dpr"])
        times: dict = {}
        e6.os_drag(e2e.APP_PID["pid"], [pt, pt], 0.05, 0.05, times)
        if "error" in times:
            raise RuntimeError(times["error"])

    surface_ids = {"editor": "functionEditor.plot", "camera": "cameraView.canvas", "top": "topView.canvas",
                   "timeline": "timeline.zoomLabel"}
    surface_panels = {"editor": "functionEditor", "camera": "cameraView", "top": "topView", "timeline": "timeline"}
    shown_before: dict = {}

    async def panels_visible():
        listed = await cmd("window.panel.list", {})
        items = listed if isinstance(listed, list) else (listed.get("panels") or [])
        return {q.get("panelId"): q.get("visible") for q in items}

    def surfaces_shown():
        async def go():
            shown_before.clear()
            shown_before.update(await panels_visible())
            await editor_shown(9)()
            # The review's step 10: the kernel's focus left on the function editor (the condition F-104's routing read).
            await cmd("window.panel.set", {"panelId": "functionEditor", "visible": True, "focus": True})
            for view in ("cameraView", "topView"):
                await cmd("view.transform.reset", {"viewId": view})
            await cmd("timeline.view.set", {"zoomLevel": 3})
            await asyncio.sleep(1.0)
        return go

    async def zooms():
        ed = (await cmd("anim.functionEditor.get", {})).get("view") or {}
        cam = await cmd("view.transform.get", {"viewId": "cameraView"})
        top = await cmd("view.transform.get", {"viewId": "topView"})
        tl = await cmd("timeline.view.set", {})
        return {"editor": ed.get("zoomX"), "camera": cam.get("zoom"), "top": top.get("zoom"),
                "timeline": tl.get("zoomLevel")}

    async def show_surface(which):
        # Shown as a person would by its tab (a press outside every surface, so it sets nothing): a dock group shows one
        # tab at a time, and the editor, the views and the Timeline may share one.
        await cmd("window.panel.set", {"panelId": surface_panels[which], "visible": True})
        await asyncio.sleep(0.8)

    async def surfaces_restored():
        now = await panels_visible()
        for panel, was in shown_before.items():
            if panel in surface_panels.values() and now.get(panel) != was:
                await cmd("window.panel.set", {"panelId": panel, "visible": bool(was)})
        await asyncio.sleep(0.5)

    def pair_flow(first, second, by_key=False):
        async def flow():
            await show_surface(first)
            press_surface(surface_ids[first])
            await asyncio.sleep(0.4)
            await show_surface(second)
            press_surface(surface_ids[second])
            await asyncio.sleep(0.5)
            if by_key:
                front()
                key(0xBB, 0x11)  # Ctrl+= (View › Zoom In's key)
                how = "the Zoom In key (Ctrl+=)"
            else:
                key(0x1B)
                choose_menu(["View", "Zoom In"])
                how = "View › Zoom In"
            await asyncio.sleep(0.8)
            return f"a real press on the {first}, then on the {second}, then {how}"
        return flow

    def only_zoomed(which):
        def check(b, a, k):
            grew = {s_: (a[s_] or 0) > (b[s_] or 0) for s_ in ("editor", "camera", "top", "timeline")}
            return grew[which] and not any(v for s_, v in grew.items() if s_ != which)
        return check

    for first, second, by_key in (("editor", "camera", False), ("camera", "editor", False),
                                  ("editor", "timeline", False), ("top", "editor", False),
                                  ("editor", "camera", True)):
        how = "the Zoom In key" if by_key else "View › Zoom In"
        rows.append({"name": f"View › after the {first} then the {second} is pressed, {how} zooms the {second}",
                     "spec": "01 lines 584-585, 04 line 650, 05 line 851; ruling F-108 item 2",
                     "action": ("none",), "custom": pair_flow(first, second, by_key), "expect": None,
                     "sentMatch": lambda sent, before: any(c.get("command") in ("view.zoom.set", "timeline.view.set",
                                                                                 "anim.functionEditor.view.set")
                                                           for c in sent),
                     "label": None, "setup": surfaces_shown(), "state": zooms, "effect": only_zoomed(second),
                     "after": surfaces_restored, "disabled": None, "osOnly": True,
                     "mcpReason": "which surface the person pressed last is real input; an agent names the view "
                                  "(view.zoom.set {viewId}, timeline.view.set, anim.functionEditor.view.set)",
                     "family": "scene"})

    # F-106 item 3 (05 line 834; the reviewer's sequence, its frame change by the next-frame key): Sync on, a click on the
    # key at 9, the next frame (10), Sync off, a click on the key at 9 again: the selection, the editor's selected frame
    # and the values panel's Frame agree on 9.
    def frame_field():
        return t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.frame\"]')?.value ?? null")

    async def sync_sequence():
        t.click("functionEditor.syncFrame")
        await asyncio.sleep(0.5)
        await plot_gesture(on_key, (), "a real click")()
        await asyncio.sleep(0.5)
        front()
        key(0xBE)  # . : the next frame
        await asyncio.sleep(0.6)
        t.click("functionEditor.syncFrame")
        await asyncio.sleep(0.5)
        await plot_gesture(on_key, (), "a real click")()
        await asyncio.sleep(0.8)
        return "Sync on, a real click on the key at 9, the next-frame key, Sync off, a real click on the key at 9"

    async def one_state():
        g = await cmd("anim.functionEditor.get", {})
        sel = await cmd("edit.selection.get", {"context": "functionEditor"})
        return {"selected": g.get("selectedFrames"), "ids": len(sel.get("ids") or []), "field": frame_field()}

    rows.append({"name": "Function editor › after a Sync sequence the selection, the selected frame and the fields agree",
                 "spec": "05 lines 834-836; design note 10 §3; ruling F-106 item 3", "action": ("none",),
                 "custom": sync_sequence, "expect": None,
                 "sentMatch": lambda sent, before: sum(1 for c in sent if c.get("command") == "edit.selection.set") >= 2,
                 "label": None, "setup": editor_shown(9), "state": one_state,
                 "effect": lambda b, a, k: a["selected"] == [9] and a["ids"] == 1 and a["field"] == "9",
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the sequence is the person's real clicks and key; the kernel's rule has its own test",
                 "family": "scene"})

    # F-106 item 4 (05 line 858): a real click on a projection's keyframe point shows its Frame and Value fields at once.
    def key12_point(v):
        x, y = key_at(v, 12)
        return [(x, y), (x, y)]

    async def projection_fields():
        g = await cmd("anim.functionEditor.get", {})
        value = t.cdp.js("document.querySelector('[data-tt-id=\"functionEditor.value\"]')?.value ?? null")
        return {"selected": g.get("selectedFrames"), "frame": frame_field(), "value": value}

    rows.append({"name": "Function editor › a click on a projection's keyframe shows its Frame and Value fields",
                 "spec": "05 line 858; ruling F-106 item 4", "action": ("none",),
                 "custom": plot_gesture(key12_point, (), "a real click"),
                 "expect": (lambda: ("edit.selection.set", {}))(),
                 "sentMatch": one("edit.selection.set", lambda q: q.get("context") == "functionEditor"),
                 "label": None, "setup": projection_shown(select_control=False), "state": projection_fields,
                 "effect": lambda b, a, k: a["selected"] == [12] and a["frame"] == "12" and a["value"] is not None,
                 "disabled": None, "osOnly": True,
                 "mcpReason": "a click on the plot is the person's real input; an agent selects with edit.selection.set",
                 "family": "scene"})

    # F-106 item 1 (05 line 829): a camera with a static FOV lists no FOV; made dynamic, it does.
    def camera_editor():
        async def go():
            await fixture("peg")
            made = await cmd("anim.camera.create", {"name": "FovCam"})
            ctx["cam"] = made.get("cameraId")
            await cmd("anim.functionEditor.open", {"nodeId": ctx["cam"], "channel": "rotation"})
            await cmd("window.panel.set", {"panelId": "functionEditor", "visible": True})
            await asyncio.sleep(0.8)
        return go

    def picker_options():
        return t.cdp.js("[...(document.querySelector('[data-tt-id=\"functionEditor.channel\"]')?.options ?? [])]"
                        ".map(o => o.value)")

    async def make_dynamic():
        before = picker_options()
        await cmd("anim.camera.set", {"cameraId": ctx["cam"], "fovMode": "dynamic"})
        await asyncio.sleep(0.8)
        ctx["fovBefore"] = before
        return f"an agent's anim.camera.set fovMode dynamic (the picker before: {before})"

    async def fov_listed():
        return {"options": picker_options(), "before": ctx.get("fovBefore")}

    rows.append({"name": "Function editor › a camera's FOV is listed only while dynamic",
                 "spec": f"{spec_line('anim.function.list')}; 05 line 829; ruling F-106 item 1", "action": ("none",),
                 "custom": make_dynamic, "expect": None, "sentMatch": lambda sent, before: sent == [],
                 "expectSteps": [["Change Camera", "agent"]],
                 "setup": camera_editor(), "state": fov_listed,
                 "effect": lambda b, a, k: "fov" not in (a["before"] or []) and "fov" in (a["options"] or []),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the picker is the window's list; an agent reads anim.function.list", "family": "scene"})

    # F-105 item 2 (05 line 852): the Delete button removes the selected control point.
    rows.append({"name": "Function editor › Delete removes the selected control point",
                 "spec": f"{spec_line('anim.path.point.remove')}; 05 line 852; ruling F-105 item 2",
                 "action": ("none",), "custom": clicked_only("functionEditor.deleteKey"),
                 "expect": (lambda: ("anim.path.point.remove", {}))(),
                 "sentMatch": one("anim.path.point.remove", lambda q: q.get("pointIds") == [ctx["mp"]]),
                 "undoOf": "anim.path.point.remove", "setup": projection_shown(), "state": projection_state,
                 "effect": lambda b, a, k: "control" in b["kinds"] and "control" not in a["kinds"],
                 "disabled": None, "osOnly": True, "mcpReason": c62b_reason, "family": "scene"})

    # Ruling F-101 item 2 (05 line 449: "Click a motion point → select it (its properties are shown, §9.4)"): the
    # Properties panel on its Tool options page; a real Motion tool click on the path's middle keyframe in the Top view
    # selects it and brings the Motion point page forward.
    def top_view_summary():
        v = t.cdp.js("document.querySelector('[data-tt-id=\"topView.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'")
        try:
            return json.loads(v or "{}")
        except ValueError:
            return {}

    def motion_click_setup():
        async def go():
            await fixture("peg")
            pg = ctx["p"]
            # Near the view's middle: the docked Top view can be small (330 by 102 pixels in a 1280 by 800 window), and
            # a keyframe at z 0.5 fell below its canvas (and at z 2 below the screen).
            await cmd("anim.path.set", {"nodeId": pg, "points": [
                {"kind": "key", "frame": 1, "x": -0.6, "y": 0, "z": -0.1},
                {"kind": "key", "frame": 6, "x": 0, "y": 0, "z": 0.1},
                {"kind": "key", "frame": 12, "x": 0.6, "y": 0, "z": -0.1}]})
            await cmd("app.mode.set", {"mode": "staging"})
            await cmd("window.panel.set", {"panelId": "topView", "visible": True})
            await cmd("view.active.set", {"viewId": "topView"})
            await cmd("view.transform.reset", {"viewId": "topView"})
            await cmd("app.context.set", {"elementId": pg, "frame": 1})
            await cmd("edit.selection.set", {"context": "staging", "ids": [pg]})
            await cmd("edit.selection.set", {"context": "functionEditor", "ids": []})
            await cmd("anim.node.pathDisplay.set", {"nodeIds": [pg], "visible": True})
            await cmd("anim.tool.set", {"tool": "motion"})
            await cmd("window.panel.set", {"panelId": "properties", "visible": True})
            await asyncio.sleep(0.8)
            t.click("properties.page.toolOptions")
            await asyncio.sleep(0.6)
        return go

    async def motion_key_point():
        for _ in range(40):
            mine = next((q for q in top_view_summary().get("motionPoints") or []
                         if q.get("nodeId") == ctx["p"] and q.get("frame") == 6), None)
            if mine:
                x, y = mine["at"]
                ctx["topDiag"] = t.cdp.js(
                    "(() => { const c = document.querySelector('[data-tt-id=\\\"topView.canvas\\\"]'); if (!c) return null;"
                    " const b = c.getBoundingClientRect(); const e = document.elementFromPoint(b.x + %f, b.y + %f);"
                    " return {box: [b.x, b.y, b.width, b.height], at: [%f, %f], under: e ? (e.getAttribute('data-tt-id')"
                    " || e.tagName) : null, inner: [window.innerWidth, window.innerHeight]}; })()" % (x, y, x, y))
                return [(x, y), (x, y)]
            await asyncio.sleep(0.25)
        raise RuntimeError(f"the Top view shows no keyframe at 6: {top_view_summary().get('motionPoints')}")

    async def page_state():
        sel = await cmd("edit.selection.get", {"context": "functionEditor"})
        shown = t.cdp.js("document.querySelector('[data-tt-id=\"properties.page.motionPoint\"]')"
                         "?.getAttribute('aria-selected') ?? null")
        return {"selected": len(sel.get("ids") or []), "page": shown, "diag": ctx.get("topDiag")}

    async def motion_click_after():
        with contextlib.suppress(Exception):
            await cmd("anim.tool.set", {"tool": "select"})
        with contextlib.suppress(Exception):
            await cmd("app.mode.set", {"mode": "drawing"})

    rows.append({"name": "Top view › a Motion tool click on a motion point shows its Properties page",
                 "spec": f"05 line 449; {spec_line('anim.path.point.select')}; ruling F-101 item 2",
                 "action": ("gesture", "topView", "motion", motion_key_point, []),
                 "expect": ("anim.path.point.select", {}), "match": lambda prm, b: isinstance(prm.get("pointIds"), list),
                 "label": None, "setup": motion_click_setup(), "state": page_state,
                 "effect": lambda b, a, k: b["page"] != "true" and a["page"] == "true" and a["selected"] == 1,
                 "after": motion_click_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the page shown is the window's answer to the person's own click; an agent's selection "
                              "changes no page (F-101 item 2)"})

    async def point_cancelled():
        at = (await motion_key_point())[0]
        return await t.cancelled_gesture("topView", (24, 8), at)

    async def path_state():
        return {"points": json.dumps((await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or [], sort_keys=True)}

    rows.append({"name": "Top view › a motion point held, a secondary click: cancelled, nothing sent, no menu",
                 "spec": "05 §9.4; ruling G-46 item 5", "action": ("none",), "custom": point_cancelled, "expect": None,
                 "label": None, "setup": motion_click_setup(), "state": path_state,
                 "effect": lambda b, a, k: a == b, "after": motion_click_after, "disabled": None, "osOnly": True,
                 "family": "scene", "mcpReason": SECOND_REASON})

    # Ruling F-107 item 1 (SI-245; 05 lines 702, 457): two motion points selected by real clicks in the Top view (a click
    # on the keyframe at 6, a Shift-click on the one at 12), then the Tension slider: both change, one step; and Delete:
    # both removed.
    def top_click(frame, shift):
        mine = next((q for q in top_view_summary().get("motionPoints") or []
                     if q.get("nodeId") == ctx["p"] and q.get("frame") == frame), None)
        if not mine:
            raise RuntimeError(f"the Top view shows no keyframe at {frame}")
        x, y = mine["at"]
        box = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"topView.canvas\"]')"
                       ".getBoundingClientRect(); return {x: b.x, y: b.y, dpr: window.devicePixelRatio || 1}; })()")
        client = [((box["x"] + x) * box["dpr"], (box["y"] + y) * box["dpr"])] * 2
        if shift:
            u32.keybd_event(0x10, 0, 0, 0)
        times: dict = {}
        try:
            e6.os_drag(e2e.APP_PID["pid"], client, 0.05, 0.05, times)
        finally:
            if shift:
                u32.keybd_event(0x10, 0, 2, 0)
        if "error" in times:
            raise RuntimeError(times["error"])

    async def two_points_by_clicks(page=True):
        top_click(6, False)
        await asyncio.sleep(0.6)
        top_click(12, True)
        await asyncio.sleep(0.8)
        if page:
            t.click("properties.page.motionPoint")
            await asyncio.sleep(0.6)

    async def two_points_state():
        pts = (await cmd("anim.path.get", {"nodeId": ctx["p"]})).get("points") or []
        sel = await cmd("edit.selection.get", {"context": "functionEditor"})
        return {"tension": {q.get("frame"): q.get("tension") for q in pts if q.get("kind") == "key"},
                "count": len(pts), "selected": len(sel.get("ids") or [])}

    async def clicks_then_tension():
        await two_points_by_clicks()
        how = await slider_at("properties.motionPoint.tension", 0.8)()
        await asyncio.sleep(0.8)
        return f"a real click on the keyframe at 6, a real Shift-click on the one at 12, {how}"

    async def clicks_then_delete():
        # The focus stays with the Top view (its clicks), where Delete acts on the selected points.
        await two_points_by_clicks(page=False)
        front()
        key(0x2E)  # Delete
        await asyncio.sleep(0.8)
        return "a real click on the keyframe at 6, a real Shift-click on the one at 12, the real Delete key"

    rows.append({"name": "Top view › two motion points selected by clicks (the extend modifier): Tension changes both",
                 "spec": f"{spec_line('anim.path.point.set')}; 05 line 702, line 397; SI-245; ruling F-107 item 1",
                 "action": ("none",), "custom": clicks_then_tension, "expect": None,
                 "sentMatch": one("anim.path.point.set", lambda q: len(q.get("pointIds") or []) == 2
                                  and isinstance(q.get("tension"), (int, float))),
                 "undoOf": "anim.path.point.set", "setup": motion_click_setup(), "state": two_points_state,
                 "effect": lambda b, a, k: (a["selected"] == 2 and (a["tension"].get(6.0) or 0) > 0
                                            and (a["tension"].get(12.0) or 0) > 0),
                 "after": motion_click_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the clicks are the person's; an agent names the points in anim.path.point.select"})
    rows.append({"name": "Top view › two motion points selected by clicks: Delete removes both",
                 "spec": f"{spec_line('edit.delete')}; 05 line 457; SI-245; ruling F-107 item 1",
                 "action": ("none",), "custom": clicks_then_delete, "expect": None,
                 "sentMatch": lambda sent, before: [c.get("command") for c in sent] == ["edit.delete"],
                 "undoOf": "edit.delete", "setup": motion_click_setup(), "state": two_points_state,
                 "effect": lambda b, a, k: a["count"] == b["count"] - 2,
                 "after": motion_click_after, "disabled": None, "family": "scene", "osOnly": True,
                 "mcpReason": "the clicks and the key are the person's; an agent names the points"})

    # M6 C6.2b (05 §14.2; design note 10 §6): the Motion recording panel, shown with the options at their defaults (they
    # are kept per user, so each row starts from 05's defaults). The typed fields run in the OS form; the checkbox in
    # both.
    async def recording_defaults():
        await cmd("anim.record.options.set", {"captureSpeed": 1, "smoothness": 50, "autoExtendExposure": True})

    def recording_panel():
        async def go():
            await fixture("peg")
            await recording_defaults()
            await cmd("window.panel.set", {"panelId": "motionRecording", "visible": True})
            await asyncio.sleep(0.8)
        return go

    async def recording_state():
        return await cmd("anim.record.options.get", {})

    typed_reason = ("the field declares its current value, so the MCP form's declared reference sends it unchanged; an "
                    "agent names the new value in the command itself")
    for name, ident, text, member, value in (("Capture speed (typed)", "motionRecording.captureSpeed", "2.5",
                                              "captureSpeed", 2.5),
                                             ("Smoothness (typed)", "motionRecording.smoothness", "20", "smoothness", 20)):
        rows.append({"name": f"Motion recording › {name}", "spec": f"{spec_line('anim.record.options.set')}; 05 §14.2",
                     "action": ("none",), "custom": seen(ident, typed_value(ident, text)),
                     "expect": (lambda: ("anim.record.options.set", {}))(),
                     "sentMatch": (lambda m, v: one("anim.record.options.set", lambda q: q == {m: v}))(member, value),
                     "label": None, "setup": recording_panel(), "state": recording_state,
                     "effect": (lambda m, v: lambda b, a, k: a.get(m) == v and b.get(m) != v)(member, value),
                     "disabled": None, "osOnly": True, "mcpReason": typed_reason, "family": "scene"})
    rows.append({"name": "Motion recording › Extend exposures", "spec": f"{spec_line('anim.record.options.set')}; 05 §14.2",
                 "action": ("dom", "motionRecording.autoExtend"),
                 "expect": lambda b: ("anim.record.options.set", {"autoExtendExposure": not b.get("autoExtendExposure")}),
                 "label": None, "setup": recording_panel(), "state": recording_state, "toggle": True,
                 "effect": lambda b, a, k: a.get("autoExtendExposure") == (not b.get("autoExtendExposure")),
                 # A user setting: available without a project too (no `needs_project`), so no disabled check.
                 "disabled": None,
                 "shows": ("motionRecording.autoExtend", lambda n, a: n.get("checked") == a.get("autoExtendExposure"))})

    # M5 ruling E-82 item 7 (C52B-R1-02; 04 lines 862 to 863, 1250 to 1256): Previous / Next Element in Exposure Sheet
    # (Alt+Shift+, and Alt+Shift+.: `order: "xsheet"` whatever has the focus) and Previous / Next Element ([ and ]: the
    # order of the view the keyboard is in, completed by the key dispatch from the window's `focusedView` fact). The
    # sheet's columns are put in another order than the Timeline's rows, so the two orders give different neighbours.
    async def orders():
        cols = ((await run("xsheet.exposures.get", {"from": 1, "to": 1})).get("result") or {}).get("columns") or []
        rows_ = ((await run("timeline.rows.list", {"from": 1, "to": 24})).get("result") or {}).get("rows") or []
        return ([c.get("elementId") for c in cols if c.get("visible") is not False],
                [r.get("elementId") for r in rows_ if r.get("elementId")])

    async def apart():
        await cmd("element.order.set", {"order": "xsheet", "elementIds": [ctx["b"], bob, ctx["a"]]})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
        xs, tl = await orders()
        for name, order in (("xsheet", xs), ("timeline", tl)):
            i = order.index(bob) if bob in order else -1
            ctx[f"{name}.next"] = order[i + 1] if 0 <= i < len(order) - 1 else bob
            ctx[f"{name}.previous"] = order[i - 1] if i > 0 else bob
        await asyncio.sleep(0.4)

    async def current_el():
        return (await cmd("cell.selection.get", {})).get("currentElementId")

    VK = {",": 0xBC, ".": 0xBE, "[": 0xDB, "]": 0xDD}
    for direction, mark in (("previous", ","), ("next", ".")):
        rows.append({"name": f"Exposure Sheet › {direction.title()} Element in Exposure Sheet (Alt+Shift+{mark})",
                     "spec": f"{spec_line('element.current.move')}; 04 line 863; ruling E-82 item 7",
                     "action": ("key", VK[mark], f"Alt+Shift+{mark}", "drawingView", (0x12, 0x10)),
                     "expect": ("element.current.move", {"direction": direction, "order": "xsheet"}), "label": None,
                     "setup": setup("three", apart), "state": current_el,
                     "effect": (lambda d: lambda b, a, k: a == ctx[f"xsheet.{d}"] and a != b)(direction),
                     "disabled": None})

    def focused_key(view_id, mark):
        async def flow():
            # The view shown (the Timeline beside the sheet), the focus put in it (the window reports it,
            # `focusedView`), then the real key.
            if view_id.startswith("timeline"):
                await cmd("window.panel.set", {"panelId": "timeline", "visible": True})
            await shown(view_id)
            await asyncio.sleep(0.6)
            t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.focus()" % json.dumps(view_id))
            await asyncio.sleep(0.4)
            front()
            key(VK[mark])
            await asyncio.sleep(0.6)
            return f"the focus in {view_id}, the real key {mark}"
        return flow

    focus_reason = ("the keyboard focus inside the Timeline or the Exposure Sheet is the window's own and no MCP input "
                    "moves it; the key dispatch's completion from the reported focus is crates/executor/tests/"
                    "c52b_focus_order.rs, run by CI")
    for view_name, view_id in (("Timeline", "timeline.tracks"), ("Exposure Sheet", "xsheet")):
        order = "timeline" if view_name == "Timeline" else "xsheet"
        for direction, mark in (("previous", "["), ("next", "]")):
            rows.append({"name": f"{view_name} focused › {direction.title()} Element ({mark})",
                         "spec": f"{spec_line('element.current.move')}; 04 line 862; ruling E-82 item 7",
                         "action": ("none",), "custom": focused_key(view_id, mark),
                         "expect": ("element.current.move", {"direction": direction, "order": order}), "label": None,
                         "setup": setup("three", apart), "state": current_el,
                         "effect": (lambda o, d: lambda b, a, k: a == ctx[f"{o}.{d}"])(order, direction),
                         "disabled": None, "osOnly": True, "mcpReason": focus_reason})

    async def last_row_cleanup():
        await bob_alone()
    rows[-1]["after"] = last_row_cleanup

    # M5 ruling E-81: every row defined here is the sheet's family, so it runs in the sheet's CI job; M6 ruling F-8:
    # the Element page's transform rows are the scene views' family (`scene gui`).
    for r in rows:
        r.setdefault("family", "xsheet")
    # The undo step each command makes: its label as the kernel declares it (as the Timeline's rows).
    labels: dict = {}
    for r in rows:
        command = r.pop("undoOf", None)
        if command is not None:
            if command not in labels:
                d = await e2e.call(t.s, "describe_command", {"id": command})
                labels[command] = (d.get("result") or d).get("undoLabel")
            r["label"] = labels[command]
    return rows


async def timeline_rows(t: Table, bob: str) -> list:
    """Every commanded control of the Timeline panel and the main toolbar's playback items (M5 C5.1b): the layer list's
    toolbar and row controls (both forms), and each command item of the row, cell and ruler context menus (a real
    secondary click on the row, the cell or the ruler, then a real click on the item: the OS form). The dialog items are
    the D-44 rows' (scripts/c43-d44-flows.py `timeline_rows`). Each row starts from Bob alone with the row's own
    elements (TlA, TlP, ...), and the last row leaves Bob alone again."""
    rows: list = []
    cmd = t.cmd
    ctx: dict = {}
    mcp = isinstance(t, McpTable)
    default_zoom = TL_LAYOUT.get("defaultZoomLevel", 0)

    async def run(n, p):  # a step tolerated when it has nothing to do
        return await e2e.run_cmd(t.s, n, p)

    async def elements():
        return (await cmd("element.list", {})).get("elements") or []

    async def shown(ident, timeout=20.0):
        # A wait for a state (D-45); 20 s as the table's other tree waits (a CI runner once needed more than 10 s for
        # the row to reach the window's tree, run 45285128916). The panel is asked for again halfway.
        start = time.monotonic()
        asked_again = False
        while time.monotonic() - start < timeout:
            if not asked_again and time.monotonic() - start > timeout / 2:
                asked_again = True
                await run("window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})
            if mcp:
                if McpTable.node(await t.tree(), ident) is not None:
                    return True
            elif t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % json.dumps(ident)):
                return True
            await asyncio.sleep(0.2)
        raise RuntimeError(f"the Timeline does not show {ident}")

    async def create(type_, name, **extra):
        res = await cmd("element.create", {"type": type_, "name": name, **extra})
        return (res.get("elementIds") or [None])[0]

    async def bob_alone():
        # One at a time: the scene's last camera is not deletable (01 §3), and one refusal would refuse a batch. A
        # deleted element's children move to its level (an effect's sprite drawing, a peg's children): again until
        # none is left.
        for _ in range(6):
            top = [e["id"] for e in await elements() if e["id"] != bob and not e.get("parentId") and e.get("type") != "camera"]
            if not top:
                break
            for i in top:
                await run("element.delete", {"elementIds": [i]})
        cameras = [e["id"] for e in await elements() if e.get("type") == "camera"]
        for c in cameras[1:]:
            await run("element.delete", {"elementIds": [c]})
        left = [e.get("name") for e in await elements() if e["id"] != bob and e.get("type") not in ("camera",)
                and not e.get("parentId")]
        if left:
            raise RuntimeError(f"the Timeline rows' elements were not removed: {left}")
        await run("element.parent.remove", {"elementIds": [bob]})
        await run("element.visibility.set", {"elementIds": [bob], "scope": "scene", "visible": True})
        await run("element.lock.set", {"elementIds": [bob], "locked": False})
        await run("element.colour.set", {"elementIds": [bob], "marker": "", "background": ""})
        await run("element.solo.set", {"enabled": False})
        await run("playback.stop", {})
        await run("playback.loop.set", {"enabled": False})
        await run("timeline.playbackRange.set", {"mode": "auto"})
        await run("timeline.effectParameterRows.set", {"visible": True})
        await run("timeline.view.set", {"zoomLevel": default_zoom, "firstFrame": 1})
        await run("edit.selection.set", {"context": "timeline", "ids": []})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})

    async def fixture(kind):
        """The row's elements: `a` TlA (a drawing exposed on 1-12); `three` TlA between Bob and TlB; `hier` TlP (a peg)
        with TlC1 and TlC2; `next` TlA directly above TlP; `skeleton` TlS; `annotation` TlA and TlN (an annotation);
        `effect` TlE (a clipping, whose mask is an effect-parameter row)."""
        await bob_alone()
        ctx.clear()
        if kind in ("a", "three", "annotation"):
            ctx["a"] = await create("drawing", "TlA")
            await cmd("element.drawing.create", {"elementId": ctx["a"], "name": "1", "exposeFrom": 1, "exposeTo": 12})
        if kind == "three":
            ctx["b"] = await create("drawing", "TlB")
            order = [e["id"] for e in await elements() if not e.get("parentId")]
            rest = [i for i in order if i != ctx["a"]]
            await cmd("element.order.set", {"order": "timeline", "elementIds": [rest[0], ctx["a"], *rest[1:]]})
        if kind in ("hier", "next"):
            ctx["p"] = await create("peg", "TlP")
        if kind == "hier":
            ctx["c1"] = await create("drawing", "TlC1", parentId=ctx["p"])
            ctx["c2"] = await create("drawing", "TlC2", parentId=ctx["p"])
            kids = [e["id"] for e in await elements() if e.get("parentId") == ctx["p"]]
            ctx["first"], ctx["second"] = kids[0], kids[1]
        if kind == "next":
            ctx["a"] = await create("drawing", "TlA", above=ctx["p"])
        if kind == "skeleton":
            ctx["s"] = await create("skeleton", "TlS")
        if kind == "annotation":
            ctx["n"] = await create("annotation", "TlN")
        if kind == "effect":
            ctx["e"] = await create("clipping", "TlE")
        await cmd("window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})

    def setup(kind, target, *steps):
        async def go():
            await fixture(kind)
            for s in steps:
                await s()
            await shown(f"timeline.row.{ctx[target]}")
            await asyncio.sleep(0.5)
        return go

    def select(key):
        async def go():
            await cmd("element.select", {"elementIds": [ctx[key]]})
        return go

    def hide(*keys):
        async def go():
            for k in keys:
                await cmd("element.visibility.set", {"elementIds": [bob if k == "bob" else ctx[k]], "scope": "scene",
                                                     "visible": False})
        return go

    async def state():
        els = []
        for e in await elements():
            g = await cmd("element.get", {"elementId": e["id"]})
            els.append({"type": g.get("elementType"),
                        **{k: g.get(k) for k in ("id", "name", "parentId", "timelineIndex", "visibleInScene", "locked",
                                                 "collapsed", "markerColour", "backgroundColour", "annotation")}})
        sel = await cmd("edit.selection.get", {"context": "timeline"})
        clip = (await run("edit.clipboard.get", {})).get("result") or {}
        listed = (await run("timeline.rows.list", {"from": 1, "to": 24})).get("result") or {}
        view = (await run("timeline.view.set", {})).get("result") or {}
        play = await cmd("playback.state.get", {})
        cells = ""
        if ctx.get("a"):
            got = (await run("xsheet.exposures.get", {"elementIds": [ctx["a"]], "from": 1, "to": 24})).get("result")
            cells = json.dumps(got, sort_keys=True)[:3000]
        # E-2 (b): each row's keys (frame, segment after), and the peg's path (Constant Z per motion keyframe).
        keys = {r["elementId"]: [(k.get("frame"), k.get("segmentAfter")) for k in r.get("keyframes") or []]
                for r in listed.get("rows") or []}
        path = ""
        velocity = ""
        if ctx.get("p"):
            path = json.dumps((await run("anim.path.get", {"nodeId": ctx["p"]})).get("result"), sort_keys=True)
            velocity = json.dumps((await run("anim.function.get", {"nodeId": ctx["p"], "channel": "velocity"})).get(
                "result"), sort_keys=True)
        return {"els": els, "sel": sorted(i for i in sel.get("ids") or [] if str(i).startswith("el_")),
                "clip": json.dumps(clip, sort_keys=True)[:3000], "range": await cmd("timeline.playbackRange.get", {}),
                "rows": len(listed.get("rows") or []), "zoom": view.get("zoomLevel"), "first": view.get("firstFrame"),
                "playing": play.get("playing"), "frame": play.get("frame"), "cells": cells, "keys": keys,
                "path": path, "velocity": velocity}

    def el(s, key):
        want = bob if key == "bob" else ctx.get(key)
        return next((e for e in s["els"] if e["id"] == want), None)

    def new_of(b, a, type_=None):
        old = {e["id"] for e in b["els"]}
        return [e for e in a["els"] if e["id"] not in old and (type_ is None or e["type"] == type_)]

    def others(s, key):
        return [e for e in s["els"] if e["id"] != ctx[key] and e["type"] != "effectParameter"]

    def menu_row(menu, item, label, command, params, kind, target, effect, *steps, point=None, step=None):
        surface = {"row": lambda: f"timeline.row.{ctx[target]}", "cell": lambda: "timeline.tracks",
                   "ruler": lambda: "timeline.ruler"}[menu]
        where = {"cell": lambda: {"x_of": "timeline.tracks", "x": 40, "y_of": f"timeline.row.{ctx[target]}"},
                 "ruler": lambda: {"x_of": "timeline.ruler", "x": 60, "y_of": "timeline.ruler"}}.get(menu, lambda: None)
        rows.append({"name": f"Timeline {menu} menu › {label}",
                     "spec": f"{spec_line(command)}; 04 lines 704-706; 09 line 85",
                     "action": lambda: ("context", surface(), f"timeline.{menu}Menu.timeline.{menu}.{item}", where()),
                     "expect": lambda b: (command, params() if callable(params) else params),
                     **({"label": step} if step else {"undoOf": command}), "setup": setup(kind, target, *steps),
                     "state": state, "effect": effect, "disabled": None,
                     **({"match": point} if point else {})})

    ids = lambda key: (lambda: {"elementIds": [ctx[key]]})  # noqa: E731

    # The row menu (04 line 704): Add, the edit items, Arrange, Collapse, Select, Attach and Detach, Visibility,
    # Default Colour, the effect-parameter display, Set as Annotation, Lock, Clone and Duplicate, Peg Reset.
    for type_, label in (("drawing", "Drawing"), ("annotation", "Annotation"), ("image", "Image"), ("sound", "Sound"),
                         ("media", "Media"), ("peg", "Peg"), ("camera", "Camera"), ("skeleton", "Skeleton"),
                         ("colourTransform", "Colour Transform"), ("clipping", "Clipping"),
                         ("dropShadow", "Drop Shadow"), ("blur", "Blur"), ("shake", "Shake"),
                         # M7 C7.3b.
                         ("particleNature", "Particle Nature"), ("particleImpact", "Particle Impact")):
        menu_row("row", f"add.{type_}", f"Add {label}", "element.create",
                 (lambda ty: lambda: {"type": ty, "above": ctx["a"]})(type_), "a", "a",
                 (lambda ty: lambda b, a, k: len(new_of(b, a, ty)) == 1)(type_))
    menu_row("row", "addParentPeg", "Add Parent Peg", "element.parentPeg.create", ids("a"), "a", "a",
             lambda b, a, k: any(e["id"] == el(a, "a")["parentId"] and e["type"] == "peg" for e in new_of(b, a)))
    menu_row("row", "cut", "Cut", "edit.cut", {"context": "timeline"}, "a", "a",
             lambda b, a, k: el(a, "a") is None and a["clip"] != b["clip"], select("a"))
    async def cells_on_clipboard():
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 2, "to": 3})
        await cmd("edit.copy", {"context": "timeline"})
    menu_row("row", "copy", "Copy", "edit.copy", {"context": "timeline"}, "a", "a",
             lambda b, a, k: el(a, "a") is not None and a["clip"] != b["clip"], cells_on_clipboard, select("a"))

    async def copied_a():
        await cmd("element.select", {"elementIds": [ctx["a"]]})
        await cmd("edit.copy", {"context": "timeline"})
    menu_row("row", "paste", "Paste", "edit.paste", {"context": "timeline"}, "a", "a",
             lambda b, a, k: len(new_of(b, a)) >= 1, copied_a)
    menu_row("row", "delete", "Delete", "element.delete", ids("a"), "a", "a", lambda b, a, k: el(a, "a") is None)
    for to, label in (("front", "Bring to Front"), ("forward", "Bring Forward"), ("backward", "Send Backward"),
                      ("back", "Send to Back")):
        menu_row("row", f"arrange.{to}", label, "element.order.move",
                 (lambda to_: lambda: {"elementIds": [ctx["a"]], "to": to_, "order": "timeline"})(to), "three", "a",
                 lambda b, a, k: el(a, "a")["timelineIndex"] != el(b, "a")["timelineIndex"])
    menu_row("row", "collapse", "Collapse", "element.collapsed.set",
             lambda: {"elementIds": [ctx["p"]], "collapsed": True}, "hier", "p",
             lambda b, a, k: el(b, "p")["collapsed"] is False and el(a, "p")["collapsed"] is True)
    for rel, label, target, want in (("parent", "Select Parent", "c1", ["p"]),
                                     ("children", "Select Children", "p", ["p", "c1", "c2"]),
                                     ("firstChild", "Select Child", "p", ["first"]),
                                     ("previousSibling", "Select Previous Sibling", "second", ["first"]),
                                     ("nextSibling", "Select Next Sibling", "first", ["second"]),
                                     ("skeletonRoot", "Select Skeleton Root", "s", ["s"])):
        menu_row("row", f"select.{rel}", label, "element.hierarchy.select",
                 (lambda r, tg: lambda: {"relation": r, "elementId": ctx[tg]})(rel, target),
                 "skeleton" if rel == "skeletonRoot" else "hier", target,
                 (lambda w: lambda b, a, k: a["sel"] == sorted(ctx[x] for x in w))(want))
    menu_row("row", "attachNext", "Attach to Next Object", "element.parent.set",
             lambda: {"elementIds": [ctx["a"]], "parentId": ctx["p"]}, "next", "a",
             lambda b, a, k: el(a, "a")["parentId"] == ctx["p"])
    menu_row("row", "detach", "Detach from Parent", "element.parent.remove", ids("c1"), "hier", "c1",
             lambda b, a, k: el(b, "c1")["parentId"] == ctx["p"] and el(a, "c1")["parentId"] is None)
    vis = lambda s, key: el(s, key)["visibleInScene"]  # noqa: E731
    menu_row("row", "showHide", "Hide", "element.visibility.set",
             lambda: {"elementIds": [ctx["a"]], "scope": "scene", "visible": False}, "a", "a",
             lambda b, a, k: vis(b, "a") and not vis(a, "a"))
    menu_row("row", "showAll", "Show All", "element.visibility.set", {"scope": "scene", "visible": True, "apply": "all"},
             "a", "a", lambda b, a, k: not vis(b, "bob") and all(e["visibleInScene"] for e in a["els"]), hide("bob"))
    menu_row("row", "hideOthers", "Hide All Others", "element.visibility.set",
             lambda: {"elementIds": [ctx["a"]], "scope": "scene", "visible": False, "apply": "others"}, "a", "a",
             lambda b, a, k: vis(a, "a") and not any(e["visibleInScene"] for e in others(a, "a")))
    menu_row("row", "showOthers", "Show All Others", "element.visibility.set",
             lambda: {"elementIds": [ctx["a"]], "scope": "scene", "visible": True, "apply": "others"}, "a", "a",
             lambda b, a, k: not vis(b, "bob") and vis(a, "bob"), hide("bob"))
    menu_row("row", "hideAll", "Hide All", "element.visibility.set", {"scope": "scene", "visible": False, "apply": "all"},
             "a", "a", lambda b, a, k: not any(e["visibleInScene"] for e in a["els"] if e["type"] != "effectParameter"))
    menu_row("row", "showAnnotations", "Show All Annotation Elements", "element.visibility.set",
             {"scope": "scene", "visible": True, "apply": "all", "types": ["annotation"]}, "annotation", "a",
             lambda b, a, k: not vis(b, "n") and vis(a, "n"), hide("n"))
    menu_row("row", "hideAnnotations", "Hide All Annotation Elements", "element.visibility.set",
             {"scope": "scene", "visible": False, "apply": "all", "types": ["annotation"]}, "annotation", "a",
             lambda b, a, k: vis(b, "n") and not vis(a, "n") and vis(a, "a"))

    async def coloured():
        await cmd("element.colour.set", {"elementIds": [ctx["a"]], "marker": "#FF0000", "background": "#00FF00"})
    menu_row("row", "defaultColour", "Default Colour", "element.colour.set",
             lambda: {"elementIds": [ctx["a"]], "marker": "", "background": ""}, "a", "a",
             lambda b, a, k: el(b, "a")["markerColour"] and not el(a, "a")["markerColour"]
             and not el(a, "a")["backgroundColour"], coloured)

    async def parameters_hidden():
        await cmd("timeline.effectParameterRows.set", {"visible": False})
    menu_row("row", "showAllParameters", "Show All Effect Parameters", "timeline.effectParameterRows.set",
             {"visible": True}, "effect", "e", lambda b, a, k: a["rows"] > b["rows"], parameters_hidden)
    menu_row("row", "hideAllParameters", "Hide All Effect Parameters", "timeline.effectParameterRows.set",
             {"visible": False}, "effect", "e", lambda b, a, k: a["rows"] < b["rows"])
    menu_row("row", "annotation", "Set as Annotation", "element.annotation.set",
             lambda: {"elementId": ctx["a"], "annotation": True}, "a", "a",
             lambda b, a, k: el(a, "a")["type"] == "annotation" or el(a, "a")["annotation"] is True)
    locked = lambda s, key: el(s, key)["locked"]  # noqa: E731
    menu_row("row", "lock", "Lock", "element.lock.set", lambda: {"elementIds": [ctx["a"]], "locked": True}, "a", "a",
             lambda b, a, k: not locked(b, "a") and locked(a, "a"))
    menu_row("row", "lockOthers", "Lock All Others", "element.lock.set",
             lambda: {"elementIds": [ctx["a"]], "locked": True, "apply": "others"}, "a", "a",
             lambda b, a, k: not locked(a, "a") and locked(a, "bob"))
    menu_row("row", "lockAll", "Lock All", "element.lock.set", {"locked": True, "apply": "all"}, "a", "a",
             lambda b, a, k: locked(a, "a") and locked(a, "bob"))

    async def all_locked():
        await cmd("element.lock.set", {"locked": True, "apply": "all"})
    menu_row("row", "unlockAll", "Unlock All", "element.lock.set", {"locked": False, "apply": "all"}, "a", "a",
             lambda b, a, k: locked(b, "a") and not locked(a, "a") and not locked(a, "bob"), all_locked,
             step="Unlock Elements")
    menu_row("row", "clone", "Clone", "element.clone", lambda: {"elementId": ctx["a"]}, "a", "a",
             lambda b, a, k: len(new_of(b, a)) == 1)
    menu_row("row", "duplicate", "Duplicate", "element.duplicate", ids("a"), "a", "a",
             lambda b, a, k: len(new_of(b, a)) == 1)

    # The cell menu (04 line 705): the edit items on the cells selected in TlA's track (frames 2-3).
    async def cells_selected():
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 2, "to": 3})

    async def cells_copied():
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 2, "to": 3})
        await cmd("edit.copy", {"context": "timeline"})
        # Pasted at the current frame: 15, past TlA's exposure (1-12), so the paste changes the track.
        await cmd("app.context.set", {"elementId": ctx["a"], "frame": 15})
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 15, "to": 15})

    async def element_on_clipboard_then_cells():
        await cmd("element.select", {"elementIds": [ctx["a"]]})
        await cmd("edit.copy", {"context": "timeline"})
        await cells_selected()
    cells_changed = lambda b, a, k: a["cells"] != b["cells"]  # noqa: E731
    menu_row("cell", "cut", "Cut", "edit.cut", {"context": "timeline"}, "a", "a",
             lambda b, a, k: cells_changed(b, a, k) and a["clip"] != b["clip"], cells_selected)
    menu_row("cell", "copy", "Copy", "edit.copy", {"context": "timeline"}, "a", "a",
             lambda b, a, k: a["clip"] != b["clip"] and a["cells"] == b["cells"], element_on_clipboard_then_cells)
    menu_row("cell", "paste", "Paste", "edit.paste", {"context": "timeline"}, "a", "a", cells_changed, cells_copied)
    # Ruling E-80: Paste as New Drawings at the clicked cell (the window's frame: a predicate on the parameters).
    async def cells_on_clipboard():
        await cmd("cell.select", {"elementIds": [ctx["a"]], "from": 2, "to": 3})
        await cmd("edit.copy", {"context": "timeline"})
    menu_row("cell", "pasteNewDrawings", "Paste as New Drawings", "cell.clipboard.apply",
             {"elementId": "TlA", "frame": "the clicked frame", "mode": "newDrawings"}, "a", "a", cells_changed,
             cells_on_clipboard,
             point=lambda prm, b: (prm.get("elementId") == ctx["a"] and isinstance(prm.get("frame"), int)
                                   and prm.get("mode") == "newDrawings"))
    menu_row("cell", "delete", "Delete", "edit.delete", {"context": "timeline"}, "a", "a", cells_changed,
             cells_selected)

    # M5 C5.2b (ruling E-2 a): the C5.2 cell commands, enabled in the Timeline's cell context, on TlA at the clicked
    # frame (40 pixels in; the frame is the window's, so the parameters are a predicate). The dialog items are the D-44
    # rows' (scripts/c43-d44-flows.py `xsheet_rows`: one dialog component in both views).
    def at_cells(extra):
        return lambda prm, b: (prm.get("elementIds") == [ctx["a"]] and isinstance(prm.get("from"), int)
                               and prm.get("from") == prm.get("to") and 1 <= prm["from"] <= 12
                               and all(prm.get(k) == v for k, v in extra.items()))

    def at_frame(prm, b):
        return prm.get("elementIds") == [ctx["a"]] and isinstance(prm.get("frame"), int) and 1 <= prm["frame"] <= 24

    async def blank_first_twelve():
        # TlA's exposure moved to frames 13-24: the clicked cell is blank (13.8: Delete Blank Cell on a blank cell).
        await cmd("cell.blank.add", {"elementIds": [ctx["a"]], "frame": 1, "count": 12})

    for item, label, command, extra in (
        ("addExposure", "Add Exposure", "cell.exposure.add", {}),
        ("removeExposure", "Remove Exposure", "cell.exposure.remove", {}),
        ("exposure1", "Set Exposure to 1", "cell.exposure.set", {"length": 1}),
        ("exposure2", "Set Exposure to 2", "cell.exposure.set", {"length": 2}),
        ("exposure3", "Set Exposure to 3", "cell.exposure.set", {"length": 3}),
    ):
        menu_row("cell", item, label, command, {"elementIds": ["TlA"], "from": "the clicked frame", **extra}, "a",
                 "a", cells_changed, point=at_cells(extra))
    menu_row("cell", "insertBlank", "Insert Blank Cell", "cell.blank.add",
             {"elementIds": ["TlA"], "frame": "the clicked frame"}, "a", "a", cells_changed, point=at_frame)
    menu_row("cell", "deleteBlank", "Delete Blank Cell", "cell.blank.remove",
             {"elementIds": ["TlA"], "frame": "the clicked frame"}, "a", "a", cells_changed, blank_first_twelve,
             point=at_frame)
    menu_row("cell", "duplicateDrawing", "Duplicate Drawing", "cell.drawing.duplicate",
             {"elementId": "TlA", "from": "the clicked frame"}, "a", "a", cells_changed,
             point=lambda prm, b: (prm.get("elementId") == ctx["a"] and isinstance(prm.get("from"), int)
                                   and prm.get("from") == prm.get("to")))

    # Rulings E-2 (b), E-47: the cell menu's keyframe items (05 §10) on TlA at the clicked frame (40 pixels in: the
    # frame is the window's, so the parameters are a predicate), and the row menu's Remove All Keyframes and Toggle
    # Constant Z on TlP.
    def keyed(key, frames, constant=False):
        async def go():
            for f in frames:
                await cmd("anim.key.add", {"nodeIds": [ctx[key]], "frame": f})
            if constant:
                for f in frames[:-1]:
                    await cmd("anim.segment.set", {"nodeIds": [ctx[key]], "frame": f, "constant": True})
        return go

    def key_count(s, key):
        return len(s["keys"].get(ctx[key]) or [])

    def segments(s, key, kind):
        return sum(1 for _, seg in s["keys"].get(ctx[key]) or [] if seg == kind)

    def at_click(extra):
        return lambda prm, b: (prm.get("nodeIds") == [ctx["a"]] and isinstance(prm.get("frame"), int)
                               and 1 <= prm["frame"] <= 12 and all(prm.get(k) == v for k, v in extra.items()))

    menu_row("cell", "addKey", "Add Keyframe", "anim.key.add", {"nodeIds": ["TlA"], "frame": "the clicked frame"},
             "a", "a", lambda b, a, k: key_count(a, "a") == key_count(b, "a") + 1, point=at_click({}))
    menu_row("cell", "removeKey", "Remove Keyframe", "anim.key.remove",
             {"nodeIds": ["TlA"], "frame": "the clicked frame"}, "a", "a",
             lambda b, a, k: key_count(a, "a") == key_count(b, "a") - 1, keyed("a", list(range(1, 13))),
             point=at_click({}))
    menu_row("cell", "constant", "Set Constant Segment", "anim.segment.set",
             {"nodeIds": ["TlA"], "frame": "the clicked frame", "constant": True}, "a", "a",
             lambda b, a, k: segments(a, "a", "constant") > segments(b, "a", "constant"),
             keyed("a", [1, 12]), point=at_click({"constant": True}))
    menu_row("cell", "nonConstant", "Set Non-Constant Segment", "anim.segment.set",
             {"nodeIds": ["TlA"], "frame": "the clicked frame", "constant": False}, "a", "a",
             lambda b, a, k: segments(a, "a", "constant") < segments(b, "a", "constant"),
             keyed("a", [1, 12], constant=True), point=at_click({"constant": False}))
    # Uniform Left / Right on TlP's cells (the clicked frame, 3, lies in the segment from key 1 to key 6): a path with an
    # uneven speed in that segment, so making it uniform changes the node's timing.
    async def uneven_path():
        await cmd("anim.path.set", {"nodeId": ctx["p"], "points": [
            {"kind": "key", "frame": 1, "x": 0, "y": 0, "z": 0}, {"kind": "key", "frame": 6, "x": 1, "y": 0, "z": 0},
            {"kind": "key", "frame": 12, "x": 10, "y": 0, "z": 0}]})
        # A velocity key inside the first segment (the speed uneven there): Uniform removes it (05 §10.6). A fresh path's
        # speed is already uniform, and Uniform then changes nothing (the first run of these rows).
        await cmd("anim.function.key.add", {"nodeId": ctx["p"], "channel": "velocity", "frame": 3, "value": 0.9})
    for item, label, side in (("uniformLeft", "Uniform Left", "left"), ("uniformRight", "Uniform Right", "right")):
        menu_row("cell", item, label, "anim.segment.uniform.apply",
                 {"nodeId": "TlP", "frame": "the clicked frame", "side": side}, "next", "p",
                 lambda b, a, k: a["velocity"] != b["velocity"], uneven_path,
                 point=(lambda sd: lambda prm, b: (prm.get("nodeId") == ctx["p"] and prm.get("side") == sd
                                                   and isinstance(prm.get("frame"), int)
                                                   and 1 <= prm["frame"] <= 12))(side))

    menu_row("row", "removeKeys", "Remove All Keyframes", "anim.key.remove",
             lambda: {"nodeIds": [ctx["p"]], "all": True}, "next", "p",
             lambda b, a, k: key_count(b, "p") == 2 and key_count(a, "p") == 0, keyed("p", [1, 5]))
    menu_row("row", "constantZ", "Toggle Constant Z", "anim.path.lockDepth.set",
             lambda: {"nodeId": ctx["p"], "frame": 1, "enabled": True}, "next", "p",
             lambda b, a, k: '"lockDepth": true' in a["path"] and '"lockDepth": true' not in b["path"],
             keyed("p", [1, 5]))
    # M6 C6.2b step 4 (design note 10 §5; SI-243): Add Default Keyframe, 05's Add keyframe on the row's node at the
    # current frame (the row context) or at the clicked frame (the cell context). From no key, one key more.
    menu_row("row", "addDefaultKey", "Add Default Keyframe", "anim.key.add",
             lambda: {"nodeIds": [ctx["p"]], "frame": "the current frame"}, "next", "p",
             lambda b, a, k: key_count(a, "p") == key_count(b, "p") + 1,
             point=lambda prm, b: prm.get("nodeIds") == [ctx["p"]] and isinstance(prm.get("frame"), int))
    menu_row("cell", "addDefaultKey", "Add Default Keyframe", "anim.key.add",
             {"nodeIds": ["TlA"], "frame": "the clicked frame"}, "a", "a",
             lambda b, a, k: key_count(a, "a") == key_count(b, "a") + 1, point=at_click({}))

    # M6 C6.2b step 6 (design note 10 §7): a peg's keys in the cell menu, on TlP at the clicked frame (no cell selection:
    # the span is the clicked frame). Copy Keys puts the key on the clipboard; Cut Keys removes it; Paste Keys pastes
    # the key copied from frame 1 at the clicked frame. Copy and Cut start with the whole range on the clipboard, so the
    # one frame's copy changes it (the first run: an earlier row's copy of the same frame left an equal summary).
    peg_channels = ["position", "velocity", "pivot", "rotation", "scale", "skew"]

    async def peg_keyed_whole_copied():
        await keyed("p", list(range(1, 13)))()
        await cmd("anim.channel.copy", {"nodeId": ctx["p"], "channels": peg_channels, "from": 1, "to": 12})

    def on_peg(**extra):
        return lambda prm, b: (all(prm.get(k) == v() if callable(v) else prm.get(k) == v for k, v in extra.items())
                               and (isinstance(prm.get("frame"), int) and 1 <= prm["frame"] <= 12
                                    if "frame" in prm else
                                    isinstance(prm.get("from"), int) and prm.get("from") == prm.get("to")
                                    and 1 <= prm["from"] <= 12))

    menu_row("cell", "copyKeys", "Copy Keys", "anim.channel.copy",
             lambda: {"nodeId": ctx["p"], "channels": peg_channels, "from": "the clicked frame", "to": "the clicked frame"},
             "next", "p", lambda b, a, k: a["clip"] != b["clip"] and key_count(a, "p") == key_count(b, "p"),
             peg_keyed_whole_copied, point=on_peg(nodeId=lambda: ctx["p"], channels=peg_channels))
    menu_row("cell", "cutKeys", "Cut Keys", "anim.channel.cut",
             lambda: {"nodeIds": [ctx["p"]], "channels": peg_channels, "from": "the clicked frame",
                      "to": "the clicked frame"},
             "next", "p", lambda b, a, k: a["clip"] != b["clip"] and key_count(a, "p") == key_count(b, "p") - 1,
             peg_keyed_whole_copied, point=on_peg(nodeIds=lambda: [ctx["p"]], channels=peg_channels))

    async def peg_key_copied():
        await keyed("p", [1, 20])()
        await cmd("anim.channel.copy", {"nodeId": ctx["p"], "channels": peg_channels, "from": 1, "to": 1})
    menu_row("cell", "pasteKeys", "Paste Keys", "anim.channel.paste",
             lambda: {"nodeIds": [ctx["p"]], "frame": "the clicked frame"}, "next", "p",
             lambda b, a, k: key_count(a, "p") == key_count(b, "p") + 1, peg_key_copied,
             point=on_peg(nodeIds=lambda: [ctx["p"]]))

    # M6 C6.1b: the row's motion-path switch and its row-menu item (05 §4 line 371; SI-229; design note 4 §3.9), and Peg
    # Reset (05 §6.4). The switch's state has no query of its own: it is the mark the kernel gives the row's switch
    # (aria-pressed; the window tree's `checked` in the MCP form), read as the Solo row reads its button.
    async def path_state():
        s_ = await state()
        ident = f"timeline.row.{ctx['p']}.path"
        if mcp:
            answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
            node = McpTable.node((answer.get("result") or answer).get("root") or {}, ident) or {}
            s_["pathShown"] = node.get("checked") is True
        else:
            s_["pathShown"] = t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                                       "?.getAttribute('aria-pressed')" % json.dumps(ident)) == "true"
        g = await cmd("anim.node.get", {"nodeId": ctx["p"]})
        s_["pegStatic"] = json.dumps(g.get("static") or {}, sort_keys=True)
        return s_

    async def path_hidden():
        await cmd("anim.node.pathDisplay.set", {"nodeIds": [ctx["p"]], "visible": False})

    async def peg_turned():
        await cmd("anim.transform.set", {"nodeIds": [ctx["p"]], "target": "static", "rotation": 30})

    menu_row("row", "pathDisplay", "Show Motion Path", "anim.node.pathDisplay.set",
             lambda: {"nodeIds": [ctx["p"]], "visible": True}, "next", "p",
             lambda b, a, k: a["pathShown"] and not b["pathShown"], path_hidden)
    rows[-1].update({"state": path_state, "label": None, "family": "scene"})
    rows[-1].pop("undoOf", None)
    # The undo step names the node kind (05 §17; SI-144): "Reset Peg".
    menu_row("row", "pegReset", "Peg Reset", "anim.reset.apply", lambda: {"nodeIds": [ctx["p"]]}, "next", "p",
             lambda b, a, k: a["pegStatic"] != b["pegStatic"] and '"rotation": 30' in b["pegStatic"], peg_turned,
             step="Reset Peg")
    rows[-1].update({"state": path_state, "family": "scene"})

    # The ruler menu (04 line 706; 09 line 85): the playback range's mode and its ends at the clicked frame (60 pixels
    # in: the frame there is the window's, so the parameters are a predicate: one frame of the scene).
    async def range_free():
        await cmd("timeline.playbackRange.set", {"mode": "free", "start": 2, "end": 20})
    menu_row("ruler", "rangeAuto", "Automatic Fit", "timeline.playbackRange.set", {"mode": "auto"}, "a", "a",
             lambda b, a, k: b["range"]["mode"] == "free" and a["range"]["mode"] == "auto", range_free)
    menu_row("ruler", "rangeFree", "Free", "timeline.playbackRange.set", {"mode": "free"}, "a", "a",
             lambda b, a, k: b["range"]["mode"] == "auto" and a["range"]["mode"] == "free")
    for item, label, end in (("startHere", "Set Playback Start Here", "start"), ("endHere", "Set Playback End Here", "end")):
        menu_row("ruler", item, label, "timeline.playbackRange.set", {end: "the clicked frame"}, "a", "a",
                 (lambda e: lambda b, a, k: a["range"][e] != b["range"][e])(end), range_free,
                 point=(lambda e: lambda p, b: set(p) == {e} and isinstance(p[e], int) and 1 <= p[e] <= 24)(end))

    # The layer list's toolbar (04 line 604) and each row's disclosure and visibility controls (04 line 605).
    def dom_row(name, ident, command, params, kind, target, effect, *steps, toggle=False, disabled=True):
        rows.append({"name": f"Timeline › {name}", "spec": f"{spec_line(command)}; 04 lines 604-605",
                     "action": lambda: ("dom", ident() if callable(ident) else ident),
                     "expect": lambda b: (command, params(b) if callable(params) else params),
                     "undoOf": command, "setup": setup(kind, target, *steps), "state": state,
                     "effect": effect, "toggle": toggle,
                     "disabled": ("dom", ident) if disabled and not callable(ident) else None})

    # ----- Ruling E-50 item 1 (04 §4.1): rename in place. A real double click on a row's name opens the editor, prefilled
    # with the name; Enter commits (and the Play key, Enter, starts no playback), Escape restores; while it is open the
    # keys the Timeline binds (/, the arrows, Delete) act in the field and send nothing. -----
    rename_case: dict = {}

    def name_field(ident):
        return t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                        " return e ? {value: e.value, focused: document.activeElement === e} : null; })()"
                        % json.dumps(ident))

    async def double_click_name(key_):
        """A real double click at the centre of the row's name; waits for the editor to hold the focus."""
        front()
        r = t.rect(f"timeline.row.{ctx[key_]}.label")
        if not r or r.get("hidden"):
            raise RuntimeError(f"the row's name is not shown: {key_}")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        u32.SetCursorPos(int(origin.x + r["x"] * r["dpr"]), int(origin.y + r["y"] * r["dpr"]))
        time.sleep(0.15)
        for _ in range(2):
            e6._send_button(True)
            time.sleep(0.02)
            e6._send_button(False)
            time.sleep(0.05)
        ident = f"timeline.row.{ctx[key_]}.name"
        end = time.monotonic() + 5.0
        while time.monotonic() < end:
            got = name_field(ident)
            if got and got["focused"]:
                return ident, got
            await asyncio.sleep(0.1)
        raise RuntimeError(f"a real double click on the row's name did not open the editor: {ident}")

    def rename_flow(case, typed, finish):
        async def flow():
            ident, got = await double_click_name("a")
            rename_case[case] = {"opened": got}
            t.clear()
            key(0x41, 0x11)  # Ctrl+A: the editor's text
            await asyncio.sleep(0.1)
            type_text(typed)
            await asyncio.sleep(0.2)
            rename_case[case]["typed"] = name_field(ident)
            if case == "keys":
                # The keys the Timeline binds, typed into the editor: /, the four arrows, Delete.
                for vk in (0xBF, 0x25, 0x27, 0x26, 0x28, 0x2E):
                    key(vk)
                    await asyncio.sleep(0.1)
                rename_case[case]["afterKeys"] = name_field(ident)
            key(finish)
            # Until the editor has closed (Enter commits, Escape restores; a wait for the state, D-45), bounded.
            end = time.monotonic() + 5.0
            while time.monotonic() < end and name_field(ident) is not None:
                await asyncio.sleep(0.1)
            rename_case[case]["after"] = name_field(ident)
            t.run.save(f"timeline-rename-{case}.json", rename_case[case])
            return f"a real double click on the row's name, the name typed, {'Enter' if finish == 0x0D else 'Escape'}"
        return flow

    def name_of_a(s):
        return (el(s, "a") or {}).get("name")

    async def context_rename():
        """A real secondary click on the row, a real click on Rename, the name typed in the editor it opens, Enter."""
        r = t.rect(f"timeline.row.{ctx['a']}.label")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        right_click_screen(origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"])
        item = "timeline.rowMenu.timeline.row.rename"
        end = time.monotonic() + 10.0
        while time.monotonic() < end and t.cdp.js(
                "document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.getAttribute('aria-disabled') ?? null"
                % json.dumps(item)) != "false":
            await asyncio.sleep(0.1)
        t.click(item)
        ident = f"timeline.row.{ctx['a']}.name"
        end = time.monotonic() + 5.0
        got = None
        while time.monotonic() < end:
            got = name_field(ident)
            if got and got["focused"]:
                break
            await asyncio.sleep(0.1)
        if not (got and got["focused"]):
            raise RuntimeError(f"the row context's Rename did not open the editor: {ident}")
        rename_case["context"] = {"opened": got, "dialog": bool(t.cdp.js(
            "!!document.querySelector('[data-tt-id=\"timelineRename\"]')"))}
        t.clear()
        key(0x41, 0x11)
        type_text("TlContext")
        key(0x0D)
        end = time.monotonic() + 5.0
        while time.monotonic() < end and name_field(ident) is not None:
            await asyncio.sleep(0.1)
        rename_case["context"]["after"] = name_field(ident)
        t.run.save("timeline-rename-context.json", rename_case["context"])
        return "a real secondary click on the row, a real click on Rename, the name typed, Enter"

    rows.append({"name": "Timeline row menu › Rename (in place)", "spec": f"{spec_line('element.rename')}; 04 §4.1",
                 "action": ("none",), "custom": context_rename,
                 "expect": lambda b: ("element.rename", {"elementId": ctx["a"], "name": "TlContext"}),
                 # 04 §4.1: the undo label names the element type.
                 "label": "Rename Drawing Element", "setup": setup("a", "a"), "state": state,
                 "effect": lambda b, a, k: (rename_case["context"]["opened"]["value"] == "TlA"
                                            and not rename_case["context"]["dialog"] and name_of_a(a) == "TlContext"),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the name is typed by the person into the editor the item opens"})
    rows.append({"name": "Timeline › row rename (double click, Enter)", "spec": f"{spec_line('element.rename')}; 04 §4.1",
                 "action": ("none",), "custom": rename_flow("enter", "TlRenamed", 0x0D),
                 "expect": lambda b: ("element.rename", {"elementId": ctx["a"], "name": "TlRenamed"}),
                 # 04 §4.1: the undo label names the element type.
                 "label": "Rename Drawing Element", "setup": setup("a", "a"), "state": state,
                 "effect": lambda b, a, k: (rename_case["enter"]["opened"]["value"] == "TlA"
                                            and name_of_a(a) == "TlRenamed" and not a["playing"]
                                            and rename_case["enter"]["after"] is None),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the editor opens on a real double click on the row's name; the typed name is the person's"})
    rows.append({"name": "Timeline › row rename (Escape)", "spec": "04 §4.1",
                 "action": ("none",), "custom": rename_flow("escape", "TlNot", 0x1B),
                 "expect": None, "label": None, "setup": setup("a", "a"), "state": state,
                 "effect": lambda b, a, k: (a == b and rename_case["escape"]["typed"]["value"] == "TlNot"
                                            and rename_case["escape"]["after"] is None),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "the editor opens on a real double click on the row's name; Escape is the person's"})
    rows.append({"name": "Timeline › row rename (keys stay in the editor)", "spec": "04 §4.1; 01 §8.4; D-66 item 2",
                 "action": ("none",), "custom": rename_flow("keys", "TlKeys", 0x1B),
                 "expect": None, "label": None, "setup": setup("a", "a"), "state": state,
                 # Nothing sent: the same state after / (Show Timeline Selection), the arrows (the current cell) and
                 # Delete (edit.delete); the slash typed into the field and Delete acting in it.
                 "effect": lambda b, a, k: (a == b and (rename_case["keys"]["afterKeys"] or {}).get("focused") is True
                                            and "/" in (rename_case["keys"]["afterKeys"] or {}).get("value", "")
                                            and rename_case["keys"]["after"] is None),
                 "disabled": None, "osOnly": True,
                 "mcpReason": "real keys typed into the open editor: an agent's `key` tool is refused while a text field has "
                              "the focus"})

    # ----- Ruling E-53 (C51B-R2-01; 04 §4.1 with §3.2's codes): every name typed into the editor goes to element.rename
    # and the kernel decides. A refused name (empty, a forbidden character, a duplicate, too long) changes nothing, the
    # status line says why (D-87), and the editor stays open with the text and the focus; Escape then closes it. -----
    def refused_rename(case, typed):
        async def flow():
            ident, got = await double_click_name("a")
            t.cdp.js("window.dispatchEvent(new CustomEvent('tt-status-line', { detail: null }))")
            rename_case[case] = {"opened": got}
            t.clear()
            key(0x41, 0x11)  # Ctrl+A: the editor's text, replaced by what is typed (Backspace for the empty name)
            await asyncio.sleep(0.1)
            if typed:
                type_text(typed)
            else:
                key(0x08)
            await asyncio.sleep(0.2)
            rename_case[case]["typed"] = name_field(ident)
            key(0x0D)
            end = time.monotonic() + 5.0
            status = ""
            while time.monotonic() < end and not status:
                status = t.cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? ''") or ""
                await asyncio.sleep(0.1)
            # The editor shows the reason once the refusal has come back (a wait for the state, D-45), bounded.
            problem = None
            end = time.monotonic() + 5.0
            while time.monotonic() < end and not problem:
                problem = t.cdp.js(
                    "document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.dataset.ttProblem ?? null"
                    % json.dumps(ident))
                await asyncio.sleep(0.1)
            rename_case[case]["status"] = status
            rename_case[case]["after"] = name_field(ident)
            rename_case[case]["problem"] = problem
            rename_case[case]["messageBox"] = bool(t.cdp.js("!!document.querySelector('[role=\"alertdialog\"]')"))
            key(0x1B)
            # Until the editor has left the page (a wait for the state, D-45), bounded.
            end = time.monotonic() + 5.0
            while time.monotonic() < end and name_field(ident) is not None:
                await asyncio.sleep(0.1)
            rename_case[case]["afterEscape"] = name_field(ident)
            t.run.save(f"timeline-rename-{case}.json", rename_case[case])
            return "a real double click on the row's name, the name typed, Enter (refused), then Escape"
        return flow

    def refused_told(case, typed, words):
        def effect(b, a, k):
            c = rename_case.get(case) or {}
            after = c.get("after") or {}
            # Nothing renamed (the double click may move the current cell, which is the click's, not the rename's).
            names = [(e["id"], e["name"]) for e in a["els"]] == [(e["id"], e["name"]) for e in b["els"]]
            return (names and after.get("focused") is True and after.get("value") == typed
                    and words in (c.get("status") or "") and words in (c.get("problem") or "")
                    and c.get("messageBox") is False and c.get("afterEscape") is None)
        return effect

    for case, kind, typed, words, code in (
            ("empty", "a", "", "name must not be empty", "element.nameEmpty"),
            ("invalid", "a", "Tl/A", "name must not contain `/`", "element.nameInvalid"),
            ("duplicate", "three", "TlB", "already named `TlB`", "element.nameDuplicate"),
            ("tooLong", "a", "T" * 65, "name is longer than 64 characters", "element.nameTooLong")):
        rows.append({"name": f"Timeline › row rename refused ({code}): the status line says why, the editor stays open",
                     "spec": f"{spec_line('element.rename')}; 04 §3.2 ({code}), §4.1; D-87; ruling E-53",
                     "action": ("none",), "custom": refused_rename(case, typed),
                     # The name typed is sent (the kernel decides) and refused: no undo step, nothing changed.
                     "expect": (lambda typed_: lambda b: ("element.rename", {"elementId": ctx["a"], "name": typed_}))(typed),
                     "label": None, "setup": setup(kind, "a"), "state": state,
                     "effect": refused_told(case, typed, words), "disabled": None, "osOnly": True,
                     "mcpReason": "the name is typed by the person into the editor a real double click opens; an agent's "
                                  "element.rename answers the refusal to the agent"})

    # The quick-adds (04 line 226; ruling G-47 item 5): a drawing, a peg, a parent peg, an effect (the effects' rows).
    for type_, label in (("drawing", "Drawing"), ("peg", "Peg")):
        dom_row(f"toolbar {label}", f"timeline.add.{type_}", "element.create", {"type": type_}, "a", "a",
                (lambda ty: lambda b, a, k: len(new_of(b, a, ty)) == 1)(type_))

    def from_add(type_):
        async def flow():
            how = t.click("timeline.add")
            await shown(f"timeline.addMenu.timeline.addMenu.{type_}")
            await asyncio.sleep(0.5)
            t.clear()
            return f"{how} on Add, then {t.click(f'timeline.addMenu.timeline.addMenu.{type_}')} on the type"
        return flow

    # Add: the control that lists every element type.
    for type_, label in TL_ADD_TYPES.items():
        rows.append({"name": f"Timeline › toolbar Add › {label}", "spec": f"{spec_line('element.create')}; 04 line 226",
                     "action": ("none",), "custom": from_add(type_), "expect": ("element.create", {"type": type_}),
                     "undoOf": "element.create", "setup": setup("a", "a"), "state": state,
                     "effect": (lambda ty: lambda b, a, k: len(new_of(b, a, ty)) == 1)(type_), "disabled": None,
                     "osOnly": True, "strict": True,
                     "mcpReason": "the list opens with a click on the toolbar's Add (window state); an agent sends the "
                                  "command the row expects"})
    dom_row("toolbar Parent Peg", "timeline.addParentPeg", "element.parentPeg.create",
            lambda b: {"elementIds": [ctx["a"]]}, "a", "a",
            lambda b, a, k: any(e["id"] == el(a, "a")["parentId"] and e["type"] == "peg" for e in new_of(b, a)),
            select("a"))

    async def solo_state():
        """The state, and whether the Solo button shows solo on (aria-pressed; the window tree's `checked`)."""
        s = await state()
        if mcp:
            answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
            node = McpTable.node((answer.get("result") or answer).get("root") or {}, "timeline.solo") or {}
            s["solo"] = node.get("checked") is True
        else:
            s["solo"] = t.cdp.js("document.querySelector('[data-tt-id=\"timeline.solo\"]')?.getAttribute('aria-pressed')") == "true"
        return s
    dom_row("toolbar Solo", "timeline.solo", "element.solo.set",
            lambda b: {"elementIds": [ctx["a"]], "enabled": not b["solo"]}, "a", "a",
            lambda b, a, k: a["solo"] != b["solo"], select("a"), toggle=True)
    rows[-1]["state"] = solo_state
    dom_row("toolbar Show All", "timeline.showAll", "element.visibility.set",
            {"scope": "scene", "visible": True, "apply": "all"}, "a", "a",
            lambda b, a, k: not vis(b, "a") and all(e["visibleInScene"] for e in a["els"]), hide("a"))
    dom_row("row disclosure", lambda: f"timeline.row.{ctx['p']}.collapsed", "element.collapsed.set",
            lambda b: {"elementIds": [ctx["p"]], "collapsed": not el(b, "p")["collapsed"]}, "hier", "p",
            lambda b, a, k: el(a, "p")["collapsed"] != el(b, "p")["collapsed"], toggle=True)
    dom_row("row visibility", lambda: f"timeline.row.{ctx['a']}.visible", "element.visibility.set",
            lambda b: {"elementIds": [ctx["a"]], "scope": "scene", "visible": not vis(b, "a")}, "a", "a",
            lambda b, a, k: vis(a, "a") != vis(b, "a"), toggle=True)
    # M6 C6.1b: the row's motion-path switch, clicked twice (shown, then hidden), the kernel completing each next state.
    dom_row("row motion-path switch", lambda: f"timeline.row.{ctx['p']}.path", "anim.node.pathDisplay.set",
            lambda b: {"nodeIds": [ctx["p"]], "visible": not b["pathShown"]}, "next", "p",
            lambda b, a, k: a["pathShown"] != b["pathShown"], path_hidden, toggle=True)
    rows[-1].update({"state": path_state, "label": None, "family": "scene"})
    rows[-1].pop("undoOf", None)

    def slider_flow(ident):
        async def flow():
            front()
            t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']').focus()" % json.dumps(ident))
            key(0x27)  # Right arrow: one step
            return "focus, then a real Right arrow key"
        return flow

    for name, ident, member, effect in (("toolbar Zoom", "timeline.zoom", "zoomLevel", "zoom"),
                                        ("scroll bar", "timeline.scroll", "firstFrame", "first")):
        rows.append({"name": f"Timeline › {name}", "spec": f"{spec_line('timeline.view.set')}; 04 lines 600-610",
                     "action": ("none",), "custom": slider_flow(ident),
                     "expect": (lambda m, e: lambda b: ("timeline.view.set", {m: b[e] + 1}))(member, effect),
                     "label": None, "setup": setup("a", "a"), "state": state,
                     "effect": (lambda e: lambda b, a, k: a[e] == b[e] + 1)(effect), "disabled": ("dom", ident),
                     "mcpReason": TL_SLIDER})

    # The main toolbar's playback items (01 §5.7; 09 §2.2): Play/Stop (clicked twice; Loop on, so playback runs until
    # the second click) and Last frame.
    async def looping():
        await cmd("playback.loop.set", {"enabled": True})

    rows.append({"name": "main toolbar › playStop", "spec": f"{spec_line('playback.start')}; {spec_line('playback.stop')}; 09 §2.2",
                 "action": ("dom", "mainToolbar.playStop"),
                 "expect": lambda b: ("playback.stop" if b["playing"] else "playback.start", {}), "label": None,
                 "setup": setup("a", "a", looping), "state": state, "toggle": True,
                 # The row fails past 60 s (18.5 s on the Windows runner before E-82; a regression of per-frame work in
                 # the window shows here first, on a runner without a GPU).
                 "bound": 60.0,
                 "effect": lambda b, a, k: a["playing"] is (not b["playing"]), "disabled": ("dom", "mainToolbar.playStop")})
    rows.append({"name": "main toolbar › lastFrame", "spec": f"{spec_line('timeline.currentFrame.move')}; 09 §2.2",
                 "action": ("dom", "mainToolbar.lastFrame"),
                 "expect": ("timeline.currentFrame.move", {"direction": "last", "withinRange": True}), "label": None,
                 "setup": setup("a", "a"), "state": state,
                 "effect": lambda b, a, k: a["frame"] == a["range"]["end"] and a["frame"] != b["frame"],
                 "bound": 60.0, "disabled": ("dom", "mainToolbar.lastFrame")})

    # The undo step each command makes: its label as the kernel declares it (`describe_command`'s `undoLabel`; none
    # for UI state, selections and view settings).
    labels: dict = {}
    for r in rows:
        command = r.pop("undoOf", None)
        if command is not None:
            if command not in labels:
                d = await e2e.call(t.s, "describe_command", {"id": command})
                labels[command] = (d.get("result") or d).get("undoLabel")
            r["label"] = labels[command]

    # Bob alone again, for whatever runs after the table.
    rows.append({"name": "Timeline › fixture back to Bob alone", "spec": "D-60 item 3", "skip": True, "setup": bob_alone})
    return rows


async def load_report_row(t: Table, clean: Path) -> None:
    """The load report window (10 §7.3; plan §4.7; design note 2 §7): opening a project that needs repair (a folder of
    a newer minor format whose element uses a value this version does not know: the C1.3 recipe) shows one window; the
    clean project opened next shows none. MCP form: the window tree; OS form: the page."""
    rec = {"name": "load report window", "spec": f"{spec_line('doc.loadReport.get')}; 10 §7.3"}
    try:
        folder = t.work / "D39-repair.animpkg"
        await t.cmd("project.create", {"name": "D39 repair", "onUnsaved": "fail"})
        await t.cmd("element.create", {"type": "drawing", "name": "Old"})
        await t.cmd("project.saveAs", {"path": f"{folder}/", "onExists": "overwrite"})
        await t.cmd("project.close", {"onUnsaved": "fail"})
        m = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
        m["formatVersion"] = "1.3"
        (folder / "manifest.json").write_text(json.dumps(m), encoding="utf-8")
        element = next(q for q in sorted(folder.rglob("*.json")) if "elements" in q.parts)
        el = json.loads(element.read_text(encoding="utf-8"))
        el["loopType"] = "pingPong"
        element.write_text(json.dumps(el, indent=2), encoding="utf-8")

        async def windows():
            if isinstance(t, McpTable):
                tree = await t.tree()
                n = t.node(tree, "loadReport")
                return (1 if n is not None else 0), (t.node(tree, "loadReport.summary") or {}).get("label")
            return (t.cdp.js("document.querySelectorAll('[data-tt-id=\"loadReport\"]').length"),
                    t.cdp.js("document.querySelector('[data-tt-id=\"loadReport.summary\"]')?.textContent ?? null"))

        await t.cmd("project.open", {"path": str(folder), "onUnsaved": "fail"})
        shown = (0, None)
        for _ in range(50):
            shown = await windows()
            if shown[0]:
                break
            await asyncio.sleep(0.1)
        report = await t.cmd("doc.loadReport.get", {})
        await t.cmd("project.open", {"path": str(clean), "onUnsaved": "fail"})
        await asyncio.sleep(1.5)
        after = await windows()
        ok = shown[0] == 1 and bool(shown[1]) and after[0] == 0
        rec.update({"shownAfterRepairOpen": shown, "issues": [i.get("code") for i in report.get("issues") or []][:10],
                    "readOnly": report.get("readOnly"), "afterCleanOpen": after, "ok": ok})
        t.run.check(ok, f"D-39 {rec['name']}: one window after an open that needed repair, none after a clean open "
                        f"({rec['spec']})", rec)
    except Exception as ex:  # noqa: BLE001
        rec.update({"ok": False, "error": repr(ex)})
        t.run.check(False, f"D-39 {rec['name']}: ran", repr(ex))
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


async def custom_row(t: Table, r: dict, own_action: bool = False) -> None:
    """A row whose action is a flow (dialogs on the way): run as `Table.row` with the flow as the action."""
    flow = r["custom"]

    async def do(_action, flow=flow):
        res = await flow()
        return res if isinstance(res, str) else "real OS input through the flow"
    original = t.do
    t.do = do
    try:
        if r.get("late_expect"):
            # The expected backup id is known once the dialog listed it: evaluated after the action.
            await _row_late(t, r, r["expect"])
        else:
            await t.row(r)
    finally:
        t.do = original



_OWN_CUSTOM_ROW = custom_row


def person_sent(t: Table) -> list:
    """What the window sent, without its reads: queries, and the references of `Table.PAGE_READS` (as `observed`)."""
    return [c for c in t.recorded() if t.kinds.get(c.get("command")) != "query"
            and (c.get("command"), c.get("params") or {}) not in Table.PAGE_READS]


async def _row_late(t: Table, r: dict, expect) -> None:
    rec = {"name": r["name"], "spec": r["spec"], "action": list(r["action"])}
    try:
        if r.get("setup"):
            await r["setup"]()
        before = await r["state"]()
        pos = await t.position()
        t.clear()
        how = await t.do(r["action"])
        sent = person_sent(t)
        want = expect(before)
        after = await r["state"]()
        steps = [list(s) for s in await t.steps_since(pos)] if after else []
        effect = bool(r["effect"](before, after, 0))
        ok = sent == [{"command": want[0], "params": want[1]}] and effect
        rec.update({"clicks": [{"input": how, "expected": {"command": want[0], "params": want[1]}, "sent": sent, "effect": effect,
                                "steps": steps, "before": before, "after": after, "ok": ok}], "ok": ok})
        t.run.check(ok, f"D-39 {r['name']}: the window sends exactly the command and changes the state ({r['spec']})", rec["clicks"][0])
    except Exception as ex:  # noqa: BLE001
        import traceback
        rec.update({"ok": False, "error": repr(ex), "trace": traceback.format_exc()[-1500:]})
        t.run.check(False, f"D-39 {r['name']}: ran", repr(ex))
    rec["disabledTarget"] = r.get("disabled")
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


async def jobs_row(t: Table) -> None:
    """The status bar's jobs segment (01 §9.1): an agent's render job shows "1 job running" while it runs, nothing after."""
    seq = t.work / "frames"
    rec = {"name": "status bar › jobs", "spec": f"{spec_line('job.list')}; 01 §9.1 (status bar: running jobs)"}
    try:
        env = await e2e.run_cmd(t.s, "render.range.run", {"from": 1, "to": 240, "step": 1, "scale": 2.0, "directory": str(seq),
                                                           "createDirs": True, "onConflict": "overwrite"})
        jid = (env.get("result") or {}).get("jobId")
        shown, running = [], []
        async def jobs_text():
            if isinstance(t, McpTable):
                n = t.node(await t.tree(), "status.jobs")
                return (n or {}).get("label") or "" if n is not None else None
            return t.cdp.js("document.querySelector('[data-tt-id=\"status.jobs\"]')?.textContent ?? null")
        for _ in range(100):
            text = await jobs_text()
            jobs = (await e2e.run_cmd(t.s, "job.list", {})).get("result")
            listed = jobs if isinstance(jobs, list) else (jobs or {}).get("jobs") or []
            running.append(sum(1 for j in listed if j.get("state") == "running"))
            shown.append(text)
            if text and "running" in text:
                break
            await asyncio.sleep(0.1)
        rec["runningPerKernel"] = running[-5:]
        if jid:
            await e2e.call(t.s, "job_wait", {"jobId": jid, "timeoutMs": 120000})
        # Waits for states (D-45): the job has ended in the kernel (`job_wait` is bounded; a slow render outlives it),
        # then the window's segment empties within the bound (it read once after a fixed second before).
        still = None
        for _ in range(600):
            jobs = (await e2e.run_cmd(t.s, "job.list", {})).get("result")
            listed = jobs if isinstance(jobs, list) else (jobs or {}).get("jobs") or []
            still = sum(1 for j in listed if j.get("state") == "running")
            if still == 0:
                break
            await asyncio.sleep(0.5)
        rec["runningAfterWait"] = still
        end = await jobs_text()
        for _ in range(150):
            if end == "":
                break
            await asyncio.sleep(0.1)
            end = await jobs_text()
        ok = any(x and "1 job running" in x for x in shown) and end == ""
        rec.update({"jobId": jid, "shownWhileRunning": [x for x in shown if x][-1:] or shown[-1:], "afterEnd": end, "ok": ok})
        t.run.check(ok, "D-39 status bar › jobs: a running job shows and goes when it ends (01 §9.1)", rec)
    except Exception as ex:  # noqa: BLE001
        rec.update({"ok": False, "error": repr(ex)})
        t.run.check(False, "D-39 status bar › jobs: ran", repr(ex))
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


MENU_GEOMETRY_JS = """(() => {
  const menu = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');
  if (!menu) return null;
  const box = (e) => { const r = e.getBoundingClientRect(); return {l: r.left, t: r.top, r: r.right, b: r.bottom}; };
  const list = menu.querySelector('.context-menu-items');
  // Read as laid out now: nothing is scrolled by the script (D-66 item 1: the person's real scrolling only).
  const items = [...menu.querySelectorAll('[role^="menuitem"]')].map((e) => ({
    id: e.dataset.ttId, box: box(e), disabled: e.getAttribute('aria-disabled') === 'true',
    command: e.dataset.ttCommand, params: JSON.parse(e.dataset.ttParams || '{}')}));
  const arrows = [...menu.querySelectorAll('.context-menu-arrow')].map((a) => ({
    dir: a.dataset.ttArrow, box: box(a), spent: a.classList.contains('spent')}));
  return {menu: box(menu), list: list ? box(list) : null, scrollTop: list ? list.scrollTop : 0,
          maxScroll: list ? list.scrollHeight - list.clientHeight : 0, scrolls: menu.classList.contains('scrolls'),
          arrows, items, focused: document.activeElement && document.activeElement.dataset
            ? document.activeElement.dataset.ttId || null : null,
          area: {w: document.documentElement.clientWidth, h: document.documentElement.clientHeight},
          dpr: window.devicePixelRatio || 1};
})()"""


def _send_mouse(flags: int, data: int = 0) -> bool:
    """One mouse event through `SendInput` (0x0002/0x0004 left down/up, 0x0800 wheel with `data` in 120ths)."""
    class MOUSEINPUT(ctypes.Structure):
        _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD),
                    ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]

    class MINPUT(ctypes.Structure):
        _fields_ = [("type", wintypes.DWORD), ("mi", MOUSEINPUT)]

    i = MINPUT(type=0, mi=MOUSEINPUT(0, 0, data & 0xFFFFFFFF, flags, 0, 0))
    return u32.SendInput(1, ctypes.byref(i), ctypes.sizeof(MINPUT)) == 1


def wheel_screen(x: int, y: int, notches: int) -> None:
    """The real wheel over (x, y): `notches` > 0 scrolls down."""
    u32.SetCursorPos(int(x), int(y))
    time.sleep(0.08)
    for _ in range(abs(notches)):
        _send_mouse(0x0800, -120 if notches > 0 else 120)
        time.sleep(0.06)
    time.sleep(0.25)


# The client areas the row runs at: the product's window (1280 by 800) and the least the host lets the person resize it
# to (tauri.conf.json `minWidth` 800, `minHeight` 500, the inner size; a program's own SetWindowPos is not held to it,
# so the client area is set to exactly that size, as the reviewer's probe does).
MENU_SIZES = (("1280 by 800", 1280, 800), ("the minimum window size, 800 by 500", 800, 500))


def resize_client(w: int, h: int, dpr: float) -> None:
    """Sets the main window's client area to `w` by `h` CSS pixels (the outer size from the frame's own size)."""
    handle = front()
    outer, client = wintypes.RECT(), wintypes.RECT()
    u32.GetWindowRect(handle, ctypes.byref(outer))
    u32.GetClientRect(handle, ctypes.byref(client))
    frame_w = (outer.right - outer.left) - client.right
    frame_h = (outer.bottom - outer.top) - client.bottom
    u32.MoveWindow(handle, 30, 30, int(w * dpr) + frame_w, int(h * dpr) + frame_h, True)


async def timeline_layout_row(t: Table) -> None:
    """M5 C5.1b: the Timeline's tracks canvas fills the area the layout gives it and the layout settles. The canvas once
    sized its own box (its pixel height was its layout height, and the size observer fed each resize back): it grew by
    about 1,500 pixels a second without end, from start-up, re-rendering every frame (the likely cause of the bundle job's
    IPC benchmark timing out, runs 45258623690 and 45262565711). Sampled three times over two seconds: unchanged, and
    inside the panel."""
    rec = {"name": "Timeline › the layout settles", "spec": "04 lines 600-610; M5 C5.1b"}
    if isinstance(t, McpTable):
        reason = "the canvas's size is the window's layout, read through the webview's debugging port in the OS form"
        rec.update({"ok": True, "notRun": reason})
        t.run.check(True, f"D-39 {rec['name']}: runs in the OS form only ({reason})", None)
        t.rows.append(rec)
        t.run.save("rows.json", t.rows)
        return
    js = ("(() => { const c = document.querySelector('[data-tt-id=\"timeline.tracks\"]');"
          " const p = document.querySelector('[data-tt-id=\"timeline\"]'); if (!c || !p) return null;"
          " const a = c.getBoundingClientRect(), b = p.getBoundingClientRect();"
          " return {canvas: [Math.round(a.height), c.height], panel: [Math.round(b.top), Math.round(b.bottom)],"
          " canvasBottom: Math.round(a.bottom), scroll: p.scrollHeight - p.clientHeight}; })()")
    # A wait for the state (D-45), bounded: the Timeline panel present (a row before this one may have just shown it
    # again; C6.2b's step 4 rows, the first sample read before the panel mounted). Then three samples over two seconds.
    start = time.monotonic()
    while t.cdp.js(js) is None and time.monotonic() - start < 5.0:
        await asyncio.sleep(0.2)
    samples = []
    for _ in range(3):
        samples.append(t.cdp.js(js))
        await asyncio.sleep(1.0)
    ok = (all(x is not None for x in samples) and len({json.dumps(x["canvas"]) for x in samples}) == 1
          and all(x["canvasBottom"] <= x["panel"][1] and x["scroll"] <= 0 for x in samples))
    rec.update({"samples": samples, "ok": ok})
    t.run.check(ok, f"D-39 {rec['name']}: the tracks canvas keeps its size and stays inside the panel", rec)
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


async def function_editor_layout_row(t: Table) -> None:
    """M6 C6.2b: the function editor panel fills its dock area and stays inside it: its plot canvas keeps its size and
    the values row stays inside the panel and the window. The canvas once sized its own box (drawn at the device pixel
    ratio with no size of its own, it grew at every measure) and pushed the values below the window, where no real
    click reaches them (the C6.2b OS-form rows). Sampled three times over two seconds."""
    rec = {"name": "Function editor › the layout settles", "spec": "05 §11.1; design note 10 §3"}
    if isinstance(t, McpTable):
        reason = "the panel's size is the window's layout, read through the webview's debugging port in the OS form"
        rec.update({"ok": True, "notRun": reason})
        t.run.check(True, f"D-39 {rec['name']}: runs in the OS form only ({reason})", None)
        t.rows.append(rec)
        t.run.save("rows.json", t.rows)
        return
    js = ("(() => { const p = document.querySelector('[data-tt-id=\"functionEditor\"]');"
          " const c = document.querySelector('[data-tt-id=\"functionEditor.plot\"]');"
          " const v = document.querySelector('[data-tt-id=\"functionEditor.values\"]'); if (!p || !c) return null;"
          " const a = p.getBoundingClientRect(), b = c.getBoundingClientRect(), w = v ? v.getBoundingClientRect() : null;"
          " return {canvas: [Math.round(b.width), Math.round(b.height)], panelBottom: Math.round(a.bottom),"
          " valuesBottom: w ? Math.round(w.bottom) : null, window: window.innerHeight}; })()")
    start = time.monotonic()
    while t.cdp.js(js) is None and time.monotonic() - start < 5.0:
        await asyncio.sleep(0.2)
    # A wait for a state (D-45): two equal reads half a second apart, bounded. The values row mounts when the panel's
    # selected key arrives and the plot gives it room (the final OS run sampled before it: 368 then 295 pixels high, a
    # right layout); a canvas that grows at every measure never settles, so the samples below still catch it.
    settled_at = time.monotonic()
    prev = t.cdp.js(js)
    while time.monotonic() - settled_at < 8.0:
        await asyncio.sleep(0.5)
        now = t.cdp.js(js)
        if now is not None and now == prev:
            break
        prev = now
    samples = []
    for _ in range(3):
        samples.append(t.cdp.js(js))
        await asyncio.sleep(1.0)
    ok = (all(x is not None for x in samples) and len({json.dumps(x["canvas"]) for x in samples}) == 1
          and all(x["panelBottom"] <= x["window"] and (x["valuesBottom"] is None or x["valuesBottom"] <= x["panelBottom"])
                  for x in samples))
    rec.update({"samples": samples, "ok": ok})
    t.run.check(ok, f"D-39 {rec['name']}: the plot keeps its size and the values stay inside the panel and the window", rec)
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


async def menu_bounds_row(t: Table, bob) -> None:
    """D-60 item 1 and D-66 item 1 (C44A-R1-01): at a 1280 by 800 client area and at the least the host allows (800 by
    500, set exactly), each view's context menu opened where it
    would cross an edge (the Drawing view's centre, as reported, and the Camera view's bottom-right corner, with a
    drawing tool) has its outer box and both arrows inside the client area. A menu that scrolls is then scrolled by
    real input only: End and Home by the real keyboard (the focused item fully inside the visible items each time), a
    real click on the lower arrow (it scrolls), the real wheel (up to the top, then down until the last item shows),
    and the pointer resting on the lower arrow (the items scroll until the last item shows). The last item is then
    activated by a real click and sends its declared reference once."""
    rec = {"name": "context menus › inside the client area at 1280 by 800 and at the minimum window size",
           "spec": "D-60 item 1, D-66 item 1 (C44A-R1-01); 01 §5.3 line 373; 02 §4.4 lines 291-296; design note 1 §9"}
    if isinstance(t, McpTable):
        reason = "the menu's geometry is the window's layout, read through the webview's debugging port in the OS form"
        rec.update({"ok": True, "notRun": reason})
        t.run.check(True, f"D-39 {rec['name']}: runs in the OS form only ({reason})", None)
        t.rows.append(rec)
        t.run.save("rows.json", t.rows)
        return
    cases = []

    def geometry(menu_id):
        return t.cdp.js(MENU_GEOMETRY_JS % json.dumps(menu_id))

    def inside(b, w, hh):
        return b is not None and b["l"] >= 0 and b["t"] >= 0 and b["r"] <= w and b["b"] <= hh

    def shows(item, g):
        lb = g["list"]
        return lb is not None and item["box"]["t"] >= lb["t"] - 0.5 and item["box"]["b"] <= lb["b"] + 0.5

    def screen_of(g, x, y):
        hw = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(hw, ctypes.byref(origin))
        return origin.x + x * g["dpr"], origin.y + y * g["dpr"]

    def centre(b):
        return (b["l"] + b["r"]) / 2, (b["t"] + b["b"]) / 2

    async def until(menu_id, test, bound_s=10.0):
        """D-45: waits for a state of the menu, bounded."""
        g = None
        for _ in range(int(bound_s / 0.1)):
            g = geometry(menu_id)
            if g and test(g):
                return g, True
            await asyncio.sleep(0.1)
        return g, False

    try:
        for size_name, ww, wh in MENU_SIZES:
            front()
            resize_client(ww, wh, t.cdp.js("window.devicePixelRatio || 1"))
            await asyncio.sleep(1.0)
            for view, corner in (("drawingView", "centre"), ("cameraView", "bottomRight")):
                await e2e.run_cmd(t.s, "app.context.set", {"elementId": bob, "frame": 1})
                await t.cmd("window.panel.set", {"panelId": view, "visible": True, "focus": True})
                await t.cmd("view.active.set", {"viewId": view})
                # A drawing tool chosen now: the Camera view runs the Drawing family (SI-148).
                await t.cmd("tool.active.set", {"toolId": "brush"})
                await t.cmd("tool.active.set", {"toolId": "select"})
                # The last item (Break Text Apart) enabled: a text object and a rectangle, both selected.
                await t.cmd("draw.rectangle.add", {"from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40}, "layer": "new"})
                await t.cmd("draw.text.add", {"position": {"x": -40, "y": 60}, "text": "Ab"})
                await t.cmd("draw.selection.set", {"by": "all"})
                await asyncio.sleep(0.6)
                key(0x1B)
                canvas = t.cdp.js("(() => { const r = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')"
                                  ".getBoundingClientRect(); return {l: r.left, t: r.top, r: r.right, b: r.bottom,"
                                  " dpr: window.devicePixelRatio || 1}; })()" % json.dumps(f"{view}.canvas"))
                x, y = ((canvas["l"] + canvas["r"]) / 2, (canvas["t"] + canvas["b"]) / 2) if corner == "centre" else (
                    canvas["r"] - 12, canvas["b"] - 12)
                sx, sy = screen_of({"dpr": canvas["dpr"]}, x, y)
                right_click_screen(sx, sy)
                menu_id = f"{view}.drawingMenu"
                geo, opened = await until(menu_id, lambda g: g["items"] and not all(i["disabled"] for i in g["items"]), 5.0)
                if not geo:
                    under = t.cdp.js("document.elementsFromPoint(%s,%s).slice(0,5).map(e=>e.tagName+'.'+e.className+'#'"
                                     "+(e.dataset.ttId||''))" % (x, y))
                    area = t.cdp.js("({w: document.documentElement.clientWidth, h: document.documentElement.clientHeight})")
                    raise RuntimeError(f"the menu did not open: {menu_id} (size {size_name}, area {area}, canvas {canvas},"
                                       f" opened at {x},{y}, under it {under})")
                w, hh = geo["area"]["w"], geo["area"]["h"]
                case = {"size": size_name, "view": view, "openedAt": {"x": x, "y": y}, "area": geo["area"],
                        "menu": geo["menu"], "arrows": geo["arrows"], "scrolls": geo["scrolls"],
                        "items": len(geo["items"])}
                boxes_ok = inside(geo["menu"], w, hh) and all(inside(a["box"], w, hh) for a in geo["arrows"])
                case["outerBoxAndArrowsInside"] = boxes_ok
                last_index = len(geo["items"]) - 1
                checks = {}
                # D-68 item 5: the page itself never scrolls, at either size (its panels do).
                page = t.cdp.js("(() => { const d = document.documentElement; return {sh: d.scrollHeight, ch: d.clientHeight,"
                                " sw: d.scrollWidth, cw: d.clientWidth, iw: window.innerWidth}; })()")
                case["page"] = page
                checks["pageDoesNotScroll"] = (page["sh"] <= page["ch"] and page["sw"] <= page["cw"]
                                               and page["cw"] == page["iw"])
                if geo["scrolls"]:
                    # The real keyboard: End focuses the last item, fully inside the visible items; Home the first.
                    key(0x23)
                    g, _ = await until(menu_id, lambda g: g["focused"] == g["items"][-1]["id"], 3.0)
                    checks["endShowsLast"] = bool(g) and g["focused"] == g["items"][-1]["id"] and shows(g["items"][-1], g) \
                        and inside(g["items"][-1]["box"], w, hh)
                    key(0x24)
                    g, _ = await until(menu_id, lambda g: g["focused"] == g["items"][0]["id"] and g["scrollTop"] == 0, 3.0)
                    checks["homeShowsFirst"] = bool(g) and g["scrollTop"] == 0 and shows(g["items"][0], g)
                    # A real click on the lower arrow scrolls (the pointer leaves it before the hold would start).
                    down = next(a for a in geo["arrows"] if a["dir"] == "down")
                    ax, ay = screen_of(geo, *centre(down["box"]))
                    lx, ly = screen_of(geo, *centre(geo["list"]))
                    u32.SetCursorPos(int(ax), int(ay))
                    time.sleep(0.03)
                    _send_mouse(0x0002)
                    time.sleep(0.03)
                    _send_mouse(0x0004)
                    u32.SetCursorPos(int(lx), int(ly))
                    g, moved = await until(menu_id, lambda g: g["scrollTop"] > 0, 2.0)
                    checks["arrowClickScrolls"] = moved
                    case["afterArrowClick"] = g["scrollTop"] if g else None
                    # The real wheel: up to the top, then down until the last item shows.
                    wheel_screen(lx, ly, -10)
                    g, top = await until(menu_id, lambda g: g["scrollTop"] == 0, 2.0)
                    checks["wheelUpScrolls"] = top
                    reached = False
                    for _ in range(40):
                        wheel_screen(lx, ly, 1)
                        g = geometry(menu_id)
                        if g and shows(g["items"][-1], g):
                            reached = True
                            break
                    checks["wheelDownReachesLast"] = reached
                    wheel_screen(lx, ly, -40)
                    # The pointer resting on the lower arrow scrolls until the last item shows.
                    u32.SetCursorPos(int(ax), int(ay))
                    g, rested = await until(menu_id, lambda g: shows(g["items"][-1], g), 15.0)
                    checks["arrowHoverReachesLast"] = rested
                    geo = g or geometry(menu_id)
                last = geo["items"][last_index]
                checks["lastShows"] = (not geo["scrolls"] or shows(last, geo)) and inside(last["box"], w, hh)
                await asyncio.sleep(0.3)
                t.clear()
                cx, cy = screen_of(geo, *centre(last["box"]))
                click_screen(cx, cy)
                await asyncio.sleep(1.0)
                sent = person_sent(t)
                want = [{"command": last["command"], "params": last["params"]}]
                gone = t.cdp.js("!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % json.dumps(menu_id))
                ok = (boxes_ok and all(checks.values()) and not last["disabled"] and sent == want and bool(gone))
                case.update({"checks": checks, "last": last, "input": "real scrolling, then a real OS click",
                             "sent": sent, "expected": want, "closed": gone, "ok": ok})
                cases.append(case)
                key(0x1B)
                await e2e.run_cmd(t.s, "draw.selection.set", {"by": "none"})
        # The window back at the product's size for the rows after this one.
        u32.SetWindowPos(front(), 0, 0, 0, 1280, 800, 0x0002 | 0x0004)
        rec["areas"] = [c["area"] for c in cases]
        await asyncio.sleep(1.0)
        ok_all = len(cases) == 2 * len(MENU_SIZES) and all(c["ok"] for c in cases)
        rec.update({"cases": cases, "ok": ok_all})
        t.run.check(ok_all, f"D-39 {rec['name']}: the outer box and arrows inside, scrolled by real input, the last item "
                    "activated by a real click", cases)
    except Exception as ex:  # noqa: BLE001
        rec.update({"ok": False, "error": repr(ex), "cases": cases})
        t.run.check(False, f"D-39 {rec['name']}: ran", repr(ex))
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


def visible_popups() -> set:
    """The visible top-level windows of the desktop (a native context menu adds one: `#32768` or a Chromium popup)."""
    found = set()
    if not u32:
        return found
    proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def each(h, _):
        if u32.IsWindowVisible(h):
            name = ctypes.create_unicode_buffer(128)
            u32.GetClassNameW(h, name, 128)
            found.add((int(h or 0), name.value))
        return True
    u32.EnumWindows(proc(each), 0)
    return found


async def browser_chrome_row(t: Table) -> None:
    """D-70 item 2 (product build): real secondary clicks on a main toolbar button and on a Pen panel row open no native
    popup (no new visible top-level window; the event's default cancelled), and F5 and Ctrl+R with the focus in the
    token field and on the canvas do not reload the page (a marker set in the page survives)."""
    rec = {"name": "browser chrome › no native menu, no reload", "spec": "D-70 item 2"}
    if isinstance(t, McpTable):
        reason = "real secondary clicks and real keys of the person, which the MCP form does not perform"
        rec.update({"ok": True, "notRun": reason})
        t.run.check(True, f"D-39 {rec['name']}: runs in the OS form only ({reason})", None)
        t.rows.append(rec)
        t.run.save("rows.json", t.rows)
        return
    checks = {}
    try:
        front()
        t.cdp.js("window.__ttMenus = []; window.addEventListener('contextmenu', (e) => window.__ttMenus.push("
                 "e.defaultPrevented)); window.__ttMarker = 'd70'; true")

        async def right_click(ident):
            r = t.rect(ident)
            if not r or r.get("hidden"):
                raise RuntimeError(f"absent: {ident}")
            h = front()
            origin = wintypes.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(origin))
            before = visible_popups()
            right_click_screen(origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"])
            await asyncio.sleep(0.8)
            new = sorted(c for _, c in visible_popups() - before)
            key(0x1B)
            await asyncio.sleep(0.3)
            return new

        button = t.cdp.js("document.querySelector('[data-tt-id=\"mainToolbar\"] button[data-tt-id]')?.dataset.ttId ?? null")
        if not button:
            raise RuntimeError("no main toolbar button")
        checks["toolbarNoPopup"] = await right_click(button)
        # A list box on the main toolbar (the onion skin's): not text entry, so no menu either (round 3 live).
        select = t.cdp.js("document.querySelector('[data-tt-id=\"mainToolbar\"] select[data-tt-id]')?.dataset.ttId ?? null")
        checks["toolbarSelect"] = select
        checks["toolbarSelectNoPopup"] = await right_click(select) if select else []
        await t.cmd("window.panel.set", {"panelId": "pen", "visible": True, "focus": True})
        await asyncio.sleep(0.6)
        pens = await t.cmd("tool.pen.list", {})
        row = f"pen.row.{pens.get('currentBrushPenId')}"
        checks["penRowNoPopup"] = await right_click(row)
        prevented = t.cdp.js("window.__ttMenus") or []
        checks["defaultsCancelled"] = prevented

        def marker():
            try:
                return t.cdp.js("window.__ttMarker ?? null")
            except Exception:  # noqa: BLE001 - a reloaded page drops the connection
                return None

        async def reloads(where):
            out = {}
            for name, (vk, mods) in (("F5", (0x74, ())), ("Ctrl+R", (0x52, (0x11,)))):
                key(vk, *mods)
                await asyncio.sleep(1.5)
                out[name] = marker()
            return {where: out}

        # The canvas focused.
        t.click("drawingView.canvas")
        await asyncio.sleep(0.3)
        checks.update(await reloads("canvas"))
        # The token field focused (Preferences › Agent access).
        choose_menu(["File", "Preferences"])
        await asyncio.sleep(1.0)
        t.click("preferences.category.agent")
        await asyncio.sleep(0.6)
        t.click("agentAccess.token")
        await asyncio.sleep(0.3)
        checks["tokenFocused"] = t.cdp.js("document.activeElement?.dataset?.ttId ?? null")
        checks.update(await reloads("tokenField"))
        key(0x1B)
        await asyncio.sleep(0.5)
        ok = (checks["toolbarNoPopup"] == [] and checks["toolbarSelectNoPopup"] == [] and checks["penRowNoPopup"] == []
              and bool(select) and len(prevented) >= 3
              and all(prevented) and checks["tokenFocused"] == "agentAccess.token"
              and all(v == "d70" for w in ("canvas", "tokenField") for v in checks[w].values()))
        rec.update({"checks": checks, "ok": ok})
        t.run.check(ok, f"D-39 {rec['name']}: no native popup on a toolbar button or a panel row; F5 and Ctrl+R reload "
                    "nothing in the token field or on the canvas", checks)
    except Exception as ex:  # noqa: BLE001
        rec.update({"ok": False, "error": repr(ex), "checks": checks})
        t.run.check(False, f"D-39 {rec['name']}: ran", repr(ex))
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


async def recent_hint_row(t: Table) -> None:
    """Open Recent's full path (01 §3.3 line 190; ruling D-48 item 8; reviews/M4-design-panels.md §13). The project is
    saved under a known path, so it heads Open Recent. MCP form: the window tree's menu bar names the entry's full path
    (`hint`). OS form (Windows): real clicks open File, then Open Recent; the cursor rests on the first entry; the status
    bar's left line is its full path; Escape closes the menu and the line is what it was before. No command is sent."""
    rec = {"name": "File › Open Recent › an entry's full path", "spec": "01 §3.3 line 190 (\"the full path is shown in the status bar or tooltip\")"}
    try:
        path = t.work / "D39-recent.animpkg"
        await t.cmd("project.saveAs", {"path": str(path), "onExists": "overwrite"})  # waits for the save job
        listed = (await e2e.run_cmd(t.s, "project.recent.list", {})).get("result")
        entries = listed if isinstance(listed, list) else (listed or {}).get("projects") or (listed or {}).get("items") or []
        want = (entries[0] or {}).get("path") if entries else None
        if not (want or "").endswith(path.name):
            raise RuntimeError(f"the saved project does not head Open Recent: {entries[:2]}")
        await asyncio.sleep(1.5)  # the native menu is rebuilt from the kernel's recent list
        if isinstance(t, McpTable):
            entry = t.menu_node(await t.tree(), ["File", "Open Recent"])
            first = ((entry or {}).get("children") or [{}])[0]
            ok = want is not None and first.get("hint") == want and first.get("id") == "dyn:recent:0"
            rec.update({"form": "mcp", "expected": want, "node": {k: first.get(k) for k in ("id", "label", "hint")}, "ok": ok})
            t.run.check(ok, f"D-39 {rec['name']}: the window tree's Open Recent entry names its full path ({rec['spec']})", rec)
        else:
            def line():
                return t.cdp.js("document.querySelector('[data-tt-id=\"status.line\"]')?.textContent ?? null")
            before = line()
            t.clear()
            h = front()
            handle = u32.GetMenu(h)
            for label in ("File", "Open Recent"):
                labels = menu_labels(handle)
                i = labels.index(label)
                r = wintypes.RECT()
                if not u32.GetMenuItemRect(h, handle, i, ctypes.byref(r)):
                    raise RuntimeError(f"native menu rectangle absent: {label}")
                click_screen((r.left + r.right) // 2, (r.top + r.bottom) // 2)
                handle = u32.GetSubMenu(handle, i)
            r = wintypes.RECT()
            if not u32.GetMenuItemRect(h, handle, 0, ctypes.byref(r)):
                raise RuntimeError("the first Open Recent entry has no rectangle")
            # Resting on the entry highlights it (no click: choosing it would open the project).
            u32.SetCursorPos((r.left + r.right) // 2 + 1, (r.top + r.bottom) // 2)
            time.sleep(0.15)
            u32.SetCursorPos((r.left + r.right) // 2, (r.top + r.bottom) // 2)
            shown = None
            for _ in range(30):
                time.sleep(0.1)
                shown = line()
                if shown == want:
                    break
            key(0x1B)
            key(0x1B)
            key(0x1B)
            time.sleep(0.5)
            after = line()
            sent = person_sent(t)
            ok = want is not None and shown == want and after == before and sent == []
            rec.update({"form": "os", "expected": want, "shownWhileHighlighted": shown, "before": before, "afterClose": after,
                        "sent": sent, "ok": ok})
            t.run.check(ok, f"D-39 {rec['name']}: the status bar shows the highlighted entry's full path, then its line "
                            f"again; no command ({rec['spec']})", rec)
    except Exception as ex:  # noqa: BLE001
        rec.update({"ok": False, "error": repr(ex)})
        t.run.check(False, f"D-39 {rec['name']}: ran", repr(ex))
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


def registry_label(command_id: str) -> str | None:
    """A command's registry label, as the generator wrote it (`desktop/src/ipc/generated/commands.ts`)."""
    text = (ROOT / "desktop/src/ipc/generated/commands.ts").read_text(encoding="utf-8")
    at = text.find(f'\n  "{command_id}": {{\n')
    if at < 0:
        return None
    end = text.find("\n  },\n", at)
    for line in text[at:end].split("\n"):
        if line.startswith("    label: "):
            return json.loads(line[len("    label: "):].rstrip(","))
    return None


async def menu_description_row(t: Table) -> None:
    """A highlighted native menu item's description on the status bar (01 §9.1; M6 C6.1c item 3, rulings F-55 to F-57).
    MCP form: the window tree's View › Status Bar and the first disabled item of View name the commands whose registry
    labels the description shows, the second with its reason; the kernel's description is empty with no menu open. (Not
    an item named here: the one that was became available when its command came, run 49670771834.) OS form (Windows):
    real clicks open View; the cursor rests on Status Bar, then on the disabled item, through its submenu when it is in
    one; the status bar's description segment and the kernel's (`ui.statusBar.get`) show the
    registry label, the disabled item's followed by " — " and its reason; Escape closes the menu and both are empty
    again. No command is sent."""
    rec = {"name": "View › a highlighted item's description", "spec": "01 §9.1 (the description segment); rulings F-55 to F-57"}
    try:
        # The disabled item: the first of View's own or of a submenu's that the tree shows so, with its reason. One is
        # sure: Centre on Pointer, at a view the pointer was never over (a view keeps its pointer's last place, so the
        # rows before this one may have left one at the Camera and the Drawing view).
        found, tree = [], {}
        for view_id in (None, "cameraView", "drawingView", "sideView", "topView"):
            if view_id:
                await e2e.run_cmd(t.s, "view.active.set", {"viewId": view_id})
            for _ in range(20):
                tree = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
                tree = (tree.get("result") or tree).get("root") or {}
                at_view = McpTable.menu_node(tree, ["View"]) or {}
                menus = [([], at_view)] + [([m.get("label")], m) for m in at_view.get("children") or []]
                found = [(path, c) for path, menu in menus for c in menu.get("children") or []
                         if c.get("commandId") and c.get("enabled") is False and c.get("reason")]
                if found or not view_id:
                    break
                await asyncio.sleep(0.25)
            if found:
                break
        status = McpTable.menu_node(tree, ["View", "Status Bar"]) or {}
        under, off = found[0] if found else ([], {})
        reason = off.get("reason")
        label = registry_label(off.get("commandId") or "")
        want_status = registry_label(status.get("commandId") or "")
        want_off = f"{label} \u2014 {reason}" if label and reason else None

        async def kernel() -> str | None:
            got = (await e2e.run_cmd(t.s, "ui.statusBar.get", {})).get("result") or {}
            return got.get("description")

        quiet = await kernel()
        if isinstance(t, McpTable):
            ok = (status.get("commandId") == "ui.statusBar.set" and want_status is not None
                  and want_off is not None and quiet == "")
            rec.update({"form": "mcp", "statusItem": {k: status.get(k) for k in ("label", "commandId")},
                        "disabledItem": {"under": under, **{k: off.get(k) for k in ("label", "commandId", "enabled", "reason")}},
                        "disabledItems": len(found),
                        "expected": [want_status, want_off], "kernelQuiet": quiet, "ok": ok})
            t.run.check(ok, f"D-39 {rec['name']}: the window tree names the commands and the reason the descriptions "
                            f"show; the kernel's description is empty ({rec['spec']})", rec)
        else:
            def shown():
                return t.cdp.js("document.querySelector('[data-tt-id=\"status.description\"]')?.textContent ?? null")
            before = shown()
            t.clear()
            h = front()
            bar = u32.GetMenu(h)
            labels = menu_labels(bar)
            i = labels.index("View")
            r = wintypes.RECT()
            if not u32.GetMenuItemRect(h, bar, i, ctypes.byref(r)):
                raise RuntimeError("native menu rectangle absent: View")
            click_screen((r.left + r.right) // 2, (r.top + r.bottom) // 2)
            view = u32.GetSubMenu(bar, i)

            def rest_on(menu, label: str) -> None:
                k = menu_labels(menu).index(label)
                q = wintypes.RECT()
                if not u32.GetMenuItemRect(h, menu, k, ctypes.byref(q)):
                    raise RuntimeError(f"native menu rectangle absent: {label}")
                # Resting on the item highlights it (no click: choosing it would run its command).
                u32.SetCursorPos((q.left + q.right) // 2 + 1, (q.top + q.bottom) // 2)
                time.sleep(0.15)
                u32.SetCursorPos((q.left + q.right) // 2, (q.top + q.bottom) // 2)

            async def wait_for(want):
                got = (None, None)
                for _ in range(30):
                    time.sleep(0.1)
                    got = (shown(), await kernel())
                    if got == (want, want):
                        break
                return got

            rest_on(view, "Status Bar")
            on_status = await wait_for(want_status)
            menu = view
            for name in under:
                rest_on(menu, name)
                time.sleep(0.6)  # the submenu opens after the system's hover delay
                menu = u32.GetSubMenu(menu, menu_labels(menu).index(name))
            rest_on(menu, off.get("label") or "")
            on_off = await wait_for(want_off)
            key(0x1B)
            key(0x1B)
            key(0x1B)
            time.sleep(0.5)
            after = (shown(), await kernel())
            sent = person_sent(t)
            ok = (want_status is not None and on_status == (want_status, want_status)
                  and want_off is not None and on_off == (want_off, want_off)
                  and after == (before, quiet) and sent == [])
            rec.update({"form": "os", "expected": [want_status, want_off], "onStatusBar": on_status,
                        "disabledItem": [*under, off.get("label")], "onDisabledItem": on_off, "before": [before, quiet], "afterClose": after, "sent": sent,
                        "ok": ok})
            t.run.check(ok, f"D-39 {rec['name']}: the status bar and the kernel show the highlighted item's registry "
                            f"label, a disabled item's with its reason, then nothing again; no command ({rec['spec']})",
                        rec)
    except Exception as ex:  # noqa: BLE001
        rec.update({"ok": False, "error": repr(ex)})
        t.run.check(False, f"D-39 {rec['name']}: ran", repr(ex))
    t.rows.append(rec)
    t.run.save("rows.json", t.rows)


# ----- M7 C7.1b: the Colour panel (03 §2; reviews/M7-design-colour-window.md §3, §7; ruling G-4) ------------------------

async def colour_rows(t: Table, bob: str) -> list:
    """Every commanded control of the Colour panel (M7 C7.1b): its buttons, its palette and style lists, a swatch, and
    the items of its context menu that send their command at once. The menu opens as the other panels' do: the OS form a
    real secondary click on the panel, the MCP form the `key` tool's Shift+F10 on it (E-48); the item's live reference is
    read from the rendered menu. The items that open a dialog or a question are the D-44 rows' (scripts/c43-d44-flows.py
    `colour_rows`). Every row is the colour family's (`--share colour`, the `colour gui` job, ruling G-4) and starts from
    the fixture: the palette "D39 Colours" (styles Day and Night; Red, Green and Spare) current, Red the current colour,
    and "D39 Second" beside it."""
    rows: list = []
    cmd = t.cmd
    ctx: dict = {}

    async def run(n, p):  # a step tolerated when it has nothing to do
        return await e2e.run_cmd(t.s, n, p)

    async def tree() -> dict:
        answer = await e2e.call(t.s, "inspect_ui", {"target": "window", "depth": 32})
        return (answer.get("result") or answer).get("root") or {}

    async def shown(ident, timeout=20.0):
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if McpTable.node(await tree(), ident) is not None:
                return True
            await asyncio.sleep(0.2)
        raise RuntimeError(f"the Colour panel does not show {ident}")

    async def palettes():
        return (await cmd("colour.palette.list", {"includeHidden": True})).get("palettes") or []

    async def swatches(pid):
        return (await cmd("colour.swatch.list", {"paletteId": pid})).get("swatches") or []

    async def fixture():
        if "before" not in ctx:
            ctx["before"] = {p["id"] for p in await palettes()}
        await run("colour.editor.close", {"commit": False})
        for p in await palettes():
            if p["id"] not in ctx["before"]:
                await run("colour.palette.delete", {"paletteId": p["id"], "confirm": True})
        await run("colour.swatchNames.set", {"visible": True})
        made = await cmd("colour.palette.create", {
            "name": "D39 Colours", "styles": ["Day", "Night"], "makeCurrent": True, "swatches": [
                {"name": "Red", "values": {"Day": {"rgba": "#FF0000FF"}, "Night": {"rgba": "#800000FF"}}},
                {"name": "Green", "value": {"rgba": "#00FF00FF"}},
                {"name": "Spare", "value": {"rgba": "#808080FF"}}]})
        ctx["pal"] = made.get("paletteId")
        ctx["day"], ctx["night"] = (made.get("styleIds") or [None, None])[:2]
        ctx["red"], ctx["green"], ctx["spare"] = (made.get("colourIds") or [None, None, None])[:3]
        second = await cmd("colour.palette.create", {"name": "D39 Second", "makeCurrent": False,
                                                     "swatches": [{"name": "Blue", "value": {"rgba": "#0000FFFF"}}]})
        ctx["pal2"] = second.get("paletteId")
        await cmd("colour.palette.select", {"paletteId": ctx["pal"]})
        await cmd("colour.style.select", {"paletteId": ctx["pal"], "styleId": ctx["day"]})
        await cmd("colour.current.set", {"colourId": ctx["red"]})
        await cmd("window.panel.set", {"panelId": "colour", "visible": True, "floating": False, "focus": True})
        await shown(f"colour.swatch.{ctx['red']}")
        await asyncio.sleep(0.5)

    def setup(*steps):
        async def go():
            await fixture()
            for st in steps:
                await st()
            await asyncio.sleep(0.4)
        return go

    async def state():
        tr = await tree()
        names = McpTable.node(tr, "colour.showNames") or {}
        styles = (await run("colour.style.list", {"paletteId": ctx["pal"]})).get("result") or {}
        cur = await cmd("colour.current.get", {})
        hist = (await run("edit.history.get", {})).get("result") or {}
        return {"palettes": sorted((p["id"], p.get("name")) for p in await palettes()),
                "current": [cur.get("paletteId"), cur.get("colourId"), cur.get("styleId")],
                "swatches": [(s.get("colourId"), s.get("name"), s.get("kind"), s.get("deformable"))
                             for s in await swatches(ctx["pal"])],
                "styles": [(s.get("id") or s.get("styleId"), s.get("name")) for s in styles.get("styles") or []],
                "names": names.get("checked"),
                # The editor's window is open: its editor, or texture properties for a texture (design note 3 §4.5).
                "editor": any(McpTable.node(tr, i) is not None for i in ("colourEditor.ok", "textureProperties.ok")),
                "editing": (McpTable.node(tr, "colourEditor.name") or {}).get("value"),
                "history": [hist.get("position"), hist.get("total")]}

    def new_swatch(kind):
        """One more swatch, of this kind, right after the swatch that was current (03 §5.1), and now current."""
        def effect(b, a, _k):
            had = [s[0] for s in b["swatches"]]
            new = [(i, s) for i, s in enumerate(a["swatches"]) if s[0] not in had]
            return (len(new) == 1 and new[0][1][2] == kind and [s[0] for s in a["swatches"] if s[0] in had] == had
                    and new[0][0] == had.index(b["current"][1]) + 1 and a["current"][1] == new[0][1][0])
        return effect

    async def editor_closed():
        await run("colour.editor.close", {"commit": False})

    base = {"setup": setup(), "state": state, "family": "colour"}
    def editing(key):
        async def go():
            await cmd("colour.editor.open", {"colourId": ctx[key]})
            await shown("colourEditor.ok")
            await asyncio.sleep(0.5)
        return go

    EDITOR_WAIT = 3.0  # seconds from the click to the state read of a row that opens the colour editor's window
    pal = lambda: {"paletteId": ctx["pal"]}  # noqa: E731

    # ----- the panel's buttons (03 §2.2; design note 3 §3.1) -----------------------------------------------------------
    rows.append({**base, "name": "Colour panel › Add Colour",
                 "spec": f"{spec_line('colour.swatch.create')}; 03 §2.2, §3.1",
                 "action": ("dom", "colour.addColour"),
                 "expect": lambda b: ("colour.swatch.create", {**pal(), "kind": "solid"}),
                 "undoOf": "colour.swatch.create", "effect": new_swatch("solid"),
                 "disabled": ("dom", "colour.addColour")})
    rows.append({**base, "name": "Colour panel › Edit Colour…",
                 "spec": f"{spec_line('colour.editor.open')}; 03 §2.2, §6.3",
                 "action": ("dom", "colour.editColour"),
                 "expect": lambda b: ("colour.editor.open", {"colourId": ctx["red"]}),
                 "label": None, "effect": lambda b, a, k: a["editor"] and not b["editor"],
                 # The first editor of a run opens its window cold: 0.8 s was short once on a macOS runner (run
                 # 49436394001, the command sent, the window not yet in the tree).
                 "wait": EDITOR_WAIT, "after": editor_closed, "disabled": ("dom", "colour.editColour")})
    rows.append({**base, "name": "Colour panel › Delete Colour",
                 "spec": f"{spec_line('colour.swatch.delete')}; 03 §2.2, §3.4",
                 "action": ("dom", "colour.deleteColour"),
                 "setup": setup(lambda: cmd("colour.current.set", {"colourId": ctx["spare"]})),
                 "expect": lambda b: ("colour.swatch.delete", {"colourId": ctx["spare"]}),
                 "undoOf": "colour.swatch.delete",
                 "effect": lambda b, a, k: ctx["spare"] not in [s[0] for s in a["swatches"]],
                 "disabled": ("dom", "colour.deleteColour")})
    rows.append({**base, "name": "Colour panel › Show Colour Names",
                 "spec": f"{spec_line('colour.swatchNames.set')}; 03 §2.3",
                 "action": ("dom", "colour.showNames"),
                 "expect": lambda b: ("colour.swatchNames.set", {"visible": not b["names"]}),
                 "label": None, "toggle": True, "effect": lambda b, a, k: a["names"] == (not b["names"]),
                 # The names are the window's display (scope ui, no project needed): available without a project.
                 "disabled": None})

    # ----- the lists and a swatch (03 §2.1, §2.4, §5.2) ----------------------------------------------------------------
    rows.append({**base, "name": "Colour panel › palette list",
                 "spec": f"{spec_line('colour.palette.select')}; 03 §2.1",
                 "action": lambda: ("select", "colour.palette", ctx["pal2"]),
                 "expect": lambda b: ("colour.palette.select", {"paletteId": ctx["pal2"]}),
                 "label": None, "effect": lambda b, a, k: a["current"][0] == ctx["pal2"],
                 "disabled": ("dom", "colour.palette")})

    # The style row samples the picture too (ruling G-27 item 1): a rectangle of Bob's drawing painted Red is #FF0000 in
    # Day and #800000 in Night, read from the Drawing view's own capture. A row that read the state alone passed while
    # the artwork stayed in Day.
    async def red_zone():
        r = await cmd("draw.rectangle.add", {"from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40}, "layer": "new"})
        await cmd("colour.paint.apply", {"objectIds": (r.get("zoneIds") or [None])[:1], "colourId": ctx["red"]})
        await cmd("window.panel.set", {"panelId": "drawingView", "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": "drawingView"})
        await cmd("draw.selection.set", {"by": "none"})
        await shown("colour.style")
        if (await drawn_reds())["day"] < 500:
            raise RuntimeError("the Drawing view does not show the red rectangle")

    async def drawn_reds() -> dict:
        """How many pixels of the Drawing view's capture are Red as Day draws it and as Night draws it: the capture is
        taken again until two in a row agree (the canvas draws a change some frames after its command), at most 10 s."""
        last = None
        for _ in range(20):
            png = c42.png_of(await e2e.run_cmd(t.s, "inspect.screenshot", {"target": "drawingView"}))
            if png is None:
                raise RuntimeError("no capture of the Drawing view")
            _w, _h, ch, px = c42.png_rgba(png)
            got = {"day": 0, "night": 0}
            for line in px:
                for x in range(0, len(line), ch):
                    if line[x + 1] <= 8 and line[x + 2] <= 8:
                        got["day"] += line[x] >= 247
                        got["night"] += 120 <= line[x] <= 136
            if got == last:
                return got
            last = got
            await asyncio.sleep(0.4)
        raise RuntimeError(f"the Drawing view's picture does not settle: {last}")

    async def style_state():
        return {**await state(), "drawn": await drawn_reds()}

    async def unpainted():
        # The style change, the paint and the rectangle undone: Bob's drawing as the fixture left it.
        await run("edit.undo", {"steps": 3})

    rows.append({**base, "name": "Colour panel › style list",
                 "spec": f"{spec_line('colour.style.select')}; 03 §5.2, §1.5",
                 "setup": setup(red_zone), "state": style_state, "after": unpainted,
                 "action": lambda: ("select", "colour.style", ctx["night"]),
                 "expect": lambda b: ("colour.style.select", {"paletteId": ctx["pal"], "styleId": ctx["night"]}),
                 # The scene's style is the document's (03 §5.2): one undo step. The artwork changes with it: as many
                 # pixels in Night's red as there were in Day's, and none of Day's left.
                 "label": "Style Change",
                 "effect": lambda b, a, k: (a["current"][2] == ctx["night"] and b["drawn"]["night"] == 0
                                            and a["drawn"]["day"] == 0
                                            and a["drawn"]["night"] >= 0.95 * b["drawn"]["day"]),
                 "disabled": ("dom", "colour.style")})
    rows.append({**base, "name": "Colour panel › a swatch (click)",
                 "spec": f"{spec_line('colour.current.set')}; 03 §2.4",
                 "action": lambda: ("dom", f"colour.swatch.{ctx['green']}"),
                 "expect": lambda b: ("colour.current.set", {"colourId": ctx["green"]}),
                 "label": None, "effect": lambda b, a, k: a["current"][1] == ctx["green"],
                 "disabled": None})
    # The open editor re-targets itself to the swatch selected (03 §6.3, lines 487-489; C71B-R1B-02).
    rows.append({**base, "name": "Colour panel › a swatch (click) with the colour editor open",
                 "spec": f"{spec_line('colour.current.set')}; 03 §6.3",
                 "setup": setup(editing("red")),
                 "action": lambda: ("dom", f"colour.swatch.{ctx['green']}"),
                 "expect": lambda b: ("colour.current.set", {"colourId": ctx["green"]}),
                 "label": None,
                 "effect": lambda b, a, k: (b["editing"] == "Red" and a["editing"] == "Green" and a["editor"]
                                            and a["current"][1] == ctx["green"]),
                 "wait": EDITOR_WAIT, "after": editor_closed, "disabled": None})

    # ----- the context menu's items that send at once (03 §2.2; design note 3 §3.5) -----------------------------------
    def menu_row(item, label, command, params, effect, *steps, undo=True, after=None, spec="03 §2.2", wait=None):
        rows.append({**base, "name": f"Colour panel context menu › {label}", "spec": f"{spec_line(command)}; {spec}",
                     "action": ("context", "colour", f"colour.contextMenu.{item}"),
                     "expect": lambda b: (command, params() if callable(params) else params),
                     **({"undoOf": command} if undo else {"label": None}),
                     "setup": setup(*steps), "effect": effect, "disabled": None,
                     **({"after": after} if after else {}), **({"wait": wait} if wait else {})})

    menu_row("addColour", "Add Colour", "colour.swatch.create", lambda: {**pal(), "kind": "solid"},
             new_swatch("solid"))
    menu_row("editColour", "Edit Colour…", "colour.editor.open", lambda: {"colourId": ctx["red"]},
             lambda b, a, k: a["editor"] and not b["editor"], undo=False, after=editor_closed, spec="03 §2.2, §6.3",
             wait=EDITOR_WAIT)
    menu_row("deleteColour", "Delete Colour", "colour.swatch.delete", lambda: {"colourId": ctx["spare"]},
             lambda b, a, k: ctx["spare"] not in [s[0] for s in a["swatches"]],
             lambda: cmd("colour.current.set", {"colourId": ctx["spare"]}))
    menu_row("showNames", "Show Colour Names", "colour.swatchNames.set", {"visible": False},
             lambda b, a, k: a["names"] is False and b["names"] is True, undo=False, spec="03 §2.3")
    menu_row("duplicatePalette", "Duplicate Palette", "colour.palette.duplicate", pal,
             lambda b, a, k: len(a["palettes"]) == len(b["palettes"]) + 1, spec="03 §2.2, §11")
    menu_row("duplicateStyle", "Duplicate Style", "colour.style.duplicate",
             lambda: {**pal(), "styleId": ctx["day"]},
             lambda b, a, k: len(a["styles"]) == len(b["styles"]) + 1, spec="03 §2.2, §5.3")
    menu_row("deleteStyle", "Delete Style", "colour.style.delete", lambda: {**pal(), "styleId": ctx["night"]},
             lambda b, a, k: ctx["night"] not in [s[0] for s in a["styles"]],
             lambda: cmd("colour.style.select", {"paletteId": ctx["pal"], "styleId": ctx["night"]}), spec="03 §2.2, §5.3")
    menu_row("autoUpdate", "Auto Colour Update", "colour.autoColourUpdate.set", {"enabled": True},
             lambda b, a, k: a["history"] != b["history"],
             lambda: run("colour.autoColourUpdate.set", {"enabled": False}), spec="03 §2.2, §12")
    async def spare_missing():
        # A zone of Bob's drawing painted Spare, then Spare deleted: its colour is missing (03 §15).
        r = await cmd("draw.rectangle.add", {"from": {"x": -20, "y": -20}, "to": {"x": 20, "y": 20}, "layer": "new"})
        await cmd("colour.paint.apply", {"objectIds": (r.get("zoneIds") or [None])[:1], "colourId": ctx["spare"]})
        await cmd("colour.swatch.delete", {"colourId": ctx["spare"]})

    async def unmade():
        # The rectangle, its paint, the deletion and the recovery undone: Bob's drawing as the fixture left it.
        await run("edit.undo", {"steps": 4})
    menu_row("recover", "Recover Colours", "colour.recovery.run", {"all": True},
             lambda b, a, k: len(a["palettes"]) >= len(b["palettes"]) and a["history"] != b["history"],
             spare_missing, after=unmade, spec="03 §2.2, §15")

    # ----- the items that open the system file choice (03 §2.2, §3.6, §8.1): a real click, then a typed path and Enter
    # in the operating system's own dialog, which only real input reaches -----------------------------------------------
    def cloth_png():
        png = t.work / "d39-cloth.png"
        if not png.exists():
            import struct
            import zlib

            def chunk(kind, data):
                body = kind + data
                return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
            rows_px = b"".join(b"\x00" + bytes([200, 60, 40, 255] * 8) for _ in range(8))
            png.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 6, 0, 0, 0))
                            + chunk(b"IDAT", zlib.compress(rows_px)) + chunk(b"IEND", b""))
        return png

    def typed_file(path_of):
        async def go():
            await asyncio.sleep(1.5)
            type_path(path_of())
            key(0x0D)
            await asyncio.sleep(1.0)
        return go

    def same_file(a, b):
        return a is not None and os.path.normcase(os.path.abspath(str(a))) == os.path.normcase(os.path.abspath(str(b)))

    def texture_sent(sent, before):
        q = (sent[0].get("params") or {}) if len(sent) == 1 else {}
        return (len(sent) == 1 and sent[0].get("command") == "colour.swatch.create"
                and q.get("paletteId") == ctx["pal"] and q.get("kind") == "texture"
                and same_file((q.get("value") or {}).get("image"), cloth_png()))

    picker = ("the system file choice is the operating system's own dialog (a typed path), which only real input "
              "reaches; an agent passes the path as the command's parameter")
    texture = {**base, "spec": f"{spec_line('colour.swatch.create')}; 03 §2.2, §8.1",
               "post_click": typed_file(cloth_png),
               "expect": lambda b: ("colour.swatch.create", {}), "sentMatch": texture_sent,
               "label": "Add Texture", "effect": new_swatch("texture"),
               "disabled": None, "osOnly": True, "mcpReason": picker}
    rows.append({**texture, "name": "Colour panel › Add Texture…", "action": ("dom", "colour.addTexture")})
    rows.append({**texture, "name": "Colour panel context menu › Add Texture…",
                 "action": ("context", "colour", "colour.contextMenu.addTexture")})

    def import_file():
        return t.work / "d39-import.animpal"

    async def exported():
        await cmd("colour.palette.export", {"paletteIds": [ctx["pal2"]], "path": str(import_file()), "overwrite": True})

    def import_sent(sent, before):
        q = (sent[0].get("params") or {}) if len(sent) == 1 else {}
        return (len(sent) == 1 and sent[0].get("command") == "colour.palette.import"
                and same_file(q.get("path"), import_file()) and q.get("onIdConflict") == "copy")

    rows.append({**base, "name": "Colour panel context menu › Import Palette…",
                 "spec": f"{spec_line('colour.palette.import')}; 03 §2.2, §3.6 item 4",
                 "action": ("context", "colour", "colour.contextMenu.importPalette"),
                 "post_click": typed_file(import_file), "setup": setup(exported),
                 "expect": lambda b: ("colour.palette.import", {}), "sentMatch": import_sent,
                 "undoOf": "colour.palette.import",
                 # The file's palette id is the project's ("D39 Second"): imported as a copy (03 §3.6 item 4).
                 "effect": lambda b, a, k: len(a["palettes"]) == len(b["palettes"]) + 1,
                 "disabled": None, "osOnly": True, "mcpReason": picker, "wait": 2.0})

    # ----- the Edit Texture tool's Copy and Paste Fill Mapping (03 §8.4; design note 3 §6), in the Drawing view's
    # menu: two zones of Bob's drawing filled with Green as a linear gradient, of different sizes so their default
    # mappings differ (A wide on the left, B narrow on the right); A selected with the tool (its target), and B's mapping
    # copied first by the runner. Copy is judged by a dry-run paste onto B (nothing changes while the clipboard holds
    # B's own mapping); Paste by A's mapping, which becomes B's -----------------------------------------------------
    async def fill_target():
        await cmd("colour.swatch.set", {"colourId": ctx["green"], "kind": "linearGradient"})
        a = await cmd("draw.rectangle.add", {"from": {"x": -190, "y": -30}, "to": {"x": -110, "y": 30}, "layer": "new"})
        b = await cmd("draw.rectangle.add", {"from": {"x": 130, "y": -15}, "to": {"x": 170, "y": 15}, "layer": "new"})
        zones = [(a.get("zoneIds") or [None])[0], (b.get("zoneIds") or [None])[0]]
        painted = (await cmd("colour.paint.apply", {"objectIds": zones, "colourId": ctx["green"]})).get("painted") or []
        if len(painted) != 2:
            raise RuntimeError(f"the two zones were not painted: {painted}")
        ctx["fd"] = painted[0].get("drawingId")
        ctx["fa"], ctx["fb"] = painted[0].get("objectId"), painted[1].get("objectId")
        await cmd("colour.fillMapping.get", {"drawingId": ctx["fd"], "objectId": ctx["fb"], "toClipboard": True})
        await cmd("window.panel.set", {"panelId": "drawingView", "visible": True, "focus": True})
        await cmd("view.active.set", {"viewId": "drawingView"})
        await cmd("tool.active.set", {"toolId": "editTexture"})
        await cmd("draw.selection.set", {"by": "ids", "ids": [ctx["fa"]], "mode": "replace"})
        await shown("drawingView.canvas")
        await asyncio.sleep(0.8)

    async def fill_state():
        dry = await e2e.call(t.s, "run_command", {"id": "colour.fillMapping.set", "dryRun": True, "params": {
            "drawingId": ctx["fd"], "objectIds": [ctx["fb"]], "mapping": "clipboard"}})
        dry = dry.get("result") or dry
        matrices = {}
        for k in ("fa", "fb"):
            got = await run("colour.fillMapping.get", {"drawingId": ctx["fd"], "objectId": ctx[k]})
            matrices[k] = (got.get("result") or {}).get("matrix")
        return {"pasteOntoB": len(((dry.get("result") or dry).get("changed")) or []), **matrices}

    async def tool_back():
        await run("tool.active.set", {"toolId": "select"})

    fill = {**base, "setup": setup(fill_target), "state": fill_state, "disabled": None, "after": tool_back}
    rows.append({**fill, "name": "Drawing view context menu › Copy Fill Mapping",
                 "spec": f"{spec_line('colour.fillMapping.get')}; 03 §8.4; M7 design note 3 §6",
                 "action": ("context", "drawingView.canvas", "drawingView.drawingMenu.fillMapping.copy"),
                 "expect": lambda b: ("colour.fillMapping.get", {"drawingId": ctx["fd"], "objectId": ctx["fa"],
                                                                 "toClipboard": True}),
                 "label": None,
                 # B's own mapping pasted onto B changes nothing; A's (copied) changes it.
                 "effect": lambda b, a, k: b["pasteOntoB"] == 0 and a["pasteOntoB"] == 1})
    rows.append({**fill, "name": "Drawing view context menu › Paste Fill Mapping",
                 "spec": f"{spec_line('colour.fillMapping.set')}; 03 §8.4; M7 design note 3 §6",
                 "action": ("context", "drawingView.canvas", "drawingView.drawingMenu.fillMapping.paste"),
                 "expect": lambda b: ("colour.fillMapping.set", {"drawingId": ctx["fd"], "objectIds": [ctx["fa"]],
                                                                 "mapping": "clipboard"}),
                 "undoOf": "colour.fillMapping.set",
                 "effect": lambda b, a, k: a["fa"] == b["fb"] != b["fa"]})

    # ----- the colour editor's own window (03 §6; design note 3 §4): the OS form clicks in that window, the MCP form
    # runs what the control declares in the window's tree (the host nests the editor's tree in the main window's) -----
    def ed(ident, value=None):
        if isinstance(t, McpTable):
            return lambda: ("dom", ident) if value is None else ("select", ident, value)
        return lambda: ("editor", ident) if value is None else ("editorSelect", ident, value)

    async def green_gradient():
        await cmd("colour.swatch.set", {"colourId": ctx["green"], "kind": "linearGradient"})

    def kind_of(key, s):
        return next((w[2] for w in s["swatches"] if w[0] == ctx[key]), None)

    def deformable_of(key, s):
        return next((w[3] for w in s["swatches"] if w[0] == ctx[key]), None)

    rows.append({**base, "name": "Colour editor › Kind (list)", "spec": f"{spec_line('colour.swatch.set')}; 03 §6.2",
                 "action": ed("colourEditor.kind", "gradient"), "setup": setup(editing("green")),
                 "expect": lambda b: ("colour.swatch.set", {"colourId": ctx["green"], "kind": "linearGradient"}),
                 "undoOf": "colour.swatch.set",
                 "effect": lambda b, a, k: kind_of("green", a) == "linearGradient" != kind_of("green", b),
                 "after": editor_closed, "disabled": None})
    rows.append({**base, "name": "Colour editor › Shape (list)", "spec": f"{spec_line('colour.swatch.set')}; 03 §6.2, §7.1",
                 "action": ed("colourEditor.shape", "radialGradient"),
                 "setup": setup(green_gradient, editing("green")),
                 "expect": lambda b: ("colour.swatch.set", {"colourId": ctx["green"], "kind": "radialGradient"}),
                 "undoOf": "colour.swatch.set",
                 "effect": lambda b, a, k: kind_of("green", a) == "radialGradient" and kind_of("green", b) == "linearGradient",
                 "after": editor_closed, "disabled": None})
    # A session of the editor is one edit, committed at its close (03 §5.3, lines 424-425; C71B-R1B-03): OK sends the
    # close, whose notice makes the editor send one `colour.swatch.set` with everything the person changed.
    def closed_with(key, changed):
        def match(sent, _before):
            # The editor asks whether a typed name is free (a dry run); what it sends is the rest.
            return [c for c in sent if not c.get("dryRun")] == [{"command": "colour.editor.close", "params": {"commit": True}},
                                                                {"command": "colour.swatch.set",
                                                                 "params": {"colourId": ctx[key], **changed}}]
        return match

    async def flag_then_ok():
        t.editor_click("colourEditor.deformable")
        await asyncio.sleep(0.3)
        return t.editor_click("colourEditor.ok") + " (after a real click on Deformable by bones)"
    rows.append({**base, "name": "Colour editor › Deformable by bones, then OK",
                 "spec": f"{spec_line('colour.swatch.set')}; 03 §6.2, §8.5",
                 "action": ("none",), "custom": flag_then_ok, "setup": setup(green_gradient, editing("green")),
                 "expect": lambda b: ("colour.swatch.set", {}), "sentMatch": closed_with("green", {"deformable": True}),
                 # The step names what changed (03 §6.2): the deformable flag alone.
                 "label": "Change Deformable Attribute",
                 "effect": lambda b, a, k: deformable_of("green", a) is True and deformable_of("green", b) is False,
                 "wait": EDITOR_WAIT, "after": editor_closed, "disabled": None, "osOnly": True,
                 "mcpReason": "the flag is part of the editor's one edit, sent at OK after a person's click; an agent "
                              "sets it with colour.swatch.set {deformable}"})

    # A swatch clicked while the editor holds an edit (ruling G-28 item 1): the edit is committed to the colour it was
    # made on, as one step, and the editor goes on with the colour clicked.
    async def edit_then_swatch():
        t.editor_click("colourEditor.area")
        await asyncio.sleep(0.3)
        t.editor_click("colourEditor.deformable")
        await asyncio.sleep(0.3)
        return ("a real click in the colour area and on Deformable by bones; "
                + t.click(f"colour.swatch.{ctx['green']}"))

    def edit_kept(sent, _before):
        by = {c["command"]: c.get("params") or {} for c in sent}
        kept = by.get("colour.swatch.set") or {}
        return (len(sent) == 2 and by.get("colour.current.set") == {"colourId": ctx["green"]}
                and kept.get("colourId") == ctx["red"] and kept.get("deformable") is True
                and str(kept.get("rgba", "#FF0000FF")).upper() != "#FF0000FF")

    async def values_state():
        async def day(key):
            got = (await cmd("colour.swatch.get", {"colourId": ctx[key]})).get("swatch") or {}
            return ((got.get("values") or {}).get(ctx["day"]) or {}).get("rgba")
        return {**await state(), "red": await day("red"), "green": await day("green")}
    rows.append({**base, "name": "Colour panel › a swatch (click) with an edit pending in the colour editor",
                 "spec": f"{spec_line('colour.current.set')}; 03 §5.3, §6.3",
                 "action": ("none",), "custom": edit_then_swatch, "setup": setup(editing("red")), "state": values_state,
                 "expect": lambda b: ("colour.current.set", {"colourId": ctx["green"]}), "sentMatch": edit_kept,
                 "label": "Edit Colour",
                 "effect": lambda b, a, k: (b["red"] == "#FF0000FF" != a["red"] and a["green"] == b["green"]
                                            and deformable_of("red", a) is True and deformable_of("green", a) is False
                                            and a["editing"] == "Green" and a["editor"]
                                            and a["current"][1] == ctx["green"]),
                 "wait": EDITOR_WAIT, "after": editor_closed, "disabled": None, "osOnly": True,
                 "mcpReason": "the pending edit is a person's, made in the editor's window; an agent changes a colour with "
                              "colour.swatch.set and the current colour with colour.current.set, one call each"})
    for button, label, commit in (("ok", "OK", True), ("cancel", "Cancel", False)):
        rows.append({**base, "name": f"Colour editor › {label}", "spec": f"{spec_line('colour.editor.close')}; 03 §6.3",
                     "action": ed(f"colourEditor.{button}"), "setup": setup(editing("red")),
                     "expect": (lambda c: lambda b: ("colour.editor.close", {"commit": c}))(commit),
                     "label": None, "effect": lambda b, a, k: b["editor"] and not a["editor"],
                     "after": editor_closed, "disabled": None})

    async def name_typed():
        t.editor_click("colourEditor.name")
        await asyncio.sleep(0.2)
        key(0x41, 0x11)  # Ctrl+A: the field's text selected
        type_text("Crimson")
        key(0x0D)
        await asyncio.sleep(0.3)
        t.editor_click("colourEditor.deformable")
        await asyncio.sleep(0.3)
        return ("a real click in the editor's name field, Ctrl+A, the typed name and Enter; a real click on Deformable "
                "by bones; " + t.editor_click("colourEditor.ok"))
    rows.append({**base, "name": "Colour editor › Name (typed) and Deformable, then OK: one step",
                 "spec": f"{spec_line('colour.swatch.set')}; 03 §5.3, §6.2",
                 "action": ("none",), "custom": name_typed, "setup": setup(editing("red")),
                 "expect": lambda b: ("colour.swatch.set", {}),
                 "sentMatch": closed_with("red", {"name": "Crimson", "deformable": True}),
                 "label": "Edit Colour",
                 "effect": lambda b, a, k: (any(w[0] == ctx["red"] and w[1] == "Crimson" for w in a["swatches"])
                                            and deformable_of("red", a) is True),
                 "wait": EDITOR_WAIT, "after": editor_closed, "disabled": None, "osOnly": True,
                 "mcpReason": "a typed name is the person's keyboard in the editor's field; an agent sets the name "
                              "with the command the editor sends (colour.swatch.set {name})"})

    # ----- texture properties (03 §8.2; design note 3 §4.5): the editor's page for a texture swatch -------------------
    async def cloth():
        png = t.work / "d39-cloth.png"
        if not png.exists():
            import struct
            import zlib

            def chunk(kind, data):
                body = kind + data
                return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
            rows_px = b"".join(b"\x00" + bytes([200, 60, 40, 255] * 8) for _ in range(8))
            png.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 6, 0, 0, 0))
                            + chunk(b"IDAT", zlib.compress(rows_px)) + chunk(b"IEND", b""))
        made = await cmd("colour.swatch.create", {"paletteId": ctx["pal"], "name": "Cloth", "kind": "texture",
                                                  "value": {"image": str(png)}, "makeCurrent": False})
        ctx["cloth"] = made.get("colourId")
        await cmd("colour.editor.open", {"colourId": ctx["cloth"]})
        await shown("textureProperties.ok")
        await asyncio.sleep(0.5)

    async def tile_then_ok():
        t.editor_click("textureProperties.tile")
        await asyncio.sleep(0.3)
        return t.editor_click("textureProperties.ok") + " (after a real click on Tile)"

    async def cloth_state():
        got = await run("colour.swatch.get", {"colourId": ctx["cloth"]})
        value = (((got.get("result") or {}).get("swatch") or {}).get("values") or {}).get(ctx["day"]) or {}
        return {**await state(), "tile": value.get("tile")}

    def cloth_set(sent, before):
        return (len(sent) == 2 and sent[0].get("command") == "colour.swatch.set"
                and (sent[0].get("params") or {}).get("colourId") == ctx["cloth"]
                and (sent[0].get("params") or {}).get("tile") is False
                and sent[1] == {"command": "colour.editor.close", "params": {"commit": False}})
    rows.append({**base, "name": "Texture properties › OK (after a change)",
                 "spec": f"{spec_line('colour.swatch.set')}; 03 §8.2",
                 "action": ("none",), "custom": tile_then_ok, "setup": setup(cloth),
                 "expect": lambda b: ("colour.swatch.set", {}), "sentMatch": cloth_set,
                 # A texture's properties are one step, named for the texture (03 §8.2). The value stored is judged, not
                 # only the window's closing (ruling G-25 item 14).
                 "state": cloth_state, "label": "Edit Texture",
                 "effect": lambda b, a, k: (b["editor"] and not a["editor"] and b["tile"] is True
                                            and a["tile"] is False),
                 "after": editor_closed, "disabled": None, "osOnly": True,
                 "mcpReason": "OK sends what the person changed in the page first (a click on Tile); an agent sets "
                              "the texture with colour.swatch.set {tile}"})
    rows.append({**base, "name": "Texture properties › Cancel", "spec": f"{spec_line('colour.editor.close')}; 03 §8.2",
                 "action": ed("textureProperties.cancel"), "setup": setup(cloth),
                 "expect": lambda b: ("colour.editor.close", {"commit": False}),
                 "label": None, "effect": lambda b, a, k: b["editor"] and not a["editor"],
                 "after": editor_closed, "disabled": None})
    return rows


#: M7 C7.2b: the effect page's numbers (06 §3.2-§3.6; desktop/src/effects/effectModel.ts): its type and parameter, the
#: name a row has, the text typed and its value, a text out of range, the parameters the row's effect has beside it, and
#: the end of its slider.
FX_NUMBERS = (
    *(("colourTransform", f"mult{c}", f"Multiply {c}", "0.5", 0.5, "1.5", {}, (0, 1)) for c in ("Red", "Green", "Blue", "Alpha")),
    *(("colourTransform", f"add{c}", f"Add {c}", "40", 40, "300", {}, (-255, 255)) for c in ("Red", "Green", "Blue", "Alpha")),
    ("dropShadow", "opacity", "Opacity", "30", 30, "101", {"opacity": 60}, (0, 100)),
    ("blur", "radius", "Radius", "12.5", 12.5, "101", {"radius": 30}, (0, 100)),
    ("blur", "angle", "Angle", "90", 90, "361", {"radius": 30, "radial": False, "angle": 20}, (0, 360)),
    ("shake", "waveTime", "Wave Time", "12", 12, "0", {"waveTime": 5}, (1, 60)),
    ("shake", "decayHalfLifeFrames", "Half-life", "7.5", 7.5, "0", {"decayHalfLifeFrames": 20}, (0.1, 60)),
    ("shake", "amplitude", "Amplitude", "1.5", 1.5, "101", {"amplitude": 10}, (0, 100)),
)
#: The parameters with a function of their own (06 §4.1).
FX_ANIMATED = frozenset(p for _, p, *_ in FX_NUMBERS) - {"opacity", "waveTime", "decayHalfLifeFrames"}
#: A Drop Shadow's place (06 §3.4): the field, its row's name, the text typed, what it sends, a text out of range.
FX_SHADOW = (
    ("x", "Offset X", "1.5", {"offset": {"x": 1.5, "y": 0}}, None),
    ("y", "Offset Y", "-2", {"offset": {"x": 0, "y": -2}}, None),
    ("scaleX", "Scale X", "2", {"scale": {"x": 2, "y": 1}}, None),
    ("scaleY", "Scale Y", "0.5", {"scale": {"x": 1, "y": 0.5}}, None),
    ("skew", "Skew", "20", {"skew": 20}, "95"),
)
#: Their sliders (ruling G-46 item 3): the least and the most, and the share of the way a row slides to.
FX_SHADOW_SLIDERS = {"x": (-12, 12, 0.56), "y": (-12, 12, 0.45), "scaleX": (-4, 4, 0.72), "scaleY": (-4, 4, 0.56), "skew": (-80, 80, 0.6)}


#: M7 C7.3b: the numbers of a particle effect's page (06 §3.8.3, §3.8.4; desktop/src/effects/particleModel.ts) for a block
#: of hail: the control, the text typed and its value, a text out of range, the value before, and its slider's ends and
#: the share of the way a row slides to (None: a field alone).
PARTICLE_FIELDS = (
    ("intensity", "40", 40, "1000", 10, (0, 300, 0.3)), ("scale", "50", 50, "200", 100, (0, 199, 0.3)),
    ("bounciness", "60", 60, "100", 35, (0, 99, 0.7)), ("speedMin", "10", 10, "200", 24, (0, 100, 0.1)),
    ("speedMax", "60", 60, "200", 32, (0, 100, 0.6)), ("directionEW", "400", 400, "1001", 0, (-1000, 1000, 0.7)),
    ("directionNS", "-500", -500, "-1001", -1000, (-1000, 1000, 0.3)),
    ("directionFB", "250", 250, "1001", 0, (-1000, 1000, 0.3)), ("maxParticles", "500", 500, "-1", 1000, (0, 3000, 0.6)),
    ("lifetimeFrames", "48", 48, "513", 100, (-1, 240, 0.7)), ("areaWidth", "500", 500, "2000", 1600, (0, 1999, 0.4)),
    ("areaHeight", "500", 500, "2000", 1200, (0, 1999, 0.3)), ("areaDepth", "900", 900, "2000", 600, (0, 1999, 0.6)),
    ("floorLevel", "300", 300, "2000", 170, (0, 1999, 0.4)), ("firstFrame", "3", 3, "30", 1, None),
    ("duration", "12", 12, "0", 24, None), ("simulationStart", "-40", -40, "5", 1, (-998, 1, 0.5)),
)


def particle_rows(h) -> list:
    """A particle effect in the window (M7 C7.3b; design note 7): every control of its page, its blocks on the Timeline
    and the Effect preview panel. `h` holds the effects' helpers (`effects_rows`), whose family these rows are; each
    starts from an effect of its own on frames 1 to 24 at frame 5."""
    rows: list = []
    t, cmd, ctx, mcp, shown, present = h.t, h.cmd, h.ctx, h.mcp, h.shown, h.present
    cov = _COVERAGE
    num = lambda v: isinstance(v, (int, float)) and not isinstance(v, bool)  # noqa: E731
    PAGE, P = "properties.effect", "Particle page"

    async def made(type_="hail", variant=None, values=None, splits=(), keys=()):
        """The row's effect `ctx["fx"]` with one block of `type_` (`ctx["blk"]`: the one at frame 5), split at `splits`."""
        await h.cleared()
        fx_type = next(k for k, v in cov.PARTICLE_TYPES.items() if type_ in v)
        got = await cmd("fx.create", {"type": fx_type, "name": "D39 Effect", "startFrame": 1, "duration": 24})
        ctx["fx"] = (got.get("effectIds") or [None])[0]
        first = (await cmd("fx.block.get", {"effectId": ctx["fx"], "frame": 5}))["id"]
        await cmd("fx.block.type.set", {"blockId": first, "type": type_, **({"variant": variant} if variant else {})})
        if values:
            await cmd("fx.block.set", {"blockId": first, "values": values})
        for f in splits:
            await cmd("fx.block.add", {"effectId": ctx["fx"], "frame": f})
        ctx["blk"] = (await cmd("fx.block.get", {"effectId": ctx["fx"], "frame": 5}))["id"]
        for f in keys:
            await cmd("fx.keyframe.add", {"effectId": ctx["fx"], "frame": f})

    def page(*a, frame=5, then=None, **kw):
        """The effect of `made` with its page in front at `frame`."""
        async def go():
            await made(*a, **kw)
            await cmd("app.context.set", {"elementId": ctx["fx"], "frame": frame})
            await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
            await asyncio.sleep(0.4)
            t.click("properties.page.element")
            await shown(f"{PAGE}.block.place")
            # The page is of this effect once the block's own command names it (a wait for a state, D-45).
            for _ in range(50):
                said = t.cdp.js("document.querySelector('[data-tt-id=\"properties.effect.seed\"]')?.dataset.ttParams ?? ''")
                if frame != 5 or ctx["blk"] in (said or ""):
                    break
                await asyncio.sleep(0.1)
            if then:
                await then()
            await asyncio.sleep(0.5)
        return go

    async def state():
        effects = await h.listed()
        app = await cmd("app.state.get", {})
        out = {"effects": sorted((e["id"], e.get("type")) for e in effects), "frame": app.get("frame"), "blocks": [],
               "presets": await h.own_presets()}
        if any(e["id"] == ctx.get("fx") for e in effects):
            whole = (await cmd("fx.get", {"effectId": ctx["fx"]})).get("blocks") or []
            out["blocks"] = [{"id": b["id"], "type": b["type"], "variant": b.get("variant"), "seed": b.get("seed"),
                              "set": b.get("spriteSetId"), "preset": b.get("presetId"), "first": b["static"]["firstFrame"],
                              "duration": b["static"]["duration"]} for b in whole]
            at = await cmd("fx.params.get", {"effectId": ctx["fx"], "frame": 5})
            out.update({"values": at.get("values") or {}, "key": at.get("isKeyframe"),
                        "count": (at.get("derived") or {}).get("liveCount")})
        return out

    base = {**h.base, "state": state}
    on_page = {**h.on_page, "state": state}
    mine = lambda s: next((b for b in s["blocks"] if b["id"] == ctx["blk"]), {})  # noqa: E731
    spans = lambda s: [(b["first"], b["first"] + b["duration"] - 1) for b in s["blocks"]]  # noqa: E731

    # ----- the numbers (06 §3.8.3, §3.8.4): `fx.params.set` for those with keyframes, `fx.block.set` for a block's own --
    def sends(param, value):
        if param in cov.PARTICLE_KEYED:
            return "fx.params.set", {"effectId": ctx["fx"], "frame": 5, "values": {param: value}}
        return "fx.block.set", {"blockId": ctx["blk"], "values": {param: value}}

    def slid_to(param, lo, hi, to):
        def match(sent, before):
            if len(sent) != 1:
                return False
            v = ((sent[0].get("params") or {}).get("values") or {}).get(param)
            command, params = sends(param, v)
            return (num(v) and sent[0] == {"command": command, "params": params} and v != before["values"].get(param)
                    and abs((v - lo) / (hi - lo) - to) <= 0.06)
        return match

    for param, text, value, bad, was, way in PARTICLE_FIELDS:
        label, ident = cov.PARTICLE_NUMBERS[param], f"{PAGE}.{param}"
        command = "fx.params.set" if param in cov.PARTICLE_KEYED else "fx.block.set"
        spec = f"{spec_line(command)}; 06 §3.8.3, §3.8.4"
        at = page(values={param: was} if param == "lifetimeFrames" else None)
        if way:
            lo, hi, to = way
            rows.append({**on_page, "name": f"Particle page › {label} (slider)", "spec": spec, "custom": h.slid(param, to),
                         "setup": at, "expect": (command, {}), "sentMatch": slid_to(param, lo, hi, to), "undoOf": command,
                         "effect": (lambda p_, l_, h_, w_: lambda b, a, k: num(a["values"].get(p_))
                                    and a["values"][p_] != b["values"][p_]
                                    and abs((a["values"][p_] - l_) / (h_ - l_) - w_) <= 0.06)(param, lo, hi, to)})
        rows.append({**on_page, "name": f"Particle page › {label} (typed)", "spec": spec, "custom": h.typed(ident, text),
                     "setup": at, "expect": (lambda p_, v_: lambda b: sends(p_, v_))(param, value), "undoOf": command,
                     "effect": (lambda p_, v_, w_: lambda b, a, k: b["values"].get(p_) == w_ and a["values"].get(p_) == v_)(
                         param, value, was)})
        for kind, wrong in (("invalid", "abc"), ("out of range", bad)):
            rows.append({**on_page, "name": f"Particle page › {label} ({kind})", "spec": f"{spec}; D-61",
                         "custom": h.typed(ident, wrong), "setup": at, "expect": None, "label": None,
                         "effect": (lambda i_, w_: lambda b, a, k: a == b and h.refused(i_, w_))(ident, was)})
    # What has no end, and a count over the type's greatest, which the kernel holds there (06 §3.8.3).
    setting = {**on_page, "spec": f"{spec_line('fx.block.set')}; 06 §3.8.3", "undoOf": "fx.block.set"}
    rows.append({**setting, "name": "Particle page › Lifetime (unlimited)",
                 "custom": h.typed(f"{PAGE}.lifetimeFrames", "unlimited"), "setup": page(values={"lifetimeFrames": 100}),
                 "expect": lambda b: sends("lifetimeFrames", -1),
                 "effect": lambda b, a, k: a["values"]["lifetimeFrames"] == -1 and t.cdp.js(
                     "document.querySelector('[data-tt-id=\"properties.effect.lifetimeFrames\"]').value") == "unlimited"})
    rows.append({**setting, "name": "Particle page › Max objects (over the type's greatest)",
                 "custom": h.typed(f"{PAGE}.maxParticles", "5000"), "setup": page(),
                 "expect": lambda b: sends("maxParticles", 5000),
                 "effect": lambda b, a, k: b["values"]["maxParticles"] == 1000 and a["values"]["maxParticles"] == 3000})

    async def escape_held():
        key(0x1B)
        await asyncio.sleep(0.3)
    rows.append({**on_page, "name": "Particle page › Max objects (slider, Escape)", "spec": f"{spec_line('fx.block.set')}; D-53",
                 "custom": h.slid("maxParticles", 0.8, escape_held), "setup": page(), "expect": None, "label": None,
                 "effect": lambda b, a, k: a == b})

    # Ruling G-64 item 1 (C73B-R1L-01): a value past the slider's end (G-58 condition 5), the thumb pressed at the end and
    # dragged down, Escape pressed and let go with the button still down, then the release: the value stays and nothing
    # is sent.
    async def past_end():
        await cmd("fx.params.set", {"effectId": ctx["fx"], "frame": 5, "values": {"intensity": 800}})
        for _ in range(30):
            if t.cdp.js("document.querySelector('[data-tt-id=\"properties.effect.intensity\"]')?.value") == "800":
                break
            await asyncio.sleep(0.1)

    def kept_800(b, a, k):
        shown = t.cdp.js("document.querySelector('[data-tt-id=\"properties.effect.intensity\"]')?.value")
        return a == b and b["values"].get("intensity") == 800 and shown == "800"
    rows.append({**on_page, "name": "Particle page › Intensity past the slider's end (slider, Escape)",
                 "spec": f"{spec_line('fx.params.set')}; G-58 condition 5; ruling G-64 item 1",
                 "custom": h.slid("intensity", 0.26, escape_held), "setup": page(then=past_end), "expect": None,
                 "label": None, "effect": kept_800})

    async def nothing():
        return "no input"

    def no_curves():
        got = t.cdp.js("%s.map(p => document.querySelector(`[data-tt-id=\"properties.effect.${p}.function\"]`))"
                       ".map(e => e ? [e.disabled, e.title] : null)" % json.dumps(list(cov.PARTICLE_KEYED)))
        return all(e and e[0] is True and "no curve" in e[1] for e in got)
    rows.append({**on_page, "name": "Particle page › the function editor buttons, disabled, and why", "spec": "06 §3.8.4; SI-275",
                 "custom": nothing, "setup": page(), "expect": None, "label": None,
                 "effect": lambda b, a, k: a == b and no_curves()})
    rows.append({**on_page, "name": "Particle page › the number of particles at the frame", "spec": "06 §2.11, §3.8.3",
                 "custom": nothing, "setup": page(), "expect": None, "label": None, "wait": 2.0,
                 "effect": lambda b, a, k: num(a["count"]) and a["count"] > 0 and t.cdp.js(
                     "document.querySelector('[data-tt-id=\"properties.effect.liveCount\"]').textContent")
                 == f"{a['count']} at this frame"})

    # ----- the type, the variant, the sprites, the background, the fade, the seed --------------------------------------
    for types_ in cov.PARTICLE_TYPES.values():
        for type_, label in types_.items():
            other = next(k for k in types_ if k != type_)
            rows.append({**on_page, "name": f"Particle page › type {label}", "spec": f"{spec_line('fx.block.type.set')}; 06 §3.8.3",
                         "custom": h.clicked(f"{PAGE}.type.{type_}"), "setup": page(other),
                         "expect": (lambda y_: lambda b: ("fx.block.type.set", {"blockId": ctx["blk"], "type": y_}))(type_),
                         "undoOf": "fx.block.type.set",
                         "effect": (lambda y_, o_: lambda b, a, k: mine(b)["type"] == o_ and mine(a)["type"] == y_)(type_, other)})
    for variant, label in cov.PARTICLE_VARIANTS.items():
        other = next(k for k in cov.PARTICLE_VARIANTS if k != variant)
        rows.append({**on_page, "name": f"Particle page › variant {label}", "spec": f"{spec_line('fx.block.type.set')}; 06 §3.8.3",
                     "action": ("select", f"{PAGE}.variant", variant), "setup": page("magic", other),
                     "expect": (lambda v_: lambda b: ("fx.block.type.set", {"blockId": ctx["blk"], "type": "magic",
                                                                            "variant": v_}))(variant),
                     "undoOf": "fx.block.type.set",
                     "effect": (lambda v_: lambda b, a, k: mine(a)["variant"] == v_ != mine(b)["variant"])(variant)})
    for type_, sets in cov.PARTICLE_SETS.items():
        for name in sets:
            ident = f"builtin.sprites.{name}"
            start = f"builtin.sprites.{next(s for s in sets if s != name)}"
            rows.append({**setting, "name": f"Particle page › sprite set {name}", "action": ("select", f"{PAGE}.spriteSetId", ident),
                         "setup": page(type_, values={"spriteSetId": start}),
                         "expect": (lambda i_: lambda b: sends("spriteSetId", i_))(ident),
                         "effect": (lambda i_: lambda b, a, k: mine(a)["set"] == i_ != mine(b)["set"])(ident)})
    for value, label in cov.PARTICLE_BACKGROUNDS.items():
        start = next(k for k in cov.PARTICLE_BACKGROUNDS if k != value)
        rows.append({**setting, "name": f"Particle page › background {label}", "action": ("select", f"{PAGE}.background", value),
                     "setup": page(values={"background": start}),
                     "expect": (lambda v_: lambda b: sends("background", v_))(value),
                     "effect": (lambda v_: lambda b, a, k: a["values"]["background"] == v_ != b["values"]["background"])(value)})
    rows.append({**setting, "name": "Particle page › Fade", "custom": h.clicked(f"{PAGE}.fade"), "setup": page(), "toggle": True,
                 "expect": lambda b: sends("fade", not b["values"]["fade"]),
                 "effect": lambda b, a, k: a["values"]["fade"] is (not b["values"]["fade"])})
    seeds = {**on_page, "spec": f"{spec_line('fx.block.seed.set')}; 06 §3.8.3", "undoOf": "fx.block.seed.set", "setup": page()}
    rows.append({**seeds, "name": "Particle page › Seed (typed)", "custom": h.typed(f"{PAGE}.seed", "1234"),
                 "expect": lambda b: ("fx.block.seed.set", {"blockId": ctx["blk"], "seed": 1234}),
                 "effect": lambda b, a, k: mine(a)["seed"] == 1234 != mine(b)["seed"]})
    for kind, wrong in (("invalid", "abc"), ("out of range", "4294967296")):
        rows.append({**on_page, "name": f"Particle page › Seed ({kind})", "spec": f"{seeds['spec']}; D-61", "setup": page(),
                     "custom": h.typed(f"{PAGE}.seed", wrong), "expect": None, "label": None,
                     "effect": lambda b, a, k: a == b and h.refused(f"{PAGE}.seed", mine(b)["seed"])})
    rows.append({**seeds, "name": "Particle page › New Seed", "custom": h.clicked(f"{PAGE}.seed.new"),
                 "expect": lambda b: ("fx.block.seed.set", {"blockId": ctx["blk"]}),
                 "effect": lambda b, a, k: num(mine(a)["seed"]) and mine(a)["seed"] != mine(b)["seed"]})
    rows.append({**on_page, "name": "Particle page › Reset to Defaults", "spec": f"{spec_line('fx.block.defaults.apply')}; 06 §2.11",
                 "custom": h.clicked(f"{PAGE}.reset"), "setup": page(values={"areaWidth": 333}),
                 "expect": lambda b: ("fx.block.defaults.apply", {"blockId": ctx["blk"]}), "undoOf": "fx.block.defaults.apply",
                 "effect": lambda b, a, k: b["values"]["areaWidth"] == 333 and a["values"]["areaWidth"] == 1600
                 and spans(a) == spans(b)})

    # ----- the blocks (06 §3.8.2) and the keyframes (06 §3.8.4) ---------------------------------------------------------
    three = {"splits": (3, 9)}
    for ident, label, frame in (("previous", "Previous block", 1), ("next", "Next block", 9)):
        rows.append({**on_page, "name": f"Particle page › {label}", "spec": f"{spec_line('timeline.currentFrame.set')}; 06 §3.8.2",
                     "custom": h.clicked(f"{PAGE}.block.{ident}"), "setup": page(**three),
                     "expect": ("timeline.currentFrame.set", {"frame": frame}), "label": None,
                     # The page is then of the block there (06 line 481).
                     "effect": (lambda f_, n_: lambda b, a, k: b["frame"] == 5 and a["frame"] == f_ and t.cdp.js(
                         "document.querySelector('[data-tt-id=\"properties.effect.block.place\"]').textContent").startswith(
                             f"Block {n_} of 3"))(frame, 1 if frame == 1 else 3)})
    adds = {**on_page, "spec": f"{spec_line('fx.block.add')}; 06 §3.8.2", "undoOf": "fx.block.add",
            "custom": h.clicked(f"{PAGE}.block.add")}
    rows.append({**adds, "name": "Particle page › Split Block Here", "setup": page(),
                 "expect": lambda b: ("fx.block.add", {"effectId": ctx["fx"], "frame": 5}),
                 "effect": lambda b, a, k: spans(b) == [(1, 24)] and spans(a) == [(1, 4), (5, 24)]})
    rows.append({**adds, "name": "Particle page › Add Block", "setup": page(frame=30),
                 "expect": lambda b: ("fx.block.add", {"effectId": ctx["fx"], "frame": 25}),
                 "effect": lambda b, a, k: spans(b) == [(1, 24)] and len(a["blocks"]) == 2 and spans(a)[1][0] == 25})
    rows.append({**on_page, "name": "Particle page › Remove Block", "spec": f"{spec_line('fx.block.remove')}; 06 §3.8.2",
                 "custom": h.clicked(f"{PAGE}.block.remove"), "setup": page(**three),
                 "expect": lambda b: ("fx.block.remove", {"blockId": ctx["blk"]}), "undoOf": "fx.block.remove",
                 "effect": lambda b, a, k: len(b["blocks"]) == 3 and len(a["blocks"]) == 2 and not mine(a)
                 and spans(a)[0][0] == 1 and spans(a)[-1][1] == 24})
    for label, command, keys in (("Add Keyframe", "fx.keyframe.add", ()), ("Remove Keyframe", "fx.keyframe.remove", (5, 9))):
        rows.append({**on_page, "name": f"Particle page › {label}", "spec": f"{spec_line(command)}; 06 §3.8.4",
                     "custom": h.clicked(f"{PAGE}.key"), "setup": page(keys=keys), "undoOf": command,
                     "expect": (lambda c_: lambda b: (c_, {"effectId": ctx["fx"], "frame": 5}))(command),
                     "effect": (lambda was_: lambda b, a, k: b["key"] is was_ and a["key"] is (not was_))(bool(keys))})

    # ----- the presets (06 §3.7, §3.8.5): one of the block's type, and one of another, which the block becomes ---------
    async def rain_open():
        t.click(f"{PAGE}.presets.type.rain")
        await shown(f"{PAGE}.presets.builtin.rain.storm")
    for label, preset, then, type_ in (("a preset (click)", "builtin.snow.heavy", None, "snow"),
                                       ("a preset of another type", "builtin.rain.storm", rain_open, "rain")):
        rows.append({**on_page, "name": f"Particle page › {label}", "spec": f"{spec_line('fx.preset.apply')}; 06 §3.7, §3.8.5",
                     "custom": h.clicked(f"{PAGE}.presets.{preset}"), "setup": page("snow", then=then),
                     "undoOf": "fx.preset.apply",
                     "expect": (lambda p_: lambda b: ("fx.preset.apply", {"presetId": p_, "effectId": ctx["fx"],
                                                                          "blockId": ctx["blk"]}))(preset),
                     "effect": (lambda p_, y_: lambda b, a, k: mine(b)["type"] == "snow" and mine(a)["type"] == y_
                                and mine(a)["preset"] == p_
                                and a["values"]["intensity"] != b["values"]["intensity"])(preset, type_)})

    # ----- the blocks on the Timeline (design note 7 §7): the two menus in both forms, the line dragged ----------------
    def on_timeline(**kw):
        async def go():
            await made("snow", **kw)
            await cmd("app.context.set", {"elementId": ctx["fx"], "frame": 5})
            await cmd("window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})
            await cmd("timeline.view.set", {"zoomLevel": 6, "firstFrame": 1})
            await shown(f"timeline.row.{ctx['fx']}")
            await asyncio.sleep(0.5)
        return go

    cell = TL_LAYOUT["zoomLevels"][6]["cellWidth"]
    row_of = lambda: f"timeline.row.{ctx['fx']}"  # noqa: E731
    for menu, surface, where, frame in (
            ("row", row_of, lambda: None, 5),
            ("cell", lambda: "timeline.tracks",
             lambda: {"x_of": "timeline.tracks", "x": 5 * cell + cell // 2, "y_of": row_of()}, 6)):
        for item, label, command, kw, left in (
                ("splitBlock", "Split Block Here", "fx.block.add", {}, lambda f_: [(1, f_ - 1), (f_, 24)]),
                ("removeBlock", "Remove Block", "fx.block.remove", {"splits": (3,)}, lambda f_: [(1, 24)])):
            rows.append({**base, "name": f"Timeline {menu} menu › {label}", "spec": f"{spec_line(command)}; 06 §3.8.2",
                         "action": (lambda m_, i_, s_, w_: lambda: ("context", s_(), f"timeline.{m_}Menu.timeline.{m_}.{i_}",
                                                                    w_()))(menu, item, surface, where),
                         "setup": on_timeline(**kw), "undoOf": command,
                         "expect": (lambda c_, f_: lambda b: (c_, {"effectId": ctx["fx"], "frame": f_}))(command, frame),
                         "effect": (lambda n_, f_: lambda b, a, k: spans(b) != spans(a) == n_(f_))(left, frame)})

    async def line_dragged():
        box = t.cdp.js("(() => { const q = id => document.querySelector('[data-tt-id=' + JSON.stringify(id) + ']')"
                       "?.getBoundingClientRect(); const a = q('timeline.tracks'), b = q(%s); return a && b ? {x: a.x,"
                       " y: b.y + b.height / 2, dpr: window.devicePixelRatio || 1} : null; })()" % json.dumps(row_of()))
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(front(), ctypes.byref(origin))
        y = int(origin.y + box["y"] * box["dpr"])
        # Two pixels before the line, where the next block's first keyframe does not reach.
        x0, x1 = (int(origin.x + (box["x"] + (f - 1) * cell - 2) * box["dpr"]) for f in (9, 13))
        u32.SetCursorPos(x0, y)
        time.sleep(0.2)
        e6._send_button(True)
        try:
            for i in range(1, 9):
                time.sleep(0.04)
                u32.SetCursorPos(int(x0 + (x1 - x0) * i / 8), y)
            await asyncio.sleep(0.4)
            early = person_sent(t)
            if early:
                raise RuntimeError(f"sent while the button was down: {early}")
        finally:
            e6._send_button(False)
        return "a real drag of the line between the two blocks from frame 9 to frame 13; nothing sent before the release"

    rows.append({**base, "name": "Timeline › the line between two blocks (drag)", "spec": f"{spec_line('fx.block.set')}; 06 §3.8.2",
                 "action": ("none",), "custom": line_dragged, "setup": on_timeline(splits=(9,)), "osOnly": True,
                 "expect": ("fx.block.set", {}), "undoOf": "fx.block.set",
                 # The release commits through the Timeline's gesture channel (`timing_gesture`), as every drag on the bar: no
                 # command goes by the page's IPC. Its undo step names it; the three-way row compares its plan with fx.block.set.
                 "sentMatch": lambda sent, b: sent == [],
                 "mcpReason": "a drag on the Timeline is the person's; an agent sets the block's first frame with fx.block.set",
                 "effect": lambda b, a, k: spans(b) == [(1, 8), (9, 24)] and spans(a) == [(1, 12), (13, 24)]})

    # A click on a particle selects its effect (06 line 594): fog, whose sprites fill the frame.
    async def fog_seen():
        await made("fog")
        await cmd("window.panel.set", {"panelId": "cameraView", "visible": True, "floating": False, "focus": True})
        await cmd("view.active.set", {"viewId": "cameraView"})
        await cmd("view.transform.reset", {"viewId": "cameraView"})
        await cmd("anim.tool.set", {"tool": "transform"})
        await cmd("app.context.set", {"elementId": h.bob, "frame": 24})
        await cmd("edit.selection.set", {"context": "staging", "ids": []})
        await asyncio.sleep(2.0)

    async def staged():
        return {"ids": (await cmd("edit.selection.get", {"context": "staging"})).get("ids") or []}
    async def in_the_fog():
        # View pixels well inside the frame, which fog fills at frame 24.
        return [(240, 160), (240, 160)]
    # The element tool's click picks (05 §3.5); the Select tool's click selects drawing objects and nothing else.
    rows.append({**base, "name": "Camera view › a click on a particle selects its effect", "spec": "06 line 594; 05 §3.5; design note 7 §4.4",
                 "action": ("gesture", "cameraView", "transform", in_the_fog, []), "setup": fog_seen, "state": staged,
                 "expect": ("element.select", {}), "label": None,
                 # A pick sends three commands (as a bone tool's click, F-138 item 2).
                 "sentMatch": lambda sent, b: [(c.get("command"), c.get("params")) for c in sent] == [
                     ("element.select", {"elementIds": [ctx["fx"]], "mode": "replace"}),
                     ("element.current.set", {"elementId": ctx["fx"]}),
                     ("edit.selection.set", {"context": "staging", "ids": [ctx["fx"]], "mode": "replace"})],
                 "effect": lambda b, a, k: b["ids"] == [] and a["ids"] == [ctx["fx"]]})

    # Ruling G-67 item 2: twenty root effects of hail, four particles each, each with a filled drawing of 2000 units of
    # its own as its sprite (the live review's case). Sheets kept and scope targets stay within the view's one bound of
    # 256 MiB in every case, read from the view's stores; what the view shows does not change while it rests.
    BOUND = 256 * 1024 * 1024
    store_read = (
        "function () { return this.map((s) => ({shown: new Set((s.shown?.draws ?? []).map((d) => d.sprites)).size,"
        " kept: s.sheets.size, bytes: [...s.sheets.values()].reduce((n, x) => n + x.of.bytes"
        " + 2048 * 16 * Math.ceil(Math.max(1, x.of.cells.length / 8) * 2 / 2048), 0),"
        " steps: [...new Set([...s.sheets.values()].map((x) => x.of.step))]})); }")

    def counters():
        """The view's particle stores and the renderers' scope targets, read from the page's heap (no command)."""
        def value(r):
            return (r.get("result") or {}).get("result") or {}
        group = "d39Memory"
        try:
            proto = value(t.cdp.call("Runtime.evaluate", {"expression": "Object.prototype", "objectGroup": group}))["objectId"]
            plain = t.cdp.call("Runtime.queryObjects", {"prototypeObjectId": proto, "objectGroup": group})
            plain = ((plain.get("result") or {}).get("objects") or {}).get("objectId")
            klass = value(t.cdp.call("Runtime.callFunctionOn", {
                "objectId": plain, "objectGroup": group,
                "functionDeclaration": "function () { return this.find((x) => Object.prototype.hasOwnProperty.call(x,"
                                       " 'shownBytes') && typeof x.trim === 'function'); }"}))
            stores = []
            if klass.get("objectId"):
                found = t.cdp.call("Runtime.queryObjects", {"prototypeObjectId": klass["objectId"], "objectGroup": group})
                found = ((found.get("result") or {}).get("objects") or {}).get("objectId")
                stores = value(t.cdp.call("Runtime.callFunctionOn", {
                    "objectId": found, "returnByValue": True, "functionDeclaration": store_read})).get("value") or []
            scopes = value(t.cdp.call("Runtime.callFunctionOn", {
                "objectId": plain, "returnByValue": True,
                "functionDeclaration": "function () { return this.filter((x) => Object.prototype.hasOwnProperty.call(x,"
                                       " 'scopeBytes') && typeof x.scopeBytes === 'function').flatMap((x) => {"
                                       " try { return [x.scopeBytes()]; } catch { return []; } }); }"})).get("value") or []
        finally:
            t.cdp.call("Runtime.releaseObjectGroup", {"objectGroup": group})
        return {"stores": stores, "scopes": scopes,
                "total": sum(x["bytes"] for x in stores) + sum(scopes)}

    def canvas_value():
        return t.cdp.js("JSON.parse(document.querySelector('[data-tt-id=\"cameraView.canvas\"]')?.dataset.ttValue"
                        " ?? '{}')") or {}

    async def twenty_artworks():
        listed = {e["id"] for e in await h.listed()}
        if ctx.get("artworks") and all(a in listed for a in ctx["artworks"]):
            return
        await h.cleared()
        await cmd("element.visibility.set", {"elementIds": [h.bob], "scope": "scene", "visible": False})
        palettes = (await cmd("colour.palette.list", {"includeHidden": False})).get("palettes") or []
        swatches = (await cmd("colour.swatch.list", {"paletteId": palettes[0]["id"]})).get("swatches") or []
        colour = swatches[-1]["colourId"]
        ctx["artworks"], ctx["drawings"] = [], []
        for i in range(20):
            fx = (await cmd("fx.create", {"type": "natureParticles", "name": f"D39 Artwork {i}", "startFrame": 1,
                                          "duration": 24}))["effectIds"][0]
            ctx["artworks"].append(fx)
            await cmd("element.parent.remove", {"elementIds": [fx]})
            blk = (await cmd("fx.block.get", {"effectId": fx, "frame": 5}))["id"]
            await cmd("fx.block.type.set", {"blockId": blk, "type": "hail"})
            await cmd("fx.block.set", {"blockId": blk, "values": {"maxParticles": 4, "simulationStart": -100,
                                                                  "lifetimeFrames": -1, "fade": False}})
            el = (await cmd("element.create", {"type": "drawing", "name": f"D39 Artwork drawing {i}"}))["elementIds"][0]
            ctx["drawings"].append(el)
            await cmd("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 24})
            r = await cmd("draw.rectangle.add", {"elementId": el, "frame": 1, "from": {"x": -1000 - i, "y": -1000},
                                                 "to": {"x": 1000, "y": 1000 + i}, "layer": "new", "thickness": 2})
            await cmd("colour.paint.apply", {"objectIds": r.get("zoneIds") or [], "colourId": colour})
            await cmd("fx.paramElement.add", {"effectId": fx, "slot": "sprites", "elementIds": [el]})
        await cmd("app.context.set", {"elementId": ctx["artworks"][0], "frame": 5})
        await cmd("view.active.set", {"viewId": "cameraView"})
        await asyncio.sleep(1.0)

    async def artworks_gone():
        await h.cleared()
        for el in ctx.get("drawings") or []:
            await e2e.run_cmd(t.s, "element.delete", {"elementIds": [el]})
        ctx["artworks"], ctx["drawings"] = [], []
        await cmd("element.visibility.set", {"elementIds": [h.bob], "scope": "scene", "visible": True})

    def showing(which):
        async def go():
            await twenty_artworks()
            everything = ctx["artworks"]
            visible = {"all": everything, "first half": everything[:10], "second half": everything[10:],
                       "all again": everything}[which]
            await cmd("element.visibility.set", {"elementIds": everything, "scope": "scene", "visible": False})
            await cmd("element.visibility.set", {"elementIds": visible, "scope": "scene", "visible": True})
            await asyncio.sleep(3.0)
        return go

    def within_bound(which):
        async def flow():
            shows, worst = [], 0
            for _ in range(15):
                fx = canvas_value().get("effects") or {}
                shows.append([fx.get("shows"), fx.get("label")])
                worst = max(worst, counters()["total"])
                await asyncio.sleep(0.1)
            last = counters()
            changes = sum(shows[k] != shows[k - 1] for k in range(1, len(shows)))
            case = {"case": which, "backend": canvas_value().get("backend"), "shows": shows[-1], "changes": changes,
                    "worst": worst, "last": last, "ok": bool(last["stores"]) and worst <= BOUND and changes == 0}
            ctx["memory"] = case
            t.run.check(case["ok"], f"D-39 Camera view › twenty artworks, {which}: sheets and scope targets within "
                                    "256 MiB at every sample, and what the view shows stays (ruling G-67 item 2)", case)
            return f"the view read fifteen times over 1.5 s ({which} shown by the agent's visibility)"
        return flow

    async def memory_state():
        return {"effects": len(await h.listed())}
    for which in ("all", "first half", "second half", "all again"):
        rows.append({**base, "name": f"Camera view › twenty artworks' pictures within the shared bound: {which}",
                     "spec": "06 §3.8.7; design note 7 §4.2; ruling G-63 item 2; ruling G-67 item 2", "action": ("none",),
                     "custom": within_bound(which), "setup": showing(which), "state": memory_state,
                     "expect": None, "label": None, "osOnly": True, "wait": 0.3,
                     **({"after": artworks_gone} if which == "all again" else {}),
                     "mcpReason": "the counters are the page's own (its heap), which only the debugging port reaches",
                     "sentMatch": lambda sent, b: True,
                     "effect": lambda b, a, k: bool((ctx.get("memory") or {}).get("ok"))})

    # ----- the Effect preview panel (06 §5.2; design note 7 §8), in both forms -----------------------------------------
    PV = "effectPreview"
    START = {"size": "quarter", "followCurrentFrame": True, "defaultRange": "single"}

    async def asked(n, p=None):
        # `cmd` waits for the job an answer names, and these rows look while it runs.
        env = await e2e.run_cmd(t.s, n, p or {})
        if env.get("status") != "ok":
            raise RuntimeError(f"{n}: {json.dumps(env)[:400]}")
        return env.get("result") or {}

    async def settled():
        for _ in range(200):
            now = await asked("fx.preview.status.get")
            if not now.get("rendering") and not now.get("stopping"):
                return
            await asyncio.sleep(0.1)
        raise RuntimeError("the preview's render does not end")

    async def preview_rests():
        await asked("fx.preview.stop")
        await settled()
        await cmd("fx.preview.cache.delete", {})

    def panel(visible=True, options=None, then=None):
        async def go():
            await made("snow")
            await preview_rests()
            await cmd("fx.preview.options.set", {**START, **(options or {})})
            await cmd("app.context.set", {"elementId": ctx["fx"], "frame": 5})
            await cmd("window.panel.set", {"panelId": PV, "visible": visible, "floating": False, "focus": visible})
            if visible:
                await shown(f"{PV}.range")
            if then:
                await then()
            await asyncio.sleep(0.6)
        return go

    async def preview_state():
        s = await asked("fx.preview.status.get")
        return {"options": await cmd("fx.preview.options.get", {}), "rendering": bool(s.get("rendering")),
                "used": (s.get("cacheUsedMB") or 0) > 0,
                "visible": (present(f"{PV}.range") if not mcp else McpTable.node(await t.tree(), f"{PV}.range") is not None)}

    async def panel_gone():
        await preview_rests()
        await cmd("fx.preview.options.set", START)
        await cmd("window.panel.set", {"panelId": PV, "visible": False})

    def caption():
        return t.cdp.js("document.querySelector('[data-tt-id=\"effectPreview.caption\"]')?.textContent ?? '' ") or ""

    async def hidden():
        await cmd("window.panel.set", {"panelId": PV, "visible": False})
    rows.append({**h.on_page, "name": "Effect page › Effect Preview", "spec": f"{spec_line('fx.preview.open')}; 06 §5.2",
                 "state": preview_state, "label": None, "after": panel_gone, "custom": h.clicked(f"{PAGE}.openPreview"),
                 "setup": page("snow", then=hidden), "expect": ("fx.preview.open", {}), "wait": 1.2,
                 "effect": lambda b, a, k: not b["visible"] and a["visible"]})
    preview = {**base, "state": preview_state, "label": None, "setup": panel(), "after": panel_gone}
    control = lambda i: ("dom", f"{PV}.{i}")  # noqa: E731
    rows.append({**preview, "name": "Effect preview › its tab's close", "spec": f"{spec_line('fx.preview.close')}; 06 §5.2",
                 "action": ("dom", f"tab.{PV}.hide"), "expect": ("fx.preview.close", {}),
                 "effect": lambda b, a, k: b["visible"] and not a["visible"]})
    rows.append({**preview, "name": "Effect preview › Render", "spec": f"{spec_line('fx.preview.render')}; 06 §5.2",
                 "action": control("render"), "expect": ("fx.preview.render", {}), "wait": 4.0,
                 "effect": lambda b, a, k: not b["used"] and a["used"] and not a["rendering"]
                 and (mcp or (caption() == "Frame 5" and present(f"{PV}.picture")))})

    async def rendering():
        await asked("fx.preview.render", {"startFrame": 1, "endFrame": 5000, "size": "full"})
        await shown(f"{PV}.stop")
        if not mcp:
            # An agent's job opens the Jobs window (01 §9.5), here over the panel: a person closes it first.
            await shown("jobsWindow.close")
            t.cdp.js("document.querySelector('[data-tt-id=\"jobsWindow.close\"]').click()")

    def in_jobs():
        return "job running" in (t.cdp.js("document.querySelector('[data-tt-id=\"status.jobs\"]')?.textContent ?? ''") or "")
    rows.append({**preview, "name": "Effect preview › its tab's close while it renders",
                 "spec": f"{spec_line('fx.preview.close')}; 06 §5.2; ruling G-58, condition 9",
                 "setup": panel(then=rendering), "action": ("dom", f"tab.{PV}.hide"), "expect": ("fx.preview.close", {}), "wait": 2.0,
                 "effect": lambda b, a, k: b["rendering"] and a["rendering"] and b["visible"] and not a["visible"] and (mcp or in_jobs())})
    rows.append({**preview, "name": "Effect preview › Stop", "spec": f"{spec_line('fx.preview.stop')}; 06 §5.2",
                 "setup": panel(then=rendering), "action": control("stop"), "expect": ("fx.preview.stop", {}), "wait": 3.0,
                 "effect": lambda b, a, k: b["rendering"] and not a["rendering"] and (mcp or present(f"{PV}.render"))})

    async def rendered():
        await cmd("fx.preview.render", {})
        await settled()
    rows.append({**preview, "name": "Effect preview › Clear Cache", "spec": f"{spec_line('fx.preview.cache.delete')}; 06 §5.2",
                 "setup": panel(then=rendered), "action": control("clear"), "expect": ("fx.preview.cache.delete", {}), "wait": 1.5,
                 "effect": lambda b, a, k: b["used"] and not a["used"]
                 and (mcp or (not present(f"{PV}.picture") and "No preview of frame 5" in caption()))})
    options = {**preview, "spec": f"{spec_line('fx.preview.options.set')}; 06 §5.2"}
    rows.append({**options, "name": "Effect preview › Follow current frame", "action": control("follow"), "toggle": True,
                 "expect": lambda b: ("fx.preview.options.set", {"followCurrentFrame": not b["options"]["followCurrentFrame"]}),
                 "effect": lambda b, a, k: a["options"]["followCurrentFrame"] is (not b["options"]["followCurrentFrame"])})
    # Ruling G-67 item 1: Follow cleared by a real click while the next frame's large picture is read. The picture shown
    # stays, also when that read lands after the click and before the command's answer; the playhead moving on keeps it.
    read_hook = (
        "(() => { if (!window.__d39reads) { window.__d39reads = []; window.__d39open = 0; window.__d39clicks = [];"
        " const real = window.fetch; window.fetch = function (url, ...rest) { const p = real.call(this, url, ...rest);"
        " if (!String(url).includes('preview_picture')) return p;"
        " const read = {start: performance.now(), end: null, bytes: 0}; window.__d39reads.push(read); window.__d39open++;"
        " let done = false; const end = () => { if (!done) { done = true; read.end = performance.now(); window.__d39open--; } };"
        " return p.then((r) => { const old = r.arrayBuffer.bind(r); r.arrayBuffer = async () => {"
        " try { const b = await old(); read.bytes = b.byteLength; return b; } finally { end(); } }; return r; },"
        " (e) => { end(); throw e; }); };"
        " document.addEventListener('click', (e) => { if (e.target?.dataset?.ttId === 'effectPreview.follow')"
        " window.__d39clicks.push({at: performance.now(), checked: e.target.checked}); }, true); }"
        " window.__d39reads.length = 0; window.__d39clicks.length = 0; return true; })()")

    async def caption_is(text, timeout=15.0):
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if caption() == text:
                return True
            await asyncio.sleep(0.1)
        raise RuntimeError(f"the preview's caption is {caption()!r}, not {text!r}")

    async def at_twelve():
        await asked("fx.preview.render", {"startFrame": 12, "endFrame": 13, "size": "full"})
        await settled()
        if not mcp:
            # The agent's job opened the Jobs window over the panel: a person closes it first.
            for _ in range(20):
                if present("jobsWindow.close"):
                    t.cdp.js("document.querySelector('[data-tt-id=\"jobsWindow.close\"]').click()")
                    break
                await asyncio.sleep(0.1)
            await cmd("timeline.currentFrame.set", {"frame": 12})
            await caption_is("Frame 12")

    async def follow_during_read():
        t.cdp.js(read_hook)
        r_ = t.rect(f"{PV}.follow")
        if not r_ or r_.get("hidden") or not r_.get("reachable"):
            raise RuntimeError(f"Follow is not the top element at its centre: {r_}")
        h_ = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h_, ctypes.byref(origin))
        u32.SetCursorPos(int(origin.x + r_["x"] * r_["dpr"]), int(origin.y + r_["y"] * r_["dpr"]))
        await asyncio.sleep(0.2)
        before = caption()
        attempts = 0
        clicked = False
        while not clicked and attempts < 8:
            attempts += 1
            t.cdp.js("window.__d39reads.length = 0; true")
            go = asyncio.create_task(cmd("timeline.currentFrame.set", {"frame": 13}))
            start = time.monotonic()
            while time.monotonic() - start < 5.0:
                if t.cdp.js("window.__d39open > 0"):
                    # The read of 13 is on its way: the real button, where the pointer already is.
                    e6._send_button(True)
                    time.sleep(0.01)
                    e6._send_button(False)
                    clicked = True
                    break
                if t.cdp.js("window.__d39reads.some((r) => r.end !== null)"):
                    break
                await asyncio.sleep(0)
            await go
            if not clicked:
                # The read came and went between two looks: back to 12, and once more.
                await cmd("timeline.currentFrame.set", {"frame": 12})
                await caption_is("Frame 12")
        await asyncio.sleep(0.7)
        after = caption()
        await cmd("timeline.currentFrame.set", {"frame": 20})
        await asyncio.sleep(0.7)
        later = caption()
        reads = t.cdp.js("window.__d39reads") or []
        clicks = t.cdp.js("window.__d39clicks") or []
        during = bool(clicks) and any(r.get("end") is not None and r["start"] < clicks[0]["at"] < r["end"]
                                      and r.get("bytes", 0) > 4 * 1024 * 1024 for r in reads)
        race = {"attempts": attempts, "before": before, "after": after, "later": later,
                "reads": [{k: (round(v, 1) if isinstance(v, float) else v) for k, v in r.items()} for r in reads],
                "clicks": clicks, "readInFlightAtClick": during}
        ctx["race"] = race
        ok = during and before == after == later == "Frame 12"
        t.run.check(ok, "D-39 Effect preview › Follow cleared during a large picture's read: the read of 13 was in flight "
                        "at the real click, and frame 12 stays at the click, after the read and at frame 20 (ruling G-67 "
                        "item 1)", race)
        return f"real OS click on Follow while the picture of frame 13 was read (attempt {attempts})"
    rows.append({**options, "name": "Effect preview › Follow current frame cleared while a large picture is read",
                 "spec": f"{spec_line('fx.preview.options.set')}; 06 §5.2; design note 7 §8; ruling G-67 item 1",
                 "action": ("none",), "custom": follow_during_read, "wait": 0.3,
                 "setup": panel(options={"size": "full"}, then=at_twelve), "osOnly": True,
                 "mcpReason": "a click while a picture is read is real input in the window; the MCP form reads no pictures",
                 "expect": ("fx.preview.options.set", {"followCurrentFrame": False}),
                 "effect": lambda b, a, k: b["options"]["followCurrentFrame"] is True
                 and a["options"]["followCurrentFrame"] is False and bool(ctx.get("race", {}).get("readInFlightAtClick"))
                 and ctx["race"]["after"] == ctx["race"]["later"] == "Frame 12"})
    for what, ident, member, names in (("frames", "range", "defaultRange", cov.PREVIEW_RANGES),
                                       ("size", "size", "size", cov.PREVIEW_SIZES)):
        for value, label in names.items():
            other = next(k for k in names if k != value)
            rows.append({**options, "name": f"Effect preview › {what}: {label}", "action": ("select", f"{PV}.{ident}", value),
                         "setup": panel(options={member: other}),
                         "expect": (lambda m_, v_: lambda b: ("fx.preview.options.set", {m_: v_}))(member, value),
                         "effect": (lambda m_, v_: lambda b, a, k: a["options"][m_] == v_ != b["options"][m_])(member, value)})
    return rows


async def effects_rows(t: Table, bob: str) -> list:
    """Every commanded control of the effects in the window (M7 C7.2b; design note 5): the Effect tools palette, an
    effect's page in Properties with its sliders, fields, keyframe buttons and function editor buttons, the preset grid
    and its menus, the effect items of the Timeline's row menu and the renderer's options in Preferences. Every row is
    the effects family's (`--share effects`, in the `colour gui` job, rulings G-4 and G-30) and starts from an effect of
    its own over Bob's scene, on frames 1 to 24, at frame 5. The rows are `strict`: a control that is not the top element
    at its centre fails its row (F-132). The choices of the preset dialogs are the D-44 rows'
    (scripts/c43-d44-flows.py `effects_flows`)."""
    rows: list = []
    cmd = t.cmd
    ctx: dict = {}
    mcp = isinstance(t, McpTable)
    page_tab = "the effect's page is the Properties panel's Element page, chosen by a tab, which only real input reaches"
    agent_way = "; an agent sets the value with the command the row expects"

    async def run(n, p):  # a step tolerated when it has nothing to do
        return await e2e.run_cmd(t.s, n, p)

    async def listed():
        return (await cmd("fx.list", {})).get("effects") or []

    async def own_presets():
        found = (await cmd("fx.preset.list", {"source": "user"})).get("presets") or []
        return {p["id"]: p["name"] for p in found}

    def present(ident):
        return bool(t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % json.dumps(ident)))

    async def shown(ident, timeout=20.0):
        # A wait for a state (D-45).
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if (McpTable.node(await t.tree(), ident) is not None) if mcp else present(ident):
                return True
            await asyncio.sleep(0.2)
        raise RuntimeError(f"the window does not show {ident}")

    async def cleared():
        for e in await listed():
            await run("element.delete", {"elementIds": [e["id"]]})
        left = await listed()
        if left:
            raise RuntimeError(f"the effects were not removed: {left}")
        for p in await own_presets():
            await cmd("fx.preset.delete", {"presetId": p, "confirm": True})
        await run("window.panel.set", {"panelId": "functionEditor", "visible": False})
        await cmd("fx.allEffects.set", {"enabled": True})
        await cmd("timeline.effectParameterRows.set", {"visible": True})
        await cmd("app.context.set", {"elementId": bob, "frame": 5})

    def effect(type_, params=None, keys=(), loops=None, page=True, preset=None):
        """The row's effect `ctx["fx"]`, current at frame 5, with its page in front; `preset`: its parameters saved as
        one, the effect then given these others."""
        async def go():
            await cleared()
            made = await cmd("fx.create", {"type": type_, "name": "D39 Effect", "startFrame": 1, "duration": 24,
                                           **({"params": params} if params else {}), **({"loops": loops} if loops else {})})
            ctx["fx"] = (made.get("effectIds") or [None])[0]
            for f in keys:
                await cmd("fx.keyframe.add", {"effectId": ctx["fx"], "frame": f})
            if preset is not None:
                saved = await cmd("fx.preset.create", {"name": "D39 Soft", "effectId": ctx["fx"]})
                ctx["preset"] = saved.get("presetId")
                await cmd("fx.params.set", {"effectId": ctx["fx"], "values": preset, "frame": 5})
            await cmd("app.context.set", {"elementId": ctx["fx"], "frame": 5})
            if page:
                await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
                await asyncio.sleep(0.4)
                t.click("properties.page.element")
                await shown("properties.effect")
                if preset is not None:
                    await shown(f"properties.effect.presets.{ctx['preset']}")
            await asyncio.sleep(0.5)
        return go

    async def state():
        effects = await listed()
        app = await cmd("app.state.get", {})
        rows_ = (await cmd("fx.paramRows.get", {})).get("effects") or []
        out = {"effects": sorted((e["id"], e.get("type")) for e in effects), "current": (app.get("element") or {}).get("id")
               if isinstance(app.get("element"), dict) else app.get("element"), "frame": app.get("frame"),
               "inViews": (await cmd("fx.allEffects.get", {})).get("enabled"),
               "rows": {r["effectId"]: r.get("visible") for r in rows_}, "presets": await own_presets()}
        if any(e["id"] == ctx.get("fx") for e in effects):
            g = await cmd("fx.get", {"effectId": ctx["fx"]})
            at = await cmd("fx.params.get", {"effectId": ctx["fx"], "frame": 5})
            out.update({"values": at.get("values") or {}, "key": at.get("isKeyframe"), "loops": g.get("loops"),
                        "dynamic": {k: len((d or {}).get("keyframes") or []) for k, d in (g.get("dynamic") or {}).items()}})
        curve = (await run("anim.functionEditor.get", {})).get("result") or {}
        out["curve"] = [curve.get("nodeId"), curve.get("channel")]
        return out

    base = {"state": state, "family": "effects", "disabled": None, "strict": True}
    on_page = {**base, "action": ("none",), "osOnly": True, "mcpReason": page_tab + agent_way}
    num = lambda v: isinstance(v, (int, float)) and not isinstance(v, bool)  # noqa: E731

    # ----- the Effect tools palette (06 §2.5, §2.8, §2.9; design note 5 §3) --------------------------------------------
    def palette(*steps):
        async def go():
            await cleared()
            for s in steps:
                await s()
            # Properties in front at another page: a new effect's page is then shown by its creation.
            await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
            if not mcp:
                await shown("properties.page.toolOptions")
                t.click("properties.page.toolOptions")
            await cmd("window.toolbar.set", {"toolbarId": "effectTools", "visible": True, "floating": False})
            await shown("effectTools.blur")
            await asyncio.sleep(0.5)
        return go

    def made_and_current(type_):
        # The window makes the new effect the current element and shows its page (design note 5 §3).
        def match(sent, _before):
            first = {"command": "fx.create", "params": {"type": type_}}
            if mcp:
                return sent == [first]
            return (len(sent) == 2 and sent[0] == first and sent[1].get("command") == "element.current.set")
        return match

    def one_more(type_):
        def effect_(b, a, _k):
            new = [e for e in a["effects"] if e not in b["effects"]]
            return (len(new) == 1 and new[0][1] == type_
                    and (mcp or (a["current"] == new[0][0] and present("properties.effect"))))
        return effect_

    for type_, label in FX_TYPES.items():
        rows.append({**base, "name": f"Effect tools › {label}", "spec": f"{spec_line('fx.create')}; 06 §2.5",
                     "action": ("dom", f"effectTools.{type_}"), "expect": ("fx.create", {"type": type_}),
                     "sentMatch": made_and_current(type_), "undoOf": "fx.create", "setup": palette(),
                     "effect": one_more(type_), "wait": 1.5, "disabled": ("dom", f"effectTools.{type_}")})

    # Ruling G-47 items 5 and 10: the Timeline's quick-add for an effect; its page comes forward as from the palette.
    def from_effect_menu(type_):
        async def flow():
            how = t.click("timeline.addEffect")
            await shown(f"timeline.addEffectMenu.timeline.addEffectMenu.{type_}")
            await asyncio.sleep(0.5)
            t.clear()
            return f"{how} on Effect, then {t.click(f'timeline.addEffectMenu.timeline.addEffectMenu.{type_}')} on the type"
        return flow

    for fx_type, label in FX_TYPES.items():
        type_ = FX_ELEMENTS.get(fx_type, fx_type)
        rows.append({**base, "name": f"Timeline › toolbar Effect › {label}",
                     "spec": f"{spec_line('element.create')}; 04 line 226; 06 line 137", "action": ("none",),
                     "custom": from_effect_menu(type_), "expect": ("element.create", {"type": type_}),
                     "undoOf": "element.create", "setup": palette(), "effect": one_more(fx_type), "osOnly": True,
                     "mcpReason": "the list opens with a click on the toolbar's Effect (window state); an agent sends the "
                                  "command the row expects"})
    rows.append({**base, "name": "Effect tools › Effects in Views", "spec": f"{spec_line('fx.allEffects.set')}; 06 §2.9",
                 "action": ("dom", "effectTools.allEffects"),
                 "expect": lambda b: ("fx.allEffects.set", {"enabled": not b["inViews"]}), "label": None, "toggle": True,
                 "setup": palette(), "effect": lambda b, a, k: a["inViews"] is (not b["inViews"]),
                 "disabled": ("dom", "effectTools.allEffects")})
    # Ruling G-47 item 9: the native menu's mark follows the switch, whoever changes it.
    IN_VIEWS = ["View", "Staging Display", "Effects in Views"]

    async def marks():
        async def follows(want, who):
            for _ in range(40):
                if native_checked(IN_VIEWS) is want:
                    return
                await asyncio.sleep(0.1)
            raise RuntimeError(f"the menu's mark is {native_checked(IN_VIEWS)} after {who} made it {want}")

        was = (await cmd("fx.allEffects.get"))["enabled"]
        await follows(was, "the start")
        for value in (not was, was):
            await cmd("fx.allEffects.set", {"enabled": value})
            await follows(value, "an agent's call")
        t.clear()
        how = t.click("effectTools.allEffects")
        await follows(not was, "the palette's button")
        return f"two agent calls, then {how}: the mark followed each"

    rows.append({**base, "name": "View menu › Staging Display › Effects in Views, its mark",
                 "spec": "06 §2.9; ruling G-47 item 9", "action": ("none",), "custom": marks,
                 "expect": lambda b: ("fx.allEffects.set", {"enabled": not b["inViews"]}), "label": None, "toggle": True,
                 "setup": palette(), "effect": lambda b, a, k: a["inViews"] is (not b["inViews"]), "disabled": None,
                 "osOnly": True, "mcpReason": "the mark is the system's own menu; an agent reads the switch with fx.allEffects.get"})
    rows.append({**base, "name": "Effect tools › Parameter Rows",
                 "spec": f"{spec_line('timeline.effectParameterRows.set')}; 06 §2.8",
                 "action": ("dom", "effectTools.parameterRows"),
                 "expect": lambda b: ("timeline.effectParameterRows.set", {"elementId": ctx["fx"],
                                                                           "visible": not b["rows"][ctx["fx"]]}),
                 "label": None, "toggle": True, "setup": palette(effect("clipping", page=False)),
                 "effect": lambda b, a, k: a["rows"][ctx["fx"]] is (not b["rows"][ctx["fx"]]),
                 "disabled": ("dom", "effectTools.parameterRows")})

    # ----- the numbers: a slider, its field, its function editor button (06 §2.11, §3; design note 5 §5.1) -------------
    def slider_at(ident, to=None):
        """Screen points of the slider's thumb now and at `to` (a share of its way)."""
        r = t.cdp.js(
            "(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); if (!e) return null;"
            " e.scrollIntoView({block: 'center', inline: 'nearest'}); const b = e.getBoundingClientRect();"
            " const part = (Number(e.value) - Number(e.min)) / (Number(e.max) - Number(e.min));"
            " const thumb = 16, way = b.width - thumb, y = b.y + b.height / 2;"
            " const at = (s) => b.x + thumb / 2 + s * way, x = at(part);"
            " const top = document.elementFromPoint(x, y);"
            " return {x, y, to: at(%s), width: b.width, value: Number(e.value), dpr: window.devicePixelRatio || 1,"
            " disabled: e.disabled, reachable: top === e}; })()" % (json.dumps(ident), json.dumps(to if to is not None else 0.5)))
        if not r or r["disabled"] or not r["reachable"]:
            raise RuntimeError(f"the slider {ident} is absent, disabled or covered: {r}")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        return ((origin.x + r["x"] * r["dpr"], origin.y + r["y"] * r["dpr"]), (origin.x + r["to"] * r["dpr"], origin.y + r["y"] * r["dpr"]))

    def slid(param, to, held=None, release=True):
        """The slider's thumb pressed and moved in eight steps; nothing is sent while the button is down; `held` runs
        then. The button is let go whatever happens."""
        ident = f"properties.effect.{param}.slider"

        async def flow():
            (x0, y0), (x1, y1) = slider_at(ident, to)
            u32.SetCursorPos(int(x0), int(y0))
            time.sleep(0.15)
            e6._send_button(True)
            try:
                for i in range(1, 9):
                    time.sleep(0.04)
                    u32.SetCursorPos(int(x0 + (x1 - x0) * i / 8), int(y0 + (y1 - y0) * i / 8))
                await asyncio.sleep(0.3)
                early = person_sent(t)
                if early:
                    raise RuntimeError(f"sent while the button was down: {early}")
                if held:
                    await held()
            finally:
                e6._send_button(False)
            return f"a real drag of {ident} to {to:.2f} of its way; nothing sent before the release"
        return flow

    def params_of(param, value):
        return {"effectId": ctx["fx"], "frame": 5, "values": {param: value}}

    def slid_once(param, lo, hi, to):
        def match(sent, before):
            if len(sent) != 1 or sent[0].get("command") != "fx.params.set":
                return False
            v = ((sent[0].get("params") or {}).get("values") or {}).get(param)
            return (num(v) and sent[0]["params"] == params_of(param, v) and v != before["values"].get(param)
                    and abs((v - lo) / (hi - lo) - to) <= 0.06)
        return match

    def clicked(ident):
        async def flow():
            return f"{t.click(ident)} on {ident}"
        return flow

    def typed(ident, text):
        async def flow():
            t.click(ident)
            key(0x41, 0x11)
            type_text(text)
            key(0x0D)
            return f"a real click on {ident}, {text!r} typed over its text, Enter"
        return flow

    def refused(ident, retained):
        """D-61: the field shows the value it had and says why."""
        got = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                       " return e ? {value: e.value, problem: e.dataset.ttProblem ?? null} : null; })()" % json.dumps(ident))
        return bool(got) and got["problem"] is not None and _same_number(got["value"], retained)

    async def no_curve():
        await run("window.panel.set", {"panelId": "functionEditor", "visible": False})

    set_spec = f"{spec_line('fx.params.set')}; 06 §2.11"
    for type_, param, label, text, value, bad, start, (lo, hi) in FX_NUMBERS:
        ident = f"properties.effect.{param}"
        to = 0.3 if param != "opacity" else 0.25
        rows.append({**on_page, "name": f"Effect page › {label} (slider)", "spec": f"{set_spec}, §3",
                     "custom": slid(param, to), "setup": effect(type_, start), "expect": ("fx.params.set", {}),
                     "sentMatch": slid_once(param, lo, hi, to), "undoOf": "fx.params.set",
                     "effect": (lambda p_, l_, h_, w_: lambda b, a, k: num(a["values"].get(p_))
                                and a["values"][p_] != b["values"][p_]
                                and abs((a["values"][p_] - l_) / (h_ - l_) - w_) <= 0.06)(param, lo, hi, to)})
        rows.append({**on_page, "name": f"Effect page › {label} (typed)", "spec": f"{set_spec}, §3",
                     "custom": typed(ident, text), "setup": effect(type_, start),
                     "expect": (lambda p_, v_: lambda b: ("fx.params.set", params_of(p_, v_)))(param, value),
                     "undoOf": "fx.params.set",
                     "effect": (lambda p_, v_: lambda b, a, k: a["values"].get(p_) == v_ != b["values"].get(p_))(param, value)})
        for kind, wrong in (("invalid", "abc"), ("out of range", bad)):
            rows.append({**on_page, "name": f"Effect page › {label} ({kind})", "spec": f"{set_spec}, §3; D-61",
                         "custom": typed(ident, wrong), "setup": effect(type_, start), "expect": None, "label": None,
                         "effect": (lambda i_, p_: lambda b, a, k: a == b and refused(i_, b["values"].get(p_)))(ident, param)})
        if param in FX_ANIMATED:
            rows.append({**on_page, "name": f"Effect page › {label} (function editor)",
                         "spec": f"{spec_line('anim.functionEditor.open')}; 06 §4.1",
                         "custom": clicked(f"{ident}.function"), "setup": effect(type_, start),
                         "expect": ("anim.functionEditor.open", {}), "label": None, "wait": 1.2, "after": no_curve,
                         "sentMatch": (lambda p_: lambda sent, b: sent == [
                             {"command": "anim.functionEditor.open", "params": {"nodeId": ctx["fx"], "channel": p_}},
                             {"command": "window.panel.set", "params": {"panelId": "functionEditor", "visible": True}}])(param),
                         "effect": (lambda p_: lambda b, a, k: a["curve"] == [ctx["fx"], p_]
                                    and present("functionEditor"))(param)})

    # Escape while the slider is held gives the value back and sends nothing. After another's change of the same effect
    # meanwhile the release is sent with its press, and the kernel refuses it with a line under the slider (E-23; ruling
    # G-46 item 1): the other's value stays and no step of the person's is made.
    async def escape_held():
        key(0x1B)
        await asyncio.sleep(0.3)
    rows.append({**on_page, "name": "Effect page › Radius (slider, Escape)", "spec": f"{set_spec}; D-53",
                 "custom": slid("radius", 0.7, escape_held), "setup": effect("blur", {"radius": 30}), "expect": None,
                 "label": None, "effect": lambda b, a, k: a == b})

    async def agent_changes():
        await cmd("fx.params.set", {"effectId": ctx["fx"], "values": {"radius": 55}, "frame": 5})
        await asyncio.sleep(0.8)
    rows.append({**on_page, "name": "Effect page › Radius (slider, the value changed meanwhile)",
                 "spec": f"{set_spec}; E-23; ruling G-46 item 1", "custom": slid("radius", 0.7, agent_changes),
                 "setup": effect("blur", {"radius": 30}), "expect": ("fx.params.set", {}),
                 "sentMatch": lambda sent, b: [c.get("command") for c in sent] == ["fx.params.set"],
                 "expectSteps": [["Change Effect Parameters", "agent"]],
                 "effect": lambda b, a, k: a["values"]["radius"] == 55 and present("properties.effect.radius.slider.problem")})

    # ----- the boxes, the lists and the colour (06 §3.2-§3.6) ----------------------------------------------------------
    for type_, param, label in (("colourTransform", "flatten", "Flatten"), ("clipping", "inverted", "Inverted"),
                                ("dropShadow", "hideElements", "Hide Elements"), ("blur", "radial", "All directions")):
        rows.append({**on_page, "name": f"Effect page › {label}", "spec": f"{set_spec}, §3", "toggle": True,
                     "custom": clicked(f"properties.effect.{param}"), "setup": effect(type_),
                     "expect": (lambda p_: lambda b: ("fx.params.set", params_of(p_, not b["values"][p_])))(param),
                     "undoOf": "fx.params.set",
                     "effect": (lambda p_: lambda b, a, k: a["values"][p_] is (not b["values"][p_]))(param)})
    for type_, param, label, options, start in (
            ("shake", "axis", "Axis", (("x", "EW"), ("y", "NS"), ("xy", "EW and NS"), ("z", "FB"), ("xyz", "EW, NS and FB")), "y"),
            ("dropShadow", "parentColourTransformMode", "Parent colour transform",
             (("drawingsOnly", "Drawings only"), ("drawingsAndShadow", "Drawings and shadow"), ("shadowOnly", "Shadow only")),
             "drawingsAndShadow")):
        for value, choice in options:
            other = start if value != start else options[0][0]
            rows.append({**on_page, "name": f"Effect page › {label}: {choice}", "spec": f"{set_spec}, §3",
                         "action": ("select", f"properties.effect.{param}", value),
                         "setup": effect(type_, {param: other}),
                         "expect": (lambda p_, v_: lambda b: ("fx.params.set", params_of(p_, v_)))(param, value),
                         "undoOf": "fx.params.set",
                         "effect": (lambda p_, v_: lambda b, a, k: a["values"][p_] == v_ != b["values"][p_])(param, value)})

    async def shadow_red():
        t.click("properties.effect.colour")
        await shown("colourChooser.field.r")
        await asyncio.sleep(0.3)
        t.click("colourChooser.field.r")
        key(0x24)
        key(0x23, 0x10)  # Home, Shift+End: the field's text selected
        type_text("255")
        key(0x09)
        await asyncio.sleep(0.4)
        t.click("colourChooser.ok")
        return "a real click on the colour's chip, R typed 255 and Tab, a real click on the chooser's OK"
    hexa = lambda v: str(v or "").upper()[:7]  # noqa: E731
    rows.append({**on_page, "name": "Effect page › Colour", "spec": f"{set_spec}, §3.4", "custom": shadow_red,
                 "setup": effect("dropShadow", {"colour": "#102030"}), "expect": ("fx.params.set", {}),
                 "sentMatch": lambda sent, b: len(sent) == 1 and sent[0] == {
                     "command": "fx.params.set", "params": params_of("colour", (((sent[0].get("params") or {}).get("values")
                                                                                 or {}).get("colour")))}
                 and hexa(sent[0]["params"]["values"]["colour"]) == "#FF2030",
                 "undoOf": "fx.params.set",
                 "effect": lambda b, a, k: hexa(b["values"]["colour"]) == "#102030" and hexa(a["values"]["colour"]) == "#FF2030"})

    # ----- a shadow's place (06 §3.4; design note 5 §6) ----------------------------------------------------------------
    move_spec = f"{spec_line('fx.dropShadow.transform.set')}; 06 §3.4"
    moved = lambda b, a, k: a["values"]["transform"] != b["values"]["transform"]  # noqa: E731

    def shadow_slid(sends, lo, hi, to):
        """One command with the typed row's members; the slid number near `to`, the other of a pair as it was."""
        (member, typed_), = sends.items()
        rest = {"offset": 0, "scale": 1}.get(member)

        def match(sent, before):
            if [c.get("command") for c in sent] != ["fx.dropShadow.transform.set"]:
                return False
            p = dict(sent[0].get("params") or {})
            got = p.pop(member, None)
            if p != {"effectId": ctx["fx"]}:
                return False
            near = lambda v: num(v) and abs((v - lo) / (hi - lo) - to) <= 0.06  # noqa: E731
            if rest is None:
                return near(got)
            other = next(k for k, v in typed_.items() if v == rest)
            return isinstance(got, dict) and set(got) == {"x", "y"} and got[other] == rest and near(got["y" if other == "x" else "x"])
        return match

    for part, label, text, sends, bad in FX_SHADOW:
        ident = f"properties.effect.transform.{part}"
        rows.append({**on_page, "name": f"Effect page › {label} (typed)", "spec": move_spec, "custom": typed(ident, text),
                     "setup": effect("dropShadow", {"transform": {"xAxis": {"x": 1, "y": 0}, "yAxis": {"x": 0, "y": 1},
                                                                  "origin": {"x": 0, "y": 0}}}),
                     "expect": (lambda s_: lambda b: ("fx.dropShadow.transform.set", {"effectId": ctx["fx"], **s_}))(sends),
                     "undoOf": "fx.dropShadow.transform.set", "effect": moved})
        lo, hi, to = FX_SHADOW_SLIDERS[part]
        rows.append({**on_page, "name": f"Effect page › {label} (slider)", "spec": f"{move_spec}; ruling G-46 item 3",
                     "custom": slid(f"transform.{part}", to), "setup": effect("dropShadow", {"transform": {
                         "xAxis": {"x": 1, "y": 0}, "yAxis": {"x": 0, "y": 1}, "origin": {"x": 0, "y": 0}}}),
                     "expect": ("fx.dropShadow.transform.set", {}), "sentMatch": shadow_slid(sends, lo, hi, to),
                     "undoOf": "fx.dropShadow.transform.set", "effect": moved})
        for kind, wrong in (("invalid", "abc"), ("out of range", bad)) if bad else ():
            rows.append({**on_page, "name": f"Effect page › {label} ({kind})", "spec": f"{move_spec}; D-61",
                         "custom": typed(ident, wrong), "setup": effect("dropShadow", {"transform": {
                             "xAxis": {"x": 1, "y": 0}, "yAxis": {"x": 0, "y": 1}, "origin": {"x": 0, "y": 0}}}),
                         "expect": None, "label": None,
                         "effect": (lambda i_: lambda b, a, k: a == b and refused(i_, 0))(ident)})
    rows.append({**on_page, "name": "Effect page › Reset Position", "spec": move_spec,
                 "custom": clicked("properties.effect.transform.reset"),
                 "setup": effect("dropShadow", {"transform": {"xAxis": {"x": 2, "y": 0}, "yAxis": {"x": 0, "y": 2},
                                                              "origin": {"x": 3, "y": 1}}}),
                 "expect": lambda b: ("fx.dropShadow.transform.set", {"effectId": ctx["fx"], "reset": True}),
                 "undoOf": "fx.dropShadow.transform.set", "effect": moved})

    # A handle of the shadow held in the Camera view, a secondary click: cancelled (06 line 349; ruling G-46 item 5).
    async def shadow_seen():
        await cmd("window.panel.set", {"panelId": "cameraView", "visible": True, "floating": False, "focus": True})
        await cmd("view.active.set", {"viewId": "cameraView"})
        await cmd("view.transform.reset", {"viewId": "cameraView"})
        await cmd("anim.tool.set", {"tool": "transform"})
        await asyncio.sleep(0.6)

    def shadow_handles():
        v = t.cdp.js("document.querySelector('[data-tt-id=\"cameraView.canvas\"]')?.getAttribute('data-tt-value') ?? '{}'")
        try:
            return (json.loads(v or "{}").get("shadow") or {}).get("handles") or []
        except ValueError:
            return []

    async def shadow_over_square():
        made = await cmd("element.create", {"type": "drawing", "name": "D39 Cast"})
        ctx["cast"] = (made.get("elementIds") or [None])[0]
        await cmd("element.drawing.create", {"elementId": ctx["cast"], "name": "1", "exposeFrom": 1, "exposeTo": 24})
        await cmd("draw.rectangle.add", {"elementId": ctx["cast"], "frame": 5, "from": {"x": -60, "y": -40}, "to": {"x": 60, "y": 40},
                                         "layer": "new"})
        await effect("dropShadow")()
        await cmd("element.parent.set", {"elementIds": [ctx["cast"]], "parentId": ctx["fx"]})
        await cmd("app.context.set", {"elementId": ctx["fx"], "frame": 5})
        await shadow_seen()

    async def cast_gone():
        with contextlib.suppress(Exception):
            await cmd("element.delete", {"elementIds": [ctx["cast"]]})
        with contextlib.suppress(Exception):
            await cmd("anim.tool.set", {"tool": "select"})

    async def handle_cancelled():
        for _ in range(40):
            corner = next((h["at"] for h in shadow_handles() if h["kind"] == "corner" and h["index"] == 1), None)
            if corner:
                return await t.cancelled_gesture("cameraView", (34, -22), corner)
            await asyncio.sleep(0.25)
        raise RuntimeError("the Camera view shows no handles of the shadow")

    rows.append({**base, "name": "Camera view › a shadow's handle held, a secondary click: cancelled, nothing sent, no menu",
                 "spec": "06 line 349; ruling G-46 item 5", "action": ("none",), "custom": handle_cancelled,
                 "setup": shadow_over_square, "after": cast_gone, "expect": None, "label": None, "osOnly": True,
                 "mcpReason": "the secondary click during a drag is the person's; an agent's gesture is sent whole",
                 "effect": lambda b, a, k: a["values"] == b["values"] and bool(b["values"].get("transform"))})

    # ----- the keyframe buttons and the loops (06 §2.6, §4.1) ----------------------------------------------------------
    rows.append({**on_page, "name": "Effect page › Add Keyframe", "spec": f"{spec_line('fx.keyframe.add')}; 06 §4.1",
                 "custom": clicked("properties.effect.key"), "setup": effect("blur"),
                 "expect": lambda b: ("fx.keyframe.add", {"effectId": ctx["fx"], "frame": 5}), "undoOf": "fx.keyframe.add",
                 "effect": lambda b, a, k: b["key"] is False and a["key"] is True})
    rows.append({**on_page, "name": "Effect page › Remove Keyframe", "spec": f"{spec_line('fx.keyframe.remove')}; 06 §4.1",
                 "custom": clicked("properties.effect.key"), "setup": effect("blur", keys=(5, 9)),
                 "expect": lambda b: ("fx.keyframe.remove", {"effectId": ctx["fx"], "frame": 5}),
                 "undoOf": "fx.keyframe.remove", "effect": lambda b, a, k: b["key"] is True and a["key"] is False})
    for ident, label, to in (("previous", "Previous keyframe", 2), ("next", "Next keyframe", 9)):
        rows.append({**on_page, "name": f"Effect page › {label}", "spec": f"{spec_line('timeline.currentFrame.set')}; 06 §4.1",
                     "custom": clicked(f"properties.effect.key.{ident}"), "setup": effect("blur", keys=(2, 9)),
                     "expect": ("timeline.currentFrame.set", {"frame": to}), "label": None,
                     "effect": (lambda f_: lambda b, a, k: b["frame"] == 5 and a["frame"] == f_)(to)})
    loop = {"spec": f"{spec_line('anim.loop.set')}; 06 §2.6", "setup": effect("blur")}
    rows.append({**on_page, **loop, "name": "Effect page › Loops (typed)", "custom": typed("properties.effect.loops", "3"),
                 "expect": lambda b: ("anim.loop.set", {"nodeId": ctx["fx"], "loops": 3}), "undoOf": "anim.loop.set",
                 "effect": lambda b, a, k: b["loops"] == 1 and a["loops"] == 3})
    for kind, wrong in (("invalid", "abc"), ("out of range", "1000")):
        rows.append({**on_page, **loop, "name": f"Effect page › Loops ({kind})",
                     "custom": typed("properties.effect.loops", wrong), "expect": None, "label": None,
                     "effect": lambda b, a, k: a == b and refused("properties.effect.loops", 1)})

    # ----- the presets (06 §3.7; design note 5 §5.3): a click, the two menus and the system's file choice --------------
    soft = effect("blur", {"radius": 20}, preset={"radius": 5})
    applied = {"expect": lambda b: ("fx.preset.apply", {"presetId": ctx["preset"], "effectId": ctx["fx"]}),
               "undoOf": "fx.preset.apply", "setup": soft, "spec": f"{spec_line('fx.preset.apply')}; 06 §3.7",
               "effect": lambda b, a, k: b["values"]["radius"] == 5 and a["values"]["radius"] == 20}
    preset_button = lambda: f"properties.effect.presets.{ctx['preset']}"  # noqa: E731
    menu_item = lambda i: f"properties.effect.presets.contextMenu.{i}"  # noqa: E731
    rows.append({**on_page, **applied, "name": "Effect page › a preset (click)", "action": lambda: ("dom", preset_button())})
    rows.append({**on_page, **applied, "name": "Preset menu › Apply",
                 "action": lambda: ("context", preset_button(), menu_item("apply"))})

    picker = ("the system file choice is the operating system's own dialog (a typed path), which only real input "
              "reaches; an agent passes the path as the command's parameter")

    def same_file(a, b):
        return a is not None and os.path.normcase(os.path.abspath(str(a))) == os.path.normcase(os.path.abspath(str(b)))

    def typed_file(path):
        async def go():
            await asyncio.sleep(1.5)
            type_path(path)
            key(0x0D)
            await asyncio.sleep(1.0)
        return go

    async def from_grid_menu(item):
        """The grid's own menu: a real click on its button, then on the item once its availability has answered."""
        t.click("properties.effect.presets.menu")
        start = time.monotonic()
        while time.monotonic() - start < 10.0:
            if t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.getAttribute('aria-disabled') ?? null"
                        % json.dumps(menu_item(item))) == "false":
                break
            await asyncio.sleep(0.1)
        else:
            raise RuntimeError(f"the presets menu does not offer {item}")
        await asyncio.sleep(0.4)
        t.click(menu_item(item))

    file_of = lambda name: t.work / name  # noqa: E731

    def without(name, then):
        async def go():
            file_of(name).unlink(missing_ok=True)
            await then()
        return go

    def exported(name):
        def match(sent, _b):
            q = (sent[0].get("params") or {}) if len(sent) == 1 else {}
            return (len(sent) == 1 and sent[0].get("command") == "fx.preset.export" and q.get("presetIds") == [ctx["preset"]]
                    and q.get("overwrite") is True and same_file(q.get("path"), file_of(name)))
        return match

    def holds_preset(name):
        return lambda b, a, k: file_of(name).exists() and "D39 Soft" in file_of(name).read_text(encoding="utf-8")

    files = {**on_page, "mcpReason": picker, "wait": 1.5, "label": None}
    rows.append({**files, "name": "Preset menu › Export…", "spec": f"{spec_line('fx.preset.export')}; 06 §3.7",
                 "action": lambda: ("context", preset_button(), menu_item("export")),
                 "setup": without("d39-preset.json", soft), "post_click": typed_file(file_of("d39-preset.json")),
                 "expect": ("fx.preset.export", {}), "sentMatch": exported("d39-preset.json"),
                 "effect": holds_preset("d39-preset.json")})

    async def export_all():
        await from_grid_menu("exportAll")
        await typed_file(file_of("d39-presets.json"))()
        return "real clicks on the presets menu and Export All of Mine…, a typed path and Enter in the system's dialog"
    rows.append({**files, "name": "Presets menu › Export All of Mine…", "spec": f"{spec_line('fx.preset.export')}; 06 §3.7",
                 "custom": export_all, "setup": without("d39-presets.json", soft), "expect": ("fx.preset.export", {}),
                 "sentMatch": exported("d39-presets.json"), "effect": holds_preset("d39-presets.json")})

    async def on_file_only():
        await soft()
        await cmd("fx.preset.export", {"presetIds": [ctx["preset"]], "path": str(file_of("d39-import.json")), "overwrite": True})
        await cmd("fx.preset.delete", {"presetId": ctx["preset"], "confirm": True})
        await asyncio.sleep(0.5)

    async def import_file():
        await from_grid_menu("import")
        await typed_file(file_of("d39-import.json"))()
        return "real clicks on the presets menu and Import…, a typed path and Enter in the system's dialog"
    rows.append({**files, "name": "Presets menu › Import…", "spec": f"{spec_line('fx.preset.import')}; 06 §3.7",
                 "custom": import_file, "setup": on_file_only, "expect": ("fx.preset.import", {}),
                 "sentMatch": lambda sent, b: len(sent) == 1 and sent[0].get("command") == "fx.preset.import"
                 and list(sent[0].get("params") or {}) == ["path"] and same_file(sent[0]["params"]["path"], file_of("d39-import.json")),
                 "effect": lambda b, a, k: not b["presets"] and list(a["presets"].values()) == ["D39 Soft"]})

    # ----- the Timeline's row menu (06 §2.8, §4.1; design note 5 §4), in both forms -------------------------------------
    def on_row(type_, **kw):
        async def go():
            await effect(type_, page=False, **kw)()
            await cmd("window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})
            await shown(f"timeline.row.{ctx['fx']}")
            await asyncio.sleep(0.5)
        return go

    def row_item(item):
        return lambda: ("context", f"timeline.row.{ctx['fx']}", f"timeline.rowMenu.timeline.row.{item}", None)
    rows.append({**base, "name": "Timeline row menu › Add Keyframe (an effect)", "spec": f"{spec_line('fx.keyframe.add')}; 06 §4.1",
                 "action": row_item("addEffectKey"), "setup": on_row("blur"), "undoOf": "fx.keyframe.add",
                 "expect": lambda b: ("fx.keyframe.add", {"effectId": ctx["fx"], "frame": 5}),
                 "effect": lambda b, a, k: b["key"] is False and a["key"] is True})
    rows.append({**base, "name": "Timeline row menu › Remove Keyframe (an effect)",
                 "spec": f"{spec_line('fx.keyframe.remove')}; 06 §4.1",
                 "action": row_item("removeEffectKey"), "setup": on_row("blur", keys=(5, 9)), "undoOf": "fx.keyframe.remove",
                 "expect": lambda b: ("fx.keyframe.remove", {"effectId": ctx["fx"], "frame": 5}),
                 "effect": lambda b, a, k: b["key"] is True and a["key"] is False})
    rows.append({**base, "name": "Timeline row menu › Function Editor (an effect)",
                 "spec": f"{spec_line('anim.functionEditor.open')}; 06 §4.1",
                 "action": row_item("functionEditor"), "setup": on_row("blur"), "label": None,
                 "expect": lambda b: ("anim.functionEditor.open", {"nodeId": ctx["fx"], "channel": "radius"}),
                 "effect": lambda b, a, k: a["curve"] == [ctx["fx"], "radius"], "after": no_curve})
    rows.append({**base, "name": "Timeline row menu › Show Effect Parameters",
                 "spec": f"{spec_line('timeline.effectParameterRows.set')}; 06 §2.8",
                 "action": row_item("effectParameters"), "setup": on_row("clipping"), "label": None, "toggle": True,
                 "expect": lambda b: ("timeline.effectParameterRows.set", {"elementId": ctx["fx"],
                                                                           "visible": not b["rows"][ctx["fx"]]}),
                 "effect": lambda b, a, k: a["rows"][ctx["fx"]] is (not b["rows"][ctx["fx"]])})

    # ----- Preferences › Display, Final pictures (06 §6.9; design note 5 §5.4): staged, sent at OK as one command -------
    RENDERER = {"overlayBuffering": True, "finalHighQualityTextures": True, "finalTextureCacheMB": 1024, "previewCacheMB": 200}

    async def renderer_known():
        await cmd("fx.renderer.options.set", {"values": RENDERER})

    async def renderer():
        values = (await cmd("fx.renderer.options.get", {})).get("values") or {}
        return {k: values.get(k) for k in RENDERER}

    left: dict = {}

    def in_preferences(edit, what):
        async def flow():
            choose_menu(["File", "Preferences"])
            await shown("preferences.category.display")
            t.click("preferences.category.display")
            await shown("preferences.renderer.overlayBuffering")
            # Opening the dialog is the menu item's own command (its own row): the row records what OK sends.
            t.clear()
            await edit()
            await asyncio.sleep(0.3)
            t.click("preferences.submit")
            return f"real input in Preferences › Display ({what}), then OK"
        return flow

    def typed_there(ident, text):
        async def edit():
            t.click(ident)
            key(0x41, 0x11)
            type_text(text)
            key(0x09)
            await asyncio.sleep(0.3)
            left[ident] = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                                   " return e ? {value: e.value, problem: e.dataset.ttProblem ?? null} : null; })()" % json.dumps(ident))
        return edit

    def clicked_there(ident):
        async def edit():
            t.click(ident)
        return edit

    prefs = {**base, "spec": f"{spec_line('fx.renderer.options.set')}; 06 §6.9", "action": ("none",), "osOnly": True,
             "mcpReason": "the options are staged in the Preferences dialog and sent by its OK", "setup": renderer_known,
             "state": renderer, "undoOf": "fx.renderer.options.set", "after": renderer_known, "wait": 1.2}
    for name in ("overlayBuffering", "finalHighQualityTextures"):
        rows.append({**prefs, "name": f"Preferences › Display › {name}",
                     "custom": in_preferences(clicked_there(f"preferences.renderer.{name}"), name),
                     "expect": ("fx.renderer.options.set", {"values": {name: False}}),
                     "effect": (lambda n_: lambda b, a, k: b[n_] is True and a[n_] is False)(name)})
    for name, text, value in (("finalTextureCacheMB", "512", 512), ("previewCacheMB", "300", 300)):
        ident = f"preferences.renderer.{name}"
        rows.append({**prefs, "name": f"Preferences › Display › {name}", "custom": in_preferences(typed_there(ident, text), name),
                     "expect": ("fx.renderer.options.set", {"values": {name: value}}),
                     "effect": (lambda n_, v_: lambda b, a, k: a[n_] == v_ != b[n_])(name, value)})
        for kind, wrong in (("invalid", "abc"), ("out of range", "10")):
            rows.append({**prefs, "name": f"Preferences › Display › {name} ({kind})",
                         "custom": in_preferences(typed_there(ident, wrong), name), "expect": None, "undoOf": None, "label": None,
                         "effect": (lambda i_, n_: lambda b, a, k: a == b and (left.get(i_) or {}).get("problem") is not None
                                    and _same_number((left.get(i_) or {}).get("value"), b[n_]))(ident, name)})

    # ----- the agent popover (ruling G-39 item 3): Escape closes it, and it is no wider than it may be ------------------
    async def popover_escape():
        # The indicator names the call in progress and is wider then: clicked once it has named the session alone for a
        # moment, as a person would, for its centre is not where it was otherwise.
        quiet = 0
        for _ in range(100):
            value = t.cdp.js("document.querySelector('[data-tt-id=\"agent\"]')?.dataset.ttValue ?? null")
            quiet = quiet + 1 if value == "connected" else 0
            if quiet >= 8:
                break
            await asyncio.sleep(0.1)
        else:
            raise RuntimeError("the agent indicator does not come to rest")
        if not present("agent.popover"):
            t.click("agent.toggle")
        for _ in range(50):
            if present("agent.popover"):
                break
            await asyncio.sleep(0.1)
        else:
            raise RuntimeError("a click on the agent indicator opens no popover")
        box = t.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"agent.popover\"]').getBoundingClientRect();"
                       " return [b.left, b.width, window.innerWidth]; })()")
        if box[0] < 0 or box[0] + box[1] > box[2] or box[1] > 482:
            raise RuntimeError(f"the agent popover is wider than it may be, or outside the window: {box}")
        key(0x1B)
        return "a real click on the agent indicator, then a real Escape"
    rows.append({**base, "name": "agent indicator › Escape closes its popover", "spec": "11 §6.4; ruling G-39 item 3",
                 "action": ("none",), "custom": popover_escape, "setup": cleared, "expect": None, "label": None, "osOnly": True,
                 "mcpReason": "the popover is opened by a click and closed by a key, which only real input reaches",
                 "effect": lambda b, a, k: a == b and not present("agent.popover")})

    # M7 C7.3b: the particle effects and the Effect preview panel.
    rows.extend(particle_rows(SimpleNamespace(
        t=t, cmd=cmd, ctx=ctx, mcp=mcp, shown=shown, present=present, cleared=cleared, listed=listed, own_presets=own_presets,
        bob=bob, base=base, on_page=on_page, slid=slid, typed=typed, clicked=clicked, refused=refused)))

    async def back_to_bob():
        await cleared()
        await cmd("window.toolbar.set", {"toolbarId": "effectTools", "visible": False})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})
    rows.append({"name": "Effects › fixture back to Bob alone", "spec": "D-60 item 3", "skip": True, "setup": back_to_bob,
                 "family": "effects"})
    return rows


async def sound_rows(t: Table, bob: str) -> list:
    """Every commanded control of sound in the window (M8 C8.1b; design notes 6 and 7): the Sound tools palette, the
    sound element editor (its transports, frame buttons, fields, switches, context menu, Import, Delete, OK and Cancel),
    the sound items of the Timeline's row, cell and ruler menus, the Exposure Sheet's sound cell menu and the Properties
    sound page. Every row is the sound family's (`--share sound`, the `sound gui` job, ruling E-81) and starts from the
    fixture: "D39 Sound", a sound element of one placement of a two-second WAV the script writes (silence: nothing is
    heard), at frames 1 to 48 of Bob's scene, the current element at frame 3. Playing needs an output device: where there
    is none (the CI runners) a one-shot ends at once (07 line 126), so a Play row checks what was sent and, with a
    device, that the editor names what plays. The choices of the sound questions are the D-44 rows'
    (scripts/c43-d44-flows.py `sound_rows`)."""
    rows: list = []
    cmd = t.cmd
    ctx: dict = {}
    mcp = isinstance(t, McpTable)
    wav = t.work / "d39-voice.wav"
    wav2 = t.work / "d39-take.wav"
    picker = ("the system file choice is the operating system's own dialog (a typed path), which only real input "
              "reaches; an agent passes the path as the command's parameter")
    page_tab = ("the sound page is the Properties panel's Element page, chosen by a tab, which only real input reaches; "
                "an agent sends the command the row expects")
    typed_reason = "a typed value is the person's input; the field's declared reference is the current value"

    def write_wav(path, seconds):
        import struct
        data = b"\x00\x00" * int(48_000 * seconds)
        head = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, 48_000,
                                                                                         96_000, 2, 16)
        path.write_bytes(head + b"data" + struct.pack("<I", len(data)) + data)

    async def run(n, p):  # a step tolerated when it has nothing to do
        return await e2e.run_cmd(t.s, n, p)

    def present(ident):
        return bool(t.cdp.js("!!document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')" % json.dumps(ident)))

    async def shown(ident, timeout=20.0):
        # A wait for a state (D-45).
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if (McpTable.node(await t.tree(), ident) is not None) if mcp else present(ident):
                return True
            await asyncio.sleep(0.2)
        raise RuntimeError(f"the window does not show {ident}")

    async def sounds():
        listed = (await cmd("element.list", {})).get("elements") or []
        return [e["id"] for e in listed if e.get("type") == "sound"]

    async def cleared():
        await run("sound.stop", {})
        await run("sound.editor.close", {"commit": False})
        for e in await sounds():
            await run("element.delete", {"elementIds": [e]})
        await cmd("sound.playback.set", {"enabled": True})
        await cmd("sound.scrubbing.set", {"enabled": False})
        await run("window.panel.set", {"panelId": "soundEditor", "visible": False})
        await cmd("app.context.set", {"elementId": bob, "frame": 1})

    async def made():
        """The fixture: "D39 Sound" with its placement `ctx["p"]` at frames 1-48, current at frame 3."""
        await cleared()
        write_wav(wav, 2.0)
        write_wav(wav2, 0.5)
        scene = ctx["scene"] = (await cmd("app.state.get", {}))["scene"]["id"]
        got = await cmd("sound.import", {"path": str(wav), "frame": 1, "sceneId": scene, "newElementName": "D39 Sound"})
        ctx["snd"], ctx["p"] = got.get("elementId"), got.get("placementId")
        await cmd("app.context.set", {"elementId": ctx["snd"], "frame": 3})

    def setup(*steps):
        async def go():
            await made()
            for s in steps:
                await s()
            await asyncio.sleep(0.5)
        return go

    async def editing():
        await cmd("sound.editor.open", {"elementId": ctx["snd"]})
        await cmd("sound.editor.state.set", {"selectedPlacementId": ctx["p"], "currentFrame": 3, "zoom": 50,
                                             "loop": False, "scrubbing": False})
        await cmd("window.panel.set", {"panelId": "soundEditor", "visible": True, "floating": False, "focus": True})
        await shown("soundEditor.ok")
        await shown("soundEditor.rewind")

    def held(**change):
        """An edit the editor holds (07 §9.1): the placement moved in the editor's copy."""
        async def go():
            await cmd("sound.placement.move", {"placementId": ctx["p"], "onOverlap": "clamp", **change})
        return go

    async def state():
        ed = await cmd("sound.editor.state.get", {})
        settings = await cmd("sound.settings.get", {})
        app = await cmd("app.state.get", {})
        out = {"sounds": await sounds(), "frame": app.get("frame"),
               "editor": {k: ed.get(k) for k in ("open", "elementId", "selectedPlacementId", "currentFrame", "zoom",
                                                 "scrubbing", "loop", "dirty", "pointer")},
               "playing": (ed.get("playing") or {}).get("kind"),
               "playback": settings.get("playback"), "scrubbing": settings.get("scrubbing"),
               "waveforms": settings.get("waveforms"), "device": settings.get("deviceAvailable")}
        if ctx.get("snd") in out["sounds"]:
            listed = await cmd("sound.placement.list", {"elementId": ctx["snd"]})
            out["streamed"] = listed.get("streamed")
            out["placements"] = [(p.get("placementId"), p.get("startFrame"), p.get("stopFrame"), p.get("inPoint"),
                                  p.get("outPoint"), p.get("loops"), p.get("volume"), len(p.get("envelope") or []))
                                 for p in listed.get("placements") or []]
        sel = (await run("cell.selection.get", {})).get("result") or {}
        out["cells"] = [sel.get("elementIds"), sel.get("from"), sel.get("to")]
        return out

    def mine(s):
        return next((p for p in s.get("placements") or [] if p[0] == ctx.get("p")), None)

    async def stopped():
        await run("sound.stop", {})
        await run("sound.editor.close", {"commit": False})

    base = {"state": state, "family": "sound", "disabled": None, "after": stopped}
    in_editor = {**base, "setup": setup(editing)}

    def clicked(ident):
        async def flow():
            return f"{t.click(ident)} on {ident}"
        return flow

    def typed(ident, text):
        async def flow():
            t.click(ident)
            key(0x41, 0x11)
            type_text(text)
            key(0x0D)
            return f"a real click on {ident}, {text!r} typed over its text, Enter"
        return flow

    def same_file(a, b):
        return a is not None and os.path.normcase(os.path.abspath(str(a))) == os.path.normcase(os.path.abspath(str(b)))

    def from_file(ident, extra=None):
        """A real click on the control, then the take's path typed in the system's dialog and Enter."""
        async def flow():
            how = t.click(ident) if extra is None else await extra()
            await asyncio.sleep(1.5)
            type_path(wav2)
            key(0x0D)
            await asyncio.sleep(1.0)
            return f"{how}, then the take's path typed in the system's dialog and Enter"
        return flow

    def imported(params):
        def match(sent, _b):
            q = dict((sent[0].get("params") or {})) if len(sent) == 1 else {}
            path = q.pop("path", None)
            want = params() if callable(params) else params
            return (len(sent) == 1 and sent[0].get("command") == "sound.import" and q == want
                    and same_file(path, wav2))
        return match

    # A one-shot plays only with an output device; without one it ends at once (07 line 126).
    def plays(kind):
        return lambda b, a, k: a["playing"] == kind if a["device"] else a["playing"] is None

    sp = lambda c: spec_line(c)  # noqa: E731
    pid = lambda: {"placementId": ctx["p"]}  # noqa: E731

    # ----- the Sound tools palette (07 lines 156, 369, 623, §8; design note 7) ---------------------------------------
    async def palette():
        await cmd("window.toolbar.set", {"toolbarId": "soundTools", "visible": True, "floating": False})
        await shown("soundTools.edit")

    tools = {**base, "setup": setup(palette)}
    rows.append({**tools, "name": "Sound tools › Import Sound…", "spec": f"{sp('sound.import')}; 07 line 156, §2.1",
                 "action": ("none",), "custom": from_file("soundTools.import"), "expect": ("sound.import", {}),
                 "sentMatch": imported(lambda: {"sceneId": ctx["scene"]}), "undoOf": "sound.import", "osOnly": True,
                 "mcpReason": picker, "wait": 1.5,
                 # Import Sound as a new element (07 §3, §4.1), though D39 Sound is current.
                 "effect": lambda b, a, k: len(a["sounds"]) == 2 and a["placements"] == b["placements"]})
    rows.append({**tools, "name": "Sound tools › Edit Sound", "spec": f"{sp('sound.editor.open')}; 07 line 369",
                 "action": ("dom", "soundTools.edit"), "expect": lambda b: ("sound.editor.open", {"elementId": ctx["snd"]}),
                 "label": None, "effect": lambda b, a, k: not b["editor"]["open"] and a["editor"]["open"]
                 and a["editor"]["elementId"] == ctx["snd"], "disabled": ("dom", "soundTools.edit")})
    for item, command, field in (("playback", "sound.playback.set", "playback"),
                                 ("scrubbing", "sound.scrubbing.set", "scrubbing")):
        rows.append({**tools, "name": f"Sound tools › {'Sound Playback' if item == 'playback' else 'Scrubbing'}",
                     "spec": f"{sp(command)}; 07 §8", "action": ("dom", f"soundTools.{item}"), "toggle": True,
                     "expect": (lambda c_, f_: lambda b: (c_, {"enabled": not b[f_]}))(command, field), "label": None,
                     "effect": (lambda f_: lambda b, a, k: a[f_] is (not b[f_]))(field),
                     "disabled": ("dom", f"soundTools.{item}")})

    # ----- the main menu's Element › Import Sound… and Edit Sound (07 lines 156, 368) ---------------------------------
    async def menu_import():
        key(0x1B)
        key(0x1B)
        # The native menu shows the label without its ellipsis (as `menu_labels` reads it).
        choose_menu(["Element", "Import Sound"])
        return "real native menu clicks on Element › Import Sound…"

    rows.append({**base, "setup": setup(), "name": "Element menu › Import Sound…",
                 "spec": f"{sp('sound.import')}; 07 line 156", "action": ("none",), "custom": from_file(None, menu_import),
                 "expect": ("sound.import", {}), "sentMatch": imported(lambda: {"sceneId": ctx["scene"]}),
                 "undoOf": "sound.import", "osOnly": True, "mcpReason": picker, "wait": 1.5,
                 # A new sound element (07 line 156), though D39 Sound is current.
                 "effect": lambda b, a, k: len(a["sounds"]) == 2 and a["placements"] == b["placements"]})
    rows.append({**base, "setup": setup(), "name": "View menu › Sound Waveforms", "spec": f"{sp('sound.waveforms.set')}; 07 §8.1",
                 "action": ("menu", ["View", "Sound Waveforms"]), "toggle": True, "label": None,
                 "expect": lambda b: ("sound.waveforms.set", {"enabled": not b["waveforms"]}),
                 # A per-user setting: enabled without a project too (01 §1.3), so no disabled check.
                 "effect": lambda b, a, k: a["waveforms"] is (not b["waveforms"])})
    rows.append({**base, "setup": setup(), "name": "Element menu › Edit Sound",
                 "spec": f"{sp('sound.editor.open')}; 07 line 368", "action": ("menu", ["Element", "Edit Sound"]),
                 # The GUI's completion names the current element, which the command requires (`host.rs` `complete`).
                 "label": None, "expect": lambda b: ("sound.editor.open", {"elementId": ctx["snd"]}),
                 "effect": lambda b, a, k: not b["editor"]["open"] and a["editor"]["open"]
                 and a["editor"]["elementId"] == ctx["snd"], "disabled": ("menu", ["Element", "Edit Sound"])})

    # ----- the sound element editor: the element panel (07 §9.2) -------------------------------------------------------
    for item, frame in (("first", 1), ("previous", 2), ("next", 4), ("last", 48)):
        rows.append({**in_editor, "name": f"Sound element editor › {item.title()} Frame",
                     "spec": f"{sp('sound.editor.state.set')}; 07 §9.2", "action": ("dom", f"soundEditor.{item}"),
                     "expect": ("sound.editor.state.set", {"currentFrame": frame}), "label": None,
                     "effect": (lambda f_: lambda b, a, k: b["editor"]["currentFrame"] == 3
                                and a["editor"]["currentFrame"] == f_)(frame)})
    for item, field in (("loop", "loop"), ("scrubbing", "scrubbing")):
        rows.append({**in_editor, "name": f"Sound element editor › {item.title()}",
                     "spec": f"{sp('sound.editor.state.set')}; 07 §9.2, §9.4", "action": ("dom", f"soundEditor.{item}"),
                     "toggle": True, "label": None,
                     "expect": (lambda f_: lambda b: ("sound.editor.state.set", {f_: not b["editor"][f_]}))(field),
                     "effect": (lambda f_: lambda b, a, k: a["editor"][f_] is (not b["editor"][f_]))(field)})
    rows.append({**in_editor, "name": "Sound element editor › Play", "spec": f"{sp('sound.play')}; 07 §9.2",
                 "action": ("dom", "soundEditor.play"), "label": None,
                 "expect": lambda b: ("sound.play", {"elementId": ctx["snd"], "fromFrame": 3, "loop": False}),
                 "effect": plays("element"), "wait": 0.4})
    rows.append({**in_editor, "name": "Sound element editor › Streamed",
                 "spec": f"{sp('sound.element.streamed.set')}; 07 §9.2", "action": ("dom", "soundEditor.streamed"),
                 "toggle": True, "label": None,
                 "expect": lambda b: ("sound.element.streamed.set", {"elementId": ctx["snd"], "enabled": not b["streamed"]}),
                 "effect": lambda b, a, k: a["streamed"] is (not b["streamed"])})
    fields = {**in_editor, "action": ("none",), "osOnly": True, "mcpReason": typed_reason, "label": None}
    for ident, text, command, params, at in (
            ("startFrame", "5", "sound.placement.move", {"startFrame": 5, "onOverlap": "clamp"}, lambda p: p[1] == 5),
            ("stopFrame", "30", "sound.placement.trim", {"stopFrame": 30}, lambda p: p[2] == 30),
            ("inPoint", "0.5", "sound.placement.set", {"inPoint": 0.5}, lambda p: p[3] == 0.5),
            ("outPoint", "1.5", "sound.placement.set", {"outPoint": 1.5}, lambda p: p[4] == 1.5),
            ("loops", "2", "sound.placement.set", {"loops": 2}, lambda p: p[5] == 2),
            ("volume", "-6", "sound.placement.set", {"volume": -6}, lambda p: p[6] == -6)):
        rows.append({**fields, "name": f"Sound element editor › {ident} (typed)",
                     "spec": f"{sp(command)}; 07 §9.2, §9.3", "custom": typed(f"soundEditor.{ident}", text),
                     "expect": (lambda c_, q_: lambda b: (c_, {**pid(), **q_}))(command, params),
                     # Held in the editor's copy: no step until OK (07 §9.1).
                     "effect": (lambda at_: lambda b, a, k: bool(mine(a)) and at_(mine(a)) and not at_(mine(b))
                                and a["editor"]["dirty"])(at)})
    rows.append({**fields, "name": "Sound element editor › Zoom (typed)", "spec": f"{sp('sound.editor.state.set')}; 07 §9.4",
                 "custom": typed("soundEditor.zoom", "70"), "expect": ("sound.editor.state.set", {"zoom": 70}),
                 "effect": lambda b, a, k: b["editor"]["zoom"] == 50 and a["editor"]["zoom"] == 70})

    # ----- the current-sound panel (07 §9.3) and its context menu (07 §9.5) ---------------------------------------------
    async def pointed():
        await cmd("sound.editor.state.set", {"pointer": 1.0})
        await shown("soundEditor.pointer")

    rows.append({**in_editor, "name": "Sound element editor › Rewind", "spec": f"{sp('sound.editor.state.set')}; 07 §9.3",
                 "setup": setup(editing, pointed), "action": ("dom", "soundEditor.rewind"), "label": None,
                 "expect": ("sound.editor.state.set", {"pointer": 0.0}),
                 "effect": lambda b, a, k: b["editor"]["pointer"] == 1.0 and a["editor"]["pointer"] == 0.0})
    rows.append({**in_editor, "name": "Sound element editor › Play Sound", "spec": f"{sp('sound.play')}; 07 §9.3",
                 "setup": setup(editing, pointed), "action": ("dom", "soundEditor.playSound"), "label": None,
                 # The pointer at 1 s is frame 25 of the placement (24 frames a second from frame 1).
                 "expect": lambda b: ("sound.play", {**pid(), "fromFrame": 25}), "effect": plays("placement"),
                 "wait": 0.4})
    for item, label, command, params in (("fadeIn", "Fade In", "sound.fade.apply", {"type": "in"}),
                                         ("fadeOut", "Fade Out", "sound.fade.apply", {"type": "out"}),
                                         ("fadeInOut", "Fade In and Out", "sound.fade.apply", {"type": "inOut"}),
                                         ("removeEnvelope", "Remove Envelope", "sound.envelope.clear", {})):
        steps = (editing, lambda: cmd("sound.fade.apply", {**pid(), "type": "in"})) if not params else (editing,)
        rows.append({**in_editor, "name": f"Sound element editor menu › {label}", "spec": f"{sp(command)}; 07 §9.5",
                     "setup": setup(*steps), "label": None,
                     "action": ("context", "soundEditor.sourcePanel", f"soundEditor.contextMenu.soundEditor.{item}"),
                     "expect": (lambda c_, q_: lambda b: (c_, {**pid(), **q_}))(command, params),
                     "effect": (lambda clear_: lambda b, a, k: (mine(b)[7] > 0 and mine(a)[7] == 0) if clear_
                                else (mine(b)[7] == 0 and mine(a)[7] > 0))(not params)})

    # ----- Import, Delete, OK and Cancel (07 §9.1, §9.7) ----------------------------------------------------------------
    rows.append({**in_editor, "name": "Sound element editor › Import…", "spec": f"{sp('sound.import')}; 07 §9.7, §4.2",
                 "action": ("none",), "custom": from_file("soundEditor.import"), "expect": ("sound.import", {}),
                 # At the editor's frame 3, occupied: the take starts at the first free frame after the placement.
                 "sentMatch": imported(lambda: {"elementId": ctx["snd"], "frame": 3, "onOverlap": "nextFree"}),
                 # Into the element being edited: held in the editor's copy, no step until OK (07 §9.1).
                 "label": None, "osOnly": True, "mcpReason": picker, "wait": 1.5,
                 "effect": lambda b, a, k: len(a["placements"]) == 2
                 and any(p[0] != ctx["p"] and p[1] == 49 for p in a["placements"])})
    rows.append({**in_editor, "name": "Sound element editor › Delete",
                 "spec": f"{sp('sound.placement.remove')}; 07 §9.7", "action": ("dom", "soundEditor.delete"),
                 "label": None, "expect": lambda b: ("sound.placement.remove", pid()),
                 "effect": lambda b, a, k: mine(b) is not None and mine(a) is None and a["editor"]["dirty"]})
    rows.append({**in_editor, "name": "Sound element editor › OK", "spec": f"{sp('sound.editor.close')}; 07 §9.1",
                 "setup": setup(editing, held(startFrame=5)), "action": ("dom", "soundEditor.ok"),
                 "expect": ("sound.editor.close", {"commit": True}), "label": "Edit Sound",
                 "effect": lambda b, a, k: b["editor"]["dirty"] and not a["editor"]["open"] and mine(a)[1] == 5})
    rows.append({**in_editor, "name": "Sound element editor › Cancel", "spec": f"{sp('sound.editor.close')}; 07 §9.1",
                 "action": ("dom", "soundEditor.cancel"), "expect": ("sound.editor.close", {"commit": False}),
                 "label": None, "effect": lambda b, a, k: b["editor"]["open"] and not a["editor"]["open"]})

    # ----- the Properties sound page (07 §5) ----------------------------------------------------------------------------
    async def on_page():
        await cmd("window.panel.set", {"panelId": "properties", "visible": True, "floating": False, "focus": True})
        await asyncio.sleep(0.4)
        if not mcp:
            t.click("properties.page.element")
        await shown("properties.sound.edit")

    page = {**base, "setup": setup(on_page), "action": ("none",), "osOnly": True, "mcpReason": page_tab}
    rows.append({**page, "name": "Properties sound page › Edit Sound", "spec": f"{sp('sound.editor.open')}; 07 §5",
                 "custom": clicked("properties.sound.edit"), "label": None,
                 "expect": lambda b: ("sound.editor.open", {"elementId": ctx["snd"]}),
                 "effect": lambda b, a, k: a["editor"]["open"] and a["editor"]["elementId"] == ctx["snd"]})
    rows.append({**page, "name": "Properties sound page › Import…", "spec": f"{sp('sound.import')}; 07 §5, §4.1",
                 "custom": from_file("properties.sound.import"), "expect": ("sound.import", {}),
                 "sentMatch": imported(lambda: {"elementId": ctx["snd"]}), "undoOf": "sound.import", "wait": 1.5,
                 # At the current frame 3, inside the placement: split there and the later half shifted (07 §4.2 rule 3).
                 "mcpReason": picker, "effect": lambda b, a, k: sorted(p[1] for p in a["placements"]) == [1, 3, 15]})

    # ----- the Timeline's sound items (07 lines 369, 623; 04 lines 704-706) ----------------------------------------------
    async def on_timeline():
        await cmd("window.panel.set", {"panelId": "timeline", "visible": True, "focus": True})
        await cmd("timeline.view.set", {"zoomLevel": 6, "firstFrame": 1})
        await shown(f"timeline.row.{ctx['snd']}")

    cell = TL_LAYOUT["zoomLevels"][6]["cellWidth"]
    timeline = {**base, "setup": setup(on_timeline)}
    row_item = lambda i: lambda: ("context", f"timeline.row.{ctx['snd']}", f"timeline.rowMenu.timeline.row.{i}", None)  # noqa: E731
    rows.append({**timeline, "name": "Timeline row menu › Edit Sound", "spec": f"{sp('sound.editor.open')}; 07 line 369",
                 "action": row_item("editSound"), "label": None,
                 "expect": lambda b: ("sound.editor.open", {"elementId": ctx["snd"]}),
                 "effect": lambda b, a, k: a["editor"]["open"] and a["editor"]["elementId"] == ctx["snd"]})
    # 07 §8.1, 04 §11.11: Waveform display, one state with `sound.waveforms.set`.
    rows.append({**timeline, "name": "Timeline row menu › Sound Waveforms",
                 "spec": f"{sp('timeline.soundWaveforms.set')}; 07 §8.1", "action": row_item("waveforms"),
                 "toggle": True, "label": None,
                 "expect": lambda b: ("timeline.soundWaveforms.set", {"enabled": not b["waveforms"]}),
                 "effect": lambda b, a, k: a["waveforms"] is (not b["waveforms"])})

    async def row_import():
        r = t.cdp.js("(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']');"
                     " if (!e) return null; e.scrollIntoView({block: 'center'}); const b = e.getBoundingClientRect();"
                     " return [b.x + Math.min(60, b.width / 2), b.y + b.height / 2, window.devicePixelRatio || 1]; })()"
                     % json.dumps(f"timeline.row.{ctx['snd']}"))
        if not r:
            raise RuntimeError("the sound's Timeline row is absent")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        right_click_screen(origin.x + r[0] * r[2], origin.y + r[1] * r[2])
        item = "timeline.rowMenu.timeline.row.importSound"
        for _ in range(50):
            if t.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']')?.getAttribute('aria-disabled')"
                        " ?? null" % json.dumps(item)) == "false":
                break
            await asyncio.sleep(0.1)
        else:
            raise RuntimeError("the row menu offers no Import Sound")
        await asyncio.sleep(0.3)
        return f"a real secondary click on the row, {t.click(item)} on Import Sound…"

    rows.append({**timeline, "name": "Timeline row menu › Import Sound…", "spec": f"{sp('sound.import')}; 07 line 156",
                 "action": ("none",), "custom": from_file(None, row_import), "expect": ("sound.import", {}),
                 "sentMatch": imported(lambda: {"sceneId": ctx["scene"]}), "undoOf": "sound.import", "osOnly": True,
                 "mcpReason": picker, "wait": 1.5,
                 "effect": lambda b, a, k: len(a["sounds"]) == 2 and a["placements"] == b["placements"]})
    at_cell = lambda f: lambda: {"x_of": "timeline.tracks", "x": (f - 1) * cell + cell // 2,  # noqa: E731
                                 "y_of": f"timeline.row.{ctx['snd']}"}
    rows.append({**timeline, "name": "Timeline cell menu › Edit Sound", "spec": f"{sp('sound.editor.open')}; 07 line 369",
                 "action": lambda: ("context", "timeline.tracks", "timeline.cellMenu.timeline.cell.editSound", at_cell(5)()),
                 "label": None, "expect": lambda b: ("sound.editor.open", {"elementId": ctx["snd"], **pid()}),
                 "effect": lambda b, a, k: a["editor"]["open"] and a["editor"]["elementId"] == ctx["snd"]
                 and a["editor"]["selectedPlacementId"] == ctx["p"]})
    rows.append({**timeline, "name": "Timeline cell menu › Split Sound Here",
                 "spec": f"{sp('sound.placement.split')}; 07 §6.2",
                 "action": lambda: ("context", "timeline.tracks", "timeline.cellMenu.timeline.cell.splitSound", at_cell(5)()),
                 "undoOf": "sound.placement.split", "expect": lambda b: ("sound.placement.split", {**pid(), "frame": 5}),
                 "effect": lambda b, a, k: sorted(p[1] for p in a["placements"]) == [1, 5]})
    async def clip_then_delete():
        # C81B-R1L-01 (H-25): a real click on the clip at frame 5 (it selects the placement's frames, and the press
        # makes the Timeline the panel Delete acts in), then the real Delete key: the placement goes, the element stays.
        r = t.cdp.js("(() => { const box = id => document.querySelector('[data-tt-id=' + JSON.stringify(id) + ']')"
                     "?.getBoundingClientRect(); const a = box('timeline.tracks'), b = box(%s); if (!a || !b) return null;"
                     " return [a.x + %d, b.y + b.height / 2, window.devicePixelRatio || 1]; })()"
                     % (json.dumps(f"timeline.row.{ctx['snd']}"), 4 * cell + cell // 2))
        if not r:
            raise RuntimeError("the sound's Timeline row is absent")
        h = front()
        origin = wintypes.POINT(0, 0)
        u32.ClientToScreen(h, ctypes.byref(origin))
        click_screen(int(origin.x + r[0] * r[2]), int(origin.y + r[1] * r[2]))
        await asyncio.sleep(0.8)
        front()
        key(0x2E)  # Delete
        await asyncio.sleep(0.8)
        return "a real click on the sound clip at frame 5, the real Delete key"

    rows.append({**timeline, "name": "Timeline sound clip › click, then Delete removes the placement (C81B-R1L-01)",
                 "spec": f"{sp('edit.delete')}; 04 line 640; 07 §6.2; C81B-R1L-01", "action": ("none",),
                 "custom": clip_then_delete, "expect": None,
                 "sentMatch": lambda sent, before: [c.get("command") for c in sent][-1:] == ["edit.delete"],
                 "undoOf": "edit.delete", "osOnly": True,
                 "mcpReason": "the press and the key are the person's: the press makes the Timeline the panel Delete acts "
                              "in (the pressedPanel report); an agent names the context in edit.delete",
                 # It deleted the element the click had made current (the Staging context): the element must stay.
                 "effect": lambda b, a, k: mine(b) is not None and mine(a) is None and ctx["snd"] in a["sounds"]})
    async def clip_drag_then_undo():
        # H-25: a clip drag is one undo step. A real drag of the clip from frame 5 to frame 8 (the placement moves three
        # frames later), checked moved, then the real Ctrl+Z: the placement is back at frame 1.
        r = t.cdp.js("(() => { const box = id => document.querySelector('[data-tt-id=' + JSON.stringify(id) + ']')"
                     "?.getBoundingClientRect(); const a = box('timeline.tracks'), b = box(%s); if (!a || !b) return null;"
                     " return [a.x, b.y + b.height / 2, window.devicePixelRatio || 1]; })()"
                     % json.dumps(f"timeline.row.{ctx['snd']}"))
        if not r:
            raise RuntimeError("the sound's Timeline row is absent")
        client = [((r[0] + (f - 1) * cell + cell // 2) * r[2], r[1] * r[2]) for f in (5, 6, 8)]
        front()
        times: dict = {}
        e6.os_drag(e2e.APP_PID["pid"], client, 0.06 * (len(client) - 1), 0.05, times)
        if "error" in times:
            raise RuntimeError(times["error"])
        await asyncio.sleep(0.8)
        moved = await state()
        if (mine(moved) or (None, None))[1] != 4:
            raise RuntimeError(f"the drag did not move the placement to frame 4: {mine(moved)}")
        front()
        key(0x5A, 0x11)  # Ctrl+Z
        await asyncio.sleep(0.8)
        return "a real drag of the sound clip from frame 5 to 8 (moved to 4), the real Ctrl+Z"

    rows.append({**timeline, "name": "Timeline sound clip › a drag, then Ctrl+Z puts it back in one step (H-25)",
                 "spec": f"{sp('sound.placement.move')}; {sp('edit.undo')}; 07 §6.2; H-25", "action": ("none",),
                 "custom": clip_drag_then_undo, "expect": None,
                 # The drag commits through the kernel's gesture planner (timing_gesture.rs: one sound.placement.move,
                 # checked above as the move to frame 4), not a command the window sends; the key sends edit.undo.
                 "sentMatch": lambda sent, before: [c.get("command") for c in sent] == ["edit.undo"],
                 "osOnly": True,
                 "mcpReason": "the drag and the key are the person's; an agent sends sound.placement.move and edit.undo",
                 "effect": lambda b, a, k: mine(b) is not None and mine(a) == mine(b)})
    for item, command, field, label in (("soundPlayback", "sound.playback.set", "playback", "Sound Playback"),
                                        ("soundScrubbing", "sound.scrubbing.set", "scrubbing", "Sound Scrubbing"),
                                        ("waveforms", "timeline.soundWaveforms.set", "waveforms", "Sound Waveforms")):
        rows.append({**timeline, "name": f"Timeline ruler menu › {label}", "spec": f"{sp(command)}; 07 §8",
                     "action": (lambda i_: lambda: ("context", "timeline.ruler", f"timeline.rulerMenu.timeline.ruler.{i_}",
                                                    {"x_of": "timeline.ruler", "x": 60, "y_of": "timeline.ruler"}))(item),
                     "toggle": True, "label": None,
                     "expect": (lambda c_, f_: lambda b: (c_, {"enabled": not b[f_]}))(command, field),
                     "effect": (lambda f_: lambda b, a, k: a[f_] is (not b[f_]))(field)})

    # ----- the Exposure Sheet's sound cell menu (07 §7.2; 04 §12.8) -----------------------------------------------------
    async def on_sheet():
        await cmd("window.panel.set", {"panelId": "xsheet", "visible": True, "focus": True})
        await shown(f"xsheet.header.{ctx['snd']}")

    sheet = {**base, "setup": setup(on_sheet)}
    sheet_item = lambda i: lambda: ("context", "xsheet.grid", f"xsheet.cellMenu.xsheet.cell.{i}",  # noqa: E731
                                    {"elementId": ctx["snd"], "frame": 2})
    for item, label, mode, span in (("selectSound", "Select Whole Sound", "whole", (1, 48)),
                                    ("selectToStart", "Select to Sound Start", "fromStart", (1, 2)),
                                    ("selectToEnd", "Select to Sound End", "toEnd", (2, 48))):
        rows.append({**sheet, "name": f"Exposure Sheet sound cell menu › {label}",
                     "spec": f"{sp('sound.range.select')}; 07 §7.2", "action": sheet_item(item), "label": None,
                     "expect": (lambda m_: lambda b: ("sound.range.select", {**pid(), "mode": m_, "frame": 2}))(mode),
                     "effect": (lambda s_: lambda b, a, k: a["cells"] == [[ctx["snd"]], *s_])(span)})
    rows.append({**sheet, "name": "Exposure Sheet sound cell menu › Delete Sound",
                 "spec": f"{sp('sound.placement.remove')}; 07 §7.2", "action": sheet_item("deleteSound"),
                 "undoOf": "sound.placement.remove", "expect": lambda b: ("sound.placement.remove", pid()),
                 "effect": lambda b, a, k: mine(b) is not None and mine(a) is None})
    rows.append({**sheet, "name": "Exposure Sheet sound cell menu › Play", "spec": f"{sp('sound.play')}; 07 §7.2",
                 "action": sheet_item("play"), "label": None, "wait": 0.4,
                 # 07 line 280: only the placement under the cell, from its start with nothing selected within it
                 # (C81B-R1S-01, C81B-R1L-02: it sent the element, whose other placements then played too).
                 "expect": lambda b: ("sound.play", pid()),
                 "effect": lambda b, a, k: True})
    rows.append({**sheet, "name": "Exposure Sheet sound cell menu › Stop", "spec": f"{sp('sound.stop')}; 07 §7.2",
                 "setup": setup(on_sheet, lambda: cmd("sound.play", {"elementId": ctx["snd"], "loop": True})),
                 # No Escape before the secondary click: with the one-shot playing it would stop it (07 D12).
                 "action": lambda: (*sheet_item("stop")(), {"escape": False}), "label": None,
                 "expect": ("sound.stop", {}),
                 "effect": lambda b, a, k: a["playing"] is None})
    # 07 D12: the platform's cancel key stops every one-shot sound, once nothing else (a gesture, a dialog) took it.
    rows.append({**sheet, "name": "Escape › Stop Sound (07 D12)", "spec": f"{sp('sound.stop')}; 07 D12",
                 "setup": setup(on_sheet, lambda: cmd("sound.play", {"elementId": ctx["snd"], "loop": True})),
                 "action": ("key", 0x1B, "Escape"), "label": None, "expect": ("sound.stop", {"all": True}),
                 "osOnly": True,
                 "mcpReason": "Escape is the window's own cancel key (07 D12), not a key binding: the agent's key tool reaches "
                              "it and the one-shot stops, but the command is the window's, which the activity record of the "
                              "agent's calls does not list; an agent stops every sound with sound.stop {all: true}",
                 "effect": lambda b, a, k: a["playing"] is None})

    async def sheet_import():
        await Table.do(t, sheet_item("importSound")())
        return "a real secondary click on the sound's cell at frame 2, a real click on Import Sound…"

    rows.append({**sheet, "name": "Exposure Sheet sound cell menu › Import Sound…",
                 "spec": f"{sp('sound.import')}; 07 line 177, §4.2", "action": ("none",),
                 "custom": from_file(None, sheet_import), "expect": ("sound.import", {}),
                 "sentMatch": imported(lambda: {"elementId": ctx["snd"], "frame": 2}), "undoOf": "sound.import",
                 "osOnly": True, "mcpReason": picker, "wait": 1.5,
                 # Insert and shift (07 §4.2 rule 3): the placement split at frame 2, the take between its halves.
                 "effect": lambda b, a, k: len(a["placements"]) == 3})

    async def back_to_bob():
        await cleared()
    rows.append({"name": "Sound › fixture back to Bob alone", "spec": "D-60 item 3", "skip": True, "setup": back_to_bob,
                 "family": "sound"})
    return rows


#: The families with a share of their own.
FAMILIES = ("xsheet", "scene", "colour", "effects", "sound")


def share_of(r: dict) -> str:
    """The CI job a row runs in (M5 ruling E-81; M6 ruling F-8; M7 rulings G-4, G-30): its family's (`FAMILIES`), else
    `rest`."""
    family = r.get("family")
    return family if family in FAMILIES else "rest"


async def share_check(t: Table, rows: list, share: str, only: set) -> None:
    """D-59 item 2 with M5 ruling E-81: every row the control coverage names ran in exactly one of the two CI jobs. Both
    jobs compute the same partition of the table by the rows' family: a name in both shares fails (none in both), and
    each job fails unless every coverage-named row of its share ran (with the other job's check, none in neither: the
    rest's share is every named row outside the sheet's family). The share is written to `share.json`."""
    if only:
        return
    cov39 = _load("c43d39coverage", "c43_d39_coverage.py")
    keys = (*FAMILIES, "rest")
    shares = {k: {r["name"] for r in rows if share_of(r) == k and not r.get("skip")} for k in keys}
    both = sorted(set().union(*(shares[a] & shares[b] for i, a in enumerate(keys) for b in keys[i + 1:])))
    named = cov39.named_rows()
    others = set().union(*(v for k, v in shares.items() if k != share)) if share != "all" else set()
    families = set().union(*(shares[k] for k in keys if k != "rest"))
    mine = named if share == "all" else (named & shares[share] if share != "rest" else named - families)
    ran = {r.get("name") for r in t.rows}
    missing = sorted(mine - ran)
    strays = sorted(ran & others) if share != "all" else []
    t.run.save("share.json", {"share": share, "assigned": sorted(mine), "ran": sorted(ran), "inBoth": both})
    t.run.check(not missing and not both and not strays and not cov39.problems(),
                f"D-39 coverage ({share}): every commanded control has its rows or a reason, every row named in this "
                "job's share ran, no row is in both shares and none ran outside its share",
                {"missing": missing, "inBoth": both, "outsideShare": strays, "problems": cov39.problems()})


#: The canvas back end the application is started with (`--canvas-backend`); None: its own choice.
CANVAS_BACKEND: str | None = None


async def session_all(app: str, run, out: Path, work: Path, only: set, mode: str = "os", share: str = "all") -> list:
    user = work / "user"
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 2048,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")
    discovery = work / "discovery.json"
    if mode == "os":
        os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={CDP_PORT}"
    # A webview browser process still running from an earlier launch with the same data folder (an earlier step of the
    # same CI job) would take this window and ignore the argument: this run gets a data folder of its own (WebView2's
    # environment variables override the application's values).
        os.environ["WEBVIEW2_USER_DATA_FOLDER"] = str(work / "webview2")
    proc = e2e.launch(app, user, discovery, ["--canvas-backend", CANVAS_BACKEND] if CANVAS_BACKEND else None)
    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(
                e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            from mcp import types

            async def roots(_ctx):
                return types.ListRootsResult(roots=[types.Root(uri=work.resolve().as_uri(), name="work")])
            s = await stack.enter_async_context(e2e.ClientSession(streams[0], streams[1], list_roots_callback=roots))
            await s.initialize()
            await e2e.gui_tree(s, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the GUI is up")
            t = (McpTable if mode == "mcp" else Table)(s, run, out, work)
            await build_and_run(t, only, share)
            return t.rows
    finally:
        e2e.stop(proc)


def main() -> int:
    e6.dpi_aware()
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--only", default="")
    ap.add_argument("--share", choices=["all", *FAMILIES, "rest"], default="all",
                    help="M5 ruling E-81, M6 ruling F-8: one CI job's share of the table: the rows whose family is the "
                         "Exposure Sheet's (xsheet), the scene views' (scene), the colour surfaces' (colour, G-4), the "
                         "effects' (effects, G-30), sound's (sound, M8 C8.1b), or every other row (rest); all "
                         "(default) runs the whole table")
    ap.add_argument("--mode", choices=["os", "mcp"], default="os",
                    help="os: real Windows input, the page's IPC observed (workstation); mcp: the attached MCP interface (CI)")
    ap.add_argument("--canvas-backend", choices=["webgl2", "webgpu"], default=None,
                    help="the canvas's back end (the application's own flag); without it the application chooses. Ruling "
                         "G-67 item 2: the rows of the pictures' bound run on both")
    a = ap.parse_args()
    global CANVAS_BACKEND
    CANVAS_BACKEND = a.canvas_backend
    if a.mode == "os" and sys.platform != "win32":
        print("D-39's OS form drives the real window through Windows input; on this platform run --mode mcp.")
        return 0
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    run = e2e.Run(out)
    work = Path(tempfile.mkdtemp(prefix="tt-d39-"))
    started = time.monotonic()
    rows: list = []
    try:
        rows = asyncio.run(session_all(a.app, run, out, work, {x for x in a.only.split(",") if x}, a.mode,
                                       a.share))
    except Exception as ex:  # noqa: BLE001 - reported as a failure with its text
        import traceback
        traceback.print_exception(ex)
        run.check(False, "the table ran", repr(ex))
    finally:
        shutil.rmtree(work, ignore_errors=True)
    manifest = {"kind": "toontown.c43b.d39-bindings", "mode": a.mode, "share": a.share, "seconds": round(time.monotonic() - started, 1), "rows": len(rows),
                "failed": [r.get("name") for r in rows if not r.get("ok")], "failures": run.failures}
    run.save("rows.json", rows)
    run.save("transcript.json", run.transcript)
    run.save("manifest.json", manifest)
    print(json.dumps(manifest, indent=1))
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(main())
