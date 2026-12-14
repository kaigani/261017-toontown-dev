//! Shared parts of the palette, style and swatch commands (03 §1–§5; M7 design note 1): resolving palettes, styles
//! and colours, the refusals of 03 §15.1, names, staging a palette, and the four change events.
//!
//! Every palette command builds the palette's new JSON object and replaces the palette entry whole (one entry patch),
//! patching the scenes' style maps in the same transaction when styles or palettes come and go (design note 1 §4.3),
//! so one undo restores everything.

use serde_json::{Value, json};
use tt_model::document::{Document, EntryKey};
use tt_model::entities::palette::{Palette, Swatch};
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, codes};

use super::draw::{err, op};
use crate::cx::Cx;

/// `colour.notFound` for a palette, style or colour that does not exist (03 §15.1).
pub(crate) fn not_found(what: &str, given: &str, pointer: &str) -> CommandError {
    err("colour.notFound", format!("no {what} `{given}`"), json!({ "pointer": pointer, "what": what, "ref": given }))
        .hint("colour.palette.list and colour.swatch.list give the ids")
}

/// `colour.invalidValue` from the value reader.
pub(crate) fn invalid_value(e: &tt_colour::value::Invalid, base: &str) -> CommandError {
    let mut details = e.details();
    if let Some(m) = details.as_object_mut() {
        m.insert("pointer".into(), json!(format!("{base}{}", e.pointer)));
    }
    err("colour.invalidValue", e.message.clone(), details)
}

/// `colour.paletteHidden` (03 §1.2: hidden palettes are not user-editable).
pub(crate) fn hidden(p: &Palette, pointer: &str) -> CommandError {
    err(
        "colour.paletteHidden",
        format!("the palette `{}` is an internal palette and cannot be changed", p.name()),
        json!({ "pointer": pointer, "paletteId": p.id().as_str() }),
    )
}

/// The palette a reference names (an id or a path such as `palette:"Main"`).
///
/// # Errors
/// `colour.notFound`.
pub(crate) fn palette_ref(cx: &Cx, given: &str, pointer: &str) -> Result<Id, CommandError> {
    let doc = cx.document()?;
    if let Ok(id) = Id::parse(given)
        && doc.palette(&id).is_some()
    {
        return Ok(id);
    }
    cx.resolve_as(given, ObjectType::Palette)
        .ok()
        .and_then(|k| Id::parse(&k).ok())
        .filter(|id| doc.palette(id).is_some())
        .ok_or_else(|| not_found("palette", given, pointer))
}

/// The palette given, else the current palette (03 §1.2).
///
/// # Errors
/// `colour.notFound` (also when nothing is given and the project has no visible palette).
pub(crate) fn palette_or_current(cx: &Cx, given: Option<&str>, pointer: &str) -> Result<Id, CommandError> {
    match given {
        Some(g) => palette_ref(cx, g, pointer),
        None => {
            let doc = cx.document()?;
            crate::app::current_colour_of(cx.app(), doc).0.ok_or_else(|| not_found("palette", "@current", pointer))
        }
    }
}

/// A palette that may be changed: it exists and is not hidden.
///
/// # Errors
/// `colour.notFound`, `colour.paletteHidden`.
pub(crate) fn editable<'a>(doc: &'a Document, id: &Id, pointer: &str) -> Result<&'a Palette, CommandError> {
    let p = doc.palette(id).ok_or_else(|| not_found("palette", id.as_str(), pointer))?;
    if *p.hidden() {
        return Err(hidden(p, pointer));
    }
    Ok(p)
}

/// The colour a reference names (a colour id or a path such as `palette:"Main"/swatch:"Skin"`): its palette, its
/// index and its id.
///
/// # Errors
/// `colour.notFound`.
pub(crate) fn colour_ref(cx: &Cx, given: &str, pointer: &str) -> Result<(Id, usize, Id), CommandError> {
    let doc = cx.document()?;
    let c = super::draw_stroke::swatch_colour(cx, given);
    for p in doc.palettes() {
        if let Some(i) = p.swatches().iter().position(|s| s.colour_id().as_str() == c) {
            return Ok((p.id().clone(), i, p.swatches()[i].colour_id().clone()));
        }
    }
    Err(not_found("colour", given, pointer))
}

/// The style of `palette` a reference names: a style id, or a path such as `palette:"Main"/style:"Night"`.
///
/// # Errors
/// `colour.notFound`.
pub(crate) fn style_ref(cx: &Cx, palette: &Palette, given: &str, pointer: &str) -> Result<Id, CommandError> {
    if let Some(s) = palette.styles().iter().find(|s| s.id().as_str() == given) {
        return Ok(s.id().clone());
    }
    cx.resolve_as(given, ObjectType::PaletteStyle)
        .ok()
        .and_then(|k| palette.styles().iter().find(|s| s.id().as_str() == k).map(|s| s.id().clone()))
        .ok_or_else(|| not_found("style", given, pointer))
}

/// The style a scene selects for a palette (03 §1.5), else the palette's first style.
pub(crate) fn scene_style(doc: &Document, scene: Option<&Id>, palette: &Palette) -> Option<Id> {
    scene
        .and_then(|s| doc.scene(s))
        .and_then(|s| s.palette_styles().get(palette.id()).cloned())
        .filter(|st| palette.styles().iter().any(|x| x.id() == st))
        .or_else(|| palette.styles().first().map(|s| s.id().clone()))
}

/// The style given, else the current scene's style for the palette (03 §16.1 item 3).
///
/// # Errors
/// `colour.notFound`.
pub(crate) fn style_or_current(
    cx: &Cx,
    palette: &Palette,
    given: Option<&str>,
    pointer: &str,
) -> Result<Id, CommandError> {
    match given {
        Some(g) => style_ref(cx, palette, g, pointer),
        None => scene_style(cx.document()?, cx.app().scene.as_ref(), palette)
            .ok_or_else(|| not_found("style", "@current", pointer)),
    }
}

/// A checked name (03 §1.3, §15.1): trimmed; empty is `colour.nameEmpty`; the model's other rules for the object
/// type (length, characters a file name cannot hold) are `arg.invalid` with the rule.
///
/// # Errors
/// `colour.nameEmpty`, `arg.invalid`.
pub(crate) fn name(input: &str, ty: ObjectType, pointer: &str) -> Result<String, CommandError> {
    let n = tt_model::name::normalize(input);
    if n.is_empty() {
        return Err(err("colour.nameEmpty", "the name is empty", json!({ "pointer": pointer, "name": input })));
    }
    tt_model::name::check(&tt_model::name::NameRule::for_type(ty), &n).map_err(|e| {
        let mut d = e.details().clone();
        if let Some(m) = d.as_object_mut() {
            m.insert("pointer".into(), json!(pointer));
        }
        err(codes::ARG_INVALID, e.message(), d)
    })?;
    Ok(n)
}

/// `colour.nameExists`.
pub(crate) fn name_exists(what: &str, name: &str, pointer: &str) -> CommandError {
    err("colour.nameExists", format!("another {what} is named `{name}`"), json!({ "pointer": pointer, "name": name }))
}

/// `base` if unused, else `base 2`, `base 3`, … (03 §1.2 "appending a space and the next free number"). The names are
/// gathered into a set first, so a 65,536-swatch palette is not scanned once per candidate (SI-251).
pub(crate) fn unique<'a>(used: impl Iterator<Item = &'a str>, base: &str) -> String {
    let used: std::collections::BTreeSet<&str> = used.collect();
    if !used.contains(base) {
        return base.to_owned();
    }
    let mut n: u64 = 2;
    loop {
        let candidate = format!("{base} {n}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// `<prefix> N` with the smallest N ≥ 1 not in use (03 §1.9: `New N`, `Style N`, `Palette N`).
pub(crate) fn numbered<'a>(used: impl Iterator<Item = &'a str>, prefix: &str) -> String {
    let used: std::collections::BTreeSet<&str> = used.collect();
    let mut n: u64 = 1;
    loop {
        let candidate = format!("{prefix} {n}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// The names of the visible and hidden palettes.
pub(crate) fn palette_names(doc: &Document) -> Vec<String> {
    doc.palettes().map(|p| p.name().clone()).collect()
}

/// A palette as its JSON object (03 §12.3; the stored form).
pub(crate) fn palette_json(p: &Palette) -> Value {
    serde_json::to_value(p).unwrap_or(Value::Null)
}

/// A swatch as its JSON object.
pub(crate) fn swatch_json(s: &Swatch) -> Value {
    serde_json::to_value(s).unwrap_or(Value::Null)
}

/// The staged change replacing a palette entry whole.
pub(crate) fn replace(id: &Id, pal: Value) -> (EntryKey, Vec<tt_model::change::PatchOp>) {
    (EntryKey::Palette(id.clone()), vec![op("replace", "", Some(pal))])
}

/// The staged changes removing a key from every scene's style map, or setting it.
pub(crate) fn scene_maps(
    doc: &Document,
    mut f: impl FnMut(&tt_model::entities::scene::Scene) -> Vec<tt_model::change::PatchOp>,
) -> Vec<(EntryKey, Vec<tt_model::change::PatchOp>)> {
    doc.scenes()
        .filter_map(|s| {
            let ops = f(s);
            (!ops.is_empty()).then(|| (EntryKey::Scene(s.id().clone()), ops))
        })
        .collect()
}

/// The pointer of a palette's entry in a scene's style map.
pub(crate) fn map_pointer(palette: &Id) -> String {
    format!("/paletteStyles/{}", tt_model::pointer::escape(palette.as_str()))
}

/// `colour.palette.changed` (03 §16.3).
pub(crate) fn palette_changed(cx: &mut Cx, palette: &Id, change: &str) {
    cx.emit("colour.palette.changed", json!({ "paletteId": palette.as_str(), "change": change }));
}

/// `colour.style.changed` (03 §16.3).
pub(crate) fn style_changed(cx: &mut Cx, palette: &Id, style: &Id, change: &str) {
    cx.emit(
        "colour.style.changed",
        json!({ "paletteId": palette.as_str(), "styleId": style.as_str(), "change": change }),
    );
}

/// `colour.swatch.changed` (03 §16.3).
pub(crate) fn swatch_changed(cx: &mut Cx, palette: &Id, colour: &Id, style: Option<&Id>, change: &str) {
    let mut payload = json!({ "paletteId": palette.as_str(), "colourId": colour.as_str(), "change": change });
    if let (Some(st), Some(m)) = (style, payload.as_object_mut()) {
        m.insert("styleId".into(), json!(st.as_str()));
    }
    cx.emit("colour.swatch.changed", payload);
}

/// `colour.sceneStyle.changed` (03 §16.3).
pub(crate) fn scene_style_changed(cx: &mut Cx, scene: &Id, palette: &Id, style: &Id) {
    cx.emit(
        "colour.sceneStyle.changed",
        json!({ "sceneId": scene.as_str(), "paletteId": palette.as_str(), "styleId": style.as_str() }),
    );
}

/// A fresh id of a type.
///
/// # Errors
/// As [`Cx::new_id`].
pub(crate) fn new_id(cx: &mut Cx, ty: ObjectType) -> Result<Id, CommandError> {
    cx.new_id(ty)
}

/// `arg.invalid` at a pointer.
pub(crate) fn bad(pointer: &str, message: impl Into<String>, details: Value) -> CommandError {
    let mut d = details;
    if let Some(m) = d.as_object_mut() {
        m.insert("pointer".into(), json!(pointer));
    }
    err(codes::ARG_INVALID, message, d)
}
