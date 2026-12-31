//! A block's settings and its keyframed values (06 §3.8.3, §3.8.4, §2.10).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

fn nature(h: &ExecutorHandle) -> (String, String) {
    let id = effect(h, "natureParticles", json!({ "startFrame": 1, "duration": 48 }));
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    (id, b)
}

/// Every range of the descriptor at both bounds and one past each, the settings by `fx.block.set` and the keyframed
/// values by `fx.params.set`.
#[test]
fn every_setting_and_value_holds_its_range() {
    let h = fixture();
    for ty in ["natureParticles", "actionParticles"] {
        let t = ok(&h, "fx.types.get", json!({ "effectType": ty }));
        for p in t["particleTypes"].as_array().unwrap() {
            let name = p["type"].as_str().unwrap();
            let rows = p["paramsSchema"]["properties"].as_object().unwrap_or_else(|| panic!("{p}"));
            assert!(rows.len() == 19, "{name}: {}", rows.len());
            for (param, q) in rows.iter().filter(|(_, q)| q["minimum"].is_number()) {
                // The frames hang together; blocks.rs has them.
                if ["firstFrame", "duration", "simulationStart"].contains(&param.as_str()) {
                    continue;
                }
                let id = effect(&h, ty, json!({ "startFrame": 1, "blocks": [{ "type": name }] }));
                let b = ok(&h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].clone();
                let keyed = q["animatable"] == true;
                let call = |v: f64, clamp: bool| {
                    let values = json!({ param.as_str(): v });
                    if keyed {
                        ("fx.params.set", json!({ "effectId": id, "frame": 1, "values": values, "clamp": clamp }))
                    } else {
                        ("fx.block.set", json!({ "blockId": b, "values": values, "clamp": clamp }))
                    }
                };
                let read = || {
                    let r = ok(&h, "fx.block.get", json!({ "blockId": b }));
                    if keyed { values(&h, &id, 1)[param].clone() } else { r["static"][param].clone() }
                };
                let (min, max) = (q["minimum"].as_f64().unwrap(), q["maximum"].as_f64().unwrap());
                for (inside, past, code) in
                    [(min, min - 1.0, "fx.valueBelowMinimum"), (max, max + 1.0, "fx.valueAboveMaximum")]
                {
                    let (id, p) = call(inside, false);
                    ok(&h, id, p);
                    near(&read(), inside, 0.0, param);
                    let (id, p) = call(past, false);
                    if param == "maxParticles" && past > max {
                        // 06 line 512: held to the type's greatest, and said so.
                        assert_eq!(ok(&h, id, p)["clamped"], json!([param]), "{name}");
                    } else {
                        assert_eq!(err(&h, id, p).code, code, "{name} {param} {past}");
                        let (id, p) = call(past, true);
                        assert_eq!(ok(&h, id, p)["clamped"], json!([param]), "{name}");
                    }
                    near(&read(), inside, 0.0, param);
                }
            }
        }
    }
}

/// 06 §2.10 on a block: a keyframe holds all eight values, on linear curves, and belongs to its block.
#[test]
fn a_keyframe_holds_the_eight_values_of_its_block() {
    let h = fixture();
    let (id, _) = nature(&h);
    ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 25 }));
    let r = one_step(&h, &|h| fx(h, &id), || ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 5 })));
    assert_eq!(r["created"], true);
    let r = set(&h, &id, 15, json!({ "intensity": 40 }));
    assert_eq!(r["keyframeCreated"], true);
    let b = fx(&h, &id)["blocks"][0]["dynamic"].clone();
    assert_eq!(b.as_object().unwrap().len(), 8);
    for (name, v) in b.as_object().unwrap() {
        let frames: Vec<_> = v["keyframes"].as_array().unwrap().iter().map(|k| k["frame"].clone()).collect();
        assert_eq!(frames, [json!(5), json!(15)], "{name}");
    }
    let (a, z) = (values(&h, &id, 5)["intensity"].as_f64().unwrap(), 40.0);
    near(&values(&h, &id, 10)["intensity"], f64::midpoint(a, z), 1e-9, "a straight line");
    near(&values(&h, &id, 1)["intensity"], a, 0.0, "before the first one its value");
    near(&values(&h, &id, 24)["intensity"], z, 0.0, "after the last one its value");
    // The other block has none.
    set(&h, &id, 30, json!({ "intensity": 7 }));
    assert_eq!(keyframes(&h, &id), [5, 15]);
    assert_eq!(values(&h, &id, 47)["intensity"], 7.0);
    one_step(&h, &|h| fx(h, &id), || ok(&h, "fx.keyframe.remove", json!({ "effectId": id, "frame": 5 })));
    assert_eq!(keyframes(&h, &id), [15]);
}

/// 06 §3.8.4: the least speed never passes the greatest.
#[test]
fn the_two_speeds_push_each_other() {
    let h = fixture();
    let (id, _) = nature(&h);
    set(&h, &id, 1, json!({ "speedMin": 4, "speedMax": 9 }));
    let speeds = || {
        let v = values(&h, &id, 1);
        (v["speedMin"].as_f64().unwrap(), v["speedMax"].as_f64().unwrap())
    };
    assert_eq!(speeds(), (4.0, 9.0));
    set(&h, &id, 1, json!({ "speedMin": 12 }));
    assert_eq!(speeds(), (12.0, 12.0));
    set(&h, &id, 1, json!({ "speedMax": 3 }));
    assert_eq!(speeds(), (3.0, 3.0));
}

#[test]
fn a_wrong_name_is_refused_with_where_it_belongs() {
    let h = fixture();
    let (id, b) = nature(&h);
    let fixed = |v: Value| err(&h, "fx.block.set", json!({ "blockId": b, "values": v }));
    for (v, at) in [
        (json!({ "seed": 3 }), "/values/seed"),
        (json!({ "scale": 3 }), "/values/scale"),
        (json!({ "wind": 3 }), "/values/wind"),
    ] {
        let e = fixed(v);
        assert_eq!((e.code.as_str(), &e.details["pointer"]), ("fx.unknownParameter", &json!(at)));
    }
    assert_eq!(fixed(json!({ "background": "sunset" })).code, "arg.invalid");
    assert_eq!(fixed(json!({ "maxParticles": 3.5 })).code, "arg.invalid");
    let e = err(&h, "fx.params.set", json!({ "effectId": id, "frame": 1, "values": { "wind": 3 } }));
    assert_eq!(e.code, "fx.unknownParameter");
    let keys = json!({ "keyframes": [{ "frame": 1, "value": 3 }] });
    let e = err(&h, "fx.params.set", json!({ "effectId": id, "frame": 1, "values": { "areaWidth": keys } }));
    assert!(["fx.unknownParameter", "fx.notAnimatable"].contains(&e.code.as_str()), "{e:?}");
}
