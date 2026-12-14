//! Every handle three ways (D-32, E-85 item 2; design note §6): the window's press and release, the headless replay of
//! the same samples applied on a fixture of its own, and the direct command on a third. Plans, outcomes and states
//! agree, and the committed matrix is the formula's.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_executor::fill_gesture::{FillHandle, fill_drag};
use tt_executor::gesture::Mods;
use tt_executor::shell::Point;
use tt_model::entities::palette::SwatchKind;

use crate::common::*;
use crate::support::*;

/// The texture's frame for the rows: 100 x 60, upright, its top-left at (700, 360).
const FRAME: [f64; 6] = [100.0, 0.0, 0.0, -60.0, 700.0, 360.0];

struct Row {
    name: &'static str,
    pick: fn(&Zones) -> String,
    kind: SwatchKind,
    handle: FillHandle,
    /// The press point in drawing units, from the object's matrix.
    at: fn(&[f64; 6]) -> (f64, f64),
    /// The release, view pixels from the press.
    by: (f64, f64),
    mods: &'static [&'static str],
}

fn linear(z: &Zones) -> String {
    z.linear.clone()
}

fn radial(z: &Zones) -> String {
    z.radial.clone()
}

fn texture(z: &Zones) -> String {
    z.texture.clone()
}

/// Just outside corner `(1, 0)`, 12 view pixels from it away from the centre: the rotation zone.
fn rotation_zone(m: &[f64; 6]) -> (f64, f64) {
    let (c, k) = (unit(m, 0.5, 0.5), unit(m, 1.0, 0.0));
    let (dx, dy) = (k.0 - c.0, k.1 - c.1);
    let l = (dx * dx + dy * dy).sqrt();
    (k.0 + 12.0 * dx / l, k.1 + 12.0 * dy / l)
}

fn rows() -> Vec<Row> {
    let none: &'static [&'static str] = &[];
    vec![
        Row {
            name: "linear end",
            pick: linear,
            kind: SwatchKind::LinearGradient,
            handle: FillHandle::End,
            at: |m| unit(m, 1.0, 0.5),
            by: (30.0, -20.0),
            mods: none,
        },
        Row {
            name: "linear start",
            pick: linear,
            kind: SwatchKind::LinearGradient,
            handle: FillHandle::Start,
            at: |m| unit(m, 0.0, 0.5),
            by: (-25.0, 15.0),
            mods: none,
        },
        Row {
            name: "linear axis",
            pick: linear,
            kind: SwatchKind::LinearGradient,
            handle: FillHandle::Axis,
            at: |m| unit(m, 0.25, 0.5),
            by: (10.0, 10.0),
            mods: none,
        },
        Row {
            name: "radial radius",
            pick: radial,
            kind: SwatchKind::RadialGradient,
            handle: FillHandle::Radius,
            at: |m| unit(m, 1.0, 0.5),
            by: (20.0, -30.0),
            mods: none,
        },
        Row {
            name: "radial second axis",
            pick: radial,
            kind: SwatchKind::RadialGradient,
            handle: FillHandle::SecondAxis,
            at: |m| unit(m, 0.5, 1.0),
            by: (5.0, -15.0),
            mods: none,
        },
        Row {
            name: "radial centre",
            pick: radial,
            kind: SwatchKind::RadialGradient,
            handle: FillHandle::Centre,
            at: |m| unit(m, 0.5, 0.5),
            by: (-12.0, 8.0),
            mods: none,
        },
        Row {
            name: "texture corner, constrained",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Corner(2),
            at: |m| unit(m, 1.0, 1.0),
            by: (25.0, 15.0),
            mods: &["shift"],
        },
        Row {
            name: "texture corner",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Corner(0),
            at: |m| unit(m, 0.0, 0.0),
            by: (-10.0, -14.0),
            mods: none,
        },
        Row {
            name: "texture side, skewed",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Side(1),
            at: |m| unit(m, 1.0, 0.5),
            by: (15.0, -10.0),
            mods: &["alt"],
        },
        Row {
            name: "texture side",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Side(0),
            at: |m| unit(m, 0.5, 0.0),
            by: (0.0, -12.0),
            mods: none,
        },
        Row {
            name: "texture rotation",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Rotate,
            at: rotation_zone,
            by: (-20.0, -30.0),
            mods: none,
        },
        Row {
            name: "texture rotation, constrained",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Rotate,
            at: rotation_zone,
            by: (-20.0, -30.0),
            mods: &["shift"],
        },
        Row {
            name: "texture move",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Move,
            at: |m| unit(m, 0.5, 0.5),
            by: (7.0, 9.0),
            mods: none,
        },
    ]
}

/// A fixture for `row`: the texture's frame set, the Edit Texture tool active, the row's object selected.
fn fresh(row: &Row) -> (ExecutorHandle, Zones) {
    let (h, z) = painted();
    ok(&h, "colour.fillMapping.set", json!({ "objectIds": [z.texture], "mapping": { "matrix": FRAME } }));
    ok(&h, "tool.active.set", json!({ "toolId": "editTexture" }));
    ok(&h, "draw.selection.set", json!({ "by": "ids", "ids": [(row.pick)(&z)] }));
    (h, z)
}

fn state(h: &ExecutorHandle, object: &str) -> Value {
    json!({
        "doc": canonical(h),
        "selection": ok(h, "draw.selection.get", json!({})),
        "mapping": ok(h, "colour.fillMapping.get", json!({ "objectId": object })),
        "history": history(h),
    })
}

/// An answer's outcome, compared across the ways.
fn outcome(c: &Value) -> Value {
    let e = &c["envelope"];
    json!({
        "command": c["commandId"], "params": c["params"], "status": e["status"], "changes": e["changes"],
        "label": e["undo"]["label"], "error": e["error"]["code"], "result": e["result"],
    })
}

fn mods_of(names: &[&str]) -> Mods {
    Mods { constrain: names.contains(&"shift"), alternate: names.contains(&"alt"), temp_select: false }
}

#[test]
fn every_handle_agrees_three_ways_and_commits_the_formulas_matrix() {
    let mut checked = 0;
    for row in rows() {
        let what = row.name;
        let (a, z) = fresh(&row);
        let object = (row.pick)(&z);
        let m = matrix(&a, &object);
        let (px, py) = (row.at)(&m);
        let press = view(px, py);
        let release = (press.0 + row.by.0, press.1 + row.by.1);
        let points = line(press, release);
        // The press finds the row's handle.
        let rec =
            a.fill_press(json!({ "view": "drawingView", "x": press.0, "y": press.1, "modifiers": row.mods })).unwrap();
        assert_eq!(rec["handle"], row.handle.to_json(), "{what}: {rec}");
        assert_eq!(rec["objectId"], json!(object), "{what}");
        a.scene_abort(rec["grabId"].as_u64().unwrap()).unwrap();
        let steps = history(&a).1;
        // (1) The window.
        let env = window(&a, &points, row.mods);
        assert!(env.is_ok(), "{what}: the window's commit: {env:?}");
        let w = commands(&env);
        assert_eq!(w.len(), 1, "{what}: one command: {w:?}");
        assert_eq!(w[0]["commandId"], "colour.fillMapping.set", "{what}");
        assert_eq!(w[0]["envelope"]["undo"]["label"], "Edit Fill Mapping", "{what}");
        assert_eq!(history(&a).1, steps + 1, "{what}: one undo step");
        // The committed matrix is the formula's over the press and the release.
        let (q, p) = (drawing(press.0, press.1), drawing(release.0, release.1));
        let want =
            fill_drag(row.kind, m, row.handle, Point { x: q.0, y: q.1 }, Point { x: p.0, y: p.1 }, mods_of(row.mods))
                .unwrap();
        assert_eq!(matrix(&a, &object), want, "{what}: the formula's matrix");
        assert_eq!(w[0]["params"]["mapping"]["matrix"], json!(want), "{what}");
        // (2) The headless replay of the same samples, applied, on a fixture of its own.
        let (b, _) = fresh(&row);
        let env = headless(&b, &points, row.mods);
        assert!(env.is_ok(), "{what}: the replay: {env:?}");
        let r = commands(&env);
        assert_eq!(w.iter().map(outcome).collect::<Vec<_>>(), r.iter().map(outcome).collect::<Vec<_>>(), "{what}");
        // (3) The direct command on a third.
        let (c, _) = fresh(&row);
        ok(&c, "colour.fillMapping.set", w[0]["params"].clone());
        let (sa, sb, sc) = (state(&a, &object), state(&b, &object), state(&c, &object));
        assert_eq!(sa, sb, "{what}: the window's and the replay's states");
        assert_eq!(sa, sc, "{what}: the window's and the direct command's states");
        checked += 1;
    }
    assert_eq!(checked, 13);
}
