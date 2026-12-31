//! The session's sound state (M8 C8.1a; `reviews/M8-design-audio-engine.md` §9, `reviews/M8-design-sound-kernel.md`
//! §3-§4): the per-user switches of 07 §8.1, the recent sounds, the assets' format as read from their files (10 §4.16's
//! derived `info`, never stored in the document), the decoded sounds in the per-user cache and their peaks (design note
//! 1 §3-§4), the missing assets (MED-03) and the sound element editor's working copy (07 §9.1, §15.1).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tt_audio::pcm_store::{CachedPcm, PcmCache};

use serde_json::{Value, json};

/// The per-user key of Sound Playback (07 §8.1; 01 §7.3 has none: SI-282).
pub(crate) const PLAYBACK_SETTING: &str = "sound.playback";
/// The per-user key of Sound Scrubbing.
pub(crate) const SCRUBBING_SETTING: &str = "sound.scrubbing";
/// The per-user key of Waveform Display (one state with `timeline.soundWaveforms.set`, E-4).
pub(crate) const WAVEFORMS_SETTING: &str = "sound.waveforms";
/// The per-user key of the recently imported sounds (07 §4.1, `sound.recent.list`).
pub(crate) const RECENT_SETTING: &str = "sound.recent";
/// Most recent sounds kept (`sound.recent.list`'s `limit` is 1 to 50).
pub(crate) const RECENT_MAX: usize = 50;

/// An asset's format, read from its file (10 §4.16 `info`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AssetInfo {
    /// The container or codec name (`wav`, `aiff`, `mp3`, …).
    pub format: String,
    /// Channels as stored after the import's down-mix (1 or 2).
    pub channels: u32,
    /// Bits per sample of an uncompressed source; `None` for compressed ones.
    pub bit_depth: Option<u32>,
    /// Samples per second.
    pub sample_rate: u32,
    /// Length in seconds.
    pub duration: f64,
    /// Bytes of the file.
    pub file_size: u64,
}

/// One recently imported sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recent {
    /// The path imported.
    pub path: String,
    /// Its file name.
    pub name: String,
}

/// The sound element editor's session (07 §9; design note 2 §4).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Editor {
    /// The editor's number (`editorId`).
    pub serial: u64,
    /// The element being edited.
    pub element: String,
    /// The working copy of the element's placements (full placement objects, sorted by start frame).
    pub placements: Vec<Value>,
    /// The working copy of the element's streamed flag.
    pub streamed: bool,
    /// Whether the copy differs from what was opened.
    pub dirty: bool,
    /// The selected placement (the current sound).
    pub selected: Option<String>,
    /// The editor's current frame.
    pub current_frame: u32,
    /// Zoom 0-100 (07 §9.4).
    pub zoom: u32,
    /// Scrubbing in the editor.
    pub scrubbing: bool,
    /// The element transport's loop toggle.
    pub looping: bool,
    /// The current-sound panel's playback pointer, in source seconds of the selected placement (`None`: its
    /// in-point; 07 §9.3).
    pub pointer: Option<f64>,
}

impl Editor {
    /// `sound.editor.state.get`'s answer.
    pub(crate) fn state(&self) -> Value {
        json!({
            "open": true,
            "elementId": self.element,
            "selectedPlacementId": self.selected,
            "currentFrame": self.current_frame,
            "zoom": self.zoom,
            "scrubbing": self.scrubbing,
            "loop": self.looping,
            "dirty": self.dirty,
            "pointer": self.pointer_shown(),
        })
    }

    /// The selected placement of the working copy.
    pub(crate) fn selected_placement(&self) -> Option<&Value> {
        let sel = self.selected.as_deref()?;
        self.placements.iter().find(|v| crate::commands::sound_model::id_of(v) == sel)
    }

    /// The playback pointer shown: the one set, else the selected placement's in-point (`None` with no selection).
    pub(crate) fn pointer_shown(&self) -> Option<f64> {
        let p = self.selected_placement()?;
        Some(self.pointer.unwrap_or_else(|| crate::commands::sound_model::span_of(p).in_point))
    }
}

/// A decoded sound, ready for the mixer (its peaks are kept beside it in the per-user cache, for the window's pictures).
#[derive(Clone)]
pub(crate) struct Loaded {
    /// The decoded frames in the per-user cache.
    pub source: Arc<CachedPcm>,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use tt_audio::source::Source as _;
        f.debug_struct("Loaded").field("frames", &self.source.frames()).field("rate", &self.source.rate()).finish()
    }
}

/// The session's sound state.
#[derive(Debug, Clone)]
pub(crate) struct AudioSession {
    /// Sound during interactive playback (07 §8.1, default on).
    pub playback: bool,
    /// Timeline sound scrubbing (default off).
    pub scrubbing: bool,
    /// Waveforms in the Timeline and the Exposure Sheet (default on).
    pub waveforms: bool,
    /// Recently imported sounds, newest first.
    pub recent: Vec<Recent>,
    /// Each asset's format, by asset id, once its file has been read.
    pub assets: BTreeMap<String, AssetInfo>,
    /// The sound element editor, when open.
    pub editor: Option<Editor>,
    /// The last editor number given.
    pub editor_serial: u64,
    /// The output device's name; `None` until the audio engine opens one (design note 1).
    pub device: Option<String>,
    /// The per-user cache of decoded sound (`None` in a session made without an executor: a temporary one is used).
    pub cache: Option<PcmCache>,
    /// Decoded sounds by the SHA-256 of their bytes.
    pub loaded: BTreeMap<String, Loaded>,
    /// Sounds being decoded in the background, by SHA-256.
    pub building: BTreeSet<String>,
    /// Sound assets of the open project whose bytes cannot be found (MED-03), by asset id.
    pub missing: BTreeSet<String>,
    /// The output and its feeder (`None` in a session made without an executor: silent).
    pub engine: Option<Arc<crate::sound_engine::Engine>>,
    /// The one-shot playback wanted (`sound.play`), until `sound.stop`, another `sound.play` or `playback.start`.
    pub oneshot: Option<crate::sound_engine::OneShot>,
    /// The last one-shot number given.
    pub oneshot_serial: u64,
    /// `sound.deviceUnavailable` was told in this session (07 line 126: once per session).
    pub device_told: bool,
    /// Whether the window was last told a one-shot plays (`shell.soundOneShot`: its Escape stops it, 07 D12).
    pub oneshot_told: bool,
    /// A continuous-scrubbing slice the editor asked for (07 §8.3, §9.4): what to hear and the mix sample it is
    /// centred on; played and cleared by the next settle.
    pub editor_scrub: Option<(crate::sound_engine::Subject, u64)>,
}

impl Default for AudioSession {
    fn default() -> Self {
        Self {
            playback: true,
            scrubbing: false,
            waveforms: true,
            recent: Vec::new(),
            assets: BTreeMap::new(),
            editor: None,
            editor_serial: 0,
            device: None,
            cache: None,
            loaded: BTreeMap::new(),
            building: BTreeSet::new(),
            missing: BTreeSet::new(),
            engine: None,
            oneshot: None,
            oneshot_serial: 0,
            device_told: false,
            oneshot_told: false,
            editor_scrub: None,
        }
    }
}

impl AudioSession {
    /// The switches and recent list as saved at the last run.
    pub(crate) fn from_settings(last_used: &serde_json::Map<String, Value>) -> Self {
        let flag = |k: &str, d: bool| last_used.get(k).and_then(Value::as_bool).unwrap_or(d);
        let recent = last_used
            .get(RECENT_SETTING)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|it| {
                        let path = it.get("path")?.as_str()?.to_owned();
                        let name = it.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                        Some(Recent { path, name })
                    })
                    .take(RECENT_MAX)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            playback: flag(PLAYBACK_SETTING, true),
            scrubbing: flag(SCRUBBING_SETTING, false),
            waveforms: flag(WAVEFORMS_SETTING, true),
            recent,
            ..Self::default()
        }
    }

    /// Scrubbing is effective only while sound playback is on (07 line 314).
    pub(crate) fn scrubbing_effective(&self) -> bool {
        self.scrubbing && self.playback
    }
}

/// The per-user cache folder of decoded sound: `<per-user root>/Cache/pcm` beside the settings folder, or under this
/// executor's own temporary root.
pub(crate) fn pcm_dir(env: &crate::store::Env) -> std::path::PathBuf {
    match (&env.owned_root, env.dirs.settings.parent()) {
        // Beside the session cache (`<root>/Cache`), never in it: a project's close empties that folder, and the PCM
        // cache serves every project (round 1: the folder-bound test found it emptied).
        (Some(root), _) => root.join("pcm"),
        (None, Some(parent)) => parent.join("Cache").join("pcm"),
        (None, None) => env.cache.join("pcm"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switches_default_as_07_says_and_follow_the_saved_values() {
        let d = AudioSession::from_settings(&serde_json::Map::new());
        assert!(d.playback && !d.scrubbing && d.waveforms);
        let mut m = serde_json::Map::new();
        m.insert(PLAYBACK_SETTING.into(), json!(false));
        m.insert(SCRUBBING_SETTING.into(), json!(true));
        m.insert(WAVEFORMS_SETTING.into(), json!(false));
        let s = AudioSession::from_settings(&m);
        assert!(!s.playback && s.scrubbing && !s.waveforms);
        assert!(!s.scrubbing_effective());
    }
}
