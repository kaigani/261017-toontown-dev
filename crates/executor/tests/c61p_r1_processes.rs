#![allow(clippy::unwrap_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
fn mask(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .map(|(k, v)| {
                    let timed = k.ends_with("At") || k.ends_with("Ms") || k == "time" || k.contains("duration");
                    (k, if timed { json!("masked") } else { mask(v) })
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(mask).collect()),
        x => x,
    }
}
#[test]
fn sixty_commands_write_process_receipt() {
    let dest = std::env::var("TT_C61P_R1_OUTPUT").unwrap();
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let mut template = serde_json::to_value(&parts.drawings[0]).unwrap();
    template["nodes"][0]["strokes"][0]["id"] = json!("shared");
    let nodes = template["nodes"].clone();
    for drawing in parts.drawings.iter_mut().take(3) {
        let mut v = serde_json::to_value(&*drawing).unwrap();
        v["nodes"] = nodes.clone();
        *drawing = tt_model::object::from_json(&v).unwrap();
    }
    let h = fixture();
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    assert!(h.open_document(tt_model::document::Document::from_parts(parts).unwrap(), None, false).is_ok());
    let mut out = Vec::new();
    let bob = "scene:\"Intro\"/element:\"Bob\"";
    for i in 0..60 {
        let (c, p) = match i % 6 {
            0 => ("element.create", json!({"type":"peg","name":"Order"})),
            1 => ("anim.key.add", json!({"nodeIds":[bob],"frame":i+1})),
            2 => ("element.note.set", json!({"elementId":bob,"text":format!("note{i}")})),
            3 => ("edit.undo", json!({"steps":1})),
            4 => ("edit.redo", json!({"steps":1})),
            _ => ("doc.object.find", json!({"limit":1000})),
        };
        let e = run(&h, c, p);
        out.push(mask(json!({"command":c,"result":e.result,"changes":e.changes,"error":e.error.map(|e|json!({"code":e.code,"message":e.message,"details":e.details}))})).to_string());
    }
    let path = std::env::temp_dir().join("c61p-r1-process.animpkg");
    let v = ok(&h, "project.saveAs", json!({"path":path,"onExists":"overwrite"}));
    if let Some(j) = v["jobId"].as_str() {
        ok(&h, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
    }
    let zip = tt_persist::zip::ZipArchive::open(&path, None, tt_persist::zip::Limits::default()).unwrap();
    for entry in zip.entries() {
        let bytes = zip.read(&entry.name, 100_000_000).unwrap();
        out.push(format!(
            "{} {}",
            entry.name,
            Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        if entry.name.ends_with(".json") {
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            out.push(format!("normalized {} {}", entry.name, mask(v)));
        }
    }
    out.push(ok(&h, "doc.object.find", json!({"limit":1000})).to_string());
    let e = run(&h, "doc.object.get", json!({"ref":"shared"}));
    assert!(e.error.is_some(), "ambiguous local ID must refuse");
    out.push(json!({"result":e.result,"error":e.error.map(|e|json!({"code":e.code,"message":e.message,"details":e.details}))}).to_string());
    std::fs::write(
        dest,
        out.join(
            "
",
        ),
    )
    .unwrap();
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    let _ = std::fs::remove_file(path);
}
