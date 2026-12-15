//! The common contract for C7.1's palette mutations (the drawing contract of `c23_contracts` is for drawings; these
//! change palettes, styles, scene style maps and a project flag): a dry run writes nothing; a stale expected revision
//! is refused and writes nothing; a batch whose second step fails rolls the first back; the call is one revision; undo
//! restores the exact colour state and redo re-applies it; the saved and reopened project reads back the same. The two
//! that change no document (export writes a file, swatch names are a setting) leave the revision and the history.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Invocation, InvokeOptions, Origin};

use crate::c13_support;
use crate::common::*;
use crate::support::*;

/// Every colour fact a palette mutation can change: the palettes (revisions dropped), every scene's style map and the
/// auto colour update flag.
fn state(h: &ExecutorHandle) -> Value {
    let mut v = colour_state(h);
    let scenes = ok(h, "doc.object.find", json!({ "type": "scene", "limit": 100 }))["items"].clone();
    let maps: Vec<Value> = scenes
        .as_array()
        .unwrap()
        .iter()
        .map(|s| ok(h, "colour.sceneStyles.get", json!({ "sceneId": s["id"] }))["styles"].clone())
        .collect();
    v["allSceneStyles"] = json!(maps);
    let project = ok(h, "doc.object.find", json!({ "type": "project", "limit": 1 }))["items"][0]["id"].clone();
    v["autoColourUpdate"] = get(h, project.as_str().unwrap())["autoColourUpdate"].clone();
    v
}

/// The palette file the import case reads, written by an export on a fixture of its own.
fn palette_file(dir: &std::path::Path) -> String {
    let path = dir.join("main.animpal").to_string_lossy().into_owned();
    ok(&fixture(), "colour.palette.export", json!({ "paletteIds": [MAIN], "path": path }));
    path
}

fn cases(file: &str) -> Vec<(&'static str, Value)> {
    vec![
        ("colour.palette.create", json!({ "name": "Props" })),
        (
            "colour.palette.set",
            json!({ "paletteId": EFFECTS, "palette": {
            "styles": [{ "id": "sty_01K742SG0BHZ6HZ10GCCZF61NC", "name": "Default" }],
            "swatches": [{ "name": "Spark", "kind": "solid", "values": { "sty_01K742SG0BHZ6HZ10GCCZF61NC": { "rgba": "#FFEE00FF" } } }] } }),
        ),
        ("colour.palette.duplicate", json!({ "paletteId": MAIN })),
        ("colour.palette.rename", json!({ "paletteId": EFFECTS, "name": "FX" })),
        ("colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true })),
        ("colour.palette.import", json!({ "path": file })),
        ("colour.style.duplicate", json!({ "paletteId": MAIN, "name": "Dusk" })),
        ("colour.style.rename", json!({ "paletteId": MAIN, "styleId": st("Night"), "name": "Evening" })),
        ("colour.style.delete", json!({ "paletteId": MAIN, "styleId": st("Night") })),
        ("colour.style.select", json!({ "paletteId": MAIN, "styleId": st("Day") })),
        ("colour.swatch.create", json!({ "paletteId": MAIN, "value": { "rgba": "#FF8000FF" } })),
        ("colour.swatch.set", json!({ "colourId": sw("Skin"), "rgba": "#FFE0C8FF" })),
        ("colour.swatch.delete", json!({ "colourId": sw("Glow") })),
        ("colour.swatch.move", json!({ "colourId": sw("Ink"), "index": 0 })),
        ("colour.tintOffset.apply", json!({ "paletteId": MAIN, "red": -40, "green": -40, "blue": -40 })),
        ("colour.tintBlend.apply", json!({ "paletteId": MAIN, "colour": "#102060FF", "blending": 25 })),
        ("colour.autoColourUpdate.set", json!({ "enabled": true })),
    ]
}

/// The palette mutations `c23_contracts` leaves to this module, by name (kept equal to its list).
pub const PALETTE_MUTATIONS: &[&str] = &[
    "colour.autoColourUpdate.set",
    "colour.palette.create",
    "colour.palette.delete",
    "colour.palette.duplicate",
    "colour.palette.export",
    "colour.palette.import",
    "colour.palette.rename",
    "colour.palette.set",
    "colour.style.delete",
    "colour.style.duplicate",
    "colour.style.rename",
    "colour.style.select",
    "colour.swatch.create",
    "colour.swatch.delete",
    "colour.swatch.move",
    "colour.swatch.set",
    "colour.swatchNames.set",
    "colour.tintBlend.apply",
    "colour.tintOffset.apply",
];

#[test]
fn every_palette_mutation_keeps_the_common_contract() {
    let dir = c13_support::tmp();
    let file = palette_file(&dir);
    for (i, (cmd, params)) in cases(&file).into_iter().enumerate() {
        let h = fixture();
        let main = palette_id(&h, MAIN);
        let (before, start, steps) = (state(&h), rev(&h), history(&h));
        let dry = h.invoke(Invocation {
            command: cmd.into(),
            params: params.clone(),
            options: InvokeOptions { dry_run: true, ..Default::default() },
            origin: Origin::User,
        });
        assert!(dry.is_ok(), "{cmd} dry run: {:?}", dry.error);
        assert_eq!((rev(&h), state(&h)), (start, before.clone()), "{cmd}: a dry run writes nothing");
        let mut stale = InvokeOptions::default();
        stale.expect_rev.insert(main.clone(), 0);
        let refused = with(&h, cmd, params.clone(), stale);
        assert_eq!(refused.error.map(|e| e.code), Some("rev.conflict".to_owned()), "{cmd}: stale expectRev");
        assert_eq!((rev(&h), state(&h)), (start, before.clone()), "{cmd}: the refusal writes nothing");
        let failed = batch(
            &h,
            json!({ "label": "contract rollback", "steps": [{ "id": cmd, "params": params.clone() },
                { "id": "colour.swatch.move", "params": { "colourId": sw("Skin"), "index": 99 } }] }),
        );
        assert!(!failed.is_ok(), "{cmd}: the batch must fail");
        assert_eq!((rev(&h), state(&h), history(&h)), (start, before.clone(), steps), "{cmd}: rolled back");
        ok(&h, cmd, params.clone());
        assert_eq!(rev(&h), start + 1, "{cmd}: one revision");
        let after = state(&h);
        assert_ne!(after, before, "{cmd} changed the colour state");
        ok(&h, "edit.undo", json!({}));
        assert_eq!(state(&h), before, "{cmd}: undo restores the colour state");
        ok(&h, "edit.redo", json!({}));
        assert_eq!(state(&h), after, "{cmd}: redo re-applies it");
        let package = dir.join(format!("c71-{i}.animpkg"));
        c13_support::job_ok(&h, "project.saveAs", json!({ "path": package.to_string_lossy() }));
        drop(h);
        let h2 = c13_support::spawn(&dir.join(format!("prefs-{i}")));
        c13_support::job_ok(&h2, "project.open", json!({ "path": package.to_string_lossy() }));
        assert_eq!(state(&h2), after, "{cmd}: the saved project reads back the same");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_and_swatch_names_change_no_document() {
    let dir = c13_support::tmp();
    let h = fixture();
    let (start, steps, before) = (rev(&h), history(&h), state(&h));
    let path = dir.join("out.animpal");
    ok(&h, "colour.palette.export", json!({ "paletteIds": [MAIN], "path": path.to_string_lossy() }));
    assert!(path.is_file());
    ok(&h, "colour.swatchNames.set", json!({ "visible": false }));
    assert_eq!((rev(&h), history(&h), state(&h)), (start, steps, before));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The implemented colour actions that are not palette mutations, each with the contract that covers it (finding
/// C71A-R1SA-11 / ruling G-17 item 10: the list check must see a command missing from both lists).
const OTHER_COLOUR_ACTIONS: &[(&str, &str)] = &[
    ("colour.fillMapping.set", "changes a drawing's zones: the drawing contract of c23_contracts"),
    ("colour.gap.close", "changes a drawing: the drawing contract of c23_contracts"),
    ("colour.paint.apply", "changes a drawing: the drawing contract of c23_contracts"),
    ("colour.paint.remove", "changes a drawing: the drawing contract of c23_contracts"),
    ("colour.paintUnpainted.apply", "changes a drawing: the drawing contract of c23_contracts"),
    ("colour.recolour.apply", "changes drawings: the drawing contract of c23_contracts"),
    ("colour.recovery.run", "recreates swatches from drawings' copies: c23_contracts, and c71 missing_render"),
    ("colour.selection.apply", "changes a drawing: the drawing contract of c23_contracts"),
];

#[test]
fn the_list_equals_the_implemented_palette_actions() {
    let registry = tt_executor::registry().unwrap();
    let mut actions: Vec<&str> = registry
        .entries()
        .filter(|e| e.id().starts_with("colour."))
        .filter(|e| e.status() == tt_registry::Status::Implemented)
        .filter(|e| matches!(e.spec.kind, tt_registry::Kind::Action | tt_registry::Kind::Toggle))
        .map(|e| e.id())
        .filter(|id| !OTHER_COLOUR_ACTIONS.iter().any(|(o, _)| o == id))
        .collect();
    actions.sort_unstable();
    assert_eq!(actions, PALETTE_MUTATIONS, "every implemented colour action is listed here or in OTHER_COLOUR_ACTIONS");
    // Each named exception is itself an implemented colour action, so the second list cannot go stale.
    for (id, _) in OTHER_COLOUR_ACTIONS {
        let e = registry.entries().find(|e| e.id() == *id).unwrap_or_else(|| panic!("{id} is declared"));
        assert_eq!(e.status(), tt_registry::Status::Implemented, "{id}");
        assert!(matches!(e.spec.kind, tt_registry::Kind::Action | tt_registry::Kind::Toggle), "{id} is an action");
    }
}
