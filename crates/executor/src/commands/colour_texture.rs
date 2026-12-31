//! Texture intake and swatch thumbnails (03 §5.2, §16.3; M7 C7.1a, design note 1 §4.1, §6).
//!
//! One function, [`intake`], serves Add Texture, `colour.swatch.set {image}` and `colour.swatch.create`: the image is
//! decoded with `tt-io`'s bounded decoder, held to the final renderer's texture side (4,096, SI-251), premultiplied
//! and encoded as PNG, and stored content-addressed under `textures/` in the project's blob store. [`thumbnail`] draws
//! a value over the checker with the final renderer, so a thumbnail is the export's pixels.

use std::sync::Arc;

use serde_json::json;
use tt_colour::value::{self as cv, Invalid};
use tt_model::entities::palette::{SwatchKind, SwatchValue};
use tt_registry::CommandError;
use tt_render::{El, Item, Paint, Rule, Scene};

use super::colour_model::invalid_value;
use super::draw::err;
use crate::cx::Cx;

/// The largest texture file read, in bytes (SI-251).
pub(crate) const MAX_FILE_BYTES: u64 = 256 << 20;

/// The checker of the swatch display (03 §2.3): two greys in squares of this many pixels.
const CHECKER: u32 = 4;
const CHECKER_LIGHT: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
const CHECKER_DARK: [u8; 4] = [0xCC, 0xCC, 0xCC, 0xFF];

/// The decoder's limits for a texture (ruling G-16 item 7, G-18 item 3): the texture bound itself, so an image past it
/// is refused from its header before its pixels are allocated.
const TEXTURE_LIMITS: tt_io::image::Limits = tt_io::image::Limits {
    max_bytes: MAX_FILE_BYTES,
    max_side: cv::MAX_TEXTURE_SIDE,
    max_pixels: (cv::MAX_TEXTURE_SIDE as u64) * (cv::MAX_TEXTURE_SIDE as u64),
};

/// Decodes a texture within [`TEXTURE_LIMITS`]. An image past the bound answers `colour.invalidValue` with `limit`,
/// `maximum` and the declared `actual` (ruling G-18 item 3); data that is not a readable image answers
/// `colour.imageLoadFailed`.
fn decode_texture(
    bytes: &[u8],
    ext: Option<&str>,
    name: &str,
    pointer: &str,
) -> Result<tt_io::image::Rgba, CommandError> {
    tt_io::image::decode(bytes, ext, &TEXTURE_LIMITS).map_err(|e| match e {
        tt_io::image::DecodeError::TooLarge { limit, maximum, actual } => {
            let limit = match limit {
                "side" => "textureSide",
                "pixels" => "texturePixels",
                _ => "imageBytes",
            };
            invalid_value(&Invalid::bound("", limit, maximum, actual), pointer)
        }
        other => load_failed(name, pointer, &other.message()),
    })
}

/// The thumbnail pixels one read may render (ruling G-17 item 8, finding SA-09): 65,536 swatches at side 32.
pub(crate) const MAX_THUMBNAIL_PIXELS: u64 = 65_536 * 32 * 32;

/// Refuses, before any thumbnail is rendered, a read whose `count` thumbnails of `side` pixels square pass
/// [`MAX_THUMBNAIL_PIXELS`]: `limit.exceeded` with `limit`, `maximum` and `actual` (pixels). Every read that renders a
/// thumbnail per swatch asks it.
///
/// # Errors
/// `limit.exceeded`.
pub(crate) fn check_thumbnails(count: usize, side: u32, pointer: &str) -> Result<(), CommandError> {
    #[cfg(feature = "test-hooks")]
    let maximum = crate::hooks::thumbnail_pixel_bound().unwrap_or(MAX_THUMBNAIL_PIXELS);
    #[cfg(not(feature = "test-hooks"))]
    let maximum = MAX_THUMBNAIL_PIXELS;
    let actual = (count as u64).saturating_mul(u64::from(side) * u64::from(side));
    if actual > maximum {
        return Err(err(
            tt_registry::codes::LIMIT_EXCEEDED,
            format!("{count} thumbnails of {side} pixels are {actual} pixels, more than one read renders ({maximum})"),
            json!({ "pointer": pointer, "limit": "thumbnailPixels", "maximum": maximum, "actual": actual }),
        )
        .hint("ask for a smaller thumbnailSize, or read the swatches one at a time with colour.swatch.get"));
    }
    Ok(())
}

/// `colour.imageLoadFailed`.
fn load_failed(path: &str, pointer: &str, why: &str) -> CommandError {
    err(
        "colour.imageLoadFailed",
        format!("the texture image `{path}` cannot be read: {why}"),
        json!({ "pointer": pointer, "path": path, "reason": why }),
    )
}

/// Whether `image` already names a texture entry of the open project (a value copied from a read), or one this call
/// staged.
pub(crate) fn is_project_texture(cx: &Cx, image: &str) -> bool {
    image.starts_with("textures/")
        && (cx.has_staged_blob(image) || cx.project().is_ok_and(|p| p.store.blobs.contains(image)))
}

/// Decoded straight-alpha pixels checked against the texture bound.
///
/// # Errors
/// `colour.invalidValue` past 4,096 pixels a side.
pub(crate) fn check_side(img: &tt_io::image::Rgba, pointer: &str) -> Result<(), CommandError> {
    for (side, v) in [("width", img.width), ("height", img.height)] {
        if v > cv::MAX_TEXTURE_SIDE {
            let e = Invalid::bound(
                "",
                if side == "width" { "textureWidth" } else { "textureHeight" },
                u64::from(cv::MAX_TEXTURE_SIDE),
                u64::from(v),
            );
            return Err(invalid_value(&e, pointer));
        }
    }
    Ok(())
}

/// Stores decoded pixels as a project texture: `(entry, width, height)`.
///
/// # Errors
/// `colour.invalidValue` past the side bound; `colour.imageLoadFailed` when the PNG cannot be written.
pub(crate) fn store(cx: &mut Cx, img: &tt_io::image::Rgba, pointer: &str) -> Result<(String, u32, u32), CommandError> {
    let e = encoded(img, pointer)?;
    Ok(keep(cx, e))
}

/// A texture's package entry, its premultiplied PNG and its size: [`store`]'s work that needs no document, so the
/// palette import can do it before it reaches the document thread (ruling G-11).
#[derive(Debug)]
pub(crate) struct Encoded {
    pub entry: String,
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Keeps an encoded texture for the project package and answers its entry and size. The entry is staged with the call
/// ([`crate::cx::Effect::Blob`]): it enters the project's store only when the call is accepted, never for a dry run, a
/// refusal or a rolled-back batch (finding SB-02, ruling G-16 item 2). Content-addressed, so staging it again is
/// harmless; a save writes only the entries the document references (MED-04).
pub(crate) fn keep(cx: &mut Cx, e: Encoded) -> (String, u32, u32) {
    if !cx.dry_run() && !cx.has_staged_blob(&e.entry) {
        cx.stage_blob(e.entry.clone(), e.png);
    }
    (e.entry, e.width, e.height)
}

/// Decodes texture bytes (named `name`, its extension choosing the decoder) and encodes them for the package.
///
/// # Errors
/// `colour.imageLoadFailed`; `colour.invalidValue` past the side bound.
pub(crate) fn encode_bytes(bytes: &[u8], name: &str, pointer: &str) -> Result<Encoded, CommandError> {
    let ext = std::path::Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_owned);
    let img = decode_texture(bytes, ext.as_deref(), name, pointer)?;
    encoded(&img, pointer)
}

fn encoded(img: &tt_io::image::Rgba, pointer: &str) -> Result<Encoded, CommandError> {
    check_side(img, pointer)?;
    let mut premul = img.pixels.clone();
    for px in premul.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in &mut px[..3] {
            *c = u8::try_from((u16::from(*c) * a + 127) / 255).unwrap_or(255);
        }
    }
    let png =
        tt_render::encode_png(&premul, img.width, img.height).map_err(|e| load_failed("", pointer, &e.to_string()))?;
    let hash = tt_persist::fsx::sha256(&png);
    let entry = format!("textures/{}.png", &hash[..16]);
    Ok(Encoded { entry, png, width: img.width, height: img.height })
}

/// Reads, decodes and stores a texture image from a file path (Add Texture, 03 §5.2).
///
/// # Errors
/// `fs.outsideRoots`, `colour.imageLoadFailed`, `colour.invalidValue` past the side bound.
pub(crate) fn intake(cx: &mut Cx, path: &str, pointer: &str) -> Result<(String, u32, u32), CommandError> {
    if path.len() > cv::MAX_IMAGE_PATH {
        let e = Invalid::bound("", "imagePath", cv::MAX_IMAGE_PATH as u64, path.len() as u64);
        return Err(invalid_value(&e, pointer));
    }
    let p = crate::persistence::path_param(cx, path, pointer)?;
    let meta = std::fs::metadata(&p).map_err(|e| load_failed(path, pointer, &e.to_string()))?;
    if meta.len() > MAX_FILE_BYTES {
        let e = Invalid::bound("", "imageBytes", MAX_FILE_BYTES, meta.len());
        return Err(invalid_value(&e, pointer));
    }
    let bytes = std::fs::read(&p).map_err(|e| load_failed(path, pointer, &e.to_string()))?;
    let ext = p.extension().and_then(|e| e.to_str()).map(str::to_owned);
    let img = decode_texture(&bytes, ext.as_deref(), path, pointer)?;
    store(cx, &img, pointer)
}

fn rect(w: f64, h: f64) -> Vec<El> {
    vec![El::MoveTo(0.0, 0.0), El::LineTo(w, 0.0), El::LineTo(w, h), El::LineTo(0.0, h), El::Close]
}

/// The paint of a value over a `side`-pixel square (a texture scaled to fit, keeping its aspect).
fn paint(cx: &Cx, kind: SwatchKind, v: &SwatchValue, side: f64) -> Option<Paint> {
    match v {
        SwatchValue::Solid(s) => Some(Paint::Solid(s.rgba.channels())),
        SwatchValue::Gradient(g) => {
            let stops: Vec<(f32, [u8; 4])> = g.stops.iter().map(|s| (s.position as f32, s.rgba.channels())).collect();
            let unit_to_pixel = [side, 0.0, 0.0, side, 0.0, 0.0];
            Some(match kind {
                SwatchKind::RadialGradient => Paint::Radial { stops, unit_to_pixel },
                _ => Paint::Linear { stops, unit_to_pixel },
            })
        }
        SwatchValue::Texture(t) => {
            let bytes = cx.blob_bytes(&t.image)?;
            let (w, h, rgba) = tt_render::decode_png(&bytes, super::draw_render::MAX_TEXTURE_SIDE)?;
            let scale = side / f64::from(w.max(h).max(1));
            let (sw, sh) = (f64::from(w) * scale, f64::from(h) * scale);
            Some(Paint::Image {
                rgba: Arc::new(rgba),
                width: w,
                height: h,
                unit_to_pixel: [sw, 0.0, 0.0, sh, (side - sw) / 2.0, (side - sh) / 2.0],
                repeat: false,
            })
        }
    }
}

/// A base64 PNG of a value, `size` pixels square, over the checker (03 §2.3), drawn by the final renderer.
///
/// # Errors
/// `render.failed`.
pub(crate) fn thumbnail(cx: &Cx, kind: SwatchKind, v: &SwatchValue, size: u32) -> Result<String, CommandError> {
    let side = f64::from(size);
    let mut items = Vec::new();
    let cells = size.div_ceil(CHECKER);
    for y in 0..cells {
        for x in 0..cells {
            if (x + y) % 2 == 1 {
                let (x0, y0) = (f64::from(x * CHECKER), f64::from(y * CHECKER));
                let c = f64::from(CHECKER);
                items.push(Item::Fill {
                    path: vec![
                        El::MoveTo(x0, y0),
                        El::LineTo(x0 + c, y0),
                        El::LineTo(x0 + c, y0 + c),
                        El::LineTo(x0, y0 + c),
                        El::Close,
                    ],
                    rule: Rule::NonZero,
                    paint: Paint::Solid(CHECKER_DARK),
                });
            }
        }
    }
    if let Some(p) = paint(cx, kind, v, side) {
        items.push(Item::Fill { path: rect(side, side), rule: Rule::NonZero, paint: p });
    }
    let scene = Scene { width: size, height: size, background: CHECKER_LIGHT, items };
    let premul =
        tt_render::render(&scene, &mut |_| Ok(())).map_err(|e| err("render.failed", e.to_string(), json!({})))?;
    let png = tt_render::encode_png(&premul, size, size).map_err(|e| err("render.failed", e.to_string(), json!({})))?;
    Ok(tt_persist::b64::encode(&png))
}
