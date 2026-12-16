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

/// The square of [`skinned_square`] filled with the fixture's swatch named `name`: (handle, square, skeleton, bone).
fn swatch_square(name: &str) -> (ExecutorHandle, String, String, String) {
    let h = fixture();
    clear(&h);
    let doc = h.snapshot().unwrap().unwrap();
    let colour = doc
        .palettes()
        .flat_map(|p| p.swatches().iter())
        .find(|s| s.name() == name)
        .unwrap()
        .colour_id()
        .as_str()
        .to_owned();
    let sq = square(&h, "Square", 100.0, &colour);
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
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
    (h, sq, sk, bone)
}

/// [`swatch_square`] with its bone stretched 2 → 4: the undeformed render (deformation off) and the deformed one.
fn stretched_with_swatch(name: &str) -> (Img, Img) {
    let (h, _, sk, bone) = swatch_square(name);
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
    let rest = frame1(&h);
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": true}));
    (rest, frame1(&h))
}

fn near_rgba(a: [u8; 4], b: [f64; 4], tol: f64, what: &str) {
    assert!(a.iter().zip(b).all(|(x, y)| (f64::from(*x) - y).abs() <= tol), "{what}: {a:?} against {b:?}");
}

/// 03 §7.5, the deformable flag off ("the fill keeps its undeformed mapping and the deformed shape moves over it"): the
/// fixture's Sky (a linear gradient, not deformable) on the stretched square shows, at every pixel the square covers in
/// both renders, the colour the undeformed render has there.
#[test]
fn a_gradient_whose_swatch_is_not_deformable_keeps_its_mapping() {
    let (rest, deformed) = stretched_with_swatch("Sky");
    for x in [205, 220, 240, 260, 275] {
        let r = rest.at(x, 135);
        near_rgba(deformed.at(x, 135), r.map(f64::from), 2.0, &format!("pixel {x}"));
    }
}

/// TTSK 1.1's rigid-fill bit (`docs/canvas-format.md` §18.2): the payload of a square filled with Sky (not deformable)
/// sets it on its gradient record; with Glow (deformable), it stays clear.
#[test]
fn the_payload_flags_a_gradient_record_whose_swatch_is_not_deformable() {
    for (name, want) in [("Sky", 1u16), ("Glow", 0)] {
        let (h, sq, ..) = swatch_square(name);
        let st = current_stamp(&h, &sq);
        let p = tt_render::skin::decode_skin(&h.canvas_skin("cameraView", &sq, &st, 0).unwrap()).unwrap();
        let gradients: Vec<u16> = p
            .records
            .iter()
            .zip(&p.record_flags)
            .filter(|(r, _)| matches!(r, tt_render::canvas::Record::Gradient { .. }))
            // Bits 1 to 15: the object's tag (M7 C7.1b, `docs/canvas-format.md` §4.6).
            .map(|(_, f)| *f & 1)
            .collect();
        assert!(!gradients.is_empty() && gradients.iter().all(|f| *f == want), "{name}: {gradients:?}");
    }
}

/// 03 §7.5, the deformable flag on ("the fill warps with the deformed geometry"): the fixture's Glow (a radial gradient,
/// deformable) on the square stretched 2 → 4 (x′ = −1 + 2 (x + 1)) shows at deformed pixel k the colour the undeformed
/// render has at the rest place: output x = 40 px a field from 240, so rest pixel position (k + 0.5 + 200) / 2, between
/// two pixel centres (linear interpolation).
#[test]
fn a_gradient_whose_swatch_is_deformable_warps_with_the_skin() {
    let (rest, deformed) = stretched_with_swatch("Glow");
    for k in [210u32, 240, 270, 300, 330] {
        let x = (f64::from(k) + 0.5 + 200.0) / 2.0 - 0.5;
        let (m, t) = (x.floor() as u32, x - x.floor());
        let (a, b) = (rest.at(m, 135), rest.at(m + 1, 135));
        let want = [0, 1, 2, 3].map(|i| f64::from(a[i]) * (1.0 - t) + f64::from(b[i]) * t);
        near_rgba(deformed.at(k, 135), want, 4.0, &format!("deformed pixel {k} (rest {x:.2})"));
    }
    // Not the rigid mapping: the deformed square's right half shows the rest centre's colour, not the edge's.
    assert_ne!(deformed.at(280, 135), rest.at(275, 135), "warped, not kept");
}

/// The rest-space records are kept across a rest or zone change (design note 12 §5: only the weights are computed
/// again): an engine that asked for the payload before a zone and a rest change answers, after them, the records and
/// weights of an engine that asked only after them.
#[test]
fn kept_records_serve_a_rest_and_zone_change_with_new_weights() {
    let payload = |h: &ExecutorHandle, sq: &str| {
        tt_render::skin::decode_skin(&{
            let st = current_stamp(h, sq);
            h.canvas_skin("cameraView", sq, &st, 0).unwrap()
        })
        .unwrap()
    };
    let change = |h: &ExecutorHandle, bone: &str| {
        let zone = json!({"boneId": bone, "type": "elliptical", "lengthRadius": 1.5, "widthRadius": 0.6});
        ok(h, "anim.bone.influence.set", zone);
        ok(h, "anim.bone.rest.set", json!({"boneId": bone, "rotation": 30}));
    };
    let (warm, sq, _, bone, _) = skinned_square();
    let before = payload(&warm, &sq);
    change(&warm, &bone);
    let after = payload(&warm, &sq);
    let (fresh, fsq, _, fbone, _) = skinned_square();
    change(&fresh, &fbone);
    let want = payload(&fresh, &fsq);
    assert_eq!(after.records, before.records, "the same rest-space records");
    assert_ne!(after.weights, before.weights, "new weights");
    assert_eq!((after.records, after.weights), (want.records, want.weights), "as a fresh engine answers");
}

/// Saves `doc` (with the fixture's one media blob) to `name` in a new temporary folder and opens it in a new engine.
fn open_saved(doc: &tt_model::document::Document, name: &str) -> ExecutorHandle {
    use tt_persist::container::{BlobData, Blobs};
    let mut blobs = Blobs::default();
    blobs.insert(
        "media/as_01K742SG0G5HPQ0RBF5X4DSR0W.wav".into(),
        BlobData::Bytes(std::sync::Arc::new(vec![0; 352_844])),
    );
    let dir = c13_support::tmp();
    let preserved = tt_persist::load::Preserved::default();
    let input = tt_persist::save::SaveInput {
        doc,
        preserved: &preserved,
        blobs: &blobs,
        session: None,
        saved_at: "2026-10-01T09:00:00Z".into(),
    };
    let path = dir.join(name);
    tt_persist::save::save_package(&path, &input, None).unwrap();
    let h = c13_support::spawn(&dir.join("user"));
    c13_support::job_ok(&h, "project.open", json!({ "path": path.to_string_lossy() }));
    h
}

/// The skin's key covers the colours (design note 12 §3; a render's paints and a payload's gradient stops are resolved
/// colours). No M6 command changes a palette (`colour.swatch.set` and `colour.palette.create` are M7 C7.1), so the
/// skinned project is saved twice, the second time with the square's swatch given another colour and a new revision
/// (as `colour.swatch.set` gives it): the two openings differ only there, and their skin stamps differ; a third opening
/// of the first copy gives the first stamp again.
#[test]
fn a_colour_change_gives_the_skin_a_new_stamp() {
    let (h, sq, ..) = skinned_square();
    let doc = h.snapshot().unwrap().unwrap();
    let (colour, _) = solids(&h, 1)[0].clone();
    let other = solids(&h, 2)[1].0.clone();
    let pal = doc.palettes().find(|p| p.swatches().iter().any(|s| s.colour_id().as_str() == colour)).unwrap();
    let json = serde_json::to_value(pal).unwrap();
    let swatches = json["swatches"].as_array().unwrap();
    let i = swatches.iter().position(|s| s["colourId"] == colour.as_str()).unwrap();
    let j = swatches.iter().position(|s| s["colourId"] == other.as_str()).unwrap();
    let style = swatches[i]["values"].as_object().unwrap().keys().next().unwrap().clone();
    let new = swatches[j]["values"][&style]["rgba"].clone();
    assert_ne!(new, swatches[i]["values"][&style]["rgba"], "another colour");
    let ops = vec![
        replace(&format!("/swatches/{i}/values/{style}/rgba"), new),
        replace(&format!("/swatches/{i}/rev"), json!(doc.document_rev())),
    ];
    assert_ne!(swatches[i]["rev"], json!(doc.document_rev()), "a new revision of the swatch");
    let (recoloured, _) = doc.with_patched_entries(&[(EntryKey::Palette(pal.id().clone()), ops)]).unwrap();
    let stamp = |h: &ExecutorHandle| current_stamp(h, &sq);
    let first = stamp(&open_saved(&doc, "Skin.animpkg"));
    assert_ne!(stamp(&open_saved(&recoloured, "Recoloured.animpkg")), first, "a colour change changes the stamp");
    assert_eq!(stamp(&open_saved(&doc, "Skin.animpkg")), first, "the same content gives the same stamp");
}

/// The skin caches after a reopen at the same revision (as C61A-R1S-04 for the views): a project closed without saving
/// and opened again reaches the same revision with other content (a stroke added elsewhere). The kept geometry of a
/// deformed render and the finished payload of a skin job (a line skin of about 2,800 vertices and 30 bones, past a
/// frame's work) answer the new content, as a fresh engine does.
#[test]
fn the_skin_caches_answer_the_new_content_after_a_reopen_at_the_same_revision() {
    let path = std::env::temp_dir().join(format!("tt-c63-reopen-{}.animpkg", std::process::id()));
    let p = path.to_string_lossy().into_owned();
    let warm = fixture();
    clear(&warm);
    let el = ok(&warm, "element.create", json!({"type": "drawing", "name": "Line", "sceneId": INTRO}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let points: Vec<serde_json::Value> = (0..90)
        .map(|i| {
            let t = f64::from(i) / 89.0;
            json!({"x": -300.0 + 600.0 * t, "y": 80.0 * (t * 23.0).sin()})
        })
        .collect();
    ok(
        &warm,
        "draw.stroke.add",
        json!({"elementId": el, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 8}),
    );
    let sk = ok(&warm, "anim.skeleton.create", json!({"name": "Body", "skinIds": [el]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut first_bone = String::new();
    for i in 0..30 {
        let x = -3.0 + 0.2 * f64::from(i);
        let b = ok(
            &warm,
            "anim.bone.create",
            json!({"skeletonId": sk, "root": {"x": x, "y": 0}, "tip": {"x": x + 0.18, "y": 0}}),
        );
        if i == 0 {
            first_bone = b["boneId"].as_str().unwrap().to_owned();
        }
    }
    ok(&warm, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": first_bone, "rotation": 20}]}));
    let saved = ok(&warm, "project.saveAs", json!({"path": p, "onExists": "overwrite"}));
    if let Some(job) = saved.get("jobId") {
        ok(&warm, "job.wait", json!({"jobId": job, "timeoutMs": 60_000}));
    }
    let reopen = |h: &ExecutorHandle| {
        ok(h, "project.close", json!({"onUnsaved": "discard"}));
        let opened = ok(h, "project.open", json!({"path": p, "onUnsaved": "fail"}));
        if let Some(job) = opened.get("jobId") {
            ok(h, "job.wait", json!({"jobId": job, "timeoutMs": 60_000}));
        }
    };
    let edit = |h: &ExecutorHandle, y: f64| {
        let line = json!([{"x": -200.0, "y": y}, {"x": 200.0, "y": y}]);
        ok(
            h,
            "draw.stroke.add",
            json!({"elementId": el, "frame": 1, "kind": "pencil", "points": line, "thickness": 8}),
        );
    };
    let payload = |h: &ExecutorHandle| -> (String, Vec<u8>) {
        let st = current_stamp(h, &el);
        let bytes = match h.canvas_skin("cameraView", &el, &st, 0) {
            Ok(b) => b,
            Err(e) => {
                assert_eq!(e.code, "canvas.pending", "a job: {e:?}");
                let job = e.details["jobId"].as_str().unwrap().to_owned();
                h.jobs().wait(&job, std::time::Duration::from_secs(120)).unwrap();
                h.canvas_skin("cameraView", &el, &st, 0).unwrap()
            }
        };
        (st, bytes)
    };
    let look = |h: &ExecutorHandle| (frame1(h).rgba, payload(h));
    // The warm engine draws with the stroke at y = 150, is closed without saving, reopened, and given it at y = -150.
    reopen(&warm);
    edit(&warm, 150.0);
    let first = look(&warm);
    reopen(&warm);
    edit(&warm, -150.0);
    let second = look(&warm);
    assert_eq!(first.1.0, second.1.0, "the same stamp (the same revision) after the reopen");
    // A fresh engine (empty caches) opened on the saved project, given the stroke at y = -150.
    let fresh = fixture();
    reopen(&fresh);
    edit(&fresh, -150.0);
    let want = look(&fresh);
    assert!(first.0 != want.0 && first.1.1 != want.1.1, "the two openings' contents differ");
    assert!(second.0 == want.0, "the warm engine's deformed render is the fresh engine's");
    assert!(second.1.1 == want.1.1, "the warm engine's skin payload is the fresh engine's");
    ok(&warm, "project.close", json!({"onUnsaved": "discard"}));
    ok(&fresh, "project.close", json!({"onUnsaved": "discard"}));
    let _ = std::fs::remove_file(&path);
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
    let dense = p.weights.dense(2);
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
            let got = f64::from(dense[i * 2 + b]);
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

/// Scene form 1.9 (`docs/canvas-format.md` §19.1; design note 13 §1.1): the Camera view's answer names a skin entry's
/// payload key and state, the same stamp `canvas_skin` answers by; a ready entry keeps its `matrix` (the undeformed
/// placement, drawn if its payload cannot be loaded: F-127 item 6) and its skeleton is listed with its plane and one D_i
/// per bone (05 §13.3 step 1, the bone stretched 2 → 4: D's linear part
/// diag(2, 1)); with deformation off the entry is an ordinary one again.
#[test]
fn the_scene_answer_names_a_skin_entry_and_its_skeleton() {
    let (h, sq, sk, bone, _) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    ok(&h, "app.context.set", json!({"frame": 1}));
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    assert_eq!(scene["sceneForm"], "1.11", "1.9 since C6.3, 1.11 since M7 C7.2b (the members of 1.9 are kept)");
    let entry = scene["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == sq).unwrap().clone();
    assert_eq!(entry["skin"]["skeletonId"], sk, "{entry}");
    assert_eq!(entry["skin"]["state"], "ready", "{entry}");
    assert_eq!(entry["skin"]["stamp"], current_stamp(&h, &sq), "the stamp canvas_skin answers by");
    assert!(entry["matrix"].is_array(), "a ready skin entry keeps its matrix: {entry}");
    let k = scene["skeletons"].as_array().unwrap().iter().find(|k| k["id"] == sk).unwrap().clone();
    assert_eq!(k["d"].as_array().unwrap().len(), 1, "one bone");
    let d: Vec<f64> = k["d"][0].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!((d[0] - 2.0).abs() < 1e-9 && d[1].abs() < 1e-9 && d[2].abs() < 1e-9 && (d[3] - 1.0).abs() < 1e-9, "{d:?}");
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let entry = scene["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == sq).unwrap().clone();
    assert!(entry.get("skin").is_none() && entry["matrix"].is_array(), "{entry}");
    assert!(scene.get("skeletons").is_none());
}
