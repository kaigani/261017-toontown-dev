//! The interactive canvas's drawing payloads (M4 C4.2b; design note 1 §2, §6 and §8; ADR-0007 decisions 1, 2, 4).
//!
//! The document thread only takes a snapshot (the document by reference count, the planar cache's handle, the blob
//! store) and the drawing's revision; walking, tessellating and encoding run on the caller's thread (design note 1
//! §6: the host's worker), so the document thread's hold stays within plan §6's 20 ms.

use serde_json::{Value, json};
use tt_model::Id;
use tt_model::document::Document;
use tt_render::canvas::{self, CanvasDrawing, CanvasItem, Identity, Slot, SlotKind};
use tt_render::{Item, Paint};

use crate::commands::colour_model::{Styles, shown_styles, styles_in};
use crate::commands::draw_render::{Sources, Tag, canvas_items};
use tt_registry::CommandError;

/// What a payload is built from, taken on the document thread.
#[derive(Clone)]
pub(crate) struct CanvasSource {
    pub doc: Document,
    pub drawing: Id,
    /// The styles of the scene the views show: the paints a payload carries (gradient stops, a texture's mean colour).
    pub styles: Styles,
    /// The drawing's selected objects (local ids) when the source was taken: the selection parts' filter.
    pub selection: Vec<String>,
    pub cache: crate::planar::SharedCache,
    pub blobs: Option<tt_persist::container::Blobs>,
}

/// One encoded drawing for the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasPayload {
    /// The drawing id (`dr_…`).
    pub drawing_id: String,
    /// The drawing's revision.
    pub rev: u64,
    /// The TTRD bytes.
    pub bytes: Vec<u8>,
    /// Render warnings of the walk (a missing colour, a missing bitmap).
    pub warnings: Vec<Value>,
}

fn not_found(id: &str) -> CommandError {
    CommandError::with_details("ref.notFound", format!("drawing `{id}` was not found"), json!({ "ref": id }))
}

/// The mean straight-alpha colour of RGBA8 pixels (a texture's or a bitmap's preview colour, SI-137).
fn mean(rgba: &[u8]) -> [u8; 4] {
    let n = (rgba.len() / 4).max(1) as u64;
    let mut sum = [0u64; 4];
    for px in rgba.as_chunks::<4>().0 {
        for (s, c) in sum.iter_mut().zip(px) {
            *s += u64::from(*c);
        }
    }
    sum.map(|s| u8::try_from((s + n / 2) / n).unwrap_or(u8::MAX))
}

/// The slot value of a paint.
fn slot_of(paint: &Paint) -> (SlotKind, [u8; 4]) {
    match paint {
        Paint::Solid(c) => (SlotKind::Solid, *c),
        Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => {
            (SlotKind::Gradient, stops.first().map_or([0, 0, 0, 0], |s| s.1))
        }
        Paint::Image { rgba, .. } => (SlotKind::Texture, mean(rgba)),
    }
}

fn paint_of(item: &Item) -> Option<&Paint> {
    match item {
        Item::Fill { paint, .. } | Item::Stroke { paint, .. } => Some(paint),
        Item::Layer { .. } | Item::Mosaic { .. } => None,
    }
}

/// The variants of one drawing's payload.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PayloadOptions {
    /// Outlines only (02 §10.2; header flag 1).
    pub outline: bool,
    /// Approximate pencil strokes: no round joins (`display.fastPencilRendering`, 01 §7.2; header flag 2).
    pub fast_pencil: bool,
    /// Which objects (M4 C4.3b, preview note §3): every object, only the selected ones, or the rest.
    pub part: Part,
}

/// The objects a payload holds (preview note §3): the Drawing view's live preview draws the selected objects apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Part {
    /// Every object.
    #[default]
    All,
    /// The drawing's selected objects only.
    Selection,
    /// Every object but the selected ones.
    Rest,
}

/// Header flag of a payload with approximate pencil strokes.
pub const FLAG_FAST_PENCIL: u16 = 2;

/// The canvas form of one drawing: the final renderer's walk, colour slots, tessellated records (design note 1 §8).
///
/// # Errors
/// `ref.notFound` for a drawing not in the snapshot; the walk's refusals (`limit.exceeded`, planar-map errors).
pub(crate) fn build(
    src: &CanvasSource,
    generation: u64,
    bucket: i16,
    opts: PayloadOptions,
) -> Result<(CanvasDrawing, canvas::Paints, Vec<Value>), CommandError> {
    let outline = opts.outline;
    let d = src.doc.drawing(&src.drawing).ok_or_else(|| not_found(src.drawing.as_str()))?;
    let never = || false;
    let sources = Sources { cache: &src.cache, blobs: src.blobs.as_ref(), selection: None, stop: &never };
    let only = match opts.part {
        Part::All => None,
        Part::Selection => Some((src.selection.iter().cloned().collect(), true)),
        Part::Rest => Some((src.selection.iter().cloned().collect(), false)),
    };
    let (items, tags, own, warnings) = canvas_items(&sources, &src.doc, d, &src.styles, only)?;
    let mut slots: Vec<Slot> = Vec::new();
    let mut out = Vec::with_capacity(items.len());
    let mut kept = Vec::with_capacity(items.len());
    for ((item, tag), paint) in items.into_iter().zip(tags).zip(own) {
        let (id, bitmap) = match tag {
            Tag::Colour(c) => (c, None),
            Tag::Bitmap(e) => (e.clone(), Some(e)),
        };
        let slot = match slots.iter().position(|s| s.id == id) {
            Some(i) => i,
            None => {
                let (kind, rgba) = paint_of(&item).map_or((SlotKind::Solid, [0, 0, 0, 0]), slot_of);
                slots.push(Slot { id, kind, rgba });
                slots.len() - 1
            }
        };
        let Ok(slot) = u16::try_from(slot) else { continue };
        let item = if outline { outline_of(item, bucket) } else { Some(item) };
        if let Some(item) = item {
            // A texture mesh names its image by its slot (`docs/canvas-format.md` §4.5).
            if let (Some(image), None, Some(mean)) = (&paint.image, &bitmap, slots.get(usize::from(slot)))
                && !slots.iter().any(|s| &s.id == image)
            {
                slots.push(Slot { id: image.clone(), kind: SlotKind::Texture, rgba: mean.rgba });
            }
            out.push(CanvasItem { item, slot, bitmap });
            kept.push(paint);
        }
    }
    let (records, paints) = canvas::tessellate_painted(&out, &kept, bucket, !opts.fast_pencil);
    let bounds = canvas::bounds(&records);
    let ulid = src.drawing.as_str().strip_prefix("dr_").unwrap_or(src.drawing.as_str()).to_owned();
    let drawing = CanvasDrawing {
        identity: Identity { generation, rev: *d.rev(), drawing_id: ulid, bucket },
        flags: (if outline { FLAG_OUTLINE } else { 0 }) | (if opts.fast_pencil { FLAG_FAST_PENCIL } else { 0 }),
        slots,
        records,
        bounds,
    };
    Ok((drawing, paints, warnings))
}

/// Header flag of an outline-only payload (02 §10.2; SI-139).
pub const FLAG_OUTLINE: u16 = 1;

/// The outline-only form of a walk item (02 §10.2: brush outlines and pencil centre lines, no fills; SI-139): one view
/// pixel wide at the bucket's top zoom; planar fills are left out.
fn outline_of(item: Item, bucket: i16) -> Option<Item> {
    let width = canvas::tolerance(bucket) * 4.0;
    match item {
        Item::Fill { rule: tt_render::Rule::EvenOdd, .. } => None,
        Item::Fill { path, paint, .. } | Item::Stroke { path, paint, .. } => Some(Item::Stroke { path, width, paint }),
        Item::Layer { transform, items } => {
            Some(Item::Layer { transform, items: items.into_iter().filter_map(|i| outline_of(i, bucket)).collect() })
        }
        // A mosaic (a skin's warped fill, made at render time) is outlined by its union's outline.
        Item::Mosaic { clip, tiles } => tiles
            .into_iter()
            .find_map(|t| match t {
                Item::Fill { paint, .. } => Some(paint),
                _ => None,
            })
            .map(|paint| Item::Stroke { path: clip, width, paint }),
    }
}

/// [`build`] then [`canvas::encode_painted`].
///
/// # Errors
/// As [`build`]; `internal` when the drawing does not fit the format.
pub(crate) fn payload(
    src: &CanvasSource,
    generation: u64,
    bucket: i16,
    opts: PayloadOptions,
) -> Result<CanvasPayload, CommandError> {
    let (drawing, paints, warnings) = build(src, generation, bucket, opts)?;
    let bytes = canvas::encode_painted(&drawing, &paints).map_err(|e| CommandError::internal(e.to_string()))?;
    Ok(CanvasPayload { drawing_id: src.drawing.as_str().to_owned(), rev: drawing.identity.rev, bytes, warnings })
}

/// A texture image's pixels for the canvas (`docs/canvas-format.md` §23), reduced to at most `max_side` pixels a side:
/// decoded on the caller's thread, within the bounds the renders read a texture with.
///
/// # Errors
/// `ref.notFound` when the project holds no readable image of that entry.
pub(crate) fn image_payload(
    blobs: &tt_persist::container::Blobs,
    image: &str,
    max_side: u32,
) -> Result<Vec<u8>, CommandError> {
    crate::commands::draw_render::texture_pixels(blobs, image)
        .and_then(|(w, h, px)| tt_render::canvas_image::encode_image(w, h, &px, max_side))
        .ok_or_else(|| {
            CommandError::with_details(
                "ref.notFound",
                format!("the project holds no readable image `{image}`"),
                json!({ "ref": image }),
            )
        })
}

/// What a skin payload (TTSK 1.0, `docs/canvas-format.md` §18) is built from: the skin drawing's snapshot, the element
/// and its placement in the skeleton at the Camera view's frame, and the payload's stamp.
#[derive(Clone)]
pub(crate) struct SkinSource {
    pub canvas: CanvasSource,
    pub element: Id,
    pub placement: crate::commands::render_skin::SkinPlacement,
    pub stamp: [u8; 8],
}

/// The skin element `element` as the Camera view `view_id` draws it now: its drawing and placement, from the view's own
/// render list (the entry the scene answer names). `None` for an element the view does not draw deformed.
///
/// # Errors
/// `view.notFound`, the render list's refusals.
pub(crate) fn skin_entry(
    cx: &crate::cx::Cx,
    view_id: &str,
    element: &Id,
) -> Result<Option<(Id, crate::commands::render_skin::SkinPlacement)>, CommandError> {
    use crate::commands::render_list::{self, Overrides, Request};
    let w = cx.ui().shell().view(view_id)?.clone();
    let doc = cx.document()?;
    let chain = crate::camera_view::chain(cx, &w)?;
    let overrides = Overrides::default();
    let req = Request {
        scene: &chain.scene,
        frame: chain.frame,
        camera: None,
        width: chain.width,
        height: chain.height,
        only: None,
        overrides: &overrides,
        never_wait: true,
        effects: crate::commands::anim_display::effects_shown(cx),
        stand: None,
    };
    let mut ev = crate::commands::anim_common::evaluator(doc, "reading a skin");
    let list = render_list::shared(cx, &req, &mut ev)?;
    Ok(list.entries.iter().find(|en| &en.id == element).and_then(|en| Some((en.drawing.clone()?, en.skin.clone()?))))
}

/// The walk's items with their colour slots, and the colour table (as [`build`] assigns them).
fn slotted(items: Vec<Item>, tags: Vec<Tag>) -> (Vec<(Item, u16)>, Vec<Slot>) {
    let mut slots: Vec<Slot> = Vec::new();
    let mut out = Vec::with_capacity(items.len());
    for (item, tag) in items.into_iter().zip(tags) {
        let id = match tag {
            Tag::Colour(c) => c,
            Tag::Bitmap(e) => e,
        };
        let slot = match slots.iter().position(|s| s.id == id) {
            Some(i) => i,
            None => {
                let (kind, rgba) = paint_of(&item).map_or((SlotKind::Solid, [0, 0, 0, 0]), slot_of);
                slots.push(Slot { id, kind, rgba });
                slots.len() - 1
            }
        };
        if let Ok(slot) = u16::try_from(slot) {
            out.push((item, slot));
        }
    }
    (out, slots)
}

/// A skin payload before its weights: the records, the colour table and the drawing's revision.
#[derive(Debug, Clone)]
pub(crate) struct SkinParts {
    records: Vec<tt_render::canvas::Record>,
    /// Each record's object tag (`docs/canvas-format.md` §4.6).
    tags: Vec<u16>,
    slots: Vec<Slot>,
    rev: u64,
    bones: usize,
}

impl SkinParts {
    /// The vertices in weight order.
    pub(crate) fn positions(&self) -> Vec<[f32; 2]> {
        tt_render::skin::positions(&self.records)
    }

    /// The same parts for a skeleton of `bones` bones (kept parts serve any bones: their records do not depend on them).
    pub(crate) fn with_bones(&self, bones: usize) -> SkinParts {
        SkinParts { bones, ..self.clone() }
    }

    /// The weights' work: vertices × bones (design note 12 §5's estimate).
    pub(crate) fn work(&self) -> usize {
        self.positions().len().saturating_mul(self.bones.max(1))
    }
}

/// A skin source's walk, before its tessellation: the drawing's items with their colour slots. The walk is cheap; the
/// tessellation is not always (design note 12 §12), so the two are apart.
#[derive(Debug)]
pub(crate) struct SkinWalk {
    items: Vec<(Item, u16)>,
    /// Each item's object tag.
    tags: Vec<u16>,
    slots: Vec<Slot>,
    rev: u64,
}

impl SkinWalk {
    /// About how many points the tessellation samples (design note 12 §12).
    pub(crate) fn estimate(&self, src: &SkinSource) -> usize {
        src.placement.sample_estimate(&self.items)
    }

    /// The fill grid's estimated cells (design note 12 §13).
    pub(crate) fn cells(&self, src: &SkinSource) -> usize {
        src.placement.cell_estimate(&self.items)
    }

    /// The records: the walk in the skeleton's rest space, tessellated (the costly part).
    pub(crate) fn tessellate(self, src: &SkinSource) -> SkinParts {
        let (records, tags) = src.placement.records(self.items, &self.tags);
        SkinParts { records, tags, slots: self.slots, rev: self.rev, bones: src.placement.bone_count() }
    }
}

/// A skin's deformed outline (`docs/canvas-format.md` §19.7; design note 12 §11): a TTRD payload of the outline-only
/// form (header flag 1) in the skeleton's drawing units, drawn through the skeleton's plane.
///
/// # Errors
/// The walk's; `internal` when the payload does not fit the format.
pub(crate) fn skin_outline_payload(src: &SkinSource, generation: u64, bucket: i16) -> Result<Vec<u8>, CommandError> {
    let SkinWalk { items, slots, rev, .. } = skin_walk(src)?;
    let width = canvas::tolerance(bucket) * 4.0;
    let out: Vec<CanvasItem> = src
        .placement
        .deformed_outline(items, width)
        .into_iter()
        .map(|(item, slot)| CanvasItem { item, slot, bitmap: None })
        .collect();
    let records = canvas::tessellate_with(&out, bucket, true);
    let bounds = canvas::bounds(&records);
    let drawing_id = src.canvas.drawing.as_str().strip_prefix("dr_").unwrap_or(src.canvas.drawing.as_str()).to_owned();
    let drawing = CanvasDrawing {
        identity: Identity { generation, rev, drawing_id, bucket },
        flags: FLAG_OUTLINE,
        slots,
        records,
        bounds,
    };
    canvas::encode(&drawing).map_err(|e| CommandError::internal(e.to_string()))
}

/// The walk of a skin source's drawing.
///
/// # Errors
/// `ref.notFound` for a drawing not in the snapshot; the walk's refusals.
pub(crate) fn skin_walk(src: &SkinSource) -> Result<SkinWalk, CommandError> {
    let c = &src.canvas;
    let d = c.doc.drawing(&c.drawing).ok_or_else(|| not_found(c.drawing.as_str()))?;
    let never = || false;
    let sources = Sources { cache: &c.cache, blobs: c.blobs.as_ref(), selection: None, stop: &never };
    let (items, tags, own, _) = canvas_items(&sources, &c.doc, d, &c.styles, None)?;
    let (items, slots) = slotted(items, tags);
    Ok(SkinWalk { items, tags: own.into_iter().map(|p| p.tag).collect(), slots, rev: *d.rev() })
}

/// The payload of a skin source's parts with their weights, encoded.
///
/// # Errors
/// `internal` when the payload does not encode.
pub(crate) fn skin_encode(
    src: &SkinSource,
    parts: SkinParts,
    weights: tt_render::skin::SkinWeights,
    generation: u64,
) -> Result<Vec<u8>, CommandError> {
    let c = &src.canvas;
    let SkinParts { records, tags, slots, rev, .. } = parts;
    // TTSK 1.1's rigid-fill bit (§18.2): a gradient record whose swatch is not deformable (03 §7.5). With it, the
    // object's tag (§4.6).
    let record_flags = records
        .iter()
        .enumerate()
        .map(|(i, r)| match r {
            tt_render::canvas::Record::Gradient { vertices, .. } => {
                let colour = vertices.first().and_then(|v| slots.get(usize::from(v.slot))).map(|s| s.id.as_str());
                let rigid = colour.is_some_and(|id| !crate::commands::render_skin::swatch_deformable(&c.doc, id));
                u16::from(rigid) | tags.get(i).copied().unwrap_or(0) << 1
            }
            _ => 0,
        })
        .collect();
    let ulid = |id: &Id| id.as_str().split_once('_').map_or(id.as_str(), |(_, u)| u).to_owned();
    let payload = tt_render::skin::SkinPayload {
        generation,
        rev,
        drawing_id: ulid(&c.drawing),
        element_id: ulid(&src.element),
        skeleton_id: ulid(&src.placement.skeleton),
        quality: src.placement.quality_code(),
        stamp: src.stamp,
        bone_count: u32::try_from(src.placement.bone_count()).unwrap_or(u32::MAX),
        bounds: canvas::bounds(&records),
        slots,
        records,
        record_flags,
        weights,
    };
    tt_render::skin::encode_skin(&payload).map_err(|e| CommandError::internal(e.to_string()))
}

/// A skin entry's payload state as the scene answer names it (§19.1): `ready`, `pending`, `cancelled` or `tooLarge`, from the
/// same [`crate::skin_jobs::ensure`] `canvas_skin` answers by, so the two agree; a payload past a frame's work starts
/// its job here (design note 12 §5). The engine generation is the host's: the payload is built with 0, and the host's
/// `canvas_skin` writes its own into the header (§18.1).
fn skin_state(
    cx: &crate::cx::Cx,
    en: &crate::commands::render_list::Entry,
    d: &tt_model::entities::drawing::Drawing,
    s: &crate::commands::render_skin::SkinPlacement,
) -> Result<&'static str, CommandError> {
    let session = cx.session();
    let Some(project) = session.project.as_ref() else { return Ok("pending") };
    let src = SkinSource {
        canvas: CanvasSource {
            doc: project.doc.clone(),
            drawing: d.id().clone(),
            styles: shown_styles(cx)?,
            selection: Vec::new(),
            cache: session.planar.clone(),
            blobs: Some(project.store.blobs.clone()),
        },
        element: en.id.clone(),
        placement: s.clone(),
        stamp: s.stamp(&en.id, d.id(), *d.rev()),
    };
    Ok(match crate::skin_jobs::ensure(&session.jobs, &session.skin_jobs, &src, 0, false)? {
        crate::skin_jobs::State::Ready(_) | crate::skin_jobs::State::Inline(_) => "ready",
        crate::skin_jobs::State::Pending(_) => "pending",
        crate::skin_jobs::State::Cancelled => "cancelled",
        crate::skin_jobs::State::TooLarge(_) => "tooLarge",
    })
}

/// The bone drag preview's reading (design note 13 §11; ruling F-131 item 1), from the document as it stands (the
/// staged one in the preview's dry run): the Camera view `view_id`'s bone overlay (`staging.bones`'s form, §19.6) and
/// bone furniture (`staging.furniture`'s form), each skin entry's `{elementId, skeletonId, stamp}`, and each skinned
/// skeleton's `{id, plane, d}` (§19.2). No skin state is asked, so no skin job starts: the window redraws a skin with
/// these matrices only while its stamp is the payload's it holds.
///
/// # Errors
/// `no.project`; `render.noCamera`; the evaluator's refusals.
pub(crate) fn bone_preview(cx: &crate::cx::Cx, view_id: &str) -> Result<Value, CommandError> {
    bone_preview_kept(cx, view_id).map(|(v, _)| v)
}

/// A skin's outline placement kept for a previewed pose (design note 13 §12; ruling F-145 item 1): the staged document's
/// placement of `element` at outline key `pose`, valid while the element's stamp is still `stamp`.
#[derive(Debug, Clone)]
pub(crate) struct OutlinePreview {
    /// The skin element.
    pub element: String,
    /// The outline key (§19.7), 16 lower-case hexadecimal digits.
    pub pose: String,
    /// The skin's stamp when it was previewed.
    pub stamp: [u8; 8],
    /// The staged placement: the skeleton's plane and the previewed pose's D_i.
    pub placement: crate::commands::render_skin::SkinPlacement,
}

/// The poses a session keeps per element for the window's outline loads during a bone drag (design note 13 §12).
pub(crate) const OUTLINE_PREVIEWS: usize = 8;

/// The selected elements' boxes in output pixels and their union, in selection order (the scene answer's
/// `overlays.selectionBoxes` and `selectionUnion`; a bone drag's preview answers them by this same reading, design note
/// 13 §12).
pub(crate) fn selection_boxes(
    list: &crate::commands::render_list::RenderList,
    selected: &[Id],
) -> (Vec<[f64; 4]>, Option<[f64; 4]>) {
    let boxes: Vec<[f64; 4]> = selected
        .iter()
        .filter_map(|id| list.entries.iter().find(|en| &en.id == id))
        .filter_map(|en| en.pixel_box.map(|b| [b.min_x, b.min_y, b.max_x, b.max_y]))
        .collect();
    let union = boxes.iter().copied().reduce(|u, b| [u[0].min(b[0]), u[1].min(b[1]), u[2].max(b[2]), u[3].max(b[3])]);
    (boxes, union)
}

/// [`bone_preview`]'s answer, with `selectionBoxes`, `selectionUnion` and `outlines` (design note 13 §12), and the
/// selected skins' outline placements for the session to keep: each selected skin entry's outline key at the document's
/// pose, given while box highlighting and Show outline on selection are both on.
///
/// # Errors
/// As [`bone_preview`].
pub(crate) fn bone_preview_kept(
    cx: &crate::cx::Cx,
    view_id: &str,
) -> Result<(Value, Vec<OutlinePreview>), CommandError> {
    use crate::commands::render_list::{self, Overrides, Request};
    let w = cx.ui().shell().view(view_id)?.clone();
    let chain = crate::camera_view::chain(cx, &w)?;
    let doc = cx.document()?;
    let overrides = Overrides::default();
    let req = Request {
        scene: &chain.scene,
        frame: chain.frame,
        camera: None,
        width: chain.width,
        height: chain.height,
        only: None,
        overrides: &overrides,
        never_wait: true,
        effects: crate::commands::anim_display::effects_shown(cx),
        stand: None,
    };
    let mut ev = crate::commands::anim_common::evaluator(doc, "previewing a bone drag");
    let list = render_list::shared(cx, &req, &mut ev)?;
    let mut skins = Vec::new();
    let mut skeletons: Vec<SceneSkeleton> = Vec::new();
    for en in &list.entries {
        let (Some(s), Some(d)) = (&en.skin, en.drawing.as_ref().and_then(|d| doc.drawing(d))) else { continue };
        skins.push(json!({
            "elementId": en.id.as_str(),
            "skeletonId": s.skeleton.as_str(),
            "stamp": stamp_hex(&s.stamp(&en.id, d.id(), *d.rev())),
        }));
        if !skeletons.iter().any(|k| k.id == s.skeleton.as_str()) {
            skeletons.push(SceneSkeleton { id: s.skeleton.as_str().to_owned(), plane: s.to_pixel.0, d: s.d_du() });
        }
    }
    let selected: Vec<Id> = cx.app().selection_list("staging").iter().filter_map(|k| Id::parse(k).ok()).collect();
    let (boxes, union) = selection_boxes(&list, &selected);
    let shown = crate::commands::anim_display::selection_display(cx);
    let mut kept = Vec::new();
    if shown.box_highlighting && shown.outline_on_selection {
        for en in list.entries.iter().filter(|en| selected.contains(&en.id)) {
            let (Some(s), Some(d)) = (&en.skin, en.drawing.as_ref().and_then(|d| doc.drawing(d))) else { continue };
            let stamp = s.stamp(&en.id, d.id(), *d.rev());
            kept.push(OutlinePreview {
                element: en.id.as_str().to_owned(),
                pose: stamp_hex(&s.pose_key(&stamp)),
                stamp,
                placement: s.clone(),
            });
        }
    }
    let outlines: Vec<Value> = kept.iter().map(|k| json!({ "elementId": k.element, "pose": k.pose })).collect();
    let display = crate::commands::anim_display::display(cx);
    let bones = crate::bone_gesture::overlay(cx, &chain, display.envelopes)?;
    let furniture = crate::bone_gesture::furniture(cx, &chain)?;
    Ok((
        json!({
            "documentRev": doc.document_rev(),
            "bones": bones,
            "furniture": furniture,
            "skins": skins,
            "skeletons": skeletons,
            "selectionBoxes": boxes,
            "selectionUnion": union,
            "outlines": outlines,
        }),
        kept,
    ))
}

/// A stamp as the scene answer writes it: 16 lower-case hexadecimal digits, the first byte first (§18.1).
pub(crate) fn stamp_hex(stamp: &[u8; 8]) -> String {
    stamp.iter().map(|b| format!("{b:02x}")).collect()
}

/// One drawing shown in the Drawing view (02 §4.2 layers 3 to 7), back to front.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneEntry {
    /// The drawing id.
    pub drawing_id: String,
    /// Its revision: the canvas loads it when it holds another one.
    pub rev: u64,
    /// `current`, `onion`, `autoLight`, `staticUnder` or `staticOver`.
    pub role: String,
    /// Coverage multiplier, 0-1 (SI-139).
    pub opacity: f32,
    /// A tint replacing the colour, keeping coverage (SI-139); `null` for none.
    pub tint: Option<[u8; 4]>,
    /// Washed out (SI-139: 40 % opacity).
    pub shade: bool,
    /// Outlines only (02 §10.2).
    pub outline: bool,
    /// Camera view: the element this occurrence draws (scene answer form 1.1, `docs/canvas-format.md` §11.3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    /// Camera view: drawing units → camera output pixels, the final renderer's plane matrix (camera-view note §2).
    /// Absent for a skin entry in state `ready` (form 1.9, §19.1): its payload is drawn through its skeleton.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matrix: Option<[f64; 6]>,
    /// Form 1.9 (§19.1): the entry is drawn deformed, from its TTSK payload (§18).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin: Option<SceneSkin>,
    /// Form 1.9 (§19.7; ruling F-126): an outline entry of a ready skin, drawn deformed from its outline payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin_outline: Option<SceneSkinOutline>,
    /// Form 1.11 (§24): drawn only where `draws` says so, for it shapes a clip or its shadow alone is shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub effect_only: bool,
}

/// A ready skin's outline entry (form 1.9, `docs/canvas-format.md` §19.7): its skeleton and its deformed outline's key.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSkinOutline {
    /// The skeleton deforming it (an item of `skeletons`).
    pub skeleton_id: String,
    /// The deformed outline's key: 16 lower-case hexadecimal digits (the payload's stamp and the frame's D_i).
    pub pose: String,
}

/// A skin entry's payload key and state (form 1.9, `docs/canvas-format.md` §19.1).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSkin {
    /// The skeleton deforming it.
    pub skeleton_id: String,
    /// The payload's key: 16 lower-case hexadecimal digits (§18.1).
    pub stamp: String,
    /// `ready` (the payload exists or is built at the ask), `pending` (its job runs) or `cancelled`.
    pub state: String,
}

/// A skeleton with a ready skin entry (form 1.9, §19.1): its plane and the frame's deformation matrices.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSkeleton {
    /// The skeleton element.
    pub id: String,
    /// The skeleton's drawing units → camera output pixels.
    pub plane: [f64; 6],
    /// D_i per bone (05 §13.3 step 1) in the skeleton's drawing units, in its payloads' bone order.
    pub d: Vec<[f64; 6]>,
}

/// The Camera view's camera (scene answer form 1.1, §11.2).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneCamera {
    /// The camera element.
    pub element_id: String,
    /// The output size in pixels, `[width, height]`.
    pub size: [u32; 2],
    /// Camera output pixels → view pixels (the view transform).
    pub camera_to_view: [f64; 6],
}

/// A Top or Side view's mapping (form 1.3; design note 1 §2): plane coordinates (fields, y up; Top (X, −Z), Side (−Z,
/// Y)) → view pixels, and the view pixels per field at zoom 1.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneOrtho {
    /// Plane → view pixels.
    pub plane_to_view: [f64; 6],
    /// View pixels per field at zoom 1 (SI-227).
    pub pixels_per_field: f64,
    /// The view pixels per field the overlay's thinning used (form 1.5, docs/canvas-format.md §14.2).
    pub thinned_at: f64,
}

/// An element seen edge-on in a Top or Side view (form 1.3; 05 line 334).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSegment {
    /// The element.
    pub element_id: String,
    /// The four corners of its drawing's bounds in view pixels (on one line for a cel facing the camera).
    pub outline: [[f64; 2]; 4],
    /// In the staging selection.
    pub selected: bool,
    /// Locked (not pickable, 05 §6.6).
    pub locked: bool,
    /// The current element.
    pub current: bool,
}

/// A camera in a Top or Side view (form 1.3; 05 lines 335, 343; §12.4).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneOrthoCamera {
    /// The camera element.
    pub element_id: String,
    /// The scene's current camera.
    pub current: bool,
    /// In the staging selection.
    pub selected: bool,
    /// Its position in view pixels.
    pub position: [f64; 2],
    /// The ends of the field-of-view wedge's two edges (horizontal FOV in Top, vertical in Side), view pixels.
    pub wedge: [[f64; 2]; 2],
    /// The wedge handles, at the edges' ends: a drag sets the field of view (M6 C6.2a, design note 9; ruling F-3).
    pub handles: [[f64; 2]; 2],
}

/// The selection display options (02 lines 959-961), as `drawAid.selectionDisplay.set` sets them.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSelectionDisplay {
    /// Outline on selection.
    pub outline_on_selection: bool,
    /// Box highlighting.
    pub box_highlighting: bool,
    /// Keep the selection visible.
    pub keep_selection_visible: bool,
}

/// The Camera view's overlays in camera output pixels (scene answer form 1.1, §11.4): never in a render (05 lines
/// 283-284).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneOverlays {
    /// The camera frame, `[0, 0, width, height]`.
    pub camera_frame: [f64; 4],
    /// Each selected element's pivot.
    pub pivots: Vec<[f64; 2]>,
    /// Each selected element's box.
    pub selection_boxes: Vec<[f64; 4]>,
    /// The union of the selection's boxes; `null` without a selection.
    pub selection_union: Option<[f64; 4]>,
    /// Each selected non-current camera's frame on the table plane, four corners (05 line 901).
    pub other_cameras: Vec<[[f64; 2]; 4]>,
    /// 02 lines 959-961.
    pub selection_display: SceneSelectionDisplay,
    /// 02 line 946.
    pub current_on_top: bool,
}

/// The grid settings the canvas draws (02 §10.1).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneGrid {
    /// Shown.
    pub visible: bool,
    /// `normal`, `field12` or `field16`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Over the drawings (layer 8) rather than under them (layer 2).
    pub overlay: bool,
}

/// A view's composition (design note 1 §9; camera-view note §3): what `canvas_scene` answers, the scene answer of
/// `docs/canvas-format.md` §11.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    /// The scene answer's form (§11.2): `"1.1"`.
    pub scene_form: String,
    /// The document revision the scene was built at (C43B-R3S-02, ruling D-48): the canvas lets a gesture's preview
    /// go only when a scene at the revision its commit answered with is resident, never on an answer requested before.
    pub document_rev: u64,
    /// The project's opening (ruling G-47 item 1): a number no other opening in this engine has had, also not of the same
    /// file. Revisions and ids repeat between two openings with other content, so a canvas orders answers by it first.
    /// Written by the window's host beside `buildSeq` (`docs/canvas-format.md` §24.8).
    #[serde(skip)]
    pub opening: u64,
    /// The view (`drawingView`, `cameraView`, or a float of either).
    pub view_id: String,
    /// `drawing` or `camera`.
    pub view_type: String,
    /// The background (02 §10.7), straight-alpha RGBA8.
    pub background: [u8; 4],
    /// The grid (02 §10.1).
    pub grid: SceneGrid,
    /// The drawings shown, back to front.
    pub entries: Vec<SceneEntry>,
    /// Every solid colour id's value in the style the current scene uses, as the final renderer's walk resolves it.
    pub colours: std::collections::BTreeMap<String, [u8; 4]>,
    /// Changes when any palette, style or swatch changes, and when the scene shown uses another style of a palette:
    /// drawings with gradient or texture slots reload on it.
    pub palette_stamp: u64,
    /// The current drawing's pivot in drawing units (02 §7.1.1: shown with the Select tool, draggable); `null` without
    /// a current drawing.
    pub drawing_pivot: Option<[f64; 2]>,
    /// The current drawing's selection (frame-loop note §7.1); `null` when nothing is selected.
    pub selection: Option<SceneSelection>,
    /// Camera view: the scene frame shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<u32>,
    /// Camera view: the camera, `null` without a current camera (SI-147); absent in the Drawing view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<Option<SceneCamera>>,
    /// Camera view: the overlays; absent in the Drawing view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlays: Option<SceneOverlays>,
    /// Form 1.2, both view types: the Contour Editor's overlay while it is the active tool with a current drawing
    /// (§11.8; design note 3 §4); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contours: Option<SceneContours>,
    /// Form 1.2, both view types: the Perspective or Reposition All tool's box while it is active with a current
    /// drawing that has one (§11.9; design note 4 §2); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_box: Option<SceneToolBox>,
    /// Form 1.10, the Drawing and Camera views: the Edit Texture tool's manipulated object while it is the active tool
    /// and the selection holds a gradient- or texture-filled object (§20; design note M7-design-edit-texture §5);
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_mapping: Option<SceneFillMapping>,
    /// Form 1.2, both view types: the Text tool's edit session (§11.10; design note 5 §5); absent without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_edit: Option<SceneTextEdit>,
    /// Form 1.2: every text box of the current drawing while the Text tool is active (§11.10); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_boxes: Option<Vec<SceneTextBox>>,
    /// The current colour (03 §2.4), for the live gesture ink of a canvas that mounts after the colour was chosen
    /// (ruling D-85 item 2: a surface reads its state when it mounts, then follows `colour.current.changed`); absent
    /// without a project or a palette.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_colour: Option<String>,
    /// Form 1.3 (M6 C6.1, design note 1 §3): a Top or Side view's mapping; absent in the other views.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ortho: Option<SceneOrtho>,
    /// Form 1.3: a Top or Side view's elements seen edge-on, back to front; absent in the other views.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<SceneSegment>>,
    /// Form 1.3: a Top or Side view's cameras with their field-of-view wedges; absent in the other views.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cameras: Option<Vec<SceneOrthoCamera>>,
    /// Form 1.3, the three scene views: paths, motion points, frame markers, pivot paths, ghosts, arms and the arrow
    /// keys' nudge (design note 2 §5), in the view's overlay space; absent in the Drawing view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub staging: Option<crate::scene_overlay::StagingOverlay>,
    /// Form 1.9 (§19.1): the Camera view's skeletons with a ready skin entry; absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skeletons: Option<Vec<SceneSkeleton>>,
    /// Form 1.11 (§24), the Camera view: the picture with its effects, back to front; absent when no effect changes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draws: Option<Vec<crate::effect_scene::SceneDraw>>,
    /// Form 1.11 (§24): effects act and the answer cannot hold them; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draws_limit: Option<crate::effect_scene::DrawsLimit>,
    /// Whether the view shows the current element (rulings D-79, D-80): always in the Drawing view; in the Camera view
    /// when the composition would draw it, ink or not (an empty drawing, or one of invisible strokes only, is still
    /// shown). The window's alone: not part of the scene answer.
    #[serde(skip)]
    #[schemars(skip)]
    pub current_shown: bool,
    /// What the particles' places of this answer are made from, for `canvas_particles`. Not part of the scene answer.
    #[serde(skip)]
    #[schemars(skip)]
    pub particles: Option<std::sync::Arc<crate::particle_view::Shown>>,
}

/// The Text tool's edit session for the window (§11.10), drawing units.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneTextEdit {
    /// The drawing of the edited text object (ruling D-85 item 2: a surface that mounts after the session began, such
    /// as the Text panel, reads the session here, then follows the host-only `shell.textEdit` notice).
    pub drawing_id: String,
    /// The edited text object (local id).
    pub text_id: String,
    /// The view the session was opened in (its editor is focused there).
    pub view_id: String,
    /// The highlight's anchor, code points.
    pub anchor: usize,
    /// The caret, code points.
    pub caret_index: usize,
    /// The box: top-left, top-right, bottom-right, bottom-left.
    pub quad: [[f64; 2]; 4],
    /// The caret: its top and bottom.
    pub caret: [[f64; 2]; 2],
    /// The highlight, one quad per line.
    pub highlight: Vec<[[f64; 2]; 4]>,
    /// The width handles: the left and right edges' middles.
    pub handles: [[f64; 2]; 2],
    /// The size of the run at the caret (du): the editor's pre-edit size.
    pub size: f64,
    /// The values the Text panel shows over the highlight or at the caret, `null` where they differ (the
    /// `shell.textEdit` notice's `format`; design note 5 §6).
    pub format: serde_json::Value,
}

/// A text box of the current drawing (§11.10): its corners, as [`SceneTextEdit::quad`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneTextBox {
    /// The text object (local id).
    pub text_id: String,
    /// Its corners.
    pub quad: [[f64; 2]; 4],
}

/// The Perspective and Reposition All tools' box (§11.9), in drawing units.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneToolBox {
    /// `perspective` or `repositionAll`.
    pub tool: String,
    /// `[minX, minY, maxX, maxY]`: what the tool's command maps.
    #[serde(rename = "box")]
    pub bbox: [f64; 4],
    /// The tool's command is refused now (a locked drawing; nothing to reposition): grey handles, no preview.
    pub locked: bool,
    /// Perspective: the `mapping` option its gestures send (the preview takes the same branch); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapping: Option<String>,
}

/// The scene answer's form (`docs/canvas-format.md` §11.2; 1.8: the Record tool's rotation handle, §17; 1.10: the
/// Edit Texture tool's manipulated object, §20; 1.11: the picture with its effects, §24; 1.12: particles in it,
/// §25).
pub const SCENE_FORM: &str = "1.12";

/// The engine-wide counter of scene answers built (form 1.7, §16).
static BUILD_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The next build sequence number: taken on the engine's thread as each answer is built, so the numbers follow the
/// states the answers describe.
pub(crate) fn next_build_seq() -> u64 {
    BUILD_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A stamp of a part of the scene answer (docs/canvas-format.md §13.2): FNV-1a 64 over the part's JSON text, 16 lower-case
/// hexadecimal digits. Equal content gives an equal stamp; the window compares stamps for equality only.
fn stamp(part: &Value) -> String {
    // The part's JSON text hashed as the serialiser writes it (the same bytes as `to_string`, no text built: measured,
    // the stamps were most of an answer's conversion time).
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    // Writing into the hash cannot fail (`Fnv::write` always succeeds), and a `Value` always serialises.
    let _ = serde_json::to_writer(&mut h, part);
    format!("{:016x}", h.0)
}

/// FNV-1a 64 over the bytes written into it.
struct Fnv(u64);

impl std::io::Write for Fnv {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for b in buf {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Form 1.5 (docs/canvas-format.md §14; M6 C6.1c step (a)): a serialised Top or Side answer's geometry from view pixels
/// to plane units (fields, y up) by the inverse of its `ortho.planeToView`, each coordinate rounded to 1e-6 field so a
/// part whose content a pan did not change keeps its stamp (§13). The kernel works in view pixels throughout (its picks,
/// renders and screenshots); only the window's answer is converted. The furniture's sizes stay in view pixels.
pub fn plane_answer(scene: &mut Value) {
    if !matches!(scene.get("viewType").and_then(Value::as_str), Some("top" | "side")) {
        return;
    }
    let Some(m) = scene.pointer("/ortho/planeToView").and_then(Value::as_array).and_then(|a| {
        let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
        <[f64; 6]>::try_from(v).ok()
    }) else {
        return;
    };
    let det = m[0] * m[3] - m[1] * m[2];
    if det == 0.0 || !det.is_finite() {
        return;
    }
    // The inverse of [a, b, c, d, e, f] (x' = a x + c y + e, y' = b x + d y + f).
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    let (e, f) = (-(a * m[4] + c * m[5]), -(b * m[4] + d * m[5]));
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let to_plane = |p: &mut Value| {
        if let (Some(x), Some(y)) = (p.get(0).and_then(Value::as_f64), p.get(1).and_then(Value::as_f64)) {
            *p = json!([round(a * x + c * y + e), round(b * x + d * y + f)]);
        }
    };
    let each = |v: Option<&mut Value>, f: &dyn Fn(&mut Value)| {
        if let Some(Value::Array(list)) = v {
            list.iter_mut().for_each(f);
        }
    };
    each(scene.get_mut("segments"), &|s| each(s.get_mut("outline"), &to_plane));
    each(scene.get_mut("cameras"), &|cam| {
        if let Some(p) = cam.get_mut("position") {
            to_plane(p);
        }
        each(cam.get_mut("wedge"), &to_plane);
        each(cam.get_mut("handles"), &to_plane);
    });
    if let Some(st) = scene.get_mut("staging") {
        each(st.get_mut("paths"), &|p| {
            each(p.get_mut("points"), &to_plane);
            each(p.get_mut("motionPoints"), &|q| {
                if let Some(at) = q.get_mut("at") {
                    to_plane(at);
                }
            });
            if let Some(cur) = p.get_mut("current").filter(|v| v.is_array()) {
                to_plane(cur);
            }
        });
        each(st.get_mut("markers"), &|q| {
            if let Some(at) = q.get_mut("at") {
                to_plane(at);
            }
        });
        each(st.get_mut("pivotPaths"), &|p| each(p.get_mut("points"), &to_plane));
        each(st.get_mut("ghosts"), &|g| each(g.get_mut("points"), &to_plane));
        each(st.get_mut("arms"), &|arm| {
            if let Some(from) = arm.get_mut("from") {
                to_plane(from);
            }
            each(arm.get_mut("to"), &to_plane);
        });
        if let Some(fu) = st.get_mut("furniture").filter(|v| v.is_object()) {
            // The box the kernel hits is axis-aligned in view pixels; through a rotated view it is no axis-aligned box
            // in the plane, so its four corners are sent, in the view box's order (§14.1; C61C-R1S-01): mapped back,
            // they give the kernel's box exactly (two sorted diagonal corners lost the pairing under a rotation).
            if let Some(bx) = fu.get("box").and_then(Value::as_array).cloned() {
                let v: Vec<f64> = bx.iter().filter_map(Value::as_f64).collect();
                if let [x0, y0, x1, y1] = v[..] {
                    let mut corners = vec![json!([x0, y0]), json!([x1, y0]), json!([x1, y1]), json!([x0, y1])];
                    corners.iter_mut().for_each(&to_plane);
                    if let Some(o) = fu.as_object_mut() {
                        o.remove("box");
                        o.insert("corners".to_owned(), Value::Array(corners));
                    }
                }
            }
            each(fu.get_mut("handles"), &|h| {
                if let Some(at) = h.get_mut("at") {
                    to_plane(at);
                }
            });
            if let Some(p) = fu.get_mut("pivot").filter(|v| v.is_array()) {
                to_plane(p);
            }
            if let Some(cen) = fu.pointer_mut("/circle/centre") {
                to_plane(cen);
            }
        }
    }
}

/// Form 1.4 (docs/canvas-format.md §13; M6 C6.1c step (b)): stamps the serialised answer's staging paths and segments,
/// and replaces each part the window holds with the same stamp (`known`: `{paths: {<nodeId>: <stamp>}, segments:
/// <stamp>}`) by a kept item, so an answer carries only what changed. Without `known` every part is sent whole, with its
/// stamp.
pub fn cut_answer(scene: &mut Value, known: Option<&Value>) {
    let held = |part: &str, key: Option<&str>| -> Option<String> {
        let k = known?.get(part)?;
        let v = match key {
            Some(key) => k.get(key)?,
            None => k,
        };
        v.as_str().map(str::to_owned)
    };
    if let Some(paths) = scene.pointer_mut("/staging/paths").and_then(Value::as_array_mut) {
        for p in paths.iter_mut() {
            let s = stamp(p);
            let node = p.get("nodeId").and_then(Value::as_str).map(str::to_owned);
            if node.as_deref().and_then(|n| held("paths", Some(n))).as_deref() == Some(s.as_str()) {
                *p = json!({ "nodeId": node, "kept": s });
            } else if let Some(o) = p.as_object_mut() {
                o.insert("stamp".to_owned(), json!(s));
            }
        }
    }
    if let Some(segments) = scene.get("segments").filter(|v| v.is_array()) {
        let s = stamp(segments);
        if held("segments", None).as_deref() == Some(s.as_str()) {
            scene["segments"] = json!({ "kept": s });
        } else {
            scene["segmentsStamp"] = json!(s);
        }
    }
}

/// The Edit Texture tool's manipulated object (form 1.10, §20; design note M7-design-edit-texture §5): the window draws
/// the handles from `matrix` and never from a formula of its own.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneFillMapping {
    /// The drawing.
    pub drawing_id: String,
    /// The object: a painted zone, a brush stroke or a pencil line (local id).
    pub object_id: String,
    /// `linearGradient`, `radialGradient` or `texture`.
    pub kind: String,
    /// Unit space -> drawing space (`colour.fillMapping.get`'s `matrix`).
    pub matrix: [f64; 6],
    /// The drawing is locked: the manipulator is drawn grey and a handle drag is refused.
    pub locked: bool,
}

/// The Contour Editor's overlay (§11.8), in drawing units.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneContours {
    /// The current drawing.
    pub drawing_id: String,
    /// The drawing is locked: the overlay is drawn grey and no preview is drawn.
    pub locked: bool,
    /// The shown strokes back to front, then their partners.
    pub strokes: Vec<SceneContourStroke>,
}

/// One stroke of the Contour Editor's overlay.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneContourStroke {
    /// Local stroke id.
    pub stroke_id: String,
    /// The stroke's layer, an opaque key: `draw.point.move` moves the anchors at a moved anchor's exact coordinate in
    /// the same layer together with it.
    pub layer: String,
    /// The path is closed (as the contour commands read it).
    pub closed: bool,
    /// Not shown: a same-layer stroke with an anchor at a shown anchor's exact coordinate, which `draw.point.move`
    /// moves with it (the preview reads it; it is not drawn or hit).
    pub partner: bool,
    /// The anchors `[x, y, inX, inY, outX, outY]`, handles as offsets.
    pub anchors: Vec<[f64; 6]>,
    /// The selected anchors' indices, ascending.
    pub selected: Vec<u32>,
}

/// The selection the Drawing view's overlay draws (layer 9; frame-loop note §7.1), in drawing units.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSelection {
    /// Each selected object's bounds, `[minX, minY, maxX, maxY]` (an object's outline in C4.2, SI-141).
    pub objects: Vec<[f64; 4]>,
    /// The selection's bounding box, as `draw.selection.get` answers it; `null` for a point selection alone.
    pub bounds: Option<[f64; 4]>,
    /// The transform pivot: the bounding box's centre (`draw.transform.apply`'s default pivot); `null` with `bounds`.
    pub pivot: Option<[f64; 2]>,
    /// The point selection's anchors (Contour Editor).
    pub points: Vec<[f64; 2]>,
}

fn rgba(text: &str, fallback: [u8; 4]) -> [u8; 4] {
    tt_model::value::Colour::parse(text).map_or(fallback, |c| c.channels())
}

/// The composition of the Drawing view `view_id` from the session (document thread; reads only).
///
/// # Errors
/// `view.notFound` for a view that is not a Drawing view window; `no.project`.
pub(crate) fn scene(s: &crate::session::Session, view_id: &str) -> Result<Scene, CommandError> {
    if view_id != "drawingView" {
        return Err(CommandError::with_details(
            "view.notFound",
            format!("`{view_id}` is not a Drawing view"),
            json!({ "viewId": view_id }),
        ));
    }
    let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
    let doc = &p.doc;
    let aids = &s.ui.drawing().aids;
    let background = if aids.background.use_scene_colour {
        s.app.scene.as_ref().and_then(|sc| doc.scene(sc)).map_or_else(
            || rgba(&aids.background.colour, [240, 240, 240, 255]),
            |sc| rgba(&sc.background_colour().to_string(), [240, 240, 240, 255]),
        )
    } else {
        rgba(&aids.background.colour, [240, 240, 240, 255])
    };
    let mut entries = Vec::new();
    let entry = |id: &Id, role: &str, opacity: f32, tint: Option<[u8; 4]>, shade: bool, outline: bool| {
        doc.drawing(id).map(|d| SceneEntry {
            drawing_id: id.as_str().to_owned(),
            rev: *d.rev(),
            role: role.to_owned(),
            opacity,
            tint,
            shade,
            outline,
            element_id: None,
            matrix: None,
            skin: None,
            skin_outline: None,
            effect_only: false,
        })
    };
    let current = s.app.current_drawing(doc);
    // 02 §10.4: the scene's static light-table entries shown, under or over the current drawing; shade when on.
    let statics: Vec<_> = s
        .app
        .scene
        .as_ref()
        .and_then(|sc| s.timeline.light_tables.get(sc.as_str()))
        .map(|items| items.iter().filter(|i| i.visible).collect())
        .unwrap_or_default();
    for item in statics.iter().filter(|i| i.placement != "over") {
        if let Ok(id) = Id::parse(&item.drawing_id) {
            entries.extend(entry(&id, "staticUnder", 1.0, None, aids.light_table_shade.stat, false));
        }
    }
    // 02 §10.3: the other drawing elements' drawings exposed at the current frame, back to front (the final renderer's
    // order for equal depths: the Timeline's bottom row first), not those hidden in the Exposure Sheet; shade when on.
    if aids.auto_light_table
        && let Some(sc) = s.app.scene.as_ref().and_then(|sc| doc.scene(sc))
    {
        let mut order = Vec::new();
        fn walk(nodes: &[tt_model::entities::scene::TreeNode], out: &mut Vec<Id>) {
            for n in nodes {
                out.push(n.id.clone());
                walk(&n.children, out);
            }
        }
        walk(sc.tree(), &mut order);
        for el in order.iter().rev() {
            if Some(el) == s.app.element.as_ref() {
                continue;
            }
            let hidden = doc.element(el).is_some_and(|e| *e.visible_in_xsheet() == Some(false));
            if hidden {
                continue;
            }
            if let Some(d) = crate::app::AppContext::exposed_drawing(doc, el, s.app.frame) {
                entries.extend(entry(&d, "autoLight", 1.0, None, aids.light_table_shade.auto, false));
            }
        }
    }
    // 02 §10.2: previous and next drawings of the current element, counted in distinct drawings of its exposure order,
    // farther ones first (they are fainter: 50, 30, 15 % with transparency), tinted with colour shading (SI-139).
    let os = &aids.onion_skin;
    if os.enabled
        && let (Some(el), Some(cur)) = (s.app.element.as_ref(), current.as_ref())
    {
        let style = &aids.onion_skin_style;
        // The distinct drawings in exposure order (blanks skipped, repeats of one drawing merged), each with the first
        // frame of its occurrence (frames count from 1, as `AppContext::exposed_drawing`).
        let mut distinct: Vec<Id> = Vec::new();
        let mut starts: Vec<u64> = Vec::new();
        let mut frame = 1u64;
        for (d, count) in doc.element(el).and_then(|e| e.exposure().clone()).unwrap_or_default() {
            if let Some(d) = d
                && distinct.last() != Some(&d)
            {
                distinct.push(d);
                starts.push(frame);
            }
            frame += u64::from(count);
        }
        // The current drawing's place is its occurrence at the current frame: the last occurrence starting at or before
        // it (a drawing exposed again later in the element is a later occurrence, C42B-R1-02); an explicit current
        // drawing not exposed by then takes its first occurrence.
        let now = u64::from(s.app.frame);
        let at = (0..distinct.len())
            .rev()
            .find(|&i| distinct[i] == *cur && starts[i] <= now)
            .or_else(|| distinct.iter().position(|d| d == cur));
        let fade =
            |k: usize| if style.transparency { [0.5f32, 0.3, 0.15].get(k - 1).copied().unwrap_or(0.15) } else { 1.0 };
        let tint = |c: &str| style.colour_shading.then(|| rgba(c, [255, 0, 0, 255]));
        if let Some(i) = at {
            let take = |n: i64| usize::try_from(n.clamp(0, 3)).unwrap_or(0);
            let prev: Vec<(usize, &Id)> =
                (1..=take(os.previous)).filter_map(|k| i.checked_sub(k).map(|j| (k, &distinct[j]))).collect();
            let next: Vec<(usize, &Id)> =
                (1..=take(os.next)).filter_map(|k| distinct.get(i + k).map(|d| (k, d))).collect();
            let mut onion: Vec<(usize, &Id, &str)> =
                prev.iter().map(|(k, d)| (*k, *d, style.previous_colour.as_str())).collect();
            onion.extend(next.iter().map(|(k, d)| (*k, *d, style.next_colour.as_str())));
            onion.sort_by_key(|o| std::cmp::Reverse(o.0));
            for (k, d, colour) in onion {
                if d != cur {
                    entries.extend(entry(d, "onion", fade(k), tint(colour), false, style.outline));
                }
            }
        }
    }
    if let Some(id) = current.as_ref() {
        entries.extend(entry(id, "current", 1.0, None, false, false));
    }
    for item in statics.iter().filter(|i| i.placement == "over") {
        if let Ok(id) = Id::parse(&item.drawing_id) {
            entries.extend(entry(&id, "staticOver", 1.0, None, aids.light_table_shade.stat, false));
        }
    }
    let styles = styles_in(doc, crate::camera_view::shown_scene(&s.app, doc).as_ref());
    let mut colours = colours_of(doc, &styles);
    let palette_stamp = palette_stamp(doc, &styles);
    recovered_colours(doc, &entries, &styles, &mut colours);
    Ok(Scene {
        scene_form: SCENE_FORM.to_owned(),
        document_rev: doc.document_rev(),
        opening: s.project.as_ref().map_or(0, |p| p.generation),
        view_id: view_id.to_owned(),
        view_type: "drawing".to_owned(),
        background,
        grid: SceneGrid { visible: aids.grid.visible, ty: aids.grid.ty.clone(), overlay: aids.grid.overlay },
        entries,
        colours,
        palette_stamp,
        drawing_pivot: current.as_ref().and_then(|id| doc.drawing(id)).map(|d| [d.pivot().x, d.pivot().y]),
        // Filled by [`selection`] with a read-only context (the selection walk needs one).
        selection: None,
        current_shown: true,
        current_colour: crate::commands::draw_stroke::current_colour(&s.app, doc),
        ortho: None,
        segments: None,
        cameras: None,
        staging: None,
        skeletons: None,
        draws: None,
        draws_limit: None,
        particles: None,
        contours: None,
        fill_mapping: None,
        tool_box: None,
        text_edit: None,
        text_boxes: None,
        frame: None,
        camera: None,
        overlays: None,
    })
}

/// What the colours of a picture drawn in `styles` depend on (the scene answer's `paletteStamp`, and part of a skin
/// payload's key): every palette's styles and swatches by their revisions, and the style each palette is drawn in, so
/// another style chosen for the scene, its undo, and a change to a scene with other styles each give another stamp
/// (ruling G-27 item 1). Within 2^53, so it crosses JSON as an exact number.
pub(crate) fn palette_stamp(doc: &Document, styles: &Styles) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for pal in doc.palettes() {
        pal.id().as_str().hash(&mut h);
        styles.get(pal.id()).map(Id::as_str).hash(&mut h);
        for st in pal.styles() {
            st.rev().hash(&mut h);
        }
        for sw in pal.swatches() {
            sw.rev().hash(&mut h);
        }
        (pal.styles().len(), pal.swatches().len()).hash(&mut h);
    }
    h.finish() & ((1 << 53) - 1)
}

/// Every solid colour id's value in `styles`.
fn colours_of(doc: &Document, styles: &Styles) -> std::collections::BTreeMap<String, [u8; 4]> {
    let mut colours = std::collections::BTreeMap::new();
    for pal in doc.palettes() {
        let Some(style) = styles.get(pal.id()) else { continue };
        for sw in pal.swatches() {
            if let Some(tt_model::entities::palette::SwatchValue::Solid(c)) = sw.values().get(style) {
                colours.insert(sw.colour_id().as_str().to_owned(), c.rgba.channels());
            }
        }
    }
    colours
}

/// Entries for the colours no palette defines that the shown drawings' recovery lists hold, as the final renderer
/// draws them (M7 design note 1 §8, `draw_render::recovered`): a solid copy's value in the style `styles` gives its
/// palette, else its first value. A colour without a copy has no entry, and the window draws its solid slots in the
/// fallback grey; a gradient or texture copy is in the drawing's payload.
fn recovered_colours(
    doc: &Document,
    entries: &[SceneEntry],
    styles: &Styles,
    colours: &mut std::collections::BTreeMap<String, [u8; 4]>,
) {
    let mut defined: Option<std::collections::BTreeSet<&str>> = None;
    for e in entries {
        let Some(d) = Id::parse(&e.drawing_id).ok().and_then(|id| doc.drawing(&id)) else { continue };
        for r in d.colour_recovery() {
            let colour = r.colour_id.as_str();
            let defined = defined.get_or_insert_with(|| {
                doc.palettes().flat_map(|p| p.swatches().iter().map(|s| s.colour_id().as_str())).collect()
            });
            if defined.contains(colour) {
                continue;
            }
            let found = crate::commands::draw_render::recovered(doc, d, colour, styles);
            if let Some((_, tt_model::entities::palette::SwatchValue::Solid(c))) = found {
                // Each drawing's own copy under `<drawingId>/<colourId>` (a colour id has no `/`), which the window
                // reads before the shared key, so two drawings holding different copies of one missing colour each
                // draw their own, as the final renderer does (finding SB-07, ruling G-16 item 6;
                // docs/canvas-format.md §21). The shared key keeps the first copy for readers of the colour alone.
                colours.insert(format!("{}/{colour}", e.drawing_id), c.rgba.channels());
                colours.entry(colour.to_owned()).or_insert_with(|| c.rgba.channels());
            }
        }
    }
}

/// The opacity of an unselected occurrence when box highlighting is off (SI-153).
const FADED: f32 = 0.35;
/// The highlight colour of the selection display (SI-153: SI-138's accent colour).
const HIGHLIGHT: [u8; 4] = [32, 128, 255, 255];

/// The Camera view's composition (camera-view note §1-§3): the final renderer's camera walk at the view's frame and
/// the camera's output size, each element with a plane matrix in front of the camera as an occurrence (drawn, or out
/// of the frame: the view shows the table around it), in the walk's order; the selection display's view-only entries
/// (camera-view note §6, CV5); and the overlays.
///
/// # Errors
/// `view.notFound`, `no.project`, `render.noScene`; the evaluator's refusals.
/// Whether the Camera view `view_id` draws the current element's ink (ruling D-79): an occurrence in the current role
/// that is not a highlight outline. The overlays and hit targets of the drawing tools follow the same answer.
///
/// # Errors
/// As [`camera_scene`].
pub(crate) fn camera_shows_current(cx: &crate::cx::Cx, view_id: &str) -> Result<bool, CommandError> {
    Ok(shows_current(&camera_scene(cx, view_id)?))
}

/// Whether a view's composition shows the current element ([`Scene::current_shown`]).
pub(crate) fn shows_current(scene: &Scene) -> bool {
    scene.current_shown
}

pub(crate) fn camera_scene(cx: &crate::cx::Cx, view_id: &str) -> Result<Scene, CommandError> {
    use crate::commands::render_list::{self, Overrides, Request, Verdict};
    let w = cx.ui().shell().view(view_id)?.clone();
    let doc = cx.document()?;
    let scene_id = crate::camera_view::current_scene(cx)?;
    let sc = doc.scene(&scene_id);
    let background =
        sc.map_or([240, 240, 240, 255], |sc| rgba(&sc.background_colour().to_string(), [240, 240, 240, 255]));
    let styles = styles_in(doc, Some(&scene_id));
    let colours = colours_of(doc, &styles);
    let palette_stamp = palette_stamp(doc, &styles);
    let aids = &cx.ui().drawing().aids;
    let shown = crate::commands::anim_display::selection_display(cx);
    let display = SceneSelectionDisplay {
        outline_on_selection: shown.outline_on_selection,
        box_highlighting: shown.box_highlighting,
        keep_selection_visible: shown.keep_selection_visible,
    };
    let mut out = Scene {
        scene_form: SCENE_FORM.to_owned(),
        document_rev: doc.document_rev(),
        opening: cx.project().map_or(0, |p| p.generation),
        view_id: view_id.to_owned(),
        view_type: "camera".to_owned(),
        background,
        grid: SceneGrid { visible: aids.grid.visible, ty: aids.grid.ty.clone(), overlay: aids.grid.overlay },
        entries: Vec::new(),
        colours,
        palette_stamp,
        drawing_pivot: None,
        selection: None,
        contours: None,
        fill_mapping: None,
        tool_box: None,
        text_edit: None,
        text_boxes: None,
        frame: Some(cx.app().frame.max(1)),
        camera: Some(None),
        overlays: None,
        current_shown: false,
        current_colour: crate::commands::draw_stroke::current_colour(cx.app(), doc),
        ortho: None,
        segments: None,
        cameras: None,
        staging: None,
        skeletons: None,
        draws: None,
        draws_limit: None,
        particles: None,
    };
    let chain = match crate::camera_view::chain(cx, &w) {
        Ok(c) => c,
        Err(e) if e.code == "render.noCamera" => {
            let (cw, ch) = crate::commands::render::output_size(doc, None, None, 1.0)?;
            out.overlays = Some(SceneOverlays {
                camera_frame: [0.0, 0.0, f64::from(cw), f64::from(ch)],
                pivots: Vec::new(),
                selection_boxes: Vec::new(),
                selection_union: None,
                other_cameras: Vec::new(),
                selection_display: display,
                current_on_top: aids.current_on_top,
            });
            return Ok(out);
        }
        Err(e) => return Err(e),
    };
    let overrides = Overrides::default();
    let mut req = Request {
        scene: &chain.scene,
        frame: chain.frame,
        camera: None,
        width: chain.width,
        height: chain.height,
        only: None,
        overrides: &overrides,
        never_wait: true,
        effects: crate::commands::anim_display::effects_shown(cx),
        stand: None,
    };
    let mut ev = crate::commands::anim_common::evaluator(doc, "composing the Camera view");
    let mut list = render_list::shared(cx, &req, &mut ev)?;
    let current = cx.app().element.clone();
    // Ruling G-46 item 2: the current element under effects with nothing to draw yet keeps its place among them, so the
    // first stroke on it is held where it will stand. Every other scene's answer is the same list as before.
    let vacant = |en: &render_list::Entry| {
        current.as_ref() == Some(&en.id) && matches!(en.verdict, Verdict::Empty | Verdict::NoDrawing)
    };
    if !list.effects.is_empty() && list.entries.iter().any(vacant) {
        req.stand = current.as_ref();
        list = render_list::shared(cx, &req, &mut ev)?;
    }
    let selected: Vec<Id> = cx.app().selection_list("staging").iter().filter_map(|k| Id::parse(k).ok()).collect();
    // "Selection always visible" (02 §10.7 line 961; ruling D-85 item 1, finding C44B-R2-01): the elements selected in
    // the Timeline or the Exposure Sheet are displayed even if hidden. The Camera view's own staging selection keeps
    // its element displayed too (SI-198: the selection display options already follow it, and an element selected in
    // the view must not vanish from it). A cell selection selects cells, not their element.
    let kept: Vec<Id> = ["timeline", "xsheet", "staging"]
        .iter()
        .flat_map(|c| cx.app().selection_list(c).iter())
        .filter_map(|k| Id::parse(k).ok())
        .collect();
    // The selection display (05 §3.2 lines 319-321, 02 §10.7; camera-view note §6, CV5; SI-153): with box highlighting
    // off the unselected occurrences are faded; with outline on selection (which needs box highlighting) each selected
    // occurrence is drawn again as outlines in the highlight colour, on top, even where hidden; with selection always
    // visible a selected element hidden in the scene is shown. These entries are the view's alone: a render never has
    // them (CV4).
    let fade = !display.box_highlighting;
    let outlines = display.box_highlighting && display.outline_on_selection;
    let mut outlined = Vec::new();
    let mut skeletons: Vec<SceneSkeleton> = Vec::new();
    // The current element is shown when the composition places it and would draw its ink (rulings D-79, D-80): the
    // verdicts drawn and out of frame, a hidden element kept visible by its selection, and also an exposed drawing with
    // nothing visible yet or no drawing at the frame (round 1 live probe l3b 7: a new text box in an empty drawing), and
    // what shapes a clip or only casts a shadow (M7 design note 5 §7.5: a mask is drawn on in this view, its way shown).
    out.current_shown = list.entries.iter().any(|en| {
        current.as_ref() == Some(&en.id)
            && en.to_pixel.is_some()
            && (matches!(
                en.verdict,
                Verdict::Drawn
                    | Verdict::OutOfFrame
                    | Verdict::Empty
                    | Verdict::NoDrawing
                    | Verdict::Mask
                    | Verdict::ShadowOnly
            ) || (en.verdict == Verdict::Hidden && kept.contains(&en.id) && display.keep_selection_visible))
    });
    // Form 1.11 (§24): what a clip's mask holds and what only casts a shadow is an entry too, drawn where `draws` says.
    let used = list.shown.as_ref().map(crate::effect_scene::Shown::used).unwrap_or_default();
    let mut places = std::collections::BTreeMap::new();
    for (at, en) in list.entries.iter().enumerate() {
        let (Some(m), Some(d)) = (en.to_pixel, en.drawing.as_ref().and_then(|d| doc.drawing(d))) else { continue };
        let is_selected = selected.contains(&en.id);
        let shown = matches!(en.verdict, Verdict::Drawn | Verdict::OutOfFrame)
            || (en.verdict == Verdict::Hidden && kept.contains(&en.id) && display.keep_selection_visible);
        if is_selected && outlines && (shown || en.verdict == Verdict::Hidden) {
            outlined.push((d, en, m));
        }
        if !shown && !used.contains(&at) {
            continue;
        }
        places.insert(at, out.entries.len());
        out.entries.push(SceneEntry {
            drawing_id: d.id().as_str().to_owned(),
            rev: *d.rev(),
            role: if current.as_ref() == Some(&en.id) { "current" } else { "staticUnder" }.to_owned(),
            opacity: if fade && !is_selected { FADED } else { 1.0 },
            tint: None,
            shade: false,
            outline: false,
            element_id: Some(en.id.as_str().to_owned()),
            matrix: Some(m.0),
            skin: None,
            skin_outline: None,
            effect_only: false,
        });
        // Form 1.9 (§19.1; design note 13 §1.1): a skin entry names its payload's key and state; a ready one is drawn
        // through its skeleton, a pending, cancelled or too large one undeformed through its own `matrix`. Every skin
        // entry keeps its `matrix` (F-127 item 6), so a payload the window cannot load is drawn undeformed.
        if let Some(s) = &en.skin {
            let state = skin_state(cx, en, d, s)?;
            if state == "ready" && !skeletons.iter().any(|k: &SceneSkeleton| k.id == s.skeleton.as_str()) {
                skeletons.push(SceneSkeleton { id: s.skeleton.as_str().to_owned(), plane: s.to_pixel.0, d: s.d_du() });
            }
            if let Some(last) = out.entries.last_mut() {
                last.skin = Some(SceneSkin {
                    skeleton_id: s.skeleton.as_str().to_owned(),
                    stamp: stamp_hex(&s.stamp(&en.id, d.id(), *d.rev())),
                    state: state.to_owned(),
                });
            }
        }
    }
    if let Some(tree) = &list.shown {
        let mut tree = std::borrow::Cow::Borrowed(tree);
        if aids.current_on_top {
            let is_current = |at: usize| list.entries.get(at).is_some_and(|en| current.as_ref() == Some(&en.id));
            crate::effect_scene::bring_forward(&mut tree.to_mut().draws, &is_current);
        }
        let opacity = |effect: &Id| if fade && !selected.contains(effect) { FADED } else { 1.0 };
        let mut particles = crate::particle_view::Writer::new(doc, &list.view, (&styles, palette_stamp), &opacity);
        match crate::effect_scene::draws(&list, &tree, &places, &mut particles) {
            Ok((draws, plain)) => {
                out.particles = particles.shown();
                for (at, e) in out.entries.iter_mut().enumerate() {
                    e.effect_only = !plain.contains(&at);
                }
                out.draws = Some(draws);
            }
            Err(limit) => {
                for (at, e) in &places {
                    let shown = list
                        .entries
                        .get(*at)
                        .is_some_and(|en| matches!(en.verdict, Verdict::Drawn | Verdict::OutOfFrame | Verdict::Hidden));
                    if let Some(e) = out.entries.get_mut(*e) {
                        e.effect_only = !shown;
                    }
                }
                out.draws_limit = Some(limit);
            }
        }
    }
    for (d, en, m) in outlined {
        // §19.7 (F-126): a ready skin's outline is drawn deformed, through its skeleton (listed for it).
        let mut skin_outline = None;
        if let Some(s) = &en.skin
            && skin_state(cx, en, d, s)? == "ready"
        {
            if !skeletons.iter().any(|k: &SceneSkeleton| k.id == s.skeleton.as_str()) {
                skeletons.push(SceneSkeleton { id: s.skeleton.as_str().to_owned(), plane: s.to_pixel.0, d: s.d_du() });
            }
            skin_outline = Some(SceneSkinOutline {
                skeleton_id: s.skeleton.as_str().to_owned(),
                pose: stamp_hex(&s.pose_key(&s.stamp(&en.id, d.id(), *d.rev()))),
            });
        }
        out.entries.push(SceneEntry {
            drawing_id: d.id().as_str().to_owned(),
            rev: *d.rev(),
            role: if current.as_ref() == Some(&en.id) { "current" } else { "staticUnder" }.to_owned(),
            opacity: 1.0,
            tint: Some(HIGHLIGHT),
            shade: false,
            outline: true,
            element_id: Some(en.id.as_str().to_owned()),
            matrix: Some(m.0),
            skin: None,
            skin_outline,
            effect_only: false,
        });
    }
    if !skeletons.is_empty() {
        out.skeletons = Some(std::mem::take(&mut skeletons));
    }
    // The overlays: the selected elements' boxes and pivots, and the selected non-current cameras' frames.
    let (boxes, union) = selection_boxes(&list, &selected);
    let mut pivots = Vec::new();
    let mut cameras = Vec::new();
    for id in &selected {
        if let Some(en) = list.entries.iter().find(|en| &en.id == id) {
            let pivot = doc
                .element(id)
                .and_then(|e| e.transform().as_ref().and_then(|t| t.rotation_pivot.as_ref()).map(|p| (p.x, p.y)))
                .unwrap_or((0.0, 0.0));
            if let Some(q) = crate::camera_view::scene_to_output(&chain, en.world.apply([pivot.0, pivot.1, 0.0])) {
                pivots.push([q.x, q.y]);
            }
        } else if id != &chain.camera
            && doc.element(id).is_some_and(|e| *e.element_type() == tt_model::entities::element::ElementType::Camera)
        {
            let cam = ev.camera(id, f64::from(chain.frame)).map_err(crate::commands::anim_common::eval_error)?;
            if let Some(corners) = cam.frame_corners_at_z0() {
                let projected: Vec<_> =
                    corners.iter().filter_map(|c| crate::camera_view::scene_to_output(&chain, *c)).collect();
                if let [a, b, c, d] = projected.as_slice() {
                    cameras.push([[a.x, a.y], [b.x, b.y], [c.x, c.y], [d.x, d.y]]);
                }
            }
        }
    }
    out.overlays = Some(SceneOverlays {
        camera_frame: [0.0, 0.0, f64::from(chain.width), f64::from(chain.height)],
        pivots,
        selection_boxes: boxes,
        selection_union: union,
        other_cameras: cameras,
        selection_display: display,
        current_on_top: aids.current_on_top,
    });
    out.frame = Some(chain.frame);
    out.camera = Some(Some(SceneCamera {
        element_id: chain.camera.as_str().to_owned(),
        size: [chain.width, chain.height],
        camera_to_view: chain.output_to_view,
    }));
    // Form 1.3: the display options' overlays (design note 2 §5), in camera output pixels, and the scene tool's
    // furniture in view pixels (design note 2 §4), from the boxes the view shows.
    let shown = crate::scene_gesture::furniture_boxes(cx, &chain, &list);
    let mapping = crate::scene_mapping::SceneMapping::Camera(Box::new(chain));
    let mut staging = crate::scene_overlay::build(cx, &mapping, [w.size.width, w.size.height])?;
    staging.furniture = crate::scene_gesture::furniture(cx, &mapping, &shown)?;
    // Form 1.9 (§19.6): with a bone tool, the selected bone's handles are the furniture.
    if let crate::scene_mapping::SceneMapping::Camera(chain) = &mapping
        && let Some(f) = crate::bone_gesture::furniture(cx, chain)?
    {
        staging.furniture = Some(f);
    }
    // Form 1.11 (§24.7): the current Drop Shadow's handles take the selection's furniture's place.
    if let crate::scene_mapping::SceneMapping::Camera(chain) = &mapping
        && cx.ui().shell().scene_family
    {
        let tool = crate::scene_gesture::acting_tool(&cx.ui().shell().scene_tool, crate::gesture::Mods::default());
        staging.shadow = crate::shadow_gesture::shown(cx, chain, &list, tool)?.map(|s| s.answer());
        if staging.shadow.is_some() {
            staging.furniture = None;
        }
    }
    // Form 1.12 (§25.8): what a held move of the selected nodes carries along.
    let drawn = out.entries.iter().filter_map(|e| e.element_id.as_deref()).collect();
    staging.carried = crate::scene_overlay::carried(cx, &mapping, &drawn)?;
    out.staging = Some(staging);
    recovered_colours(doc, &out.entries, &styles, &mut out.colours);
    Ok(out)
}

/// A Top or Side view's composition (form 1.3; 05 §3.3-§3.4; design note 1 §3): every element of the scene with a
/// drawing seen edge-on (its drawing bounds' four corners through its world matrix, projected to the view's plane),
/// back to front as the final renderer orders them; the cameras with their field-of-view wedges; the display options'
/// overlays. No drawing geometry is loaded (`entries` is empty).
///
/// # Errors
/// `no.project`; `render.noScene`; the evaluator's refusals.
pub(crate) fn ortho_scene(cx: &crate::cx::Cx, view_id: &str) -> Result<Scene, CommandError> {
    let (mut out, o) = ortho_composition(cx, view_id)?;
    let boxes = ortho_boxes(&out);
    let size = cx.ui().shell().view(view_id)?.size;
    let mapping = crate::scene_mapping::SceneMapping::Ortho(o);
    let mut staging = crate::scene_overlay::build(cx, &mapping, [size.width, size.height])?;
    staging.furniture = crate::scene_gesture::furniture(cx, &mapping, &boxes)?;
    out.staging = Some(staging);
    Ok(out)
}

/// A Top or Side answer's composition (background, segments, cameras) without the staging overlays, and its mapping:
/// what a press picks in (the furniture's boxes, the wedge handles).
///
/// # Errors
/// As [`ortho_scene`].
pub(crate) fn ortho_composition(
    cx: &crate::cx::Cx,
    view_id: &str,
) -> Result<(Scene, crate::ortho_view::Ortho), CommandError> {
    use crate::commands::render_list::{self, DU_PER_FIELD, Overrides, Request, Verdict};
    let w = cx.ui().shell().view(view_id)?.clone();
    let o = crate::ortho_view::ortho(cx, &w)?;
    let doc = cx.document()?;
    let sc = doc.scene(&o.scene);
    let background =
        sc.map_or([240, 240, 240, 255], |sc| rgba(&sc.background_colour().to_string(), [240, 240, 240, 255]));
    let aids = &cx.ui().drawing().aids;
    let mut out = Scene {
        scene_form: SCENE_FORM.to_owned(),
        document_rev: doc.document_rev(),
        opening: cx.project().map_or(0, |p| p.generation),
        view_id: view_id.to_owned(),
        view_type: w.ty.as_str().to_owned(),
        background,
        grid: SceneGrid { visible: false, ty: aids.grid.ty.clone(), overlay: false },
        entries: Vec::new(),
        colours: std::collections::BTreeMap::new(),
        palette_stamp: 0,
        drawing_pivot: None,
        selection: None,
        frame: Some(o.frame),
        camera: None,
        overlays: None,
        contours: None,
        fill_mapping: None,
        tool_box: None,
        text_edit: None,
        text_boxes: None,
        current_shown: false,
        current_colour: None,
        ortho: Some(SceneOrtho { plane_to_view: o.plane_to_view, pixels_per_field: o.ppf, thinned_at: o.thinned_at() }),
        segments: Some(Vec::new()),
        cameras: Some(Vec::new()),
        staging: None,
        skeletons: None,
        draws: None,
        draws_limit: None,
        particles: None,
    };
    let selected: Vec<Id> = cx.app().selection_list("staging").iter().filter_map(|k| Id::parse(k).ok()).collect();
    let kept: Vec<Id> = ["timeline", "xsheet", "staging"]
        .iter()
        .flat_map(|c| cx.app().selection_list(c).iter())
        .filter_map(|k| Id::parse(k).ok())
        .collect();
    let keep_visible = crate::commands::anim_display::selection_display(cx).keep_selection_visible;
    let current = cx.app().element.clone();
    let camera = sc.and_then(|s| s.current_camera_id().clone());
    let mut ev = crate::commands::anim_common::evaluator(doc, "composing the Top or Side view");
    if camera.is_some() {
        let (width, height) = crate::commands::render::output_size(doc, None, None, 1.0)?;
        let overrides = Overrides::default();
        let req = Request {
            scene: &o.scene,
            frame: o.frame,
            camera: None,
            width,
            height,
            only: None,
            overrides: &overrides,
            never_wait: true,
            effects: crate::commands::anim_display::effects_shown(cx),
            stand: None,
        };
        let list = render_list::shared(cx, &req, &mut ev)?;
        let segments = out.segments.get_or_insert_with(Vec::new);
        for en in &list.entries {
            let shown = matches!(en.verdict, Verdict::Drawn | Verdict::OutOfFrame | Verdict::BehindCamera)
                || (en.verdict == Verdict::Hidden && keep_visible && kept.contains(&en.id));
            let Some(b) = en.bounds.filter(|_| shown) else { continue };
            let corner = |x: f64, y: f64| {
                let p = o.scene_to_view(en.world.apply([x / DU_PER_FIELD, y / DU_PER_FIELD, 0.0]));
                [p.x, p.y]
            };
            segments.push(SceneSegment {
                element_id: en.id.as_str().to_owned(),
                outline: [
                    corner(b.min_x, b.min_y),
                    corner(b.max_x, b.min_y),
                    corner(b.max_x, b.max_y),
                    corner(b.min_x, b.max_y),
                ],
                selected: selected.contains(&en.id),
                locked: doc.element(&en.id).is_some_and(|e| *e.locked()),
                current: current.as_ref() == Some(&en.id),
            });
        }
    }
    // The cameras and their wedges (05 lines 335, 343): the edges at twice the camera's distance to the table plane.
    if let Some(s) = sc {
        let cams: Vec<Id> = doc
            .tree_order(s)
            .into_iter()
            .filter(|e| {
                doc.element(e).is_some_and(|x| *x.element_type() == tt_model::entities::element::ElementType::Camera)
            })
            .collect();
        let (width, height) = crate::commands::render::output_size(doc, None, None, 1.0)?;
        let cameras = out.cameras.get_or_insert_with(Vec::new);
        for id in cams {
            let v = ev.camera(&id, f64::from(o.frame)).map_err(crate::commands::anim_common::eval_error)?;
            let half_h = (v.fov / 2.0).to_radians();
            let half = if w.ty == crate::shell::ViewType::Side {
                (half_h.tan() * f64::from(height) / f64::from(width.max(1))).atan()
            } else {
                half_h
            };
            let reach = (2.0 * v.position[2].abs()).max(1.0);
            let (sin, cos) = half.sin_cos();
            let p = v.position;
            let (a, b) = if w.ty == crate::shell::ViewType::Side {
                ([p[0], p[1] + reach * sin, p[2] - reach * cos], [p[0], p[1] - reach * sin, p[2] - reach * cos])
            } else {
                ([p[0] - reach * sin, p[1], p[2] - reach * cos], [p[0] + reach * sin, p[1], p[2] - reach * cos])
            };
            let at = |q: [f64; 3]| {
                let v = o.scene_to_view(q);
                [v.x, v.y]
            };
            cameras.push(SceneOrthoCamera {
                element_id: id.as_str().to_owned(),
                current: camera.as_ref() == Some(&id),
                selected: selected.contains(&id),
                position: at(p),
                wedge: [at(a), at(b)],
                handles: [at(a), at(b)],
            });
        }
    }
    Ok((out, o))
}

/// The view-pixel boxes of a Top or Side composition's segments and cameras (what the furniture surrounds).
pub(crate) fn ortho_boxes(scene: &Scene) -> Vec<(Id, [f64; 4])> {
    let mut boxes: Vec<(Id, [f64; 4])> = Vec::new();
    for s in scene.segments.iter().flatten() {
        let Ok(id) = Id::parse(&s.element_id) else { continue };
        let xs = s.outline.map(|q| q[0]);
        let ys = s.outline.map(|q| q[1]);
        let lo = |v: [f64; 4]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = |v: [f64; 4]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        boxes.push((id, [lo(xs), lo(ys), hi(xs), hi(ys)]));
    }
    for c in scene.cameras.iter().flatten() {
        let Ok(id) = Id::parse(&c.element_id) else { continue };
        let r = crate::scene_pick::CAMERA_PX;
        boxes.push((id, [c.position[0] - r, c.position[1] - r, c.position[0] + r, c.position[1] + r]));
    }
    boxes
}

/// The current drawing's selection for the scene (frame-loop note §7.1): `draw.selection.get`'s geometry.
///
/// # Errors
/// The selection walk's work-budget refusal.
pub(crate) fn selection(cx: &crate::cx::Cx) -> Result<Option<SceneSelection>, CommandError> {
    let Ok(doc) = cx.document() else { return Ok(None) };
    let Some(id) = cx.app().current_drawing(doc) else { return Ok(None) };
    let Some(d) = doc.drawing(&id) else { return Ok(None) };
    // A state read never waits for the font list (ruling E-43): no selection geometry of a drawing with text until it
    // is read (the window reads again then).
    if crate::fonts_gate::drawing_has_text(d) && crate::fonts_gate::now().is_none() {
        return Ok(None);
    }
    let g = crate::commands::draw_select::selection_geometry(cx, d)?;
    Ok(g.map(|g| SceneSelection {
        pivot: g.bounds.map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]),
        objects: g.objects,
        bounds: g.bounds,
        points: g.points,
    }))
}

/// The headless picture of a Top or Side view (M6 C6.1, design note 1 §3): what the composition shows, drawn by the
/// final software rasteriser at `scale` times the view's pixels, offset by `origin` (a capture's region): each element
/// seen edge-on as a line, each camera as its symbol and field-of-view wedge. No selection highlight and no overlay: a
/// render shows the composition only (CV4; overlays are the interactive renderer's, 05 lines 283-284).
#[must_use]
pub(crate) fn ortho_items(scene: &Scene, scale: f64, origin: (f64, f64)) -> Vec<tt_render::Item> {
    use tt_render::{El, Item, Paint};
    let at = |q: [f64; 2]| ((q[0] - origin.0) * scale, (q[1] - origin.1) * scale);
    let mut items = Vec::new();
    for s in scene.segments.iter().flatten() {
        let mut path = Vec::with_capacity(5);
        for (i, q) in s.outline.iter().enumerate() {
            let (x, y) = at(*q);
            path.push(if i == 0 { El::MoveTo(x, y) } else { El::LineTo(x, y) });
        }
        path.push(El::Close);
        items.push(Item::Stroke { path, width: 1.5 * scale, paint: Paint::Solid([64, 64, 64, 255]) });
    }
    for c in scene.cameras.iter().flatten() {
        let (px, py) = at(c.position);
        for e in &c.wedge {
            let (x, y) = at(*e);
            items.push(Item::Stroke {
                path: vec![El::MoveTo(px, py), El::LineTo(x, y)],
                width: scale,
                paint: Paint::Solid([128, 128, 128, 255]),
            });
        }
        let r = 5.0 * scale;
        items.push(Item::Fill {
            path: vec![
                El::MoveTo(px - r, py - r),
                El::LineTo(px + r, py - r),
                El::LineTo(px + r, py + r),
                El::LineTo(px - r, py + r),
                El::Close,
            ],
            rule: tt_render::Rule::NonZero,
            paint: Paint::Solid([64, 64, 64, 255]),
        });
    }
    items
}
