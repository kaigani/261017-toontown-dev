//! Shared helpers of the C7.3b kernel tests: particle effects, their draws in the Camera view's answer, and the payload
//! of their places read as the window reads it.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, PlacesRequest};
use tt_registry::CommandError;

use crate::c33_support::clear;
use crate::common::*;
use crate::support::*;

/// The fixture's Intro scene with nothing in it, at frame 1.
pub fn empty() -> ExecutorHandle {
    let h = fixture();
    clear(&h);
    ok(&h, "app.context.set", json!({ "frame": 1 }));
    h
}

/// A particle effect over frames 1 to 48, one block of a type with a fixed seed; `fixed` are settings of it. Answers the
/// effect and the block.
pub fn block(h: &ExecutorHandle, name: &str, ty: &str, fixed: Value) -> (String, String) {
    const NATURE: [&str; 6] = ["rain", "snow", "hail", "fog", "cloud", "eruption"];
    let effect = if NATURE.contains(&ty) { "natureParticles" } else { "actionParticles" };
    let of = json!({ "type": ty, "seed": 1234, "static": { "duration": 48 } });
    let made = json!({ "type": effect, "sceneId": INTRO, "name": name, "startFrame": 1, "blocks": [of] });
    let id = ok(h, "fx.create", made)["effectIds"][0].as_str().unwrap().to_owned();
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    if fixed.as_object().is_some_and(|f| !f.is_empty()) {
        ok(h, "fx.block.set", json!({ "blockId": b, "values": fixed }));
    }
    (id, b)
}

pub fn frame(h: &ExecutorHandle, frame: i64) {
    ok(h, "app.context.set", json!({ "frame": frame }));
}

/// The particle draws of an answer, scopes walked, back to front.
pub fn swarms(scene: &Value) -> Vec<Value> {
    fn walk(draws: &Value, out: &mut Vec<Value>) {
        for d in draws.as_array().into_iter().flatten() {
            if d.get("particles").is_some() {
                out.push(d.clone());
            }
            walk(&d["mask"], out);
            walk(&d["draws"], out);
        }
    }
    let mut out = Vec::new();
    walk(&scene["draws"], &mut out);
    out
}

/// The one particle draw of the Camera view now.
pub fn only(h: &ExecutorHandle) -> Value {
    let found = swarms(&scene(h));
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

pub fn stamp(draw: &Value) -> String {
    draw["particles"]["stamp"].as_str().unwrap().to_owned()
}

pub fn artwork(draw: &Value) -> String {
    draw["particles"]["sprites"].as_str().unwrap().to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub transform: [f32; 6],
    pub nearer: f32,
    pub variant: u16,
    pub alpha: u16,
}

/// A block of the payload: its places, or why it is refused.
pub type Block = Result<Vec<Place>, String>;

/// Reads a payload by its description alone (`docs/canvas-format.md` §25.3).
pub fn read(bytes: &[u8]) -> (u64, u64, Vec<(String, Block)>) {
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let f32_at = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let u16_at = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
    assert_eq!((&bytes[..4], u32_at(4)), (&b"TTPP"[..], 1));
    assert_eq!(u64_at(32), bytes.len() as u64, "the length");
    let (count, places) = (u32_at(24) as usize, u32_at(28) as usize);
    let mut next = 40 + count * 24;
    let mut text = next + places * 32;
    let mut out = Vec::new();
    for i in 0..count {
        let at = 40 + i * 24;
        let (state, n, from) = (u32_at(at + 8), u32_at(at + 12) as usize, u64_at(at + 16) as usize);
        let of = match state {
            0 => {
                assert_eq!(from, next, "the places follow one another");
                next += n * 32;
                let place = |i: usize| {
                    let at = from + i * 32;
                    Place {
                        transform: std::array::from_fn(|k| f32_at(at + k * 4)),
                        nearer: f32_at(at + 24),
                        variant: u16_at(at + 28),
                        alpha: u16_at(at + 30),
                    }
                };
                Ok((0..n).map(place).collect())
            }
            1 => {
                assert_eq!(from, text, "the texts follow the places");
                text += n;
                Err(String::from_utf8(bytes[from..from + n].to_vec()).unwrap())
            }
            other => panic!("state {other}"),
        };
        out.push((format!("{:016x}", u64_at(at)), of));
    }
    assert_eq!((next, text), (40 + count * 24 + places * 32, bytes.len()), "nothing left over");
    (u64_at(8), u64_at(16), out)
}

pub fn request(h: &ExecutorHandle, stamps: &[String]) -> PlacesRequest {
    let opening = h.canvas_scene("drawingView").unwrap().opening;
    PlacesRequest { view_id: "cameraView".to_owned(), stamps: stamps.to_vec(), opening }
}

pub fn ask(h: &ExecutorHandle, stamps: &[String]) -> Result<Vec<(String, Block)>, CommandError> {
    let of = request(h, stamps);
    let opening = of.opening;
    let (generation, opened, blocks) = read(&h.canvas_particles(of)?.to_bytes(7));
    assert_eq!((generation, opened), (7, opening));
    assert!(blocks.iter().map(|(s, _)| s).eq(stamps), "in the order asked");
    Ok(blocks)
}

/// The places of one draw.
pub fn places(h: &ExecutorHandle, draw: &Value) -> Vec<Place> {
    ask(h, &[stamp(draw)]).unwrap().remove(0).1.unwrap()
}

/// The pictures of an artwork's sprites.
pub struct Sheet {
    pub opening: u64,
    pub stamp: String,
    pub step: i32,
    pub soft: bool,
    /// Of the scene's own drawings.
    pub own: bool,
    pub size: [u32; 2],
    /// Left, top, width, height; where the origin lies.
    pub cells: Vec<([u32; 4], [f64; 2])>,
    pub levels: Vec<Vec<u8>>,
}

/// Reads the pictures' payload by its description alone (`docs/canvas-format.md` §25.6).
pub fn read_sheet(bytes: &[u8]) -> Sheet {
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    assert_eq!((&bytes[..4], u32_at(4), u32_at(48)), (&b"TTSP"[..], 1, 4));
    assert_eq!(u64_at(56), bytes.len() as u64, "the length");
    let (size, count) = ([u32_at(40), u32_at(44)], u32_at(52) as usize);
    let cell = |i: usize| {
        let at = 64 + i * 16;
        let side = |k: usize| u32::from(u16::from_le_bytes(bytes[at + k * 2..at + k * 2 + 2].try_into().unwrap()));
        let of = |k: usize| f64::from(f32::from_le_bytes(bytes[at + 8 + k * 4..at + 12 + k * 4].try_into().unwrap()));
        ([side(0), side(1), side(2), side(3)], [of(0), of(1)])
    };
    let mut from = 64 + count * 16;
    let mut level = |k: u32| {
        let n = ((size[0] >> k) * (size[1] >> k) * 4) as usize;
        from += n;
        bytes[from - n..from].to_vec()
    };
    let levels: Vec<Vec<u8>> = (0..4).map(&mut level).collect();
    assert_eq!(from, bytes.len(), "nothing left over");
    Sheet {
        opening: u64_at(16),
        stamp: format!("{:016x}", u64_at(24)),
        step: u32_at(32).cast_signed(),
        soft: u32_at(36) & 1 == 1,
        own: u32_at(36) & 2 == 2,
        size,
        cells: (0..count).map(cell).collect(),
        levels,
    }
}

pub fn sprites_request(h: &ExecutorHandle, draw: &Value, step: i32, most_bytes: u64) -> tt_executor::SpritesRequest {
    let opening = h.canvas_scene("drawingView").unwrap().opening;
    let (view_id, sprites) = ("cameraView".to_owned(), artwork(draw));
    tt_executor::SpritesRequest { view_id, sprites, step, most_bytes, held: Vec::new(), opening }
}

/// The pictures of a draw's artwork.
pub fn sheet(h: &ExecutorHandle, draw: &Value, step: i32, most_bytes: u64) -> Result<Sheet, CommandError> {
    let of = sprites_request(h, draw, step, most_bytes);
    let opening = of.opening;
    let made = read_sheet(&h.canvas_sprites(of)?.to_bytes(7));
    assert_eq!((made.opening, &made.stamp), (opening, &artwork(draw)));
    Ok(made)
}
