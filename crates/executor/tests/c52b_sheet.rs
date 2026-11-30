//! M5 C5.2b: one state for an Exposure Sheet column's width. `xsheet.columnWidth.set` keeps widths in the session; an
//! agent that sets one reads it back in `element.get`'s `columnWidth`, and a reset gives the element's own again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c13_support;
mod common;

use c13_support::*;
use common::*;
use serde_json::json;

#[test]
fn a_column_width_set_in_the_sheet_is_the_width_element_get_reports() {
    let dir = tmp();
    let h = spawn(&dir.join("user"));
    ok(&h, "project.create", json!({ "name": "Widths" }));
    let bob = ok(&h, "element.create", json!({ "type": "drawing", "name": "Bob" }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let own = ok(&h, "element.get", json!({ "elementId": bob }))["columnWidth"].clone();
    ok(&h, "xsheet.columnWidth.set", json!({ "elementId": bob, "width": 160 }));
    assert_eq!(ok(&h, "element.get", json!({ "elementId": bob }))["columnWidth"], 160);
    ok(&h, "xsheet.columnWidth.set", json!({ "reset": true }));
    assert_eq!(ok(&h, "element.get", json!({ "elementId": bob }))["columnWidth"], own);
}
