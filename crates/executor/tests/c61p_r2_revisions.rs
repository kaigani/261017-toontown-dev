//! F-36 and spec/10:1134,213-215: net diff and restored object's revision guards.
#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
#[test]
fn restored_net_content_and_guards() {
    let h = fixture();
    let id = first(&h, "element");
    let stale = obj_rev(&h, &id);
    let base = rev(&h);
    ok(&h, "element.delete", json!({"elementIds":[id]}));
    ok(&h, "edit.undo", json!({}));
    let diff = ok(&h, "doc.diff", json!({"sinceRev":base,"limit":1000}));
    // F-36; spec/10:1134: delete followed by undo has no net element change.
    assert!(!diff["changes"].as_array().unwrap().iter().any(|v| v["id"] == id));
    let current = obj_rev(&h, &id);
    let opts = tt_executor::InvokeOptions { expect_rev: [(id.clone(), stale)].into_iter().collect(), ..Default::default() };
    let e = with(&h, "element.rename", json!({"elementId":id,"name":"Rejected"}), opts).error.unwrap();
    // spec/10:213-215: stale expectRev refuses and carries currentRev.
    assert_eq!(e.code, "rev.conflict");
    assert_eq!(e.details["currentRev"], current);
    let opts = tt_executor::InvokeOptions { expect_rev: [(id.clone(), current)].into_iter().collect(), ..Default::default() };
    // spec/10:213-215: the current revision passes this guard.
    assert!(with(&h, "element.rename", json!({"elementId":id,"name":"Accepted"}), opts).is_ok());
}
