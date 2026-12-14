//! Design note 1 §4.6: `colour.usage.list` against `colour.missing.list`; pens; scope filters; the auto colour update
//! flag.

use serde_json::{Value, json};

use crate::common::*;
use crate::support::*;

fn total(u: &Value) -> u64 {
    ["zones", "lines", "brushStrokes", "texts"].iter().map(|k| u[k].as_u64().unwrap()).sum()
}

#[test]
fn usage_and_the_missing_list_read_the_same_walk() {
    let h = fixture();
    let all = ok(&h, "colour.usage.list", json!({}));
    let uses = all["uses"].as_array().unwrap();
    assert!(!uses.is_empty());
    // Delete every used colour without replacement: the missing list names the same colours and drawings.
    let mut expected: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for u in uses {
        expected
            .entry(u["colourId"].as_str().unwrap().to_owned())
            .or_default()
            .insert(u["drawingId"].as_str().unwrap().to_owned());
    }
    let mut orphaned = 0;
    for c in expected.keys() {
        orphaned += ok(&h, "colour.swatch.delete", json!({ "colourId": c }))["orphanedReferences"].as_u64().unwrap();
    }
    let missing = ok(&h, "colour.missing.list", json!({}));
    let mut got: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for m in missing["missing"].as_array().unwrap() {
        let set = got.entry(m["colourId"].as_str().unwrap().to_owned()).or_default();
        for d in m["drawingIds"].as_array().unwrap() {
            set.insert(d.as_str().unwrap().to_owned());
        }
    }
    assert_eq!(got, expected, "{missing}");
    assert_eq!(orphaned, uses.iter().map(total).sum::<u64>(), "every use is an orphaned reference");
}

#[test]
fn filters_narrow_the_uses_and_pens_are_listed_on_request() {
    let h = fixture();
    let all = ok(&h, "colour.usage.list", json!({}));
    let ink = colour_id(&h, &sw("Ink"));
    let one = ok(&h, "colour.usage.list", json!({ "colourId": ink }));
    let expect: Vec<&Value> = all["uses"].as_array().unwrap().iter().filter(|u| u["colourId"] == json!(ink)).collect();
    assert_eq!(one["uses"].as_array().unwrap().iter().collect::<Vec<_>>(), expect);
    let effects = ok(&h, "colour.usage.list", json!({ "paletteId": EFFECTS }));
    let white = colour_id(&h, "palette:\"Effects\"/swatch:\"White\"");
    assert!(effects["uses"].as_array().unwrap().iter().all(|u| u["colourId"] == json!(white)));
    let scene = ok(&h, "colour.usage.list", json!({ "scope": "scene" }));
    let sid = ok(&h, "colour.sceneStyles.get", json!({}))["sceneId"].clone();
    assert!(scene["uses"].as_array().unwrap().iter().all(|u| u["sceneIds"].as_array().unwrap().contains(&sid)));
    let pens = ok(&h, "colour.usage.list", json!({ "includePens": true }));
    assert!(!pens["pens"].as_array().unwrap().is_empty(), "{pens}");
    let ids = ok(&h, "colour.usage.list", json!({ "colourId": ink, "includeObjectIds": true }));
    for u in ids["uses"].as_array().unwrap() {
        assert_eq!(u["objectIds"].as_array().unwrap().len() as u64, total(u), "{u}");
    }
}

#[test]
fn the_auto_colour_update_flag_is_one_undoable_step() {
    let h = fixture();
    let r = ok(&h, "colour.autoColourUpdate.set", json!({ "enabled": true }));
    assert_eq!(r["enabled"], true);
    assert_eq!(last_label(&h), "Auto Colour Update");
    let steps = history(&h).1;
    ok(&h, "colour.autoColourUpdate.set", json!({ "enabled": true }));
    assert_eq!(history(&h).1, steps, "no step when nothing changes");
    ok(&h, "edit.undo", json!({}));
    let project = ok(&h, "doc.object.find", json!({ "type": "project", "limit": 1 }))["items"][0]["id"].clone();
    assert_eq!(get(&h, project.as_str().unwrap())["autoColourUpdate"], false);
}
