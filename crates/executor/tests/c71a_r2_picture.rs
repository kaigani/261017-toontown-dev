#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

fn object(h: &ExecutorHandle, d: &Value) -> Value {
    ok(h, "doc.object.get", json!({"ref":d,"depth":-1}))["object"].clone()
}
fn palette(h: &ExecutorHandle) -> Value {
    let p = ok(
        h,
        "colour.palette.create",
        json!({"name":"Removal","styles":["One"],"swatches":[{"value":{"rgba":"#103050FF"}},{"value":{"rgba":"#305070FF"}}]}),
    );
    ok(h, "colour.palette.get", json!({"paletteId":p["paletteId"]}))
}
fn temp_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("c71a-r2-{}-{name}", tt_persist::fsx::random_token(8)))
}
fn strip(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("rev");
            for v in m.values_mut() {
                strip(v);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(strip),
        _ => {}
    }
}
#[test]
fn case19_four_removals_undo_redo() {
    for mode in 0..4 {
        let h = fixture();
        let p = palette(&h);
        let c = &p["swatches"][0]["colourId"];
        let d = new_drawing(&h);
        rect(&h, &d, 300.0, Some(c));
        ok(&h, "colour.swatch.set", json!({"colourId":c,"styleId":"all","rgba":"#20A040FF"}));
        let before = render(&h, &d, None);
        assert!(before.1.as_chunks::<4>().0.iter().filter(|p| **p == [32, 160, 64, 255]).count() > 1000);
        let recovery = object(&h, &d)["colourRecovery"].clone();
        match mode {
            0 => {
                ok(&h, "colour.swatch.delete", json!({"colourId":c}));
            }
            1 => {
                ok(&h, "colour.palette.delete", json!({"paletteId":p["id"],"confirm":true}));
            }
            _ => {
                let mut replacement = p.clone();
                replacement["swatches"].as_array_mut().unwrap().remove(0);
                if mode == 2 {
                    ok(&h, "colour.palette.set", json!({"paletteId":p["id"],"palette":replacement,"mode":"replace"}));
                } else {
                    let m = json!({"format":"animpal","formatVersion":1,"author":"","copyright":"","palettes":[replacement]});
                    let f = temp_file("replace.animpal");
                    std::fs::write(&f, m.to_string()).unwrap();
                    ok(&h, "colour.palette.import", json!({"path":f,"onIdConflict":"replace"}));
                    std::fs::remove_file(f).unwrap();
                }
            }
        }
        assert_eq!(render(&h, &d, None), before, "removal mode {mode}");
        ok(&h, "edit.undo", json!({}));
        assert_eq!(ok(&h, "colour.swatch.get", json!({"colourId":c}))["resolved"]["rgba"], "#20A040FF");
        assert_eq!(object(&h, &d)["colourRecovery"], recovery, "mode {mode}: exact recovery undo");
        ok(&h, "edit.redo", json!({}));
        assert_eq!(render(&h, &d, None), before, "mode {mode}: redo");
    }
}
#[test]
fn case20_recovery_saved_and_opened() {
    let h = fixture();
    let p = palette(&h);
    let c = &p["swatches"][0]["colourId"];
    let d = new_drawing(&h);
    rect(&h, &d, 300.0, Some(c));
    let before = render(&h, &d, None);
    ok(&h, "colour.swatch.delete", json!({"colourId":c}));
    let missing = ok(&h, "colour.missing.list", json!({}));
    assert!(missing["missing"].as_array().unwrap().iter().any(|m| m["colourId"] == *c && m["recoverable"] == true));
    let file = temp_file("saved.animpkg");
    ok(&h, "project.saveAs", json!({"path":file}));
    ok(&h, "project.close", json!({}));
    let other = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    ok(&other, "project.open", json!({"path":file}));
    assert_eq!(render(&other, &d, None), before);
    // Project open already performs colour recovery (03 section 5.4). Verify its exact id/value,
    // then remove it once more to exercise the explicit recovery command on the reopened copy.
    let restored = ok(&other, "colour.swatch.get", json!({"colourId":c}));
    assert_eq!(restored["swatch"]["colourId"], *c);
    assert_eq!(restored["resolved"]["rgba"], "#103050FF");
    ok(&other, "colour.swatch.delete", json!({"colourId":c}));
    let m = ok(&other, "colour.missing.list", json!({}));
    assert!(m["missing"].as_array().unwrap().iter().any(|m| m["colourId"] == *c && m["recoverable"] == true));
    ok(&other, "colour.recovery.run", json!({}));
    assert_eq!(ok(&other, "colour.swatch.get", json!({"colourId":c}))["resolved"]["rgba"], "#103050FF");
    ok(&other, "project.close", json!({"onUnsaved":"discard"}));
    std::fs::remove_file(file).unwrap();
}
#[test]
fn case21_locked_and_batch_rollback() {
    let h = fixture();
    let p = palette(&h);
    let c = &p["swatches"][0]["colourId"];
    let ds = [new_drawing(&h), new_drawing(&h)];
    for d in &ds {
        rect(&h, d, 300.0, Some(c));
    }
    ok(&h, "draw.lock.set", json!({"drawingId":ds[1],"locked":true}));
    let pixels: Vec<_> = ds.iter().map(|d| render(&h, d, None)).collect();
    let copies: Vec<_> = ds.iter().map(|d| object(&h, d)["colourRecovery"].clone()).collect();
    ok(&h, "colour.palette.delete", json!({"paletteId":p["id"],"confirm":true}));
    for (d, want) in ds.iter().zip(&pixels) {
        assert_eq!(&render(&h, d, None), want);
    }
    ok(&h, "edit.undo", json!({}));
    let e=h.batch(serde_json::from_value(json!({"atomic":true,"label":"Refusal","steps":[{"id":"colour.swatch.delete","params":{"colourId":c}},{"id":"colour.swatch.move","params":{"colourId":p["swatches"][1]["colourId"],"index":999}}]})).unwrap(),tt_executor::Origin::User);
    assert!(!e.is_ok());
    for (d, want) in ds.iter().zip(&copies) {
        assert_eq!(&object(&h, d)["colourRecovery"], want);
    }
    let mut actual = ok(&h, "colour.palette.get", json!({"paletteId":p["id"]}));
    let mut expected = p;
    strip(&mut actual);
    strip(&mut expected);
    assert_eq!(actual, expected);
}
#[test]
fn case22_thousand_drawings_delete_and_undo() {
    let h = fixture();
    let p = palette(&h);
    let c = &p["swatches"][0]["colourId"];
    let built = Instant::now();
    let mut ds = vec![];
    for block in 0..10 {
        let el = ok(&h, "element.create", json!({"type":"drawing","name":format!("Scale {block}")}))["elementIds"][0]
            .clone();
        for i in 0..100 {
            let d =
                ok(&h, "element.drawing.create", json!({"elementId":el,"name":format!("{}",i+1)}))["drawingId"].clone();
            let z = ok(&h, "draw.rectangle.add", json!({"drawingId":d,"from":{"x":0,"y":0},"to":{"x":40,"y":30}}));
            ok(&h, "colour.paint.apply", json!({"drawingId":d,"objectIds":z["zoneIds"],"colourId":c}));
            ds.push(d);
        }
        println!("case22 built {} drawings in {:?}", ds.len(), built.elapsed());
    }
    let t = Instant::now();
    ok(&h, "colour.swatch.delete", json!({"colourId":c}));
    println!("case22 delete {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(60));
    for d in &ds {
        assert!(object(&h, d)["colourRecovery"].as_array().unwrap().iter().any(|e| e["colourId"] == *c));
    }
    let t = Instant::now();
    ok(&h, "edit.undo", json!({}));
    println!("case22 undo {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(60));
}
#[test]
fn case23_two_drawings_two_copies() {
    let h = fixture();
    let p = palette(&h);
    let c = &p["swatches"][0]["colourId"];
    let ds = [new_drawing(&h), new_drawing(&h)];
    for d in &ds {
        rect(&h, d, 300.0, Some(c));
    }
    let sw = ok(&h, "colour.swatch.get", json!({"colourId":c}))["swatch"].clone();
    ok(&h, "colour.swatch.delete", json!({"colourId":c}));
    for (d, rgba, pixel) in [(&ds[0], "#FF0000FF", [255, 0, 0, 255]), (&ds[1], "#0000FFFF", [0, 0, 255, 255])] {
        let mut sw = sw.clone();
        let sid = p["styles"][0]["id"].as_str().unwrap();
        sw["values"][sid]["rgba"] = json!(rgba);
        let entry = json!({"colourId":c,"paletteId":p["id"],"paletteName":"Removal","styles":[{"styleId":sid,"styleName":"One"}],"swatch":sw});
        ok(&h, "doc.object.patch", json!({"targets":[d],"props":{"colourRecovery":[entry]}}));
        let (_, pixels) = render(&h, d, None);
        assert!(pixels.as_chunks::<4>().0.iter().filter(|p| **p == pixel).count() > 1000);
    }
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    for (d, pixel) in ds.iter().zip([[255, 0, 0, 255], [0, 0, 255, 255]]) {
        assert!(scene["entries"].as_array().unwrap().iter().any(|e| e["drawingId"] == *d));
        assert_eq!(scene["colours"][format!("{}/{}", d.as_str().unwrap(), c.as_str().unwrap())], json!(pixel));
    }
}
#[test]
fn case24_constrained_corner_ratio() {
    use tt_executor::fill_gesture::{FillHandle, fill_drag};
    use tt_executor::gesture::Mods;
    use tt_executor::shell::Point;
    let m = fill_drag(
        tt_model::entities::palette::SwatchKind::Texture,
        [100.0, 0.0, 0.0, 50.0, 0.0, 0.0],
        FillHandle::Corner(2),
        Point { x: 100.0, y: 50.0 },
        Point { x: 0.0, y: 0.0 },
        Mods { constrain: true, alternate: false, temp_select: false },
    )
    .unwrap();
    let x = m[0].hypot(m[1]);
    let y = m[2].hypot(m[3]);
    assert!((x / y / 2.0 - 1.0).abs() < 1e-9, "{m:?}");
    assert!(y >= tt_executor::gesture::MIN_SCALE);
    let h = fixture();
    let c = colour(&h, "Fabric");
    let d = new_drawing(&h);
    let z = rect(&h, &d, 300.0, Some(&c));
    ok(&h, "colour.fillMapping.set", json!({"drawingId":d,"objectIds":[z],"mapping":{"matrix":[100,0,0,50,300,300]}}));
    ok(&h, "tool.active.set", json!({"toolId":"editTexture"}));
    ok(&h, "draw.selection.set", json!({"drawingId":d,"by":"ids","ids":[z]}));
    let events = vec![
        json!({"type":"down","x":1360,"y":190,"modifiers":["shift"]}),
        json!({"type":"move","x":1310,"y":215,"modifiers":["shift"]}),
        json!({"type":"up","x":1260,"y":240,"modifiers":["shift"]}),
    ];
    let e = h.pointer(tt_executor::Origin::User, json!({"view":"drawingView","events":events}));
    assert!(e.is_ok(), "{e:?}");
    let m = matrix(&h, &d, &z);
    let ratio = m[0].hypot(m[1]) / m[2].hypot(m[3]);
    assert!((ratio / 2.0 - 1.0).abs() < 1e-9, "gesture {m:?}");
    assert!(m[0].hypot(m[1]) < 0.01, "the drag reached collapse: {m:?}");
}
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
    let r = e.result.unwrap();
    if c != "job.wait" && r["jobId"].is_string() {
        let rec = ok(h, "job.wait", json!({"jobId":r["jobId"],"timeoutMs":60000}));
        let rec = rec.get("record").unwrap_or(&rec);
        assert_eq!(rec["state"], "succeeded", "{c}: {rec}");
        rec["result"].clone()
    } else {
        r
    }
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
