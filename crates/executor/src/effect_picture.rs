//! The final renderer's picture of a Camera view (M7 C7.2b; design note 5 §7.4): what the view shows in place of its own
//! draw of the effects when it cannot hold their images, or draws them too slowly.
//!
//! A host read, never a command: agents have `inspect.screenshot`, whose list ([`view_list`]) it shares. It is made off
//! the document thread ([`crate::offload`]) with a drag's held value in it; a newer request for the view ends an older.

use serde::Deserialize;
use serde_json::json;
use tt_registry::CommandError;
use tt_vector::geom::Affine;

use crate::commands::render;
use crate::commands::render_list::{self, Overrides, RenderList, Request};
use crate::cx::Cx;
use crate::offload::Work;

/// What the window asks for: its canvas in device pixels.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PictureRequest {
    /// The Camera view.
    pub view_id: String,
    /// The canvas's width in device pixels.
    pub width: u32,
    /// Its height.
    pub height: u32,
    /// Device pixels per view unit.
    pub scale: f64,
}

/// The picture: premultiplied RGBA rows on nothing, for the canvas's own background goes under it.
pub struct ViewPicture {
    /// The document's revision it was made from.
    pub document_rev: u64,
    /// The frame shown.
    pub frame: u32,
    /// Width in device pixels.
    pub width: u32,
    /// Height in device pixels.
    pub height: u32,
    /// Its pixels.
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for ViewPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ViewPicture({} x {}, revision {})", self.width, self.height, self.document_rev)
    }
}

/// The first bytes of [`ViewPicture::to_bytes`].
const MAGIC: &[u8; 4] = b"TTPX";

impl ViewPicture {
    /// The binary answer (`docs/canvas-format.md` §24.6): little-endian, a header of 40 bytes and the pixels.
    #[must_use]
    pub fn to_bytes(&self, generation: u64) -> Vec<u8> {
        ttpx(generation, self.document_rev, [self.frame, self.width, self.height, 0], &self.pixels)
    }
}

/// A header and its pixels; `numbers`: the frame, the width, the height and the flags.
fn ttpx(generation: u64, document_rev: u64, numbers: [u32; 4], pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + pixels.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&generation.to_le_bytes());
    out.extend_from_slice(&document_rev.to_le_bytes());
    for n in numbers {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(pixels);
    out
}

/// What the Effect preview panel asks for (`docs/canvas-format.md` §25.9): a frame of the current scene in a size of the
/// preview.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KeptRequest {
    /// The frame, 1 to 100,000.
    pub frame: i64,
    /// The size.
    pub(crate) size: crate::commands::fx_preview::Size,
}

/// The preview's kept picture of a frame, or that none is kept: RGBA rows, not premultiplied, over the scene's
/// background.
#[derive(Debug, Clone)]
pub struct KeptPicture {
    /// The document's revision it was read at.
    pub document_rev: u64,
    /// The frame.
    pub frame: u32,
    /// Pixels across, also of a frame that is not kept.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// Its pixels.
    pub pixels: Option<std::sync::Arc<Vec<u8>>>,
}

impl KeptPicture {
    /// The binary answer (`docs/canvas-format.md` §25.9).
    #[must_use]
    pub fn to_bytes(&self, generation: u64) -> Vec<u8> {
        let (flags, pixels) = self.pixels.as_ref().map_or((2, [].as_slice()), |p| (1, p.as_slice()));
        ttpx(generation, self.document_rev, [self.frame, self.width, self.height, flags], pixels)
    }
}

/// The render list a Camera view shows, and the map from its output pixels to view units: the view's frame through its
/// camera, effects as the view has them, the current drawing on top when the view puts it there (02 §10.5).
///
/// # Errors
/// As [`crate::camera_view::chain`] and [`render_list::build`].
pub(crate) fn view_list(
    cx: &Cx,
    w: &crate::shell::ViewWindow,
    what: &'static str,
) -> Result<(RenderList, [f64; 6]), CommandError> {
    let chain = crate::camera_view::chain(cx, w)?;
    let overrides = Overrides::default();
    let req = Request {
        scene: &chain.scene,
        frame: chain.frame,
        camera: None,
        width: chain.width,
        height: chain.height,
        only: None,
        overrides: &overrides,
        never_wait: false,
        effects: crate::commands::anim_display::effects_shown(cx),
        stand: None,
    };
    let doc = cx.document()?;
    let mut ev = crate::commands::anim_common::evaluator(doc, what);
    let mut list = render_list::build(doc, &req, &mut ev)?;
    if cx.ui().drawing().aids.current_on_top {
        let of_current: Vec<bool> = list.entries.iter().map(|en| cx.app().element.as_ref() == Some(&en.id)).collect();
        crate::effect_scene::bring_forward(&mut list.draws, &|at| of_current.get(at).copied().unwrap_or(false));
    }
    Ok((list, chain.output_to_view))
}

/// Checks a request and takes what its picture needs; `rev` is the document's (a held value stages one past it).
///
/// # Errors
/// `arg.invalid`, `view.notFound`, the list's refusals.
pub(crate) fn plan(cx: &Cx, r: &PictureRequest, rev: u64) -> Result<Work<ViewPicture>, CommandError> {
    let bad = |pointer: &str, why: String| {
        CommandError::with_details(tt_registry::codes::ARG_INVALID, why, json!({ "pointer": pointer }))
    };
    let side = 1..=render::MAX_SIDE;
    if !side.contains(&r.width) || !side.contains(&r.height) {
        let why = format!("a view's picture is 1 to {} pixels on a side, not {} x {}", side.end(), r.width, r.height);
        return Err(bad("/width", why));
    }
    if !(r.scale.is_finite() && (0.05..=16.0).contains(&r.scale)) {
        return Err(bad("/scale", format!("{} device pixels per view unit are outside 0.05 to 16", r.scale)));
    }
    let w = cx.ui().shell().view(&r.view_id)?;
    if w.ty != crate::shell::ViewType::Camera {
        return Err(bad("/viewId", format!("`{}` is not a Camera view", r.view_id)));
    }
    let (list, m) = view_list(cx, w, "drawing the Camera view's picture")?;
    let m = Affine(m.map(|v| v * r.scale));
    let doc = cx.document()?.clone();
    let (blobs, cache) = (cx.project().ok().map(|p| p.store.blobs.clone()), cx.planar_cache());
    let (width, height, frame) = (r.width, r.height, cx.app().frame.max(1));
    Ok(Box::new(move || {
        let work = u64::from(width) * u64::from(height) / 1024;
        let picture = render_list::picture(&doc, blobs.as_ref(), &cache, &list, work)?.through(&m);
        let pixels = render::rasterise_picture(picture, (width, height), [0; 4], &|| false)?;
        Ok(ViewPicture { document_rev: rev, frame, width, height, pixels })
    }))
}
