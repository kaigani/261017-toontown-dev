//! Shared helpers of the executor tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test helpers")]

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{BatchRequest, Envelope, ExecutorConfig, ExecutorHandle, Invocation, InvokeOptions, Origin, Status};
use tt_registry::Scope;

/// An executor with the fixture project open (sample document, seed 1).
pub fn fixture() -> ExecutorHandle {
    fixture_with(ExecutorConfig { budget: Duration::from_secs(60) })
}

pub fn fixture_with(config: ExecutorConfig) -> ExecutorHandle {
    let h = ExecutorHandle::spawn(config).unwrap();
    let doc = tt_model::fixture::sample_document(1).unwrap();
    let env = h.open_document(doc, None, false);
    assert!(env.is_ok(), "{env:?}");
    h
}

/// D-32's third way (ruling E-85 item 2): the interpreter's replay applied, not a dry run, on a fixture of its own
/// prepared by `setup`. Returns that fixture and the replay's answer (`{plan, envelopes}`, as the window's release
/// answers), for a three-way test to compare its state and envelopes with the window's commit and the direct commands.
pub fn applied_replay(setup: &dyn Fn(&ExecutorHandle), layout: Value, samples: Value) -> (ExecutorHandle, Value) {
    let h = fixture();
    setup(&h);
    let out = h.timing_replay(Origin::User, layout, samples, true).unwrap();
    (h, out)
}

/// The parts of a gesture's envelopes the three ways must share: each one's status, error code, result and document
/// revision.
pub fn envelope_outcomes(answer: &Value) -> Vec<Value> {
    answer["envelopes"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|e| json!({ "status": e["status"], "error": e["error"]["code"], "result": e["result"], "documentRev": e["documentRev"] }))
        .collect()
}

pub fn run(h: &ExecutorHandle, id: &str, params: Value) -> Envelope {
    h.invoke(Invocation::user(id, params))
}

pub fn ok(h: &ExecutorHandle, id: &str, params: Value) -> Value {
    // A cold runner's first read of the system fonts can outlast one call's 20 s wait (E-43; runs 49349960212 and
    // 49685466170, M7 merge note). A text this helper adds must be added, so the list is waited for first.
    if id == "draw.text.add" {
        let _ = tt_vector::fonts::ready_within(std::time::Duration::from_secs(300));
    }
    let env = run(h, id, params.clone());
    // Ruling D-71 item 3: a failure names the call and prints its whole envelope; long parameters (a 100,000-character
    // text) are cut, so the log keeps the message.
    let text = params.to_string();
    let shown = if text.chars().count() > 500 {
        format!("{}... ({} bytes)", text.chars().take(500).collect::<String>(), text.len())
    } else {
        text
    };
    assert_eq!(env.status, Status::Ok, "{id} {shown}: envelope {env:?}");
    env.result.clone().unwrap_or(Value::Null)
}

pub fn err(h: &ExecutorHandle, id: &str, params: Value) -> tt_registry::CommandError {
    let env = run(h, id, params.clone());
    assert_eq!(env.status, Status::Error, "{id} {params} unexpectedly succeeded: {:?}", env.result);
    env.error.unwrap()
}

pub fn with(h: &ExecutorHandle, id: &str, params: Value, options: InvokeOptions) -> Envelope {
    h.invoke(Invocation { command: id.to_owned(), params, options, origin: Origin::User })
}

pub fn batch(h: &ExecutorHandle, req: Value) -> Envelope {
    let req: BatchRequest = serde_json::from_value(req).unwrap();
    h.batch(req, Origin::User)
}

pub fn agent(scopes: &[Scope]) -> Origin {
    Origin::Agent {
        session: "s1".into(),
        name: "Test agent".into(),
        scopes: scopes.iter().copied().collect::<BTreeSet<_>>(),
    }
}

pub fn rev(h: &ExecutorHandle) -> u64 {
    h.snapshot().unwrap().unwrap().document_rev()
}

/// `rev` of an object in the live document.
pub fn obj_rev(h: &ExecutorHandle, key: &str) -> u64 {
    h.snapshot().unwrap().unwrap().locate(key).unwrap().rev
}

pub fn get(h: &ExecutorHandle, r: &str) -> Value {
    ok(h, "doc.object.get", json!({ "ref": r }))["object"].clone()
}

/// The first object of a type, by `doc.object.find`.
pub fn first(h: &ExecutorHandle, ty: &str) -> String {
    ok(h, "doc.object.find", json!({ "type": ty, "limit": 1 }))["items"][0]["id"].as_str().unwrap().to_owned()
}

/// The parity gate's checks (rulings D-25, D-31, D-35, D-36), shared with the reviewers' test files.
pub mod parity_gate;
pub mod timing;

/// The sample's `line1.wav` as a sound file the examples can decode (M8 C8.1a): 352,844 bytes like the zero bytes the
/// other fixtures embed, 44.1 kHz mono 16-bit, 4 s: a triangle tone with a pause from 0.1 s to 0.25 s. `scale` makes
/// a second take of other bytes.
pub fn line_wav(scale: i32) -> Vec<u8> {
    let frames: u32 = 176_400;
    let mut out = Vec::with_capacity(352_844);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + 2 * frames).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&44_100u32.to_le_bytes());
    out.extend_from_slice(&88_200u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(2 * frames).to_le_bytes());
    for i in 0..frames {
        let quiet = (4_410..11_025).contains(&i);
        let t = (i % 100) as i32;
        let tri = if t < 50 { t * 320 - 8_000 } else { (100 - t) * 320 - 8_000 };
        let v = if quiet { 0 } else { tri * scale / 2 };
        out.extend_from_slice(&(v as i16).to_le_bytes());
    }
    out
}
