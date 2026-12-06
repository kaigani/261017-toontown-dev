//! M6 C6.3a step 3 (builder), design note 11 §4.3: renders deform skin elements (05 §13.3). A painted square of half-side
//! 100 du (±1 field) at the origin, skinned to one bone from (−1, 0) to (1, 0), rendered at scale 0.25 (40 pixels a
//! field, the origin at pixel (240, 135), as `c33_render` measures). Each expected pixel is computed from 05 §13.3's
//! step 1, D = B_current · S(L_current ÷ L_rest, 1) · B_rest⁻¹, with one bone of weight 1.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::json;
use tt_executor::ExecutorHandle;

const PAPER: [u8; 4] = [255, 255, 255, 255];

/// The square in a new skeleton's skin with one bone, rest from (−1, 0) to (1, 0): (handle, skeleton, bone, colour).
fn skinned_square() -> (ExecutorHandle, String, String, String, [u8; 4]) {
    let h = fixture();
    clear(&h);
    let (c, rgba) = solids(&h, 1)[0].clone();
    let sq = square(&h, "Square", 100.0, &c);
    let made = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}));
    let sk = made["skeletonId"].as_str().unwrap().to_owned();
    let bone = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 1, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.bone.influence.set", json!({"boneId": bone, "type": "infinite"}));
    (h, sq, sk, bone, rgba)
}

fn frame1(h: &ExecutorHandle) -> Img {
    render(h, json!({ "frame": 1, "scale": 0.25 }))
}

/// 05 line 583: "Deformable | bool | on for skin-group members": a skin element is made deformable on joining.
#[test]
fn a_skin_element_is_deformable() {
    let (h, sq, ..) = skinned_square();
    let node = ok(&h, "anim.node.get", json!({"nodeId": sq}));
    assert_eq!(node["options"]["deformable"], true, "{node}");
}

/// At rest D is the identity: the square is where it was (pixels 200..280 × 95..175).
#[test]
fn at_rest_the_skin_is_undeformed() {
    let (h, _, _, _, rgba) = skinned_square();
    let img = frame1(&h);
    assert_eq!(img.at(240, 135), rgba);
    assert_eq!(img.at(205, 135), rgba);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(195, 135), PAPER);
    assert_eq!(img.at(285, 135), PAPER);
}

/// "the bone's own stretch acts along its length only": the bone's length 2 → 4 at frame 1 gives x′ = −1 + 2 (x + 1),
/// y′ = y. The square's x from −1..1 becomes −1..3 fields (pixels 200..360); its y stays ±1 field (pixels 95..175).
#[test]
fn a_stretched_bone_stretches_the_skin_along_its_length_only() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    let img = frame1(&h);
    assert_eq!(img.at(205, 135), rgba, "the left edge stays");
    assert_eq!(img.at(195, 135), PAPER);
    assert_eq!(img.at(350, 135), rgba, "the right edge at x = 3 fields");
    assert_eq!(img.at(370, 135), PAPER);
    assert_eq!(img.at(300, 100), rgba, "the height is unchanged");
    assert_eq!(img.at(300, 90), PAPER);
    assert_eq!(img.at(300, 170), rgba);
    assert_eq!(img.at(300, 180), PAPER);
}

/// A root bone moved from (−1, 0) to (0, 0): D = T(1, 0), the square at x 0..2 fields (pixels 240..320).
#[test]
fn a_moved_bone_carries_the_skin() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "x": 0}]}));
    let img = frame1(&h);
    assert_eq!(img.at(245, 135), rgba);
    assert_eq!(img.at(315, 135), rgba);
    assert_eq!(img.at(235, 135), PAPER);
    assert_eq!(img.at(325, 135), PAPER);
}

/// 05 §13.3 step 6: "Elements with deformable off inside the skin group are transformed rigidly with the skeleton.
/// Deformation can be disabled per skeleton." Either way the stretched bone leaves the square as it was.
#[test]
fn deformable_off_or_deformation_off_draws_the_skin_rigidly() {
    let (h, sq, sk, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    ok(&h, "element.properties.set", json!({"elementId": sq, "deformable": false}));
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER, "not stretched");
    ok(&h, "element.properties.set", json!({"elementId": sq, "deformable": true}));
    assert_eq!(frame1(&h).at(350, 135), rgba, "deformable again: stretched");
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER, "deformation off: not stretched");
}

/// Step 3: "A point with total weight 0 is not deformed": an elliptical zone far from the square leaves it in place.
#[test]
fn a_skin_no_bone_reaches_is_not_deformed() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    ok(&h, "anim.bone.rest.set", json!({"boneId": bone, "x": 20, "y": 20}));
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": bone, "type": "elliptical", "lengthRadius": 0.5, "widthRadius": 0.2}),
    );
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER);
}

/// A render of a deformed skin is deterministic (the raster determinism rule, 09).
#[test]
fn a_deformed_render_repeats_exactly() {
    let (h, _, _, bone, _) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 3, "rotation": 30}]}));
    let a = frame1(&h);
    let b = frame1(&h);
    assert_eq!(a.png, b.png);
}

mod c13_support;

use serde_json::Value;
use tt_model::change::PatchOp;
use tt_model::document::EntryKey;

fn image() -> (u32, u32, Vec<u8>) {
    let (w, h) = (8u32, 4u32);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if (x, y) == (5, 2) {
                px.extend([0, 0, 0, 0]);
            } else {
                px.extend([u8::try_from(20 + x * 25).unwrap(), u8::try_from(30 + y * 50).unwrap(), 200, 255]);
            }
        }
    }
    (w, h, px)
}

fn replace(path: &str, value: Value) -> PatchOp {
    PatchOp {
        op: "replace",
        from: None,
        path: path.into(),
        range: None,
        value: Some(value),
        old_value: None,
        elided: false,
    }
}

/// Opens the fixture with its image element's bitmap replaced by the test image at native size, its top-left on output
/// pixel (`k`, `m`) of a render at the camera size.
fn open_with_bitmap(k: u32, m: u32) -> (ExecutorHandle, String, String) {
    use tt_persist::container::{BlobData, Blobs};
    let doc = tt_model::fixture::sample_document(1).unwrap();
    let (cw, ch) = (f64::from(*doc.project().camera_width()), f64::from(*doc.project().camera_height()));
    let bg = doc.elements().find(|e| e.name() == "Background").unwrap();
    let element = bg.id().as_str().to_owned();
    let drawing = bg.exposure().as_ref().unwrap()[0].0.clone().unwrap();
    let node = doc.drawing(&drawing).unwrap().nodes()[0].id().as_str().to_owned();
    let (w, h, px) = image();
    let png = tt_render::encode_png(&px, w, h).unwrap();
    let entry = format!("banks/{}/{}/{node}.png", doc.bank_of(&drawing).unwrap().as_str(), drawing.as_str());
    let sha = {
        use sha2::Digest;
        sha2::Sha256::digest(&png).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    // Native size: s = 1200 / camera width du per pixel; the image's top-left at drawing point (tx, ty).
    let s = 1200.0 / cw;
    let (tx, ty) = (-600.0 + s * f64::from(k), 600.0 * ch / cw - s * f64::from(m));
    let ops = vec![
        replace("/nodes/0/width", json!(w)),
        replace("/nodes/0/height", json!(h)),
        replace("/nodes/0/transform", json!([s, 0, 0, -s, tx, ty])),
        replace(
            "/nodes/0/image",
            json!({ "entry": entry, "mediaType": "image/png", "size": png.len(), "sha256": sha }),
        ),
    ];
    let (doc, _) = doc.with_patched_entries(&[(EntryKey::Drawing(drawing.clone()), ops)]).unwrap();
    let mut blobs = Blobs::default();
    blobs.insert(entry, BlobData::Bytes(std::sync::Arc::new(png)));
    blobs.insert(
        "media/as_01K742SG0G5HPQ0RBF5X4DSR0W.wav".into(),
        BlobData::Bytes(std::sync::Arc::new(vec![0; 352_844])),
    );
    let dir = c13_support::tmp();
    let preserved = tt_persist::load::Preserved::default();
    let input = tt_persist::save::SaveInput {
        doc: &doc,
        preserved: &preserved,
        blobs: &blobs,
        session: None,
        saved_at: "2026-10-01T09:00:00Z".into(),
    };
    let path = dir.join("Bitmap.animpkg");
    tt_persist::save::save_package(&path, &input, None).unwrap();
    let h = c13_support::spawn(&dir.join("user"));
    c13_support::job_ok(&h, "project.open", json!({ "path": path.to_string_lossy() }));
    ok(&h, "element.visibility.set", json!({ "elementIds": [BOB], "scope": "scene", "visible": false }));
    (h, element, node)
}

/// Step 5: "Bitmap images are triangulated on a regular grid … and drawn as textured meshes." The 8 × 4 image of
/// `c33_bitmap` at native size (one image pixel one output pixel) in a skeleton's skin, its one bone moved 0.25 field
/// along X (40 output pixels: 1920 pixels for the camera's 12 fields): every image pixel is drawn 40 pixels to the right.
/// The grid's cells are half a pixel here, so every pixel is crossed by shared triangle edges: the drawn image equals
/// the image only because those edges do not leave seams (`render_skin`'s grown shared edges).
#[test]
fn a_bitmap_skin_is_drawn_as_a_textured_mesh() {
    let (k, m) = (100, 50);
    let (h, element, _) = open_with_bitmap(k, m);
    let made = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [element]}));
    let sk = made["skeletonId"].as_str().unwrap().to_owned();
    let bone = ok(&h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 0}}))
        ["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.bone.influence.set", json!({"boneId": bone, "type": "infinite"}));
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "x": 0.25}]}));
    let r = render(&h, json!({ "frame": 1 }));
    let (w, hh, px) = image();
    let white = [255u8, 255, 255, 255];
    let mut worst = 0u8;
    for y in 0..hh {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let want = if px[i + 3] == 0 { white } else { [px[i], px[i + 1], px[i + 2], 255] };
            let got = r.at(k + 40 + x, m + y);
            for c in 0..4 {
                worst = worst.max(got[c].abs_diff(want[c]));
            }
        }
    }
    assert_eq!(worst, 0, "the moved image differs by {worst}");
    // The old place is empty and nothing spills past the moved image's edges.
    assert_eq!(r.at(k + 2, m + 1), white);
    for (x, y) in [(k + 40 - 1, m + 1), (k + 40 + w, m + 1)] {
        assert_eq!(r.at(x, y), white, "outside at ({x}, {y})");
    }
}

/// Design note 11 §4.2: the weights are cached by the rest values and zones, so a pose change reuses them and a zone
/// change does not. The same skin rendered stretched, then with the bone's zone moved away from it, then stretched
/// further: each render is what its own rest values and pose give.
#[test]
fn the_weights_cache_follows_the_rest_values_and_zones() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    assert_eq!(frame1(&h).at(350, 135), rgba, "stretched");
    // A zone that does not reach the square: no weight, so not deformed (the cached weights are not reused).
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": bone, "type": "elliptical", "lengthRadius": 0.01, "widthRadius": 0.01}),
    );
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER, "the moved zone leaves the square in place");
    // Back to infinite and stretched further (length 2 → 5: x′ = −1 + 2.5 (x + 1), the right edge at 4 fields).
    ok(&h, "anim.bone.influence.set", json!({"boneId": bone, "type": "infinite"}));
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 5}]}));
    let img = frame1(&h);
    assert_eq!(img.at(390, 135), rgba, "the right edge at x = 4 fields");
    assert_eq!(img.at(410, 135), PAPER);
}

/// Design note 12 §1: a stroke's outline deforms, as the view deforms it. A vertical pencil line 20 du wide (8 pixels)
/// at x = 0, skinned to the bone from (−1, 0) to (1, 0) stretched 2 → 4: x′ = −1 + 2 (x + 1), so the line is drawn at
/// x = 1 field (pixel 280) and 16 pixels wide (its width along the bone doubles).
#[test]
fn a_stretched_bone_thickens_a_line_along_its_length() {
    let h = fixture();
    clear(&h);
    let (c, rgba) = solids(&h, 1)[0].clone();
    let id = ok(&h, "element.create", json!({ "type": "drawing", "name": "Line", "sceneId": INTRO }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &h,
        "draw.stroke.add",
        json!({ "elementId": id, "frame": 1, "kind": "pencil", "points": [{"x": 0, "y": -100}, {"x": 0, "y": 100}],
                "fit": false, "thickness": 20, "colourId": c }),
    );
    let d = drawing_at(&h, &id, 1);
    let name = get(&h, &d)["name"].as_str().unwrap().to_owned();
    ok(
        &h,
        "xsheet.exposures.set",
        json!({ "columns": [{ "elementId": id, "from": 1, "to": 48, "exposures": [{ "drawing": name, "from": 1, "to": 48 }] }] }),
    );
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [id]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let bone = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 1, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.bone.influence.set", json!({"boneId": bone, "type": "infinite"}));
    let img = frame1(&h);
    assert_eq!(img.at(240, 135), rgba, "at rest: the line at x = 0");
    assert_eq!(img.at(247, 135), PAPER, "at rest: 8 pixels wide");
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    let img = frame1(&h);
    assert_eq!(img.at(280, 135), rgba, "stretched: the line at x = 1 field");
    assert_eq!(img.at(286, 135), rgba, "stretched: wider than 8 pixels");
    assert_eq!(img.at(274, 135), rgba);
    assert_eq!(img.at(292, 135), PAPER, "stretched: 16 pixels wide, not more");
    assert_eq!(img.at(268, 135), PAPER);
}

/// The TTSK stamp the Camera view would name for `element` (asked with a wrong stamp, the refusal carries it).
fn current_stamp(h: &ExecutorHandle, element: &str) -> String {
    let e = h.canvas_skin("cameraView", element, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    e.details["stamp"].as_str().unwrap().to_owned()
}

/// Design note 12 §2-§3, `docs/canvas-format.md` §18-§19.4: `canvas_skin` answers the skin's TTSK payload: the drawing's
/// geometry in the skeleton's rest space with each vertex's weights, the weights those of `anim.skeleton.deform.get`
/// at the same rest points. A pose change keeps the stamp and the payload; a zone change makes the old stamp stale.
#[test]
fn canvas_skin_answers_the_rest_space_geometry_and_its_weights() {
    let (h, sq, sk, bone, _) = skinned_square();
    // A second bone, chained, so the weights vary across the square.
    let second =
        ok(&h, "anim.bone.create", json!({"skeletonId": sk, "parentBoneId": bone, "tip": {"x": 1, "y": 2}}))["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
    ok(&h, "anim.bone.influence.set", json!({"boneId": second, "type": "infinite"}));
    let stamp = current_stamp(&h, &sq);
    let bytes = h.canvas_skin("cameraView", &sq, &stamp, 0).unwrap();
    let p = tt_render::skin::decode_skin(&bytes).unwrap();
    assert_eq!(p.bone_count, 2);
    assert_eq!(p.quality, 1, "medium, the default");
    assert_eq!(format!("el_{}", p.element_id), sq);
    assert_eq!(format!("el_{}", p.skeleton_id), sk);
    // The square's fill and its pencil outline, in rest space (the skeleton at the origin: ±100 du and the line).
    assert!(
        p.bounds[0] <= -100.0 && p.bounds[2] >= 100.0 && p.bounds[1] <= -100.0 && p.bounds[3] >= 100.0,
        "{:?}",
        p.bounds
    );
    assert!(
        p.records.iter().any(|r| matches!(r, tt_render::canvas::Record::Solid { vertices, .. }
            if vertices.iter().any(|v| v.flags & tt_render::canvas::VERTEX_STROKE != 0))),
        "the outline's mesh carries the stroke flag"
    );
    // The weights are 05 §13.3's, as anim.skeleton.deform.get answers them at the same rest points (fields).
    let pos = tt_render::skin::positions(&p.records);
    let bones = ok(&h, "anim.skeleton.get", json!({"skeletonId": sk}))["bones"].as_array().unwrap().clone();
    for i in [0, pos.len() / 2, pos.len() - 1] {
        let q = pos[i];
        let d = ok(
            &h,
            "anim.skeleton.deform.get",
            json!({"skeletonId": sk, "points": [{"x": f64::from(q[0]) / 100.0, "y": f64::from(q[1]) / 100.0}]}),
        );
        for (b, bone) in bones.iter().enumerate() {
            let want = d["points"][0]["weights"]
                .as_array()
                .unwrap()
                .iter()
                .find(|w| w["boneId"] == bone["id"])
                .map_or(0.0, |w| w["w"].as_f64().unwrap());
            let got = f64::from(p.weights[i * 2 + b]);
            assert!((got - want).abs() < 1e-6, "vertex {i} bone {b}: {got} against {want}");
        }
    }
    // A pose change: the same stamp, the same payload.
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    assert_eq!(current_stamp(&h, &sq), stamp);
    assert_eq!(h.canvas_skin("cameraView", &sq, &stamp, 0).unwrap(), bytes);
    // A zone change: a new stamp; the old one is stale.
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": bone, "type": "elliptical", "lengthRadius": 3, "widthRadius": 3}),
    );
    let e = h.canvas_skin("cameraView", &sq, &stamp, 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    // An element that is not drawn deformed has no skin payload.
    let bob = get(&h, BOB)["id"].as_str().unwrap().to_owned();
    let e = h.canvas_skin("cameraView", &bob, &stamp, 0).unwrap_err();
    assert_eq!(e.code, "ref.notFound", "{e:?}");
}

/// One answer with the render (design note 12 §6): a hit test finds the skin where it is drawn deformed. The bone
/// stretched 2 → 4 draws the square from x = −1 to 3 fields; at x = 2.5 fields (outside its rest place) the square is hit,
/// at x = 3.5 nothing is. Image space is the camera's output pixels (1920 × 1080: 160 pixels a field, the origin at
/// (960, 540)).
#[test]
fn a_hit_test_finds_the_skin_where_it_is_drawn_deformed() {
    let (h, sq, _, bone, _) = skinned_square();
    let hit = |x: f64, y: f64| -> Vec<String> {
        ok(&h, "inspect.hitTest", json!({ "space": "image", "point": { "x": x, "y": y }, "frame": 1 }))["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["elementId"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    assert!(!hit(960.0 + 2.5 * 160.0, 540.0).contains(&sq), "at rest nothing at x = 2.5");
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    assert!(hit(960.0 + 2.5 * 160.0, 540.0).contains(&sq), "stretched: the square at x = 2.5");
    assert!(hit(960.0 + 0.5 * 160.0, 540.0 - 0.5 * 160.0).contains(&sq), "and inside it");
    assert!(!hit(960.0 + 3.5 * 160.0, 540.0).contains(&sq), "nothing past its deformed edge");
}
