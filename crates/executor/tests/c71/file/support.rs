//! Helpers of the palette file tests: folders, export and import, the refusal check (nothing imported), the files'
//! manifests, and an archive writer with no safety checks (the attacker's writer, for ruling G-9's cases).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tt_executor::{Envelope, ExecutorHandle};
use tt_registry::CommandError;

use crate::common::*;
use crate::support::*;

/// A new empty folder of this binary's own.
pub fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("tt-c71-file-{}", tt_persist::fsx::random_token(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A path as a parameter string.
pub fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Exports palettes to `path` (overwriting).
pub fn export(h: &ExecutorHandle, palettes: &[&str], path: &Path) -> Value {
    ok(h, "colour.palette.export", json!({ "paletteIds": palettes, "path": s(path), "overwrite": true }))
}

/// Imports `path` with extra parameters.
pub fn import(h: &ExecutorHandle, path: &Path, extra: Value) -> Envelope {
    let mut p = json!({ "path": s(path) });
    if let (Some(o), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    run(h, "colour.palette.import", p)
}

/// Everything an import can change: the colour state, every scene's style map, the revision, the history and the
/// project's binary entries (finding SB-10).
pub fn snapshot(h: &ExecutorHandle) -> Value {
    let scenes = ok(h, "doc.object.find", json!({ "type": "scene", "limit": 100 }))["items"].clone();
    let maps: Vec<Value> = scenes
        .as_array()
        .unwrap()
        .iter()
        .map(|sc| ok(h, "colour.sceneStyles.get", json!({ "sceneId": sc["id"] }))["styles"].clone())
        .collect();
    let all = ok(h, "colour.palette.list", json!({ "includeHidden": true }));
    let snap = json!({ "colour": colour_state(h), "maps": maps, "list": all, "rev": rev(h), "history": history(h).1,
                           "current": ok(h, "colour.current.get", json!({})) });
    // The store's entry names (finding SB-10): read through a test hook, so the binary runs with `--features test-hooks`
    // (`check properties`); without it the snapshot holds the rest.
    #[cfg(feature = "test-hooks")]
    let snap = {
        let mut snap = snap;
        snap.as_object_mut().unwrap().insert("blobs".to_owned(), json!(h.blob_names().unwrap()));
        snap
    };
    snap
}

/// Runs `f`, which must be refused with `code`, and checks that nothing changed and no change event was sent.
pub fn refused(h: &ExecutorHandle, code: &str, f: impl FnOnce() -> Envelope) -> CommandError {
    let before = snapshot(h);
    let mut env = None;
    let ev = events(h, || env = Some(f()));
    let env = env.unwrap();
    let e = env.error.clone().unwrap_or_else(|| panic!("expected {code}, got {:?}", env.result));
    assert_eq!(e.code, code, "{e:?}");
    assert_eq!(snapshot(h), before, "a refused call ({code}) changed nothing");
    assert!(ev.iter().all(|(n, _)| !n.starts_with("colour.")), "no colour event after a refusal: {ev:?}");
    e
}

/// The `palettes.json` of an archive.
pub fn manifest_of(path: &Path) -> Value {
    let z = tt_persist::zip::ZipArchive::open(path, None, tt_persist::zip::Limits::default()).unwrap();
    serde_json::from_slice(&z.read("palettes.json", 1 << 30).unwrap()).unwrap()
}

/// Every entry of an archive, in order: `(name, bytes)`.
pub fn entries_of(path: &Path) -> Vec<(String, Vec<u8>)> {
    let z = tt_persist::zip::ZipArchive::open(path, None, tt_persist::zip::Limits::default()).unwrap();
    z.entries().iter().map(|e| (e.name.clone(), z.read(&e.name, 1 << 30).unwrap())).collect()
}

/// A well-formed palette archive with this manifest and these texture entries, by the product's writer.
pub fn archive(path: &Path, manifest: &Value, textures: &[(&str, &[u8])]) {
    use tt_persist::zip::{Method, ZipWriter};
    let mut z = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.add_bytes("mimetype", b"application/x-animpal+zip", Method::Stored).unwrap();
    z.add_bytes("palettes.json", manifest.to_string().as_bytes(), Method::Deflate).unwrap();
    for (n, b) in textures {
        z.add_bytes(n, b, Method::Stored).unwrap();
    }
    std::fs::write(path, z.finish().unwrap().into_inner()).unwrap();
}

/// The exchange manifest of Main as the fixture exports it.
pub fn main_manifest() -> Value {
    let d = dir();
    let p = d.join("main.animpal");
    export(&fixture(), &[MAIN], &p);
    let m = manifest_of(&p);
    let _ = std::fs::remove_dir_all(&d);
    m
}

/// One raw archive entry, with a knob to lie about its size.
#[derive(Clone)]
pub struct Raw {
    pub name: String,
    pub data: Vec<u8>,
    /// The uncompressed size written in both headers (default: the data's length).
    pub declared: Option<u32>,
    /// The deflated form of `data`, written with method 8 instead of storing `data`.
    pub deflated: Option<Vec<u8>>,
}

pub fn raw(name: &str, data: &[u8]) -> Raw {
    Raw { name: name.into(), data: data.to_vec(), declared: None, deflated: None }
}

/// CRC-32 (IEEE), bit by bit: the test's own, independent of the product's.
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// Writes stored entries without any safety check (the attacker's writer).
pub fn raw_zip(entries: &[Raw]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for e in entries {
        let offset = out.len() as u32;
        let crc = crc32(&e.data);
        let body = e.deflated.clone().unwrap_or_else(|| e.data.clone());
        let method: u16 = if e.deflated.is_some() { 8 } else { 0 };
        let size = body.len() as u32;
        let declared = e.declared.unwrap_or(e.data.len() as u32);
        let mut h = Vec::new();
        h.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        h.extend_from_slice(&20u16.to_le_bytes());
        h.extend_from_slice(&0x0800u16.to_le_bytes());
        h.extend_from_slice(&method.to_le_bytes());
        h.extend_from_slice(&[0, 0, 0x21, 0]);
        h.extend_from_slice(&crc.to_le_bytes());
        h.extend_from_slice(&size.to_le_bytes());
        h.extend_from_slice(&declared.to_le_bytes());
        h.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes());
        h.extend_from_slice(e.name.as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(&body);
        let mut c = Vec::new();
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&0x0800u16.to_le_bytes());
        c.extend_from_slice(&method.to_le_bytes());
        c.extend_from_slice(&[0, 0, 0x21, 0]);
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&size.to_le_bytes());
        c.extend_from_slice(&declared.to_le_bytes());
        c.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0; 12]);
        c.extend_from_slice(&offset.to_le_bytes());
        c.extend_from_slice(e.name.as_bytes());
        central.extend_from_slice(&c);
    }
    let cd = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

pub const MIME: &[u8] = b"application/x-animpal+zip";

/// An opaque PNG of one colour.
pub fn png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let px: Vec<u8> = (0..w * h).flat_map(|_| rgba).collect();
    tt_render::encode_png(&px, w, h).unwrap()
}

/// A PNG with a gradient and translucency (straight alpha in the file), so a premultiplication slip shows.
pub fn translucent_png(w: u32, h: u32) -> Vec<u8> {
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let a = ((x * 255) / w.max(1)) as u8;
            let c = [((y * 255) / h.max(1)) as u8, 200, 30];
            px.extend([
                ((u32::from(c[0]) * u32::from(a) + 127) / 255) as u8,
                ((u32::from(c[1]) * u32::from(a) + 127) / 255) as u8,
                ((u32::from(c[2]) * u32::from(a) + 127) / 255) as u8,
                a,
            ]);
        }
    }
    tt_render::encode_png(&px, w, h).unwrap()
}

/// The deflated bytes of `data`, by the product's archive writer (this binary has no compressor of its own).
pub fn deflate(data: &[u8]) -> Vec<u8> {
    use tt_persist::zip::{Method, ZipArchive, ZipWriter};
    let d = dir();
    let p = d.join("deflate.zip");
    let mut z = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.add_bytes("x", data, Method::Deflate).unwrap();
    std::fs::write(&p, z.finish().unwrap().into_inner()).unwrap();
    let a = ZipArchive::open(&p, None, tt_persist::zip::Limits::default()).unwrap();
    let (_, mut r) = a.raw_reader("x").unwrap();
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut r, &mut out).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    out
}
