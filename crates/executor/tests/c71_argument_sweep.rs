//! M7 C7.1a argument sweep (rulings E-21, E-29, E-33, E-38; design note 1 §10, ruling G-8): the 36 commands C7.1a
//! implements or changes (the 35 of the plan's §1 and `colour.current.set`), called with boundary arguments generated
//! from each one's own parameter schema by `c63a_argument_sweep.rs`'s generator (copied, with colour references):
//! each member's minimum, maximum and the values just outside them; zero, negative and the largest integers; one
//! valid value for a patterned string; empty arrays; objects with every member set; missing optional members; ids
//! that do not exist; an absolute file path in a folder of the test's own. The fixtures are the sample fixture, the
//! fixture with its Effects palette hidden, and the fixture with one palette only. Each call answers with a result or a
//! structured error other than `internal`, and a read after it answers; per command the calls that reached the
//! handler, per numeric member the boundary values that reached it. Builder-owned; in `check properties` (G-8).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test")]

mod common;

#[path = "c71/support.rs"]
mod support;

use common::*;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tt_executor::{ExecutorHandle, Status};

/// Main's Ink: the likeliest reference a handler accepts.
const BOB: &str = "palette:\"Main\"/swatch:\"Ink\"";
const MAIN: &str = support::MAIN;
const STYLE: &str = "palette:\"Main\"/style:\"Night\"";
const MISSING: &str = "palette:#99";

/// The C7.1a commands: the 35 the plan's §1 counts (owned by M7 C7.1 on `main`) and `colour.current.set`, which C7.1a
/// changed.
const COMMANDS: &[&str] = &[
    "colour.autoColourUpdate.set",
    "colour.current.get",
    "colour.current.set",
    "colour.editor.close",
    "colour.editor.open",
    "colour.palette.changed",
    "colour.palette.create",
    "colour.palette.delete",
    "colour.palette.duplicate",
    "colour.palette.export",
    "colour.palette.get",
    "colour.palette.import",
    "colour.palette.list",
    "colour.palette.rename",
    "colour.palette.select",
    "colour.palette.set",
    "colour.sceneStyle.changed",
    "colour.sceneStyles.get",
    "colour.style.changed",
    "colour.style.delete",
    "colour.style.duplicate",
    "colour.style.list",
    "colour.style.rename",
    "colour.style.select",
    "colour.swatch.changed",
    "colour.swatch.create",
    "colour.swatch.delete",
    "colour.swatch.get",
    "colour.swatch.list",
    "colour.swatch.move",
    "colour.swatch.set",
    "colour.swatchNames.set",
    "colour.tintBlend.apply",
    "colour.tintDialog.open",
    "colour.tintOffset.apply",
    "colour.usage.list",
];

fn commands() -> Vec<&'static str> {
    let registry = tt_executor::registry().unwrap();
    for id in COMMANDS {
        let e = registry.get(id).unwrap_or_else(|| panic!("{id} is registered"));
        assert!(!matches!(e.status(), tt_registry::Status::NotImplemented { .. }), "{id} is implemented");
    }
    COMMANDS.to_vec()
}

/// An absolute path in a folder of this binary's own: a palette file once an export call has written it.
fn sweep_file() -> String {
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    let d = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("tt-c71-sweep-{}", tt_persist::fsx::random_token(6)));
        std::fs::create_dir_all(&d).unwrap();
        d
    });
    d.join("sweep.animpal").to_string_lossy().into_owned()
}

/// The fixture with one palette only (Effects deleted).
fn one_palette() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "colour.palette.delete", json!({ "paletteId": support::EFFECTS, "confirm": true }));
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
                    ["", "nope", MISSING, "palette:#99/swatch:#99", BOB, MAIN, STYLE, "all", "scene:#1"]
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
fn valid_values(node: &Value, root: &Value) -> Vec<Value> {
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
        required.iter().filter_map(|r| props.get(r).map(|p| (r.clone(), valid_values(p, schema)))).collect();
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
fn every_c71a_command_answers_every_boundary_call_and_the_engine_stays_alive() {
    let registry = tt_executor::registry().unwrap();
    let ids = commands();
    let fixtures: Vec<(&str, ExecutorHandle)> = vec![
        ("fixture", fixture()),
        ("hidden Effects", support::fixture_with_hidden_effects()),
        ("one palette", one_palette()),
    ];
    // The file the import calls read: Main, written before the sweep (an export call may later replace it).
    ok(
        &fixtures[0].1,
        "colour.palette.export",
        json!({ "paletteIds": [MAIN], "path": sweep_file(), "overwrite": true }),
    );
    for (_, h) in &fixtures {
        assert_eq!(run(h, "colour.palette.list", json!({})).status, Status::Ok);
    }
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
                    // A destructive call without `confirm` asks (03 §3.4, §5.4): an answer, not a failure.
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
                let read = run(h, "colour.palette.list", json!({ "includeHidden": true }));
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
