//! Derived properties for `doc.object.get {include: ["derived"]}` (10 §2.7, AG-04; C1.1 handoff gap 3).
//!
//! Each property is computed from the persisted data with the name and shape the type schema declares (`x-derived`).
//! Properties whose inputs belong to later milestones are not invented: they are left out and named, with their
//! owner, in a `doc.derivedUnavailable` warning (ADR-0013 §9).

use std::sync::Arc;

use serde_json::{Map, Value, json};
use tt_model::document::Document;
use tt_model::entities::drawing::{Drawing, DrawingNode};
use tt_model::entities::scene::TreeNode;
use tt_model::{Id, ObjectType};
use tt_registry::CommandError;

/// Derived properties not computed yet, with their owners.
pub(crate) fn unavailable(ty: ObjectType) -> &'static [(&'static str, &'static str)] {
    match ty {
        ObjectType::Project => &[
            ("sceneStartFrames", "M9 (storyline timing)"),
            ("globalLength", "M9 (storyline timing)"),
            (
                "thumbnail",
                "M9 C9.2 (the package's representative frame, saved with the project and shown by the scene manager; M5 ruling E-68)",
            ),
        ],
        ObjectType::Scene => &[("paddedLength", "M9 (storyline timing)")],
        ObjectType::Element => &[("effectiveMarkerColour", "M4 C4.1 (preferences)")],
        ObjectType::Asset => &[
            ("info", "M8 C8.3 (image and movie media; a sound's info comes once its file has been read)"),
            ("refs", "M1 C1.3"),
            ("status", "M1 C1.3"),
        ],
        ObjectType::SoundPlacement => &[("naturalEndFrame", "M8 (a placement whose span has no natural end)")],
        ObjectType::MediaSequence => &[("sourceLength", "M10"), ("missing", "M10")],
        ObjectType::LibraryItem => &[("broken", "M9")],
        _ => &[],
    }
}

fn find_in_tree<'a>(
    nodes: &'a [TreeNode],
    id: &Id,
    parent: Option<&'a Id>,
    depth: usize,
) -> Option<(Option<&'a Id>, &'a TreeNode, usize)> {
    for n in nodes {
        if &n.id == id {
            return Some((parent, n, depth));
        }
        if let Some(found) = find_in_tree(&n.children, id, Some(&n.id), depth + 1) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn ancestors_hidden(doc: &Document, nodes: &[TreeNode], id: &Id) -> bool {
    fn path<'a>(nodes: &'a [TreeNode], id: &Id, acc: &mut Vec<&'a Id>) -> bool {
        for n in nodes {
            if &n.id == id {
                return true;
            }
            acc.push(&n.id);
            if path(&n.children, id, acc) {
                return true;
            }
            acc.pop();
        }
        false
    }
    let mut acc = Vec::new();
    path(nodes, id, &mut acc);
    acc.iter().any(|a| doc.element(a).is_some_and(|e| !*e.visible_in_scene()))
}

fn node_has_content(nodes: &[DrawingNode]) -> bool {
    nodes.iter().any(|n| {
        n.strokes().as_ref().is_some_and(|s| !s.is_empty())
            || matches!(
                n.kind(),
                tt_model::entities::drawing::NodeKind::Text | tt_model::entities::drawing::NodeKind::Bitmap
            )
            || n.children().as_deref().is_some_and(node_has_content)
    })
}

/// Frame ranges where an element exposes a drawing.
fn ranges(doc: &Document, element: &Id, drawing: &Id) -> Vec<Value> {
    let Some(runs) = doc.element(element).and_then(|e| e.exposure().clone()) else { return Vec::new() };
    let mut out = Vec::new();
    let mut at: u64 = 1;
    for (d, count) in runs {
        let end = at + u64::from(count) - 1;
        if d.as_ref() == Some(drawing) {
            match out.last_mut() {
                Some(Value::Object(m)) if m.get("to").and_then(Value::as_u64) == Some(at - 1) => {
                    m.insert("to".into(), json!(end));
                }
                _ => out.push(json!({ "from": at, "to": end })),
            }
        }
        at = end + 1;
    }
    out
}

/// Adds the computable derived properties of an object to its JSON; returns the names left out with their owners.
/// `sounds` is the session's format of each sound asset read so far (10 §4.16 `info`, never stored).
pub(crate) fn add(
    doc: &Document,
    ty: ObjectType,
    key: &str,
    obj: &mut Map<String, Value>,
    cache: &crate::planar::SharedCache,
    sounds: &std::collections::BTreeMap<String, crate::audio::AssetInfo>,
) -> Vec<(&'static str, &'static str)> {
    match ty {
        ObjectType::Asset => {
            if let Some(i) = sounds.get(key) {
                obj.insert(
                    "info".into(),
                    json!({
                        "durationSeconds": i.duration, "sampleRate": i.sample_rate, "channels": i.channels,
                        "bitDepth": i.bit_depth, "width": null, "height": null, "frameCount": null, "fps": null,
                    }),
                );
            }
        }
        ObjectType::SoundPlacement => {
            let span = crate::commands::sound_model::span_of(&Value::Object(obj.clone()));
            if let Some(end) = span.natural_end(*doc.project().frame_rate()) {
                obj.insert("naturalEndFrame".into(), json!(end));
            }
        }
        ObjectType::Scene => {
            if let Some(s) = Id::parse(key).ok().and_then(|id| doc.scene(&id)) {
                obj.insert("length".into(), json!(doc.scene_length(s).max(1)));
            }
        }
        ObjectType::Element => {
            let Ok(id) = Id::parse(key) else { return unavailable(ty).to_vec() };
            let Some(el) = doc.element(&id) else { return unavailable(ty).to_vec() };
            if let Some(scene) = doc.scene_of(&id).and_then(|s| doc.scene(s)) {
                if let Some((parent, node, depth)) = find_in_tree(scene.tree(), &id, None, 0) {
                    obj.insert("parentId".into(), json!(parent.map(Id::as_str)));
                    obj.insert(
                        "childIds".into(),
                        json!(node.children.iter().map(|c| c.id.as_str()).collect::<Vec<_>>()),
                    );
                    obj.insert("depth".into(), json!(depth));
                }
                let order = doc.tree_order(scene);
                if let Some(i) = order.iter().position(|x| x == &id) {
                    obj.insert("timelineIndex".into(), json!(i));
                }
                obj.insert("xsheetIndex".into(), json!(scene.column_order().iter().position(|x| x == &id)));
                obj.insert("hiddenByParent".into(), json!(ancestors_hidden(doc, scene.tree(), &id)));
            }
            let bank = el.drawing_bank_id().clone();
            let users: Vec<&Id> = bank.as_ref().map(|b| doc.bank_users(b).iter().collect()).unwrap_or_default();
            let shared = users.len() > 1;
            obj.insert("cloneGroupId".into(), json!(if shared { bank.as_ref().map(Id::as_str) } else { None }));
            obj.insert(
                "cloneIds".into(),
                json!(users.iter().filter(|u| **u != &id).map(|u| u.as_str()).collect::<Vec<_>>()),
            );
            obj.insert(
                "drawingCount".into(),
                json!(bank.as_ref().and_then(|b| doc.bank(b)).map_or(0, |b| b.drawings().ids().len())),
            );
        }
        ObjectType::DrawingBank => {
            if let Ok(id) = Id::parse(key) {
                obj.insert("elementIds".into(), json!(doc.bank_users(&id).iter().map(Id::as_str).collect::<Vec<_>>()));
            }
        }
        ObjectType::Drawing => {
            if let Some(d) = Id::parse(key).ok().and_then(|id| doc.drawing(&id)) {
                let usage: Vec<Value> = doc
                    .bank_of(d.id())
                    .map(|b| doc.bank_users(b).to_vec())
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|e| {
                        let r = ranges(doc, e, d.id());
                        (!r.is_empty()).then(|| json!({ "elementId": e.as_str(), "ranges": r }))
                    })
                    .collect();
                obj.insert("usage".into(), Value::Array(usage));
                obj.insert("isEmpty".into(), json!(!node_has_content(d.nodes())));
                // 10 §4.8: the zones of every layer (IDs transient, ID-03), from the planar map (M2 C2.2).
                if let Ok(layers) = crate::planar::drawing_zones(cache, d) {
                    let zones: Vec<Value> = layers
                        .iter()
                        .flat_map(|lz| {
                            lz.map.zones.iter().enumerate().map(move |(z, zone)| {
                                let fill = lz.fills.get(z).cloned().flatten();
                                json!({
                                    "zoneId": zone.id, "layerId": lz.layer.id,
                                    "colourId": fill.as_ref().and_then(|f| f.colour_id.clone()),
                                    "matrix": fill.as_ref().and_then(|f| f.matrix),
                                    "bounds": zone.bounds.to_json(), "area": zone.area,
                                    "boundingStrokeIds": zone.boundary,
                                })
                            })
                        })
                        .collect();
                    obj.insert("zones".into(), Value::Array(zones));
                }
            }
        }
        ObjectType::ParticleBlock => {
            if let Some(loc) = doc.locate(key)
                && let Some(el) = loc.parent.as_deref().and_then(|p| Id::parse(p).ok()).and_then(|p| doc.element(&p))
                && let Some(i) = el.blocks().iter().flatten().position(|b| b.id().as_str() == key)
            {
                obj.insert("index".into(), json!(i));
            }
        }
        ObjectType::Library => {
            obj.insert("readOnly".into(), json!(false));
            obj.insert("writeAccessHeldBy".into(), Value::Null);
            obj.insert("location".into(), Value::Null);
        }
        _ => {}
    }
    unavailable(ty).iter().filter(|(name, _)| !obj.contains_key(*name)).copied().collect()
}

/// Why a drawing's derived `thumbnail` is left out of an answer (named in `doc.derivedUnavailable`).
pub(crate) const THUMBNAIL_UNCOMMITTED: &str = "the drawing has changes this call has not committed";

/// A drawing's derived `thumbnail` (10 line 493: a blob, `xsheet.exposures.get`'s 64 pixels): the blob naming the
/// derived-cache entry of the drawing at its revision ([`crate::thumbnails::entry_name`]), rendered on the document
/// thread when the thumbnails' cache does not hold it (synchronous, 04 §17.1 item 9) and kept there. Only a committed
/// drawing has one: revisions are stamped at commit (REV-01), so a drawing this call changed still carries the
/// revision of other content; it answers `Ok(None)` and the caller names it.
///
/// # Errors
/// The render's errors (`render.failed`, `limit.exceeded`).
pub(crate) fn thumbnail(cx: &crate::cx::Cx, doc: &Document, id: &Id) -> Result<Option<Value>, CommandError> {
    let Some(d) = doc.drawing(id) else { return Ok(None) };
    let committed = cx.project().ok().and_then(|p| p.doc.drawing(id));
    if !committed.is_some_and(|c| std::ptr::eq(c, d)) {
        return Ok(None);
    }
    let (key, png) = drawing_thumbnail(cx, d, crate::thumbnails::DERIVED_SIDE)?;
    Ok(Some(json!({
        "entry": crate::thumbnails::entry_name(&key),
        "mediaType": "image/png",
        "size": png.len(),
        "sha256": tt_persist::fsx::sha256(&png),
    })))
}

/// The thumbnail of a committed drawing at its revision, `side` pixels square, from the thumbnails' cache or rendered
/// now and kept there.
///
/// # Errors
/// The render's errors.
pub(crate) fn drawing_thumbnail(
    cx: &crate::cx::Cx,
    d: &Drawing,
    side: u32,
) -> Result<(crate::thumbnails::ThumbnailKey, Arc<Vec<u8>>), CommandError> {
    let key = crate::thumbnails::ThumbnailKey {
        drawing_id: d.id().as_str().to_owned(),
        rev: *d.rev(),
        size: side.clamp(crate::thumbnails::MIN_SIDE, crate::thumbnails::MAX_SIDE),
    };
    let thumbs = cx.session().thumbs.clone();
    let project = cx.project()?;
    // The cache is the installed generation's (E-70, E-74): read and kept only for it, never moved from here.
    if let Some(png) = thumbs.as_ref().and_then(|t| t.cached(&key, project.generation)) {
        return Ok((key, png));
    }
    let cache = cx.planar_cache();
    let never = || false;
    let src =
        super::draw_render::Sources { cache: &cache, blobs: Some(&project.store.blobs), selection: None, stop: &never };
    let png = Arc::new(super::draw_render::thumbnail_png(&src, &project.doc, d, key.size)?);
    if let Some(t) = thumbs {
        t.keep(key.clone(), Arc::clone(&png), project.generation);
    }
    Ok((key, png))
}
