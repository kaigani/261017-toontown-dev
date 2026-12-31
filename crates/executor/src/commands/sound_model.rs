//! A sound element's placements as the sound commands read and write them (M8 C8.1a; design note 2,
//! `reviews/M8-design-sound-kernel.md`): the element in the document, or the sound element editor's working copy while
//! the editor is open on it (07 §15.1); the overlap rules of 07 §4.2 (D3); the mouth track's upkeep when timing changes
//! (07 line 493); the `Placement` answer of 07 §15.4.

use serde_json::{Value, json};
use tt_audio::timing::Span;
use tt_model::change::diff_json;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::ElementType;
use tt_model::id::Id;
use tt_model::types::ObjectType;
use tt_registry::CommandError;

use super::timing::{err, internal};
use crate::cx::Cx;

/// Most placements of one sound element (F-127; SI-282).
pub(crate) const MAX_PLACEMENTS: usize = 10_000;
/// Most loops of one placement (SI-282).
pub(crate) const MAX_LOOPS: u32 = 10_000;
/// Most envelope points of one placement (SI-282).
pub(crate) const MAX_ENVELOPE_POINTS: usize = 1_000;

/// The project frame rate.
pub(crate) fn fps(doc: &Document) -> f64 {
    *doc.project().frame_rate()
}

/// `sound.notSoundElement`.
pub(crate) fn not_sound(r: &str, pointer: &str) -> CommandError {
    err("sound.notSoundElement", format!("`{r}` is not a sound element"), json!({ "pointer": pointer, "ref": r }))
}

/// `sound.placementNotFound`.
pub(crate) fn no_placement(r: &str, pointer: &str) -> CommandError {
    err("sound.placementNotFound", format!("no sound placement `{r}`"), json!({ "pointer": pointer, "ref": r }))
}

/// `sound.outOfRange` with the allowed range.
pub(crate) fn out_of_range(pointer: &str, message: impl Into<String>, allowed: Value) -> CommandError {
    err("sound.outOfRange", message, json!({ "pointer": pointer, "allowed": allowed }))
}

/// A sound element by its reference.
///
/// # Errors
/// `ref.*` when it resolves to nothing; `sound.notSoundElement` when it is another kind of element.
pub(crate) fn sound_element(cx: &Cx, r: &str, pointer: &str) -> Result<Id, CommandError> {
    let id = super::timing::element_id(cx, r, pointer)
        .map_err(|e| if e.code == "ref.wrongType" { not_sound(r, pointer) } else { e })?;
    let doc = cx.document()?;
    match doc.element(&id) {
        Some(e) if *e.element_type() == ElementType::Sound => Ok(id),
        _ => Err(not_sound(r, pointer)),
    }
}

/// Refuses an edit of a locked sound element (07 line 252: locked sound elements still play but cannot be edited).
///
/// # Errors
/// `element.locked`.
pub(crate) fn editable(doc: &Document, id: &Id) -> Result<(), CommandError> {
    if doc.element(id).is_some_and(|e| *e.locked()) {
        return Err(err(
            "element.locked",
            "the sound element is locked: it plays but cannot be edited (07 §6.2)",
            json!({ "elementId": id.as_str() }),
        ));
    }
    Ok(())
}

/// A sound element's placements and streamed flag, where the sound commands read them.
#[derive(Debug, Clone)]
pub(crate) struct Placements {
    /// The element.
    pub element: Id,
    /// Its placements (full objects), sorted by start frame.
    pub list: Vec<Value>,
    /// Its streamed flag.
    pub streamed: bool,
    /// Read from the editor's working copy.
    pub in_editor: bool,
    /// How many placements were read: the count bound refuses only a list that grew past it.
    pub read_len: usize,
}

impl Placements {
    /// The placements of an element: the editor's copy while the editor is open on it, else the document's.
    ///
    /// # Errors
    /// Internal errors of the document only.
    pub(crate) fn read(cx: &Cx, element: &Id) -> Result<Self, CommandError> {
        if let Some(ed) = cx.session().audio.editor.as_ref().filter(|e| e.element == element.as_str()) {
            let list = ed.placements.clone();
            return Ok(Self {
                element: element.clone(),
                read_len: list.len(),
                list,
                streamed: ed.streamed,
                in_editor: true,
            });
        }
        let doc = cx.document()?;
        let j = doc.entry_raw_json(&EntryKey::Element(element.clone())).map_err(internal)?;
        let list = j.get("placements").and_then(Value::as_array).cloned().unwrap_or_default();
        let streamed = j.get("streamed").and_then(Value::as_bool).unwrap_or(false);
        Ok(Self { element: element.clone(), read_len: list.len(), list, streamed, in_editor: false })
    }

    /// The index of a placement by id.
    pub(crate) fn index_of(&self, id: &str) -> Option<usize> {
        self.list.iter().position(|p| p.get("id").and_then(Value::as_str) == Some(id))
    }

    /// Sorts by start frame and checks the element's rules (no overlap, frames from 1, the count bound for a list
    /// that grew: one read from a file past the bound can still be edited down).
    ///
    /// # Errors
    /// `sound.overlap` naming the two placements; `sound.outOfRange` past [`MAX_PLACEMENTS`].
    pub(crate) fn settle(&mut self) -> Result<(), CommandError> {
        self.list.sort_by_key(|p| span_of(p).start);
        if self.list.len() > MAX_PLACEMENTS && self.list.len() > self.read_len {
            return Err(out_of_range(
                "/placements",
                format!("a sound element holds at most {MAX_PLACEMENTS} placements"),
                json!({ "maximum": MAX_PLACEMENTS }),
            ));
        }
        for w in self.list.windows(2) {
            let (a, b) = (span_of(&w[0]), span_of(&w[1]));
            if b.start <= a.stop {
                return Err(overlap(&[id_of(&w[0]), id_of(&w[1])]));
            }
        }
        Ok(())
    }

    /// Writes the placements and the streamed flag back where they were read: the editor's copy (marked dirty), or the
    /// document as one staged change of the element. A dry run writes neither.
    ///
    /// # Errors
    /// The staging's refusals.
    pub(crate) fn write(mut self, cx: &mut Cx) -> Result<(), CommandError> {
        self.settle()?;
        if self.in_editor {
            if cx.dry_run() {
                return Ok(());
            }
            if let Some(ed) = cx.session_mut().audio.editor.as_mut().filter(|e| e.element == self.element.as_str()) {
                if ed.placements != self.list || ed.streamed != self.streamed {
                    ed.dirty = true;
                }
                ed.placements = self.list;
                ed.streamed = self.streamed;
                if ed.selected.as_ref().is_some_and(|s| !ed.placements.iter().any(|p| id_of(p) == *s)) {
                    ed.selected = None;
                }
                super::sound::editor_changed(cx);
            }
            return Ok(());
        }
        stage_element(cx, &self.element, self.list, self.streamed)
    }
}

/// Stages an element's placements and streamed flag in the document as one change.
///
/// # Errors
/// The staging's refusals.
pub(crate) fn stage_element(cx: &mut Cx, element: &Id, list: Vec<Value>, streamed: bool) -> Result<(), CommandError> {
    let doc = cx.document()?;
    let key = EntryKey::Element(element.clone());
    let before = doc.entry_raw_json(&key).map_err(internal)?;
    let mut after = before.clone();
    if let Some(m) = after.as_object_mut() {
        m.insert("placements".into(), Value::Array(list));
        m.insert("streamed".into(), json!(streamed));
    }
    let ops = diff_json(&before, &after, "", ObjectType::Element);
    if ops.is_empty() {
        return Ok(());
    }
    cx.patch_entries(vec![(key, ops)])
}

/// `sound.overlap`.
pub(crate) fn overlap(ids: &[String]) -> CommandError {
    err("sound.overlap", "placements of one sound element must not overlap (07 §1.1)", json!({ "conflicts": ids }))
}

/// A placement's id.
pub(crate) fn id_of(p: &Value) -> String {
    p.get("id").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// A placement's asset id.
pub(crate) fn asset_of(p: &Value) -> String {
    p.get("assetId").and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn u32_of(p: &Value, k: &str, d: u32) -> u32 {
    p.get(k).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).unwrap_or(d)
}

fn f64_of(p: &Value, k: &str) -> f64 {
    p.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// A placement's timing numbers.
pub(crate) fn span_of(p: &Value) -> Span {
    Span {
        start: u32_of(p, "startFrame", 1),
        stop: u32_of(p, "stopFrame", 1),
        in_point: f64_of(p, "inPoint"),
        out_point: f64_of(p, "outPoint"),
        loops: u32_of(p, "loops", 1),
    }
}

/// Writes timing numbers into a placement, keeping its mouth track in step (07 line 493): a move (same length, new
/// start) moves `producedFor.stopFrame` with it, so the track stays fresh; any other change keeps the frames still
/// covered (placement-relative), gives new frames `X` and clips the manual ranges and labels; the track's
/// `producedFor` is left as it was, which makes it stale when the timing it was made for changed.
pub(crate) fn set_span(p: &mut Value, s: &Span) {
    let old = span_of(p);
    if let Some(m) = p.as_object_mut() {
        m.insert("startFrame".into(), json!(s.start));
        m.insert("stopFrame".into(), json!(s.stop));
        m.insert("inPoint".into(), json!(s.in_point));
        m.insert("outPoint".into(), json!(s.out_point));
        m.insert("loops".into(), json!(s.loops));
    }
    let Some(track) = p.get_mut("mouthTrack").filter(|t| t.is_object()) else { return };
    let moved_only = old.length() == s.length()
        && old.in_point == s.in_point
        && old.out_point == s.out_point
        && old.loops == s.loops;
    if moved_only {
        if old.start != s.start
            && let Some(pf) = track.pointer_mut("/producedFor/stopFrame")
            && let Some(v) = pf.as_u64()
        {
            let delta = i64::from(s.start) - i64::from(old.start);
            *pf = json!(i64::try_from(v).unwrap_or(0).saturating_add(delta).max(1));
        }
        return;
    }
    let len = usize::try_from(s.length()).unwrap_or(0);
    resize_track(track, len);
}

/// Resizes a mouth track to `len` frames: kept frames stay, new ones are `X`, manual ranges and labels past the end
/// go.
pub(crate) fn resize_track(track: &mut Value, len: usize) {
    let mouths = track.get("mouths").and_then(Value::as_str).unwrap_or_default();
    let mut next: String = mouths.chars().take(len).collect();
    while next.chars().count() < len {
        next.push('X');
    }
    let last = u64::try_from(len).unwrap_or(0);
    let manual: Vec<Value> = track
        .get("manual")
        .and_then(Value::as_array)
        .map(|rs| {
            rs.iter()
                .filter_map(|r| {
                    let from = r.get("from").and_then(Value::as_u64)?;
                    let to = r.get("to").and_then(Value::as_u64)?;
                    (from <= last && last > 0).then(|| json!({ "from": from, "to": to.min(last) }))
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(m) = track.as_object_mut() {
        m.insert("mouths".into(), json!(next));
        m.insert("manual".into(), Value::Array(manual));
        if let Some(Value::Object(labels)) = m.get_mut("labels") {
            labels.retain(|k, _| k.parse::<u64>().is_ok_and(|f| f <= last));
        }
    }
}

/// Slices a mouth track to the placement-relative frames `[from, from + len)` (1-based), for a piece of a split.
pub(crate) fn slice_track(track: &mut Value, from: usize, len: usize) {
    let mouths = track.get("mouths").and_then(Value::as_str).unwrap_or_default();
    let mut next: String = mouths.chars().skip(from.saturating_sub(1)).take(len).collect();
    while next.chars().count() < len {
        next.push('X');
    }
    let shift = u64::try_from(from.saturating_sub(1)).unwrap_or(0);
    let last = u64::try_from(len).unwrap_or(0);
    let manual: Vec<Value> = track
        .get("manual")
        .and_then(Value::as_array)
        .map(|rs| {
            rs.iter()
                .filter_map(|r| {
                    let a = r.get("from").and_then(Value::as_u64)?.saturating_sub(shift);
                    let b = r.get("to").and_then(Value::as_u64)?.checked_sub(shift)?;
                    let a = a.max(1);
                    (b >= 1 && a <= last).then(|| json!({ "from": a, "to": b.min(last) }))
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(m) = track.as_object_mut() {
        m.insert("mouths".into(), json!(next));
        m.insert("manual".into(), Value::Array(manual));
        if let Some(Value::Object(labels)) = m.get_mut("labels") {
            let kept: serde_json::Map<String, Value> = labels
                .iter()
                .filter_map(|(k, v)| {
                    let f = k.parse::<u64>().ok()?.checked_sub(shift)?;
                    (f >= 1 && f <= last).then(|| (f.to_string(), v.clone()))
                })
                .collect();
            *labels = kept;
        }
    }
}

/// How a new or moved placement meets the others (07 §4.2 rule 3, D3; `onOverlap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnOverlap {
    /// Split a placement the target falls in, then move every later placement by the new one's length.
    InsertShift,
    /// Refuse.
    Reject,
    /// As near the target as fits (moves only).
    Clamp,
    /// The first frame at or after the target where the whole placement fits (adding only; the editor's Import, 07
    /// line 484).
    NextFree,
}

/// Places `new` (its span already at the target) among `others` by the overlap rule; answers the placements to store
/// (sorted) and the new placement's final span. `others` must not contain `new`.
///
/// # Errors
/// `sound.overlap` (reject); `sound.outOfRange` when no frame fits before the frame bound.
pub(crate) fn place(
    others: Vec<Value>,
    mut new: Value,
    mode: OnOverlap,
    fps: f64,
    ids: &mut dyn FnMut() -> Result<String, CommandError>,
) -> Result<(Vec<Value>, Span), CommandError> {
    let mut span = span_of(&new);
    let len = span.length();
    let clash = |list: &[Value], s: &Span| -> Vec<String> {
        list.iter()
            .filter(|p| {
                let o = span_of(p);
                o.start <= s.stop && s.start <= o.stop
            })
            .map(id_of)
            .collect()
    };
    let mut list = others;
    match mode {
        OnOverlap::Reject => {
            let c = clash(&list, &span);
            if !c.is_empty() {
                return Err(overlap(&c));
            }
        }
        OnOverlap::Clamp => {
            // Nearest fit to the target: try the target, then outward one frame at a time on each side, bounded by
            // the element's extent (a drag stops at the neighbour, 07 line 390).
            let fits = |s: u32| {
                let t = Span { start: s, stop: s.saturating_add(len - 1), ..span };
                s >= 1 && t.stop <= tt_audio::timing::MAX_FRAMES && clash(&list, &t).is_empty()
            };
            let target = span.start;
            let mut found = None;
            let reach = list.iter().map(|p| span_of(p).stop).max().unwrap_or(0).saturating_add(len).saturating_add(1);
            for d in 0..=reach {
                if target > d && fits(target - d) {
                    found = Some(target - d);
                    break;
                }
                if fits(target.saturating_add(d)) {
                    found = Some(target.saturating_add(d));
                    break;
                }
            }
            let s = found.ok_or_else(frames_exhausted)?;
            span = Span { start: s, stop: s + len - 1, ..span };
        }
        OnOverlap::NextFree => {
            let mut s = span.start;
            loop {
                let t = Span { start: s, stop: s.saturating_add(len - 1), ..span };
                if t.stop > tt_audio::timing::MAX_FRAMES {
                    return Err(frames_exhausted());
                }
                let c = clash(&list, &t);
                if c.is_empty() {
                    span = t;
                    break;
                }
                // Past the last placement it clashes with.
                let past = list.iter().filter(|p| c.contains(&id_of(p))).map(|p| span_of(p).stop).max().unwrap_or(s);
                s = past.saturating_add(1);
            }
        }
        OnOverlap::InsertShift => {
            let at = span.start;
            // A placement the target falls strictly inside is split there first (07 line 196).
            if let Some(i) = list.iter().position(|p| {
                let o = span_of(p);
                o.start < at && at <= o.stop
            }) {
                let (head, tail) = split_value(&list[i], at, fps, ids)?;
                list.splice(i..=i, std::iter::once(head).chain(tail));
            }
            let mut shifted = Vec::with_capacity(list.len());
            for mut p in list {
                let o = span_of(&p);
                if o.start >= at {
                    let moved = Span {
                        start: o.start.checked_add(len).ok_or_else(frames_exhausted)?,
                        stop: o.stop.checked_add(len).ok_or_else(frames_exhausted)?,
                        ..o
                    };
                    if moved.stop > tt_audio::timing::MAX_FRAMES {
                        return Err(frames_exhausted());
                    }
                    set_span(&mut p, &moved);
                }
                shifted.push(p);
            }
            list = shifted;
        }
    }
    set_span(&mut new, &span);
    list.push(new);
    list.sort_by_key(|p| span_of(p).start);
    Ok((list, span))
}

fn frames_exhausted() -> CommandError {
    out_of_range(
        "/frame",
        format!("the placement would pass the last frame {}", tt_audio::timing::MAX_FRAMES),
        json!({ "maximum": tt_audio::timing::MAX_FRAMES }),
    )
}

/// Splits a placement value at scene frame `at` (`start < at <= stop`): the head keeps the id, the tail is one or two
/// new placements (SI-287) with the envelope copied and the mouth track sliced.
///
/// # Errors
/// `sound.outOfRange` when `at` is not inside the placement.
pub(crate) fn split_value(
    p: &Value,
    at: u32,
    fps: f64,
    ids: &mut dyn FnMut() -> Result<String, CommandError>,
) -> Result<(Value, Vec<Value>), CommandError> {
    let s = span_of(p);
    let pieces = s.tail(at, fps).ok_or_else(|| {
        out_of_range(
            "/frame",
            format!("frame {at} is not inside the placement's frames {}-{} (after its first)", s.start, s.stop),
            json!({ "minimum": s.start.saturating_add(1), "maximum": s.stop }),
        )
    })?;
    let mut head = p.clone();
    let head_len = usize::try_from(at - s.start).unwrap_or(0);
    // The head is the same placement cut on the frame axis: its track keeps its first frames.
    if let Some(m) = head.as_object_mut() {
        m.insert("stopFrame".into(), json!(at - 1));
    }
    if let Some(t) = head.get_mut("mouthTrack").filter(|t| t.is_object()) {
        resize_track(t, head_len);
    }
    let mut tails = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let mut q = p.clone();
        if let Some(m) = q.as_object_mut() {
            m.insert("id".into(), json!(ids()?));
            m.insert("rev".into(), json!(0));
            m.insert("startFrame".into(), json!(piece.start));
            m.insert("stopFrame".into(), json!(piece.stop));
            m.insert("inPoint".into(), json!(piece.in_point));
            m.insert("outPoint".into(), json!(piece.out_point));
            m.insert("loops".into(), json!(piece.loops));
        }
        if let Some(t) = q.get_mut("mouthTrack").filter(|t| t.is_object()) {
            let from = usize::try_from(piece.start - s.start + 1).unwrap_or(1);
            slice_track(t, from, usize::try_from(piece.length()).unwrap_or(0));
        }
        tails.push(q);
    }
    Ok((head, tails))
}

/// A new placement's JSON (rev 0: the commit stamps it).
pub(crate) fn new_placement(id: &str, asset: &str, span: &Span) -> Value {
    json!({
        "id": id, "type": "soundPlacement", "rev": 0, "assetId": asset,
        "startFrame": span.start, "stopFrame": span.stop, "inPoint": span.in_point, "outPoint": span.out_point,
        "loops": span.loops, "volume": 0, "envelope": [], "mouthTrack": null,
    })
}

/// Whether a mouth track is stale (10 §4.14 derived `stale`): its `producedFor` differs from the placement or the
/// frame rate.
pub(crate) fn track_stale(p: &Value, fps: f64) -> bool {
    let Some(pf) = p.pointer("/mouthTrack/producedFor") else { return false };
    let s = span_of(p);
    let same = |k: &str, v: f64| pf.get(k).and_then(Value::as_f64).is_some_and(|x| x == v);
    !(pf.get("assetId").and_then(Value::as_str) == p.get("assetId").and_then(Value::as_str)
        && same("inPoint", s.in_point)
        && same("outPoint", s.out_point)
        && same("loops", f64::from(s.loops))
        && same("stopFrame", f64::from(s.stop))
        && same("frameRate", fps))
}

/// 07 §15.4's `Placement`.
pub(crate) fn placement_json(cx: &Cx, element: &Id, p: &Value, fps: f64) -> Value {
    let s = span_of(p);
    let asset = asset_of(p);
    let record = cx.document().ok().and_then(|d| d.project().assets().iter().find(|a| a.id().as_str() == asset));
    let asset_name = record.map(|a| a.name().clone());
    // Missing while the document does not hold the bytes its record names (C81A-R2-01), whatever the session decoded.
    let missing = record.is_none_or(|a| !super::sound_asset::present(cx.session(), a));
    json!({
        "placementId": id_of(p),
        "elementId": element.as_str(),
        "assetId": asset,
        "assetName": asset_name,
        "startFrame": s.start,
        "stopFrame": s.stop,
        "naturalEndFrame": s.natural_end(fps),
        "inPoint": s.in_point,
        "outPoint": s.out_point,
        "loops": s.loops,
        "volume": p.get("volume").cloned().unwrap_or(json!(0)),
        "envelope": p.get("envelope").cloned().unwrap_or(json!([])),
        "durationSec": s.played(),
        "hasLipSync": p.get("mouthTrack").is_some_and(Value::is_object),
        "lipSyncStale": track_stale(p, fps),
        "missing": missing,
    })
}

/// The element and placement a placement reference names: looked up in the editor's working copy first (a placement
/// the editor's split made exists only there), then in the document.
///
/// # Errors
/// `sound.placementNotFound`.
pub(crate) fn find_placement(cx: &Cx, r: &str, pointer: &str) -> Result<(Id, String), CommandError> {
    if let Some(ed) = cx.session().audio.editor.as_ref()
        && ed.placements.iter().any(|p| id_of(p) == r)
    {
        return Ok((Id::parse(&ed.element).map_err(internal)?, r.to_owned()));
    }
    let key = cx.resolve_as(r, ObjectType::SoundPlacement).map_err(|_| no_placement(r, pointer))?;
    let doc = cx.document()?;
    let Some(EntryKey::Element(element)) = doc.locate(&key).map(|l| l.entry.clone()) else {
        return Err(no_placement(r, pointer));
    };
    Ok((element, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, start: u32, stop: u32) -> Value {
        new_placement(
            id,
            "as_1",
            &Span { start, stop, in_point: 0.0, out_point: f64::from(stop - start + 1) / 24.0, loops: 1 },
        )
    }

    fn ids() -> impl FnMut() -> Result<String, CommandError> {
        let mut n = 0;
        move || {
            n += 1;
            Ok(format!("pl_new{n}"))
        }
    }

    #[test]
    fn reject_names_the_conflicts() {
        let list = vec![p("a", 1, 10), p("b", 20, 30)];
        let e = place(list.clone(), p("n", 5, 9), OnOverlap::Reject, 24.0, &mut ids()).err();
        assert_eq!(e.map(|e| e.code), Some("sound.overlap".to_owned()));
        let (out, s) = place(list, p("n", 11, 15), OnOverlap::Reject, 24.0, &mut ids()).unwrap_or_default_pair();
        assert_eq!(((s.start, s.stop), out.len()), ((11, 15), 3));
    }

    #[test]
    fn insert_shift_splits_the_placement_it_falls_in_and_moves_the_rest() {
        let list = vec![p("a", 1, 10), p("b", 20, 30)];
        let new = p("n", 5, 9);
        let (out, s) = place(list, new, OnOverlap::InsertShift, 24.0, &mut ids()).unwrap_or_default_pair();
        assert_eq!((s.start, s.stop), (5, 9));
        let spans: Vec<(String, u32, u32)> =
            out.iter().map(|v| (id_of(v), span_of(v).start, span_of(v).stop)).collect();
        assert_eq!(
            spans,
            vec![("a".into(), 1, 4), ("n".into(), 5, 9), ("pl_new1".into(), 10, 15), ("b".into(), 25, 35)]
        );
        // The tail plays the audio from frame 5 of the original: in-point 4 frames later.
        assert!((span_of(&out[2]).in_point - 4.0 / 24.0).abs() < 1e-12);
    }

    #[test]
    fn clamp_stops_at_the_neighbour() {
        let list = vec![p("a", 1, 10), p("b", 20, 30)];
        let moving = p("m", 8, 12);
        let (_, s) = place(list, moving, OnOverlap::Clamp, 24.0, &mut ids()).unwrap_or_default_pair();
        assert_eq!((s.start, s.stop), (11, 15));
    }

    #[test]
    fn a_move_keeps_the_track_fresh_and_a_trim_resizes_it() {
        let mut v = p("a", 1, 4);
        if let Some(m) = v.as_object_mut() {
            m.insert(
                "mouthTrack".into(),
                json!({"mouths": "ABCD", "manual": [{"from": 2, "to": 4}], "labels": {"4": "D"}, "source": "explicit",
                       "producedFor": {"assetId": "as_1", "inPoint": 0.0, "outPoint": 4.0 / 24.0, "loops": 1,
                                       "stopFrame": 4, "frameRate": 24.0}}),
            );
        }
        assert!(!track_stale(&v, 24.0));
        let moved = Span { start: 11, stop: 14, ..span_of(&v) };
        set_span(&mut v, &moved);
        assert!(!track_stale(&v, 24.0), "a move keeps the track fresh");
        let trimmed = Span { stop: 12, ..span_of(&v) };
        set_span(&mut v, &trimmed);
        assert_eq!(v.pointer("/mouthTrack/mouths"), Some(&json!("AB")));
        assert_eq!(v.pointer("/mouthTrack/manual"), Some(&json!([{"from": 2, "to": 2}])));
        assert_eq!(v.pointer("/mouthTrack/labels"), Some(&json!({})));
        assert!(track_stale(&v, 24.0));
        let longer = Span { stop: 15, ..span_of(&v) };
        set_span(&mut v, &longer);
        assert_eq!(v.pointer("/mouthTrack/mouths"), Some(&json!("ABXXX")));
    }

    #[test]
    fn a_split_slices_the_track_and_copies_the_envelope() {
        let mut v = p("a", 1, 6);
        if let Some(m) = v.as_object_mut() {
            m.insert("envelope".into(), json!([{"time": 0.1, "left": 0.5, "right": 0.5}]));
            m.insert(
                "mouthTrack".into(),
                json!({"mouths": "ABCDEF", "manual": [{"from": 3, "to": 5}], "labels": {"5": "E"}, "source": "explicit",
                       "producedFor": {"assetId": "as_1", "inPoint": 0.0, "outPoint": 0.25, "loops": 1,
                                       "stopFrame": 6, "frameRate": 24.0}}),
            );
        }
        let (head, tails) = split_value(&v, 4, 24.0, &mut ids()).unwrap_or((Value::Null, Vec::new()));
        assert_eq!(head.pointer("/mouthTrack/mouths"), Some(&json!("ABC")));
        assert_eq!(head.pointer("/mouthTrack/manual"), Some(&json!([{"from": 3, "to": 3}])));
        assert_eq!(tails.len(), 1);
        assert_eq!(tails[0].pointer("/mouthTrack/mouths"), Some(&json!("DEF")));
        assert_eq!(tails[0].pointer("/mouthTrack/manual"), Some(&json!([{"from": 1, "to": 2}])));
        assert_eq!(tails[0].pointer("/mouthTrack/labels"), Some(&json!({"2": "E"})));
        assert_eq!(tails[0].get("envelope"), v.get("envelope"));
        assert!(split_value(&v, 1, 24.0, &mut ids()).is_err());
        assert!(split_value(&v, 7, 24.0, &mut ids()).is_err());
    }

    trait OrDefault {
        fn unwrap_or_default_pair(self) -> (Vec<Value>, Span);
    }
    impl OrDefault for Result<(Vec<Value>, Span), CommandError> {
        fn unwrap_or_default_pair(self) -> (Vec<Value>, Span) {
            self.unwrap_or((Vec::new(), Span { start: 0, stop: 0, in_point: 0.0, out_point: 0.0, loops: 0 }))
        }
    }
}
