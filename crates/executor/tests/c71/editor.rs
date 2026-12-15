//! Design note 1 §4.7 and G-5 condition 1 in the kernel: the window commands' state and notices; an editor or tint
//! dialog whose target is deleted is closed by the settle pass; none of them is an undo step.

use serde_json::json;

use crate::common::*;
use crate::support::*;

#[test]
fn opening_and_closing_the_editor_notifies_the_window_and_adds_no_step() {
    let h = fixture();
    let steps = history(&h);
    let ev = events(&h, || {
        ok(&h, "colour.editor.open", json!({ "colourId": sw("Sky") }));
    });
    let open = named(&ev, "shell.colourEditor");
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["open"], true);
    assert_eq!(open[0]["colourId"], json!(colour_id(&h, &sw("Sky"))));
    assert_eq!(open[0]["styleId"], json!(style_id(&h, MAIN, "Night")), "the current scene's style");
    let ev = events(&h, || {
        ok(&h, "colour.editor.close", json!({ "commit": false }));
    });
    assert_eq!(named(&ev, "shell.colourEditor"), [&json!({ "open": false, "commit": false })]);
    // Closing a closed editor says nothing.
    let ev = events(&h, || {
        ok(&h, "colour.editor.close", json!({}));
    });
    assert!(named(&ev, "shell.colourEditor").is_empty(), "{ev:?}");
    assert_eq!(history(&h), steps);
}

#[test]
fn deleting_the_edited_colour_closes_the_editor_without_committing() {
    let h = fixture();
    ok(&h, "colour.editor.open", json!({ "colourId": sw("Glow") }));
    let glow = colour_id(&h, &sw("Glow"));
    let ev = events(&h, || {
        ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Glow") }));
    });
    assert_eq!(named(&ev, "shell.colourEditor"), [&json!({ "open": false, "commit": false, "deleted": glow })]);
    // Its palette going closes it too.
    ok(&h, "colour.editor.open", json!({ "colourId": "palette:\"Effects\"/swatch:\"White\"" }));
    let ev = events(&h, || {
        ok(&h, "colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true }));
    });
    assert_eq!(named(&ev, "shell.colourEditor").len(), 1, "{ev:?}");
    assert_eq!(named(&ev, "shell.colourEditor")[0]["open"], false);
}

#[test]
fn the_tint_dialog_follows_its_style() {
    let h = fixture();
    let ev = events(&h, || {
        ok(&h, "colour.tintDialog.open", json!({ "mode": "blend" }));
    });
    let n = named(&ev, "shell.tintDialog");
    assert_eq!(n.len(), 1);
    assert_eq!((&n[0]["open"], &n[0]["mode"]), (&json!(true), &json!("blend")));
    assert_eq!(n[0]["styleId"], json!(style_id(&h, MAIN, "Night")));
    let night = style_id(&h, MAIN, "Night");
    let ev = events(&h, || {
        ok(&h, "colour.style.delete", json!({ "paletteId": MAIN, "styleId": night }));
    });
    assert_eq!(named(&ev, "shell.tintDialog"), [&json!({ "open": false })]);
}

#[test]
fn swatch_names_are_a_setting_not_a_step() {
    let h = fixture();
    let steps = history(&h);
    let ev = events(&h, || {
        assert_eq!(ok(&h, "colour.swatchNames.set", json!({ "visible": false })), json!({ "visible": false }));
    });
    assert_eq!(named(&ev, "shell.colourNames"), [&json!({ "visible": false })]);
    let ev = events(&h, || {
        ok(&h, "colour.swatchNames.set", json!({ "visible": false }));
    });
    assert!(named(&ev, "shell.colourNames").is_empty(), "no notice without a change");
    assert_eq!(history(&h), steps);
}

/// Design note 3 §2 (SI-254): Show / Hide Names is a toggle of the host's reader. A reference that leaves `visible` open
/// completes to the next state, and its check mark is the names' state, the answer an attached agent reads too.
#[test]
fn show_names_completes_to_its_next_state_and_is_checked_when_shown() {
    let h = fixture();
    let facts = |params: serde_json::Value| {
        let p = params.as_object().cloned().unwrap_or_default();
        h.availability(vec![("colour.swatchNames.set".to_owned(), p)]).unwrap().remove(0)
    };
    let shown = facts(json!({}));
    assert_eq!(shown.checked, Some(true), "names are shown by default");
    assert_eq!(shown.params["visible"], false, "the next state hides them");
    ok(&h, "colour.swatchNames.set", json!({ "visible": false }));
    let hidden = facts(json!({}));
    assert_eq!(hidden.checked, Some(false));
    assert_eq!(hidden.params["visible"], true, "the next state shows them");
    // A reference that names the state keeps it.
    assert_eq!(facts(json!({ "visible": false })).params["visible"], false);
}

/// The Colour view menu's Auto Colour Update (03 §11.3) is a toggle of the same reader: checked when the project's flag
/// is on, completing to the other state; the change is the command's own undo step.
#[test]
fn auto_colour_update_completes_to_its_next_state_and_is_checked_when_on() {
    let h = fixture();
    let facts =
        || h.availability(vec![("colour.autoColourUpdate.set".to_owned(), Default::default())]).unwrap().remove(0);
    let off = facts();
    assert_eq!(off.checked, Some(false));
    assert_eq!(off.params["enabled"], true);
    ok(&h, "colour.autoColourUpdate.set", json!({ "enabled": true }));
    let on = facts();
    assert_eq!(on.checked, Some(true));
    assert_eq!(on.params["enabled"], false);
}

#[test]
fn a_failed_call_leaves_the_editor_as_it_was() {
    let h = fixture();
    ok(&h, "colour.editor.open", json!({ "colourId": sw("Sky") }));
    // An atomic batch whose second step fails rolls the first step's deletion back, and with it the closing.
    let env = batch(
        &h,
        json!({ "label": "Fails", "atomic": true, "steps": [
            { "id": "colour.swatch.delete", "params": { "colourId": sw("Sky") } },
            { "id": "colour.swatch.move", "params": { "colourId": sw("Ink"), "index": 99 } }
        ] }),
    );
    assert!(env.error.is_some());
    let ev = events(&h, || {
        ok(&h, "colour.editor.close", json!({ "commit": false }));
    });
    assert_eq!(named(&ev, "shell.colourEditor").len(), 1, "the editor was still open: {ev:?}");
}

/// 03 §6.3, lines 487-489: the open editor re-targets itself to a newly selected swatch, whoever selects it and however,
/// and to the style the scene shown now uses. The notice says it only follows, so the host does not raise its window.
#[test]
fn the_open_editor_follows_the_selected_swatch_and_its_shown_style() {
    let h = fixture();
    let id = |n: &str| colour_id(&h, &sw(n));
    let select = |n: &str| ok(&h, "colour.current.set", json!({ "colourId": sw(n) }));
    select("Skin");
    // Closed: nothing follows.
    let ev = events(&h, || drop(select("Ink")));
    assert!(named(&ev, "shell.colourEditor").is_empty(), "{ev:?}");
    // Opened on a swatch that is not the current one: it stays there while nothing is selected.
    ok(&h, "colour.editor.open", json!({ "colourId": sw("Sky") }));
    let ev = events(&h, || {
        ok(&h, "colour.swatch.set", json!({ "colourId": sw("Glow"), "name": "Shine" }));
        ok(&h, "colour.current.set", json!({ "colourId": sw("Ink") }));
    });
    assert!(named(&ev, "shell.colourEditor").is_empty(), "nothing newly selected: {ev:?}");
    // A swatch selected: the target moves, in the scene's style.
    let steps = history(&h);
    let ev = events(&h, || drop(select("Skin")));
    let night = style_id(&h, MAIN, "Night");
    let target = |c: &str, s: &str| json!({ "open": true, "follow": true, "paletteId": palette_id(&h, MAIN), "colourId": c, "styleId": s });
    assert_eq!(named(&ev, "shell.colourEditor"), [&target(&id("Skin"), &night)]);
    assert_eq!(history(&h), steps, "following is no step");
    // The scene takes another style of the palette: the editor follows it, on its swatch.
    let day = style_id(&h, MAIN, "Day");
    let ev = events(&h, || {
        ok(&h, "colour.style.select", json!({ "paletteId": MAIN, "styleId": day }));
    });
    assert_eq!(named(&ev, "shell.colourEditor"), [&target(&id("Skin"), &day)]);
    // A selection that fails moves nothing.
    let ev = events(&h, || {
        err(&h, "colour.current.set", json!({ "colourId": sw("None") }));
    });
    assert!(named(&ev, "shell.colourEditor").is_empty());
    // Closed again: nothing follows.
    ok(&h, "colour.editor.close", json!({}));
    let ev = events(&h, || drop(select("Ink")));
    assert!(named(&ev, "shell.colourEditor").is_empty());
}

/// Ruling G-28 item 1: a palette switch moves the editor with the current colour, and when no swatch is current any more
/// the editor commits and closes.
#[test]
fn the_open_editor_follows_a_palette_switch_and_closes_with_no_current_colour() {
    let h = fixture();
    ok(&h, "colour.current.set", json!({ "colourId": sw("Skin") }));
    ok(&h, "colour.editor.open", json!({}));
    let white = colour_id(&h, "palette:\"Effects\"/swatch:\"White\"");
    let ev = events(&h, || {
        ok(&h, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    });
    let n = named(&ev, "shell.colourEditor");
    assert_eq!((n.len(), &n[0]["colourId"], &n[0]["follow"]), (1, &json!(white), &json!(true)));
    ok(&h, "colour.palette.create", json!({ "name": "Bare", "swatches": [], "makeCurrent": false }));
    let ev = events(&h, || {
        ok(&h, "colour.palette.select", json!({ "paletteId": "palette:\"Bare\"" }));
    });
    assert!(ok(&h, "colour.current.get", json!({}))["colourId"].is_null(), "the palette is empty");
    assert_eq!(named(&ev, "shell.colourEditor"), [&json!({ "open": false, "commit": true })]);
}

fn by_agent(h: &tt_executor::ExecutorHandle, id: &str, params: serde_json::Value) {
    let origin = agent(&[tt_registry::Scope::Read, tt_registry::Scope::Edit]);
    let env = h.invoke(tt_executor::Invocation { command: id.into(), params, options: Default::default(), origin });
    assert!(env.error.is_none(), "{env:?}");
}

/// The steps of a person's editor session after it: how many more there are, and the top's label.
fn since(h: &tt_executor::ExecutorHandle, before: &(Vec<String>, u64)) -> (usize, String) {
    (history(h).0.len() - before.0.len(), last_label(h))
}

/// 03 §5.3, lines 424-425, and ruling G-28 item 2: the edits of one session are one step, the closing commit, which comes
/// after the editor closed or moved on, included; the next session is another step.
#[test]
fn one_session_of_the_editor_is_one_step() {
    let h = fixture();
    let (skin, ink) = (colour_id(&h, &sw("Skin")), colour_id(&h, &sw("Ink")));
    let set = |p: serde_json::Value| ok(&h, "colour.swatch.set", p);
    let night = style_id(&h, MAIN, "Night");
    let start = history(&h);
    ok(&h, "colour.current.set", json!({ "colourId": skin }));
    ok(&h, "colour.editor.open", json!({}));
    set(json!({ "colourId": skin, "deformable": true }));
    assert_eq!(since(&h, &start), (1, "Change Deformable Attribute".into()));
    set(json!({ "colourId": skin, "kind": "linearGradient" }));
    set(json!({ "colourId": skin, "kind": "radialGradient" }));
    assert_eq!(since(&h, &start), (1, "Edit Colour".into()), "the step names the widest of its edits");
    // Another swatch is selected: the last commit of the session left comes after the target moved.
    ok(&h, "colour.current.set", json!({ "colourId": ink }));
    set(json!({ "colourId": skin, "styleId": night, "name": "Crimson",
        "stops": [{ "position": 0, "rgba": "#FF0000FF" }, { "position": 1, "rgba": "#0000FFFF" }] }));
    assert_eq!(since(&h, &start).0, 1);
    set(json!({ "colourId": ink, "styleId": night, "rgba": "#010203FF" }));
    assert_eq!(since(&h, &start).0, 2, "another swatch is another session");
    ok(&h, "colour.editor.close", json!({}));
    set(json!({ "colourId": ink, "name": "Black" }));
    assert_eq!(since(&h, &start).0, 2, "the commit of the close");
    set(json!({ "colourId": ink, "name": "Blacker" }));
    assert_eq!(since(&h, &start).0, 3, "an edit with the editor closed is its own");
    // Two undos take the two sessions back whole.
    ok(&h, "edit.undo", json!({ "steps": 3 }));
    let s = ok(&h, "colour.swatch.get", json!({ "colourId": skin }))["swatch"].clone();
    assert_eq!((&s["name"], &s["kind"], &s["deformable"]), (&json!("Skin"), &json!("solid"), &json!(false)));
    ok(&h, "edit.redo", json!({}));
    let s = ok(&h, "colour.swatch.get", json!({ "colourId": skin }))["swatch"].clone();
    assert_eq!((&s["name"], &s["kind"], &s["deformable"]), (&json!("Crimson"), &json!("radialGradient"), &json!(true)));
}

/// Cancel sends the swatch as the session found it: the session's step came to nothing and is gone, the project as clean
/// as it was. What landed in between ends the step, so the edits after it are a step of their own.
#[test]
fn a_session_that_comes_back_to_its_start_leaves_no_step() {
    let h = fixture();
    let skin = colour_id(&h, &sw("Skin"));
    let get = || ok(&h, "colour.swatch.get", json!({ "colourId": skin }))["swatch"].clone();
    let was = get();
    let back = || {
        ok(
            &h,
            "colour.swatch.set",
            json!({ "colourId": skin, "name": was["name"], "kind": was["kind"], "deformable": was["deformable"],
                "values": was["values"] }),
        );
    };
    let set = |p: serde_json::Value| ok(&h, "colour.swatch.set", p);
    let dirty = || ok(&h, "app.state.get", json!({}))["project"]["dirty"].clone();
    let (start, clean) = (history(&h), dirty());
    ok(&h, "colour.editor.open", json!({ "colourId": skin }));
    set(json!({ "colourId": skin, "kind": "linearGradient" }));
    set(json!({ "colourId": skin, "name": "Crimson" }));
    assert_eq!(since(&h, &start).0, 1);
    let ev = events(&h, || {
        ok(&h, "colour.editor.close", json!({ "commit": false }));
        back();
    });
    assert_eq!((history(&h), dirty()), (start.clone(), clean), "no step is left");
    assert!(named(&ev, "doc.changed")[0]["undoStepId"].is_null());
    let strip = |mut v: serde_json::Value| {
        v.as_object_mut().unwrap().remove("rev");
        v
    };
    assert_eq!(strip(get()), strip(was.clone()));

    // An agent's change lands between two edits of a session.
    ok(&h, "colour.editor.open", json!({ "colourId": skin }));
    set(json!({ "colourId": skin, "kind": "linearGradient" }));
    by_agent(&h, "colour.swatch.set", json!({ "colourId": sw("Ink"), "name": "Tar" }));
    set(json!({ "colourId": skin, "deformable": true }));
    assert_eq!(since(&h, &start).0, 3, "before it, the agent's, after it");
    // An undo ends the step too.
    ok(&h, "edit.undo", json!({}));
    set(json!({ "colourId": skin, "name": "Crimson" }));
    assert_eq!(since(&h, &start), (3, "Edit Colour".into()));
    // An agent's edit of the swatch being edited is its own step.
    by_agent(&h, "colour.swatch.set", json!({ "colourId": skin, "name": "Rust" }));
    assert_eq!(since(&h, &start).0, 4);
}
