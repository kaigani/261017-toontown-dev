//! M6 C6.3a (builder), design note 11 §3 and §9 (ruling O-24, D-35): every skeleton and bone action's precheck is its
//! handler's own plan. Over every node kind put where the command takes a node (a skeleton, a bone, a peg, a drawing, a
//! camera, a missing id), a dry run answers what the run answers: the same refusal code, or both succeed. Each cell runs
//! on a fresh fixture, so no cell depends on another.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::InvokeOptions;

const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";

/// The node kinds: a reference for each, as the fixture has them.
const KINDS: &[(&str, &str)] = &[
    ("skeleton", "scene:\"Intro\"/element:\"Rig\""),
    ("bone", "scene:\"Intro\"/element:\"Arm\""),
    ("peg", "scene:\"Intro\"/element:\"Bob-P\""),
    ("drawing", "scene:\"Intro\"/element:\"Bob\""),
    ("camera", "scene:\"Intro\"/element:\"Camera\""),
    ("missing", "scene:#99/element:#99"),
];

/// Each action with a precheck, its parameters with `X` standing for the node.
fn templates() -> Vec<(&'static str, Value)> {
    vec![
        ("anim.skeleton.delete", json!({ "skeletonId": "X", "keepSkin": true })),
        ("anim.skeleton.set", json!({ "skeletonId": "X", "showRoot": false })),
        ("anim.skeleton.skin.add", json!({ "skeletonId": RIG, "elementIds": ["X"] })),
        ("anim.skeleton.skin.remove", json!({ "skeletonId": RIG, "elementIds": ["X"] })),
        ("anim.skeleton.restPose.apply", json!({ "skeletonId": "X", "frame": 1 })),
        ("anim.skeleton.root.select", json!({ "fromId": "X" })),
        ("anim.skeleton.create", json!({ "name": "Rig2", "skinIds": ["X"] })),
        ("anim.bone.create", json!({ "skeletonId": "X", "root": { "x": 0, "y": 0 }, "tip": { "x": 1, "y": 0 } })),
        ("anim.bone.create", json!({ "skeletonId": RIG, "parentBoneId": "X", "tip": { "x": 1, "y": 2 } })),
        ("anim.bone.delete", json!({ "boneIds": ["X"] })),
        ("anim.bone.rest.set", json!({ "boneId": "X", "rotation": 30 })),
        ("anim.bone.rest.set", json!({ "boneId": "X", "x": 1 })),
        ("anim.bone.pose.set", json!({ "frame": 1, "bones": [{ "boneId": "X", "rotation": 10 }] })),
        ("anim.bone.reach.apply", json!({ "boneId": "X", "frame": 1, "mode": "fk", "rotationDelta": 10 })),
        ("anim.bone.reach.apply", json!({ "boneId": "X", "frame": 1, "mode": "ik", "target": { "x": 1, "y": 1 } })),
        ("anim.bone.influence.set", json!({ "boneId": "X", "type": "elliptical", "lengthRadius": 1 })),
        ("anim.bone.parent.set", json!({ "boneId": "X", "parentBoneId": null })),
    ]
}

fn with_node(v: &Value, node: &str) -> Value {
    serde_json::from_str(&v.to_string().replace("\"X\"", &json!(node).to_string())).unwrap()
}

#[test]
fn every_precheck_answers_what_its_handler_answers_over_every_node_kind() {
    let mut cells = 0;
    let mut refused = 0;
    for (id, template) in templates() {
        for (kind, node) in KINDS {
            let params = with_node(&template, node);
            let h = fixture();
            let dry = with(&h, id, params.clone(), InvokeOptions { dry_run: true, ..InvokeOptions::default() });
            let real = run(&h, id, params.clone());
            let code = |e: &Option<tt_registry::CommandError>| e.as_ref().map(|e| e.code.clone());
            assert_eq!(code(&dry.error), code(&real.error), "{id} on a {kind}: {params}: the dry run against the run");
            if let Some(e) = &real.error {
                assert_ne!(e.code, "internal", "{id} on a {kind}: {e:?}");
                refused += 1;
            }
            cells += 1;
        }
    }
    println!("{cells} cells, {refused} refused alike in the dry run and the run");
    assert!(refused > 0 && refused < cells, "the matrix has both refusals and successes");
}
