#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation, Origin};
fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}
fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let t = Instant::now();
    let e = h.invoke(Invocation::user(c, p));
    assert!(t.elapsed() < Duration::from_secs(60), "hang {c}");
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
fn history(h: &ExecutorHandle) -> Value {
    ok(h, "edit.history.get", json!({}))
}
fn colour(h: &ExecutorHandle, name: &str) -> Value {
    ok(h, "colour.swatch.get", json!({"colourId":format!("palette:\"Main\"/swatch:\"{name}\"")}))["swatch"]["colourId"]
        .clone()
}
fn new_drawing(h: &ExecutorHandle) -> Value {
    let e = ok(h, "element.create", json!({"type":"drawing"}))["elementIds"][0].clone();
    ok(h, "app.context.set", json!({"elementId":e,"frame":1}));
    ok(h, "element.drawing.create", json!({"elementId":e,"exposeFrom":1,"exposeTo":1}))["drawingId"].clone()
}
fn rect(h: &ExecutorHandle, d: &Value, x: f64, fill: Option<&Value>) -> Value {
    ok(h, "colour.current.set", json!({"colourId":colour(h,"Ink")}));
    let r = ok(
        h,
        "draw.rectangle.add",
        json!({"drawingId":d,"from":{"x":x,"y":300},"to":{"x":x+100.0,"y":360},"layer":"new"}),
    );
    if let Some(c) = fill {
        ok(h, "colour.paint.apply", json!({"drawingId":d,"objectIds":[r["zoneIds"][0]],"colourId":c}));
    }
    let dr = ok(h, "draw.drawing.get", json!({"drawingId":d}));
    dr["nodes"].as_array().unwrap().iter().find(|n| n["id"] == r["layerId"]).unwrap()["zones"][0]["id"].clone()
}
fn render(h: &ExecutorHandle, d: &Value, scene: Option<&Value>) -> (usize, Vec<u8>) {
    let mut p = json!({"drawingId":d,"composition":"element","width":400,"background":"transparent"});
    if let Some(s) = scene {
        p["sceneId"] = s.clone();
    }
    let r = ok(h, "render.frame.run", p);
    let b = tt_persist::b64::decode(r["data"].as_str().unwrap()).unwrap();
    let (w, _, px) = tt_render::decode_png(&b, 4096).unwrap();
    (usize::from(w), px)
}
fn matrix(h: &ExecutorHandle, d: &Value, z: &Value) -> [f64; 6] {
    serde_json::from_value(ok(h, "colour.fillMapping.get", json!({"drawingId":d,"objectId":z}))["matrix"].clone())
        .unwrap()
}
fn point(m: [f64; 6], u: f64, v: f64) -> [f64; 2] {
    [m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]]
}
#[test]
fn case27_deleted_colour_recovery_and_transparency() {
    let h = fixture();
    let c = ok(&h, "colour.swatch.create", json!({"value":{"rgba":"#3070B0FF"}}))["colourId"].clone();
    let d = new_drawing(&h);
    rect(&h, &d, 300.0, Some(&c));
    rect(&h, &d, 500.0, None);
    let before = render(&h, &d, None);
    assert!(before.1.as_chunks::<4>().0.iter().filter(|p| **p == [48, 112, 176, 255]).count() > 1000);
    assert!(before.1.as_chunks::<4>().0.iter().filter(|p| p[3] == 0).count() > 1000);
    ok(&h, "colour.swatch.delete", json!({"colourId":c}));
    let after = render(&h, &d, None);
    let mismatches =
        after.1.as_chunks::<4>().0.iter().zip(before.1.as_chunks::<4>().0).filter(|(a, b)| *a != *b).count();
    let sample = before.1.as_chunks::<4>().0.iter().position(|p| *p == [48, 112, 176, 255]).unwrap();
    let m = ok(&h, "colour.missing.list", json!({}));
    assert!(
        m["missing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["colourId"] == c && m["drawingIds"].as_array().unwrap().contains(&d))
    );
    assert!(
        after == before,
        "changed {mismatches} pixels; painted interior before {:?}, after {:?}",
        before.1.as_chunks::<4>().0[sample],
        after.1.as_chunks::<4>().0[sample]
    );
}
#[test]
fn case27_no_recovery_grey() {
    let h = fixture();
    let c = ok(&h, "colour.swatch.create", json!({"value":{"rgba":"#3070B0FF"}}))["colourId"].clone();
    let d = new_drawing(&h);
    rect(&h, &d, 300.0, Some(&c));
    ok(&h, "doc.object.patch", json!({"targets":[d],"props":{"colourRecovery":[]}}));
    ok(&h, "colour.swatch.delete", json!({"colourId":c}));
    let (_, px) = render(&h, &d, None);
    assert!(
        px.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] == 255 && p[0] == p[1] && p[1] == p[2] && (96..=160).contains(&p[0]))
            .count()
            > 1000
    );
}
#[test]
fn case27_existing_recovery_copy_preserves_pixels() {
    let h = fixture();
    let c = ok(&h, "colour.swatch.create", json!({"value":{"rgba":"#3070B0FF"}}))["colourId"].clone();
    let d = new_drawing(&h);
    rect(&h, &d, 300.0, Some(&c));
    let p = ok(&h, "colour.palette.get", json!({"paletteId":"palette:\"Main\""}));
    let sw = ok(&h, "colour.swatch.get", json!({"colourId":c}))["swatch"].clone();
    let styles: Vec<_> =
        p["styles"].as_array().unwrap().iter().map(|s| json!({"styleId":s["id"],"styleName":s["name"]})).collect();
    let entry = json!({"colourId":c,"paletteId":p["id"],"paletteName":"Main","styles":styles,"swatch":sw});
    ok(&h, "doc.object.patch", json!({"targets":[d],"props":{"colourRecovery":[entry]}}));
    let before = render(&h, &d, None);
    ok(&h, "colour.swatch.delete", json!({"colourId":c}));
    assert!(render(&h, &d, None) == before, "a stored recovery copy must preserve pixels");
}
#[test]
fn case28_scene_style_pixels() {
    let h = fixture();
    let pid = ok(
        &h,
        "colour.palette.create",
        json!({"styles":["Red","Blue"],"swatches":[{"value":{"rgba":"#FF0000FF"}}]}),
    )["paletteId"]
        .clone();
    let p = ok(&h, "colour.palette.get", json!({"paletteId":pid}));
    let c = p["swatches"][0]["colourId"].clone();
    ok(&h, "colour.swatch.set", json!({"colourId":c,"styleId":p["styles"][1]["id"],"rgba":"#0000FFFF"}));
    let d = new_drawing(&h);
    rect(&h, &d, 300.0, Some(&c));
    let scenes = ok(&h, "doc.object.find", json!({"type":"scene","limit":100}));
    let a = &scenes["items"][0]["id"];
    let b = &scenes["items"][1]["id"];
    for (s, st) in [(a, &p["styles"][0]["id"]), (b, &p["styles"][1]["id"])] {
        ok(&h, "colour.style.select", json!({"paletteId":pid,"styleId":st,"sceneId":s}));
    }
    let red = render(&h, &d, Some(a));
    let blue = render(&h, &d, Some(b));
    assert!(red.1.as_chunks::<4>().0.iter().filter(|p| **p == [255, 0, 0, 255]).count() > 1000);
    assert!(blue.1.as_chunks::<4>().0.iter().filter(|p| **p == [0, 0, 255, 255]).count() > 1000);
    ok(
        &h,
        "colour.tintBlend.apply",
        json!({"paletteId":pid,"styleId":p["styles"][0]["id"],"colour":"#000000FF","blending":100}),
    );
    let black = render(&h, &d, Some(a));
    assert!(black.1.as_chunks::<4>().0.iter().filter(|p| **p == [0, 0, 0, 255]).count() > 1000);
    assert_eq!(render(&h, &d, Some(b)), blue);
}
fn usage(h: &ExecutorHandle, pid: &Value, ids: &[Value], expected: &[[u64; 3]]) {
    let u = ok(h, "colour.usage.list", json!({"paletteId":pid,"includePens":false,"includeObjectIds":true}));
    let p = ok(h, "colour.palette.get", json!({"paletteId":pid,"includeUsage":true}));
    for (id, want) in ids.iter().zip(expected) {
        let mut got = [0; 3];
        for u in u["uses"].as_array().unwrap().iter().filter(|u| u["colourId"] == *id) {
            for (i, k) in ["zones", "lines", "brushStrokes"].iter().enumerate() {
                got[i] += u[k].as_u64().unwrap();
            }
            assert_eq!(u["texts"], 0);
            let n: u64 = ["zones", "lines", "brushStrokes", "texts"].iter().map(|k| u[k].as_u64().unwrap()).sum();
            assert_eq!(u["objectIds"].as_array().unwrap().len() as u64, n);
        }
        assert_eq!(got, *want, "{u}");
        let sw = p["swatches"].as_array().unwrap().iter().find(|s| s["colourId"] == *id).unwrap();
        assert_eq!(sw["usageCount"].as_u64().unwrap(), want.iter().sum::<u64>());
    }
}
#[test]
fn case29_usage_mutations_and_case08_replacement() {
    let h = fixture();
    let pid = ok(
        &h,
        "colour.palette.create",
        json!({"swatches":[{"value":{"rgba":"#193D61FF"}},{"value":{"rgba":"#A7CBEFFF"}}]}),
    )["paletteId"]
        .clone();
    let p = ok(&h, "colour.palette.get", json!({"paletteId":pid}));
    let ids = [p["swatches"][0]["colourId"].clone(), p["swatches"][1]["colourId"].clone()];
    let mut ds = vec![];
    for i in 0..3 {
        let d = new_drawing(&h);
        ok(&h, "colour.current.set", json!({"colourId":colour(&h,"Ink")}));
        for j in 0..i + 1 {
            rect(&h, &d, 300.0 + f64::from(j) * 200.0, Some(&ids[0]));
        }
        ok(&h, "colour.current.set", json!({"colourId":ids[1]}));
        for kind in ["pencil", "brush"] {
            ok(
                &h,
                "draw.stroke.add",
                json!({"drawingId":d,"kind":kind,"layer":"new","fit":false,"points":[{"x":1000,"y":0},{"x":1050,"y":50}]}),
            );
        }
        ds.push(d);
    }
    usage(&h, &pid, &ids, &[[6, 0, 0], [0, 3, 3]]);
    rect(&h, &ds[0], 700.0, Some(&ids[0]));
    usage(&h, &pid, &ids, &[[7, 0, 0], [0, 3, 3]]);
    ok(&h, "edit.undo", json!({}));
    usage(&h, &pid, &ids, &[[6, 0, 0], [0, 3, 3]]);
    ok(&h, "edit.redo", json!({}));
    usage(&h, &pid, &ids, &[[7, 0, 0], [0, 3, 3]]);
    ok(
        &h,
        "colour.recolour.apply",
        json!({"fromColourId":ids[0],"toColourId":ids[1],"drawingIds":[ds[0]],"scope":"drawing"}),
    );
    usage(&h, &pid, &ids, &[[5, 0, 0], [2, 3, 3]]);
    ok(&h, "element.drawing.delete", json!({"drawingIds":[ds[1]],"ifInUse":"clearCells"}));
    usage(&h, &pid, &ids, &[[3, 0, 0], [2, 2, 2]]);
    ok(&h, "element.drawing.duplicate", json!({"drawingId":ds[2]}));
    usage(&h, &pid, &ids, &[[6, 0, 0], [2, 3, 3]]);
    let before = history(&h);
    ok(&h, "colour.swatch.delete", json!({"colourId":ids[0],"replaceWith":ids[1]}));
    let hs = history(&h);
    assert_eq!(hs["position"], before["position"].as_u64().unwrap() + 1);
    assert_eq!(hs["entries"].as_array().unwrap().last().unwrap()["label"], "Remove Colour");
    usage(&h, &pid, &ids[1..], &[[8, 3, 3]]);
    let u = ok(&h, "colour.usage.list", json!({"paletteId":pid}));
    assert!(u["uses"].as_array().unwrap().iter().all(|u| u["colourId"] != ids[0]));
    ok(&h, "edit.undo", json!({}));
    usage(&h, &pid, &ids, &[[6, 0, 0], [2, 3, 3]]);
}
#[test]
fn case30_tile_does_not_rewrite_old_mapping() {
    let h = fixture();
    let c = colour(&h, "Fabric");
    ok(&h, "colour.style.select", json!({"paletteId":"palette:\"Main\"","styleId":"palette:\"Main\"/style:\"Day\""}));
    ok(&h, "colour.swatch.set", json!({"colourId":c,"styleId":"all","tile":true}));
    let d = new_drawing(&h);
    let z = rect(&h, &d, 300.0, Some(&c));
    let old = matrix(&h, &d, &z);
    let s = ok(&h, "colour.swatch.get", json!({"colourId":c}));
    let v = &s["resolved"];
    assert!((old[0].abs() - v["width"].as_f64().unwrap()).abs() < 1e-6);
    assert!((old[3].abs() - v["height"].as_f64().unwrap()).abs() < 1e-6);
    ok(&h, "colour.swatch.set", json!({"colourId":c,"styleId":"all","tile":false}));
    assert_eq!(matrix(&h, &d, &z), old);
    let new = rect(&h, &d, 500.0, Some(&c));
    let m = matrix(&h, &d, &new);
    assert!((m[0].abs() - 100.0).abs() < 1e-6, "{m:?}");
    assert!((m[3].abs() - 60.0).abs() < 1e-6, "{m:?}");
    assert_eq!(matrix(&h, &d, &z), old);
}
fn pointer(h: &ExecutorHandle, ps: &[[f64; 2]]) {
    let events:Vec<_>=ps.iter().enumerate().map(|(i,p)|json!({"type":if i==0{"down"}else if i+1==ps.len(){"up"}else{"move"},"x":p[0]+960.0,"y":540.0-p[1]})).collect();
    let t = Instant::now();
    let e = h.pointer(Origin::User, json!({"view":"drawingView","events":events}));
    assert!(t.elapsed() < Duration::from_secs(60));
    assert!(e.is_ok(), "{e:?}");
}
#[test]
fn case31_gradient_end_handle_uses_drag_delta() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId":"scene:\"Intro\"/element:\"Bob\"","frame":1}));
    let d = ok(&h, "draw.drawing.get", json!({}))["id"].clone();
    let c = colour(&h, "Sky");
    let z = rect(&h, &d, 300.0, Some(&c));
    let before = matrix(&h, &d, &z);
    let start = point(before, 0.0, 0.5);
    let end = point(before, 1.0, 0.5);
    assert!((start[0] - 300.0).abs() < 1e-6 && (end[0] - 400.0).abs() < 1e-6, "{before:?}");
    ok(&h, "tool.active.set", json!({"toolId":"editTexture"}));
    pointer(&h, &[[350.0, 330.0], [350.0, 330.0]]);
    let selection = ok(&h, "draw.selection.get", json!({}));
    assert!(selection.to_string().contains(z.as_str().unwrap()), "{selection}");
    let hs = history(&h);
    let q = [end[0] + 3.0, end[1] + 2.0];
    let p = [q[0] + 31.0, q[1] - 17.0];
    pointer(&h, &[q, [(q[0] + p[0]) / 2.0, (q[1] + p[1]) / 2.0], p]);
    let after = matrix(&h, &d, &z);
    let a = point(after, 0.0, 0.5);
    let b = point(after, 1.0, 0.5);
    for i in 0..2 {
        assert!((a[i] - start[i]).abs() < 1e-6);
        assert!((b[i] - (end[i] + p[i] - q[i])).abs() < 1e-6, "{before:?} -> {after:?}");
    }
    let new = history(&h);
    assert_eq!(new["position"], hs["position"].as_u64().unwrap() + 1);
    assert_eq!(new["entries"].as_array().unwrap().last().unwrap()["label"], "Edit Fill Mapping");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(matrix(&h, &d, &z), before);
}
#[test]
fn case31_solid_fill_mapping_refusal() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId":"scene:\"Intro\"/element:\"Bob\"","frame":1}));
    let d = ok(&h, "draw.drawing.get", json!({}))["id"].clone();
    ok(&h, "tool.active.set", json!({"toolId":"editTexture"}));
    let solid = rect(&h, &d, 100.0, Some(&colour(&h, "Skin")));
    pointer(&h, &[[150.0, 330.0], [150.0, 330.0]]);
    let s = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
    assert!(s["fillMapping"].is_null());
    let e = h.invoke(Invocation::user("colour.fillMapping.get", json!({"drawingId":d,"objectId":solid})));
    // Ruling G-18 item 5 (authorised edit): SI-075, `get` reports for a solid colour the matrix it keeps.
    assert!(e.error.is_none(), "{e:?}");
    let r = e.result.clone().unwrap_or_default();
    assert_eq!(r["kind"], json!("solid"), "{r}");
    assert_eq!(r["matrix"].as_array().map(Vec::len), Some(6), "{r}");
}
