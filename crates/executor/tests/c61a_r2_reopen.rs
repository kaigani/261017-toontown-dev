#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod c33_support;
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
fn wait(h: &ExecutorHandle, v: Value) {
    if let Some(j) = v["jobId"].as_str() {
        ok(h, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
    }
}
fn open(h: &ExecutorHandle, p: &str) {
    ok(h, "project.close", json!({"onUnsaved":"discard"}));
    wait(h, ok(h, "project.open", json!({"path":p,"onUnsaved":"fail"})));
    ok(h, "view.active.set", json!({"viewId":"topView"}));
}
fn edit(h: &ExecutorHandle, id: &Value, x: f64) {
    ok(h, "anim.transform.set", json!({"nodeIds":[id],"target":"static","position":{"x":x}}));
}
fn hit(h: &ExecutorHandle, x: f64) -> Value {
    let r = ok(h, "anim.view.coords.get", json!({"viewId":"topView","from":"scene","points":[{"x":x,"y":0,"z":0}]}));
    ok(h, "inspect.hitTest", json!({"space":"view","view":"topView","point":r["points"][0]}))
}
fn read(h: &ExecutorHandle) -> (Value, Value, Vec<u8>) {
    let a = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    (
        json!([a["staging"], a["entries"], a["segments"]]),
        hit(h, 2.0),
        c33_support::render(h, json!({"composition":"activeView"})).rgba,
    )
}
// Brief step 3 / R1S-04: same-revision reopen answers, hits and rendering equal a fresh engine.
#[test]
fn same_revision_reopen_matches_fresh_in_all_three_consumers() {
    let h = fixture();
    c33_support::clear(&h);
    let id = ok(&h, "element.create", json!({"type":"drawing","name":"Small"}))["elementIds"][0].clone();
    ok(
        &h,
        "draw.stroke.add",
        json!({"elementId":id,"frame":1,"kind":"pencil","createDrawing":true,"points":[{"x":-2,"y":0},{"x":2,"y":0}]}),
    );
    let p = std::env::temp_dir()
        .join(format!("c61a-r2-reopen-{}.animpkg", std::process::id()))
        .to_string_lossy()
        .into_owned();
    wait(&h, ok(&h, "project.saveAs", json!({"path":p,"onExists":"overwrite"})));
    open(&h, &p);
    edit(&h, &id, 1.0);
    let r = rev(&h);
    let _ = read(&h);
    let _ = hit(&h, 1.0);
    open(&h, &p);
    edit(&h, &id, 2.0);
    assert_eq!(rev(&h), r);
    let actual = read(&h);
    let fresh = fixture();
    open(&fresh, &p);
    edit(&fresh, &id, 2.0);
    assert_eq!(actual, read(&fresh));
    let current = hit(&h, 2.0);
    let old = hit(&h, 1.0);
    assert!(current.to_string().contains(id.as_str().unwrap()), "{current}");
    assert!(!old.to_string().contains(id.as_str().unwrap()), "{old}");
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
    let _ = std::fs::remove_file(p);
}
