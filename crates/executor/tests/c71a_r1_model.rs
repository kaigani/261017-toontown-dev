#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

const MAIN: &str = "palette:\"Main\"";
fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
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
fn refusal(h: &ExecutorHandle, c: &str, p: Value, code: &str) {
    let before = (state(h), hist(h));
    let rx = h.subscribe();
    let e = call(h, c, p);
    assert!((state(h), hist(h)) == before, "{c} unexpectedly mutated the document or history: {e:?}");
    assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
    assert_eq!(e.error.as_ref().map(|e| e.code.as_str()), Some(code), "{c}: {e:?}");
}
fn action(h: &ExecutorHandle, c: &str, p: Value, label: &str, event: &str, change: &str) -> Value {
    let n = hist(h)["position"].as_u64().unwrap();
    let rx = h.subscribe();
    let r = ok(h, c, p);
    let hs = hist(h);
    assert_eq!(hs["position"], n + 1, "{c}");
    assert_eq!(hs["entries"].as_array().unwrap().last().unwrap()["label"], label, "{c}");
    let ev: Vec<_> = rx.try_iter().filter(|e| e.name == event).collect();
    assert_eq!(ev.len(), 1, "{c}: {ev:?}");
    if !change.is_empty() {
        assert_eq!(ev[0].payload["change"], change);
    }
    for k in ["paletteId", "colourId", "styleId"] {
        if let Some(v) = r.get(k)
            && let Some(e) = ev[0].payload.get(k)
        {
            assert_eq!(v, e);
        }
    }
    r
}
fn current(h: &ExecutorHandle) -> Value {
    let c = ok(h, "colour.current.get", json!({}));
    let l = ok(h, "colour.palette.list", json!({}));
    assert_eq!(c["paletteId"], l["currentPaletteId"]);
    let s = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
    assert_eq!(c["colourId"], s["currentColour"]);
    c
}

#[test]
fn case01_new_palette() {
    let h = fixture();
    let old = state(&h);
    assert!(old["maps"].as_array().unwrap().len() >= 2);
    let r = action(
        &h,
        "colour.palette.create",
        json!({"name":"Review"}),
        "Add Palette",
        "colour.palette.changed",
        "created",
    );
    let p = pal(&h, &r["paletteId"]);
    assert_eq!(p["styles"][0]["name"], "Default");
    assert_eq!(p["styles"].as_array().unwrap().len(), 1);
    assert_eq!(p["swatches"].as_array().unwrap().len(), 1);
    assert_eq!(p["swatches"][0]["name"], "New 1");
    assert_eq!(p["swatches"][0]["values"][p["styles"][0]["id"].as_str().unwrap()]["rgba"], "#000000FF");
    assert_eq!(current(&h)["paletteId"], p["id"]);
    let s = state(&h);
    assert_eq!(s["palettes"].as_array().unwrap().last().unwrap()["id"], p["id"]);
    for m in s["maps"].as_array().unwrap() {
        assert_eq!(m["styles"][p["id"].as_str().unwrap()], p["styles"][0]["id"]);
    }
    refusal(&h, "colour.palette.create", json!({"name":"Review"}), "colour.nameExists");
    refusal(&h, "colour.palette.create", json!({"name":"   "}), "colour.nameEmpty");
}
#[test]
fn case02_duplicate_palette() {
    let h = fixture();
    let source = pal(&h, &json!(MAIN));
    let old_ids: BTreeSet<_> = state(&h)["palettes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| {
            std::iter::once(p["id"].clone())
                .chain(p["styles"].as_array().unwrap().iter().map(|s| s["id"].clone()))
                .chain(p["swatches"].as_array().unwrap().iter().map(|s| s["colourId"].clone()))
        })
        .map(|v| v.to_string())
        .collect();
    let mut fresh = BTreeSet::new();
    for name in ["Main 2", "Main 3"] {
        let r = action(
            &h,
            "colour.palette.duplicate",
            json!({"paletteId":MAIN}),
            "Duplicate Palette",
            "colour.palette.changed",
            "created",
        );
        let p = pal(&h, &r["paletteId"]);
        assert_eq!(p["name"], name);
        assert_eq!(current(&h)["paletteId"], p["id"]);
        let pairs = std::iter::once((&source["id"], &p["id"]))
            .chain(
                source["styles"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(p["styles"].as_array().unwrap())
                    .map(|(a, b)| (&a["id"], &b["id"])),
            )
            .chain(
                source["swatches"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(p["swatches"].as_array().unwrap())
                    .map(|(a, b)| (&a["colourId"], &b["colourId"])),
            );
        for (a, b) in pairs {
            assert!(!old_ids.contains(&b.to_string()));
            assert!(fresh.insert(b.to_string()));
            assert_eq!(r["idMap"][a.as_str().unwrap()], *b);
        }
        for (a, b) in source["swatches"].as_array().unwrap().iter().zip(p["swatches"].as_array().unwrap()) {
            for k in ["name", "kind", "deformable"] {
                assert_eq!(a[k], b[k]);
            }
            for (sa, sb) in source["styles"].as_array().unwrap().iter().zip(p["styles"].as_array().unwrap()) {
                assert_eq!(sa["name"], sb["name"]);
                assert_eq!(a["values"][sa["id"].as_str().unwrap()], b["values"][sb["id"].as_str().unwrap()]);
            }
        }
        assert_eq!(state(&h)["palettes"][1]["id"], p["id"]);
    }
}
#[test]
fn case03_delete_palette_undo() {
    let h = fixture();
    ok(&h, "colour.palette.create", json!({"name":"Third"}));
    let p = pal(&h, &json!("palette:\"Effects\""));
    let pid = &p["id"];
    let extra = ok(&h, "colour.style.duplicate", json!({"paletteId":pid,"selectForScene":false}))["styleId"].clone();
    let scenes = ok(&h, "doc.object.find", json!({"type":"scene","limit":100}));
    for (i, scene) in scenes["items"].as_array().unwrap().iter().enumerate() {
        ok(
            &h,
            "colour.style.select",
            json!({"paletteId":pid,"sceneId":scene["id"],"styleId":if i%2==0{&p["styles"][0]["id"]}else{&extra}}),
        );
    }
    let before = state(&h);
    let rx = h.subscribe();
    let hs = hist(&h);
    let e = call(&h, "colour.palette.delete", json!({"paletteId":pid}));
    assert_eq!(e.status, tt_executor::Status::NeedsConfirmation, "{e:?}");
    assert_eq!(e.result.unwrap()["code"], "colour.needsConfirmation");
    assert_eq!(state(&h), before);
    assert_eq!(hist(&h), hs);
    assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
    action(
        &h,
        "colour.palette.delete",
        json!({"paletteId":pid,"confirm":true}),
        "Remove Palette",
        "colour.palette.changed",
        "deleted",
    );
    ok(&h, "edit.undo", json!({}));
    assert_eq!(state(&h), before);
    for p in before["palettes"].as_array().unwrap().iter().filter(|p| p["id"] != *pid) {
        ok(&h, "colour.palette.delete", json!({"paletteId":p["id"],"confirm":true}));
    }
    refusal(&h, "colour.palette.delete", json!({"paletteId":pid,"confirm":true}), "colour.lastPalette");
}
#[test]
fn case04_styles() {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    let pid = &p["id"];
    let source = &p["styles"][0]["id"];
    let a = action(
        &h,
        "colour.style.duplicate",
        json!({"paletteId":pid,"styleId":source,"selectForScene":true}),
        "Duplicate Style",
        "colour.style.changed",
        "created",
    );
    assert_eq!(a["name"], "Style 1");
    action(
        &h,
        "colour.style.rename",
        json!({"paletteId":pid,"styleId":a["styleId"],"name":"Style 3"}),
        "Rename Style",
        "colour.style.changed",
        "renamed",
    );
    let before = state(&h);
    let b = action(
        &h,
        "colour.style.duplicate",
        json!({"paletteId":pid,"styleId":source,"selectForScene":true}),
        "Duplicate Style",
        "colour.style.changed",
        "created",
    );
    assert_eq!(b["name"], "Style 1");
    let after = pal(&h, pid);
    assert_eq!(after["styles"][1]["id"], b["styleId"]);
    for (x, y) in p["swatches"].as_array().unwrap().iter().zip(after["swatches"].as_array().unwrap()) {
        assert_eq!(x["colourId"], y["colourId"]);
        assert_eq!(x["values"][source.as_str().unwrap()], y["values"][b["styleId"].as_str().unwrap()]);
    }
    let all = state(&h);
    for (i, m) in all["maps"].as_array().unwrap().iter().enumerate() {
        if m["sceneId"] != ok(&h, "colour.sceneStyles.get", json!({}))["sceneId"] {
            assert_eq!(*m, before["maps"][i]);
        }
    }
    let saved = state(&h);
    action(
        &h,
        "colour.style.delete",
        json!({"paletteId":pid,"styleId":b["styleId"]}),
        "Delete Style",
        "colour.style.changed",
        "deleted",
    );
    for s in pal(&h, pid)["swatches"].as_array().unwrap() {
        assert!(s["values"].get(b["styleId"].as_str().unwrap()).is_none());
    }
    assert_eq!(ok(&h, "colour.sceneStyles.get", json!({}))["styles"][pid.as_str().unwrap()], *source);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(state(&h), saved);
    action(
        &h,
        "colour.style.select",
        json!({"paletteId":pid,"styleId":source}),
        "Style Change",
        "colour.sceneStyle.changed",
        "",
    );
    let effects = pal(&h, &json!("palette:\"Effects\""));
    refusal(
        &h,
        "colour.style.delete",
        json!({"paletteId":effects["id"],"styleId":effects["styles"][0]["id"]}),
        "colour.lastStyle",
    );
}
#[test]
fn case05_add_colour() {
    for (name, want) in [("Skin", None), ("Sky", None), ("Fabric", Some("#000000FF"))] {
        let h = fixture();
        let p = pal(&h, &json!(MAIN));
        let s = p["swatches"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap();
        ok(&h, "colour.current.set", json!({"colourId":s["colourId"]}));
        let c = current(&h);
        let v = &s["values"][c["styleId"].as_str().unwrap()];
        let expected = want.map_or_else(
            || if name == "Sky" { v["stops"][0]["rgba"].clone() } else { v["rgba"].clone() },
            |s| json!(s),
        );
        let r = action(
            &h,
            "colour.swatch.create",
            json!({"paletteId":p["id"]}),
            "Add Colour",
            "colour.swatch.changed",
            "created",
        );
        let a = pal(&h, &p["id"]);
        let idx = p["swatches"].as_array().unwrap().iter().position(|s| s["name"] == name).unwrap() + 1;
        assert_eq!(a["swatches"][idx]["colourId"], r["colourId"]);
        assert_eq!(a["swatches"][idx]["name"], "New 1");
        for v in a["swatches"][idx]["values"].as_object().unwrap().values() {
            assert_eq!(v["rgba"], expected);
        }
        assert_eq!(current(&h)["colourId"], r["colourId"]);
    }
    let h = fixture();
    let p = ok(&h, "colour.palette.create", json!({"swatches":[]}))["paletteId"].clone();
    let r = ok(&h, "colour.swatch.create", json!({"paletteId":p}));
    let s = pal(&h, &p);
    assert_eq!(s["swatches"][0]["colourId"], r["colourId"]);
    assert_eq!(s["swatches"][0]["values"].as_object().unwrap().values().next().unwrap()["rgba"], "#000000FF");
}
#[test]
fn case06_edit_and_convert() {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    let s = &p["swatches"][0];
    let id = &s["colourId"];
    let active = current(&h)["styleId"].clone();
    action(
        &h,
        "colour.swatch.set",
        json!({"colourId":id,"rgba":"#193B5D7F"}),
        "Edit Colour",
        "colour.swatch.changed",
        "edited",
    );
    let a = pal(&h, &p["id"]);
    for st in p["styles"].as_array().unwrap() {
        let k = st["id"].as_str().unwrap();
        if st["id"] == active {
            assert_eq!(a["swatches"][0]["values"][k]["rgba"], "#193B5D7F");
        } else {
            assert_eq!(a["swatches"][0]["values"][k], s["values"][k]);
        }
    }
    ok(&h, "colour.swatch.set", json!({"colourId":id,"kind":"linearGradient","name":"Renamed"}));
    let b = pal(&h, &p["id"]);
    for st in p["styles"].as_array().unwrap() {
        let k = st["id"].as_str().unwrap();
        assert_eq!(
            b["swatches"][0]["values"][k]["stops"],
            json!([{"position":0.0,"rgba":a["swatches"][0]["values"][k]["rgba"]},{"position":1.0,"rgba":a["swatches"][0]["values"][k]["rgba"]}])
        );
    }
    ok(&h, "colour.swatch.set", json!({"colourId":id,"kind":"solid"}));
    assert_eq!(pal(&h, &p["id"])["swatches"][0]["values"], a["swatches"][0]["values"]);
    ok(&h, "colour.swatch.set", json!({"colourId":id,"styleId":"all","rgba":"#12345678"}));
    for v in pal(&h, &p["id"])["swatches"][0]["values"].as_object().unwrap().values() {
        assert_eq!(v["rgba"], "#12345678");
    }
    refusal(
        &h,
        "colour.swatch.set",
        json!({"colourId":p["swatches"][3]["colourId"],"kind":"solid"}),
        "colour.kindChangeNotAllowed",
    );
}
#[test]
fn case06_solid_cannot_become_texture() {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    refusal(
        &h,
        "colour.swatch.set",
        json!({"colourId":p["swatches"][0]["colourId"],"kind":"texture"}),
        "colour.kindChangeNotAllowed",
    );
}
fn invalid_value_route(route: usize, kind: &str, value: Value) {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    let i = if kind == "solid" { 0 } else { 1 };
    match route {
        0 => refusal(
            &h,
            "colour.swatch.create",
            json!({"paletteId":p["id"],"kind":kind,"value":value}),
            "colour.invalidValue",
        ),
        1 => {
            let mut args = json!({"colourId":p["swatches"][i]["colourId"]});
            args.as_object_mut().unwrap().extend(value.as_object().unwrap().clone());
            refusal(&h, "colour.swatch.set", args, "colour.invalidValue");
        }
        _ => {
            let mut bad = p.clone();
            for v in bad["swatches"][i]["values"].as_object_mut().unwrap().values_mut() {
                *v = value.clone();
            }
            refusal(
                &h,
                "colour.palette.set",
                json!({"paletteId":p["id"],"palette":bad,"mode":"replace"}),
                "colour.invalidValue",
            );
        }
    }
}
macro_rules! invalid_tests {
    ($a:ident,$b:ident,$c:ident,$kind:expr,$v:expr) => {
        #[test]
        fn $a() {
            invalid_value_route(0, $kind, $v);
        }
        #[test]
        fn $b() {
            invalid_value_route(1, $kind, $v);
        }
        #[test]
        fn $c() {
            invalid_value_route(2, $kind, $v);
        }
    };
}
invalid_tests!(
    case07_shape_create,
    case07_shape_set,
    case07_shape_palette,
    "solid",
    json!({"stops":[{"position":0,"rgba":"#000000FF"},{"position":1,"rgba":"#FFFFFFFF"}]})
);
invalid_tests!(
    case07_one_stop_create,
    case07_one_stop_set,
    case07_one_stop_palette,
    "linearGradient",
    json!({"stops":[{"position":0,"rgba":"#000000FF"}]})
);
invalid_tests!(
    case07_position_create,
    case07_position_set,
    case07_position_palette,
    "linearGradient",
    json!({"stops":[{"position":2,"rgba":"#000000FF"},{"position":1,"rgba":"#FFFFFFFF"}]})
);
// Ruling G-18 item 2 (authorised edit): `rgba` of colour.swatch.set is an argument spec A types as a colour, so the
// argument layer refuses it with arg.invalid; create and palette keep the colour.invalidValue route.
#[test]
fn case07_rgba_create() {
    invalid_value_route(0, "solid", json!({"rgba":"#GG000000"}));
}
#[test]
fn case07_rgba_set() {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    refusal(
        &h,
        "colour.swatch.set",
        json!({"colourId":p["swatches"][0]["colourId"],"rgba":"#GG000000"}),
        "arg.invalid",
    );
}
#[test]
fn case07_rgba_palette() {
    invalid_value_route(2, "solid", json!({"rgba":"#GG000000"}));
}
fn missing_style(route: usize) {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    let values = json!({p["styles"][0]["id"].as_str().unwrap():{"rgba":"#123456FF"}});
    match route {
        0 => refusal(&h, "colour.swatch.create", json!({"paletteId":p["id"],"values":values}), "colour.invalidValue"),
        // Ruling G-18 item 4 (authorised edit): only the named style changes.
        1 => {
            ok(&h, "colour.swatch.set", json!({"colourId":p["swatches"][0]["colourId"],"values":values}));
            let after = pal(&h, &p["id"]);
            let (day, night) = (p["styles"][0]["id"].as_str().unwrap(), p["styles"][1]["id"].as_str().unwrap());
            assert_eq!(after["swatches"][0]["values"][day], json!({"rgba":"#123456FF"}));
            assert_eq!(after["swatches"][0]["values"][night], p["swatches"][0]["values"][night]);
        }
        _ => {
            let mut bad = p.clone();
            bad["swatches"][0]["values"] = values;
            refusal(&h, "colour.palette.set", json!({"paletteId":p["id"],"palette":bad}), "colour.invalidValue");
        }
    }
}
#[test]
fn case07_missing_style_create() {
    missing_style(0);
}
#[test]
fn case07_missing_style_set() {
    missing_style(1);
}
#[test]
fn case07_missing_style_palette() {
    missing_style(2);
}
#[test]
fn case07_sorted_stops() {
    let h = fixture();
    let p = pal(&h, &json!(MAIN));
    ok(
        &h,
        "colour.swatch.set",
        json!({"colourId":p["swatches"][1]["colourId"],"stops":[{"position":1,"rgba":"#FFFFFFFF"},{"position":0,"rgba":"#000000FF"}]}),
    );
    assert_eq!(
        pal(&h, &p["id"])["swatches"][1]["values"][current(&h)["styleId"].as_str().unwrap()]["stops"][0]["position"],
        0.0
    );
}
#[test]
fn case08_09_delete_current_and_empty() {
    let h = fixture();
    let id = ok(&h, "colour.palette.create", json!({"swatches":[{"name":"New 1"},{"name":"New 3"},{"name":"Other"}]}))
        ["paletteId"]
        .clone();
    let p = pal(&h, &id);
    ok(&h, "colour.current.set", json!({"colourId":p["swatches"][0]["colourId"]}));
    let added = ok(&h, "colour.swatch.create", json!({"paletteId":id}));
    assert_eq!(pal(&h, &id)["swatches"][1]["name"], "New 2");
    ok(&h, "edit.undo", json!({}));
    assert!(!added["colourId"].is_null());
    for (index, next) in [(0, Some(1)), (2, Some(1)), (1, None)] {
        ok(&h, "colour.current.set", json!({"colourId":p["swatches"][index]["colourId"]}));
        action(
            &h,
            "colour.swatch.delete",
            json!({"colourId":p["swatches"][index]["colourId"]}),
            "Remove Colour",
            "colour.swatch.changed",
            "deleted",
        );
        assert_eq!(current(&h)["colourId"], next.map_or(Value::Null, |i| p["swatches"][i]["colourId"].clone()));
    }
    assert!(pal(&h, &id)["swatches"].as_array().unwrap().is_empty());
    ok(&h, "colour.palette.select", json!({"paletteId":MAIN}));
    assert_eq!(current(&h)["colourId"], pal(&h, &json!(MAIN))["swatches"][0]["colourId"]);
}
#[test]
fn case10_read_model_round_trip() {
    let h = fixture();
    let full = pal(&h, &json!(MAIN));
    let before = (state(&h), hist(&h));
    let e = call(&h, "colour.palette.set", json!({"paletteId":full["id"],"mode":"replace","palette":full}));
    // Package-relative texture paths are not guaranteed to be intake file paths.
    if let Some(err) = e.error {
        assert!(["colour.imageLoadFailed", "fs.invalidPath"].contains(&err.code.as_str()), "{err:?}");
        assert_eq!((state(&h), hist(&h)), before);
    } else {
        assert!(e.is_ok());
    }
    let mut p = pal(&h, &json!(MAIN));
    p["swatches"].as_array_mut().unwrap().retain(|s| s["kind"] != "texture");
    ok(&h, "colour.palette.set", json!({"paletteId":p["id"],"mode":"replace","palette":p}));
    p = pal(&h, &p["id"]);
    let r = ok(&h, "colour.palette.set", json!({"paletteId":p["id"],"mode":"replace","palette":p}));
    for k in ["created", "updated", "removed"] {
        assert!(r[k].as_array().unwrap().is_empty(), "{r}");
    }
    assert_eq!(pal(&h, &p["id"]), p);
    let mut changed = p.clone();
    let k = p["styles"][0]["id"].as_str().unwrap();
    changed["swatches"][0]["values"][k]["rgba"] = json!("#172B3F53");
    ok(&h, "colour.palette.set", json!({"paletteId":p["id"],"mode":"replace","palette":changed}));
    let mut a = pal(&h, &p["id"]);
    strip(&mut a);
    strip(&mut changed);
    assert_eq!(a, changed);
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
fn case11_seeded_walk_400() {
    let h = fixture();
    let start = state(&h);
    let mut seed = 0xC71Au64;
    for i in 0..400 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let s = state(&h);
        let ps = s["palettes"].as_array().unwrap();
        let p = &ps[(seed >> 32) as usize % ps.len()];
        let pid = &p["id"];
        let styles = p["styles"].as_array().unwrap();
        let st = &styles[(seed >> 40) as usize % styles.len()]["id"];
        let sw = p["swatches"].as_array().unwrap();
        let col = sw.first().map_or(Value::Null, |s| s["colourId"].clone());
        let (cmd, args) = match i % 18 {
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
            _ => ("edit.redo", json!({})),
        };
        let e = call(&h, cmd, args);
        if let Some(err) = e.error {
            assert!(
                err.code.starts_with("colour.")
                    || err.code.starts_with("arg.")
                    || err.code.starts_with("edit.")
                    || err.code == "ref.notFound",
                "seed 0xC71A step {i}: {err:?}"
            );
        }
        invariants(&h, i);
    }
    let end = state(&h);
    let pos = hist(&h)["position"].as_u64().unwrap();
    for _ in 0..pos {
        ok(&h, "edit.undo", json!({}));
    }
    assert_eq!(state(&h), start, "seed 0xC71A undo");
    for _ in 0..pos {
        ok(&h, "edit.redo", json!({}));
    }
    assert_eq!(state(&h), end, "seed 0xC71A redo");
}
#[test]
fn case12_batch_and_dry_run() {
    let h = fixture();
    let before = state(&h);
    let hs = hist(&h);
    let rx = h.subscribe();
    let e = h.invoke(tt_executor::Invocation {
        command: "colour.palette.create".into(),
        params: json!({"name":"Dry"}),
        options: tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
        origin: tt_executor::Origin::User,
    });
    assert!(e.is_ok(), "{e:?}");
    assert_eq!(state(&h), before);
    assert_eq!(hist(&h), hs);
    assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
    let req=serde_json::from_value(json!({"label":"Three colours","steps":[{"id":"colour.swatch.create","params":{"paletteId":MAIN,"value":{"rgba":"#123456FF"}}},{"id":"colour.swatch.create","params":{"paletteId":MAIN,"value":{"rgba":"#654321FF"}}},{"id":"colour.swatch.create","params":{"paletteId":MAIN,"value":{"rgba":"#112233FF"}}}]})).unwrap();
    let e = h.batch(req, tt_executor::Origin::User);
    assert!(e.is_ok(), "{e:?}");
    assert_eq!(hist(&h)["position"], hs["position"].as_u64().unwrap() + 1);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(state(&h), before);
}
#[test]
fn case12_every_action_exact_event_and_dry_run() {
    for index in 0..14 {
        let h = fixture();
        let pid=ok(&h,"colour.palette.create",json!({"name":"Contract","styles":["First","Second"],"swatches":[{"value":{"rgba":"#12345678"}},{"value":{"rgba":"#87654321"}}]}))["paletteId"].clone();
        let p = pal(&h, &pid);
        let st = &p["styles"][0]["id"];
        let second = &p["styles"][1]["id"];
        let cid = &p["swatches"][0]["colourId"];
        let mut edited = p.clone();
        edited["swatches"][0]["values"][st.as_str().unwrap()]["rgba"] = json!("#ABCDEF01");
        let (cmd, args, label, event, change) = match index {
            0 => {
                ("colour.palette.create", json!({"name":"Created"}), "Add Palette", "colour.palette.changed", "created")
            }
            1 => (
                "colour.palette.duplicate",
                json!({"paletteId":pid}),
                "Duplicate Palette",
                "colour.palette.changed",
                "created",
            ),
            2 => (
                "colour.palette.rename",
                json!({"paletteId":pid,"name":"Renamed"}),
                "Rename Palette",
                "colour.palette.changed",
                "renamed",
            ),
            3 => (
                "colour.palette.delete",
                json!({"paletteId":pid,"confirm":true}),
                "Remove Palette",
                "colour.palette.changed",
                "deleted",
            ),
            4 => (
                "colour.palette.set",
                json!({"paletteId":pid,"palette":edited,"mode":"replace"}),
                "Edit Palette",
                "colour.palette.changed",
                "edited",
            ),
            5 => (
                "colour.style.duplicate",
                json!({"paletteId":pid,"styleId":st}),
                "Duplicate Style",
                "colour.style.changed",
                "created",
            ),
            6 => (
                "colour.style.rename",
                json!({"paletteId":pid,"styleId":st,"name":"Renamed"}),
                "Rename Style",
                "colour.style.changed",
                "renamed",
            ),
            7 => (
                "colour.style.delete",
                json!({"paletteId":pid,"styleId":st}),
                "Delete Style",
                "colour.style.changed",
                "deleted",
            ),
            8 => (
                "colour.style.select",
                json!({"paletteId":pid,"styleId":second}),
                "Style Change",
                "colour.sceneStyle.changed",
                "",
            ),
            9 => (
                "colour.swatch.create",
                json!({"paletteId":pid,"value":{"rgba":"#ABCDEF01"}}),
                "Add Colour",
                "colour.swatch.changed",
                "created",
            ),
            10 => (
                "colour.swatch.set",
                json!({"colourId":cid,"rgba":"#ABCDEF01"}),
                "Edit Colour",
                "colour.swatch.changed",
                "edited",
            ),
            11 => {
                ("colour.swatch.delete", json!({"colourId":cid}), "Remove Colour", "colour.swatch.changed", "deleted")
            }
            12 => (
                "colour.swatch.move",
                json!({"colourId":cid,"index":1}),
                "Move Colour",
                "colour.swatch.changed",
                "moved",
            ),
            _ => (
                "colour.swatch.set",
                json!({"colourId":cid,"deformable":true}),
                "Change Deformable Attribute",
                "colour.swatch.changed",
                "edited",
            ),
        };
        let before = (state(&h), hist(&h), current(&h));
        let rx = h.subscribe();
        let e = h.invoke(Invocation {
            command: cmd.into(),
            params: args.clone(),
            options: tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
            origin: tt_executor::Origin::User,
        });
        assert!(e.is_ok(), "{cmd}: {e:?}");
        assert_eq!((state(&h), hist(&h), current(&h)), before, "{cmd} dry run");
        assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
        let rx = h.subscribe();
        let r = action(&h, cmd, args, label, event, change);
        let events: Vec<_> = rx.try_iter().filter(|e| e.name == event).map(|e| e.payload).collect();
        let expected = if index < 5 {
            json!({"paletteId":if index<2{&r["paletteId"]}else{&pid},"change":change})
        } else if index < 8 {
            json!({"paletteId":pid,"styleId":if index==5{&r["styleId"]}else{st},"change":change})
        } else if index == 8 {
            json!({"sceneId":before.0["maps"].as_array().unwrap().iter().find(|s|s["sceneId"]==ok(&h,"colour.sceneStyles.get",json!({}))["sceneId"]).unwrap()["sceneId"],"paletteId":pid,"styleId":second})
        } else {
            let mut payload = json!({"paletteId":pid,"colourId":if index==9{&r["colourId"]}else{cid},"change":change});
            if index == 10 {
                payload["styleId"] = st.clone();
            }
            payload
        };
        assert_eq!(events, vec![expected], "{cmd}");
    }
}
#[test]
fn case13_hidden_palette_mutations() {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let p = parts.palettes.iter_mut().find(|p| p.name() == "Main").unwrap();
    let mut v = tt_model::object::to_json(p).unwrap();
    v["hidden"] = json!(true);
    *p = tt_model::object::from_json(&v).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::document::Document::from_parts(parts).unwrap(), None, false).is_ok());
    let p = pal(&h, &json!(MAIN));
    let id = &p["id"];
    let st = &p["styles"][0]["id"];
    let col = &p["swatches"][0]["colourId"];
    assert_eq!(ok(&h, "colour.palette.list", json!({}))["palettes"].as_array().unwrap().len(), 1);
    assert_eq!(ok(&h, "colour.palette.list", json!({"includeHidden":true}))["palettes"].as_array().unwrap().len(), 2);
    for (c, args) in [
        ("colour.palette.rename", json!({"paletteId":id,"name":"Hidden"})),
        ("colour.palette.delete", json!({"paletteId":id,"confirm":true})),
        ("colour.palette.duplicate", json!({"paletteId":id})),
        ("colour.palette.set", json!({"paletteId":id,"palette":p})),
        ("colour.style.duplicate", json!({"paletteId":id,"styleId":st})),
        ("colour.style.rename", json!({"paletteId":id,"styleId":st,"name":"Hidden"})),
        ("colour.style.delete", json!({"paletteId":id,"styleId":st})),
        ("colour.style.select", json!({"paletteId":id,"styleId":st})),
        ("colour.swatch.create", json!({"paletteId":id})),
        ("colour.swatch.set", json!({"colourId":col,"rgba":"#123456FF"})),
        ("colour.swatch.delete", json!({"colourId":col})),
        ("colour.swatch.move", json!({"colourId":col,"index":1})),
        ("colour.tintOffset.apply", json!({"paletteId":id,"red":10})),
        ("colour.tintBlend.apply", json!({"paletteId":id,"colour":"#FFFFFFFF"})),
        ("colour.palette.select", json!({"paletteId":id})),
        ("colour.current.set", json!({"colourId":col})),
    ] {
        if c == "colour.style.select" {
            // This edits the scene map, not the hidden palette. Record as an observation.
            let before_palette = pal(&h, id);
            ok(&h, c, args);
            assert_eq!(pal(&h, id), before_palette);
            ok(&h, "edit.undo", json!({}));
        } else {
            refusal(&h, c, args, "colour.paletteHidden");
        }
    }
}
