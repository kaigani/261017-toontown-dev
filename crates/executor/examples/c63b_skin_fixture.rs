//! M6 C6.3b (ruling F-92 item 3; design note 13 §8): writes the project the three-way raster row opens
//! (`scripts/c63b-skin-raster.py`). The window has no command that makes bitmap content yet (import is later), so the
//! bitmap skin comes from a project file: the sample document with its image element ("Background") replaced by a
//! solid test image of 64 × 128 pixels, 2 fields wide and 4 high, centred on the origin. The script makes the vector
//! skin itself, over MCP.
//!
//! Usage: `cargo run -p tt-executor --example c63b_skin_fixture -- <out.animpkg>`
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    missing_docs,
    reason = "fixture tool"
)]

use serde_json::{Value, json};
use std::sync::Arc;
use tt_model::change::PatchOp;
use tt_model::document::EntryKey;
use tt_persist::container::{BlobData, Blobs};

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

fn main() {
    let out = std::env::args().nth(1).expect("usage: c63b_skin_fixture <out.animpkg>");
    let doc = tt_model::fixture::sample_document(1).unwrap();
    let bg = doc.elements().find(|e| e.name() == "Background").unwrap();
    let drawing = bg.exposure().as_ref().unwrap()[0].0.clone().unwrap();
    let node = doc.drawing(&drawing).unwrap().nodes()[0].id().as_str().to_owned();
    // A solid opaque colour: the view draws a bitmap quad in its mean colour until pixels are transported (SI-137),
    // so the row compares coverage, and a solid image's mean is its colour.
    let (w, h) = (64u32, 128u32);
    let px: Vec<u8> = (0..w * h).flat_map(|_| [40u8, 90, 200, 255]).collect();
    let png = tt_render::encode_png(&px, w, h).unwrap();
    let entry = format!("banks/{}/{}/{node}.png", doc.bank_of(&drawing).unwrap().as_str(), drawing.as_str());
    let sha = {
        use sha2::Digest;
        sha2::Sha256::digest(&png).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    // 400 drawing units high (4 fields of 100), the top-left at (-100, 200): 2 fields wide, centred on the origin.
    let s = 400.0 / f64::from(h);
    let ops = vec![
        replace("/nodes/0/width", json!(w)),
        replace("/nodes/0/height", json!(h)),
        replace("/nodes/0/transform", json!([s, 0, 0, -s, -100.0, 200.0])),
        replace(
            "/nodes/0/image",
            json!({ "entry": entry, "mediaType": "image/png", "size": png.len(), "sha256": sha }),
        ),
    ];
    // The sample palette has no translucent solid: its first swatch ("Skin") becomes one in every style, so the
    // translucent case has a colour (alpha 128).
    let main = doc.palettes().find(|p| p.name() == "Main").unwrap();
    let skin_ops: Vec<PatchOp> = main
        .styles()
        .iter()
        .map(|st| replace(&format!("/swatches/0/values/{}/rgba", st.id().as_str()), json!("#2050A080")))
        .collect();
    let main_id = main.id().clone();
    let (doc, _) = doc
        .with_patched_entries(&[(EntryKey::Drawing(drawing.clone()), ops), (EntryKey::Palette(main_id), skin_ops)])
        .unwrap();
    let mut blobs = Blobs::default();
    blobs.insert(entry, BlobData::Bytes(Arc::new(png)));
    // The sample's sound asset (its content is not read here).
    blobs.insert("media/as_01K742SG0G5HPQ0RBF5X4DSR0W.wav".into(), BlobData::Bytes(Arc::new(vec![0; 352_844])));
    let preserved = tt_persist::load::Preserved::default();
    let input = tt_persist::save::SaveInput {
        doc: &doc,
        preserved: &preserved,
        blobs: &blobs,
        session: None,
        saved_at: "2026-12-13T00:00:00Z".into(),
    };
    tt_persist::save::save_package(std::path::Path::new(&out), &input, None).unwrap();
    // An opaque and a translucent solid colour of the scene's palette styles (the window has no palette read yet):
    // the script paints the vector skins with them.
    let scene = doc.scenes().find(|s| s.name() == "Intro").unwrap();
    let mut solids: Vec<(String, [u8; 4])> = Vec::new();
    for pal in doc.palettes() {
        let Some(style) = scene.palette_styles().get(pal.id()) else { continue };
        for sw in pal.swatches() {
            if let Some(tt_model::entities::palette::SwatchValue::Solid(s)) = sw.values().get(style) {
                solids.push((sw.colour_id().as_str().to_owned(), s.rgba.channels()));
            }
        }
    }
    let opaque = solids.iter().find(|(_, c)| c[3] == 255 && c[..3].iter().any(|v| *v < 128)).cloned();
    let translucent = solids.iter().find(|(_, c)| c[3] > 40 && c[3] < 220).cloned();
    println!(
        "{}",
        json!({ "path": out, "imageElement": bg.id().as_str(), "node": node, "opaque": opaque, "translucent": translucent })
    );
}
