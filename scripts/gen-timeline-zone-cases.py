"""Writes the `zones` section of the Timeline's geometry case table (ruling E-35) from `timeline-layout.json` and the rule
its comment states, then copies the table to the window (desktop/src/timeline/, a byte copy kept equal by Vitest).

The cases cover each zone's edge pixels and the pixels just outside, every overlap the rule orders (a keyframe over the
start handle and over the end column, the end column over the start handle on a short bar), the upper and lower half,
loopable and not, and three zoom levels. The kernel's unit test (`timing_gesture::tests`) and the window's Vitest check
every case.

Usage (from the repository root): python scripts/gen-timeline-zone-cases.py
"""
import json
import math
import pathlib
import shutil

ROOT = pathlib.Path(__file__).resolve().parents[1]
LAYOUT = ROOT / "crates" / "executor" / "src" / "timeline-layout.json"
CASES = ROOT / "crates" / "executor" / "src" / "timeline-geometry-cases.json"
WINDOW = ROOT / "desktop" / "src" / "timeline" / "timeline-geometry-cases.json"


def zoom(l, i):
    levels = l["zoomLevels"]
    return levels[max(0, min(i, len(levels) - 1))]


def x_of(l, z, first, frame):
    per = max(1, zoom(l, z)["framesPerCell"])
    return math.floor((frame - first) / per) * zoom(l, z)["cellWidth"]


def zone(l, z, first, x, upper, bar, loopable, keys, edges=(), clips=()):
    cw = zoom(l, z)["cellWidth"]
    for k in keys:
        if abs(x - (x_of(l, z, first, k) + cw / 2)) <= l["keyframeRadius"]:
            return {"zone": "keyframe", "frame": k}
    if bar:
        xs, xe = x_of(l, z, first, bar[0]), x_of(l, z, first, bar[1]) + cw
        if abs(x - xe) <= l["endHandleWidth"]:
            return {"zone": "loopHandle" if upper and loopable else "barEnd"}
        if abs(x - xs) <= l["startHandleWidth"]:
            return {"zone": "barStart"}
        # The blocks' lines: each takes a quarter of the shorter block beside it at most, and none beside one too short.
        at = [xs, *(x_of(l, z, first, e) for e in edges), xe]
        for i, e in enumerate(edges, start=1):
            least = min(at[i] - at[i - 1], at[i + 1] - at[i])
            if least >= l["blockEdgeLeast"] and abs(x - at[i]) <= min(l["endHandleWidth"], least / 4):
                return {"zone": "blockEdge", "frame": e}
        if xs < x < xe:
            return {"zone": "barBody"}
    # A sound row's clips (M8 C8.1b): the end of the earliest clip within the end handle's width, then a body.
    cw = zoom(l, z)["cellWidth"]
    for i, (_, stop) in enumerate(clips):
        if abs(x - (x_of(l, z, first, stop) + cw)) <= l["endHandleWidth"]:
            return {"zone": "clipEnd", "clip": i}
    for i, (start, stop) in enumerate(clips):
        if x_of(l, z, first, start) <= x < x_of(l, z, first, stop) + cw:
            return {"zone": "clipBody", "clip": i}
    return {"zone": "cell"}


def blocks(l, add):
    """A particle effect's bar (ruling G-58 condition 8): the lines between its blocks at every zoom, with a short block
    beside a long one, a keyframe on a line, and forty blocks of three frames whose bar can still be moved and sized."""
    for z in (0, 2, 3, 4, 6, 9):
        cw = zoom(l, z)["cellWidth"]
        for bar, edges in (([1, 48], [13, 25]), ([1, 48], [2, 25]), ([1, 120], list(range(4, 121, 3)))):
            xs, xe = x_of(l, z, 1, bar[0]), x_of(l, z, 1, bar[1]) + cw
            at = [xs, *(x_of(l, z, 1, e) for e in edges), xe]
            points = {xs, xe}
            for i in (1, len(edges)):
                half = min(l["endHandleWidth"], min(at[i] - at[i - 1], at[i + 1] - at[i]) / 4)
                points.update([at[i] - half - 0.5, at[i] - half, at[i], at[i] + half, at[i] + half + 0.5])
            for x in sorted(points):
                add(z, 1, x, False, bar, False, [], edges)
        at = x_of(l, z, 1, 13)
        for x in (at - l["endHandleWidth"], at, at + cw / 2):
            add(z, 1, x, False, [1, 48], False, [13], [13, 25])


def sound(l, add):
    """A sound row's clips (M8 C8.1b; design note 5 section 3): two clips with a gap, two that touch (the end handle of the
    first takes the line), a one-frame clip, at three zooms; the edge pixels of each zone and the pixels beside them."""
    for z in (0, 3, 6, 9):
        cw = zoom(l, z)["cellWidth"]
        for clips in ([[1, 8], [13, 20]], [[1, 8], [9, 16]], [[5, 5]]):
            points = set()
            for start, stop in clips:
                xs, xe = x_of(l, z, 1, start), x_of(l, z, 1, stop) + cw
                w = l["endHandleWidth"]
                points.update([xs - 1, xs, xs + 1, (xs + xe) / 2, xe - w - 1, xe - w, xe, xe + w, xe + w + 1])
            for x in sorted(points):
                if x >= 0:
                    add(z, 1, x, False, None, False, [], None, clips)


def main():
    l = json.loads(LAYOUT.read_text(encoding="utf-8"))
    table = json.loads(CASES.read_text(encoding="utf-8"))
    cases = []

    def add(z, first, x, upper, bar, loopable, keys, edges=None, clips=None):
        case = {"zoomLevel": z, "firstFrame": first, "x": x, "upper": upper, "bar": bar, "loopable": loopable,
                "keys": keys, "zone": zone(l, z, first, x, upper, bar, loopable, keys, edges or (), clips or ())}
        if edges:
            case["edges"] = edges
        if clips:
            case["clips"] = clips
        cases.append(case)

    for z in (3, 6, 9):
        cw = zoom(l, z)["cellWidth"]
        for bar in ([5, 24], [5, 5]):
            xs, xe = x_of(l, z, 1, bar[0]), x_of(l, z, 1, bar[1]) + cw
            points = set()
            for edge, w in ((xs, l["startHandleWidth"]), (xe, l["endHandleWidth"])):
                points.update([edge - w - 1, edge - w, edge, edge + w, edge + w + 1])
            points.update([(xs + xe) / 2, xs + l["startHandleWidth"] + 1, xe - l["endHandleWidth"] - 1])
            for x in sorted(points):
                for upper in (False, True):
                    for loopable in (True, False):
                        add(z, 1, x, upper, bar, loopable, [])
            # A keyframe on the start frame (over the start handle) and on the last frame (over the end column).
            for k in (bar[0], bar[1]):
                centre = x_of(l, z, 1, k) + cw / 2
                for x in (centre - l["keyframeRadius"] - 1, centre - l["keyframeRadius"], centre,
                          centre + l["keyframeRadius"], centre + l["keyframeRadius"] + 1):
                    add(z, 1, x, True, bar, True, [k])
        # Two keys within the radius of one point: the earliest wins.
        add(z, 1, x_of(l, z, 1, 10) + cw, True, None, True, [10, 11])
        # No bar: a cell.
        add(z, 1, 40.0, False, None, False, [])
    blocks(l, add)
    sound(l, add)
    table["zones"] = cases
    text = json.dumps(table, indent=1, ensure_ascii=True)
    CASES.write_text(text + "\n", encoding="utf-8", newline="\n")
    shutil.copyfile(CASES, WINDOW)
    print(f"{len(cases)} zone cases")


if __name__ == "__main__":
    main()
