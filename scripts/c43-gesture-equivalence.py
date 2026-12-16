"""M4 C4.3b: gesture equivalence three ways in the Camera view, through the real window (plan §3.4, §5; rulings D-4,
D-22, D-23).

Usage: python scripts/c43-gesture-equivalence.py <toontown binary> <toontown-headless binary> <out dir>

The Camera view's counterpart of scripts/c42-gesture-equivalence.py, whose engines and helpers it reuses. For each row
(the scene tools' click, moves, corner scale, skew and pivot; a Drop Shadow's handles, M7 C7.2b; drawing tools used in
the Camera view), one gesture is
made in the running application's Camera view: on Windows through the operating system's real pointer, on macOS as an
agent's `pointer` call the window plays. The window's record of what it committed (the canvas's `lastGesture`) gives
the samples and the commands they produced. Then, on two further engines, each the headless binary opened on its own
copy of the same saved project, with the Camera view active:

- engine 2 replays the recorded samples through `pointer`. Ruling D-32: the headless engines start with the window's
  Camera view size (`--view-size cameraView=WxH`, the size the window reported) and every row resets the view's
  transform on all three engines, so engine 2's view has the window's geometry and replays the window's view pixels as
  they were collected, compared exactly. Only if the size cannot be matched does engine 2 replay in a size-independent
  space (a scene tool's samples in camera units, a drawing tool's in drawing units), compared within 1e-9 relative
  (SI-158), each row recording its difference;
- engine 3 receives the window's produced commands directly (`run_command`).

Each row must give, on all three engines, exactly (ruling D-4): the same commands with the same parameters, the same
content (Bob's element for a scene tool, the current drawing for a drawing tool), and at most one undo step with the
same label. C43B-R1S-07 (ruling D-23): each row also states what the spec expects, with its lines, before anything
runs (`EXPECTED`: the command, its target and parameters, the keyed channels or a static edit, the undo label, or no
undo step at all), and each of the three paths is compared with that statement, not only with the others. Every row is undone on all three engines before the next. Receipts: `rows.json`, `transcript.json`,
`manifest.json` (kind `toontown.c43.gesture-equivalence`). Exit 0 when every row holds.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import json
import os
import shutil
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


eq = _load("c42equiv", "c42-gesture-equivalence.py")
e6 = _load("c43e6", "c43-e6-coexistence.py")
c42, e2e = eq.c42, eq.e2e
Engine = eq.Engine

from mcp import ClientSession, StdioServerParameters, types  # noqa: E402
from mcp.client.stdio import stdio_client  # noqa: E402

RECORD_BOUND_S = 30.0
#: The commands that choose a tool: not the gesture's command (an agent's `pointer` carries them, the user chose the
#: tool beforehand).
TOOL_CHOICE = {"tool.active.set", "anim.tool.set"}


#: Engine 2 replays through the headless Camera view, whose size differs from the window's: a quantity computed through
#: the view's geometry (a scene move's parent-space delta) can differ in its last bits (SI-158). Engine 2 is compared
#: exactly, else within this relative tolerance, and each row says which; the window and engine 3 are compared exactly.
REPLAY_TOLERANCE = 1e-9


def largest_difference(a, b) -> float | None:
    """The largest relative difference between two values equal in shape, or None when they differ otherwise."""
    if isinstance(a, bool) or isinstance(b, bool):
        return 0.0 if a == b else None
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) / max(1.0, abs(a), abs(b))
    if isinstance(a, dict) and isinstance(b, dict):
        if a.keys() != b.keys():
            return None
        ds = [largest_difference(a[k], b[k]) for k in a]
        return None if any(d is None for d in ds) else max(ds, default=0.0)
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return None
        ds = [largest_difference(x, y) for x, y in zip(a, b)]
        return None if any(d is None for d in ds) else max(ds, default=0.0)
    return 0.0 if a == b else None


def replay_agrees(window, replay) -> tuple:
    """(agrees, exact, largest difference) of engine 2's value against the window's."""
    if window == replay:
        return True, True, 0.0
    d = largest_difference(window, replay)
    return d is not None and d <= REPLAY_TOLERANCE, False, d


def same_mapping(a, b) -> bool:
    """Two view mappings (`drawingToView`, six numbers) are the same."""
    if not isinstance(a, list) or not isinstance(b, list) or len(a) != len(b):
        return False
    return all(abs(float(x) - float(y)) <= 1e-9 for x, y in zip(a, b))


def geometry_at_gesture(same_size: bool, rec: dict, engine2_mapping) -> bool:
    """D-32 per gesture: engine 2 replays the window's samples in view space, compared exactly, only when its view maps as
    the window's view did at this gesture (the mapping the window recorded with it). Reading the window's size once
    before the rows is not enough: the window's layout can change afterwards (run 45174410122 on macOS: the Camera view
    read 920 px wide, stable over two reads 0.5 s apart, then narrowed to 861 px before the first gesture, so every
    replay mapped 29.5 px off). Engine 2's size cannot follow it without breaking the rows' lockstep (a restarted engine
    has another revision and id stream), so a row whose mapping differs replays through the recorded mapping, compared
    within the stated tolerance, and the receipt names it (`geometryChanged`)."""
    return same_size and same_mapping(rec.get("drawingToView"), engine2_mapping)


def normalised(cmds: list) -> list:
    return [{"commandId": c.get("commandId"), "params": c.get("params")} for c in cmds if c.get("commandId") not in TOOL_CHOICE]


#: C43B-R1S-07: what the spec expects of each row, derived from the spec before the run (ruling D-23). `command`: the
#: one document command the gesture sends (a ui command for a no-step row); `sequence`: when the gesture sends several,
#: their ids in order, `command` among them (its parameters are the ones checked); `params`: values the parameters must have
#: (`BOB` stands for Bob's node id); `defaults`: values a parameter may also omit (the spec's default); `keys`: parameters
#: that must be present; `keyed`: the result's `keyedChannels` ([] = a static edit, None = not a scene key); `label`: the
#: one undo step's label, or None for a row that makes no undo step.
SCENE_LABELS = "reviews/M4-design-gestures.md lines 113-118 (SI-144: 05 §17 line 1135)"
EXPECTED = {
    "scene select: click": {
        "spec": "05 §5.0 line 396 (selection sync: the Timeline's rows and the current node, F-138 item 2, design note 2 "
                "§6); M4-design-gestures.md line 101: a click sends `edit.selection.set`; selection is UI state, no undo "
                "step (05 §17)",
        "command": "edit.selection.set", "sequence": ["element.select", "element.current.set", "edit.selection.set"],
        "params": {"ids": ["BOB"]}, "keys": [], "keyed": None, "label": None},
    "scene select: move": {
        "spec": "05 §5.1 lines 405-406 (static values, drag inside moves, no keys; 05 line 397: Select never keys); "
                "M4-design-gestures.md line 103; " + SCENE_LABELS,
        "command": "anim.transform.set", "params": {"target": "static", "nodeIds": ["BOB"]}, "keys": ["position"],
        "keyed": [], "label": "Move Element"},
    "scene transform: move": {
        "spec": "05 §5.2 line 416 (drag inside translates, keys `position`), line 399 (keyed channels: only `position`); "
                "M4-design-gestures.md line 103; " + SCENE_LABELS,
        "command": "anim.transform.set", "params": {"target": "key", "nodeIds": ["BOB"], "frame": 1}, "keys": ["position"],
        "keyed": ["position"], "label": "Move Element"},
    "scene transform: corner scale": {
        "spec": "05 §5.2 line 416 (drag a scale handle scales), line 399 (keys `scale.x`/`scale.y`); "
                "M4-design-gestures.md line 104; " + SCENE_LABELS,
        "command": "anim.transform.set", "params": {"target": "key", "nodeIds": ["BOB"], "frame": 1}, "keys": ["scale"],
        "keyed": ["scale.x", "scale.y"], "label": "Scale Element"},
    "scene transform: skew": {
        "spec": "05 §5.2 line 418 (drag a skew handle skews), line 399 (keys `skew`); M4-design-gestures.md line 106; "
                + SCENE_LABELS,
        "command": "anim.transform.set", "params": {"target": "key", "nodeIds": ["BOB"], "frame": 1}, "keys": ["skew"],
        "keyed": ["skew"], "label": "Skew Element"},
    "scene transform: pivot": {
        "spec": "05 §5.2 line 418 (drag the pivot moves the static pivot, no key); M4-design-gestures.md line 107; "
                + SCENE_LABELS,
        "command": "anim.transform.set", "params": {"target": "static", "nodeIds": ["BOB"]}, "keys": ["rotationPivot"],
        "keyed": [], "label": "Move Pivot Element"},
    **{f"shadow: {part}": {
        "spec": f"06 §3.4 line 348 ({what}), line 972 and line 1023 (`fx.dropShadow.transform.set`, label "
                "\"Change Drop Shadow\"); which handle does which is SI-267's interim (M7-design-effects-window.md §6)",
        "command": "fx.dropShadow.transform.set", "params": {}, "keys": ["effectId", "matrix"], "keyed": None,
        "label": "Change Drop Shadow"}
       for part, what in (("move", "drag inside to move"), ("corner scale", "drag handles to scale"),
                          ("side scale", "drag handles to scale"), ("skew", "or skew it"))},
    "brush": {
        "spec": "02 §13.3 line 1207 (`draw.stroke.add`, kind brush by default, 02 line 1318); 02 §7.2 line 495 (label)",
        "command": "draw.stroke.add", "params": {}, "defaults": {"kind": "brush"}, "keys": ["points"], "keyed": None,
        "label": "Brush Tool"},
    "rectangle": {
        "spec": "02 §13.3 line 1210 (`draw.rectangle.add {from, to}`); 02 line 513 (label)",
        "command": "draw.rectangle.add", "params": {}, "keys": ["from", "to"], "keyed": None, "label": "Rectangle Tool"},
    "ellipse": {
        "spec": "02 §13.3 line 1211 (`draw.ellipse.add {from, to}`); 02 line 520 (label)",
        "command": "draw.ellipse.add", "params": {}, "keys": ["from", "to"], "keyed": None, "label": "Ellipse Tool"},
    "line": {
        "spec": "02 §13.3 line 1212 (`draw.line.add {from, to}`); 02 line 543 (label)",
        "command": "draw.line.add", "params": {}, "keys": ["from", "to"], "keyed": None, "label": "Line Tool"},
    "eraser": {
        "spec": "02 §13.3 line 1220 (`draw.erase.apply {path}`); 02 line 639 (label)",
        "command": "draw.erase.apply", "params": {}, "keys": ["path"], "keyed": None, "label": "Eraser Tool"},
    "cutter": {
        "spec": "02 §13.3 line 1221 (`draw.cut.apply {polygon}`); 02 line 647 (label)",
        "command": "draw.cut.apply", "params": {}, "keys": ["polygon"], "keyed": None, "label": "Cutter Tool"},
    "paint": {
        "spec": "02 §13.3 line 1214 (a click: `colour.paint.apply {points}`); 03 §8.1 line 589 (label \"Paint\")",
        "command": "colour.paint.apply", "params": {}, "keys": ["points"], "keyed": None, "label": "Paint"},
    "select (drawing)": {
        "spec": "02 §7.1 line 427 (a drag on empty space is a marquee selection); 02 §13.3 line 1223 "
                "(`draw.selection.set {by: rect}`); a ui command, no undo step (02 line 1329)",
        "command": "draw.selection.set", "params": {"by": "rect"}, "keys": ["rect"], "keyed": None, "label": None},
}


def spec_problems(expect: dict, path: str, cmds: list, keyed, labels: list, bob: str) -> list:
    """What one path did against the spec's statement for its row: an empty list when it agrees."""
    out = []
    sub = lambda v: [bob if x == "BOB" else x for x in v] if isinstance(v, list) else v  # noqa: E731
    sequence = expect.get("sequence")
    if sequence is not None:
        ids = [c.get("commandId") for c in cmds]
        if ids != sequence:
            out.append(f"{path}: commands {ids}, the spec states {sequence}")
    elif len(cmds) != 1:
        out.append(f"{path}: {len(cmds)} commands, the spec states one ({expect['command']})")
    if cmds:
        c = next((c for c in cmds if c.get("commandId") == expect["command"]), cmds[0]) if sequence else cmds[0]
        params = c.get("params") or {}
        if c.get("commandId") != expect["command"]:
            out.append(f"{path}: command {c.get('commandId')}, the spec states {expect['command']}")
        for k, v in expect.get("params", {}).items():
            if params.get(k) != sub(v):
                out.append(f"{path}: parameter {k} = {params.get(k)!r}, the spec states {sub(v)!r}")
        for k, v in expect.get("defaults", {}).items():
            if k in params and params[k] != v:
                out.append(f"{path}: parameter {k} = {params[k]!r}, the spec states {v!r} (its default)")
        for k in expect.get("keys", []):
            if k not in params:
                out.append(f"{path}: parameter {k} missing")
        if expect["command"] == "anim.transform.set" and expect["keys"] == ["scale"]:
            if set((params.get("scale") or {}).keys()) != {"x", "y"}:
                out.append(f"{path}: a corner scale sets x and y, got {params.get('scale')!r}")
    if expect["keyed"] is not None:
        if keyed is None:
            out.append(f"{path}: no keyedChannels reported")
        elif sorted(keyed) != sorted(expect["keyed"]):
            out.append(f"{path}: keyed {sorted(keyed)}, the spec states {sorted(expect['keyed'])}")
    want = [] if expect["label"] is None else [expect["label"]]
    if labels != want:
        out.append(f"{path}: undo steps {labels}, the spec states {want}")
    return out


def spec_verdict(run, row: dict, what: str, expect: dict, cmds: tuple, keyed: list, labels: list, bob: str) -> list:
    """C43B-R1S-07: each path (the window, engine 2's replay, engine 3's direct commands) against `expect`, the spec's
    statement for the row, given by the caller (this script's `EXPECTED`, or a caller's own); records the verdict."""
    spec_bad: list = []
    for path, c, k, lab in zip(("window", "engine2", "engine3"), cmds, keyed, labels):
        spec_bad += spec_problems(expect, path, c, k, lab, bob)
    row.update({"expected": expect, "keyedChannels": keyed, "specProblems": spec_bad, "specVerdict": "PASS" if not spec_bad else "FAIL"})
    run.check(not spec_bad, f"three-way {what}: each path does what the spec states ({expect.get('spec')})",
              {"expected": expect, "problems": spec_bad, "labels": labels, "keyedChannels": keyed})
    return spec_bad


def keyed_of(entry) -> list | None:
    """The `keyedChannels` of a command's answer (an envelope, or a command record carrying one), when reported."""
    if not isinstance(entry, dict):
        return None
    for res in (entry.get("result"), (entry.get("envelope") or {}).get("result")):
        if isinstance(res, dict) and isinstance(res.get("keyedChannels"), list):
            return res["keyedChannels"]
    return None


async def camera_state(engine: Engine) -> dict:
    res = (await engine.tool("inspect_ui", {"target": "window"})).get("result") or {}
    node = c42.find(res.get("root") or {}, lambda n: n.get("id") == "cameraView.canvas") or {}
    try:
        return json.loads(node.get("value") or "{}")
    except json.JSONDecodeError:
        return {}


async def main(app: Engine, start_heads, run, out: Path, work: Path, os_input: bool) -> list:
    rc = app.run
    await rc("project.create", {"name": "CameraEquivalence", "onUnsaved": "fail"})
    found = await app.result("doc.object.find", {"type": "swatch", "name": "Colour 2"})
    items = found.get("items") or found.get("matches") or []
    black = next((it.get("id") or it.get("key") or it.get("colourId") for it in items if isinstance(it, dict)), None)
    found = await app.result("doc.object.find", {"type": "swatch", "name": "Colour 3"})
    items = found.get("items") or found.get("matches") or []
    other = next((it.get("id") or it.get("key") or it.get("colourId") for it in items if isinstance(it, dict)), None)
    run.check(black is not None and other is not None, "the default palette's Colour 2 and Colour 3 are found", [black, other])
    ids = {}
    for name, shape in (("Bob", ("draw.rectangle.add", {"from": {"x": -120, "y": -90}, "to": {"x": 120, "y": 90}})),
                        ("Ann", ("draw.ellipse.add", {"from": {"x": -80, "y": -80}, "to": {"x": 80, "y": 80}}))):
        ids[name] = ((await app.result("element.create", {"type": "drawing", "name": name})).get("elementIds") or [None])[0]
        await rc("element.drawing.create", {"elementId": ids[name], "name": "1", "exposeFrom": 1, "exposeTo": 24})
        await rc("app.context.set", {"elementId": ids[name], "frame": 1})
        await rc("colour.current.set", {"colourId": black})
        await rc(shape[0], shape[1])
        await rc("colour.paint.apply", {"points": [{"x": 0, "y": 0}]})
    await rc("anim.transform.set", {"nodeIds": [ids["Ann"]], "target": "static", "position": {"x": -1.5, "y": 0.5, "z": -1}})
    # M7 C7.2b (06 §3.4): a Drop Shadow over Ann, current in its own rows alone.
    made = await app.result("fx.create", {"type": "dropShadow", "childIds": [ids["Ann"]], "startFrame": 1, "duration": 24})
    ids["Shadow"] = (made.get("effectIds") or [None])[0]
    run.check(ids["Shadow"] is not None, "the fixture has a Drop Shadow", made)
    saved = work / "camera-equivalence.animpkg"
    env = await eq.job(app, await rc("project.saveAs", {"path": str(saved), "onExists": "overwrite"}))
    run.check(env.get("status") == "ok", "the application saves the fixture project", env.get("error"))
    # D-32: the headless engines take the window's Camera view size (read once the window shows the project).
    await rc("view.active.set", {"viewId": "cameraView"})

    async def camera_size() -> dict:
        listed = await app.result("view.list", {})
        views = listed.get("views") or [] if isinstance(listed, dict) else listed
        return next((v.get("size") for v in views if v.get("viewId") == "cameraView"), None) or {}

    # The canvas reports its size after it mounts, asynchronously: wait (bounded) for a reported size, not the headless
    # virtual default, that two reads 0.5 s apart agree on (a fixed 1 s sleep raced on macOS in the C4.4b script, run
    # 45114345189).
    virtual = {"width": 1920.0, "height": 1080.0}
    t0, prev, window_size = time.monotonic(), None, {}
    while True:
        window_size = await camera_size()
        ready = bool(window_size.get("width")) and window_size != virtual
        if (ready and window_size == prev) or time.monotonic() - t0 > 30.0:
            break
        prev = window_size
        await asyncio.sleep(0.5)
    run.check(ready and window_size == prev, "the window reports its Camera view's size", window_size)
    h2, h3 = await start_heads(window_size)
    for engine, copy in ((h2, work / "engine2.animpkg"), (h3, work / "engine3.animpkg")):
        shutil.copyfile(saved, copy)
        await eq.open_project(engine, copy)
    listed = await h2.result("view.list", {})
    views = listed.get("views") or [] if isinstance(listed, dict) else listed
    head_size = next((v.get("size") for v in views if v.get("viewId") == "cameraView"), None) or {}
    same_geometry = bool(window_size) and head_size == window_size
    run.check(same_geometry, "D-32: engine 2's Camera view has the window's size", {"window": window_size, "engine2": head_size})
    engines = (app, h2, h3)
    for engine in engines:
        await engine.run("app.context.set", {"elementId": ids["Bob"], "frame": 1})
        await engine.run("colour.current.set", {"colourId": black})
        await engine.run("view.active.set", {"viewId": "cameraView"})

    # The canvas's place in the window (OS input) and its device-pixel ratio.
    start = time.monotonic()
    while time.monotonic() - start < c42.CANVAS_BOUND_S and len((await camera_state(app)).get("drawings") or []) < 2:
        await asyncio.sleep(0.25)
    place, ratio = None, 1.0
    if os_input:
        place = await e6.locate_view(app.s, e2e.run_cmd, "cameraView")
        listed = await app.result("view.list", {})
        views = listed.get("views") or [] if isinstance(listed, dict) else listed
        logical = next((v.get("size") for v in views if v.get("viewId") == "cameraView"), None) or {}
        if place and logical.get("width"):
            ratio = place[2] / logical["width"]
        run.check(place is not None, "the Camera view's canvas is located in the window (OS input)", place)

    async def mapping() -> list:
        return (await app.result("draw.viewMapping.get", {"view": "cameraView"})).get("drawingToView") or [1, 0, 0, 1, 0, 0]

    # Bob's box in view pixels (the union of his drawing's bounds through the mapping: the scene tools' furniture).
    async def furniture() -> tuple:
        m = await mapping()
        b = (await app.result("draw.bounds.get", {})).get("bounds") or {}
        xs, ys = [b["x"], b["x"] + b["width"]], [b["y"], b["y"] + b["height"]]
        corners = [c42.apply(m, x, y) for x in xs for y in ys]
        u = [min(p[0] for p in corners), min(p[1] for p in corners), max(p[0] for p in corners), max(p[1] for p in corners)]
        return u, c42.apply(m, 0, 0), m

    # name, family, tool, the view points (a function of Bob's box, his origin and the mapping), Bob selected before.
    def du(*pts):
        return lambda _u, _o, m: [c42.apply(m, x, y) for x, y in pts]

    def handle(kind, index, dx, dy):
        """From a handle of the shadow as the window draws it (the middle of its corners for `inside`)."""
        def at(_u, _o, _m):
            hs = drawn["handles"]
            found = [h["at"] for h in hs if h["kind"] == ("corner" if kind == "inside" else kind) and index in (None, h["index"])]
            p = [sum(q[k] for q in found) / len(found) for k in (0, 1)]
            return [(p[0] + dx * k / 2, p[1] + dy * k / 2) for k in range(3)]
        return at

    rows = [
        ("scene select: click", "scene", "select", du((60, 40), (60, 40)), False),
        ("scene select: move", "scene", "select", du((60, 40), (80, 50), (100, 60)), True),
        ("scene transform: move", "scene", "transform", du((60, 40), (80, 50), (100, 60)), True),
        ("scene transform: corner scale", "scene", "transform", lambda u, _o, _m: [(u[2], u[1]), (u[2] + 10, u[1] - 6), (u[2] + 20, u[1] - 12)], True),
        ("scene transform: skew", "scene", "transform", lambda u, _o, _m: [((u[0] + u[2]) / 2, u[1] - 12), ((u[0] + u[2]) / 2 + 10, u[1] - 12), ((u[0] + u[2]) / 2 + 20, u[1] - 12)], True),
        ("scene transform: pivot", "scene", "transform", lambda _u, o, _m: [o, (o[0] + 8, o[1] - 3), (o[0] + 15, o[1] - 5)], True),
        ("shadow: move", "shadow", "transform", handle("inside", None, 18, 11), False),
        ("shadow: corner scale", "shadow", "transform", handle("corner", 1, 16, -9), False),
        ("shadow: side scale", "shadow", "transform", handle("side", 1, 21, 4), False),
        ("shadow: skew", "shadow", "transform", handle("skew", 0, 17, 2), False),
        ("brush", "drawing", "brush", du((-60, 20), (-40, 35), (-20, 45), (5, 30), (30, 10)), False),
        ("rectangle", "drawing", "rectangle", du((-60, -40), (-10, -25), (40, -10)), False),
        ("ellipse", "drawing", "ellipse", du((-40, -60), (0, -40), (40, -20)), False),
        ("line", "drawing", "line", du((-100, 60), (0, 65), (100, 70)), False),
        ("eraser", "drawing", "eraser", du((-100, 0), (-80, 5), (-60, 10), (-40, 5), (-20, 0)), False),
        ("cutter", "drawing", "cutter", du((50, 100), (140, 100), (140, -100), (50, -100), (50, 100)), False),
        ("paint", "drawing", "paint", du((0, 0), (0, 0)), False),
        ("select (drawing)", "drawing", "select", du((-130, 100), (0, 0), (130, -100)), False),
    ]
    missing = [name for name, *_ in rows if name not in EXPECTED]
    run.check(not missing, "C43B-R1S-07: every row states the spec's expectation before it runs", missing)
    if missing:
        return []  # this script's own table is incomplete: no row runs without the spec's statement
    results = []
    drawn: dict = {"handles": []}
    only = {x for x in os.environ.get("C43_EQUIV_ROWS", "").split(",") if x}
    for name, family, tool, points, selected in rows:
        if only and name not in only:
            continue
        for engine in engines:
            await engine.run("edit.selection.set", {"context": "staging", "ids": [ids["Bob"]] if selected else []})
            await engine.run("draw.selection.set", {"by": "none"})
            # A shadow shows its handles while it is the current element.
            await engine.run("app.context.set", {"elementId": ids["Shadow" if family == "shadow" else "Bob"], "frame": 1})
            await engine.run("view.transform.reset", {"viewId": "cameraView"})
            # The Paint row paints Bob's black rectangle in another colour (a change, so an undo step).
            await engine.run("colour.current.set", {"colourId": other if tool == "paint" else black})
        # The user's choice of tool, before the gesture: the scene tool, or the drawing tool (which makes the Camera
        # view run the drawing family, 05 lines 29-31).
        if family in ("scene", "shadow"):
            await rc("anim.tool.set", {"tool": tool})
        else:
            await rc("tool.active.set", {"toolId": tool})
        await asyncio.sleep(0.3)
        before = json.dumps((await camera_state(app)).get("lastGesture"))
        pos = [await engine.position() for engine in engines]
        if family == "shadow":
            t0 = time.monotonic()
            while time.monotonic() - t0 < RECORD_BOUND_S:
                drawn["handles"] = ((await camera_state(app)).get("shadow") or {}).get("handles") or []
                if len(drawn["handles"]) == 10:
                    break
                await asyncio.sleep(0.25)
            if len(drawn["handles"]) != 10:
                run.check(False, f"three-way {name}: the window shows the shadow's ten handles", drawn["handles"])
                continue
            u, o, m = None, None, None
        else:
            u, o, m = await furniture()
        vpts = points(u, o, m)
        listed = await app.result("view.list", {})
        views = listed.get("views") or [] if isinstance(listed, dict) else listed
        size = next((v.get("size") for v in views if v.get("viewId") == "cameraView"), None) or {}
        on_canvas = all(4 <= q[0] <= size.get("width", 0) - 4 and 4 <= q[1] <= size.get("height", 0) - 4 for q in vpts)
        client = lambda q: (place[0] + q[0] * ratio, place[1] + q[1] * ratio) if place else q  # noqa: E731
        if os_input and place is not None and on_canvas and eq.on_screen(e2e.APP_PID["pid"], [client(q) for q in vpts]):
            times: dict = {}
            e6.os_drag(e2e.APP_PID["pid"], [client(q) for q in vpts], 0.03 * (len(vpts) - 1), 0.05, times)
            how = "os" if "error" not in times else f"os refused: {times['error']}"
        else:
            req = {"view": "cameraView", "events": c42.drag(vpts)}
            if not (family == "drawing" and tool == "select"):
                req["tool"] = tool
            played = await app.tool("pointer", req)
            how = "agent"
        start = time.monotonic()
        rec = None
        while time.monotonic() - start < RECORD_BOUND_S:
            st = await camera_state(app)
            if st.get("lastGesture") is not None and json.dumps(st.get("lastGesture")) != before:
                rec = st["lastGesture"]
                break
            await asyncio.sleep(0.25)
        row = {"name": name, "family": family, "tool": tool, "input": how, "record": rec}
        if how == "agent":
            row["played"] = {"status": played.get("status"), "error": played.get("error")}
        if rec is None or not rec.get("events"):
            run.check(False, f"three-way {name}: the window committed and recorded the gesture", row)
            results.append(row)
            run.save("rows.json", results)
            continue
        # 2. Engine 2: the recorded samples, as collected when its view maps as the window's did at this gesture (D-32,
        # checked per gesture), else in a size-independent space through the recorded mapping.
        m2 = (await h2.result("draw.viewMapping.get", {"view": "cameraView"})).get("drawingToView")
        geometry = geometry_at_gesture(same_geometry, rec, m2)
        if same_geometry and not geometry:
            row["geometryChanged"] = {"recorded": rec.get("drawingToView"), "engine2": m2,
                                      "windowSize": await camera_size(), "engine2Size": head_size}
        events = [dict(ev) for ev in rec["events"]]
        if geometry:
            req2 = {"view": "cameraView", "space": "view", "pointerType": rec.get("pointerType", "mouse"), "events": events}
            if family == "drawing" and tool == "select":
                await h2.run("tool.active.set", {"toolId": "select"})
            else:
                req2["tool"] = rec.get("tool") or tool
        elif family in ("scene", "shadow"):
            conv = await app.result("inspect.coordinates.convert", {"from": "view", "to": "camera", "view": "cameraView",
                                                                   "points": [{"x": ev["x"], "y": ev["y"]} for ev in events]})
            for ev, p in zip(events, conv.get("points") or []):
                ev["x"], ev["y"] = p["x"], p["y"]
            req2 = {"view": "cameraView", "tool": rec.get("tool") or tool, "space": "camera", "events": events}
        else:
            to_d = eq.inverse(rec["drawingToView"])
            for ev in events:
                ev["x"], ev["y"] = c42.apply(to_d, ev["x"], ev["y"])
            req2 = {"view": "cameraView", "space": "drawing", "pointerType": rec.get("pointerType", "mouse"), "events": events}
            if tool == "select":
                await h2.run("tool.active.set", {"toolId": "select"})
            else:
                req2["tool"] = rec.get("tool") or tool
        env2 = await h2.tool("pointer", req2)
        cmds2 = (env2.get("result") or {}).get("commands") or []
        # 3. Engine 3: the window's commands, sent directly.
        direct = [await h3.run(c["commandId"], c.get("params") or {}) for c in rec.get("commands") or []]
        if family == "scene":
            contents = [(await e.result("doc.object.get", {"ref": ids["Bob"]})).get("object") for e in engines]
        elif family == "shadow":
            contents = [await e.result("fx.get", {"effectId": ids["Shadow"]}) for e in engines]
        else:
            contents = [await e.result("draw.drawing.get", {}) for e in engines]
        labels = [await e.labels_since(p) for e, p in zip(engines, pos)]
        win_cmds, h2_cmds = normalised(rec.get("commands") or []), normalised(cmds2)
        statuses = [rec.get("status"), env2.get("status"), "ok" if all(d.get("status") == "ok" for d in direct) else "error"]
        cmds_ok, cmds_exact, cmds_diff = replay_agrees(win_cmds, h2_cmds)
        content_ok, content_exact, content_diff = replay_agrees(contents[0], contents[1])
        # D-32: with the window's geometry the replay is exact, no tolerance.
        if geometry:
            cmds_ok, content_ok = cmds_exact, content_exact
        # The window and the commands sent directly: exactly.
        same_cmds = cmds_ok
        same_content = content_ok and contents[0] == contents[2]
        same_labels = labels[0] == labels[1] == labels[2] and len(labels[0]) <= 1
        row.update({"commands": {"window": win_cmds, "engine2": h2_cmds}, "labels": labels, "statuses": statuses,
                    "sameCommands": same_cmds, "sameContent": same_content, "sameLabels": same_labels,
                    "replayExact": cmds_exact and content_exact, "replayLargestDifference": max(cmds_diff or 0.0, content_diff or 0.0)})
        if not same_content:
            row["contents"] = contents
        # C43B-R1S-07: each path against the spec's statement for the row (the window's commands and answers, engine 2's
        # replay, engine 3's direct commands), not only against each other.
        # The expectation of this row: this script's own rows each have one (checked before any row runs); a caller
        # that brings its own rows (a reviewer's probe reusing this function) checks them with its own expectations.
        expect = EXPECTED.get(name)
        raw_window = [c for c in rec.get("commands") or [] if c.get("commandId") not in TOOL_CHOICE]
        raw_h2 = [c for c in cmds2 if c.get("commandId") not in TOOL_CHOICE]
        direct_kept = [d for c, d in zip(rec.get("commands") or [], direct) if c.get("commandId") not in TOOL_CHOICE]
        keyed = [keyed_of(raw_window[0]) if raw_window else None, keyed_of(raw_h2[0]) if raw_h2 else None,
                 keyed_of(direct_kept[0]) if direct_kept else None]
        if (expect or {}).get("keyed") is not None and keyed[0] is None:
            # The window's record may carry commands without their answers: its answer is engine 3's, which received
            # exactly the window's commands on the same state (asserted below with the content).
            keyed[0] = keyed[2]
        if expect is not None:
            spec_verdict(run, row, f"{name} ({how})", expect, (win_cmds, h2_cmds, win_cmds), keyed, labels, ids["Bob"])
        else:
            row.update({"keyedChannels": keyed, "specVerdict": "the caller's: its rows carry their own expectations"})
        run.check(same_cmds and same_content and same_labels and statuses == ["ok", "ok", "ok"] and len(win_cmds) >= 1,
                  f"three-way {name} ({how}): the window, the recorded samples replayed headless and the produced commands "
                  "sent directly give the same commands, content and undo step",
                  {k: row[k] for k in ("sameCommands", "sameContent", "sameLabels", "statuses", "labels", "replayExact", "replayLargestDifference")})
        results.append(row)
        run.save("rows.json", results)
        run.save("transcript.json", run.transcript)
        for engine, lab in zip(engines, labels):
            for _ in lab:
                await engine.run("edit.undo", {})
    return results


async def session_all(app_bin: str, headless: str, run, out: Path, work: Path) -> list:
    user = work / "user-a"
    (user / "Settings").mkdir(parents=True)
    seed = {"agent.policy.defaults": {"policy": "autonomous", "maxJobs": 2, "maxBatchSteps": 1000, "maxInlineImagePx": 2048,
                                      "maxInlineBytes": 52428800, "askInApp": True, "letAgentMoveView": True, "highlightAgentChanges": True}}
    (user / "Settings" / "preferences.json").write_text(json.dumps({"format": "toontown-settings", "kind": "preferences", "formatVersion": "1.0", "data": seed}), encoding="utf-8")

    async def roots(_ctx):
        return types.ListRootsResult(roots=[types.Root(uri=work.resolve().as_uri(), name="work")])

    discovery = work / "discovery.json"
    proc = e2e.launch(app_bin, user, discovery)
    try:
        d = e2e.wait_discovery(discovery, proc)
        async with contextlib.AsyncExitStack() as stack:
            client = await stack.enter_async_context(
                e2e.httpx2.AsyncClient(headers={"Authorization": f"Bearer {d['token']}"}, timeout=e2e.httpx2.Timeout(60.0, read=300.0)))
            streams = await stack.enter_async_context(e2e.streamable_http_client(d["endpoint"], http_client=client))
            a = await stack.enter_async_context(ClientSession(streams[0], streams[1], list_roots_callback=roots))
            await a.initialize()
            await e2e.gui_tree(a, run, lambda r: e2e.by_id(r, "startScreen") is not None, "the attached GUI is up")
            async def start_heads(size: dict):
                heads = []
                extra = ["--view-size", f"cameraView={size['width']}x{size['height']}"] if size.get("width") else []
                for k in (2, 3):
                    params = StdioServerParameters(command=headless, args=["--headless", "--mcp-stdio", "--user-dir", str(work / f"user-h{k}"), "--policy", "autonomous", *extra])
                    r, w = await stack.enter_async_context(stdio_client(params))
                    hs = await stack.enter_async_context(ClientSession(r, w, list_roots_callback=roots))
                    await hs.initialize()
                    heads.append(Engine(f"engine{k}", hs))
                return heads[0], heads[1]

            os_input = (os.environ.get("TT_E2E_INPUT") or ("os" if sys.platform == "win32" else "played")) == "os"
            return await main(Engine("window", a), start_heads, run, out, work, os_input)
    finally:
        e2e.stop(proc)


def run_main() -> int:
    e6.dpi_aware()
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    app_bin, headless, out = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    out.mkdir(parents=True, exist_ok=True)
    run = e2e.Run(out)
    work = Path(tempfile.mkdtemp(prefix="tt-c43-equiv-"))
    started = time.monotonic()
    rows: list = []
    try:
        rows = asyncio.run(session_all(app_bin, headless, run, out, work))
    except Exception as ex:  # noqa: BLE001 - reported as a failure with its text
        run.check(False, "the comparison ran", repr(ex))
    finally:
        shutil.rmtree(work, ignore_errors=True)
    manifest = {"kind": "toontown.c43.gesture-equivalence", "platform": sys.platform, "seconds": round(time.monotonic() - started, 1),
                "rows": len(rows), "input": sorted({r.get("input") for r in rows if r.get("input")}),
                "replayNotExact": [r["name"] for r in rows if r.get("replayExact") is False],
                "geometryChanged": [r["name"] for r in rows if r.get("geometryChanged")], "failures": run.failures}
    run.save("rows.json", rows)
    run.save("transcript.json", run.transcript)
    run.save("manifest.json", manifest)
    print(json.dumps(manifest, indent=1))
    return 1 if run.failures else 0


if __name__ == "__main__":
    sys.exit(run_main())
