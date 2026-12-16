//! Ruling G-28 item 3: what a drawing's payload and a skin's say of their gradient and texture fills
//! (`docs/canvas-format.md` §4.5, §4.6), and the pixels the canvas asks for (§23). Each record is judged against
//! `colour.fillMapping.get`, the answer the Edit Texture tool's handles are drawn from.

use serde_json::{Value, json};
use tt_render::canvas::{Paints, Record, SlotKind, object_tag};

use crate::c33_support::{INTRO, clear, drawing_at, square};
use crate::common::*;
use crate::support::*;

/// A picture no corner of which repeats: 6 x 4 pixels.
fn pattern() -> Vec<u8> {
    (0..24u8).flat_map(|i| [i * 10, 255 - i * 10, (i % 6) * 50, if i == 5 { 0 } else { 255 }]).collect()
}

fn texture(h: &tt_executor::ExecutorHandle, name: &str, tile: bool) -> String {
    let path = crate::c13_support::tmp().join(format!("{name}.png"));
    std::fs::write(&path, tt_render::encode_png(&pattern(), 6, 4).unwrap()).unwrap();
    ok(
        h,
        "colour.swatch.create",
        json!({ "paletteId": MAIN, "name": name, "kind": "texture",
                "value": { "image": path.to_string_lossy(), "tile": tile } }),
    );
    colour_id(h, &sw(name))
}

/// The image entry a texture swatch's Day value names.
fn image_of(h: &tt_executor::ExecutorHandle, swatch: &str) -> String {
    let s = ok(h, "colour.swatch.get", json!({ "colourId": sw(swatch) }));
    s["swatch"]["values"][style_id(h, MAIN, "Day")]["image"].as_str().unwrap_or_else(|| panic!("{s}")).to_owned()
}

/// `drawing_to_unit` undoes `matrix`, at three points that fix an affine map.
fn inverse(drawing_to_unit: [f32; 6], matrix: &Value, what: &str) {
    let m: Vec<f64> = matrix.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let d = drawing_to_unit.map(f64::from);
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
        let (x, y) = (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
        let (a, b) = (d[0] * x + d[2] * y + d[4], d[1] * x + d[3] * y + d[5]);
        assert!((a - u).abs() < 1e-4 && (b - v).abs() < 1e-4, "{what}: ({u}, {v}) comes back as ({a}, {b})");
    }
}

/// The record numbers of one object's gradient and texture records.
fn of_object(p: &Paints, object: &str) -> Vec<usize> {
    (0..p.flags.len()).filter(|i| p.flags[*i] >> 1 == object_tag(object)).collect()
}

#[test]
fn a_payload_names_the_object_mapping_and_image_of_every_fill() {
    let h = fixture();
    clear(&h);
    let (once, tiled) = (texture(&h, "Once", false), texture(&h, "Tiled", true));
    let (sky, glow, skin) = (colour_id(&h, &sw("Sky")), colour_id(&h, &sw("Glow")), colour_id(&h, &sw("Skin")));
    let element = ok(&h, "element.create", json!({ "type": "drawing", "name": "Set", "sceneId": INTRO }));
    let element = element["elementIds"][0].as_str().unwrap().to_owned();
    let mut objects = Vec::new();
    for (i, c) in [&sky, &glow, &once, &tiled, &skin].into_iter().enumerate() {
        let x = i as f64 * 200.0;
        let r = ok(
            &h,
            "draw.rectangle.add",
            json!({ "elementId": element, "frame": 1, "from": { "x": x, "y": -40 }, "to": { "x": x + 120.0, "y": 50 },
                    "layer": "new" }),
        );
        let zone = r["zoneIds"][0].as_str().unwrap().to_owned();
        ok(&h, "colour.paint.apply", json!({ "elementId": element, "frame": 1, "objectIds": [zone], "colourId": c }));
        objects.push(zone);
    }
    let drawing = drawing_at(&h, &element, 1);
    // One of each mapping is moved off its default, so a default written instead of the stored one is seen.
    ok(
        &h,
        "colour.fillMapping.set",
        json!({ "drawingId": drawing, "objectIds": [objects[3]],
                "mapping": { "texture": { "origin": { "x": 610, "y": -30 }, "xAxis": { "x": 30, "y": 10 },
                                          "yAxis": { "x": -8, "y": 25 } } } }),
    );
    ok(
        &h,
        "colour.fillMapping.set",
        json!({ "drawingId": drawing, "objectIds": [objects[0]],
                "mapping": { "linear": { "start": { "x": 10, "y": -20 }, "end": { "x": 80, "y": 30 } } } }),
    );
    let bytes = h.canvas_drawing(Some(&drawing), 1, 0, Default::default()).unwrap().bytes;
    let (d, p) = tt_render::canvas::decode_painted(&bytes).unwrap();
    for (i, object) in objects[..4].iter().enumerate() {
        let what = ["linear", "radial", "texture", "tiled texture"][i];
        let map = ok(&h, "colour.fillMapping.get", json!({ "drawingId": drawing, "objectId": object }));
        let found = of_object(&p, object);
        let [at] = found[..] else { panic!("{what}: records {found:?} of {:?}", p.flags) };
        match (&d.records[at], i) {
            (Record::Gradient { radial, drawing_to_unit, .. }, 0 | 1) => {
                assert_eq!(*radial, i == 1, "{what}");
                inverse(*drawing_to_unit, &map["matrix"], what);
            }
            (Record::Solid { vertices, .. }, 2 | 3) => {
                let t = p.textures.iter().find(|t| t.record == at).unwrap();
                assert_eq!((t.tile, t.width, t.height), (i == 3, 6, 4), "{what}");
                inverse(t.drawing_to_unit, &map["matrix"], what);
                assert_eq!(t.image_id, image_of(&h, ["Once", "Tiled"][i - 2]), "{what}");
                assert!(d.slots.iter().any(|s| s.kind == SlotKind::Texture && s.id == t.image_id), "{what}");
                let own = &d.slots[usize::from(vertices[0].slot)];
                assert_eq!(own.id, [&once, &tiled][i - 2].as_str(), "{what}: its vertices keep the colour's slot");
            }
            (r, _) => panic!("{what}: {r:?}"),
        }
    }
    // A solid fill carries no tag: it has no mapping to hold.
    assert!(of_object(&p, &objects[4]).is_empty());
    // A drawing of solids alone is 1.0's payload, byte for byte (minor 0).
    // (A new swatch is the current colour: the square's line takes a solid one.)
    ok(&h, "colour.current.set", json!({ "colourId": skin }));
    let plain = square(&h, "Plain", 30.0, &skin);
    let bytes = h.canvas_drawing(Some(&drawing_at(&h, &plain, 1)), 1, 0, Default::default()).unwrap().bytes;
    assert_eq!(bytes[6..8], [0, 0], "minor version");
}

#[test]
fn a_skins_gradient_carries_its_objects_tag_and_its_texture_stays_the_mean_colour() {
    let h = fixture();
    clear(&h);
    let once = texture(&h, "Once", false);
    ok(&h, "colour.current.set", json!({ "colourId": sw("Skin") }));
    for (colour, gradient) in [(colour_id(&h, &sw("Sky")), true), (once, false)] {
        let limb = square(&h, if gradient { "Limb one" } else { "Limb two" }, 30.0, &colour);
        let sk = ok(&h, "anim.skeleton.create", json!({ "skinIds": [limb] }))["skeletonId"].clone();
        let bone = json!({ "skeletonId": sk, "root": { "x": -1, "y": 0 }, "tip": { "x": 1, "y": 0 } });
        ok(&h, "anim.bone.create", bone);
        let drawing = drawing_at(&h, &limb, 1);
        let uses = ok(&h, "colour.usage.list", json!({ "colourId": colour, "includeObjectIds": true }))["uses"].clone();
        let here = uses.as_array().unwrap().iter().find(|u| u["drawingId"] == json!(drawing)).unwrap();
        let zone = here["objectIds"][0].as_str().unwrap().to_owned();
        let e = h.canvas_skin("cameraView", &limb, "0000000000000000", 0).unwrap_err();
        let stamp = e.details["stamp"].as_str().unwrap().to_owned();
        let p = tt_render::skin::decode_skin(&h.canvas_skin("cameraView", &limb, &stamp, 0).unwrap()).unwrap();
        let tagged: Vec<usize> =
            (0..p.records.len()).filter(|i| p.record_flags[*i] >> 1 == object_tag(&zone)).collect();
        if gradient {
            assert!(!tagged.is_empty(), "{:?}", p.record_flags);
            assert!(tagged.iter().all(|i| matches!(p.records[*i], Record::Gradient { .. })));
        } else {
            assert!(tagged.is_empty() && p.records.iter().all(|r| matches!(r, Record::Solid { .. })));
        }
    }
}

/// Ruling G-41 item 2: images asked for while the project closes are answered, each with its pixels or with a refusal.
#[test]
fn an_image_asked_for_while_the_project_closes_is_answered() {
    let h = fixture();
    texture(&h, "Once", false);
    let image = image_of(&h, "Once");
    let asks: Vec<_> = (0..4)
        .map(|_| {
            let (h, image) = (h.clone(), image.clone());
            std::thread::spawn(move || {
                let mut pictures = 0;
                // Ends with the first refusal, which comes when the project is gone.
                loop {
                    match h.canvas_image(&image, 64) {
                        Ok(b) => {
                            assert_eq!(&b[..4], b"TTIM");
                            pictures += 1;
                        }
                        Err(e) => return (pictures, e.code),
                    }
                }
            })
        })
        .collect();
    std::thread::sleep(std::time::Duration::from_millis(50));
    ok(&h, "project.close", json!({ "onUnsaved": "discard" }));
    for a in asks {
        let (pictures, code) = a.join().unwrap();
        assert!(pictures > 0, "asked before the project closed");
        assert!(code == "project.none" || code == "ref.notFound", "{code}");
    }
}

#[test]
fn the_canvas_reads_a_textures_pixels_at_the_side_it_asks_for() {
    let h = fixture();
    texture(&h, "Once", false);
    let image = image_of(&h, "Once");
    let size = |max: u32| {
        let b = h.canvas_image(&image, max).unwrap();
        assert_eq!(&b[..4], b"TTIM");
        let n = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        assert_eq!(b.len(), 16 + (n(8) * n(12) * 4) as usize, "at most {max}");
        (n(8), n(12))
    };
    // The image's own side is the bound: at it, one past it and far past it the whole image; below it, reduced.
    for (max, want) in
        [(6, (6, 4)), (7, (6, 4)), (u32::MAX, (6, 4)), (5, (5, 3)), (3, (3, 2)), (1, (1, 1)), (0, (1, 1))]
    {
        assert_eq!(size(max), want, "at most {max}");
    }
    let b = h.canvas_image(&image, 6).unwrap();
    for (i, (got, own)) in b[16..].chunks(4).zip(pattern().chunks(4)).enumerate() {
        let want = if own[3] == 0 { [0; 4] } else { [own[0], own[1], own[2], 255] };
        assert_eq!(got, want, "pixel {i}");
    }
    for gone in ["textures/gone.png", "", "../project.json"] {
        let e = h.canvas_image(gone, 64).unwrap_err();
        assert_eq!((e.code.as_str(), &e.details["ref"]), ("ref.notFound", &json!(gone)));
    }
}
