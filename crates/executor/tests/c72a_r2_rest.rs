#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod c13_support;
mod c33_support;
mod common;
use c33_support::{clear, square};
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn make(h: &ExecutorHandle, ty: &str, p: Value) -> String {
    let mut q = json!({"type":ty,"startFrame":1,"duration":40});
    q.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
    ok(h, "fx.create", q)["effectIds"][0].as_str().unwrap().into()
}
fn fresh(dir: &std::path::Path) -> ExecutorHandle {
    let h = c13_support::spawn(dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}
fn hit(h: &ExecutorHandle, x: f64, y: f64) -> bool {
    !ok(h,"inspect.hitTest",json!({"sceneId":"scene:\"Intro\"","frame":1,"space":"scene","point":{"x":x,"y":y}}))["hits"].as_array().unwrap().is_empty()
}

#[test]
fn case15_clear_and_visible_fill_gradient_texture() {
    let _serial = SERIAL.lock().unwrap();
    for flatten in [false, true] {
        for kind in ["solid", "linearGradient", "texture"] {
            let h = fixture();
            clear(&h);
            let dir = c13_support::tmp();
            let value = match kind {
                "solid" => json!({"rgba":"#FF000040"}),
                "linearGradient" => {
                    json!({"stops":[{"position":0,"rgba":"#FF000020"},{"position":1,"rgba":"#FF0000FF"}]})
                }
                _ => {
                    let file = dir.join("Half.png");
                    let px: Vec<u8> =
                        (0..64 * 64).flat_map(|i| [255, 0, 0, if i % 64 < 32 { 32 } else { 255 }]).collect();
                    std::fs::write(&file, tt_render::encode_png(&px, 64, 64).unwrap()).unwrap();
                    json!({"image":file,"tile":false})
                }
            };
            let c = ok(&h, "colour.swatch.create", json!({"kind":kind,"value":value}))["colourId"]
                .as_str()
                .unwrap()
                .to_owned();
            let art = square(&h, "Paint", 100.0, &c);
            let tint =
                make(&h, "colourTransform", json!({"childIds":[art],"params":{"flatten":flatten,"addAlpha":-255}}));
            assert!(!hit(&h, 0.0, 0.0), "{kind} {flatten}");
            if kind != "solid" {
                ok(&h, "fx.params.set", json!({"effectId":tint,"values":{"addAlpha":-128}}));
                let img =
                    c33_support::render(&h, json!({"frame":1,"width":480,"height":270,"background":"transparent"}));
                let mut seen = 0;
                for i in 0..12 {
                    let x = -0.85 + 0.15 * f64::from(i);
                    let visible = img.at((240.0 + 40.0 * x) as u32, 131)[3] > 0;
                    assert_eq!(hit(&h, x, 0.1), visible, "{kind} {flatten} {x}");
                    seen += usize::from(visible);
                }
                assert!(seen > 0 && seen < 12, "both clear and visible: {kind} {flatten}: {seen}");
            }

            ok(&h, "fx.params.set", json!({"effectId":tint,"values":{"addAlpha":0}}));
            assert!(hit(&h, 0.0, 0.0), "visible {kind} {flatten}");
        }
    }
}

#[test]
fn case16_parameter_rows_saved_and_undo_independent() {
    let _serial = SERIAL.lock().unwrap();
    let dir = c13_support::tmp();
    let h = fresh(&dir);
    let a = make(&h, "clipping", json!({}));
    let b = make(&h, "blur", json!({}));
    let rows = |h: &ExecutorHandle| ok(h, "fx.paramRows.get", json!({}));
    let shown = rows(&h);
    ok(&h, "fx.paramRows.set", json!({"scope":"all","visible":false}));
    ok(&h, "fx.paramRows.set", json!({"effectIds":[a],"visible":true}));
    let hidden = rows(&h);
    assert_ne!(hidden, shown);
    ok(&h, "fx.params.set", json!({"effectId":b,"values":{"radius":7}}));
    ok(&h, "edit.undo", json!({}));
    assert_eq!(rows(&h), hidden);
    ok(&h, "edit.redo", json!({}));
    assert_eq!(rows(&h), hidden);
    let path = dir.join("Rows.animpkg");
    c13_support::job_ok(&h, "project.saveAs", json!({"path":path}));
    drop(h);
    let h = c13_support::spawn(&dir);
    c13_support::job_ok(&h, "project.open", json!({"path":path}));
    assert_eq!(rows(&h), hidden);
    ok(&h, "fx.paramRows.set", json!({"scope":"all","visible":true}));
    assert_eq!(rows(&h), shown);
    // A document opened without persisted session state defaults to showing the rows.
    let doc = h.snapshot().unwrap().unwrap();
    let other = c13_support::spawn(&dir);
    assert!(other.open_document(doc.clone(), None, false).is_ok());
    assert_eq!(rows(&other), shown);
    // A real folder project with the new member absent models an older session file.
    ok(&h, "fx.paramRows.set", json!({"scope":"all","visible":false}));
    let legacy = dir.join("Legacy");
    c13_support::job_ok(
        &h,
        "project.saveAs",
        json!({"path":format!("{}{}",legacy.display(),std::path::MAIN_SEPARATOR)}),
    );
    drop(h);
    let session = legacy.join("session.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&session).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("effectParameterRows");
    std::fs::write(&session, serde_json::to_vec(&v).unwrap()).unwrap();
    let old = c13_support::spawn(&dir);
    c13_support::job_ok(&old, "project.open", json!({"path":legacy}));
    assert_eq!(rows(&old), shown);
}

#[test]
fn case17_degenerate_shadow_warning() {
    let _serial = SERIAL.lock().unwrap();
    let h = fixture();
    clear(&h);
    let c = c33_support::solids(&h, 1)[0].0.clone();
    let art = square(&h, "Shadowed", 50.0, &c);
    make(
        &h,
        "dropShadow",
        json!({"childIds":[art],"params":{"transform":{"xAxis":{"x":1,"y":0},"yAxis":{"x":1,"y":0},"origin":{"x":0,"y":0}}}}),
    );
    let r = run(&h, "fx.renderList.get", json!({"frame":1}));
    assert!(r.is_ok());
    assert!(r.warnings.iter().any(|w| w.code == "fx.shadowDegenerate"), "{r:?}");
}

#[test]
fn case18_count_duplicate_paste_names() {
    let _serial = SERIAL.lock().unwrap();
    for count in [2, 10, 99] {
        let h = fixture();
        let before = h.snapshot().unwrap().unwrap().elements().count();
        let r = run(&h, "fx.create", json!({"type":"blur","name":"abcdefghijklmnopqrst","count":count}));
        if r.is_ok() {
            let d = h.snapshot().unwrap().unwrap();
            let mut names = std::collections::BTreeSet::new();
            for id in r.result.unwrap()["effectIds"].as_array().unwrap() {
                let e = d.element(&tt_model::Id::parse(id.as_str().unwrap()).unwrap()).unwrap();
                assert!((1..=20).contains(&e.name().chars().count()));
                assert!(names.insert(e.name()));
            }
        } else {
            assert_eq!(h.snapshot().unwrap().unwrap().elements().count(), before);
        }
    }
    let h = fixture();
    let id = make(&h, "blur", json!({"name":"abcdefghijklmnopqrst"}));
    for _ in 0..12 {
        ok(&h, "element.duplicate", json!({"elementIds":[id]}));
    }
    ok(&h, "edit.copy", json!({"context":"staging","objectIds":[id]}));
    ok(&h, "edit.paste", json!({"context":"staging"}));
    let d = h.snapshot().unwrap().unwrap();
    let mut names = std::collections::BTreeSet::new();
    for e in d.elements().filter(|e| *e.element_type() == tt_model::entities::element::ElementType::Blur) {
        assert!((1..=20).contains(&e.name().chars().count()));
        assert!(names.insert(e.name()));
    }
}

#[test]
fn case19_mixed_preset_file_retained() {
    let _serial = SERIAL.lock().unwrap();
    let dir = c13_support::tmp();
    let h = fresh(&dir);
    let body = json!({"effectType":"blur","dynamic":{"radius":{"value":19}}});
    ok(&h, "fx.preset.create", json!({"name":"Valid","body":body}));
    let settings = tt_executor::UserDirs::under(&dir).settings;
    let path = settings.join("effectPresets.json");
    drop(h);
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut bad = v["data"]["presets"][0].clone();
    bad["name"] = json!("Unreadable");
    bad["effectType"] = json!("unknownEffect");
    v["data"]["presets"].as_array_mut().unwrap().push(bad);
    let bytes = serde_json::to_vec(&v).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let h = fresh(&dir);
    ok(&h, "fx.preset.create", json!({"name":"New","body":body}));
    let preserved = std::fs::read_dir(&settings)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            if p.file_name().unwrap().to_string_lossy().starts_with("effectPresets.corrupt-") { Some(p) } else { None }
        })
        .collect::<Vec<_>>();
    assert_eq!(preserved.len(), 1);
    assert_eq!(std::fs::read(&preserved[0]).unwrap(), bytes);
    let r = ok(&h, "fx.preset.list", json!({"source":"user"}));
    let names: Vec<_> = r["presets"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Valid") && names.contains(&"New"));
}

#[cfg(feature = "test-hooks")]
#[test]
fn case20_three_sources_one_transformed_account() {
    let _serial = SERIAL.lock().unwrap();
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            tt_executor::hooks::set_held_texture_bound(0);
        }
    }
    let _restore = Restore;
    let dir = c13_support::tmp();
    let one = 32 * 32 * 4;
    for transformed in [0, 1, 2] {
        let h = fixture();
        clear(&h);
        for n in 0..3 {
            let file = dir.join(format!("Tex{n}.png"));
            let px: Vec<u8> = (0..32 * 32).flat_map(|_| [40 + n * 30, 20, 180, 255]).collect();
            std::fs::write(&file, tt_render::encode_png(&px, 32, 32).unwrap()).unwrap();
            let c=ok(&h,"colour.swatch.create",json!({"kind":"texture","value":{"image":file,"tile":false}}))["colourId"].as_str().unwrap().to_owned();
            let art = square(&h, &format!("Tile{n}"), 50.0 + 50.0 * f64::from(n), &c);
            if n == transformed {
                make(&h, "colourTransform", json!({"childIds":[art],"params":{"addGreen":50}}));
            }
        }
        let call = || run(&h, "render.frame.run", json!({"frame":1,"width":160,"height":90}));
        tt_executor::hooks::set_held_texture_bound(0);
        let baseline = call();
        assert!(baseline.is_ok(), "{baseline:?}");
        tt_executor::hooks::set_held_texture_bound(4 * one);
        let at = call();
        assert!(at.is_ok(), "{at:?}");
        assert_eq!(at.result.unwrap()["pixelsSha256"], baseline.result.unwrap()["pixelsSha256"]);
        tt_executor::hooks::set_held_texture_bound(4 * one - 1);
        let e = call();
        assert_eq!(e.error.unwrap().code, "limit.exceeded");
        tt_executor::hooks::set_held_texture_bound(0);
    }
}

#[test]
fn case15_stroke_alpha() {
    let _serial = SERIAL.lock().unwrap();
    for flatten in [false, true] {
        let h = fixture();
        clear(&h);
        let c = ok(&h, "colour.swatch.create", json!({"kind":"solid","value":{"rgba":"#FF000040"}}))["colourId"]
            .as_str()
            .unwrap()
            .to_owned();
        let art = square(&h, "Line", 20.0, &c);
        ok(
            &h,
            "draw.stroke.add",
            json!({"elementId":art,"frame":1,"kind":"pencil","fit":false,"layer":"new","thickness":20,"colourId":c,"points":[{"x":-250,"y":200},{"x":250,"y":200}]}),
        );
        let tint = make(&h, "colourTransform", json!({"childIds":[art],"params":{"flatten":flatten,"addAlpha":-64}}));
        assert!(!hit(&h, 2.1, 2.0));
        ok(&h, "fx.params.set", json!({"effectId":tint,"values":{"addAlpha":0}}));
        assert!(hit(&h, 2.1, 2.0));
    }
}
