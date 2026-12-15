//! Design note 1 §7: enablement equals the handler. Over the states that decide them (the default fixture, one palette
//! left, one style left, an empty current palette), each colour command with a precheck is enabled exactly when its
//! dry run succeeds, and the refusal is the handler's.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, InvokeOptions};

use crate::common::*;
use crate::support::*;

fn states() -> Vec<(&'static str, ExecutorHandle)> {
    let default = fixture();
    let one_palette = fixture();
    ok(&one_palette, "colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true }));
    let one_style = fixture();
    ok(&one_style, "colour.style.delete", json!({ "paletteId": MAIN, "styleId": st("Night") }));
    let empty = fixture();
    let style = palette(&empty, EFFECTS)["styles"][0].clone();
    ok(&empty, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    ok(
        &empty,
        "colour.palette.set",
        json!({ "paletteId": EFFECTS, "mode": "replace", "palette": { "styles": [style], "swatches": [] } }),
    );
    // Ruling G-17 item 9: a hidden target, and no project at all.
    let hidden = fixture_with_hidden_effects();
    let none =
        ExecutorHandle::spawn(tt_executor::ExecutorConfig { budget: std::time::Duration::from_secs(60) }).unwrap();
    vec![
        ("default", default),
        ("onePalette", one_palette),
        ("oneStyle", one_style),
        ("emptyCurrent", empty),
        ("hiddenEffects", hidden),
        ("noProject", none),
    ]
}

const WHITE: &str = "palette:\"Effects\"/swatch:\"White\"";
const EFFECTS_STYLE: &str = "palette:\"Effects\"/style:\"Default\"";
const NOPE: &str = "palette:\"Nope\"";

/// The availability of a reference, as the window asks it.
fn enabled(h: &ExecutorHandle, id: &str, params: &Value) -> tt_executor::host::Availability {
    h.availability(vec![(id.to_owned(), params.as_object().unwrap().clone())]).unwrap().remove(0)
}

fn templates() -> Vec<(&'static str, Value)> {
    vec![
        ("colour.palette.delete", json!({ "paletteId": MAIN, "confirm": true })),
        ("colour.palette.delete", json!({ "paletteId": "palette:#2", "confirm": true })),
        ("colour.style.delete", json!({ "paletteId": MAIN, "styleId": st("Day") })),
        ("colour.style.delete", json!({ "paletteId": "palette:#2", "styleId": "palette:#2/style:#1" })),
        ("colour.editor.open", json!({})),
        ("colour.editor.open", json!({ "colourId": sw("Skin") })),
        // Ruling G-17 item 9: the hidden and unknown targets of every command that changes a palette.
        ("colour.editor.open", json!({ "colourId": WHITE })),
        ("colour.editor.open", json!({ "colourId": sw("Nope") })),
        ("colour.swatch.set", json!({ "colourId": WHITE, "name": "X" })),
        ("colour.swatch.set", json!({ "colourId": sw("Nope"), "name": "X" })),
        ("colour.swatch.delete", json!({ "colourId": WHITE })),
        ("colour.swatch.move", json!({ "colourId": WHITE, "index": 0 })),
        ("colour.swatch.create", json!({ "paletteId": EFFECTS })),
        ("colour.swatch.create", json!({ "paletteId": NOPE })),
        ("colour.tintOffset.apply", json!({ "paletteId": EFFECTS, "red": 10 })),
        ("colour.tintOffset.apply", json!({ "paletteId": MAIN, "styleId": st("Nope"), "red": 10 })),
        ("colour.tintBlend.apply", json!({ "paletteId": EFFECTS, "colour": "#000000FF", "blending": 50 })),
        ("colour.style.duplicate", json!({ "paletteId": EFFECTS, "styleId": EFFECTS_STYLE })),
        ("colour.style.rename", json!({ "paletteId": EFFECTS, "styleId": EFFECTS_STYLE, "name": "Other" })),
        ("colour.style.rename", json!({ "paletteId": MAIN, "styleId": st("Nope"), "name": "Other" })),
        ("colour.style.select", json!({ "paletteId": EFFECTS, "styleId": EFFECTS_STYLE })),
        ("colour.style.select", json!({ "paletteId": MAIN, "styleId": st("Nope") })),
        ("colour.palette.rename", json!({ "paletteId": EFFECTS, "name": "FX" })),
        ("colour.palette.rename", json!({ "paletteId": NOPE, "name": "FX" })),
        ("colour.palette.set", json!({ "paletteId": EFFECTS, "palette": { "styles": [{ "name": "Extra" }] } })),
        ("colour.palette.duplicate", json!({ "paletteId": EFFECTS })),
        ("colour.palette.select", json!({ "paletteId": EFFECTS })),
        ("colour.palette.select", json!({ "paletteId": NOPE })),
    ]
}

#[test]
fn enablement_is_the_handlers_answer_in_every_state() {
    let mut cells = 0;
    let mut refused = 0;
    for (state, h) in states() {
        for (id, params) in templates() {
            let a = enabled(&h, id, &params);
            let dry = with(&h, id, params.clone(), InvokeOptions { dry_run: true, ..InvokeOptions::default() });
            assert_eq!(a.enabled, dry.error.is_none(), "{id} {params} in {state}: {a:?} against {:?}", dry.error);
            if let Some(e) = &dry.error {
                assert_ne!(e.code, "internal", "{id} in {state}");
                assert!(a.reason.is_some(), "a disabled control says why: {id} in {state}");
                refused += 1;
            }
            cells += 1;
        }
    }
    assert!(refused > 0 && refused < cells, "{refused} of {cells}");
}

#[test]
fn the_refusals_are_the_codes_the_design_note_names() {
    let s = states();
    let by = |name: &str| &s.iter().find(|(n, _)| *n == name).unwrap().1;
    let e = err(by("onePalette"), "colour.palette.delete", json!({ "paletteId": MAIN, "confirm": true }));
    assert_eq!(e.code, "colour.lastPalette");
    let e = err(by("oneStyle"), "colour.style.delete", json!({ "paletteId": MAIN, "styleId": st("Day") }));
    assert_eq!(e.code, "colour.lastStyle");
    let e = err(by("emptyCurrent"), "colour.editor.open", json!({}));
    assert_ne!(e.code, "internal");
    // A hidden target: availability says why, with the handler's code; a hidden palette's style may still be chosen.
    let hidden = by("hiddenEffects");
    let a = enabled(hidden, "colour.swatch.set", &json!({ "colourId": WHITE, "name": "X" }));
    assert!(!a.enabled && a.reason.is_some(), "{a:?}");
    assert_eq!(
        err(hidden, "colour.swatch.set", json!({ "colourId": WHITE, "name": "X" })).code,
        "colour.paletteHidden"
    );
    assert_eq!(
        err(hidden, "colour.palette.rename", json!({ "paletteId": EFFECTS, "name": "FX" })).code,
        "colour.paletteHidden"
    );
    assert!(enabled(hidden, "colour.style.select", &json!({ "paletteId": EFFECTS, "styleId": EFFECTS_STYLE })).enabled);
    // An unknown target: colour.notFound from both.
    let d = by("default");
    assert_eq!(err(d, "colour.palette.select", json!({ "paletteId": NOPE })).code, "colour.notFound");
    assert!(!enabled(d, "colour.palette.select", &json!({ "paletteId": NOPE })).enabled);
}
