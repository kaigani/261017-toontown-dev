//! Design note 1 §6 and §6.1 (SI-251, ruling G-7, F-127): texture intake of every format 03 §5.2 lists at the side
//! bound and one past it, the file-size bound, a palette file's texture past the bound, and the decoded-texture bound
//! of one render (the test hook lowers it).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use super::support::*;
use crate::common::*;
use crate::support::*;

/// Encoders for each format, of a `w` x `h` image of one opaque grey (written by hand where the product has none).
fn encode(format: &str, w: u32, h: u32) -> Vec<u8> {
    let rgba: Vec<u8> = (0..w * h).flat_map(|_| [90u8, 90, 90, 255]).collect();
    match format {
        "png" => tt_render::encode_png(&rgba, w, h).unwrap(),
        "jpg" => tt_io::image::encode_still(tt_io::image::StillFormat::Jpeg, &rgba, w, h, 90).unwrap(),
        "bmp" => tt_io::image::encode_still(tt_io::image::StillFormat::Bmp, &rgba, w, h, 90).unwrap(),
        "tga" => tt_io::image::encode_still(tt_io::image::StillFormat::Tga, &rgba, w, h, 90).unwrap(),
        "gif" => gif(w, h),
        "tiff" => tiff(w, h),
        "psd" => psd(w, h),
        _ => unreachable!(),
    }
}

/// A GIF of colour 0 everywhere: 9-bit LZW codes with a clear code every 250 pixels, so the table never grows a bit.
fn gif(w: u32, h: u32) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.extend([0xF7, 0, 0]);
    for i in 0..256u32 {
        let v = if i == 0 { 90 } else { 0 };
        out.extend([v, v, v]);
    }
    out.push(0x2C);
    out.extend([0, 0, 0, 0]);
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.push(0);
    out.push(8);
    let (mut acc, mut nbits, mut data) = (0u32, 0u32, Vec::new());
    let mut put = |code: u32, data: &mut Vec<u8>| {
        acc |= code << nbits;
        nbits += 9;
        while nbits >= 8 {
            data.push((acc & 0xFF) as u8);
            acc >>= 8;
            nbits -= 8;
        }
    };
    let total = u64::from(w) * u64::from(h);
    let mut n = 0u64;
    while n < total {
        put(256, &mut data);
        let run = (total - n).min(250);
        for _ in 0..run {
            put(0, &mut data);
        }
        n += run;
    }
    put(257, &mut data);
    if nbits > 0 {
        data.push((acc & 0xFF) as u8);
    }
    for chunk in data.chunks(255) {
        out.push(chunk.len() as u8);
        out.extend(chunk);
    }
    out.push(0);
    out.push(0x3B);
    out
}

/// An uncompressed 8-bit greyscale TIFF in one strip.
fn tiff(w: u32, h: u32) -> Vec<u8> {
    let mut out = b"II*\0".to_vec();
    out.extend(8u32.to_le_bytes());
    let entries: [(u16, u16, u32); 9] = [
        (256, 4, w),
        (257, 4, h),
        (258, 3, 8),
        (259, 3, 1),
        (262, 3, 1),
        (273, 4, 122),
        (277, 3, 1),
        (278, 4, h),
        (279, 4, w * h),
    ];
    out.extend((entries.len() as u16).to_le_bytes());
    for (tag, ty, v) in entries {
        out.extend(tag.to_le_bytes());
        out.extend(ty.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(v.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    assert_eq!(out.len(), 122);
    out.extend(std::iter::repeat_n(90u8, (w * h) as usize));
    out
}

/// A flattened 8-bit greyscale document with a raw composite.
fn psd(w: u32, h: u32) -> Vec<u8> {
    let mut out = b"8BPS".to_vec();
    out.extend(1u16.to_be_bytes());
    out.extend([0; 6]);
    out.extend(1u16.to_be_bytes());
    out.extend(h.to_be_bytes());
    out.extend(w.to_be_bytes());
    out.extend(8u16.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend([0; 12]);
    out.extend(0u16.to_be_bytes());
    out.extend(std::iter::repeat_n(90u8, (w * h) as usize));
    out
}

/// A 2 x 1 RGB PSD whose composite has a fourth channel: alpha 0 then 255. `negative_count` writes a layer info whose
/// layer count is -1 (the format's mark that the first extra channel is the merged image's transparency).
fn psd_with_alpha(negative_count: bool) -> Vec<u8> {
    let mut out = b"8BPS".to_vec();
    out.extend(1u16.to_be_bytes());
    out.extend([0; 6]);
    out.extend(4u16.to_be_bytes());
    out.extend(1u32.to_be_bytes());
    out.extend(2u32.to_be_bytes());
    out.extend(8u16.to_be_bytes());
    out.extend(3u16.to_be_bytes());
    out.extend(0u32.to_be_bytes()); // colour mode data
    out.extend(0u32.to_be_bytes()); // image resources
    let count: i16 = if negative_count { -1 } else { 1 };
    let mut layers = 2u32.to_be_bytes().to_vec();
    layers.extend(count.to_be_bytes());
    out.extend((layers.len() as u32).to_be_bytes());
    out.extend(layers);
    out.extend(0u16.to_be_bytes()); // raw
    out.extend([255, 255]); // red
    out.extend([0, 0]); // green
    out.extend([0, 0]); // blue
    out.extend([0, 255]); // alpha: transparent, then opaque
    out
}

/// Creates a texture swatch in Main from a file.
fn add(h: &ExecutorHandle, path: &std::path::Path) -> tt_executor::Envelope {
    run(h, "colour.swatch.create", json!({ "paletteId": MAIN, "kind": "texture", "value": { "image": s(path) } }))
}

#[test]
fn every_format_is_taken_at_the_side_bound_and_refused_one_past() {
    let d = dir();
    let h = fixture();
    for format in ["png", "jpg", "bmp", "tga", "gif", "tiff", "psd"] {
        for (w, hh) in [(4096, 1), (1, 4096)] {
            let p = d.join(format!("at-{w}x{hh}.{format}"));
            std::fs::write(&p, encode(format, w, hh)).unwrap();
            let env = add(&h, &p);
            let r = env.result.unwrap_or_else(|| panic!("{format} {w}x{hh}: {:?}", env.error));
            let swatch = ok(&h, "colour.swatch.get", json!({ "colourId": r["colourId"] }));
            assert_eq!((swatch["width"].clone(), swatch["height"].clone()), (json!(w), json!(hh)), "{format}");
        }
        // The decoder refuses from the header (ruling G-16 item 7), naming the larger side (G-18 item 3).
        for (w, hh) in [(4097, 1), (1, 4097)] {
            let p = d.join(format!("past-{w}x{hh}.{format}"));
            std::fs::write(&p, encode(format, w, hh)).unwrap();
            let e = refused(&h, "colour.invalidValue", || add(&h, &p));
            assert_eq!(e.details["limit"], json!("textureSide"), "{format} {w}x{hh}: {e:?}");
            assert_eq!((e.details["maximum"].clone(), e.details["actual"].clone()), (json!(4096), json!(4097)));
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_full_texture_at_the_bound_is_taken() {
    let d = dir();
    let h = fixture();
    let p = d.join("full.png");
    std::fs::write(&p, encode("png", 4096, 4096)).unwrap();
    let r =
        ok(&h, "colour.swatch.create", json!({ "paletteId": MAIN, "kind": "texture", "value": { "image": s(&p) } }));
    let swatch = ok(&h, "colour.swatch.get", json!({ "colourId": r["colourId"] }));
    assert_eq!((swatch["width"].clone(), swatch["height"].clone()), (json!(4096), json!(4096)));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_file_size_and_path_length_are_bounded() {
    let d = dir();
    let h = fixture();
    // 256 MiB is read (and is not an image); one byte more is refused before reading.
    let at = d.join("at.png");
    std::fs::File::create(&at).unwrap().set_len(256 << 20).unwrap();
    refused(&h, "colour.imageLoadFailed", || add(&h, &at));
    let past = d.join("past.png");
    std::fs::File::create(&past).unwrap().set_len((256 << 20) + 1).unwrap();
    let e = refused(&h, "colour.invalidValue", || add(&h, &past));
    assert!(e.details.to_string().contains("imageBytes"), "{e:?}");
    // The image path: 1,024 bytes at most.
    let base = s(&d);
    let pad = |n: usize| format!("{base}/{}", "a".repeat(n - base.len() - 1));
    // One past is refused by the value reader (ruling G-18 item 2: `value` is an object argument, so its contents
    // answer colour.invalidValue, not the argument layer's code).
    let e = refused(&h, "colour.invalidValue", || {
        run(
            &h,
            "colour.swatch.create",
            json!({ "paletteId": MAIN, "kind": "texture", "value": { "image": pad(1025) } }),
        )
    });
    assert_eq!((e.details["limit"].clone(), e.details["actual"].clone()), (json!("image"), json!(1025)), "{e:?}");
    let at_bound = run(
        &h,
        "colour.swatch.create",
        json!({ "paletteId": MAIN, "kind": "texture", "value": { "image": pad(1024) } }),
    );
    let code = at_bound.error.map(|e| e.code).unwrap_or_default();
    assert_ne!(code, "colour.invalidValue", "a path of 1,024 bytes is looked for");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_palette_files_texture_past_the_bound_refuses_the_import() {
    let d = dir();
    let h = fixture();
    let mut m = main_manifest();
    let values: serde_json::Map<String, Value> = m["palettes"][0]["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|st| (st["id"].as_str().unwrap().to_owned(), json!({ "image": "textures/w.png" })))
        .collect();
    m["palettes"][0]["swatches"] = json!([{ "name": "Wide", "kind": "texture", "values": values }]);
    m["palettes"][0]["name"] = json!("Wide");
    m["palettes"][0].as_object_mut().unwrap().remove("id");
    let p = d.join("wide.animpal");
    archive(&p, &m, &[("textures/w.png", &encode("png", 4097, 1))]);
    refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    archive(&p, &m, &[("textures/w.png", &encode("png", 4096, 1))]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    let pal = ok(&h, "colour.palette.get", json!({ "paletteId": r["paletteIds"][0] }));
    let v = pal["swatches"][0]["values"].as_object().unwrap().values().next().unwrap().clone();
    assert_eq!((v["width"].clone(), v["height"].clone()), (json!(4096), json!(1)));
    let _ = std::fs::remove_dir_all(&d);
}

/// Lowers the held-texture bound for one test and puts it back, also when the test fails.
#[cfg(feature = "test-hooks")]
struct Bound(std::sync::MutexGuard<'static, ()>);

#[cfg(feature = "test-hooks")]
impl Bound {
    fn set(&self, bytes: u64) {
        tt_executor::hooks::set_held_texture_bound(bytes);
    }
}

#[cfg(feature = "test-hooks")]
impl Drop for Bound {
    fn drop(&mut self) {
        tt_executor::hooks::set_held_texture_bound(0);
    }
}

#[cfg(feature = "test-hooks")]
static HOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Design note 1 §6.1: one render holds at most the bound of decoded textures. D1's Ink (a line and a text) and Skin
/// become two 32 x 32 textures; a texture used twice is decoded and counted once. At exactly the two textures' bytes the
/// picture equals the unbounded one; one byte less refuses with `limit.exceeded` and draws nothing.
#[cfg(feature = "test-hooks")]
#[test]
fn one_render_holds_at_most_the_bound_of_decoded_textures() {
    let bound = Bound(HOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    let d = dir();
    let h = fixture();
    let drawing = ok(&h, "colour.usage.list", json!({ "colourId": colour_id(&h, &sw("Ink")) }))["uses"][0]["drawingId"]
        .as_str()
        .unwrap()
        .to_owned();
    let render = |h: &ExecutorHandle| run(h, "draw.drawing.render", json!({ "drawingId": drawing, "width": 128 }));
    let untextured = render(&h).result.unwrap()["pixelsSha256"].clone();
    for (name, colour, rgba) in [("Ink", "Red", [220u8, 20, 20, 255]), ("Skin", "Blue", [20, 20, 220, 255])] {
        let p = d.join(format!("{colour}.png"));
        std::fs::write(&p, png(32, 32, rgba)).unwrap();
        let r = ok(
            &h,
            "colour.swatch.create",
            json!({ "paletteId": MAIN, "name": colour, "kind": "texture", "value": { "image": s(&p) } }),
        );
        ok(&h, "colour.swatch.delete", json!({ "colourId": sw(name), "replaceWith": r["colourId"] }));
    }
    let full = render(&h);
    let full_sha: Value = full.result.clone().unwrap()["pixelsSha256"].clone();
    assert_ne!(full_sha, untextured, "control: the textures are in the picture");
    let two = 2 * 32 * 32 * 4;
    bound.set(two);
    let at = render(&h);
    assert_eq!(at.result.clone().unwrap()["pixelsSha256"], full_sha, "at the bound the picture is the same");
    bound.set(two - 1);
    let past = render(&h);
    assert!(past.result.is_none(), "nothing is drawn");
    let e = past.error.unwrap();
    assert_eq!(e.code, "limit.exceeded", "{e:?}");
    assert_eq!(
        (e.details["limit"].clone(), e.details["held"].clone(), e.details["next"].clone()),
        (json!(two - 1), json!(4096), json!(4096))
    );
    bound.set(0);
    assert_eq!(render(&h).result.unwrap()["pixelsSha256"], full_sha, "the default bound draws it");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_psd_keeps_its_merged_transparency_by_the_formats_rule() {
    let d = dir();
    let h = fixture();
    let mut shas = Vec::new();
    for negative_count in [true, false] {
        let p = d.join(format!("alpha-{negative_count}.psd"));
        std::fs::write(&p, psd_with_alpha(negative_count)).unwrap();
        let r = ok(
            &h,
            "colour.swatch.create",
            json!({ "paletteId": MAIN, "kind": "texture", "value": { "image": s(&p) } }),
        );
        let thumb =
            ok(&h, "colour.swatch.get", json!({ "colourId": r["colourId"], "thumbnail": true, "thumbnailSize": 8 }));
        shas.push(thumb["thumbnail"].clone());
    }
    // The texture is drawn over the checker: a transparent half shows the checker, an opaque red one hides it.
    assert_ne!(shas[0], shas[1], "the merged alpha changes the picture: {shas:?}");
    // Decoded directly: the first pixel is transparent with the mark, opaque without it (the control).
    let with = tt_io::image::decode(&psd_with_alpha(true), Some("psd"), &tt_io::image::LIMITS).unwrap();
    let without = tt_io::image::decode(&psd_with_alpha(false), Some("psd"), &tt_io::image::LIMITS).unwrap();
    assert_eq!(with.pixels, [255, 0, 0, 0, 255, 0, 0, 255]);
    assert_eq!(without.pixels, [255, 0, 0, 255, 255, 0, 0, 255]);
    let _ = std::fs::remove_dir_all(&d);
}

/// Ruling G-17 item 8: `colour.palette.get {thumbnails}` is bounded before any thumbnail renders. The product bound
/// admits 65,536 swatches at side 32; the hook lowers it so Main (5 swatches) sits at it at side 16 and one past.
#[test]
#[cfg(feature = "test-hooks")]
fn palette_thumbnails_are_bounded_before_they_render() {
    let h = fixture();
    let n = palette(&h, MAIN)["swatches"].as_array().unwrap().len() as u64;
    assert_eq!(65_536u64 * 32 * 32, 67_108_864, "the product bound in pixels");
    tt_executor::hooks::set_thumbnail_pixel_bound(n * 16 * 16);
    let at = run(&h, "colour.palette.get", json!({ "paletteId": MAIN, "thumbnails": true, "thumbnailSize": 16 }));
    let past = run(&h, "colour.palette.get", json!({ "paletteId": MAIN, "thumbnails": true, "thumbnailSize": 17 }));
    tt_executor::hooks::set_thumbnail_pixel_bound(0);
    let at = at.result.unwrap_or_else(|| panic!("at the bound"));
    assert_eq!(at["swatches"].as_array().unwrap().len() as u64, n);
    assert!(
        at["swatches"].as_array().unwrap().iter().all(|s| s["thumbnail"].is_string()),
        "every thumbnail at the bound"
    );
    let e = past.error.unwrap_or_else(|| panic!("one past is refused"));
    assert_eq!(e.code, "limit.exceeded");
    assert_eq!(e.details["limit"], json!("thumbnailPixels"));
    assert_eq!((e.details["maximum"].clone(), e.details["actual"].clone()), (json!(n * 256), json!(n * 289)));
    // Without thumbnails the read is not bounded by them.
    ok(&h, "colour.palette.get", json!({ "paletteId": MAIN, "thumbnailSize": 256 }));
}

/// Finding SB-08 (ruling G-16 item 7): the texture bound is the decoder's own limit. A PNG whose header claims 8,192
/// pixels a side, with almost no pixel data, is refused from its header: a decoder that read on would allocate 256 MiB
/// and then fail on the missing data with `colour.imageLoadFailed`.
#[test]
fn an_8192_square_header_is_refused_by_the_decoders_limit() {
    let d = dir();
    let h = fixture();
    let mut bytes = png(1, 1, [1, 2, 3, 255]);
    // IHDR is the first chunk: length (4), type (4), width (4), height (4) ... its CRC covers type and data.
    assert_eq!(&bytes[12..16], b"IHDR");
    bytes[16..20].copy_from_slice(&8192u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&8192u32.to_be_bytes());
    let crc = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    let p = d.join("huge-header.png");
    std::fs::write(&p, &bytes).unwrap();
    let e = refused(&h, "colour.invalidValue", || add(&h, &p));
    assert_eq!(e.details["limit"], json!("textureSide"), "{e:?}");
    assert_eq!((e.details["maximum"].clone(), e.details["actual"].clone()), (json!(4096), json!(8192)));
    let _ = std::fs::remove_dir_all(&d);
}
