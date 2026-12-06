//! M6 C6.3 (builder), TTSK 1.1 (`docs/canvas-format.md` §18; design note M6-design-skinning §2): the skin payload's
//! golden corpus (a vector skin, with a rigid gradient fill's record flag (§18.2, 03 §7.5), and a bitmap skin, each
//! round-tripping byte for byte), the header fields carried through, and the validation matrix (S1-S10).
//!
//! The corpus lives in `desktop/src/canvas/testdata/skin/` for the window's decoder too. `TT_UPDATE_CANVAS_CORPUS=1`
//! rewrites it; otherwise every file is compared byte for byte.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "tests")]

use std::path::PathBuf;

use serde_json::{Value, json};
use tt_render::canvas::{Record, Slot, SlotKind, VERTEX_STROKE, Vertex};
use tt_render::skin::{SkinPayload, decode_skin, encode_skin, positions};

fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata/skin")
}

fn corpus(name: &str, bytes: &[u8]) {
    let path = testdata().join(name);
    if std::env::var_os("TT_UPDATE_CANVAS_CORPUS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    } else {
        let committed =
            std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e} (TT_UPDATE_CANVAS_CORPUS=1 writes it)"));
        assert!(committed == bytes, "{name}: the encoded bytes differ from the committed corpus file");
    }
}

fn corpus_json(name: &str, v: &Value) {
    let mut text = serde_json::to_string_pretty(v).unwrap();
    text.push('\n');
    corpus(name, text.as_bytes());
}

/// The JSON form the window's decoder compares with.
fn to_json(p: &SkinPayload) -> Value {
    let verts = |v: &[Vertex]| v.iter().map(|v| json!([v.x, v.y, v.slot, v.flags])).collect::<Vec<_>>();
    json!({
        "generation": p.generation.to_string(),
        "rev": p.rev.to_string(),
        "drawingId": p.drawing_id,
        "elementId": p.element_id,
        "skeletonId": p.skeleton_id,
        "quality": p.quality,
        "stamp": p.stamp.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        "boneCount": p.bone_count,
        "bounds": p.bounds,
        "slots": p.slots.iter().map(|s| json!({
            "id": s.id,
            "kind": match s.kind { SlotKind::Solid => "solid", SlotKind::Gradient => "gradient", SlotKind::Texture => "texture" },
            "rgba": s.rgba,
        })).collect::<Vec<_>>(),
        "records": p.records.iter().map(|r| match r {
            Record::Solid { vertices, indices } => json!({ "kind": "solid", "vertices": verts(vertices), "indices": indices }),
            Record::Gradient { radial, drawing_to_unit, stops, vertices, indices } => json!({
                "kind": "gradient", "radial": radial, "drawingToUnit": drawing_to_unit,
                "stops": stops.iter().map(|(p, c)| json!([p, c])).collect::<Vec<_>>(),
                "vertices": verts(vertices), "indices": indices,
            }),
            Record::Bitmap { width, height, quad, image_id, slot } => json!({
                "kind": "bitmap", "width": width, "height": height, "quad": quad, "imageId": image_id, "slot": slot,
            }),
        }).collect::<Vec<_>>(),
        "recordFlags": p.record_flags,
        "weights": p.weights,
    })
}

const DRAWING: &str = "01K7SK1NDRAW1NG00000000000";
const ELEMENT: &str = "01K7SK1NE1EMENT00000000000";
const SKELETON: &str = "01K7SKE1ET0N00000000000000";

/// Normalised weights of two bones for `n` vertices: the first vertex all on bone 0, the last all zero (no bone reaches
/// it), the others shared.
fn weights(n: usize) -> Vec<f32> {
    (0..n)
        .flat_map(|i| match i {
            0 => [1.0, 0.0],
            _ if i == n - 1 => [0.0, 0.0],
            _ => [0.25, 0.75],
        })
        .collect()
}

/// A vector skin: a fill (two triangles), a stroke's outline (one triangle, the stroke flag) and a gradient fill whose
/// swatch is not deformable (one triangle, its record's rigid-fill flag, TTSK 1.1), two bones.
fn vector() -> SkinPayload {
    let v = |x: f32, y: f32, slot: u16, flags: u16| Vertex { x, y, slot, flags };
    let records = vec![
        Record::Solid {
            vertices: vec![v(-100.0, -50.0, 0, 0), v(100.0, -50.0, 0, 0), v(100.0, 50.0, 0, 0), v(-100.0, 50.0, 0, 0)],
            indices: vec![0, 1, 2, 0, 2, 3],
        },
        Record::Solid {
            vertices: vec![
                v(-100.0, 60.0, 1, VERTEX_STROKE),
                v(100.0, 60.0, 1, VERTEX_STROKE),
                v(0.0, 70.0, 1, VERTEX_STROKE),
            ],
            indices: vec![0, 1, 2],
        },
        Record::Gradient {
            radial: false,
            drawing_to_unit: [0.005, 0.0, 0.0, 0.005, 0.5, 0.5],
            stops: vec![(0.0, [255, 255, 255, 255]), (1.0, [0, 0, 255, 255])],
            vertices: vec![v(-100.0, -60.0, 2, 0), v(100.0, -60.0, 2, 0), v(0.0, -90.0, 2, 0)],
            indices: vec![0, 1, 2],
        },
    ];
    let n = positions(&records).len();
    SkinPayload {
        generation: 3,
        rev: 41,
        drawing_id: DRAWING.into(),
        element_id: ELEMENT.into(),
        skeleton_id: SKELETON.into(),
        quality: 1,
        stamp: [0x0f, 0x1e, 0x2d, 0x3c, 0x4b, 0x5a, 0x69, 0x78],
        bone_count: 2,
        slots: vec![
            Slot { id: "co_fill".into(), kind: SlotKind::Solid, rgba: [200, 40, 40, 255] },
            Slot { id: "co_line".into(), kind: SlotKind::Solid, rgba: [0, 0, 0, 255] },
            Slot { id: "co_sky".into(), kind: SlotKind::Gradient, rgba: [128, 128, 255, 255] },
        ],
        records,
        record_flags: vec![0, 0, 1],
        bounds: [-100.0, -90.0, 100.0, 70.0],
        weights: weights(n),
    }
}

/// A bitmap skin (§18.2): an 8 × 4 image on a grid of two cells, one solid mesh of the grid's vertices row by row from
/// the top-left, every vertex in the image's texture slot, two bones.
fn bitmap() -> SkinPayload {
    let v = |x: f32, y: f32| Vertex { x, y, slot: 0, flags: 0 };
    let records = vec![Record::Solid {
        vertices: vec![v(-40.0, 20.0), v(0.0, 20.0), v(40.0, 20.0), v(-40.0, -20.0), v(0.0, -20.0), v(40.0, -20.0)],
        indices: vec![0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4],
    }];
    let n = positions(&records).len();
    SkinPayload {
        generation: 3,
        rev: 7,
        drawing_id: DRAWING.into(),
        element_id: ELEMENT.into(),
        skeleton_id: SKELETON.into(),
        quality: 0,
        stamp: [1, 2, 3, 4, 5, 6, 7, 8],
        bone_count: 2,
        slots: vec![Slot { id: "banks/bk_1/dr_1/node.png".into(), kind: SlotKind::Texture, rgba: [90, 120, 200, 255] }],
        records,
        record_flags: vec![0],
        bounds: [-40.0, -20.0, 40.0, 20.0],
        weights: weights(n),
    }
}

#[test]
fn the_vector_and_bitmap_skins_round_trip_byte_for_byte() {
    for (name, p) in [("vector", vector()), ("bitmap", bitmap())] {
        let b = encode_skin(&p).unwrap();
        assert_eq!(decode_skin(&b).unwrap(), p, "{name} round-trips");
        corpus(&format!("{name}.ttsk"), &b);
        corpus_json(&format!("{name}.json"), &to_json(&p));
    }
}

/// §18.3: the vertices in weight order, record by record; a bitmap reference (which TTSK 1.0 does not hold) adds none.
#[test]
fn weights_follow_the_records_vertices() {
    let p = positions(&vector().records);
    assert_eq!(p.len(), 4 + 3 + 3);
    assert_eq!(p[0], [-100.0, -50.0]);
    assert_eq!(p[4], [-100.0, 60.0], "the stroke's mesh after the fill's");
    assert_eq!(p[7], [-100.0, -60.0], "the gradient's mesh after the stroke's");
}

#[test]
fn the_encoder_refuses_what_the_format_cannot_hold() {
    let mut p = vector();
    p.weights.pop();
    assert!(encode_skin(&p).is_err(), "too few weights");
    let mut p = vector();
    p.bone_count = 0;
    p.weights.clear();
    assert!(encode_skin(&p).is_err(), "no bone");
    let mut p = vector();
    p.element_id = "short".into();
    assert!(encode_skin(&p).is_err(), "an element id of the wrong length");
    let mut p = vector();
    p.records.push(Record::Bitmap { width: 8, height: 4, quad: [0.0; 8], image_id: "img".into(), slot: 0 });
    p.record_flags.push(0);
    assert!(encode_skin(&p).is_err(), "a bitmap reference (§18.2)");
    let mut p = vector();
    p.record_flags.pop();
    assert!(encode_skin(&p).is_err(), "a record without its flags");
}

/// TTSK 1.1 (§18.2): the payload says minor 1, and a gradient record's rigid-fill bit reads back as written (the
/// vector corpus's third record).
#[test]
fn the_rigid_fill_flag_is_carried_in_the_record_header() {
    let b = encode_skin(&vector()).unwrap();
    assert_eq!(u16::from_le_bytes([b[6], b[7]]), 1, "minor 1");
    assert_eq!(decode_skin(&b).unwrap().record_flags, vec![0, 0, 1]);
}

/// A valid empty payload with one bitmap reference appended (and the record count set to 1): only S7 refuses it.
fn with_bitmap_reference() -> Vec<u8> {
    let mut p = vector();
    p.records.clear();
    p.record_flags.clear();
    p.weights.clear();
    p.bounds = [0.0; 4];
    let mut b = encode_skin(&p).unwrap();
    let id = b"img0";
    let mut rec = Vec::new();
    rec.extend_from_slice(&3u16.to_le_bytes());
    rec.extend_from_slice(&0u16.to_le_bytes());
    rec.extend_from_slice(&(52u32 + 4).to_le_bytes());
    rec.extend_from_slice(&8u16.to_le_bytes());
    rec.extend_from_slice(&4u16.to_le_bytes());
    for v in [0f32, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        rec.extend_from_slice(&v.to_le_bytes());
    }
    rec.extend_from_slice(&4u16.to_le_bytes());
    rec.extend_from_slice(&0u16.to_le_bytes());
    rec.extend_from_slice(id);
    rec.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&rec);
    b[60..64].copy_from_slice(&1u32.to_le_bytes());
    b
}

#[test]
fn every_validation_rule_refuses_its_corrupt_file() {
    let p = vector();
    let good = encode_skin(&p).unwrap();
    let weights_at = good.len() - p.weights.len() * 4;
    let set = |b: &mut Vec<u8>, at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
    type Corrupt = Box<dyn Fn(&mut Vec<u8>)>;
    let cells: Vec<(&str, &str, Corrupt)> = vec![
        ("S1", "magic", Box::new(|b| b[3] = b'D')),
        ("S2", "major", Box::new(move |b| set(b, 4, &2u16.to_le_bytes()))),
        ("S3", "header-length", Box::new(move |b| set(b, 8, &80u16.to_le_bytes()))),
        ("S3", "short-header", Box::new(|b| b.truncate(100))),
        ("S4", "no-bones", Box::new(move |b| set(b, 64, &0u32.to_le_bytes()))),
        ("S4", "vertex-count", Box::new(move |b| set(b, 68, &6u32.to_le_bytes()))),
        (
            "S5",
            "truncated-weights",
            Box::new(|b| {
                let n = b.len() - 4;
                b.truncate(n);
            }),
        ),
        ("S5", "trailing-bytes", Box::new(|b| b.extend_from_slice(&[0, 0, 0, 0]))),
        // The second vertex's weights 0.25 / 0.75 become 0.25 / 0.5: they no longer sum to 1.
        ("S6", "not-normalised", Box::new(move |b| set(b, weights_at + 12, &0.5f32.to_le_bytes()))),
        ("S7", "bitmap-reference", Box::new(|b| *b = with_bitmap_reference())),
        ("S8", "quality", Box::new(|b| b[10] = 4)),
        ("S9", "weight-above-one", Box::new(move |b| set(b, weights_at, &1.5f32.to_le_bytes()))),
        ("S9", "non-finite-weight", Box::new(move |b| set(b, weights_at + 4, &f32::NAN.to_le_bytes()))),
        ("S10", "element-id", Box::new(|b| b[88] = b'U')),
        ("S10", "skeleton-id", Box::new(|b| b[116] = b'I')),
    ];
    assert_eq!(decode_skin(&good).unwrap(), p, "the unmodified file decodes");
    let mut index =
        vec![json!({ "file": "vector.ttsk", "rule": null }), json!({ "file": "bitmap.ttsk", "rule": null })];
    for (rule, name, corrupt) in &cells {
        let mut b = good.clone();
        corrupt(&mut b);
        let e = decode_skin(&b).expect_err(name);
        assert_eq!(e.rule, *rule, "{name}: {e}");
        let file = format!("corrupt/{rule}-{name}.ttsk");
        corpus(&file, &b);
        index.push(json!({ "file": file, "rule": rule }));
    }
    for rule in ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9", "S10"] {
        assert!(cells.iter().any(|c| c.0 == rule), "{rule} has a cell");
    }
    corpus_json("corrupt.json", &Value::Array(index));
}
