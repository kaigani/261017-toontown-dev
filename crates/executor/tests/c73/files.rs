//! What a file may hold that this version does not know of a particle block (06 §3.8.5; rulings G-56 item 1 and G-57
//! item 4): kept as it is, named when the project opens, and never the loss of the effect.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c13_support;
use crate::common::*;
use crate::support::*;

const SNOW: &str = "scene:\"Intro\"/element:\"Snow\"";

/// The fixture project as a folder, its Snow effect's entry changed by `edit`.
fn project(dir: &Path, edit: impl FnOnce(&mut Value)) -> PathBuf {
    let folder = dir.join("Blocks.animpkg");
    let h = fixture();
    let id = ok(&h, "fx.get", json!({ "effectId": SNOW }))["id"].as_str().unwrap().to_owned();
    c13_support::job_ok(&h, "doc.package.export", json!({ "path": folder, "form": "folder" }));
    let entry = entry_of(&folder, &id);
    let mut v: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
    edit(&mut v);
    std::fs::write(entry, serde_json::to_vec(&v).unwrap()).unwrap();
    folder
}

fn entry_of(folder: &Path, id: &str) -> PathBuf {
    let scenes = std::fs::read_dir(folder.join("scenes")).unwrap();
    let mut at = scenes.map(|s| s.unwrap().path().join("elements").join(format!("{id}.json")));
    at.find(|p| p.is_file()).unwrap_or_else(|| panic!("{id} has an entry"))
}

/// Opens a folder in a new process' executor and answers the issues that are about blocks.
fn open(dir: &Path, folder: &Path) -> (ExecutorHandle, Vec<Value>) {
    let h = c13_support::spawn(&dir.join("user"));
    c13_support::job_ok(&h, "project.open", json!({ "path": folder }));
    let report = ok(&h, "doc.loadReport.get", json!({}));
    let of_blocks = |i: &&Value| i["details"]["pointer"].as_str().is_some_and(|p| p.starts_with("/blocks"));
    let issues = report["issues"].as_array().unwrap().iter().filter(of_blocks).cloned().collect();
    (h, issues)
}

/// The blocks as the project saves them, without their revisions.
fn saved(h: &ExecutorHandle, dir: &Path, name: &str) -> Vec<Value> {
    saved_of(h, dir, name, effect_id(h).as_str().unwrap())
}

fn saved_of(h: &ExecutorHandle, dir: &Path, name: &str, id: &str) -> Vec<Value> {
    let folder = dir.join(format!("{name}.animpkg"));
    c13_support::job_ok(h, "doc.package.export", json!({ "path": folder, "form": "folder" }));
    let v: Value = serde_json::from_slice(&std::fs::read(entry_of(&folder, id)).unwrap()).unwrap();
    plain(v["blocks"].as_array().unwrap())
}

fn plain(blocks: &[Value]) -> Vec<Value> {
    let without = |b: &Value| {
        let mut b = b.clone();
        b.as_object_mut().unwrap().remove("rev");
        b
    };
    blocks.iter().map(without).collect()
}

/// A block of a type of another version: every member may be strange but its identity and its frames.
fn strange(b: &mut Value) {
    b["particleType"] = json!("lava");
    b["variant"] = json!("molten");
    b["spriteSetId"] = json!("builtin.sprites.lava.hot");
    b["heat"] = json!({ "degrees": [900, 1200.5], "glow": true });
    b["static"]["maxParticles"] = json!(9000);
    b["static"]["background"] = json!("ember");
    b["static"]["viscosity"] = json!(0.4);
    b["dynamic"]["intensity"] = json!({ "value": 5000 });
    b["dynamic"]["pressure"] = json!({ "keyframes": [{ "frame": 2, "value": 1 }, { "frame": 9, "value": 7 }] });
    b["dynamic"].as_object_mut().unwrap().remove("bounciness");
}

/// G-56 item 1: the effect stays with its other blocks; the unknown one is read, drawn as nothing, moved with its
/// effect, changed to a known type and brought back by undo, and saved as it was read.
#[test]
fn a_block_of_an_unknown_type_is_kept_whole() {
    let dir = c13_support::tmp();
    let mut raw = Vec::new();
    let folder = project(&dir, |v| {
        strange(&mut v["blocks"][0]);
        raw = plain(v["blocks"].as_array().unwrap());
    });
    let (h, issues) = open(&dir, &folder);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0]["code"], "doc.unknownValue");
    assert_eq!((&issues[0]["severity"], &issues[0]["details"]["value"]), (&json!("warning"), &json!("lava")));
    assert_eq!(saved(&h, &dir, "Kept"), raw, "saved as it was read");

    // It is read everywhere.
    let b = ok(&h, "fx.block.get", json!({ "effectId": SNOW, "frame": 1 }));
    assert_eq!((&b["type"], &b["variant"]), (&json!("lava"), &json!("molten")));
    assert_eq!(b["dynamic"]["pressure"]["keyframes"][1]["value"], 7.0);
    let list = ok(&h, "fx.block.list", json!({ "effectId": SNOW }));
    assert_eq!((&list["blocks"][0]["type"], &list["blocks"][1]["type"]), (&json!("lava"), &json!("fog")));
    assert_eq!(fx(&h, SNOW)["blocks"].as_array().unwrap().len(), 2);
    assert_eq!(derived(&h, SNOW, 3)["liveCount"], 0);
    let none = ok(&h, "fx.particles.get", json!({ "effectId": SNOW, "frame": 3 }));
    assert_eq!((&none["count"], &none["blockId"]), (&json!(0), &b["id"]));
    c13_support::job_ok(&h, "fx.simulation.run", json!({ "effectId": SNOW, "toFrame": 3 }));
    ok(&h, "inspect.frame.describe", json!({ "sceneId": INTRO, "frame": 3 }));
    let drawn = |h: &ExecutorHandle| {
        let list = ok(h, "fx.renderList.get", json!({ "sceneId": INTRO, "frame": 3, "includeParticles": true }));
        list["items"].as_array().unwrap().iter().filter(|i| i["elementId"] == effect_id(h)).count()
    };
    assert_eq!(drawn(&h), 0);
    let png = |h: &ExecutorHandle| {
        let p = json!({ "sceneId": INTRO, "frame": 3, "width": 160, "height": 90 });
        ok(h, "render.frame.run", p)["data"].clone()
    };
    let before = png(&h);
    // A Shake and a Blur around it draw what else they hold.
    for ty in ["shake", "blur"] {
        effect(&h, ty, json!({ "startFrame": 1, "duration": 24, "childIds": [effect_id(&h)] }));
    }
    assert_eq!(png(&h), before);

    // Its frames are its effect's, and nothing else of it changes with them.
    let id = b["id"].clone();
    one_step(&h, &|h| fx(h, SNOW), || {
        ok(&h, "fx.block.set", json!({ "blockId": id, "values": { "duration": 30 } }));
    });
    let mut longer = raw.clone();
    longer[0]["static"]["duration"] = json!(30);
    assert_eq!(saved(&h, &dir, "Longer")[0], longer[0]);
    ok(&h, "edit.undo", json!({}));

    // What its values mean is not this version's to say.
    for (cmd, p) in [
        ("fx.block.set", json!({ "blockId": id, "values": { "maxParticles": 10 } })),
        ("fx.params.set", json!({ "effectId": SNOW, "blockId": id, "frame": 3, "values": { "intensity": 4 } })),
        ("fx.keyframe.add", json!({ "effectId": SNOW, "blockId": id, "frame": 3 })),
        ("fx.block.seed.set", json!({ "blockId": id, "seed": 4 })),
        ("fx.block.defaults.apply", json!({ "blockId": id })),
        ("fx.preset.create", json!({ "name": "Lava", "effectId": SNOW, "blockId": id })),
    ] {
        assert_eq!(refused(&h, cmd, p).0, "doc.unknownValue", "{cmd}");
    }
    // No command gives one.
    assert_eq!(refused(&h, "fx.block.type.set", json!({ "blockId": id, "type": "lava" })).0, "fx.particleTypeInvalid");
    let fog = ok(&h, "fx.block.get", json!({ "effectId": SNOW, "frame": 25 }))["id"].clone();
    let given = json!({ "targets": [fog], "props": { "particleType": "lava" } });
    assert_eq!(refused(&h, "doc.object.patch", given).0, "doc.schemaViolation");

    let candidate = |ty: &str| {
        let mut b = raw[1].clone();
        b["particleType"] = json!(ty);
        let p = json!({ "type": "particleBlock", "object": b, "mode": "create" });
        ok(&h, "doc.schema.validate", p)["valid"].clone()
    };
    assert_eq!((candidate("lava"), candidate("fog")), (json!(false), json!(true)));
    let faults = ok(&h, "doc.validate", json!({}));
    assert!(!faults.to_string().contains("particleType"), "{faults}");

    // A copy of the effect has it whole, under an id of its own.
    ok(&h, "edit.copy", json!({ "context": "staging", "objectIds": [effect_id(&h)] }));
    let content = ok(&h, "edit.clipboard.get", json!({ "includeData": true }));
    assert_eq!(refused(&h, "edit.clipboard.set", json!({ "content": content })).0, "edit.clipboardInvalid");
    let pasted = ok(&h, "edit.paste", json!({ "context": "staging" }));
    let copy = pasted["createdIds"][0].clone();
    let mut of_copy = saved_of(&h, &dir, "Copied", copy.as_str().unwrap());
    assert_ne!(of_copy[0]["id"], raw[0]["id"]);
    of_copy[0]["id"] = raw[0]["id"].clone();
    assert_eq!(of_copy[0], raw[0]);
    ok(&h, "edit.undo", json!({}));

    // A known type, or a preset, in its place; undo brings it back whole.
    for (cmd, p, ty) in [
        ("fx.block.type.set", json!({ "blockId": id, "type": "rain" }), "rain"),
        ("fx.preset.apply", json!({ "presetId": "builtin.snow.normal", "effectId": SNOW, "blockId": id }), "snow"),
    ] {
        ok(&h, cmd, p);
        let now = saved(&h, &dir, ty);
        assert_eq!((&now[0]["particleType"], now[0].get("heat")), (&json!(ty), None));
        assert_eq!(now[1], raw[1]);
        assert!(ok(&h, "fx.particles.get", json!({ "effectId": SNOW, "frame": 20 }))["count"].as_u64().unwrap() > 0);
        ok(&h, "edit.undo", json!({}));
        assert_eq!(saved(&h, &dir, &format!("{ty}-undone")), raw);
    }
}

fn effect_id(h: &ExecutorHandle) -> Value {
    ok(h, "fx.get", json!({ "effectId": SNOW }))["id"].clone()
}

/// A file of a newer minor version: no known type stands in the unknown one's place, and the block can be changed.
#[test]
fn a_newer_version_brings_its_type_as_it_is() {
    let dir = c13_support::tmp();
    let mut raw = Vec::new();
    let folder = project(&dir, |v| {
        strange(&mut v["blocks"][0]);
        raw = plain(v["blocks"].as_array().unwrap());
    });
    let manifest = folder.join("manifest.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    m["formatVersion"] = json!("1.3");
    std::fs::write(&manifest, serde_json::to_vec(&m).unwrap()).unwrap();
    let (h, issues) = open(&dir, &folder);
    assert_eq!(issues[0]["details"]["value"], "lava", "{issues:?}");
    assert_eq!(saved(&h, &dir, "Kept"), raw);
    let b = ok(&h, "fx.block.get", json!({ "effectId": SNOW, "frame": 1 }));
    assert_eq!(b["type"], "lava");
    ok(&h, "fx.block.type.set", json!({ "blockId": b["id"], "type": "hail" }));
    assert_eq!(saved(&h, &dir, "Hail")[0]["particleType"], "hail");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(saved(&h, &dir, "Undone"), raw);
}

/// A variant its type does not have is kept and named, and the block moves as its type's first variant.
#[test]
fn an_unknown_variant_is_kept_and_named() {
    let dir = c13_support::tmp();
    let seen = |variant: Value| {
        let folder = project(&dir, |v| v["blocks"][0]["variant"] = variant.clone());
        let (h, issues) = open(&dir, &folder);
        let b = ok(&h, "fx.block.get", json!({ "effectId": SNOW, "frame": 1 }));
        ok(&h, "fx.block.set", json!({ "blockId": b["id"], "values": { "maxParticles": 900 } }));
        let at = ok(&h, "fx.particles.get", json!({ "effectId": SNOW, "frame": 12 }))["particles"].clone();
        drop(h);
        std::fs::remove_dir_all(&folder).unwrap();
        (b["variant"].clone(), issues, at)
    };
    let (variant, issues, odd) = seen(json!("sideways"));
    assert_eq!(variant, "sideways");
    assert_eq!((issues.len(), &issues[0]["details"]["pointer"]), (1, &json!("/blocks/0/variant")), "{issues:?}");
    let (_, none, own) = seen(Value::Null);
    assert_eq!((none.len(), odd), (0, own));
}

/// A block of an unknown type that does not say its frames is given the ones after the block before it, by name.
#[test]
fn an_unknown_block_without_frames_is_given_them() {
    let dir = c13_support::tmp();
    let folder = project(&dir, |v| {
        v["blocks"][1]["particleType"] = json!("thunder");
        v["blocks"][1]["static"] = json!({ "volume": 3 });
    });
    let (h, issues) = open(&dir, &folder);
    let codes: Vec<&str> = issues.iter().map(|i| i["code"].as_str().unwrap()).collect();
    assert_eq!(codes, ["doc.schemaViolation", "doc.unknownValue"], "{issues:?}");
    let now = saved(&h, &dir, "Framed");
    assert_eq!(now[1]["static"], json!({ "volume": 3, "firstFrame": 25, "duration": 24 }));
}

/// G-57 item 3: a particle effect without a block gets one of its default type over its bar, by name, and the same one
/// each time the file is opened. It is as one the Timeline makes.
#[test]
fn an_effect_without_blocks_is_given_one() {
    let dir = c13_support::tmp();
    for (n, none) in [Some(json!([])), Some(Value::Null), None].into_iter().enumerate() {
        let folder = project(&dir, |v| {
            let v = v.as_object_mut().unwrap();
            v.remove("blocks");
            v.extend(none.map(|b| ("blocks".to_owned(), b)));
            v.insert("start".into(), json!(5));
            v.insert("duration".into(), json!(30));
        });
        let seeds: Vec<Value> = (0..2)
            .map(|_| {
                let (h, issues) = open(&dir, &folder);
                assert_eq!(issues.len(), 1, "{issues:?}");
                assert_eq!(
                    (&issues[0]["code"], &issues[0]["severity"]),
                    (&json!("doc.schemaViolation"), &json!("error"))
                );
                assert_eq!(issues[0]["objectId"], effect_id(&h));
                assert!(ok(&h, "doc.loadReport.get", json!({}))["repairedCount"].as_u64() >= Some(1));
                let now = saved(&h, &dir, "Given");
                let blocks = ok(&h, "fx.get", json!({ "effectId": SNOW }))["blocks"].clone();
                assert_eq!((blocks.as_array().unwrap().len(), &blocks[0]["type"]), (1, &json!("rain")));
                // As a new one of the type, but for its identity.
                let made = effect(&h, "natureParticles", json!({ "startFrame": 5, "duration": 30 }));
                let new = saved_of(&h, &dir, "New", &made);
                let mut same = new[0].clone();
                same["id"] = now[0]["id"].clone();
                same["seed"] = now[0]["seed"].clone();
                assert_eq!(now, [same]);
                assert!(
                    ok(&h, "fx.particles.get", json!({ "effectId": SNOW, "frame": 20 }))["count"].as_u64() > Some(9)
                );
                std::fs::remove_dir_all(dir.join("Given.animpkg")).unwrap();
                std::fs::remove_dir_all(dir.join("New.animpkg")).unwrap();
                now[0]["seed"].clone()
            })
            .collect();
        assert_eq!(seeds[0], seeds[1], "case {n}");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

/// G-57 item 4: an unknown sprite set is kept, named as the project opens, and the type's own is drawn.
#[test]
fn an_unknown_sprite_set_is_kept_and_named() {
    let dir = c13_support::tmp();
    let seen = |set: Value| {
        let folder = project(&dir, |v| {
            v["blocks"][0]["spriteSetId"] = set.clone();
            v["blocks"][0]["static"]["maxParticles"] = json!(500);
        });
        let (h, issues) = open(&dir, &folder);
        assert_eq!(saved(&h, &dir, "Kept")[0]["spriteSetId"], set);
        let frame = json!({ "sceneId": INTRO, "frame": 12, "width": 160, "height": 90 });
        let picture = ok(&h, "render.frame.run", frame)["data"].clone();
        drop(h);
        std::fs::remove_dir_all(dir.join("Kept.animpkg")).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        (issues, picture)
    };
    let (issues, odd) = seen(json!("builtin.sprites.missing"));
    assert_eq!(issues.len(), 1, "{issues:?}");
    let d = &issues[0]["details"];
    assert_eq!((&d["pointer"], &d["value"]), (&json!("/blocks/0/spriteSetId"), &json!("builtin.sprites.missing")));
    let (none, own) = seen(Value::Null);
    assert!(none.is_empty() && odd == own);
    let (none, other) = seen(json!("builtin.sprites.falling.hearts"));
    assert!(none.is_empty() && odd != other, "the control");
}
