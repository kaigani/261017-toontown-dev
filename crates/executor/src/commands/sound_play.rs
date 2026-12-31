//! One-shot sound playback without the picture (07 §15.1 `sound.play`, `sound.stop`; design note 1 §8): one placement,
//! one element's mix, an asset or a scene's mix, between two frames, once or looped. The handler only records what
//! should sound in the session; the engine follows it when the call is accepted (`sound_engine::settle`), so a refused
//! or failed call never starts or stops a sound.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tt_audio::source::Source as _;
use tt_model::types::ObjectType;
use tt_registry::{CommandError, command};

use super::sound_asset::loaded_now;
use super::sound_model::{self as sm, Placements, find_placement, sound_element, span_of};
use super::timing::err;
use crate::cx::Cx;
use crate::sound_engine::{self, OneShot, Subject, asset_frames};

/// `sound.deviceUnavailable` (07 line 126).
pub(crate) const DEVICE_UNAVAILABLE: &str = "sound.deviceUnavailable";

/// Tells `sound.deviceUnavailable` once per session when the output cannot play (the first `playback.start` or
/// `sound.play` that meets it); whether the device can play. A person's call also puts it on the window's message line
/// (07 line 126: "the user is informed"); an agent has it in the result's warnings.
pub(crate) fn check_device(cx: &mut Cx) -> bool {
    if sound_engine::device_ready(cx.session_mut()) {
        return true;
    }
    if !cx.session().audio.device_told {
        cx.session_mut().audio.device_told = true;
        cx.warn(
            DEVICE_UNAVAILABLE,
            "no audio output device: playback is silent; import and editing work as usual",
            Vec::new(),
        );
        if matches!(cx.origin(), crate::types::Origin::User) {
            cx.emit(
                "ui.message.shown",
                json!({
                    "messageId": DEVICE_UNAVAILABLE,
                    "severity": "warning",
                    "text": "No audio output device: playback is silent. Import and editing work as usual.",
                    "source": "user",
                    "suppressed": false,
                }),
            );
        }
    }
    false
}

/// `sound.play` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PlayParams {
    /// One placement.
    placement_id: Option<String>,
    /// One element's placements.
    element_id: Option<String>,
    /// An asset on its own, from its start.
    asset_id: Option<String>,
    /// A scene's audible sound elements (the current scene when nothing is given).
    scene_id: Option<String>,
    /// First frame (default: the first the target sounds in).
    from_frame: Option<i64>,
    /// Last frame, inclusive (default: the last the target sounds in).
    to_frame: Option<i64>,
    /// Loop between the two frames until stopped.
    #[serde(default, rename = "loop")]
    looping: bool,
}

/// `{playbackId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlayResult {
    playback_id: String,
}

/// Decodes the sounds the target needs now; a missing one is silent, with the warning `sound.assetMissing` (playback
/// is never refused for a missing file, 07 line 126's rule for a missing device applied to a missing sound). The
/// frames of the first sound when it could be read.
fn ready(cx: &mut Cx, assets: &[String]) -> Result<Option<u64>, CommandError> {
    let mut missing = Vec::new();
    let mut first = None;
    for a in assets {
        match loaded_now(cx, a) {
            Ok(l) => {
                first = first.or(Some((l.source.frames(), l.source.rate())));
            }
            Err(e) if e.code == "sound.assetMissing" => missing.push(a.clone()),
            Err(e) => return Err(e),
        }
    }
    if !missing.is_empty() {
        missing.sort();
        missing.dedup();
        cx.warn("sound.assetMissing", "missing sounds are silent", missing);
    }
    Ok(first.map(|(frames, rate)| frames.saturating_mul(1_000_000) / u64::from(rate.max(1))))
}

/// A frame parameter in `1..=MAX_FRAMES`.
fn frame(v: i64, pointer: &str) -> Result<u32, CommandError> {
    u32::try_from(v).ok().filter(|f| *f >= 1 && *f <= tt_audio::timing::MAX_FRAMES).ok_or_else(|| {
        sm::out_of_range(pointer, "a frame from 1", json!({ "minimum": 1, "maximum": tt_audio::timing::MAX_FRAMES }))
    })
}

#[command(
    id = "sound.play",
    kind = ui,
    label = "Play Sound",
    scopes = [ui],
    needs_project,
    example(title = "Hear the current scene's sound without the picture", params = "{}"),
    gui = "the sound element editor's transports and the Properties sound panel's Play button (M8 C8.1b)",
)]
pub(crate) fn sound_play(cx: &mut Cx, p: PlayParams) -> Result<PlayResult, CommandError> {
    let given = [&p.placement_id, &p.element_id, &p.asset_id, &p.scene_id].iter().filter(|x| x.is_some()).count();
    if given > 1 {
        return Err(err(
            tt_registry::codes::ARG_INVALID,
            "give one of placementId, elementId, assetId and sceneId",
            json!({ "pointer": "" }),
        ));
    }
    let (subject, first, last) = if let Some(r) = &p.placement_id {
        let (element, id) = find_placement(cx, r, "/placementId")?;
        let ps = Placements::read(cx, &element)?;
        let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(r, "/placementId"))?;
        let placement = &ps.list[i];
        ready(cx, &[sm::asset_of(placement)])?;
        let s = span_of(placement);
        (Subject::Placement { element, id }, s.start, s.stop)
    } else if let Some(r) = &p.element_id {
        let e = sound_element(cx, r, "/elementId")?;
        let list = Placements::read(cx, &e)?.list;
        ready(cx, &list.iter().map(sm::asset_of).collect::<Vec<_>>())?;
        let first = list.iter().map(|q| span_of(q).start).min().unwrap_or(1);
        let last = list.iter().map(|q| span_of(q).stop).max().unwrap_or(1).max(first);
        (Subject::Element(e), first, last)
    } else if let Some(r) = &p.asset_id {
        let id = cx.resolve_as(r, ObjectType::Asset)?;
        let micros = ready(cx, &[id.as_str().to_owned()])?.unwrap_or(0);
        let fps = sm::fps(cx.document()?);
        (Subject::Asset(id.as_str().to_owned()), 1, asset_frames(micros as f64 / 1e6, fps))
    } else {
        let scene = super::timing::scene_id(cx, p.scene_id.as_deref())?;
        let mut assets = Vec::new();
        for e in sound_engine::audible(cx.session(), &scene) {
            assets.extend(Placements::read(cx, &e)?.list.iter().map(sm::asset_of));
        }
        ready(cx, &assets)?;
        let doc = cx.document()?;
        let len = doc.scene(&scene).map_or(1, |s| doc.scene_length(s));
        (Subject::Scene(scene), 1, u32::try_from(len).unwrap_or(u32::MAX).max(1))
    };
    let from = p.from_frame.map(|f| frame(f, "/fromFrame")).transpose()?.unwrap_or(first);
    let to = p.to_frame.map(|f| frame(f, "/toFrame")).transpose()?.unwrap_or(last.max(from));
    if to < from {
        return Err(sm::out_of_range("/toFrame", "toFrame is before fromFrame", json!({ "minimum": from })));
    }
    // D12: a new playback stops the others; the picture's playback stops too (one sound at a time).
    if cx.session().timeline.playback.playing {
        super::playback::playback_stop(cx, super::common::NoParams {})?;
    }
    check_device(cx);
    let serial = cx.session().audio.oneshot_serial + 1;
    let a = &mut cx.session_mut().audio;
    a.oneshot_serial = serial;
    a.oneshot = Some(OneShot { serial, subject, from, to, looping: p.looping });
    Ok(PlayResult { playback_id: format!("sound-playback-{serial}") })
}

/// `sound.stop` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StopParams {
    /// One playback (`sound.play`'s `playbackId`); an ended or unknown one is already stopped.
    playback_id: Option<String>,
    /// Every one-shot playback (the default when no `playbackId` is given).
    #[serde(default = "yes")]
    all: bool,
}

fn yes() -> bool {
    true
}

/// `{}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct StopResult {}

#[command(
    id = "sound.stop",
    kind = ui,
    label = "Stop Sound",
    scopes = [ui],
    needs_project,
    example(title = "Stop every one-shot sound", params = "{}"),
    gui = "Esc while a one-shot sound plays, and the sound element editor's transports (M8 C8.1b)",
)]
pub(crate) fn sound_stop(cx: &mut Cx, p: StopParams) -> Result<StopResult, CommandError> {
    let now = cx.session().audio.oneshot.as_ref().map(|o| format!("sound-playback-{}", o.serial));
    let stop = match &p.playback_id {
        Some(id) => now.as_deref() == Some(id.as_str()),
        None => p.all,
    };
    if stop {
        cx.session_mut().audio.oneshot = None;
    }
    Ok(StopResult {})
}
