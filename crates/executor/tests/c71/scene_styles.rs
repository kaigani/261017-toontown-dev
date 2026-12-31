//! Ruling G-27 items 1 and 2 (finding C71B-R1A-03): the style a scene uses is resolved once, for the scene answers of
//! every view, the drawing's payload and the skin's, as the export resolves it (03 lines 116-119); and every other
//! reader of a colour's value says which scene's style it takes.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_render::canvas::{Record, SlotKind};

use crate::c33_support::{INTRO, clear, render as frame, square};
use crate::common::*;
use crate::support::*;

const SECOND: &str = "scene:\"Scene-2\"";
/// The centres of the four shapes (drawing units): the solid, the linear and radial gradients, the texture.
const AT: [f64; 4] = [-300.0, -100.0, 100.0, 300.0];

/// One drawing holding a solid, a linear, a radial and a texture fill, and a skin element filled with the linear one,
/// all in the Intro scene at frame 1. Each swatch has other colours in Day and in Night; the scene starts in Day.
struct Stage {
    h: ExecutorHandle,
    drawing: String,
    element: String,
    /// The same drawings' element in the second scene.
    second: String,
    skin: String,
    colours: [String; 4],
    day: String,
    night: String,
}

fn png(rgba: [u8; 4]) -> String {
    let dir = crate::c13_support::tmp();
    let path = dir.join(format!("{}-{}.png", rgba[0], rgba[2]));
    let px: Vec<u8> = (0..64).flat_map(|_| rgba).collect();
    std::fs::write(&path, tt_render::encode_png(&px, 8, 8).unwrap()).unwrap();
    path.to_string_lossy().into_owned()
}

fn stage() -> Stage {
    let h = fixture();
    clear(&h);
    let set = |swatch: &str, style: &str, value: Value| {
        let mut p = json!({ "colourId": sw(swatch), "styleId": st(style) });
        p.as_object_mut().unwrap().extend(value.as_object().unwrap().clone());
        ok(&h, "colour.swatch.set", p);
    };
    let stops = |a: &str, b: &str| json!({ "stops": [{ "position": 0, "rgba": a }, { "position": 1, "rgba": b }] });
    set("Skin", "Day", json!({ "rgba": "#FF0000FF" }));
    set("Skin", "Night", json!({ "rgba": "#800000FF" }));
    set("Sky", "Day", stops("#FF0000FF", "#0000FFFF"));
    set("Sky", "Night", stops("#00FF00FF", "#000000FF"));
    set("Glow", "Day", stops("#FFFF00FF", "#FF00FFFF"));
    set("Glow", "Night", stops("#004080FF", "#202020FF"));
    let weave = json!({ "paletteId": MAIN, "name": "Weave", "kind": "texture",
                        "value": { "image": png([200, 40, 30, 255]), "tile": false } });
    ok(&h, "colour.swatch.create", weave);
    set("Weave", "Night", json!({ "image": png([20, 40, 90, 255]) }));
    let colours = ["Skin", "Sky", "Glow", "Weave"].map(|n| colour_id(&h, &sw(n)));
    let element = ok(&h, "element.create", json!({ "type": "drawing", "name": "Set", "sceneId": INTRO }))["elementIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    for (x, c) in AT.iter().zip(&colours) {
        let r = ok(
            &h,
            "draw.rectangle.add",
            json!({ "elementId": element, "frame": 1, "from": { "x": x - 50.0, "y": -50 },
                    "to": { "x": x + 50.0, "y": 50 }, "layer": "new" }),
        );
        ok(
            &h,
            "colour.paint.apply",
            json!({ "elementId": element, "frame": 1, "objectIds": [r["zoneIds"][0]], "colourId": c }),
        );
    }
    let drawing = crate::c33_support::drawing_at(&h, &element, 1);
    let skin = square(&h, "Limb", 30.0, &colours[1]);
    let sk = ok(&h, "anim.skeleton.create", json!({ "name": "Body", "skinIds": [skin] }))["skeletonId"].clone();
    let bone = json!({ "skeletonId": sk, "root": { "x": -1, "y": 0 }, "tip": { "x": 1, "y": 0 } });
    ok(&h, "anim.bone.create", bone);
    // The second scene shows the same drawing: a pasted element shares its drawings.
    ok(&h, "edit.copy", json!({ "context": "staging", "objectIds": [element] }));
    ok(&h, "app.context.set", json!({ "sceneId": get(&h, SECOND)["id"], "frame": 1 }));
    ok(&h, "edit.paste", json!({ "context": "staging" }));
    let doc = h.snapshot().unwrap().unwrap();
    let bank = |id: &str| doc.element(&tt_model::Id::parse(id).unwrap()).unwrap().drawing_bank_id().clone();
    let second = doc
        .elements()
        .map(|e| e.id().as_str().to_owned())
        .find(|id| *id != element && bank(id) == bank(&element))
        .expect("the pasted element shares the drawings");
    let (day, night) = (style_id(&h, MAIN, "Day"), style_id(&h, MAIN, "Night"));
    let s = Stage { h, drawing, element, second, skin, colours, day, night };
    s.select(INTRO, &s.day.clone());
    s.show(INTRO);
    s
}

impl Stage {
    fn select(&self, scene: &str, style: &str) {
        ok(&self.h, "colour.style.select", json!({ "paletteId": MAIN, "styleId": style, "sceneId": scene }));
    }

    /// The scene current, with the drawing shown in the Drawing view.
    fn show(&self, scene: &str) {
        let id = get(&self.h, scene)["id"].clone();
        ok(&self.h, "app.context.set", json!({ "sceneId": id, "frame": 1 }));
        let element = if scene == INTRO { &self.element } else { &self.second };
        ok(&self.h, "app.context.set", json!({ "elementId": element }));
    }

    /// What the export draws at the four centres: the drawing on its own in `scene`'s styles.
    fn export(&self, scene: &str) -> [[u8; 4]; 4] {
        let r = frame(
            &self.h,
            json!({ "drawingId": self.drawing, "composition": "element", "sceneId": scene, "width": 701,
                    "background": "#FFFFFFFF" }),
        );
        AT.map(|x| r.at(((x + 350.0) * f64::from(r.w) / 701.0) as u32, r.h / 2))
    }

    fn answer(&self, view: &str) -> Value {
        serde_json::to_value(self.h.canvas_scene(view).unwrap()).unwrap()
    }

    fn payload(&self, d: &tt_render::canvas::CanvasDrawing) -> [[u8; 4]; 4] {
        let slot = |c: &str| d.slots.iter().position(|s| s.id == c).map(|i| (i, &d.slots[i])).unwrap();
        std::array::from_fn(|k| {
            let (i, s) = slot(&self.colours[k]);
            match s.kind {
                SlotKind::Gradient => middle(&d.records, i, k == 2),
                _ => s.rgba,
            }
        })
    }

    /// Every view, the drawing's payload and the skin's show the export's colours in `scene`'s styles. Returns the
    /// colours and the stamp.
    fn agrees(&self, scene: &str, what: &str) -> ([[u8; 4]; 4], Value) {
        let want = self.export(scene);
        let bytes = self.h.canvas_drawing(Some(&self.drawing), 1, 0, Default::default()).unwrap().bytes;
        let got = self.payload(&tt_render::canvas::decode(&bytes).unwrap());
        for k in 0..4 {
            near(got[k], want[k], &format!("{what}: the payload's shape {k}"));
        }
        let (drawing, camera) = (self.answer("drawingView"), self.answer("cameraView"));
        for (view, a) in [("Drawing view", &drawing), ("Camera view", &camera)] {
            assert_eq!(a["colours"][&self.colours[0]], json!(want[0]), "{what}: the {view}'s solid");
        }
        assert_eq!(drawing["paletteStamp"], camera["paletteStamp"], "{what}: one stamp");
        let current = drawing["entries"].as_array().unwrap().iter().find(|e| e["role"] == "current").unwrap();
        assert_eq!(current["drawingId"], json!(self.drawing), "{what}: the Drawing view shows the drawing");
        if scene == INTRO {
            let e = self.h.canvas_skin("cameraView", &self.skin, "0000000000000000", 0).unwrap_err();
            let stamp = e.details["stamp"].as_str().unwrap().to_owned();
            let p = tt_render::skin::decode_skin(&self.h.canvas_skin("cameraView", &self.skin, &stamp, 0).unwrap());
            let p = p.unwrap();
            let i = p.slots.iter().position(|s| s.id == self.colours[1]).unwrap();
            near(middle(&p.records, i, false), want[1], &format!("{what}: the skin's payload"));
            // The whole picture, as the Camera view composes it: the skin lies over the frame's centre.
            let r = frame(&self.h, json!({ "frame": 1, "scale": 0.25, "sceneId": scene }));
            // A small shape: half a pixel beside the centre is 5 levels of its gradient.
            let got = r.at(r.w / 2, r.h / 2);
            let off = got.iter().zip(want[1]).map(|(a, b)| a.abs_diff(b)).max().unwrap();
            assert!(off <= 8, "{what}: the exported skin: {got:?} against {:?}", want[1]);
        }
        (want, drawing["paletteStamp"].clone())
    }
}

/// The colour of slot `slot`'s gradient at the middle of a square: half way along a linear one, a radial one's centre.
fn middle(records: &[Record], slot: usize, radial_centre: bool) -> [u8; 4] {
    let stops = records
        .iter()
        .find_map(|r| match r {
            Record::Gradient { stops, vertices, .. } if usize::from(vertices[0].slot) == slot => Some(stops),
            _ => None,
        })
        .unwrap();
    if radial_centre {
        return stops[0].1;
    }
    std::array::from_fn(|i| ((f64::from(stops[0].1[i]) + f64::from(stops[1].1[i])) / 2.0).round() as u8)
}

fn near(got: [u8; 4], want: [u8; 4], what: &str) {
    assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3), "{what}: {got:?} against {want:?}");
}

/// Finding C71B-R1A-03, the whole of it: after a style change, its undo and its redo, every view's answer, the payload
/// of the drawing and of a skin carry the export's colours, and the stamp the window reloads by changes with them.
#[test]
fn every_view_and_payload_shows_the_scenes_style() {
    let s = stage();
    let (day, day_stamp) = s.agrees(INTRO, "Day");
    assert_eq!(day[0], [255, 0, 0, 255], "the fixture is in Day");
    s.select(INTRO, &s.night.clone());
    let (night, night_stamp) = s.agrees(INTRO, "Night");
    for k in 0..4 {
        let differs = day[k].iter().zip(night[k]).any(|(a, b)| a.abs_diff(b) > 20);
        assert!(differs, "control: shape {k} is another colour in Night: {:?} {:?}", day[k], night[k]);
    }
    assert_ne!(day_stamp, night_stamp, "the window loads the payloads again");
    ok(&s.h, "edit.undo", json!({}));
    assert_eq!(s.agrees(INTRO, "undone"), (day, day_stamp));
    ok(&s.h, "edit.redo", json!({}));
    assert_eq!(s.agrees(INTRO, "redone"), (night, night_stamp));
}

/// Two scenes that show the same drawing, in two styles: going from one to the other changes the colours and the
/// stamp, though nothing in the document changed; a change of the scene not shown leaves both.
#[test]
fn two_scenes_show_one_drawing_each_in_its_style() {
    let s = stage();
    s.select(SECOND, &s.night.clone());
    let (day, day_stamp) = s.agrees(INTRO, "the first scene");
    let rev = s.answer("drawingView")["documentRev"].clone();
    s.show(SECOND);
    let (night, night_stamp) = s.agrees(SECOND, "the second scene");
    assert_eq!(s.answer("drawingView")["documentRev"], rev, "nothing in the document changed");
    assert_ne!(day, night);
    assert_ne!(day_stamp, night_stamp);
    s.show(INTRO);
    assert_eq!(s.agrees(INTRO, "back in the first"), (day, day_stamp.clone()));
    s.select(SECOND, &s.day.clone());
    assert_eq!(s.agrees(INTRO, "the other scene changed"), (day, day_stamp));
}

/// The headless pictures of the Drawing view are in the scene's style too, as the view is.
#[test]
fn the_drawing_views_screenshot_is_in_the_scenes_style() {
    let s = stage();
    let shot = || {
        let r = ok(
            &s.h,
            "render.frame.run",
            json!({ "composition": "activeView", "width": 400, "background": "#FFFFFFFF" }),
        );
        tt_render::decode_png(&tt_persist::b64::decode(r["data"].as_str().unwrap()).unwrap(), 4096).unwrap().2
    };
    ok(&s.h, "view.active.set", json!({ "viewId": "drawingView" }));
    let day = shot();
    s.select(INTRO, &s.night.clone());
    let night = shot();
    let holds = |px: &[u8], c: [u8; 4]| px.as_chunks::<4>().0.contains(&c);
    assert!(holds(&day, [255, 0, 0, 255]) && !holds(&day, [128, 0, 0, 255]), "Day's red");
    assert!(holds(&night, [128, 0, 0, 255]) && !holds(&night, [255, 0, 0, 255]), "Night's red");
}

/// G-27 item 2: `colour.pick` answers the value of the current scene's style, or of the scene named.
#[test]
fn a_pick_answers_the_scenes_value() {
    let s = stage();
    let pick = |scene: Option<&str>| {
        let mut p = json!({ "point": { "x": AT[0], "y": 0 }, "space": "drawing", "drawingId": s.drawing });
        if let Some(sc) = scene {
            p["sceneId"] = json!(sc);
        }
        ok(&s.h, "colour.pick", p)["rgba"].clone()
    };
    s.select(SECOND, &s.night.clone());
    assert_eq!(pick(None), "#FF0000FF");
    assert_eq!(pick(Some(SECOND)), "#800000FF");
    s.select(INTRO, &s.night.clone());
    assert_eq!(pick(None), "#800000FF");
    let e = err(
        &s.h,
        "colour.pick",
        json!({ "point": { "x": 0, "y": 0 }, "space": "drawing", "drawingId": s.drawing, "sceneId": "scene:\"None\"" }),
    );
    assert_ne!(e.code, "internal", "{e:?}");
}

/// G-27 item 2: a click with a texture that tiles in one style only maps it as the current scene shows it: at its own
/// size where it tiles, over the shape's box where it does not (03 §7.2).
#[test]
fn a_click_maps_a_texture_as_the_scene_shows_it() {
    let s = stage();
    ok(&s.h, "colour.swatch.set", json!({ "colourId": sw("Weave"), "styleId": st("Night"), "tile": true }));
    let zone = |h: &ExecutorHandle| {
        ok(h, "colour.pick", json!({ "point": { "x": AT[3], "y": 0 }, "space": "drawing", "drawingId": s.drawing }))
            ["object"]["objectId"]
            .clone()
    };
    let width = || {
        let object = zone(&s.h);
        ok(
            &s.h,
            "colour.paint.apply",
            json!({ "drawingId": s.drawing, "objectIds": [object], "colourId": s.colours[3] }),
        );
        let m = ok(&s.h, "colour.fillMapping.get", json!({ "drawingId": s.drawing, "objectId": zone(&s.h) }));
        m["matrix"][0].as_f64().unwrap()
    };
    assert!((width() - 100.0).abs() < 1e-6, "Day: over the box");
    s.select(INTRO, &s.night.clone());
    assert!((width() - 8.0).abs() < 1e-6, "Night: its own 8 pixels");
}

/// G-27 item 2: a merge that depends on opacity (02 §8.1) takes a colour as opaque only when it is in every style, so
/// the drawing's geometry is the same whichever scene is shown.
#[test]
fn opacity_holds_in_every_style() {
    // Whether flattening keeps a line wholly under a shape filled with the solid.
    let kept = |day: &str, night: &str, shown: &str| {
        let s = stage();
        ok(&s.h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "styleId": st("Day"), "rgba": day }));
        ok(&s.h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "styleId": st("Night"), "rgba": night }));
        s.select(INTRO, &style_id(&s.h, MAIN, shown));
        let line = ok(
            &s.h,
            "draw.polyline.add",
            json!({ "drawingId": s.drawing, "points": [{ "x": 20, "y": 330 }, { "x": 60, "y": 340 }], "snap": false,
                    "layer": "new" }),
        );
        let up = ok(
            &s.h,
            "draw.rectangle.add",
            json!({ "drawingId": s.drawing, "from": { "x": 0, "y": 300 }, "to": { "x": 100, "y": 360 },
                    "layer": "new" }),
        );
        ok(
            &s.h,
            "colour.paint.apply",
            json!({ "drawingId": s.drawing, "points": [{ "x": 50, "y": 315 }], "colourId": s.colours[0] }),
        );
        let r =
            ok(&s.h, "draw.flatten.apply", json!({ "drawingId": s.drawing, "ids": [line["layerId"], up["layerId"]] }));
        !r["removedIds"].as_array().unwrap().contains(&line["strokeIds"][0])
    };
    let clear = "#FF000080";
    for shown in ["Day", "Night"] {
        assert!(!kept("#FF0000FF", "#800000FF", shown), "control: an opaque colour hides it, {shown} shown");
        assert!(kept("#FF0000FF", clear, shown), "clear in Night, {shown} shown");
        assert!(kept(clear, "#800000FF", shown), "clear in Day, {shown} shown");
    }
}

/// G-27 item 2, unchanged: a drawing rendered on its own names no scene, so it takes the first style (03 line 119).
#[test]
fn a_drawing_on_its_own_takes_the_first_style() {
    let s = stage();
    let sha =
        || ok(&s.h, "draw.drawing.render", json!({ "drawingId": s.drawing, "width": 200 }))["pixelsSha256"].clone();
    let day = sha();
    s.select(INTRO, &s.night.clone());
    assert_eq!(sha(), day);
}
