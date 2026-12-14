//! M6 C6.3a fix round, ruling F-118 item 1: what opening a file that breaks 05 §13.1's structure does. The sample saved
//! as a folder, its scene tree edited on disk, then loaded.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tt_persist::container::{BlobData, Blobs, Form};
use tt_persist::load::{LoadOptions, Preserved, blob_refs, load};
use tt_persist::save::{SaveInput, save};

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("tt-c63a-structure-{}", tt_persist::fsx::random_token(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sample_folder(dir: &Path) -> PathBuf {
    let doc = tt_model::fixture::sample_document(1).unwrap();
    let mut blobs = Blobs::default();
    for (entry, _, _, _) in blob_refs(&doc) {
        blobs.insert(entry.clone(), BlobData::Bytes(Arc::new(format!("bytes of {entry}").into_bytes())));
    }
    let p = dir.join("S.animpkg");
    let pres = Preserved::default();
    let input = SaveInput {
        doc: &doc,
        preserved: &pres,
        blobs: &blobs,
        session: None,
        saved_at: "2026-12-07T12:00:00.000Z".into(),
    };
    save(&p, Form::Folder, &input, None, false).unwrap();
    p
}

fn read_json(root: &Path, entry: &str) -> Value {
    serde_json::from_slice(&std::fs::read(entry.split('/').fold(root.to_path_buf(), |p, s| p.join(s))).unwrap())
        .unwrap()
}

fn write_json(root: &Path, entry: &str, v: &Value) {
    let p = entry.split('/').fold(root.to_path_buf(), |p, s| p.join(s));
    std::fs::write(p, tt_model::canonical::to_canonical_string(v).unwrap()).unwrap();
}

/// The scene entry holding element `name` and the element's id.
fn scene_entry(root: &Path, name: &str) -> (String, String) {
    let idx = tt_persist::container::FolderIndex::scan(root, Default::default()).unwrap();
    let el =
        idx.files().keys().find(|k| k.contains("/elements/") && read_json(root, k)["name"] == name).unwrap().clone();
    let id = read_json(root, &el)["id"].as_str().unwrap().to_owned();
    let scene = idx
        .files()
        .keys()
        .find(|k| k.ends_with("/scene.json") && read_json(root, k).to_string().contains(&id))
        .unwrap()
        .clone();
    (scene, id)
}

/// Removes node `id` from a tree (JSON), returning it.
fn take(nodes: &mut Vec<Value>, id: &str) -> Option<Value> {
    if let Some(i) = nodes.iter().position(|n| n["id"] == id) {
        return Some(nodes.remove(i));
    }
    nodes.iter_mut().find_map(|n| n["children"].as_array_mut().and_then(|c| take(c, id)))
}

/// A bone moved out of its bone group to the scene's top level: the file opens, repaired; the bone is removed from the
/// scene and its content kept in the scene's ext (as a parameter element outside its effect is, REP-02), and the load
/// report names it under `tree.invalid`.
#[test]
fn a_bone_outside_a_bone_group_is_repaired_on_open() {
    let dir = tmp();
    let folder = sample_folder(&dir);
    let (scene, arm) = scene_entry(&folder, "Arm");
    let mut s = read_json(&folder, &scene);
    let mut tree = s["tree"].as_array().cloned().unwrap();
    let node = take(&mut tree, &arm).unwrap();
    tree.push(node);
    s["tree"] = json!(tree);
    write_json(&folder, &scene, &s);
    let loaded = load(&folder, &LoadOptions::default());
    match &loaded {
        Ok(l) => {
            println!(
                "OPENED repaired={} issues={:?}",
                l.repaired,
                l.report.issues.iter().map(|i| &i.code).collect::<Vec<_>>()
            );
            assert!(
                l.doc.issues().iter().all(|i| i.severity != tt_model::document::Severity::Error),
                "a valid document"
            );
            assert!(l.report.issues.iter().any(|i| i.code == "tree.invalid" && i.repaired), "{:?}", l.report.issues);
            let id = tt_model::Id::parse(&arm).unwrap();
            assert!(l.doc.element(&id).is_none(), "the misplaced bone is not an element of the scene");
        }
        Err(e) => panic!("the file did not open: {e:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A peg moved under a bone: the file opens, repaired; the peg is at the scene's top level (moved out of the skeleton's
/// bone group), and the bone keeps its place.
#[test]
fn a_foreign_node_under_a_bone_moves_to_the_top_level_on_open() {
    let dir = tmp();
    let folder = sample_folder(&dir);
    let (scene, arm) = scene_entry(&folder, "Arm");
    let (_, peg) = scene_entry(&folder, "Bob-P");
    let mut s = read_json(&folder, &scene);
    let mut tree = s["tree"].as_array().cloned().unwrap();
    let node = take(&mut tree, &peg).unwrap();
    fn put_under(nodes: &mut [Value], id: &str, node: &Value) -> bool {
        for n in nodes.iter_mut() {
            if n["id"] == id {
                n["children"].as_array_mut().unwrap().push(node.clone());
                return true;
            }
            if n["children"].as_array_mut().is_some_and(|c| put_under(c, id, node)) {
                return true;
            }
        }
        false
    }
    assert!(put_under(&mut tree, &arm, &node));
    s["tree"] = json!(tree);
    write_json(&folder, &scene, &s);
    let l = load(&folder, &LoadOptions::default()).unwrap();
    assert!(l.doc.issues().iter().all(|i| i.severity != tt_model::document::Severity::Error), "a valid document");
    assert!(l.report.issues.iter().any(|i| i.code == "tree.invalid" && i.repaired), "{:?}", l.report.issues);
    let doc_scene = l.doc.scene_of(&tt_model::Id::parse(&peg).unwrap()).cloned().unwrap();
    let top: Vec<String> = l.doc.scene(&doc_scene).unwrap().tree().iter().map(|n| n.id.as_str().to_owned()).collect();
    assert!(top.contains(&peg), "the peg at the top level: {top:?}");
    assert!(l.doc.element(&tt_model::Id::parse(&arm).unwrap()).is_some(), "the bone kept");
    let _ = std::fs::remove_dir_all(&dir);
}
