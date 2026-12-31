//! The window's corpus of form 1.10 (`docs/canvas-format.md` §20.3, rule R29): one Drawing view answer per kind of the
//! Edit Texture tool's manipulator, written by the kernel. The window's decoder reads these files in Vitest
//! (`desktop/src/canvas/scene.test.ts`); this test keeps them the kernel's answers. `TT_UPDATE_GOLDEN=1 cargo test -p
//! tt-executor --test c71_gesture corpus` rewrites them.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::support::*;

fn corpus(name: &str) -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata/scene/valid").join(name)
}

/// The members of a JSON object, sorted.
fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    k.sort();
    k
}

/// A corpus file, the zone it selects and the manipulator's kind.
type Case = (&'static str, fn(&Zones) -> String, &'static str);

#[test]
fn the_corpus_answers_of_form_1_10_are_the_kernels() {
    let cases: [Case; 3] = [
        ("drawing-1.10-linear.json", |z| z.linear.clone(), "linearGradient"),
        ("drawing-1.10-radial.json", |z| z.radial.clone(), "radialGradient"),
        ("drawing-1.10-texture.json", |z| z.texture.clone(), "texture"),
    ];
    let update = std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1");
    for (name, pick, kind) in cases {
        let (h, z) = selected(pick);
        // The answer as the shell sends it (desktop/src-tauri/src/ipc.rs `window_value`): planed, uncut, numbered.
        let (built, seq) = h.canvas_scene_numbered("drawingView").unwrap();
        let mut answer = json!({ "generation": 1, "scene": built });
        tt_executor::canvas::plane_answer(&mut answer["scene"]);
        tt_executor::canvas::cut_answer(&mut answer["scene"], None);
        answer["scene"]["buildSeq"] = json!(seq);
        let scene = answer["scene"].clone();
        assert_eq!(scene["sceneForm"], json!(tt_executor::canvas::SCENE_FORM), "{name}");
        let fm = &scene["fillMapping"];
        assert_eq!((fm["kind"].clone(), fm["objectId"].clone()), (json!(kind), json!(pick(&z))), "{name}");
        if update {
            // A Drawing view answer has the same members in every form since: the files stay form 1.10's.
            answer["scene"]["sceneForm"] = json!("1.10");
            let text = serde_json::to_string_pretty(&answer).unwrap() + "\n";
            std::fs::write(corpus(name), text).unwrap();
            continue;
        }
        let want: Value = serde_json::from_str(&std::fs::read_to_string(corpus(name)).unwrap()).unwrap();
        let want = &want["scene"];
        assert_eq!(keys(&scene), keys(want), "{name}: the scene's members");
        let wfm = &want["fillMapping"];
        assert_eq!(keys(fm), keys(wfm), "{name}: the manipulator's members");
        // Ids are minted per run; the kind, the matrix and the lock are the kernel's, exactly.
        for m in ["kind", "matrix", "locked"] {
            assert_eq!(fm[m], wfm[m], "{name}: fillMapping.{m}");
        }
        assert_eq!(wfm["objectId"].as_str().map(str::is_empty), Some(false), "{name}");
        assert_eq!(wfm["drawingId"].as_str().map(str::is_empty), Some(false), "{name}");
    }
}
