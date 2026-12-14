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
    vec![("default", default), ("onePalette", one_palette), ("oneStyle", one_style), ("emptyCurrent", empty)]
}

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
}
