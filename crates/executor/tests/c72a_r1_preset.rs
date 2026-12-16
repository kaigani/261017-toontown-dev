#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

mod c13_support;
mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

fn make(h: &ExecutorHandle, ty: &str, duration: u32) -> String {
    ok(h, "fx.create", json!({"type":ty,"sceneId":"scene:\"Intro\"","startFrame":5,"duration":duration}))["effectIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned()
}
fn steps(h: &ExecutorHandle) -> u64 {
    ok(h, "edit.history.get", json!({"limit":1}))["position"].as_u64().unwrap()
}
fn library(h: &ExecutorHandle) -> Value {
    ok(h, "fx.preset.list", json!({"source":"user"}))["presets"].clone()
}
fn body(radius: f64) -> Value {
    json!({"effectType":"blur","static":{"radial":false},"dynamic":{"radius":{"value":radius}}})
}

#[test]
fn case29_builtins_apply_one_step_and_readonly() {
    let h = fixture();
    let list = ok(&h, "fx.preset.list", json!({"source":"builtin","effectType":"shake"}));
    let names: Vec<_> = list["presets"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Small") && names.contains(&"Medium") && names.contains(&"Large"));
    let id = make(&h, "shake", 40);
    for preset in list["presets"].as_array().unwrap() {
        let p = ok(&h, "fx.preset.get", json!({"presetId":preset["id"]}));
        let n = steps(&h);
        let before = ok(&h, "fx.params.get", json!({"effectId":id,"frame":5}))["values"].clone();
        ok(&h, "fx.preset.apply", json!({"effectId":id,"presetId":preset["id"]}));
        assert_eq!(steps(&h), n + 1);
        let values = ok(&h, "fx.params.get", json!({"effectId":id,"frame":5}))["values"].clone();
        for (k, v) in p["static"].as_object().unwrap() {
            if v.is_number() {
                assert_eq!(values[k].as_f64(), v.as_f64());
            } else {
                assert_eq!(&values[k], v);
            }
        }
        for (k, v) in p["dynamic"].as_object().unwrap() {
            assert_eq!(values[k].as_f64(), v["value"].as_f64());
        }
        ok(&h, "edit.undo", json!({}));
        assert_eq!(before, ok(&h, "fx.params.get", json!({"effectId":id,"frame":5}))["values"]);
        ok(&h, "edit.redo", json!({}));
        for (cmd, args) in [
            ("fx.preset.rename", json!({"presetId":preset["id"],"name":"Mine"})),
            ("fx.preset.delete", json!({"presetId":preset["id"],"confirm":true})),
        ] {
            assert_eq!(err(&h, cmd, args).code, "fx.presetReadOnly");
        }
        assert_eq!(p, ok(&h, "fx.preset.get", json!({"presetId":preset["id"]})));
    }
}

#[test]
fn case29_crop_curve_and_hold_shorter_animation() {
    let h = fixture();
    let b = json!({"effectType":"blur","dynamic":{"radius":{"keyframes":[{"frame":1,"value":10,"interpolation":"linear"},{"frame":11,"value":30}]}}});
    let p = ok(&h, "fx.preset.create", json!({"name":"Ramp","body":b}))["presetId"].clone();
    for (duration, last) in [(6, 20.0), (20, 30.0)] {
        let id = make(&h, "blur", duration);
        ok(&h, "fx.preset.apply", json!({"effectId":id,"presetId":p}));
        let last_frame = 5 + duration - 1;
        let r = ok(&h, "fx.params.get", json!({"effectId":id,"frame":last_frame}));
        assert_eq!(r["values"]["radius"], last);
        let keys = ok(&h, "fx.keyframe.list", json!({"effectId":id}));
        assert!(
            keys["keyframes"].as_array().unwrap().iter().all(|k| k["frame"].as_u64().unwrap() <= u64::from(last_frame))
        );
    }
}

#[test]
fn case30_user_library_conflicts_and_restart() {
    let dir = c13_support::tmp();
    let h = c13_support::spawn(&dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let effect = make(&h, "blur", 20);
    let n = steps(&h);
    let rev = rev(&h);
    let name = "N".repeat(60);
    let p = ok(&h, "fx.preset.create", json!({"name":name,"body":body(13.0),"tags":["review"]}))["presetId"].clone();
    assert_eq!(steps(&h), n);
    assert_eq!(common::rev(&h), rev);
    assert_eq!(library(&h).as_array().unwrap().len(), 1);
    assert_eq!(
        ok(&h, "fx.preset.list", json!({"source":"user","effectType":"blur","tags":["review"]}))["presets"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(!run(&h, "fx.preset.create", json!({"name":"x".repeat(61),"body":body(14.0)})).is_ok());
    assert_eq!(
        run(&h, "fx.preset.create", json!({"name":name,"body":body(14.0),"onConflict":"fail"})).status,
        tt_executor::Status::NeedsConfirmation
    );
    ok(&h, "fx.preset.create", json!({"name":name,"body":body(14.0),"onConflict":"replace"}));
    ok(&h, "fx.preset.create", json!({"name":name,"body":body(15.0),"onConflict":"rename"}));
    assert_eq!(library(&h).as_array().unwrap().len(), 2);
    let before_apply = steps(&h);
    ok(&h, "fx.preset.apply", json!({"effectId":effect,"presetId":p}));
    assert_eq!(steps(&h), before_apply + 1);
    assert_eq!(ok(&h, "fx.params.get", json!({"effectId":effect,"frame":5}))["values"]["radius"], 14.0);
    let shake = make(&h, "shake", 20);
    assert_eq!(err(&h, "fx.preset.apply", json!({"effectId":shake,"presetId":p})).code, "fx.presetTypeMismatch");
    let n = steps(&h);
    let rev = common::rev(&h);
    assert_eq!(run(&h, "fx.preset.delete", json!({"presetId":p})).status, tt_executor::Status::NeedsConfirmation);
    ok(&h, "fx.preset.rename", json!({"presetId":p,"name":"Kept"}));
    assert_eq!(steps(&h), n);
    assert_eq!(common::rev(&h), rev);
    let before = library(&h);
    drop(h);
    let h = c13_support::spawn(&dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    assert_eq!(library(&h), before);
    let n = steps(&h);
    let rev = common::rev(&h);
    ok(&h, "fx.preset.delete", json!({"presetId":p,"confirm":true}));
    assert_eq!(steps(&h), n);
    assert_eq!(common::rev(&h), rev);
    assert_eq!(library(&h).as_array().unwrap().len(), 1);
}

#[test]
fn case31_export_import_and_existing_file() {
    let dir = c13_support::tmp();
    let path = dir.join("presets.json");
    let h = fixture();
    let p = ok(&h, "fx.preset.create", json!({"name":"Own","body":body(23.5)}))["presetId"].clone();
    ok(&h, "fx.preset.export", json!({"presetIds":[p],"path":path}));
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(
        run(&h, "fx.preset.export", json!({"presetIds":["builtin.shake.large"],"path":path})).status,
        tt_executor::Status::NeedsConfirmation
    );
    assert_eq!(bytes, std::fs::read(&path).unwrap());
    let h2 = fixture();
    let imported = ok(&h2, "fx.preset.import", json!({"path":path}))["presetIds"][0].clone();
    assert_eq!(ok(&h, "fx.preset.get", json!({"presetId":p})), ok(&h2, "fx.preset.get", json!({"presetId":imported})));
}

#[test]
fn case31_hostile_files_atomic_and_bounded() {
    let h = fixture();
    ok(&h, "fx.preset.create", json!({"name":"Keep","body":body(7.0)}));
    let dir = c13_support::tmp();
    let path = dir.join("hostile.json");
    let wrap = |presets: Value| json!({"format":"toontown-effect-presets","formatVersion":"1.0","presets":presets});
    let good = json!({"name":"WouldLeak","effectType":"blur","dynamic":{"radius":{"value":9}}});
    let mut files: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("spaces", vec![b' '; 100_000]),
        ("text", b"hello".to_vec()),
        ("array", b"[]".to_vec()),
    ];
    for (label, bad) in [
        ("unknown", json!({"name":"Bad","effectType":"blur","dynamic":{"intruder":{"value":1}}})),
        ("range", json!({"name":"Bad","effectType":"blur","dynamic":{"radius":{"value":101}}})),
        (
            "frame0",
            json!({"name":"Bad","effectType":"blur","dynamic":{"radius":{"keyframes":[{"frame":0,"value":1}]}}}),
        ),
        (
            "frame_overflow",
            json!({"name":"Bad","effectType":"blur","dynamic":{"radius":{"keyframes":[{"frame":4294967296_u64,"value":1}]}}}),
        ),
        ("long_name", json!({"name":"x".repeat(10000),"effectType":"blur"})),
    ] {
        files.push((label, serde_json::to_vec(&wrap(json!([good, bad]))).unwrap()));
    }
    let keys: Vec<_> = (1..=10001).map(|f| json!({"frame":f,"value":1})).collect();
    files.push((
        "many_keys",
        serde_json::to_vec(&wrap(json!([{"name":"Bad","effectType":"blur","dynamic":{"radius":{"keyframes":keys}}}])))
            .unwrap(),
    ));
    let presets: Vec<_> = (0..1001).map(|i| json!({"name":format!("Preset{i}"),"effectType":"blur"})).collect();
    files.push(("many_presets", serde_json::to_vec(&wrap(json!(presets))).unwrap()));
    files.push(("oversized", vec![b' '; 16 * 1024 * 1024 + 1]));
    let mut deep = vec![b'['; 10000];
    deep.extend_from_slice(b"0");
    deep.extend(vec![b']'; 10000]);
    files.push(("deep", deep));
    let before = library(&h);
    let n = steps(&h);
    let rev = rev(&h);
    for (label, bytes) in files {
        std::fs::write(&path, bytes).unwrap();
        let start = std::time::Instant::now();
        let e = run(&h, "fx.preset.import", json!({"path":path}));
        assert!(start.elapsed().as_secs_f64() < 5.0, "{label}: too slow");
        assert!(
            e.error.as_ref().is_some_and(|e| e.code == "fx.presetFileInvalid" || e.code == "limit.exceeded"),
            "{label}: {e:?}"
        );
        assert_eq!(library(&h), before, "{label}: import leaked state");
        assert_eq!(steps(&h), n);
        assert_eq!(common::rev(&h), rev);
    }
}
