"""M6 C6.3b, ruling F-93 in the window (05 §13.3; design note 12 §5, design note 13 §4): a skin's weights job, its
progress and a person's Cancel, and what the Camera view draws while the weights are pending and after the cancel.

Usage: python scripts/c63b-skin-job-window.py <toontown binary> <out dir> [--line N] [--bones N] [--quality Q] [--probe]

Windows workstation, OS form (real clicks found through the webview's debugging port). Over attached mode it builds a
skin large enough that its weights pass a frame's work (a pencil line of N points on a drawing element in a skeleton of
M freestanding bones with small elliptical zones at the highest vector quality, the C6.3a receipt's shape, larger: 4,800 points and 600 bones
give a job of about 8 s on the workstation), posed at frame 2, the skin exposed from frame 2, all built
at frame 1 (the view asks for no skin while building); then:

1. Frame 2: the Camera view (the central view) asks for the skin (`canvas_skin`): the weights job starts. While it runs, the view's
   notice line reads "Deforming the skin…" and the view draws the skin (its own drawing, rigidly: never blank); a
   capture of the view is kept.
2. The status bar's jobs segment, clicked by a real pointer within a second of the job's appearing (ruling F-132 item
   2: the segment has a stable place, last in the bar). The progress window lists the job with its title, step and
   progress. Its Cancel is then hit-tested at its centre (`elementFromPoint` returns Cancel: F-132 item 1, the window
   is not clipped) and clicked by a real pointer: never focus and a key.
3. The view then reads "Skin deformation cancelled" and still draws the skin rigidly (a capture is kept). The first job
   prepares the skin before its weights (design note 12 §12): the time from Cancel to the cancelled notice is reported.
4. A pose change keeps the payload's key (canvas-format §19.2): the skin stays cancelled.
5. Four more jobs (each a rest change of another bone, `anim.bone.rest.set`: a new key), each opened and cancelled as
   in step 2: five of five.
6. The last step: a rest change whose job runs to its end, with no notice line and the skin drawn.

The checks read the window's own tree (the notice line, the progress window's rows) and the Camera view's canvas
summary (`drawn`). Output: `skin-job-window.json` (kind `toontown.c63b.skin-job-window`) and the captures.
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import contextlib
import importlib.util
import json
import math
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

VIEW = "cameraView"
PENDING = "Deforming the skin…"
CANCELLED = "Skin deformation cancelled"


class Os:
    """Real clicks on the window's controls (the D-39 table's own click)."""

    def __init__(self) -> None:
        self.cdp = d39.Cdp(d39.CDP_PORT)

    def click(self, ident: str) -> str:
        return d39.Table.click(self, ident)

    def press(self, ident: str) -> str:
        """The control focused, then a real Space key (the D-39 table's path for a control it cannot point at)."""
        d39.front()
        self.cdp.js("document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']').focus()" % json.dumps(ident))
        d39.key(0x20)
        return "focus, then a real Space key"

    def rect(self, ident: str):
        return d39.Table.rect(self, ident)

    def dom(self, expr: str):
        return self.cdp.js(expr)

    def pointer_click(self, ident: str) -> dict:
        """A real pointer click at the control's centre after a hit test there returns the control; nothing is sent
        when it does not (F-132 item 1: no focus-and-key fallback)."""
        r = self.cdp.js(
            "(() => { const e = document.querySelector('[data-tt-id=' + JSON.stringify(%s) + ']'); if (!e) return null;"
            " const b = e.getBoundingClientRect(); if (!b.width) return {hidden: true};"
            " const x = b.x + b.width / 2, y = b.y + b.height / 2; const top = document.elementFromPoint(x, y);"
            " return {x, y, dpr: window.devicePixelRatio || 1,"
            " top: top?.closest('[data-tt-id]')?.getAttribute('data-tt-id') ?? top?.tagName ?? null,"
            " reachable: !!top && (top === e || e.contains(top))}; })()" % json.dumps(ident))
        if not r or r.get("hidden"):
            return {"ident": ident, "present": False, "reachable": False, "clicked": False}
        if not r["reachable"]:
            return {"ident": ident, "present": True, "reachable": False, "top": r["top"], "clicked": False}
        h = d39.front()
        origin = d39.wintypes.POINT(0, 0)
        d39.u32.ClientToScreen(h, d39.ctypes.byref(origin))
        # d39.click_screen's steps, with the press's moment kept (F-132 item 2 times the click, not the pauses).
        d39.u32.SetCursorPos(int(origin.x + r["x"] * r["dpr"]), int(origin.y + r["y"] * r["dpr"]))
        time.sleep(0.12)
        pressed = time.monotonic()
        d39.e6._send_button(True)
        time.sleep(0.05)
        d39.e6._send_button(False)
        time.sleep(0.3)
        return {"ident": ident, "present": True, "reachable": True, "top": r["top"], "clicked": True, "at": pressed}

    def capture(self, path: Path) -> dict:
        r = self.cdp.js("(() => { const b = document.querySelector('[data-tt-id=\"%s.canvas\"]').getBoundingClientRect();"
                        " return {x: b.x, y: b.y, width: b.width, height: b.height}; })()" % VIEW)
        raw = self.cdp.call("Page.captureScreenshot", {"format": "png", "clip": {**r, "scale": 1}})["result"]["data"]
        path.write_bytes(base64.b64decode(raw))
        return {"file": path.name, "size": [round(r["width"]), round(r["height"])]}


def jobs_rows(page: Os) -> list:
    """The progress window's rows as the page shows them: title, step, progress value, whether Cancel is shown."""
    return page.dom(
        "(() => [...document.querySelectorAll('[data-tt-id^=\"jobsWindow.job.\"]')].map((r) => {"
        " const id = r.dataset.ttId.slice('jobsWindow.job.'.length);"
        " const q = (k) => document.querySelector('[data-tt-id=' + JSON.stringify('jobsWindow.' + k + '.' + id) + ']');"
        " const p = q('progress');"
        " return {jobId: id, title: q('title')?.textContent ?? null, step: q('step')?.textContent ?? null,"
        " progress: p ? (p.getAttribute('value') ?? p.getAttribute('aria-valuenow') ?? p.textContent) : null,"
        " cancel: !!q('cancel')}; }))()") or []


def drawn_dom(page: Os):
    """The Camera view's canvas summary's `drawn` (its `data-tt-value`)."""
    raw = page.dom("document.querySelector('[data-tt-id=\"%s.canvas\"]')?.getAttribute('data-tt-value') ?? null" % VIEW)
    try:
        return json.loads(raw or "{}").get("drawn")
    except ValueError:
        return None


def notice(page: Os):
    return page.dom("document.querySelector('[data-tt-id=\"%s.skinNotice\"]')?.textContent ?? null" % VIEW)


async def run(app: str, out: Path, line: int, bones_n: int, quality: str, probe: bool = False) -> dict:
    work = Path(tempfile.mkdtemp(prefix="tt-c63b-skinjob-"))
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
    rec: dict = {"line": line, "bones": bones_n, "vectorQuality": quality, "checks": []}

    def check(name, ok, detail=None):
        rec["checks"].append({"name": name, "ok": bool(ok), "detail": detail})
        print(("ok   " if ok else "FAIL ") + name, detail if not ok else "", flush=True)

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
                    raise RuntimeError(f"{n}: {json.dumps(env)[:600]}")
                return env.get("result") if env.get("result") is not None else {}

            async def until(what, test, seconds):
                end = time.monotonic() + seconds
                while time.monotonic() < end:
                    got = await test()
                    if got:
                        return got
                    await asyncio.sleep(0.1)
                raise RuntimeError(f"timed out waiting for {what}")

            await cmd("project.create", {"name": "SkinJob", "onUnsaved": "fail"})
            # Built at frame 1, where the skin is not exposed: the view asks for no skin until frame 2.
            await cmd("app.context.set", {"frame": 1})
            el = (await cmd("element.create", {"type": "drawing", "name": "Skin"}))["elementIds"][0]
            await cmd("element.drawing.create", {"elementId": el, "name": "1", "exposeFrom": 2, "exposeTo": 24})
            pts = [{"x": -300.0 + 600.0 * (i / (line - 1)), "y": 80.0 * math.sin(23.0 * i / (line - 1))}
                   for i in range(line)]
            await cmd("draw.stroke.add", {"elementId": el, "frame": 2, "kind": "pencil", "points": pts, "fit": False,
                                          "thickness": 8,
                                          # Black, the default palette's second swatch: the first (a new project's current colour) is
                                          # transparent, so the line would be drawn unseen.
                                          "colourId": 'palette:"Default"/swatch:"Colour 2"'})
            sk = (await cmd("anim.skeleton.create", {"name": "Body", "skinIds": [el]}))["skeletonId"]
            # The highest vector quality samples the line most finely (05 line 956): more points to weigh.
            await cmd("anim.skeleton.set", {"skeletonId": sk, "vectorQuality": quality})
            bones = []
            for i in range(bones_n):
                x = -3.0 + 6.0 * i / bones_n
                bones.append((await cmd("anim.bone.create", {"skeletonId": sk, "root": {"x": x, "y": 0},
                                                             "tip": {"x": x + max(5.4 / bones_n, 0.05), "y": 0}}))["boneId"])
            # Small elliptical zones: each point is weighed against every bone (the job's work), but keeps a few
            # non-zero weights, so the payload stays small (infinite zones gave every vertex 600 weights).
            for b in bones:
                await cmd("anim.bone.influence.set", {"boneId": b, "type": "elliptical", "lengthRadius": 0.3,
                                                      "widthRadius": 0.6})
            await cmd("anim.bone.pose.set", {"frame": 2, "bones": [
                {"boneId": b, "rotation": round(20.0 * math.sin(0.4 * i), 3)} for i, b in enumerate(bones)]})
            # The bones hidden (600 of them cover the skin in the captures), as the playback receipt does.
            await cmd("anim.skeleton.set", {"skeletonId": sk, "showBones": False, "showRoot": False})
            await cmd("edit.selection.set", {"context": "staging", "ids": []})
            page = Os()

            # 1. Frame 2: the view asks for the skin; the weights job starts. 2. The jobs segment (enabled while a job
            # runs) is clicked at once, then the progress window's Cancel: the job lasts seconds, so the page is read
            # through the debugging port between the real clicks, and the view's own summary (its `drawn`) from the DOM.
            await cmd("view.active.set", {"viewId": VIEW})
            await cmd("app.context.set", {"frame": 2})
            t0 = time.monotonic()

            async def segment_enabled():
                return page.dom("(() => { const b = document.querySelector('[data-tt-id=\"status.jobs\"]');"
                                " return !!b && !b.disabled; })()")

            if probe:
                with contextlib.suppress(RuntimeError):
                    await until("a running job in the status bar", segment_enabled, 30)
                await until("the job's end", lambda: asyncio.sleep(0, not page.dom(
                    "!document.querySelector('[data-tt-id=\"status.jobs\"]')?.disabled")), 300)
                rec["jobSeconds"] = round(time.monotonic() - t0, 2)
                await asyncio.sleep(3.0)
                rec["probeDrawn"] = drawn_dom(page)
                rec["probeCapture"] = page.capture(out / "probe-end.png")
                k = await cmd("render.frame.run", {"frame": 2, "width": 480, "height": 270, "output": "inline"})
                (out / "probe-kernel.json").write_text(json.dumps(k)[:400] + "\n", encoding="utf-8")
                img = k.get("image") or k.get("png") or k.get("data")
                if isinstance(img, dict):
                    img = img.get("data")
                if isinstance(img, str):
                    (out / "probe-kernel.png").write_bytes(base64.b64decode(img))
                return rec
            seen: list = []

            async def window_rows():
                got = jobs_rows(page)
                seen.append([round(time.monotonic() - t0, 2), len(got)])
                return got

            async def usable() -> dict:
                """Ruling F-134 item 2: what still works while the skin's job runs (its preparation, or the wait after a
                Cancel): an agent's read, an edit and its undo, a frame change, playback, the Timeline's rows, the page
                answering; each timed. An edit of the skin's drawing is refused (`anim.busyDeforming`)."""
                got: dict = {}

                async def timed(name, n, p):
                    t = time.monotonic()
                    env = await e2e.run_cmd(s, n, p)
                    got[name] = {"status": env.get("status"), "code": (env.get("error") or {}).get("code"),
                                 "seconds": round(time.monotonic() - t, 3)}

                await timed("agentRead", "element.list", {})
                await timed("edit", "element.create", {"type": "drawing", "name": "Probe"})
                await timed("undo", "edit.undo", {"steps": 1})
                await timed("frameChange", "app.context.set", {"frame": 3})
                await timed("frameBack", "app.context.set", {"frame": 2})
                await timed("playbackStart", "playback.start", {})
                await asyncio.sleep(0.5)
                await timed("playbackStop", "playback.stop", {})
                await timed("timelineRows", "timeline.rows.list", {"from": 1, "to": 4})
                # The skin's content: its drawing (a bone's change is a new key, and a new job, by design: step 5).
                await timed("skinContent", "draw.stroke.add",
                            {"elementId": el, "frame": 2, "kind": "pencil", "fit": False, "thickness": 8,
                             "points": [{"x": 0, "y": 200}, {"x": 40, "y": 220}]})
                t = time.monotonic()
                page.dom("document.querySelectorAll('[data-tt-id]').length")
                got["pageRead"] = {"status": "ok", "seconds": round(time.monotonic() - t, 3)}
                got["ok"] = (all(v["status"] == "ok" and v["seconds"] < 2.0 for k, v in got.items() if k != "skinContent")
                             and got["skinContent"]["code"] == "anim.busyDeforming")
                return got

            async def open_and_cancel(run: int, wait_cancel: float) -> dict:
                """Steps 2-3 for one job: the segment clicked by a real pointer within a second of its appearing, the
                window's row read, Cancel hit-tested and clicked by a real pointer, the cancelled notice awaited."""
                r: dict = {"run": run}
                await until("a running job in the status bar", segment_enabled, 120)
                t_seen = time.monotonic()
                r["jobSeenAfterS"] = round(t_seen - t0, 2)
                r["segment"] = page.pointer_click("status.jobs")
                pressed = r["segment"].pop("at", time.monotonic())
                r["segmentClickAfterS"] = round(pressed - t_seen, 2)
                rows = await until("the progress window's row", window_rows, 10)
                r["windowRowAfterPressS"] = round(time.monotonic() - pressed, 2)
                r["rows"] = rows
                row = rows[0]
                r["pendingNotice"] = notice(page)
                r["pendingDrawn"] = drawn_dom(page)
                if run == 1:
                    rec["pendingCapture"] = page.capture(out / "pending.png")
                    r["usableWhilePreparing"] = await usable()
                    r["stepBeforeCancel"] = (jobs_rows(page) or [{}])[0].get("step")
                r["cancel"] = page.pointer_click(f"jobsWindow.cancel.{row['jobId']}")
                t1 = r["cancel"].pop("at", time.monotonic())
                # F-134 item 1: the click acknowledged at once (the step reads so and Cancel is disabled), read as soon
                # as the click's own pause is over; a job that ended at once has left the window instead.
                ack = page.dom("(() => { const id = %s;"
                               " const s = document.querySelector('[data-tt-id=\"jobsWindow.step.' + id + '\"]');"
                               " const b = document.querySelector('[data-tt-id=\"jobsWindow.cancel.' + id + '\"]');"
                               " return s ? {step: s.textContent, disabled: !!b && b.disabled} : null; })()"
                               % json.dumps(row["jobId"]))
                r["acknowledged"] = {"afterS": round(time.monotonic() - t1, 2), "row": ack}
                if run == 1:
                    r["usableAfterCancel"] = await usable()
                with contextlib.suppress(RuntimeError):
                    await until("the cancelled notice", lambda: asyncio.sleep(0, notice(page) == CANCELLED), wait_cancel)
                r["cancelledAfterS"] = round(time.monotonic() - t1, 2)
                r["cancelledNotice"] = notice(page)
                await asyncio.sleep(1.0)
                r["leftWindow"] = not any(x["jobId"] == row["jobId"] for x in jobs_rows(page))
                r["ok"] = (r["segment"]["clicked"] and r["segmentClickAfterS"] <= 1.0 and bool(row.get("title"))
                           and row.get("progress") is not None and row.get("cancel") and r["cancel"]["clicked"]
                           and r["cancelledNotice"] == CANCELLED and r["leftWindow"])
                print(json.dumps({k: v for k, v in r.items() if k != "rows"}), flush=True)
                return r

            # The first job prepares the skin (its rest tessellation) before its weights: its Cancel may wait for that.
            runs = [await open_and_cancel(1, 300)]
            first = runs[0]
            rec["afterClick"] = seen
            check("the progress window lists the skin's job with its title, step, progress and Cancel",
                  bool(first["rows"]) and first["rows"][0].get("cancel"), first["rows"])
            check("while the weights are pending the view says so and draws the skin (never blank)",
                  first["pendingNotice"] == PENDING and (first["pendingDrawn"] or 0) > 0,
                  {"notice": first["pendingNotice"], "drawn": first["pendingDrawn"]})
            rec["cancelledAfterS"] = first["cancelledAfterS"]
            n_cancel = drawn_dom(page)
            rec["cancelledCapture"] = page.capture(out / "cancelled.png")
            check("after the cancel the view says so and still draws the skin rigidly",
                  notice(page) == CANCELLED and (n_cancel or 0) > 0, {"notice": notice(page), "drawn": n_cancel})
            check("the cancelled job leaves the progress window", first["leftWindow"], jobs_rows(page))
            ack = first["acknowledged"]
            check("F-134 item 1: within half a second of the press the step reads 'Cancelling…' and Cancel is disabled",
                  ack["afterS"] <= 0.5 and ack["row"] == {"step": "Cancelling…", "disabled": True}, ack)
            check("F-134 item 2: during the preparation and after the Cancel the application answers (each under 2 s); "
                  "only an edit of the skin's drawing is refused (anim.busyDeforming)",
                  first["usableWhilePreparing"]["ok"] and first["usableAfterCancel"]["ok"],
                  {"preparing": first["usableWhilePreparing"], "afterCancel": first["usableAfterCancel"]})

            # 4. A pose change keeps the payload's key (canvas-format §19.2), so the skin stays cancelled; a rest change
            # is a new key: its job starts and ends with the skin deformed.
            await cmd("anim.bone.pose.set", {"frame": 2, "bones": [{"boneId": bones[0], "rotation": 35.0}]})
            await asyncio.sleep(2.0)
            check("a pose change keeps the cancelled key: the view still says the deformation was cancelled",
                  notice(page) == CANCELLED, {"notice": notice(page)})

            # 5. Four more jobs, each a new key (a rest change of another bone), opened and cancelled by real pointer
            # clicks: five of five (F-132 items 1 and 2).
            for run in range(2, 6):
                t0 = time.monotonic()
                await cmd("anim.bone.rest.set", {"boneId": bones[run], "length": 0.2})
                runs.append(await open_and_cancel(run, 30))
            rec["runs"] = [{k: v for k, v in r.items() if k != "rows"} for r in runs]
            check("five of five: a real click on the jobs segment within a second of the job's start opens the window",
                  all(r["segment"]["clicked"] and r["segmentClickAfterS"] <= 1.0 and r["rows"] for r in runs),
                  rec["runs"])
            check("five of five: Cancel's centre hit-tests to Cancel and a real pointer click cancels the job",
                  all(r["cancel"]["clicked"] and r["cancelledNotice"] == CANCELLED for r in runs), rec["runs"])

            # 6. The last step: a rest change whose job runs to its end.
            await cmd("anim.bone.rest.set", {"boneId": bones[0], "length": 0.2})
            await until("the pending notice again", lambda: asyncio.sleep(0, notice(page) == PENDING), 120)
            t2 = time.monotonic()
            await until("the job's end", lambda: asyncio.sleep(0, notice(page) is None), 300)
            rec["readyAfterS"] = round(time.monotonic() - t2, 2)
            # The payload loaded and deformed by the window: the view's summary draws it (a wait for the state).
            t3 = time.monotonic()
            with contextlib.suppress(RuntimeError):
                await until("the deformed skin drawn", lambda: asyncio.sleep(0, (drawn_dom(page) or 0) > 0), 120)
            rec["drawnAfterReadyS"] = round(time.monotonic() - t3, 2)
            n_ready = drawn_dom(page)
            rec["readyCapture"] = page.capture(out / "ready.png")
            check("a rest change starts the job again and it ends with no notice and the skin drawn",
                  notice(page) is None and (n_ready or 0) > 0, {"drawn": n_ready})
    except Exception as ex:  # noqa: BLE001 - reported as a failure with its text
        check("the run completed", False, repr(ex))
    finally:
        e2e.stop(proc)
    rec["pass"] = all(c["ok"] for c in rec["checks"]) and len(rec["checks"]) >= 8
    return rec


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("out")
    ap.add_argument("--line", type=int, default=4800)
    ap.add_argument("--bones", type=int, default=600)
    ap.add_argument("--quality", default="highest", help="the skeleton's vector quality")
    ap.add_argument("--probe", action="store_true", help="only time the job (no clicks): sizes a skin whose job lasts")
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    rec = asyncio.run(run(a.app, out, a.line, a.bones, a.quality, a.probe))
    (out / "skin-job-window.json").write_text(json.dumps({"kind": "toontown.c63b.skin-job-window", **rec}, indent=1),
                                              encoding="utf-8")
    print(json.dumps({"pass": rec.get("pass"), "jobSeconds": rec.get("jobSeconds")}))
    return 0 if rec.get("pass") else 1


if __name__ == "__main__":
    sys.exit(main())
