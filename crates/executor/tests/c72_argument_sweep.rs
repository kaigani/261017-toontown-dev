//! M7 C7.2a argument sweep (rulings E-21, E-29, E-33, E-38; plan §8, ruling G-8): every implemented `fx.*` command,
//! called with boundary arguments generated from its own parameter schema by `c71_argument_sweep.rs`'s generator
//! (copied, with effect references): each member's minimum, maximum and the values just outside them; zero, negative and
//! the largest integers; one valid value for a patterned string; empty arrays; objects with every member set; missing
//! optional members; ids that do not exist; an absolute file path in a folder of the test's own. The fixtures are the
//! sample fixture with a preset of the user's, and the same with every element locked. Each call answers with a result
//! or a structured error other than `internal`, and a read after it answers.
//!
//! A schema cannot say what an effect's parameter takes, so a second test gives every parameter of every effect type
//! its own boundary values, plain and as an animation, and draws the frame after each call that is accepted.
//! Builder-owned; in `check properties` (G-8).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test")]

mod common;

#[path = "c72/support.rs"]
mod support;

use common::*;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tt_executor::{ExecutorHandle, Status};

/// A blur: the likeliest reference a handler accepts.
const BOB: &str = "scene:\"Intro\"/element:\"Soft\"";
const CLIP: &str = "scene:\"Intro\"/element:\"Clip\"";
const DRAWING: &str = "scene:\"Intro\"/element:\"Bob\"";
const MISSING: &str = "scene:#99";

/// Every implemented command of 06 §8.
const COMMANDS: &[&str] = &[
    "fx.allEffects.changed",
    "fx.allEffects.get",
    "fx.allEffects.set",
    "fx.changed",
    "fx.create",
    "fx.curve.get",
    "fx.dropShadow.transform.set",
    "fx.get",
    "fx.hitTest.run",
    "fx.keyframe.add",
    "fx.keyframe.list",
    "fx.keyframe.remove",
    "fx.list",
    "fx.paramElement.add",
    "fx.paramElement.list",
    "fx.paramElement.remove",
    "fx.paramRows.get",
    "fx.paramRows.set",
    "fx.params.get",
    "fx.params.set",
    "fx.preset.apply",
    "fx.preset.changed",
    "fx.preset.create",
    "fx.preset.delete",
    "fx.preset.export",
    "fx.preset.get",
    "fx.preset.import",
    "fx.preset.list",
    "fx.preset.rename",
    "fx.renderList.get",
    "fx.renderer.capabilities.get",
    "fx.renderer.options.changed",
    "fx.renderer.options.get",
    "fx.renderer.options.set",
    "fx.shake.displacement.get",
    "fx.timing.set",
    "fx.types.get",
    "fx.types.list",
];

fn commands() -> Vec<&'static str> {
    let registry = tt_executor::registry().unwrap();
    for id in COMMANDS {
        let e = registry.get(id).unwrap_or_else(|| panic!("{id} is registered"));
        assert!(!matches!(e.status(), tt_registry::Status::NotImplemented { .. }), "{id} is implemented");
    }
    // A command implemented later joins the sweep.
    let implemented = registry.entries().filter(|e| !matches!(e.status(), tt_registry::Status::NotImplemented { .. }));
    for e in implemented.filter(|e| e.spec.id.starts_with("fx.")) {
        assert!(COMMANDS.contains(&e.spec.id), "{} is not swept", e.spec.id);
    }
    COMMANDS.to_vec()
}

/// An absolute path in a folder of this binary's own: a preset file once an export call has written it.
fn sweep_file() -> String {
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    let d = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("tt-c72-sweep-{}", tt_persist::fsx::random_token(6)));
        std::fs::create_dir_all(&d).unwrap();
        d
    });
    d.join("sweep.json").to_string_lossy().into_owned()
}

/// The fixture with a preset of the user's, `user.0`, a blur's.
fn with_preset() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "fx.preset.create", json!({ "name": "Haze", "effectId": BOB }));
    h
}

/// The same with every element of the scene locked.
fn locked() -> ExecutorHandle {
    let h = with_preset();
    let doc = h.snapshot().unwrap().unwrap();
    let scene = doc.scenes().find(|s| s.name() == "Intro").unwrap().id().clone();
    let all: Vec<String> =
        doc.elements().filter(|e| doc.scene_of(e.id()) == Some(&scene)).map(|e| e.id().as_str().to_owned()).collect();
    ok(&h, "element.lock.set", json!({ "elementIds": all, "locked": true }));
    h
}

/// A schema node with `$ref` resolved against the schema's definitions.
fn resolve<'a>(node: &'a Value, root: &'a Value) -> &'a Value {
    match node.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let name = r.rsplit('/').next().unwrap_or("");
            root.get("definitions").or_else(|| root.get("$defs")).and_then(|d| d.get(name)).unwrap_or(node)
        }
        None => node,
    }
}

/// One string matching a JSON-schema `pattern` of the subset the M5 schemas use: anchors, literals, character classes
/// (the first character of the class), `\\d`, `{n}` / `{n,m}` / `+` / `*` / `?` quantifiers and groups (an optional group
/// is left out).
fn sample(pattern: &str) -> String {
    fn atom(chars: &[char], i: &mut usize) -> String {
        match chars.get(*i) {
            Some('[') => {
                let start = *i + 1;
                while chars.get(*i).is_some_and(|c| *c != ']') {
                    *i += 1;
                }
                *i += 1;
                chars.get(start).map(|c| c.to_string()).unwrap_or_default()
            }
            Some('(') => {
                *i += 1;
                let mut inner = String::new();
                while chars.get(*i).is_some_and(|c| *c != ')') {
                    inner.push_str(&piece(chars, i));
                }
                *i += 1;
                inner
            }
            Some('\\') => {
                *i += 2;
                match chars.get(*i - 1) {
                    Some('d') => "0".to_owned(),
                    Some(c) => c.to_string(),
                    None => String::new(),
                }
            }
            Some('^' | '$') => {
                *i += 1;
                String::new()
            }
            Some(c) => {
                *i += 1;
                c.to_string()
            }
            None => String::new(),
        }
    }
    fn piece(chars: &[char], i: &mut usize) -> String {
        let a = atom(chars, i);
        match chars.get(*i) {
            Some('{') => {
                let start = *i + 1;
                while chars.get(*i).is_some_and(|c| *c != '}') {
                    *i += 1;
                }
                let spec: String = chars[start..*i].iter().collect();
                *i += 1;
                let n: usize = spec.split(',').next().and_then(|n| n.trim().parse().ok()).unwrap_or(1);
                a.repeat(n)
            }
            Some('+') => {
                *i += 1;
                a
            }
            Some('*' | '?') => {
                *i += 1;
                String::new()
            }
            _ => a,
        }
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut out = String::new();
    while i < chars.len() {
        out.push_str(&piece(&chars, &mut i));
    }
    out
}

/// The schema's own endpoints of a number: its minimum and maximum and the values just outside them.
fn endpoints(node: &Value, integer: bool) -> Vec<Value> {
    let step = if integer { 1.0 } else { 0.5 };
    let mut out = Vec::new();
    for (k, outside) in [("minimum", -step), ("maximum", step), ("exclusiveMinimum", 0.0), ("exclusiveMaximum", 0.0)] {
        if let Some(v) = node.get(k).and_then(Value::as_f64) {
            for x in [
                v,
                v + outside,
                if k.starts_with("exclusive") { v + if k == "exclusiveMinimum" { step } else { -step } } else { v },
            ] {
                out.push(if integer { json!(x as i64) } else { json!(x) });
            }
        }
    }
    out
}

/// Boundary values for a schema node.
fn candidates(node: &Value, root: &Value, depth: usize) -> Vec<Value> {
    let node = resolve(node, root);
    let mut out = Vec::new();
    for key in ["anyOf", "oneOf", "allOf"] {
        if let Some(branches) = node.get(key).and_then(Value::as_array) {
            for b in branches {
                out.extend(candidates(b, root, depth));
            }
        }
    }
    if let Some(values) = node.get("enum").and_then(Value::as_array) {
        out.extend(values.iter().cloned());
        out.push(json!("nope"));
    }
    if let Some(c) = node.get("const") {
        out.push(c.clone());
    }
    let types: Vec<&str> = match node.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    for t in types {
        match t {
            "integer" => {
                out.extend(endpoints(node, true));
                out.extend([0, -1, 1, 2, 9_999, 100_000, i64::MAX, i64::MIN].map(|v| json!(v)));
            }
            "number" => {
                out.extend(endpoints(node, false));
                out.extend([json!(0), json!(-1.5), json!(1), json!(120), json!(1e300), json!(-1e300)]);
            }
            "string" => {
                if let Some(pattern) = node.get("pattern").and_then(Value::as_str) {
                    out.push(json!(sample(pattern)));
                }
                out.extend(
                    ["", "nope", MISSING, "scene:#1/element:#99", BOB, CLIP, DRAWING, "user.0", "scene:#1"]
                        .map(|v| json!(v)),
                );
                out.push(json!(sweep_file()));
            }
            "boolean" => out.extend([json!(true), json!(false)]),
            "null" => out.push(Value::Null),
            "array" => {
                out.push(json!([]));
                out.push(json!([BOB, MISSING]));
                if depth < 2
                    && let Some(items) = node.get("items")
                {
                    for c in candidates(items, root, depth + 1).into_iter().take(4) {
                        out.push(json!([c]));
                    }
                }
            }
            "object" => {
                out.push(json!({}));
                if depth < 2
                    && let Some(props) = node.get("properties").and_then(Value::as_object)
                {
                    // Every member set at once, each to its plausible value (E-33: members combined).
                    let all: Map<String, Value> = props.iter().map(|(k, v)| (k.clone(), plausible(v, root))).collect();
                    out.push(Value::Object(all));
                    for (k, v) in props {
                        for c in candidates(v, root, depth + 1).into_iter().take(3) {
                            out.push(json!({ k: c }));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out.dedup();
    out
}

/// The values of an enumerated member (`enum`, or `oneOf`/`anyOf` of `const`s), or none.
fn enum_values(node: &Value, root: &Value) -> Vec<Value> {
    let node = resolve(node, root);
    let mut out: Vec<Value> = node.get("enum").and_then(Value::as_array).cloned().unwrap_or_default();
    for key in ["anyOf", "oneOf", "allOf"] {
        for b in node.get(key).and_then(Value::as_array).into_iter().flatten() {
            let b = resolve(b, root);
            if let Some(c) = b.get("const") {
                out.push(c.clone());
            }
            out.extend(enum_values(b, root));
        }
    }
    out.dedup();
    out
}

/// A plausible value for a member (the first candidate a handler is likely to accept): an enumerated member's first
/// value (ruling E-38), a patterned string's sample, else the likeliest candidate.
fn plausible(node: &Value, root: &Value) -> Value {
    if let Some(first) = enum_values(node, root).into_iter().next() {
        return first;
    }
    let resolved = resolve(node, root);
    if let Some(pattern) = resolved.get("pattern").and_then(Value::as_str) {
        return json!(sample(pattern));
    }
    // A list that must not be empty (`minItems`, the C6.1 node lists): one existing element; for a list of objects (the
    // bones of `anim.bone.pose.set`), one object of plausible required members.
    if resolved.get("minItems").and_then(Value::as_u64).is_some_and(|n| n >= 1) {
        let item = resolved.get("items").map(|i| resolve(i, root));
        if let Some(props) = item.and_then(|i| i.get("properties")).and_then(Value::as_object) {
            let required: Vec<&str> = item
                .and_then(|i| i.get("required"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let o: Map<String, Value> = props
                .iter()
                .filter(|(k, _)| required.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), plausible(v, root)))
                .collect();
            return json!([Value::Object(o)]);
        }
        return json!([BOB]);
    }
    let c = candidates(node, root, 2);
    c.iter()
        .find(|v| v.as_i64() == Some(1) || v.as_str() == Some(BOB) || v.as_bool() == Some(true))
        .or_else(|| c.iter().find(|v| v.is_string() && v.as_str() != Some("") && v.as_str() != Some("nope")))
        .or_else(|| c.first())
        .cloned()
        .unwrap_or(Value::Null)
}

/// The valid values of a required member: each enumerated value, or one plausible value (ruling E-38).
fn valid_values(name: &str, node: &Value, root: &Value) -> Vec<Value> {
    match name {
        "presetId" => return vec![json!("user.0")],
        "presetIds" => return vec![json!(["user.0"])],
        "viewId" => return vec![json!("cameraView")],
        "path" => return vec![json!(sweep_file())],
        "values" => return vec![json!({ "radius": 5 })],
        _ => {}
    }
    let values = enum_values(node, root);
    if values.is_empty() { vec![plausible(node, root)] } else { values }
}

/// Whether a member is numeric (`integer` or `number`, directly or in a branch).
fn numeric(node: &Value, root: &Value) -> bool {
    let node = resolve(node, root);
    let typed = match node.get("type") {
        Some(Value::String(t)) => t == "integer" || t == "number",
        Some(Value::Array(a)) => a.iter().any(|t| t == "integer" || t == "number"),
        _ => false,
    };
    typed
        || ["anyOf", "oneOf", "allOf"]
            .iter()
            .any(|k| node.get(*k).and_then(Value::as_array).is_some_and(|b| b.iter().any(|b| numeric(b, root))))
}

/// The most valid base calls kept: the product of the required members' valid values when it is no larger, otherwise
/// one base per value index, each member taking its values in turn.
const BASE_CAP: usize = 12;

/// The valid base calls: the required members' valid values combined (ruling E-38).
fn bases(schema: &Value, props: &Map<String, Value>, required: &[String]) -> Vec<Map<String, Value>> {
    let lists: Vec<(String, Vec<Value>)> =
        required.iter().filter_map(|r| props.get(r).map(|p| (r.clone(), valid_values(r, p, schema)))).collect();
    let product: usize = lists.iter().map(|(_, v)| v.len().max(1)).product();
    let mut out: Vec<Map<String, Value>> = Vec::new();
    if product <= BASE_CAP {
        out.push(Map::new());
        for (k, values) in &lists {
            out = out
                .iter()
                .flat_map(|b| {
                    values.iter().map(move |v| {
                        let mut m = b.clone();
                        m.insert(k.clone(), v.clone());
                        m
                    })
                })
                .collect();
        }
    } else {
        let longest = lists.iter().map(|(_, v)| v.len()).max().unwrap_or(1);
        for i in 0..longest {
            out.push(lists.iter().map(|(k, v)| (k.clone(), v[i % v.len()].clone())).collect());
        }
    }
    out
}

/// One boundary call, and the member it varies with the value it gives it.
struct Call {
    params: Value,
    varied: Option<(String, Value)>,
}

/// The boundary calls of one command.
fn calls(schema: &Value) -> Vec<Call> {
    let props = schema.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
    let required: Vec<String> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let all_bases = bases(schema, &props, &required);
    let base = all_bases.first().cloned().unwrap_or_default();
    let plain = |v: Value| Call { params: v, varied: None };
    let mut out = vec![plain(json!({}))];
    out.extend(all_bases.iter().cloned().map(|b| plain(Value::Object(b))));
    for (k, p) in &props {
        // The bases that differ in the other members (a varied member's own base value is replaced).
        let mut others: Vec<Map<String, Value>> = Vec::new();
        for b in &all_bases {
            let mut m = b.clone();
            m.remove(k);
            if !others.contains(&m) {
                others.push(m);
            }
        }
        for c in candidates(p, schema, 0) {
            for b in &others {
                let mut m = b.clone();
                m.insert(k.clone(), c.clone());
                out.push(Call { params: Value::Object(m), varied: Some((k.clone(), c.clone())) });
            }
        }
    }
    // Every pair of enumerated members, value by value (Next Drawing is `direction: next` with `unit: drawing`).
    let enums: Vec<(&String, Vec<Value>)> =
        props.iter().map(|(k, p)| (k, enum_values(p, schema))).filter(|(_, v)| !v.is_empty()).collect();
    for (i, (ka, va)) in enums.iter().enumerate() {
        for (kb, vb) in enums.iter().skip(i + 1) {
            for a in va {
                for b in vb {
                    let mut m = base.clone();
                    m.insert((*ka).clone(), a.clone());
                    m.insert((*kb).clone(), b.clone());
                    out.push(plain(Value::Object(m)));
                }
            }
        }
    }
    for (a, b) in [("from", "to"), ("start", "end"), ("from", "toFrame"), ("fromFrame", "toFrame")] {
        if props.contains_key(a) && props.contains_key(b) {
            for (x, y) in [(20, 3), (1, 0), (0, -5), (i64::MAX, 1), (5, 5)] {
                let mut m = base.clone();
                m.insert(a.to_owned(), json!(x));
                m.insert(b.to_owned(), json!(y));
                out.push(plain(Value::Object(m)));
            }
        }
    }
    out
}

#[test]
fn every_c72a_command_answers_every_boundary_call_and_the_engine_stays_alive() {
    let registry = tt_executor::registry().unwrap();
    let ids = commands();
    let fixtures: Vec<(&str, ExecutorHandle)> = vec![("fixture", with_preset()), ("locked", locked())];
    // The file the import calls read, written before the sweep (an export call may later replace it).
    ok(&fixtures[0].1, "fx.preset.export", json!({ "presetIds": ["user.0"], "path": sweep_file(), "overwrite": true }));
    let mut total = 0;
    let mut table: Vec<(&str, usize, usize, String)> = Vec::new();
    // Per numeric member of a callable command: its boundary values, and those that reached the handler (ruling E-38).
    let mut numeric_unreached: Vec<String> = Vec::new();
    for id in &ids {
        let schema = registry.get(id).unwrap().params_schema();
        let list = calls(&schema);
        let props = schema.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
        let numeric_members: Vec<&String> = props.iter().filter(|(_, p)| numeric(p, &schema)).map(|(k, _)| k).collect();
        let mut tried: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut hit: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut reached = 0;
        for (name, h) in &fixtures {
            for call in &list {
                let params = &call.params;
                total += 1;
                let env = run(h, id, params.clone());
                // Reached the handler: answered, or refused by anything but parameter validation, the project check,
                // enablement or a precheck (`command.disabled`).
                let refused_before = env.error.as_ref().is_some_and(|e| {
                    matches!(
                        e.code.as_str(),
                        "arg.missing" | "arg.unknown" | "project.none" | "command.disabled" | "command.notImplemented"
                    ) || (e.code == "arg.invalid" && e.details.get("violations").is_some())
                });
                if !refused_before {
                    reached += 1;
                }
                if let Some((member, value)) = &call.varied
                    && value.is_number()
                    && let Some(m) = numeric_members.iter().find(|m| **m == member)
                {
                    tried.entry(m.as_str()).or_default().insert(value.to_string());
                    if !refused_before {
                        hit.entry(m.as_str()).or_default().insert(value.to_string());
                    } else if let Some(e) = env.error.as_ref().filter(|e| e.code.starts_with("arg.")) {
                        // On a valid base only the member's own schema may refuse its value (ruling E-38); enablement
                        // and the project check refuse the command, not the value.
                        let own = format!("/{m}");
                        let pointers: Vec<&str> = e.details["violations"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| v["pointer"].as_str())
                            .collect();
                        assert!(
                            e.code == "arg.invalid"
                                && !pointers.is_empty()
                                && pointers.iter().all(|p| *p == own || p.starts_with(&format!("{own}/"))),
                            "{name}: {id} {params}: refused by more than `{m}`'s schema: {e:?}"
                        );
                    }
                }
                match env.status {
                    // A destructive call without `confirm` asks (06 §2.10, §3.7): an answer, not a failure.
                    Status::Ok | Status::NeedsConfirmation => {}
                    _ => {
                        let e = env.error.as_ref().unwrap_or_else(|| panic!("{name}: {id} {params}: no error"));
                        assert!(!e.code.is_empty(), "{name}: {id} {params}");
                        // A panic the engine contained (ruling E-29) is still a defect here: no call may answer it.
                        assert_ne!(
                            e.details["reason"], "handlerPanicked",
                            "{name}: {id} {params}: contained panic {e:?}"
                        );
                        assert_ne!(e.code, "internal", "{name}: {id} {params}: {e:?}");
                    }
                }
                let read = run(h, "fx.list", json!({ "sceneId": support::INTRO }));
                assert!(
                    read.error.as_ref().is_none_or(|e| e.code != "internal"),
                    "{name}: after {id} {params} the read answers {read:?}"
                );
            }
        }
        let callable = registry.get(id).is_some_and(|e| e.spec.kind != tt_registry::Kind::Event);
        let mut column = Vec::new();
        for m in &numeric_members {
            let (t, r) = (tried.get(m.as_str()).map_or(0, BTreeSet::len), hit.get(m.as_str()).map_or(0, BTreeSet::len));
            column.push(format!("{m} {r}/{t}"));
            if callable && r == 0 {
                numeric_unreached.push(format!("{id} {m}"));
            }
        }
        table.push((id, list.len() * fixtures.len(), reached, column.join(", ")));
    }
    println!(
        "{:<40} {:>6} {:>8}  numeric members: boundary values that reached the handler",
        "command", "calls", "reached"
    );
    for (id, calls, reached, numeric) in &table {
        println!("{id:<40} {calls:>6} {reached:>8}  {numeric}");
    }
    // Ruling E-33: a callable command (not an event) none of whose calls reached its handler is a sweep that proves
    // nothing about it.
    let unreached: Vec<&str> = table
        .iter()
        .filter(|(id, _, reached, _)| {
            *reached == 0 && registry.get(id).is_some_and(|e| e.spec.kind != tt_registry::Kind::Event)
        })
        .map(|(id, ..)| *id)
        .collect();
    assert!(unreached.is_empty(), "no call reached the handler of {unreached:?}");
    // Ruling E-38: a numeric member none of whose boundary values reached the handler was not swept.
    assert!(
        numeric_unreached.is_empty(),
        "no boundary value of these numeric members reached the handler: {numeric_unreached:?}"
    );
    // Ruling E-29 item 5: containment is the last line, not the fix: no handler panicked, contained or not.
    for (name, h) in &fixtures {
        assert_eq!(h.caught_panics().unwrap(), 0, "{name}: a handler panicked and was contained");
    }
    println!("{} commands, {total} boundary calls", ids.len());
}

/// Values a parameter may be given, whatever its type: at, inside and past its range, the largest numbers, and shapes
/// it does not take.
fn parameter_values(schema: &Value) -> Vec<Value> {
    let mut out: Vec<Value> =
        [0.0, 1.0, -1.0, 0.5, 1e300, -1e300, f64::MIN_POSITIVE].into_iter().map(|v| json!(v)).collect();
    for (k, past) in [("minimum", -1.0), ("maximum", 1.0)] {
        if let Some(v) = schema[k].as_f64() {
            out.extend([json!(v), json!(v + past)]);
        }
    }
    out.extend(enum_values(schema, schema));
    out.extend([
        json!(i64::MAX),
        json!(i64::MIN),
        json!(true),
        Value::Null,
        json!("nope"),
        json!(""),
        json!("#12345678"),
    ]);
    out.extend([json!([]), json!({}), json!([1]), json!({ "nope": 1 })]);
    let point = |x: f64, y: f64| json!({ "x": x, "y": y });
    for v in [1.0, 0.0, 1e300, -1e300, 1e-300] {
        out.push(json!({ "xAxis": point(v, 0.0), "yAxis": point(0.0, v), "origin": point(v, -v) }));
    }
    let key = |frame: Value, value: Value| json!({ "frame": frame, "value": value });
    out.push(json!({ "keyframes": [] }));
    out.push(json!({ "keyframes": [key(json!(1), json!(0)), key(json!(1), json!(1))] }));
    out.push(json!({ "keyframes": [key(json!(1), json!(0)), key(json!(48), json!(1)), key(json!(9), json!(1))] }));
    for f in [0, -1, 49, 100_000, 100_001, i64::MAX, i64::MIN] {
        out.push(json!({ "keyframes": [key(json!(f), json!(1))] }));
    }
    for v in [json!(1e300), json!("nope"), Value::Null] {
        out.push(json!({ "keyframes": [key(json!(2), v)] }));
    }
    out
}

#[test]
fn every_c72a_parameter_answers_every_boundary_value_and_the_frame_still_draws() {
    let h = with_preset();
    let (mut total, mut accepted) = (0, 0);
    let check = |id: &str, params: &Value| -> bool {
        let env = run(&h, id, params.clone());
        if let Some(e) = &env.error {
            assert!(!e.code.is_empty() && e.code != "internal", "{id} {params}: {e:?}");
        }
        env.status == Status::Ok
    };
    for ty in ["colourTransform", "clipping", "dropShadow", "blur", "shake"] {
        let id = support::effect(
            &h,
            ty,
            json!({ "name": format!("S {ty}"), "childIds": [DRAWING], "startFrame": 1, "duration": 48 }),
        );
        let schema = ok(&h, "fx.types.get", json!({ "effectType": ty }))["paramsSchema"]["properties"].clone();
        for (name, p) in schema.as_object().unwrap() {
            let mut reached = 0;
            for v in parameter_values(p) {
                let one = json!({ name: v });
                for (command, params) in [
                    ("fx.params.set", json!({ "effectId": id, "frame": 2, "values": one })),
                    ("fx.params.set", json!({ "effectId": id, "frame": 2, "values": one, "clamp": true })),
                    ("fx.keyframe.add", json!({ "effectId": id, "frame": 5, "values": one })),
                    ("fx.create", json!({ "type": ty, "childIds": [DRAWING], "params": one })),
                    (
                        "fx.preset.create",
                        json!({ "name": "S", "onConflict": "replace", "body": { "effectType": ty, "static": one } }),
                    ),
                    (
                        "fx.preset.create",
                        json!({ "name": "S", "onConflict": "replace", "body": { "effectType": ty, "dynamic": one } }),
                    ),
                ] {
                    total += 1;
                    let before = support::steps(&h);
                    if !check(command, &params) {
                        continue;
                    }
                    (accepted, reached) = (accepted + 1, reached + 1);
                    if command == "fx.preset.create" {
                        continue;
                    }
                    for f in [2, 5] {
                        assert!(check("fx.params.get", &json!({ "effectId": id, "frame": f })), "{ty} {name} {one}");
                        assert!(
                            check("fx.renderList.get", &json!({ "sceneId": support::INTRO, "frame": f })),
                            "{ty} {name} {one}"
                        );
                    }
                    let shot = json!({ "sceneId": support::INTRO, "frame": 5, "width": 32, "height": 18 });
                    assert!(check("render.frame.run", &shot), "{command} {params}: the frame is not drawn");
                    // A value the effect has already makes no step.
                    if support::steps(&h) > before {
                        ok(&h, "edit.undo", json!({}));
                    }
                }
            }
            assert!(reached > 0, "no value of {ty} {name} was accepted");
        }
        ok(&h, "element.delete", json!({ "elementIds": [id] }));
    }
    assert_eq!(h.caught_panics().unwrap(), 0);
    println!("{total} calls, {accepted} accepted and drawn");
}
