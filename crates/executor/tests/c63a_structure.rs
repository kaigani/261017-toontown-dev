//! M6 C6.3a fix round, ruling F-118 item 1 (C63A-R1-01): 05 §13.1's structure is an invariant of the document. Every
//! registered command whose examples name an element runs with each of five nodes of a skeleton put where the example
//! names one: a bone, the bone group, the skin group, the skeleton and a skin element, once as the node moved or acted
//! on and once as the target (a parent, an `above`, a parent bone). Each run is on a fresh fixture. None may answer
//! `internal`; after each, and after the undo of each that committed, the test's own reading of 05 §13.1 holds:
//!
//! - "bones of a chain are nested (child under parent); freestanding bones sit directly under the bone group" (05 lines
//!   917-918): a bone's parent is a bone or a bone group, and only bones are there;
//! - "a skin group — the drawing and image elements deformed by the bones" (05 line 919);
//! - "In the Timeline it contains: a bone group … a skin group" (05 line 916): a skeleton holds exactly the two.
//!
//! `TT_STRUCTURE_TABLE=<path>` writes the table of what each command answered (the fix round's handoff has it).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::collections::BTreeMap;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Invocation, Origin};
use tt_model::entities::element::{ElementType, ParamSlot};
use tt_model::entities::scene::TreeNode;

const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

/// Keys naming the node a command targets (a parent, a place), not the node it acts on.
fn is_target_key(k: &str) -> bool {
    let k = k.to_ascii_lowercase();
    ["parent", "target", "above", "below", "before", "after", "into", "under"].iter().any(|w| k.contains(w))
}

fn is_ref(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.starts_with("scene:") || s.starts_with("el_"))
}

/// The fixture: the Rig skeleton (its Arm bone) with Bob in its skin. The five nodes by kind.
fn rig() -> (ExecutorHandle, BTreeMap<&'static str, String>) {
    let h = fixture();
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId": RIG, "elementIds": [BOB]}));
    let doc = h.snapshot().unwrap().unwrap();
    let rig = id(&h, RIG);
    let scene = doc.scene_of(&tt_model::Id::parse(&rig).unwrap()).cloned().unwrap();
    let tree = doc.scene(&scene).unwrap().tree();
    let mut nodes = BTreeMap::new();
    fn find<'t>(nodes: &'t [TreeNode], id: &str) -> Option<&'t TreeNode> {
        nodes.iter().find_map(|n| if n.id.as_str() == id { Some(n) } else { find(&n.children, id) })
    }
    let rig_node = find(tree, &rig).unwrap();
    for c in &rig_node.children {
        let e = doc.element(&c.id).unwrap();
        match e.slot() {
            Some(ParamSlot::Bones) => {
                nodes.insert("bone group", c.id.as_str().to_owned());
                nodes.insert("bone", c.children[0].id.as_str().to_owned());
            }
            Some(ParamSlot::Skin) => {
                nodes.insert("skin group", c.id.as_str().to_owned());
                nodes.insert("skin element", c.children[0].id.as_str().to_owned());
            }
            _ => {}
        }
    }
    nodes.insert("skeleton", rig);
    (h, nodes)
}

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

/// 05 §13.1, read by the test: the violations in every scene of the document.
fn violations(h: &ExecutorHandle) -> Vec<String> {
    let doc = h.snapshot().unwrap().unwrap();
    let mut out = Vec::new();
    fn walk(
        doc: &tt_model::document::Document,
        nodes: &[TreeNode],
        parent: Option<&tt_model::Id>,
        out: &mut Vec<String>,
    ) {
        for n in nodes {
            let Some(e) = doc.element(&n.id) else { continue };
            let p = parent.and_then(|p| doc.element(p));
            let p_kind = p.map(|p| (*p.element_type(), *p.slot()));
            let bone_place =
                matches!(p_kind, Some((ElementType::Bone, _) | (ElementType::EffectParameter, Some(ParamSlot::Bones))));
            let t = *e.element_type();
            if t == ElementType::Bone && !bone_place {
                out.push(format!("a bone ({}) outside a bone group", n.id));
            }
            if bone_place && t != ElementType::Bone {
                out.push(format!("a {} ({}) in a bone group or under a bone", t.as_str(), n.id));
            }
            if matches!(p_kind, Some((ElementType::EffectParameter, Some(ParamSlot::Skin))))
                && !matches!(t, ElementType::Drawing | ElementType::Image)
            {
                out.push(format!("a {} ({}) in a skin group", t.as_str(), n.id));
            }
            if t == ElementType::Skeleton {
                let slots: Vec<_> = n.children.iter().map(|c| doc.element(&c.id).and_then(|c| *c.slot())).collect();
                let ok = slots.len() == 2
                    && slots.contains(&Some(ParamSlot::Bones))
                    && slots.contains(&Some(ParamSlot::Skin));
                if !ok {
                    out.push(format!("skeleton {} without exactly its two groups", n.id));
                }
            }
            walk(doc, &n.children, Some(&n.id), out);
        }
    }
    for s in doc.scenes() {
        walk(&doc, s.tree(), None, &mut out);
    }
    out
}

/// Every command id and its examples' parameters.
fn commands(h: &ExecutorHandle) -> Vec<(String, Vec<Value>)> {
    h.list_commands(Origin::User)
        .unwrap()
        .iter()
        .filter_map(|c| {
            let id = c["id"].as_str()?.to_owned();
            let d = h.describe_command(&id)?;
            let examples: Vec<Value> =
                d["examples"].as_array().cloned().unwrap_or_default().iter().map(|e| e["params"].clone()).collect();
            Some((id, examples))
        })
        .collect()
}

/// `params` with every element reference in a key of `role` (`moved` or `target`) replaced by `node`; `None` when the
/// example has no such key.
fn substituted(params: &Value, role: &str, node: &str) -> Option<Value> {
    let mut p = params.clone();
    let obj = p.as_object_mut()?;
    let mut any = false;
    for (k, v) in obj.iter_mut() {
        if is_target_key(k) != (role == "target") {
            continue;
        }
        if is_ref(v) {
            *v = json!(node);
            any = true;
        } else if let Some(a) = v.as_array_mut()
            && !a.is_empty()
            && a.iter().all(is_ref)
        {
            *a = vec![json!(node)];
            any = true;
        }
    }
    any.then_some(p)
}

#[test]
fn every_command_keeps_the_skeleton_structure() {
    let (h0, _) = rig();
    assert!(violations(&h0).is_empty(), "the fixture holds the structure: {:?}", violations(&h0));
    let mut table: Vec<String> = Vec::new();
    let mut runs = 0;
    let mut broken = Vec::new();
    for (cmd, examples) in commands(&h0) {
        // Commands that leave the document (project files, the process, the network) are not node commands.
        if ["project.", "agent.", "app.quit", "file.", "export.", "render.", "job."].iter().any(|p| cmd.starts_with(p))
        {
            continue;
        }
        let Some(example) = examples.first() else { continue };
        for role in ["moved", "target"] {
            for kind in ["bone", "bone group", "skin group", "skeleton", "skin element"] {
                let (h, nodes) = rig();
                let Some(params) = substituted(example, role, &nodes[kind]) else { continue };
                runs += 1;
                let env = h.invoke(Invocation::user(&cmd, params.clone()));
                let answer = match &env.error {
                    Some(e) => {
                        assert_ne!(e.code, "internal", "{cmd} ({role} = {kind}) {params}: {e:?}");
                        e.code.clone()
                    }
                    None => "ok".to_owned(),
                };
                let v = violations(&h);
                if !v.is_empty() {
                    broken.push(format!("{cmd} ({role} = {kind}): {v:?}"));
                }
                if env.error.is_none() && env.undo.is_some() {
                    let undone = h.invoke(Invocation::user("edit.undo", json!({})));
                    assert!(undone.error.is_none(), "{cmd}: undo: {:?}", undone.error);
                    let v = violations(&h);
                    if !v.is_empty() {
                        broken.push(format!("{cmd} ({role} = {kind}), undone: {v:?}"));
                    }
                }
                table.push(format!("| `{cmd}` | {role} | {kind} | {answer} |"));
            }
        }
    }
    if let Ok(path) = std::env::var("TT_STRUCTURE_TABLE") {
        let mut text = String::from("| Command | Role | Node | Answer |\n|---|---|---|---|\n");
        text.push_str(&table.join("\n"));
        text.push('\n');
        std::fs::write(path, text).unwrap();
    }
    println!("{runs} runs over {} rows", table.len());
    assert!(runs > 200, "the walk reached the commands: {runs}");
    assert!(broken.is_empty(), "the structure broken by:\n{}", broken.join("\n"));
}
