//! M8 C8.1b kernel rows. Ruling H-9: `sound.editorDirty` is an asks-user refusal. While the sound element editor holds
//! edits of one element, Edit Sound on another stays enabled (every menu item, the palette's and Properties' buttons,
//! the Timeline's double-click reach it), and the call is refused with the reason the window asks about; the agent's
//! form of the refusal is as before.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Map, Value, json};

const SOUND: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const MUSIC: &str = "scene:\"Intro\"/element:\"Music\"";
const P1: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";

fn edit_sound(element: &str) -> (String, Map<String, Value>) {
    let mut p = Map::new();
    p.insert("elementId".into(), json!(element));
    ("sound.editor.open".to_owned(), p)
}

#[test]
fn edit_sound_stays_enabled_while_the_editor_holds_another_elements_edits_and_the_call_asks() {
    let h = fixture();
    ok(&h, "element.create", json!({ "type": "sound", "name": "Music", "sceneId": "scene:\"Intro\"" }));
    ok(&h, "sound.editor.open", json!({ "elementId": SOUND }));
    ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 11 }));
    let held = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!(held["dirty"], true);
    let a = h.availability(vec![edit_sound(MUSIC), edit_sound(SOUND)]).unwrap();
    assert!(a[0].enabled, "Edit Sound on Music is offered: the window asks ({:?})", a[0].reason);
    assert!(a[1].enabled);
    // The call is refused with what the window's question needs; nothing changes.
    let e = err(&h, "sound.editor.open", json!({ "elementId": MUSIC }));
    assert_eq!(
        (e.code.as_str(), e.details["needs_confirmation"]["reason"].as_str(), e.details["elementId"].as_str()),
        ("sound.editorDirty", Some("sound.editorDirty"), held["elementId"].as_str())
    );
    assert_eq!(ok(&h, "sound.editor.state.get", json!({})), held, "the editor and its edits as they were");
    // The window's Discard: the editor is closed without its edits, then opened on Music.
    ok(&h, "sound.editor.close", json!({ "commit": false }));
    ok(&h, "sound.editor.open", json!({ "elementId": MUSIC }));
    assert_ne!(ok(&h, "sound.editor.state.get", json!({}))["elementId"], held["elementId"]);
    assert_eq!(ok(&h, "sound.placement.get", json!({ "placementId": P1 }))["startFrame"], 1, "discarded");
}

#[test]
fn an_import_names_its_element_after_the_file_valid_and_unique_in_the_scene() {
    // 07 line 156: a new element named after the file. Two files of one name (from two folders) make "voice" and
    // "voice-2", not an `element.nameDuplicate`; characters an element name may not hold become `_`.
    let h = fixture();
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("tt-c81b-names-{}-{n}", std::process::id()));
    let (a, b) = (root.join("a"), root.join("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(a.join("voice.wav"), line_wav(1)).unwrap();
    std::fs::write(b.join("voice.wav"), line_wav(2)).unwrap();
    std::fs::write(a.join("take.01.wav"), line_wav(3)).unwrap();
    let import = |path: std::path::PathBuf| {
        let r =
            ok(&h, "sound.import", json!({ "path": path.to_string_lossy(), "frame": 1, "sceneId": "scene:\"Intro\"" }));
        ok(&h, "element.get", json!({ "elementId": r["elementId"] }))["name"].as_str().unwrap().to_owned()
    };
    let names = [import(a.join("voice.wav")), import(b.join("voice.wav")), import(a.join("take.01.wav"))];
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(names, ["voice", "voice-2", "take_01"]);
}

/// The main menu's Element › Edit Sound and Element › Import Sound… (07 lines 368 and 156): their references leave the
/// target open, and the GUI's completion names the current element and the current scene, so the window neither asks
/// for a parameter nor fills the current sound element; a target the reference names is kept.
#[test]
fn the_main_menus_edit_sound_and_import_sound_are_completed_with_the_current_element_and_scene() {
    let h = fixture();
    let sound = ok(&h, "doc.object.resolve", json!({ "refs": [SOUND] }))["items"][0]["id"].as_str().unwrap().to_owned();
    let scene = ok(&h, "app.state.get", json!({}))["scene"]["id"].as_str().unwrap().to_owned();
    ok(&h, "app.context.set", json!({ "elementId": SOUND, "frame": 1 }));
    let completed = |command: &str, params: Value| match h
        .complete_reference(command, params.as_object().cloned().unwrap())
        .unwrap()
    {
        tt_executor::host::KeyResolution::Command { params, enabled, dialog, .. } => (params, enabled, dialog),
        other => panic!("{other:?}"),
    };
    assert_eq!(completed("sound.editor.open", json!({})), (json!({ "elementId": sound }), true, false));
    // The file is still to be chosen: the window's Import Sound flow asks for it with the file chooser.
    assert_eq!(completed("sound.import", json!({})), (json!({ "sceneId": scene }), true, true));
    assert_eq!(completed("sound.editor.open", json!({ "elementId": MUSIC })).0, json!({ "elementId": MUSIC }));
    assert_eq!(completed("sound.import", json!({ "elementId": SOUND })).0, json!({ "elementId": SOUND }));
}
