//! M5 C5.2b round 1, ruling E-82 item 3 (C52B-R1S-03; 04 line 818): a sheet drag near an edge scrolls the sheet, and
//! each later sample carries the sheet's scroll when it was taken. The destination is read at that scroll; what the
//! press grabbed stays fixed (E-23, E-28); the light-table panel's rectangle is in unscrolled pixels. Each expectation is
//! written from the geometry (D-23); the window's press and release commit it; the direct commands give the same state
//! (D-32).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const ROW: f64 = 20.0;
const COL: f64 = 80.0;

fn layout(surface: &str) -> Value {
    json!({"surface": surface, "zoomLevel": 6, "firstFrame": 1, "scrollTop": 0, "scrollLeft": 0, "platform": "windows"})
}

fn s(x: f64, y: f64) -> Value {
    json!({"x": x, "y": y, "modifiers": []})
}

/// A sample taken after the window scrolled the sheet to `top`, `left`.
fn s_at(x: f64, y: f64, top: f64, left: f64) -> Value {
    json!({"x": x, "y": y, "modifiers": [], "scrollTop": top, "scrollLeft": left})
}

fn shown(h: &ExecutorHandle) -> Vec<(String, Vec<(u32, u32)>)> {
    ok(h, "xsheet.exposures.get", json!({}))["columns"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["visible"] == true)
        .map(|c| {
            let runs = c["exposures"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| (r["from"].as_u64().unwrap() as u32, r["to"].as_u64().unwrap() as u32))
                .collect();
            (c["elementId"].as_str().unwrap().to_owned(), runs)
        })
        .collect()
}

fn state(h: &ExecutorHandle) -> Value {
    json!({
        "sheet": ok(h, "xsheet.exposures.get", json!({})),
        "selection": ok(h, "cell.selection.get", json!({})),
        "lightTable": ok(h, "xsheet.lightTable.list", json!({})),
        "app": ok(h, "app.state.get", json!({})),
        "rev": rev(h),
    })
}

/// The replay's plan equals the expectation; the window's press and release commit it; the direct commands agree.
fn three_way(setup: &dyn Fn(&ExecutorHandle), layout: Value, samples: Value, expected: Value) {
    let (hw, hd) = (fixture(), fixture());
    setup(&hw);
    setup(&hd);
    let plan = hw.timing_replay(Origin::User, layout.clone(), samples.clone(), false).unwrap()["plan"].clone();
    assert_eq!(plan, expected, "the interpreter's plan");
    let press = hw
        .timing_gesture(Origin::User, json!({"phase": "press", "layout": layout.clone(), "sample": samples[0]}))
        .unwrap();
    let out = hw
        .timing_gesture(
            Origin::User,
            json!({"phase": "release", "grabId": press["grabId"], "samples": samples.clone()}),
        )
        .unwrap();
    assert_eq!(out["plan"], expected, "the window's commit: {out}");
    for env in out["envelopes"].as_array().unwrap() {
        assert_eq!(env["status"], "ok", "{env}");
    }
    for c in expected["commands"].as_array().unwrap() {
        ok(&hd, c[0].as_str().unwrap(), c[1].clone());
    }
    assert_eq!(state(&hw), state(&hd), "the window's path and the direct commands");
    // The third way applied (ruling E-85 item 2, D-32): the replay committed on a fixture of its own gives the same
    // plan, envelopes and state.
    let (hr, applied) = applied_replay(setup, layout, samples);
    assert_eq!(applied["plan"], expected, "the applied replay's plan");
    assert_eq!(envelope_outcomes(&applied), envelope_outcomes(&out), "the applied replay's envelopes");
    assert_eq!(state(&hr), state(&hw), "the applied replay's state");
}

fn none(_: &ExecutorHandle) {}

#[test]
fn a_range_select_reads_its_far_corner_at_the_scrolled_position() {
    let cols = shown(&fixture());
    // Pressed on frame 2 of the first column; the window then scrolled 10 rows down and the pointer is on the row at
    // y = 30 of the view: frame 10 + 2 = 12 (without the scroll it would be frame 2).
    let x = COL / 2.0;
    three_way(
        &none,
        layout("xsheetGrid"),
        json!([s(x, ROW + 10.0), s(x, ROW + 10.0 + 8.0), s_at(x, ROW + 10.0, 10.0 * ROW, 0.0)]),
        json!({"kind": "commands", "commands": [
            ["cell.select", {"elementIds": [cols[0].0], "from": 2, "to": 12}],
            ["xsheet.currentCell.set", {"elementId": cols[0].0, "frame": 2}],
        ]}),
    );
}

#[test]
fn the_selected_cells_dragged_land_at_the_scrolled_frame() {
    let h = fixture();
    let cols = shown(&h);
    let bob = cols[0].0.clone();
    let (from, to) = cols[0].1[0];
    let options = ok(&h, "timeline.transferOptions.get", json!({"operation": "dragDrop"}))["options"].clone();
    let b = bob.clone();
    let select = move |h: &ExecutorHandle| {
        ok(h, "cell.select", json!({"elementIds": [b], "from": from, "to": to}));
    };
    let x = COL / 2.0;
    let y0 = f64::from(from - 1) * ROW + ROW / 2.0;
    // The pointer back where it was pressed, the sheet scrolled 5 rows: the cells move 5 frames down.
    three_way(
        &select,
        layout("xsheetGrid"),
        json!([s(x, y0), s(x, y0 + 8.0), s_at(x, y0, 5.0 * ROW, 0.0)]),
        json!({"kind": "commands", "commands": [
            ["cell.range.move", {"sourceElementIds": [bob], "from": from, "to": to, "targetFrame": from + 5,
                                 "mode": "move", "options": options}],
        ]}),
    );
}

#[test]
fn an_exposure_edge_dragged_lengthens_to_the_scrolled_frame() {
    let cols = shown(&fixture());
    let (_, to) = cols[0].1[0];
    let x = COL / 2.0;
    let edge = f64::from(to) * ROW - 1.0;
    // The pointer still on the edge's row, the sheet scrolled 3 rows: three frames added.
    three_way(
        &none,
        layout("xsheetGrid"),
        json!([s(x, edge), s(x, edge + 8.0), s_at(x, edge, 3.0 * ROW, 0.0)]),
        json!({"kind": "commands", "commands": [
            ["cell.exposure.add", {"elementIds": [cols[0].0], "from": to, "to": to, "frames": 3}],
        ]}),
    );
}

#[test]
fn a_header_dragged_drops_at_the_scrolled_column() {
    let h = fixture();
    let cols = shown(&h);
    assert!(cols.len() >= 3, "the fixture shows three columns at least");
    // Pressed on the first header; the pointer then at 0.4 of a column, the headers scrolled two columns: the drop is
    // read at 2.4 columns, as the same drag without a scroll released at x = 2.4 columns.
    let without = h
        .timing_replay(Origin::User, layout("xsheetHeaders"), json!([s(COL / 2.0, 10.0), s(COL * 2.4, 10.0)]), false)
        .unwrap()["plan"]
        .clone();
    assert_eq!(without["commands"][0][0], "element.order.set", "{without}");
    three_way(
        &none,
        layout("xsheetHeaders"),
        json!([s(COL / 2.0, 10.0), s(COL / 2.0 + 8.0, 10.0), s_at(COL * 0.4, 10.0, 0.0, 2.0 * COL)]),
        without,
    );
}

#[test]
fn the_light_table_panel_takes_a_drop_after_a_scroll() {
    let h = fixture();
    let ids: Vec<String> = shown(&h).into_iter().map(|c| c.0).collect();
    let i2 = ids.clone();
    let select = move |h: &ExecutorHandle| {
        ok(h, "cell.select", json!({"elementIds": i2, "from": 1, "to": 4}));
    };
    let mut with_panel = layout("xsheetGrid");
    with_panel["lightTable"] = json!({"x": 0.0, "y": 600.0, "width": 400.0, "height": 200.0});
    // The same drop with and without a scroll during the drag: the panel's rectangle does not scroll.
    select(&h);
    let plain = h
        .timing_replay(Origin::User, with_panel.clone(), json!([s(40.0, 30.0), s(70.0, 700.0)]), false)
        .unwrap()["plan"]
        .clone();
    assert_eq!(plain["commands"][0][0], "xsheet.lightTable.add", "{plain}");
    three_way(&select, with_panel, json!([s(40.0, 30.0), s(40.0, 38.0), s_at(70.0, 700.0, 400.0, 160.0)]), plain);
}

#[test]
fn a_samples_scroll_is_bounded_as_its_coordinates_are() {
    let h = fixture();
    let x = COL / 2.0;
    for (member, sample) in [
        ("scrollTop", json!({"x": x, "y": 5.0, "modifiers": [], "scrollTop": 1.0e12})),
        ("scrollLeft", json!({"x": x, "y": 5.0, "modifiers": [], "scrollLeft": -1.0e12})),
    ] {
        let e = h.timing_replay(Origin::User, layout("xsheetGrid"), json!([s(x, 5.0), sample]), false).unwrap_err();
        assert_eq!(e.code, "arg.invalid", "{member}: {e:?}");
        let pointer = e.details["pointer"].as_str().unwrap_or_default().to_owned();
        assert!(pointer.ends_with(&format!("/1/{member}")), "{member}: {pointer}");
    }
}
