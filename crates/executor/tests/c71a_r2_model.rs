#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

fn batch(h: &ExecutorHandle, steps: Value) -> tt_executor::Envelope {
    h.batch(
        serde_json::from_value(json!({"atomic":true,"label":"Review","steps":steps})).unwrap(),
        tt_executor::Origin::User,
    )
}
fn palette(h: &ExecutorHandle, n: usize) -> Value {
    let sw: Vec<_> = (0..n).map(|i| json!({"name":format!("C{i}"),"value":{"rgba":"#193D61FF"}})).collect();
    let r = ok(h, "colour.palette.create", json!({"styles":["Day","Night"],"swatches":sw}));
    pal(h, &r["paletteId"])
}
fn object(h: &ExecutorHandle, id: &Value) -> Value {
    ok(h, "doc.object.get", json!({"ref":id,"depth":-1}))["object"].clone()
}
fn ids(p: &Value) -> Vec<Value> {
    p["swatches"].as_array().unwrap().iter().map(|s| s["colourId"].clone()).collect()
}
fn check_successor(h: &ExecutorHandle, before: &Value, old: &Value) {
    let after = state(h);
    let ps = after["palettes"].as_array().unwrap();
    let old_p = before["palettes"].as_array().unwrap().iter().find(|p| p["id"] == old["paletteId"]).unwrap();
    let new_p = ps.iter().find(|p| p["id"] == old["paletteId"] && p["hidden"] != true);
    let want = if let Some(p) = new_p {
        let new = ids(p);
        let was = ids(old_p);
        if new.contains(&old["colourId"]) {
            old["colourId"].clone()
        } else if let Some(i) = was.iter().position(|c| *c == old["colourId"]) {
            was[i + 1..]
                .iter()
                .find(|c| new.contains(c))
                .or_else(|| was[..i].iter().rev().find(|c| new.contains(c)))
                .cloned()
                .or_else(|| new.first().cloned())
                .unwrap_or(Value::Null)
        } else {
            new.first().cloned().unwrap_or(Value::Null)
        }
    } else {
        ps.iter().find(|p| p["hidden"] != true).unwrap()["swatches"][0]["colourId"].clone()
    };
    assert_eq!(current(h)["colourId"], want, "successor of {old}");
}
#[test]
fn case08_thumbnail_bound_real_palette() {
    let h = fixture();
    let sw:Vec<_>=(0..65536).map(|i|json!({"colourId":format!("large_{i}"),"name":format!("S{i}"),"kind":"solid","deformable":false,"values":{"large_style":{"rgba":"#20A040FF"}}})).collect();
    let m = json!({"format":"animpal","formatVersion":1,"author":"","copyright":"","palettes":[{"id":"large_palette","name":"Large","styles":[{"id":"large_style","name":"Default"}],"swatches":sw}]});
    let path = std::env::temp_dir().join(format!("c71a-r2-{}.animpal", tt_persist::fsx::random_token(8)));
    std::fs::write(&path, m.to_string()).unwrap();
    let e = call(&h, "colour.palette.import", json!({"path":path}));
    std::fs::remove_file(&path).unwrap();
    assert!(e.is_ok(), "{e:?}");
    let pid = e.result.unwrap()["paletteIds"][0].clone();
    let t = Instant::now();
    let r = ok(&h, "colour.palette.get", json!({"paletteId":pid,"thumbnails":true}));
    println!("case08 default thumbnails {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(60));
    assert_eq!(r["swatches"].as_array().unwrap().len(), 65536);
    assert!(r["swatches"].as_array().unwrap().iter().all(|s| s["thumbnail"].is_string()));
    let t = Instant::now();
    let e = call(&h, "colour.palette.get", json!({"paletteId":pid,"thumbnails":true,"thumbnailSize":256}));
    assert!(t.elapsed() < Duration::from_secs(1));
    let e = e.error.unwrap();
    assert_eq!(e.code, "limit.exceeded");
    assert_eq!(e.details["limit"], "thumbnailPixels");
}
fn moved(v: &[Value], from: usize, to: usize) -> Vec<Value> {
    let mut v = v.to_vec();
    let c = v.remove(from);
    v.insert(to, c);
    v
}
fn list(h: &ExecutorHandle, owner: &Value, field: &str) -> Vec<Value> {
    object(h, owner)[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.get("colourId").or_else(|| x.get("id")).unwrap().clone())
        .collect()
}
fn revision(h: &ExecutorHandle) -> u64 {
    h.snapshot().unwrap().unwrap().document_rev()
}
fn diff_move(h: &ExecutorHandle, rev: u64, owner: &Value, field: &str, before: &[Value], after: &[Value]) {
    let d = ok(h, "doc.diff", json!({"sinceRev":rev,"detail":"full"}));
    let record = d["changes"].as_array().unwrap().iter().find(|c| c["id"] == *owner).unwrap();
    let prefix = format!("/{field}/");
    let ops: Vec<_> = record["patch"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["path"].as_str().unwrap().starts_with(&prefix))
        .collect();
    assert_eq!(ops.len(), 1, "{d}");
    assert_eq!(ops[0]["op"], "move");
    let place = |k: &str| ops[0][k].as_str().unwrap().strip_prefix(&prefix).unwrap().parse::<usize>().unwrap();
    assert_eq!(moved(before, place("from"), place("path")), after);
}
fn one_move(h: &ExecutorHandle, owner: &Value, field: &str, after: Vec<Value>, f: impl FnOnce()) {
    let before = list(h, owner, field);
    let rev = revision(h);
    f();
    assert_eq!(list(h, owner, field), after);
    diff_move(h, rev, owner, field, &before, &after);
    let rev = revision(h);
    ok(h, "edit.undo", json!({}));
    assert_eq!(list(h, owner, field), before);
    diff_move(h, rev, owner, field, &after, &before);
    let rev = revision(h);
    ok(h, "edit.redo", json!({}));
    assert_eq!(list(h, owner, field), after);
    diff_move(h, rev, owner, field, &before, &after);
}
#[test]
fn case25_one_move_three_lists() {
    let h = fixture();
    let p = palette(&h, 200);
    let pid = &p["id"];
    for (from, to) in [(100, 0), (0, 199), (80, 79), (79, 80)] {
        let c = list(&h, pid, "swatches");
        one_move(&h, pid, "swatches", moved(&c, from, to), || {
            ok(&h, "colour.swatch.move", json!({"colourId":c[from],"index":to}));
        });
    }
    let d = ok(&h, "draw.drawing.get", json!({}))["drawingId"].clone();
    let existing = list(&h, &d, "nodes").len();
    for i in 0..50 - existing {
        ok(
            &h,
            "draw.rectangle.add",
            json!({"drawingId":d,"from":{"x":300+i*20,"y":300},"to":{"x":310+i*20,"y":310},"layer":"new"}),
        );
    }
    for (from, to, direction) in [(25, 0, "back"), (0, 49, "front"), (20, 19, "backward"), (19, 20, "forward")] {
        let c = list(&h, &d, "nodes");
        assert_eq!(c.len(), 50);
        one_move(&h, &d, "nodes", moved(&c, from, to), || {
            ok(&h, "draw.arrange.apply", json!({"drawingId":d,"ids":[c[from]],"to":direction}));
        });
    }
    let s = ok(&h, "colour.sceneStyles.get", json!({}))["sceneId"].clone();
    let existing = object(&h, &s)["tree"].as_array().unwrap().len();
    for _ in 0..50 - existing {
        ok(&h, "element.create", json!({"type":"drawing"}));
    }
    let before = object(&h, &s)["tree"].clone();
    let mut nodes = before.as_array().unwrap().clone();
    assert_eq!(nodes.len(), 50);
    for (from, to) in [(40, 2), (2, 45)] {
        let old = nodes.clone();
        let n = nodes.remove(from);
        nodes.insert(to, n);
        let order: Vec<_> = nodes.iter().map(|n| n["id"].clone()).collect();
        ok(&h, "element.order.set", json!({"order":"timeline","elementIds":order}));
        assert_eq!(object(&h, &s)["tree"], json!(nodes));
        ok(&h, "edit.undo", json!({}));
        assert_eq!(object(&h, &s)["tree"], json!(old));
        ok(&h, "edit.redo", json!({}));
        assert_eq!(object(&h, &s)["tree"], json!(nodes));
    }
}
fn replace_check(h: &ExecutorHandle, p: &Value, changed: Value) {
    let before = ids(p);
    let mut after = ids(&changed);
    let r = ok(h, "colour.palette.set", json!({"paletteId":p["id"],"mode":"replace","palette":changed}));
    // The setter allocates opaque ids for new swatches. Only their identity comes from the result;
    // their position and all retained identities come from the independent list above.
    let mut created = r["created"].as_array().unwrap().iter();
    for id in &mut after {
        if !before.contains(id) {
            *id = created.next().unwrap().clone();
        }
    }
    assert!(created.next().is_none());
    assert_eq!(ids(&pal(h, &p["id"])), after);
    if after == before {
        return;
    }
    ok(h, "edit.undo", json!({}));
    assert_eq!(ids(&pal(h, &p["id"])), before);
    ok(h, "edit.redo", json!({}));
    assert_eq!(ids(&pal(h, &p["id"])), after);
}
#[test]
fn case26_general_lists_and_seeded_300() {
    let h = fixture();
    let p = palette(&h, 10);
    let pid = &p["id"];
    for kind in 0..4 {
        let p = pal(&h, pid);
        let mut c = p.clone();
        let a = c["swatches"].as_array_mut().unwrap();
        match kind {
            0 => a.swap(1, 8),
            1 => a.reverse(),
            2 => {
                let x = a.remove(0);
                a.push(x);
                a.remove(2);
            }
            _ => {
                let x = a.remove(1);
                a.push(x);
                let mut new = a[0].clone();
                new["colourId"] = json!("extra_colour");
                new["name"] = json!("Added");
                a.push(new);
            }
        }
        replace_check(&h, &p, c);
    }
    let mut seed = 0x26A27u64;
    for i in 0..300 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let p = pal(&h, pid);
        let mut c = p.clone();
        let a = c["swatches"].as_array_mut().unwrap();
        let from = (seed >> 32) as usize % a.len();
        let to = (seed >> 48) as usize % a.len();
        match i % 3 {
            0 => {
                let x = a.remove(from);
                a.insert(to, x);
            }
            1 => {
                let mut x = a[0].clone();
                x["colourId"] = json!(format!("walk_{i}"));
                x["name"] = json!(format!("Walk {i}"));
                a.insert(to, x);
            }
            _ => {
                a.remove(from);
            }
        }
        replace_check(&h, &p, c);
    }
}
#[test]
fn case27_move_undo_timing_10000() {
    let h = fixture();
    let p = palette(&h, 10000);
    ok(&h, "colour.swatch.move", json!({"colourId":p["swatches"][9999]["colourId"],"index":0}));
    let t = Instant::now();
    ok(&h, "edit.undo", json!({}));
    println!("case27 move undo 10000 {:?}", t.elapsed());
    assert_eq!(ids(&pal(&h, &p["id"])), ids(&p));
}
fn event_keys(events: &[(String, Value)], inverse: bool) -> Vec<String> {
    let mut out: Vec<_> = events
        .iter()
        .filter(|(n, _)| {
            matches!(
                n.as_str(),
                "colour.palette.changed"
                    | "colour.style.changed"
                    | "colour.swatch.changed"
                    | "colour.sceneStyle.changed"
            )
        })
        .map(|(n, p)| {
            let mut p = p.clone();
            if n == "colour.sceneStyle.changed" {
                p.as_object_mut().unwrap().remove("styleId");
            }
            if inverse {
                match p["change"].as_str() {
                    Some("created") => p["change"] = json!("deleted"),
                    Some("deleted") => p["change"] = json!("created"),
                    _ => {}
                }
            }
            format!("{n} {p}")
        })
        .collect();
    out.sort();
    out
}
fn events(h: &ExecutorHandle, f: impl FnOnce()) -> Vec<(String, Value)> {
    let rx = h.subscribe();
    f();
    rx.try_iter().map(|e| (e.name, e.payload)).collect()
}
#[test]
fn case02_history_colour_events() {
    for kind in 0..8 {
        let h = fixture();
        let p = palette(&h, 3);
        let pid = &p["id"];
        let c = &p["swatches"][0]["colourId"];
        let before_style = ok(&h, "colour.sceneStyles.get", json!({}))["styles"][pid.as_str().unwrap()].clone();
        let f = events(&h, || {
            let (cmd, args) = match kind {
                0 => ("colour.swatch.set", json!({"colourId":c,"rgba":"#20A040FF"})),
                1 => ("colour.tintBlend.apply", json!({"paletteId":pid,"colour":"#ABCDEF80","blending":40})),
                2 => ("colour.style.select", json!({"paletteId":pid,"styleId":p["styles"][1]["id"]})),
                3 => ("colour.palette.rename", json!({"paletteId":pid,"name":"Renamed"})),
                4 => ("colour.swatch.create", json!({"paletteId":pid})),
                5 => ("colour.swatch.delete", json!({"colourId":c})),
                6 => ("colour.palette.delete", json!({"paletteId":pid,"confirm":true})),
                _ => {
                    let e = batch(
                        &h,
                        json!([
                            {"id":"colour.swatch.set","params":{"colourId":c,"rgba":"#20A040FF"}},
                            {"id":"colour.palette.rename","params":{"paletteId":pid,"name":"Batch"}},
                            {"id":"colour.swatch.delete","params":{"colourId":p["swatches"][1]["colourId"]}}
                        ]),
                    );
                    assert!(e.is_ok(), "{e:?}");
                    return;
                }
            };
            ok(&h, cmd, args);
        });
        let u = events(&h, || {
            ok(&h, "edit.undo", json!({}));
        });
        let r = events(&h, || {
            ok(&h, "edit.redo", json!({}));
        });
        assert!(!event_keys(&f, false).is_empty(), "kind {kind}");
        assert_eq!(event_keys(&u, true), event_keys(&f, false), "undo kind {kind}");
        assert_eq!(event_keys(&r, false), event_keys(&f, false), "redo kind {kind}");
        if kind == 2 {
            assert_eq!(u.iter().find(|(n, _)| n == "colour.sceneStyle.changed").unwrap().1["styleId"], before_style);
            assert_eq!(
                r.iter().find(|(n, _)| n == "colour.sceneStyle.changed").unwrap().1["styleId"],
                p["styles"][1]["id"]
            );
        }
    }
    let h = fixture();
    ok(&h, "draw.stroke.add", json!({"kind":"pencil","layer":"new","points":[{"x":300,"y":300},{"x":350,"y":350}]}));
    let e = events(&h, || {
        ok(&h, "edit.undo", json!({}));
    });
    assert!(!e.iter().any(|(n, _)| n.starts_with("colour.")), "{e:?}");
}
#[test]
fn case03_successors() {
    for (removed, selected, want) in
        [(vec![0, 2], 2, Some(3)), (vec![2, 3], 2, Some(4)), (vec![3, 4], 4, Some(2)), (vec![0, 1, 2, 3, 4], 2, None)]
    {
        let h = fixture();
        let p = palette(&h, 5);
        let c = ids(&p);
        ok(&h, "colour.current.set", json!({"colourId":c[selected]}));
        let steps: Vec<_> =
            removed.iter().map(|i| json!({"id":"colour.swatch.delete","params":{"colourId":c[*i]}})).collect();
        let e = batch(&h, json!(steps));
        assert!(e.is_ok(), "{e:?}");
        assert_eq!(current(&h)["colourId"], want.map_or(Value::Null, |i| c[i].clone()));
        ok(&h, "edit.undo", json!({}));
        println!("case03 undo {removed:?}: {}", current(&h));
    }
    let h = fixture();
    // Delete both fixture palettes so P is first visible, leaving Q as the guard.
    let p = palette(&h, 3);
    let q = palette(&h, 2);
    for id in [MAIN, "palette:\"Effects\""] {
        ok(&h, "colour.palette.delete", json!({"paletteId":id,"confirm":true}));
    }
    ok(&h, "colour.current.set", json!({"colourId":q["swatches"][1]["colourId"]}));
    ok(&h, "colour.palette.delete", json!({"paletteId":q["id"],"confirm":true}));
    assert_eq!(current(&h)["colourId"], p["swatches"][0]["colourId"]);
    ok(&h, "edit.undo", json!({}));
    println!("case03 palette undo: {}", current(&h));
}
#[test]
fn case04_palette_order_and_noops() {
    let h = fixture();
    let p = palette(&h, 7);
    for field in ["swatches", "styles"] {
        let before = pal(&h, &p["id"]);
        let mut changed = before.clone();
        changed[field].as_array_mut().unwrap().reverse();
        let pos = hist(&h)["position"].as_u64().unwrap();
        let ev = events(&h, || {
            ok(&h, "colour.palette.set", json!({"paletteId":p["id"],"palette":changed,"mode":"replace"}));
        });
        let mut got = pal(&h, &p["id"]);
        strip(&mut got);
        strip(&mut changed);
        assert_eq!(got[field], changed[field]);
        assert_eq!(hist(&h)["position"], pos + 1);
        assert_eq!(ev.iter().filter(|(n, _)| n == "colour.palette.changed").count(), 1);
        ok(&h, "edit.undo", json!({}));
        let mut got = pal(&h, &p["id"]);
        let mut before = before;
        strip(&mut got);
        strip(&mut before);
        assert_eq!(got[field], before[field]);
    }
    for mode in ["merge", "replace"] {
        let before = pal(&h, &p["id"]);
        let mut input = before.clone();
        if mode == "merge" {
            input["swatches"].as_array_mut().unwrap().reverse();
        }
        let hs = hist(&h);
        let rx = h.subscribe();
        ok(&h, "colour.palette.set", json!({"paletteId":p["id"],"palette":input,"mode":mode}));
        assert_eq!(pal(&h, &p["id"]), before);
        assert_eq!(hist(&h), hs);
        assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
    }
}
#[test]
fn case05_duplicate_first_style() {
    let h = fixture();
    let p = palette(&h, 2);
    ok(&h, "colour.style.select", json!({"paletteId":p["id"],"styleId":p["styles"][1]["id"]}));
    let r = ok(&h, "colour.palette.duplicate", json!({"paletteId":p["id"]}));
    let copy = pal(&h, &r["paletteId"]);
    for m in state(&h)["maps"].as_array().unwrap() {
        assert_eq!(m["styles"][copy["id"].as_str().unwrap()], copy["styles"][0]["id"]);
    }
}
#[test]
fn case06_replace_locked_report() {
    let h = fixture();
    let p = palette(&h, 2);
    let a = &p["swatches"][0]["colourId"];
    let b = &p["swatches"][1]["colourId"];
    let mut drawings = vec![];
    for _ in 0..2 {
        let el = ok(&h, "element.create", json!({"type":"drawing"}))["elementIds"][0].clone();
        ok(&h, "app.context.set", json!({"elementId":el,"frame":1}));
        let r = ok(&h, "draw.rectangle.add", json!({"from":{"x":300,"y":300},"to":{"x":400,"y":360},"layer":"new"}));
        ok(&h, "colour.paint.apply", json!({"objectIds":r["zoneIds"],"colourId":a}));
        drawings.push(ok(&h, "draw.drawing.get", json!({}))["drawingId"].clone());
    }
    ok(&h, "draw.lock.set", json!({"drawingId":drawings[1],"locked":true}));
    let mut before: Vec<_> = drawings.iter().map(|d| object(&h, d)).collect();
    for v in &mut before {
        strip(v);
    }
    let e = call(&h, "colour.swatch.delete", json!({"colourId":a,"replaceWith":b}));
    assert!(e.is_ok(), "{e:?}");
    let skip = e.warnings.iter().find(|w| w.code == "colour.recolourSkipped").unwrap();
    assert!(skip.object_ids.contains(&drawings[1].as_str().unwrap().to_owned()));
    assert!(skip.message.to_lowercase().contains("locked"), "{skip:?}");
    let uses = ok(&h, "colour.usage.list", json!({"includePens":false}));
    for (d, c) in [(&drawings[0], b), (&drawings[1], a)] {
        assert!(uses["uses"].as_array().unwrap().iter().any(|u| u["drawingId"] == *d && u["colourId"] == *c), "{uses}");
    }
    ok(&h, "edit.undo", json!({}));
    for (d, expect) in drawings.iter().zip(before) {
        let mut got = object(&h, d);
        strip(&mut got);
        assert_eq!(got, expect);
    }
}
#[test]
fn case07_rounding_and_signed_zero() {
    for (from, to, want) in [("#000000FF", "#010000FF", "#000000FF"), ("#010000FF", "#000000FF", "#010000FF")] {
        let h = fixture();
        let p = palette(&h, 1);
        let c = &p["swatches"][0]["colourId"];
        ok(&h, "colour.swatch.set", json!({"colourId":c,"styleId":"all","rgba":from}));
        ok(&h, "colour.tintBlend.apply", json!({"paletteId":p["id"],"colour":to,"blending":49.99999}));
        assert_eq!(ok(&h, "colour.swatch.get", json!({"colourId":c}))["resolved"]["rgba"], want);
    }
    let h = fixture();
    let p = palette(&h, 1);
    let c = &p["swatches"][0]["colourId"];
    ok(
        &h,
        "colour.swatch.set",
        json!({"colourId":c,"kind":"linearGradient","stops":[{"position":0.0,"rgba":"#FF0000FF"},{"position":-0.0,"rgba":"#0000FFFF"},{"position":1.0,"rgba":"#FFFFFFFF"}]}),
    );
    let v = ok(&h, "colour.swatch.get", json!({"colourId":c}));
    let colours: Vec<_> = v["resolved"]["stops"].as_array().unwrap().iter().map(|s| s["rgba"].clone()).collect();
    assert_eq!(colours, json!(["#FF0000FF", "#0000FFFF", "#FFFFFFFF"]).as_array().unwrap().clone());
    ok(&h, "colour.swatch.set", json!({"colourId":c,"kind":"solid"}));
    assert_eq!(ok(&h, "colour.swatch.get", json!({"colourId":c}))["resolved"]["rgba"], "#FF0000FF");
}
#[test]
fn case09_availability_codes() {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let p = parts.palettes.iter_mut().find(|p| p.name() == "Effects").unwrap();
    let mut v = tt_model::object::to_json(p).unwrap();
    v["hidden"] = json!(true);
    *p = tt_model::object::from_json(&v).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::document::Document::from_parts(parts).unwrap(), None, false).is_ok());
    let p = pal(&h, &json!("palette:\"Effects\""));
    for unknown in [false, true] {
        let pid = if unknown { json!("missing_palette") } else { p["id"].clone() };
        let cid = if unknown { json!("missing_colour") } else { p["swatches"][0]["colourId"].clone() };
        let sid = if unknown { json!("missing_style") } else { p["styles"][0]["id"].clone() };
        for (cmd, args) in [
            ("colour.swatch.set", json!({"colourId":cid,"name":"X"})),
            ("colour.swatch.delete", json!({"colourId":cid})),
            ("colour.swatch.move", json!({"colourId":cid,"index":0})),
            ("colour.editor.open", json!({"colourId":cid})),
            ("colour.tintOffset.apply", json!({"paletteId":pid,"red":10})),
            ("colour.tintBlend.apply", json!({"paletteId":pid,"colour":"#000000FF","blending":50})),
            ("colour.style.rename", json!({"paletteId":pid,"styleId":sid,"name":"X"})),
            ("colour.palette.rename", json!({"paletteId":pid,"name":"X"})),
        ] {
            let a = h.availability(vec![(cmd.to_owned(), args.as_object().unwrap().clone())]).unwrap().remove(0);
            let e = call(&h, cmd, args);
            let error = e.error.unwrap();
            assert!(!a.enabled);
            assert_eq!(a.reason.as_deref(), Some(error.message.as_str()), "{cmd}");
            assert_eq!(error.code, if unknown { "colour.notFound" } else { "colour.paletteHidden" });
        }
    }
}

const MAIN: &str = "palette:\"Main\"";
fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    ok(&h, "app.context.set", json!({"elementId":"scene:\"Intro\"/element:\"Bob\"","frame":1}));
    h
}
fn call(h: &ExecutorHandle, c: &str, p: Value) -> tt_executor::Envelope {
    let t = Instant::now();
    let e = h.invoke(Invocation::user(c, p));
    assert!(t.elapsed() < Duration::from_secs(60), "hang: {c}");
    e
}
fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let e = call(h, c, p);
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
fn pal(h: &ExecutorHandle, p: &Value) -> Value {
    ok(h, "colour.palette.get", json!({"paletteId":p}))
}
fn hist(h: &ExecutorHandle) -> Value {
    ok(h, "edit.history.get", json!({"limit":1000}))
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
fn state(h: &ExecutorHandle) -> Value {
    let l = ok(h, "colour.palette.list", json!({"includeHidden":true}));
    let ps: Vec<_> = l["palettes"].as_array().unwrap().iter().map(|p| pal(h, &p["id"])).collect();
    let scenes = ok(h, "doc.object.find", json!({"type":"scene","limit":100}));
    let maps: Vec<_> = scenes["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| ok(h, "colour.sceneStyles.get", json!({"sceneId":s["id"]})))
        .collect();
    let mut v = json!({"palettes":ps,"maps":maps});
    strip(&mut v);
    v
}
fn current(h: &ExecutorHandle) -> Value {
    let c = ok(h, "colour.current.get", json!({}));
    let l = ok(h, "colour.palette.list", json!({}));
    assert_eq!(c["paletteId"], l["currentPaletteId"]);
    let s = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
    assert_eq!(c["colourId"], s["currentColour"]);
    c
}

fn invariants(h: &ExecutorHandle, step: usize) {
    let s = state(h);
    let ps = s["palettes"].as_array().unwrap();
    assert!(ps.iter().any(|p| p["hidden"] != true), "seed 0xC71A step {step}");
    let mut names = BTreeSet::new();
    let mut colours = BTreeSet::new();
    for p in ps {
        assert!(names.insert(p["name"].as_str().unwrap().trim()));
        let styles = p["styles"].as_array().unwrap();
        assert!(!styles.is_empty());
        let mut ns = BTreeSet::new();
        for st in styles {
            assert!(ns.insert(st["name"].as_str().unwrap()));
        }
        for sw in p["swatches"].as_array().unwrap() {
            assert!(colours.insert(sw["colourId"].to_string()));
            assert_eq!(sw["values"].as_object().unwrap().len(), styles.len());
            for st in styles {
                let v = &sw["values"][st["id"].as_str().unwrap()];
                match sw["kind"].as_str().unwrap() {
                    "solid" => assert!(v["rgba"].as_str().is_some_and(|s| s.len() == 9)),
                    "texture" => assert!(v["image"].is_string()),
                    _ => {
                        let stops = v["stops"].as_array().unwrap();
                        assert!(stops.len() >= 2);
                        let mut last = 0.0;
                        for stop in stops {
                            let pos = stop["position"].as_f64().unwrap();
                            assert!((last..=1.0).contains(&pos));
                            last = pos;
                        }
                    }
                }
            }
        }
    }
    for m in s["maps"].as_array().unwrap() {
        assert_eq!(m["styles"].as_object().unwrap().len(), ps.len());
        for p in ps {
            assert!(
                p["styles"].as_array().unwrap().iter().any(|st| st["id"] == m["styles"][p["id"].as_str().unwrap()])
            );
        }
    }
    let c = current(h);
    if !c["colourId"].is_null() {
        let p = ps.iter().find(|p| p["id"] == c["paletteId"]).unwrap();
        assert!(p["swatches"].as_array().unwrap().iter().any(|s| s["colourId"] == c["colourId"]));
    }
}
#[test]
fn case10_seeded_walk_600() {
    let h = fixture();
    for x in [300, 500, 700] {
        let z = ok(&h, "draw.rectangle.add", json!({"from":{"x":x,"y":300},"to":{"x":x+100,"y":360},"layer":"new"}));
        ok(
            &h,
            "colour.paint.apply",
            json!({"objectIds":z["zoneIds"],"colourId":pal(&h,&json!(MAIN))["swatches"][0]["colourId"]}),
        );
    }
    let start = state(&h);
    let start_pos = hist(&h)["position"].as_u64().unwrap();
    let mut seed = 0xA27Cu64;
    for i in 0..600 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let s = state(&h);
        let ps = s["palettes"].as_array().unwrap();
        let p = &ps[(seed >> 32) as usize % ps.len()];
        let pid = &p["id"];
        let styles = p["styles"].as_array().unwrap();
        let st = &styles[(seed >> 40) as usize % styles.len()]["id"];
        let sw = p["swatches"].as_array().unwrap();
        let col = sw.first().map_or(Value::Null, |s| s["colourId"].clone());
        let (cmd, args) = match i % 19 {
            0 => ("colour.palette.create", json!({"name":format!("Walk {i}")})),
            1 => ("colour.palette.duplicate", json!({"paletteId":pid})),
            2 => ("colour.palette.rename", json!({"paletteId":pid,"name":format!("Rename {i}")})),
            3 => ("colour.palette.delete", json!({"paletteId":pid,"confirm":true})),
            4 => ("colour.style.duplicate", json!({"paletteId":pid,"styleId":st})),
            5 => ("colour.style.rename", json!({"paletteId":pid,"styleId":st,"name":format!("Style {i}")})),
            6 => ("colour.style.delete", json!({"paletteId":pid,"styleId":st})),
            7 => ("colour.style.select", json!({"paletteId":pid,"styleId":st})),
            8 => ("colour.swatch.create", json!({"paletteId":pid,"value":{"rgba":"#315579AD"}})),
            9 => ("colour.swatch.set", json!({"colourId":col,"name":format!("Swatch {i}")})),
            10 => ("colour.swatch.delete", json!({"colourId":col})),
            11 => ("colour.swatch.move", json!({"colourId":col,"index":sw.len().saturating_sub(1)})),
            12 => ("colour.tintOffset.apply", json!({"paletteId":pid,"red":31,"alpha":-17})),
            13 => ("colour.tintBlend.apply", json!({"paletteId":pid,"colour":"#6284A6C8","blending":25})),
            14 => ("colour.current.set", json!({"colourId":col})),
            15 => ("colour.palette.select", json!({"paletteId":pid})),
            16 => ("edit.undo", json!({})),
            17 => ("edit.redo", json!({})),
            _ => {
                let mut changed = p.clone();
                changed["swatches"].as_array_mut().unwrap().retain(|s| s["colourId"] != col);
                ("colour.palette.set", json!({"paletteId":pid,"mode":"replace","palette":changed}))
            }
        };
        let earlier = current(&h);
        let e = call(&h, cmd, args);
        if e.is_ok() && matches!(cmd, "colour.swatch.delete" | "colour.palette.delete" | "colour.palette.set") {
            check_successor(&h, &s, &earlier);
        }
        if let Some(err) = e.error {
            assert!(
                err.code.starts_with("colour.")
                    || err.code.starts_with("arg.")
                    || err.code.starts_with("edit.")
                    || err.code == "ref.notFound",
                "seed 0xA27C step {i}: {err:?}"
            );
        }
        invariants(&h, i);
        let missing = ok(&h, "colour.missing.list", json!({}));
        for m in missing["missing"].as_array().unwrap() {
            assert_eq!(m["recoverable"], true, "seed 0xA27C step {i}: {m}");
            for d in m["drawingIds"].as_array().unwrap() {
                assert!(
                    object(&h, d)["colourRecovery"].as_array().unwrap().iter().any(|r| r["colourId"] == m["colourId"]),
                    "seed 0xA27C step {i}: {d} lacks its own copy of {}",
                    m["colourId"]
                );
            }
        }
    }
    let end = state(&h);
    let pos = hist(&h)["position"].as_u64().unwrap();
    for _ in 0..pos - start_pos {
        ok(&h, "edit.undo", json!({}));
    }
    assert_eq!(state(&h), start, "seed 0xA27C undo");
    for _ in 0..pos - start_pos {
        ok(&h, "edit.redo", json!({}));
    }
    assert_eq!(state(&h), end, "seed 0xA27C redo");
}
