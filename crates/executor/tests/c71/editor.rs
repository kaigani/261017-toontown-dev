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
