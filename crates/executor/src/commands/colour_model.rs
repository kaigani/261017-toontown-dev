//! Shared parts of the palette, style and swatch commands (03 §1–§5; M7 design note 1): resolving palettes, styles
//! and colours, the refusals of 03 §15.1, names, staging a palette, and the four change events.
//!
//! Every palette command builds the palette's new JSON object and replaces the palette entry whole (one entry patch),
//! patching the scenes' style maps in the same transaction when styles or palettes come and go (design note 1 §4.3),
//! so one undo restores everything.

use std::collections::{BTreeMap, HashMap};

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

/// A swatch as it stands in a document, without its revision: whether a colour editor's session changed it at all.
pub(crate) fn swatch_state(doc: &Document, colour: &str) -> Option<Value> {
    let sw = doc.palettes().flat_map(|p| p.swatches().iter()).find(|s| s.colour_id().as_str() == colour)?;
    let mut v = swatch_json(sw);
    if let Some(o) = v.as_object_mut() {
        o.remove("rev");
    }
    Some(v)
}

/// The style each palette is drawn in: palette id to style id, one entry for every palette that has a style.
pub(crate) type Styles = BTreeMap<Id, Id>;

/// The styles a scene is drawn in (03 §1.5, lines 116-119: "take the style selected for the scene being rendered"), or
/// without a scene each palette's first style ("outside any scene context"). The one resolver of a colour's style
/// (ruling G-27 item 1): the final renderer, the scene answers and payloads of every view, a skin's and the onion
/// skin's included, and every read-back of a colour's value take their styles from here.
pub(crate) fn styles_in(doc: &Document, scene: Option<&Id>) -> Styles {
    doc.palettes().filter_map(|p| Some((p.id().clone(), scene_style(doc, scene, p)?))).collect()
}

/// The styles the views show: the current scene's.
///
/// # Errors
/// `no.project`.
pub(crate) fn shown_styles(cx: &Cx) -> Result<Styles, CommandError> {
    let doc = cx.document()?;
    Ok(styles_in(doc, crate::camera_view::shown_scene(cx.app(), doc).as_ref()))
}

/// The style the views show a palette in: the current scene's.
///
/// # Errors
/// `no.project`.
pub(crate) fn shown_style(cx: &Cx, palette: &Palette) -> Result<Option<Id>, CommandError> {
    let doc = cx.document()?;
    Ok(scene_style(doc, crate::camera_view::shown_scene(cx.app(), doc).as_ref(), palette))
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
        None => shown_style(cx, palette)?.ok_or_else(|| not_found("style", "@current", pointer)),
    }
}

/// A checked name (03 §1.3, §15.1): trimmed; empty is `colour.nameEmpty`; the model's other rules for the object
/// type (length, characters a file name cannot hold) are `arg.invalid` with the rule.
///
/// # Errors
/// `colour.nameEmpty`, `arg.invalid`.
pub(crate) fn name(input: &str, ty: ObjectType, pointer: &str) -> Result<String, CommandError> {
    let rule = tt_model::name::NameRule::for_type(ty);
    let refused = |e: tt_model::ModelError| {
        let mut d = e.details().clone();
        if let Some(m) = d.as_object_mut() {
            m.insert("pointer".into(), json!(pointer));
        }
        err(codes::ARG_INVALID, e.message(), d)
    };
    // The length before anything is allocated (ruling G-17 item 11): trimming borrows, and composition at most
    // triples a name's length, so a name past three times the bound is too long whatever its normal form.
    let bare = input.trim();
    if bare.chars().count() > rule.max_len.saturating_mul(3) {
        tt_model::name::check(&rule, bare).map_err(refused)?;
    }
    let n = tt_model::name::normalize(bare);
    if n.is_empty() {
        return Err(err("colour.nameEmpty", "the name is empty", json!({ "pointer": pointer, "name": input })));
    }
    tt_model::name::check(&rule, &n).map_err(refused)?;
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

/// The colour events of a replayed step, an undo or a redo (ruling G-17 item 1; design note 1 §4.9): derived from the
/// palette and scene style-map entries that differ between `before` and `after`, never from the command that made the
/// step, so the undo or redo of a single command, a batch and an import take one path. In order:
/// - a palette only after: `colour.palette.changed` `created`; only before: `deleted`; a new name: `renamed`;
/// - per palette in both: a style only after or only before: `colour.style.changed` `created` / `deleted`; a style's
///   new name: `renamed`;
/// - a swatch only after or only before: `colour.swatch.changed` `created` / `deleted`; the same swatches in another
///   order: `moved`, for the one swatch whose move explains it (else for each swatch whose place changed);
/// - values changed only, in one style, for two swatches or more: `colour.style.changed` `tinted` for that style;
///   otherwise each changed swatch: `edited`, with `styleId` when only one style's value of it changed;
/// - styles in another order, or a change no event above names: `colour.palette.changed` `edited`;
/// - per scene in both, a palette in both of its maps with another style: `colour.sceneStyle.changed`.
pub(crate) fn replay_events(before: &Document, after: &Document) -> Vec<(&'static str, Value)> {
    let mut out: Vec<(&'static str, Value)> = Vec::new();
    let pal = |id: &Id, change: &str| ("colour.palette.changed", json!({ "paletteId": id.as_str(), "change": change }));
    for b in before.palettes() {
        match after.palette(b.id()) {
            None => out.push(pal(b.id(), "deleted")),
            Some(a) if std::ptr::eq(a, b) || a == b => {}
            Some(a) => palette_events(b, a, &mut out),
        }
    }
    for a in after.palettes() {
        if before.palette(a.id()).is_none() {
            out.push(pal(a.id(), "created"));
        }
    }
    for sb in before.scenes() {
        let Some(sa) = after.scenes().find(|x| x.id() == sb.id()) else { continue };
        for (palette, style) in sa.palette_styles() {
            if sb.palette_styles().get(palette).is_some_and(|was| was != style) {
                out.push((
                    "colour.sceneStyle.changed",
                    json!({ "sceneId": sa.id().as_str(), "paletteId": palette.as_str(), "styleId": style.as_str() }),
                ));
            }
        }
    }
    out
}

/// The events of one palette present before and after a replayed step ([`replay_events`]).
fn palette_events(b: &Palette, a: &Palette, out: &mut Vec<(&'static str, Value)>) {
    let pid = a.id().as_str();
    let start = out.len();
    if a.name() != b.name() {
        out.push(("colour.palette.changed", json!({ "paletteId": pid, "change": "renamed" })));
    }
    let style = |id: &Id, change: &str| {
        ("colour.style.changed", json!({ "paletteId": pid, "styleId": id.as_str(), "change": change }))
    };
    for sb in b.styles() {
        match a.styles().iter().find(|x| x.id() == sb.id()) {
            None => out.push(style(sb.id(), "deleted")),
            Some(sa) if sa.name() != sb.name() => out.push(style(sa.id(), "renamed")),
            Some(_) => {}
        }
    }
    for sa in a.styles() {
        if !b.styles().iter().any(|x| x.id() == sa.id()) {
            out.push(style(sa.id(), "created"));
        }
    }
    let common_styles: Vec<&Id> =
        a.styles().iter().map(|x| x.id()).filter(|id| b.styles().iter().any(|y| y.id() == *id)).collect();
    let styles_reordered = {
        let order_b: Vec<&Id> = b.styles().iter().map(|x| x.id()).filter(|id| common_styles.contains(id)).collect();
        order_b != common_styles
    };
    let swatch = |id: &Id, st: Option<&Id>, change: &str| {
        let mut v = json!({ "paletteId": pid, "colourId": id.as_str(), "change": change });
        if let (Some(st), Some(m)) = (st, v.as_object_mut()) {
            m.insert("styleId".into(), json!(st.as_str()));
        }
        ("colour.swatch.changed", v)
    };
    // Each side's swatches by colour id, built once (ruling G-20 item 1: linear in the palette's swatches).
    let by_id = |p: &Palette| -> HashMap<Id, usize> {
        p.swatches().iter().enumerate().map(|(i, x)| (x.colour_id().clone(), i)).collect()
    };
    let (in_b, in_a) = (by_id(b), by_id(a));
    for wb in b.swatches() {
        if !in_a.contains_key(wb.colour_id()) {
            out.push(swatch(wb.colour_id(), None, "deleted"));
        }
    }
    for wa in a.swatches() {
        if !in_b.contains_key(wa.colour_id()) {
            out.push(swatch(wa.colour_id(), None, "created"));
        }
    }
    // Order among the swatches present on both sides.
    let order_b: Vec<&Id> = b.swatches().iter().map(|x| x.colour_id()).filter(|id| in_a.contains_key(*id)).collect();
    let order_a: Vec<&Id> = a.swatches().iter().map(|x| x.colour_id()).filter(|id| in_b.contains_key(*id)).collect();
    if order_a != order_b {
        match single_move(&order_a, &order_b) {
            Some(x) => out.push(swatch(x, None, "moved")),
            None => {
                for (i, x) in order_a.iter().enumerate() {
                    if order_b.get(i) != Some(x) {
                        out.push(swatch(x, None, "moved"));
                    }
                }
            }
        }
    }
    // Value and member changes of the swatches on both sides (values of styles on both sides only: a created or
    // deleted style brings or takes a value of every swatch, which its own event names).
    let mut edits: Vec<(&Id, Vec<&Id>, bool)> = Vec::new();
    for wa in a.swatches() {
        let Some(wb) = in_b.get(wa.colour_id()).and_then(|i| b.swatches().get(*i)) else { continue };
        if std::ptr::eq(wa, wb) || wa == wb {
            continue;
        }
        let members = wa.name() != wb.name() || wa.kind() != wb.kind() || wa.deformable() != wb.deformable();
        let styles: Vec<&Id> =
            common_styles.iter().copied().filter(|st| wa.values().get(*st) != wb.values().get(*st)).collect();
        if members || !styles.is_empty() {
            edits.push((wa.colour_id(), styles, members));
        }
    }
    let tinted = edits.len() >= 2
        && edits.iter().all(|(_, st, members)| !members && st.len() == 1)
        && edits.windows(2).all(|w| w[0].1 == w[1].1);
    if tinted {
        if let Some(st) = edits.first().and_then(|e| e.1.first()) {
            out.push(style(st, "tinted"));
        }
    } else {
        for (id, st, members) in &edits {
            let one = (!members && st.len() == 1).then(|| st[0]);
            out.push(swatch(id, one, "edited"));
        }
    }
    if styles_reordered || out.len() == start {
        out.push(("colour.palette.changed", json!({ "paletteId": pid, "change": "edited" })));
    }
}

/// The one entry of `after` whose move alone turns `before` into `after` (two orders of the same ids), if one does:
/// the first such entry in `after`'s order. Linear (ruling G-20 item 1): the model's one-move rule (ruling G-22).
fn single_move<'a>(after: &[&'a Id], before: &[&'a Id]) -> Option<&'a Id> {
    tt_model::change::one_move(before, after).and_then(|(_, to)| after.get(to).copied())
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

#[cfg(test)]
mod tests {
    use super::single_move;
    use tt_model::Id;

    /// The rule as it was written before ruling G-20: the first entry of `after` whose removal from both orders leaves
    /// them equal (quadratic).
    fn brute<'a>(after: &[&'a Id], before: &[&'a Id]) -> Option<&'a Id> {
        let without = |v: &[&'a Id], x: &Id| -> Vec<&'a Id> { v.iter().copied().filter(|y| *y != x).collect() };
        after.iter().copied().find(|x| without(after, x) == without(before, x))
    }

    #[test]
    fn the_linear_single_move_answers_as_the_quadratic_rule() {
        let ids: Vec<Id> = (0..9).map(|i| Id::parse(&format!("col_{i:026}")).unwrap()).collect();
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(seed >> 33).unwrap() % n
        };
        let mut moved = 0;
        for case in 0..4_000 {
            let n = 2 + case % 8;
            let before: Vec<&Id> = ids[..n].iter().collect();
            let mut after = before.clone();
            // One move, two moves, or a swap: single moves and orders no single move explains.
            for _ in 0..1 + case % 3 {
                let x = after.remove(next(n));
                after.insert(next(n), x);
            }
            if case % 5 == 0 {
                after.swap(next(n), next(n));
            }
            let want = if after == before { None } else { brute(&after, &before) };
            let got = if after == before { None } else { single_move(&after, &before) };
            assert_eq!(got, want, "after {after:?}, before {before:?}");
            moved += usize::from(want.is_some());
        }
        assert!(moved > 1_000 && moved < 4_000, "both kinds of order are exercised: {moved}");
    }
}
