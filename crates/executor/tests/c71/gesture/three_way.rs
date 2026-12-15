//! Every handle three ways (D-32, E-85 item 2; design note §6): the window's press and release, the headless replay of
//! the same samples applied on a fixture of its own, and the direct command on a third. Plans, outcomes and states
//! agree. The committed matrix is each row's own closed form of design note §4's table, worked from the row's geometry
//! and never from `fill_drag` (finding SB-09, ruling G-16 item 9); the direct command is sent that matrix, not the
//! window's parameters.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_executor::fill_gesture::FillHandle;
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
    /// The new matrix by design note §4's table, from the stored matrix and the press and release in drawing units.
    expect: fn(&[f64; 6], V, V) -> [f64; 6],
}

type V = (f64, f64);

fn add(a: V, b: V) -> V {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: V, b: V) -> V {
    (a.0 - b.0, a.1 - b.1)
}
fn mul(a: V, k: f64) -> V {
    (a.0 * k, a.1 * k)
}
fn cross(a: V, b: V) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
fn dot(a: V, b: V) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
/// `a` turned by `t` radians (y up).
fn turn(a: V, t: f64) -> V {
    (a.0 * t.cos() - a.1 * t.sin(), a.0 * t.sin() + a.1 * t.cos())
}
/// The axes and origin of a matrix.
fn xyo(m: &[f64; 6]) -> (V, V, V) {
    ((m[0], m[1]), (m[2], m[3]), (m[4], m[5]))
}
fn mat(x: V, y: V, o: V) -> [f64; 6] {
    [x.0, x.1, y.0, y.1, o.0, o.1]
}
/// The drag's components along X and Y: `d = du X + dv Y`.
fn along(m: &[f64; 6], d: V) -> (f64, f64) {
    let (x, y, _) = xyo(m);
    (cross(d, y) / cross(x, y), cross(x, d) / cross(x, y))
}
/// Linear: `Y'` is `X'` turned a quarter on Y's side of X, keeping the ratio `|Y|/|X|`.
fn linear_y(m: &[f64; 6], x2: V) -> V {
    let (x, y, _) = xyo(m);
    let side = if cross(x, y) < 0.0 { -1.0 } else { 1.0 };
    mul((-x2.1, x2.0), side * len(y) / len(x))
}
/// Texture corner `(cu, cv)` moved by `d`: each axis scaled by the drag's component along it, about the opposite
/// corner; with constrain, the larger factor for both.
fn corner(m: &[f64; 6], cu: f64, cv: f64, d: V, constrain: bool) -> [f64; 6] {
    let (x, y, _) = xyo(m);
    let (ou, ov) = (1.0 - cu, 1.0 - cv);
    let anchor = unit(m, ou, ov);
    let (du, dv) = along(m, d);
    // The corner is `anchor + su X + sv Y`; it moves to that plus `du X + dv Y`.
    let (su, sv) = (cu - ou, cv - ov);
    let (mut fx, mut fy) = ((su + du) / su, (sv + dv) / sv);
    if constrain {
        let f = if fx.abs() >= fy.abs() { fx } else { fy };
        (fx, fy) = (f, f);
    }
    let (x2, y2) = (mul(x, fx), mul(y, fy));
    mat(x2, y2, sub(sub(anchor, mul(x2, ou)), mul(y2, ov)))
}
/// Texture rotation by the angle from `q - c` to `p - c` about the centre `c`; with constrain in 15-degree steps.
fn rotation(m: &[f64; 6], q: V, p: V, constrain: bool) -> [f64; 6] {
    let (x, y, _) = xyo(m);
    let c = unit(m, 0.5, 0.5);
    let (a, b) = (sub(q, c), sub(p, c));
    let mut t = cross(a, b).atan2(dot(a, b));
    if constrain {
        let step = 15f64.to_radians();
        t = (t / step).round() * step;
    }
    let (x2, y2) = (turn(x, t), turn(y, t));
    mat(x2, y2, sub(sub(c, mul(x2, 0.5)), mul(y2, 0.5)))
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
            expect: |m, q, p| {
                // S fixed, E moved by the drag: X' = E + d - S.
                let (s, e) = (unit(m, 0.0, 0.5), unit(m, 1.0, 0.5));
                let x2 = sub(add(e, sub(p, q)), s);
                let y2 = linear_y(m, x2);
                mat(x2, y2, sub(s, mul(y2, 0.5)))
            },
        },
        Row {
            name: "linear start",
            pick: linear,
            kind: SwatchKind::LinearGradient,
            handle: FillHandle::Start,
            at: |m| unit(m, 0.0, 0.5),
            by: (-25.0, 15.0),
            mods: none,
            expect: |m, q, p| {
                // E fixed, S moved by the drag: X' = E - S'; O' = S' - Y'/2.
                let (s, e) = (add(unit(m, 0.0, 0.5), sub(p, q)), unit(m, 1.0, 0.5));
                let x2 = sub(e, s);
                let y2 = linear_y(m, x2);
                mat(x2, y2, sub(s, mul(y2, 0.5)))
            },
        },
        Row {
            name: "linear axis",
            pick: linear,
            kind: SwatchKind::LinearGradient,
            handle: FillHandle::Axis,
            at: |m| unit(m, 0.25, 0.5),
            by: (10.0, 10.0),
            mods: none,
            expect: |m, q, p| {
                let (x, y, o) = xyo(m);
                mat(x, y, add(o, sub(p, q)))
            },
        },
        Row {
            name: "radial radius",
            pick: radial,
            kind: SwatchKind::RadialGradient,
            handle: FillHandle::Radius,
            at: |m| unit(m, 1.0, 0.5),
            by: (20.0, -30.0),
            mods: none,
            expect: |m, q, p| {
                // The rotation and scale taking R - C to R + d - C, as a complex factor k, on both axes; C fixed.
                let (x, y, _) = xyo(m);
                let c = unit(m, 0.5, 0.5);
                let (a, b) = (sub(unit(m, 1.0, 0.5), c), sub(add(unit(m, 1.0, 0.5), sub(p, q)), c));
                let k = mul((dot(b, a), cross(a, b)), 1.0 / dot(a, a));
                let z = |v: V| (k.0 * v.0 - k.1 * v.1, k.0 * v.1 + k.1 * v.0);
                let (x2, y2) = (z(x), z(y));
                mat(x2, y2, sub(sub(c, mul(x2, 0.5)), mul(y2, 0.5)))
            },
        },
        Row {
            name: "radial second axis",
            pick: radial,
            kind: SwatchKind::RadialGradient,
            handle: FillHandle::SecondAxis,
            at: |m| unit(m, 0.5, 1.0),
            by: (5.0, -15.0),
            mods: none,
            expect: |m, q, p| {
                // Y scaled by ((T + d - C) . Y/|Y|) / |T - C|; X unchanged; C fixed.
                let (x, y, _) = xyo(m);
                let (c, t) = (unit(m, 0.5, 0.5), unit(m, 0.5, 1.0));
                let f = dot(sub(add(t, sub(p, q)), c), mul(y, 1.0 / len(y))) / len(sub(t, c));
                let y2 = mul(y, f);
                mat(x, y2, sub(sub(c, mul(x, 0.5)), mul(y2, 0.5)))
            },
        },
        Row {
            name: "radial centre",
            pick: radial,
            kind: SwatchKind::RadialGradient,
            handle: FillHandle::Centre,
            at: |m| unit(m, 0.5, 0.5),
            by: (-12.0, 8.0),
            mods: none,
            expect: |m, q, p| {
                let (x, y, o) = xyo(m);
                mat(x, y, add(o, sub(p, q)))
            },
        },
        Row {
            name: "texture corner, constrained",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Corner(2),
            at: |m| unit(m, 1.0, 1.0),
            by: (25.0, 15.0),
            mods: &["shift"],
            expect: |m, q, p| corner(m, 1.0, 1.0, sub(p, q), true),
        },
        Row {
            name: "texture corner",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Corner(0),
            at: |m| unit(m, 0.0, 0.0),
            by: (-10.0, -14.0),
            mods: none,
            expect: |m, q, p| corner(m, 0.0, 0.0, sub(p, q), false),
        },
        Row {
            name: "texture side, skewed",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Side(1),
            at: |m| unit(m, 1.0, 0.5),
            by: (15.0, -10.0),
            mods: &["alt"],
            expect: |m, q, p| {
                // Side u = 1 with alternate: skewed; the side moves along Y by the drag's component dv, the side
                // u = 0 stays, so X gains dv Y.
                let (x, y, o) = xyo(m);
                let (_, dv) = along(m, sub(p, q));
                mat(add(x, mul(y, dv)), y, o)
            },
        },
        Row {
            name: "texture side",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Side(0),
            at: |m| unit(m, 0.5, 0.0),
            by: (0.0, -12.0),
            mods: none,
            expect: |m, q, p| {
                // Side v = 0 stretched by the drag's component along Y, about the side v = 1: Y' = (1 - dv) Y, and
                // M(u, 1) stays.
                let (x, y, o) = xyo(m);
                let (_, dv) = along(m, sub(p, q));
                let y2 = mul(y, 1.0 - dv);
                mat(x, y2, sub(add(o, y), y2))
            },
        },
        Row {
            name: "texture rotation",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Rotate,
            at: rotation_zone,
            by: (-20.0, -30.0),
            mods: none,
            expect: |m, q, p| rotation(m, q, p, false),
        },
        Row {
            name: "texture rotation, constrained",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Rotate,
            at: rotation_zone,
            by: (-20.0, -30.0),
            mods: &["shift"],
            expect: |m, q, p| rotation(m, q, p, true),
        },
        Row {
            name: "texture move",
            pick: texture,
            kind: SwatchKind::Texture,
            handle: FillHandle::Move,
            at: |m| unit(m, 0.5, 0.5),
            by: (7.0, 9.0),
            mods: none,
            expect: |m, q, p| {
                let (x, y, o) = xyo(m);
                mat(x, y, add(o, sub(p, q)))
            },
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

fn close(a: [f64; 6], b: [f64; 6], what: &str) {
    assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-9 * (1.0 + y.abs())), "{what}: {a:?} != {b:?}");
}

/// Every number rounded to nine decimals (inside canonical JSON strings too): two states that differ only in the last
/// digits of a matrix compare equal.
fn rounded(v: Value) -> Value {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => json!((f * 1e9).round() / 1e9 + 0.0),
            _ => Value::Number(n),
        },
        Value::String(s) => match serde_json::from_str::<Value>(&s) {
            Ok(inner @ (Value::Object(_) | Value::Array(_))) => rounded(inner),
            _ => Value::String(s),
        },
        Value::Array(a) => Value::Array(a.into_iter().map(rounded).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, x)| (k, rounded(x))).collect()),
        other => other,
    }
}

#[test]
fn every_handle_agrees_three_ways_and_commits_the_formulas_matrix() {
    let mut checked = 0;
    for row in rows() {
        let what = row.name;
        let (a, z) = fresh(&row);
        let object = (row.pick)(&z);
        let m = matrix(&a, &object);
        let kind = ok(&a, "colour.fillMapping.get", json!({ "objectId": object }))["kind"].clone();
        assert_eq!(kind, serde_json::to_value(row.kind).unwrap(), "{what}: the row's kind");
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
        // The committed matrix is the row's own closed form over the press and the release (design note §4).
        let (q, p) = (drawing(press.0, press.1), drawing(release.0, release.1));
        let want = (row.expect)(&m, q, p);
        close(matrix(&a, &object), want, &format!("{what}: the table's matrix"));
        let sent: [f64; 6] = serde_json::from_value(w[0]["params"]["mapping"]["matrix"].clone()).unwrap();
        close(sent, want, &format!("{what}: the matrix sent"));
        // (2) The headless replay of the same samples, applied, on a fixture of its own.
        let (b, _) = fresh(&row);
        let env = headless(&b, &points, row.mods);
        assert!(env.is_ok(), "{what}: the replay: {env:?}");
        let r = commands(&env);
        assert_eq!(w.iter().map(outcome).collect::<Vec<_>>(), r.iter().map(outcome).collect::<Vec<_>>(), "{what}");
        // (3) The direct command on a third, with parameters of its own: the current drawing, the object, the table's
        // matrix. Its state agrees with the window's to the last representable digits (the closed form rounds apart).
        let (c, _) = fresh(&row);
        let drawing_id = ok(&c, "draw.drawing.get", json!({}))["drawingId"].clone();
        let direct = json!({ "drawingId": drawing_id, "objectIds": [object], "mapping": { "matrix": want } });
        assert_eq!(rounded(direct.clone()), rounded(w[0]["params"].clone()), "{what}: the window's parameters");
        ok(&c, "colour.fillMapping.set", direct);
        let (sa, sb, sc) = (state(&a, &object), state(&b, &object), state(&c, &object));
        assert_eq!(sa, sb, "{what}: the window's and the replay's states");
        assert_eq!(rounded(sa), rounded(sc), "{what}: the window's and the direct command's states");
        checked += 1;
    }
    assert_eq!(checked, 13);
}
