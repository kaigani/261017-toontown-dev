//! Sound files and assets (07 §2, §4.1, §15.2; M8 C8.1a, design note 1 §3, design note 2 §3): `sound.asset.probe`,
//! `sound.asset.import`, `sound.import`, `sound.asset.list`, `sound.asset.get`, `sound.asset.relink`,
//! `sound.placement.add`, and the events `sound.asset.missing` and `sound.waveform.ready`.
//!
//! A file is read, hashed and decoded (into the per-user cache, with its peaks) before the call reaches the document
//! thread when it can be ([`PreparedSounds`], as palette files are: ruling G-11), else by the handler with the same
//! result. The document thread only adds the asset record, the package entry and the placement. At open, each sound
//! asset's format is read from its bytes' header, a missing one is announced (`sound.asset.missing`, MED-03), and a
//! sound not yet in the per-user cache is decoded in the background (`sound.waveform.ready` follows).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_audio::decode::{self, DecodeError, Tee};
use tt_audio::pcm_store::PcmCache;
use tt_audio::peaks::PeaksBuilder;
use tt_audio::probe::{self, Probe};
use tt_audio::source::Source;
use tt_audio::timing::{MAX_FRAMES, Span};
use tt_model::document::{Document, EntryKey};
use tt_model::entities::asset::{AssetKind, AssetStorage};
use tt_model::entities::element::ElementType;
use tt_model::id::Id;
use tt_model::types::ObjectType;
use tt_registry::{CommandError, command};

use super::common::{NoParams, event_not_invocable};
use super::sound_model::{self as sm, OnOverlap, Placements, fps, id_of, new_placement, sound_element, span_of};
use super::timing::{err, internal, op};
use crate::audio::{AssetInfo, Loaded, RECENT_MAX, RECENT_SETTING, Recent};
use crate::cx::{Cx, Effect, SettingsChange};
use crate::session::Session;

// ----- reading and decoding a file -------------------------------------------------------------------------------------

/// The first bytes read for a probe (the rest of the file is counted, not read).
const PROBE_HEAD: u64 = 1 << 20;

/// The per-user cache of the session (a session made without an executor uses one in the temporary folder).
pub(crate) fn cache_of(s: &Session) -> PcmCache {
    s.audio.cache.clone().unwrap_or_else(|| {
        PcmCache::new(std::env::temp_dir().join(format!("tt-pcm-unattached-{}", std::process::id())))
    })
}

/// A decode refusal as a command error.
pub(crate) fn decode_error(e: &DecodeError, path: &str) -> CommandError {
    let hint = match e {
        DecodeError::Unsupported(_) => "use WAV, AIFF, MP3, M4A (AAC), AU, FLAC or Ogg Vorbis (07 §2.1)",
        DecodeError::Failed(_) => "the file is damaged; export it again from the program that made it",
        DecodeError::TooLarge(_) => "shorten the sound or split it into parts",
    };
    CommandError::with_details(e.code(), e.to_string(), json!({ "path": path })).hint(hint)
}

/// `sound.fileNotFound`.
fn not_found(path: &str) -> CommandError {
    CommandError::with_details("sound.fileNotFound", format!("no file at `{path}`"), json!({ "path": path }))
        .hint("check the path; it must name a file, not a folder")
}

/// What watches a preparation on the caller's thread (F-134; design note 1 §3.6): the caller's cancellation, seen
/// between chunks of the read and blocks of the decode, and where its progress (0..1) is told. The handler's own
/// preparation (a call without a handle) has neither.
pub(crate) struct Watch<'a> {
    /// Whether the caller cancelled its request.
    pub cancelled: &'a dyn Fn() -> bool,
    /// Told the fraction done.
    pub progress: &'a dyn Fn(f64),
}

impl Watch<'_> {
    /// No caller to tell or to listen to.
    pub(crate) const NONE: Watch<'static> = Watch { cancelled: &|| false, progress: &|_| {} };
}

/// The share of a preparation's progress that reading and hashing the file takes; decoding takes the rest.
const READ_SHARE: f64 = 0.25;
/// The chunk the file is read and hashed in, between two looks at the caller's cancellation.
const READ_CHUNK: usize = 8 << 20;

/// The decode's sink seen by a [`Watch`]: the frames so far against the probe's count, and the caller's cancellation
/// (which ends the decode; `stopped` tells the preparation it was that and not the file).
struct Watched<'a, 'w> {
    inner: &'a mut dyn decode::Sink,
    watch: &'a Watch<'w>,
    expected: f64,
    channels: usize,
    frames: u64,
    stopped: bool,
}

impl decode::Sink for Watched<'_, '_> {
    fn begin(&mut self, stream: &decode::Stream) -> Result<(), DecodeError> {
        self.channels = usize::from(stream.channels.max(1));
        self.inner.begin(stream)
    }

    fn frames(&mut self, interleaved: &[f32]) -> Result<(), DecodeError> {
        if (self.watch.cancelled)() {
            self.stopped = true;
            return Err(DecodeError::Failed("the import was cancelled".into()));
        }
        self.frames += (interleaved.len() / self.channels.max(1)) as u64;
        if self.expected > 0.0 {
            let done = (self.frames as f64 / self.expected).min(1.0);
            (self.watch.progress)(READ_SHARE + (1.0 - READ_SHARE) * done);
        }
        self.inner.frames(interleaved)
    }
}

/// How a watched decode ended.
pub(crate) enum Decoded {
    /// Decoded (or found in the cache).
    Done(Loaded),
    /// The decoder's refusal.
    Refused(DecodeError),
    /// The caller cancelled it.
    Cancelled,
}

/// Decodes bytes into the cache (or finds them there) and answers the decoded sound.
///
/// # Errors
/// The decoder's refusal.
pub(crate) fn decode_bytes(bytes: Arc<[u8]>, sha256: &str, cache: &PcmCache) -> Result<Loaded, DecodeError> {
    match decode_watched(bytes, sha256, cache, 0.0, &Watch::NONE) {
        Decoded::Done(l) => Ok(l),
        Decoded::Refused(e) => Err(e),
        Decoded::Cancelled => Err(DecodeError::Failed("the import was cancelled".into())),
    }
}

/// [`decode_bytes`] watched: `expected` is the probe's frame count (0 when unknown: no progress is told).
fn decode_watched(bytes: Arc<[u8]>, sha256: &str, cache: &PcmCache, expected: f64, watch: &Watch<'_>) -> Decoded {
    match decode_inner(bytes, sha256, cache, expected, watch) {
        Ok(l) => Decoded::Done(l),
        Err((_, true)) => Decoded::Cancelled,
        Err((e, false)) => Decoded::Refused(e),
    }
}

fn decode_inner(
    bytes: Arc<[u8]>,
    sha256: &str,
    cache: &PcmCache,
    expected: f64,
    watch: &Watch<'_>,
) -> Result<Loaded, (DecodeError, bool)> {
    if let (Some(source), Some(_)) = (cache.open(sha256), cache.peaks(sha256)) {
        return Ok(Loaded { source });
    }
    let io = |e: std::io::Error| (DecodeError::Failed(format!("the decoded sound could not be cached: {e}")), false);
    let mut writer = cache.writer(sha256).map_err(io)?;
    let mut peaks = PeaksBuilder::default();
    let mut tee = Tee(&mut writer, &mut peaks);
    let mut watched = Watched { inner: &mut tee, watch, expected, channels: 1, frames: 0, stopped: false };
    let decoded = decode::decode_into(bytes, &mut watched);
    let stopped = watched.stopped;
    // A cancelled decode leaves no cache entry: its writer is dropped unfinished.
    let summary = decoded.map_err(|e| (e, stopped))?;
    writer.set_repaired(summary.repaired);
    writer.finish().map_err(io)?;
    let peaks = peaks.finish();
    cache.put_peaks(sha256, &peaks).map_err(io)?;
    let source =
        cache.open(sha256).ok_or_else(|| (DecodeError::Failed("the cached sound could not be read".into()), false))?;
    // The folder's bound after each write, never removing what was just written (C81A-R1S-03).
    cache.keep(sha256);
    cache.bound_folder();
    Ok(Loaded { source })
}

/// A sound file read, hashed and decoded: everything an import needs that does not depend on the document.
pub(crate) struct SoundFile {
    path: PathBuf,
    name: String,
    bytes: Arc<[u8]>,
    sha256: String,
    probe: Probe,
    loaded: Loaded,
}

impl std::fmt::Debug for SoundFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundFile").field("path", &self.path).field("sha256", &self.sha256).finish_non_exhaustive()
    }
}

impl SoundFile {
    /// The asset's format as read from the file.
    fn info(&self) -> AssetInfo {
        info_of(&self.probe, &self.loaded)
    }

    /// Duration in seconds (frames decoded over the rate).
    fn duration(&self) -> f64 {
        self.loaded.source.frames() as f64 / f64::from(self.loaded.source.rate().max(1))
    }

    /// D1: over an hour or 2 GB decoded.
    fn exceeds_limit(&self) -> bool {
        let bytes = self.loaded.source.frames() * u64::from(self.loaded.source.channels()) * 4;
        self.duration() > decode::WARN_SECONDS || bytes > decode::WARN_DECODED_BYTES
    }
}

/// The format of a decoded sound with its probe.
fn info_of(probe: &Probe, loaded: &Loaded) -> AssetInfo {
    let src = &loaded.source;
    AssetInfo {
        format: probe.stream.format.name().to_owned(),
        channels: u32::from(src.channels()),
        bit_depth: probe.stream.bit_depth,
        sample_rate: src.rate(),
        duration: src.frames() as f64 / f64::from(src.rate().max(1)),
        file_size: probe.file_size,
    }
}

/// Reads, hashes and decodes the sound file at `path` (already absolute and allowed).
///
/// # Errors
/// `sound.fileNotFound`, `sound.formatUnsupported`, `sound.importFailed`, `sound.tooLarge` (past the hard bound).
pub(crate) fn prepare(path: &Path, cache: &PcmCache) -> Result<SoundFile, CommandError> {
    prepare_watched(path, cache, &Watch::NONE)
}

/// The caller cancelled the import while its file was read or decoded (the error a cancelled request answers).
fn import_cancelled() -> CommandError {
    CommandError::with_details(
        tt_registry::codes::COMMAND_TIMEOUT,
        "the import was not run: its caller cancelled the request",
        json!({ "reason": "cancelled" }),
    )
}

/// [`prepare`] watched by its caller (F-134): the file read and hashed in chunks, then decoded, its progress told and
/// its caller's cancellation seen between chunks and blocks.
///
/// # Errors
/// As [`prepare`]; `command.timeout` with `reason: "cancelled"` when the caller cancelled.
pub(crate) fn prepare_watched(path: &Path, cache: &PcmCache, watch: &Watch<'_>) -> Result<SoundFile, CommandError> {
    use sha2::Digest as _;
    use std::io::Read as _;
    let shown = path.display().to_string();
    let meta = std::fs::metadata(path).map_err(|_| not_found(&shown))?;
    if !meta.is_file() {
        return Err(not_found(&shown));
    }
    if meta.len() > decode::MAX_FILE_BYTES {
        return Err(decode_error(&DecodeError::TooLarge("the file is larger than 8 GiB".into()), &shown));
    }
    let unreadable = |e: std::io::Error| {
        CommandError::with_details(
            "sound.importFailed",
            format!("the file cannot be read: {e}"),
            json!({ "path": shown }),
        )
    };
    // Read and hashed in chunks; the buffer grows with what was read (the size is a hint, bounded above).
    let mut file = std::fs::File::open(path).map_err(unreadable)?;
    let total = meta.len();
    let mut data: Vec<u8> = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    let mut hasher = sha2::Sha256::new();
    let mut chunk = vec![0u8; READ_CHUNK];
    loop {
        if (watch.cancelled)() {
            return Err(import_cancelled());
        }
        let n = file.read(&mut chunk).map_err(unreadable)?;
        if n == 0 {
            break;
        }
        let part = chunk.get(..n).unwrap_or_default();
        hasher.update(part);
        data.extend_from_slice(part);
        if data.len() as u64 > decode::MAX_FILE_BYTES {
            return Err(decode_error(&DecodeError::TooLarge("the file is larger than 8 GiB".into()), &shown));
        }
        if total > 0 {
            (watch.progress)(READ_SHARE * (data.len() as f64 / total as f64).min(1.0));
        }
    }
    let sha256: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let bytes: Arc<[u8]> = data.into();
    let probe = probe::probe(bytes.clone(), bytes.len() as u64).map_err(|e| decode_error(&e, &shown))?;
    let expected = probe.duration * f64::from(probe.stream.rate);
    let loaded = match decode_watched(bytes.clone(), &sha256, cache, expected, watch) {
        Decoded::Done(l) => l,
        Decoded::Refused(e) => return Err(decode_error(&e, &shown)),
        Decoded::Cancelled => return Err(import_cancelled()),
    };
    (watch.progress)(1.0);
    let name = path.file_name().map_or_else(|| "Sound".to_owned(), |n| n.to_string_lossy().into_owned());
    Ok(SoundFile { path: path.to_path_buf(), name, bytes, sha256, probe, loaded })
}

// ----- files prepared before the document thread (ruling G-11) -----------------------------------------------------------

/// One prepared file: its number, its path and the preparation's outcome.
type PreparedEntry = (u64, PathBuf, Result<SoundFile, CommandError>);

/// Sound files prepared on the caller's thread before the import reaches the document thread, each belonging to the call
/// that prepared it, by number (ruling G-13 item 4). An entry stays until its own call takes it or returns (then it is
/// discarded): none is dropped for its size or for later callers, so a call made through the handle never reads or
/// decodes its file on the document thread (C81A-R1S-01). The entries are as many as the callers waiting, and each
/// holds what its caller had already read. Only a call made without a preparation (a step of a batch, a call without
/// a handle) prepares the file in its handler. Nothing in an entry depends on the document.
#[derive(Debug, Default)]
pub struct PreparedSounds {
    entries: std::sync::Mutex<Vec<PreparedEntry>>,
    next: AtomicU64,
    running: std::sync::Mutex<Option<u64>>,
    /// The progress (0..1) of each preparation running now that its caller named (`progress_key`), by that name.
    progress: std::sync::Mutex<BTreeMap<String, f64>>,
}

impl PreparedSounds {
    /// Tells the progress of the preparation named `key`.
    pub(crate) fn set_progress(&self, key: &str, fraction: f64) {
        self.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.to_owned(), fraction);
    }

    /// The preparation named `key` is over.
    pub(crate) fn end_progress(&self, key: &str) {
        self.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(key);
    }

    /// The progress of the preparation named `key`, while it runs.
    pub(crate) fn progress_of(&self, key: &str) -> Option<f64> {
        self.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(key).copied()
    }

    /// Keeps a prepared file; answers its number.
    pub(crate) fn put(&self, path: PathBuf, prepared: Result<SoundFile, CommandError>) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((id, path, prepared));
        id
    }

    /// The document thread is about to run the call numbered `id`, or has run it (`None`).
    pub(crate) fn select(&self, id: Option<u64>) {
        *self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = id;
    }

    /// The running call's own prepared file of `path`, taken.
    fn take(&self, path: &Path) -> Option<Result<SoundFile, CommandError>> {
        let id = (*self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner))?;
        let mut all = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = all.iter().position(|(i, p, _)| *i == id && p == path)?;
        Some(all.remove(at).2)
    }

    /// Drops a prepared file its call did not take.
    pub(crate) fn discard(&self, id: u64) {
        self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(i, _, _)| *i != id);
    }

    /// How many prepared files are kept now.
    #[cfg(feature = "test-hooks")]
    #[must_use]
    pub fn held(&self) -> usize {
        self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len()
    }
}

/// The commands whose file is prepared before the document thread.
pub(crate) const PREPARED_COMMANDS: &[&str] = &["sound.import", "sound.asset.import", "sound.asset.relink"];

/// The file of the running call: prepared before, else here.
fn take_or_prepare(cx: &Cx, path: &Path) -> Result<SoundFile, CommandError> {
    match cx.session().sounds.take(path) {
        Some(done) => done,
        None => {
            #[cfg(feature = "test-hooks")]
            PREPARED_HERE.fetch_add(1, Ordering::Relaxed);
            prepare(path, &cache_of(cx.session()))
        }
    }
}

/// How many sound files were prepared by their handler (on the document thread), for the test that a call made through
/// the handle never does (C81A-R1S-01).
#[cfg(feature = "test-hooks")]
pub static PREPARED_HERE: AtomicU64 = AtomicU64::new(0);

// ----- assets in the document ----------------------------------------------------------------------------------------------

/// The sound asset whose bytes have this SHA-256.
fn asset_by_sha(doc: &Document, sha256: &str) -> Option<String> {
    doc.project()
        .assets()
        .iter()
        .find(|a| *a.kind() == AssetKind::Sound && a.sha256() == sha256)
        .map(|a| a.id().as_str().to_owned())
}

/// Adds the file as a sound asset (or finds the asset holding the same bytes, 07 §2.3) and registers its decode in the
/// session. Answers the asset id and whether it was reused.
fn add_asset(cx: &mut Cx, file: &SoundFile) -> Result<(String, bool), CommandError> {
    let doc = cx.document()?;
    let (id, reused) = match asset_by_sha(doc, &file.sha256) {
        Some(id) => (id, true),
        None => {
            let taken: BTreeSet<String> = doc.project().assets().iter().map(|a| a.name().clone()).collect();
            let name = tt_persist::repair::unique_name(ObjectType::Asset, &file.name, &taken);
            let id = cx.new_id(ObjectType::Asset)?.as_str().to_owned();
            let entry = format!("media/{id}.{}", file.probe.stream.format.extension());
            let record = json!({
                "id": id, "type": "asset", "rev": 0, "name": name, "kind": "sound",
                "mediaType": file.probe.stream.format.media_type(), "storage": "embedded", "entry": entry,
                "link": null, "size": file.bytes.len() as u64, "sha256": file.sha256,
                "importedAt": tt_model::value::Timestamp::now(), "sourcePath": file.path.display().to_string(),
            });
            cx.patch_entries(vec![(EntryKey::Project, vec![op("add", "/assets/-", Some(record))])])?;
            if !cx.dry_run() {
                cx.stage_blob(entry, file.bytes.to_vec());
            }
            (id, false)
        }
    };
    if !cx.dry_run() {
        let a = &mut cx.session_mut().audio;
        a.assets.insert(id.clone(), file.info());
        a.loaded.insert(file.sha256.clone(), file.loaded.clone());
        a.missing.remove(&id);
    }
    Ok((id, reused))
}

/// The path joins the recent sounds, newest first, without repeats (07 §4.1).
fn remember_recent(cx: &mut Cx, file: &SoundFile) {
    if cx.dry_run() {
        return;
    }
    let path = file.path.display().to_string();
    let recent = &mut cx.session_mut().audio.recent;
    recent.retain(|r| r.path != path);
    recent.insert(0, Recent { path, name: file.name.clone() });
    recent.truncate(RECENT_MAX);
    let saved: Vec<Value> = recent.iter().map(|r| json!({ "path": r.path, "name": r.name })).collect();
    cx.defer(Effect::Settings(SettingsChange::LastUsed(RECENT_SETTING.to_owned(), Value::Array(saved))));
}

/// D1's warning as a refusal unless `allowLarge` (07 §15.1 "Large-file warning → allowLarge").
fn check_large(file: &SoundFile, allow: bool) -> Result<(), CommandError> {
    if !allow && file.exceeds_limit() {
        return Err(CommandError::with_details(
            "sound.tooLarge",
            format!("the sound is {:.0} minutes long; large sounds use much memory", file.duration() / 60.0),
            json!({ "path": file.path.display().to_string(), "durationSec": file.duration(), "allowLarge": false }),
        )
        .hint("pass allowLarge: true to import it anyway"));
    }
    Ok(())
}

/// Every sound placement of the document, by asset: `(placementId, elementId)`.
fn users(doc: &Document) -> BTreeMap<String, Vec<(String, String)>> {
    let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for e in doc.elements().filter(|e| *e.element_type() == ElementType::Sound) {
        let Ok(j) = doc.entry_raw_json(&EntryKey::Element(e.id().clone())) else { continue };
        for p in j.get("placements").and_then(Value::as_array).into_iter().flatten() {
            out.entry(sm::asset_of(p)).or_default().push((id_of(p), e.id().as_str().to_owned()));
        }
    }
    out
}

// ----- sound.asset.probe ---------------------------------------------------------------------------------------------------

/// `{path}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PathParams {
    /// An absolute path.
    path: String,
}

/// `sound.asset.probe`'s answer.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProbeResult {
    decodable: bool,
    format: Option<String>,
    channels: Option<u32>,
    bit_depth: Option<u32>,
    sample_rate: Option<u32>,
    duration_sec: Option<f64>,
    file_size: u64,
    exceeds_limit: bool,
    /// Why the file cannot be read (`sound.formatUnsupported`, `sound.importFailed`, `sound.tooLarge`); absent when
    /// it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[command(
    id = "sound.asset.probe",
    kind = query,
    label = "Probe a sound file",
    scopes = [read, files_read],
    example(title = "A file's format", params = r#"{"path": "/tmp/line.wav"}"#),
    agent_only = "07 §15.2: an agent inspects a file before importing it; a person sees the format in Properties after the import",
)]
pub(crate) fn sound_asset_probe(cx: &mut Cx, p: PathParams) -> Result<ProbeResult, CommandError> {
    let path = crate::persistence::path_param(cx, &p.path, "/path")?;
    let shown = path.display().to_string();
    let meta = std::fs::metadata(&path).map_err(|_| not_found(&shown))?;
    if !meta.is_file() {
        return Err(not_found(&shown));
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(&path)
        .and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, PROBE_HEAD), &mut head));
    if let Err(e) = read {
        return Err(CommandError::with_details(
            "sound.importFailed",
            format!("the file cannot be read: {e}"),
            json!({ "path": shown }),
        ));
    }
    Ok(match probe::probe(head.into(), meta.len()) {
        Ok(pr) => ProbeResult {
            decodable: true,
            format: Some(pr.stream.format.name().to_owned()),
            channels: Some(u32::from(pr.stream.channels)),
            bit_depth: pr.stream.bit_depth,
            sample_rate: Some(pr.stream.rate),
            duration_sec: Some(pr.duration),
            file_size: meta.len(),
            exceeds_limit: pr.exceeds_limit(),
            reason: None,
        },
        Err(e) => ProbeResult {
            decodable: false,
            format: None,
            channels: None,
            bit_depth: None,
            sample_rate: None,
            duration_sec: None,
            file_size: meta.len(),
            exceeds_limit: e.code() == "sound.tooLarge",
            reason: Some(e.code().to_owned()),
        },
    })
}

// ----- sound.asset.import --------------------------------------------------------------------------------------------------

/// `{path, allowLarge?}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AssetImportParams {
    /// An absolute path.
    path: String,
    /// Import a sound past D1's warning (over an hour or 2 GB decoded).
    #[serde(default)]
    allow_large: bool,
}

/// `{assetId, reusedAsset, durationSec}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetImportResult {
    asset_id: String,
    reused_asset: bool,
    duration_sec: f64,
    warnings: Vec<Value>,
}

/// `sound.sampleRepaired` when the decode replaced non-finite samples (SI-282's interim code).
fn repaired_warning(cx: &mut Cx, file: &SoundFile, asset: &str) {
    if file.loaded.source.repaired() {
        cx.warn(
            "sound.sampleRepaired",
            "samples that were not numbers were replaced by silence",
            vec![asset.to_owned()],
        );
    }
}

#[command(
    id = "sound.asset.import",
    kind = action,
    label = "Import a sound asset",
    scopes = [edit, files_read],
    undo = "Import Sound",
    needs_project,
    example(title = "Add a sound to the project without placing it", params = r#"{"path": "/tmp/line.wav"}"#),
    agent_only = "07 §15.2: a person imports and places in one step (sound.import); an agent may add the asset first",
)]
pub(crate) fn sound_asset_import(cx: &mut Cx, p: AssetImportParams) -> Result<AssetImportResult, CommandError> {
    let path = crate::persistence::path_param(cx, &p.path, "/path")?;
    let file = take_or_prepare(cx, &path)?;
    check_large(&file, p.allow_large)?;
    let (asset_id, reused) = add_asset(cx, &file)?;
    repaired_warning(cx, &file, &asset_id);
    remember_recent(cx, &file);
    let warnings = cx.peek_warnings().into_iter().map(|w| json!(w)).collect();
    Ok(AssetImportResult { asset_id, reused_asset: reused, duration_sec: file.duration(), warnings })
}

// ----- sound.import ----------------------------------------------------------------------------------------------------

/// `onOverlap` of `sound.import` and `sound.placement.add`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AddOverlap {
    /// Split a placement the frame falls in and move the later ones.
    InsertShift,
    /// Refuse.
    Reject,
    /// The first frame at or after `frame` where the whole sound fits.
    NextFree,
}

impl AddOverlap {
    fn mode(self) -> OnOverlap {
        match self {
            Self::InsertShift => OnOverlap::InsertShift,
            Self::Reject => OnOverlap::Reject,
            Self::NextFree => OnOverlap::NextFree,
        }
    }
}

fn insert_shift() -> AddOverlap {
    AddOverlap::InsertShift
}

fn reject() -> AddOverlap {
    AddOverlap::Reject
}

/// `sound.import` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ImportParams {
    /// An absolute path.
    path: String,
    /// The sound element to place it in (default: the selected sound element, else a new one).
    #[serde(default)]
    element_id: Option<String>,
    /// The new element's name (default: the file's name).
    #[serde(default)]
    new_element_name: Option<String>,
    /// The scene of a new element (default: the current scene).
    #[serde(default)]
    scene_id: Option<String>,
    /// The start frame (default: the current frame).
    #[serde(default)]
    #[schemars(range(min = 1))]
    frame: Option<i64>,
    /// What placing onto another placement does.
    #[serde(default = "insert_shift")]
    on_overlap: AddOverlap,
    /// Import a sound past D1's warning.
    #[serde(default)]
    allow_large: bool,
}

/// The name of the element an import makes, from the file's name (07 line 156): the file's stem with the characters an
/// element name may not hold made `_`, at most 64 characters, and unique in the scene (`voice`, `voice-2`, ...). `None`
/// when nothing usable is left: the element then gets the default sound name (`Sound-01`, ...).
fn name_from_file(cx: &Cx, file_name: &str, scene: Option<&str>) -> Option<String> {
    let stem =
        Path::new(file_name).file_stem().map_or_else(|| file_name.to_owned(), |s| s.to_string_lossy().into_owned());
    let cleaned: String =
        stem.chars().map(|c| if c.is_control() || "\\/:*?<>\"|.".contains(c) { '_' } else { c }).collect();
    let base: String = tt_model::name::normalize(&cleaned).chars().take(tt_anim::exposure::MAX_NAME_CHARS).collect();
    let base = tt_model::name::normalize(&base);
    tt_model::name::check(&tt_model::name::NameRule::for_type(ObjectType::Element), &base).ok()?;
    let doc = cx.document().ok()?;
    let scene = super::timing::scene_id(cx, scene).ok()?;
    let taken = doc.scene(&scene).map(|sc| super::timing::scene_names(doc, sc)).unwrap_or_default();
    tt_anim::exposure::plan_names(&base, "", "-", 2, &|n| taken.contains(n), 1, false).into_iter().next()
}

/// `sound.import`'s answer.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportResult {
    element_id: String,
    placement_id: String,
    asset_id: String,
    start_frame: u32,
    stop_frame: u32,
    duration_sec: f64,
    reused_asset: bool,
    warnings: Vec<Value>,
}

/// A start frame parameter.
fn frame_of(v: i64, pointer: &str) -> Result<u32, CommandError> {
    u32::try_from(v).ok().filter(|f| (1..=MAX_FRAMES).contains(f)).ok_or_else(|| {
        sm::out_of_range(
            pointer,
            format!("frame {v} is outside 1-{MAX_FRAMES}"),
            json!({ "minimum": 1, "maximum": MAX_FRAMES }),
        )
    })
}

/// Places a whole sound of `duration` seconds in `element` at `frame`: answers the placement id and its span.
fn place_sound(
    cx: &mut Cx,
    element: &Id,
    asset: &str,
    duration: f64,
    frame: u32,
    mode: OnOverlap,
) -> Result<(String, Span), CommandError> {
    sm::editable(cx.document()?, element)?;
    let rate = fps(cx.document()?);
    let mut span = Span { start: frame, stop: frame, in_point: 0.0, out_point: duration, loops: 1 };
    span.stop = span.natural_end(rate).ok_or_else(|| {
        sm::out_of_range("/frame", "the sound would pass the last frame", json!({ "maximum": MAX_FRAMES }))
    })?;
    let id = cx.new_id(ObjectType::SoundPlacement)?.as_str().to_owned();
    // Pieces a split makes take ids reserved now (the helper cannot borrow the context).
    let spare: Vec<String> = (0..2)
        .map(|_| cx.new_id(ObjectType::SoundPlacement).map(|i| i.as_str().to_owned()))
        .collect::<Result<_, _>>()?;
    let mut spare = spare.into_iter();
    let mut ids = move || spare.next().ok_or_else(|| internal("ran out of reserved placement ids"));
    let mut ps = Placements::read(cx, element)?;
    let others = std::mem::take(&mut ps.list);
    let (list, placed) = sm::place(others, new_placement(&id, asset, &span), mode, rate, &mut ids)?;
    ps.list = list;
    // The scene's length follows the placements (07 §4.2 rule 4: it is derived from them).
    ps.write(cx)?;
    Ok((id, placed))
}

#[command(
    id = "sound.import",
    kind = action,
    label = "Import Sound",
    scopes = [edit, files_read],
    undo = "Import Sound",
    needs_project,
    example(title = "Import a line at frame 25 into a new sound element", params = r#"{"path": "/tmp/line.wav", "frame": 25}"#),
    gui = "File › Import › Sound; Timeline row and cell context: Import Sound; the sound element editor: Import (M8 C8.1b)",
)]
pub(crate) fn sound_import(cx: &mut Cx, p: ImportParams) -> Result<ImportResult, CommandError> {
    let path = crate::persistence::path_param(cx, &p.path, "/path")?;
    let frame = match p.frame {
        Some(f) => frame_of(f, "/frame")?,
        None => cx.app().frame.max(1),
    };
    // The target element, checked before the file is used.
    let given = match p.element_id.as_deref() {
        Some(r) => Some(sound_element(cx, r, "/elementId")?),
        None => cx
            .app()
            .element
            .clone()
            // The current sound element receives the sound unless it is locked (then a new element does, 07 line 252).
            .filter(|e| {
                cx.document().is_ok_and(|d| {
                    d.element(e).is_some_and(|x| *x.element_type() == ElementType::Sound) && sm::editable(d, e).is_ok()
                })
            })
            .filter(|_| p.scene_id.is_none()),
    };
    let file = take_or_prepare(cx, &path)?;
    check_large(&file, p.allow_large)?;
    let (asset_id, reused) = add_asset(cx, &file)?;
    let element = match given {
        Some(e) => e,
        None => {
            let name = match &p.new_element_name {
                Some(n) => Some(n.clone()),
                None => name_from_file(cx, &file.name, p.scene_id.as_deref()),
            };
            let mut params = json!({ "type": "sound" });
            if let Some(m) = params.as_object_mut() {
                if let Some(n) = name {
                    m.insert("name".into(), json!(n));
                }
                if let Some(s) = &p.scene_id {
                    m.insert("sceneId".into(), json!(s));
                }
            }
            let create = serde_json::from_value(params).map_err(|e| internal(e.to_string()))?;
            let made = super::element::element_create(cx, create)?;
            let first = made.element_ids.first().ok_or_else(|| internal("no element was created"))?;
            Id::parse(first).map_err(internal)?
        }
    };
    let (placement_id, span) = place_sound(cx, &element, &asset_id, file.duration(), frame, p.on_overlap.mode())?;
    // The receiving element is selected (07 §4.2 rule 5).
    if !cx.dry_run() {
        cx.app_mut().element = Some(element.clone());
        cx.app_mut().set_selection("timeline", vec![element.as_str().to_owned()]);
    }
    repaired_warning(cx, &file, &asset_id);
    remember_recent(cx, &file);
    let warnings = cx.peek_warnings().into_iter().map(|w| json!(w)).collect();
    Ok(ImportResult {
        element_id: element.as_str().to_owned(),
        placement_id,
        asset_id,
        start_frame: span.start,
        stop_frame: span.stop,
        duration_sec: file.duration(),
        reused_asset: reused,
        warnings,
    })
}

// ----- sound.placement.add ---------------------------------------------------------------------------------------------

/// `sound.placement.add` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AddParams {
    /// The sound element.
    element_id: String,
    /// A sound asset of the project.
    #[serde(default)]
    asset_id: Option<String>,
    /// A Library sound item (M9).
    #[serde(default)]
    library_item_id: Option<String>,
    /// The start frame.
    #[schemars(range(min = 1))]
    frame: i64,
    /// What placing onto another placement does.
    #[serde(default = "reject")]
    on_overlap: AddOverlap,
}

/// `{placementId, startFrame, stopFrame}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddResult {
    placement_id: String,
    start_frame: u32,
    stop_frame: u32,
}

/// The sound asset a reference names.
fn sound_asset(cx: &Cx, r: &str, pointer: &str) -> Result<String, CommandError> {
    let id = cx.resolve_as(r, ObjectType::Asset)?;
    let doc = cx.document()?;
    match doc.project().assets().iter().find(|a| a.id().as_str() == id) {
        Some(a) if *a.kind() == AssetKind::Sound => Ok(id),
        _ => Err(CommandError::with_details(
            tt_model::error::codes::REF_WRONG_TYPE,
            format!("`{r}` is not a sound asset"),
            json!({ "pointer": pointer }),
        )),
    }
}

/// `sound.assetMissing` for an asset whose file cannot be read.
fn asset_missing(cx: &Cx, asset: &str) -> CommandError {
    let path =
        cx.document().ok().and_then(|d| d.project().assets().iter().find(|a| a.id().as_str() == asset).map(asset_path));
    CommandError::with_details(
        "sound.assetMissing",
        "the sound's file is missing",
        json!({ "assetId": asset, "path": path }),
    )
    .hint("relink the asset to its file (sound.asset.relink)")
}

#[command(
    id = "sound.placement.add",
    kind = action,
    label = "Add Sound",
    scopes = [edit],
    undo = "Add Sound",
    needs_project,
    example(title = "Place the line's sound again at frame 40", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "assetId": "asset:\"line1.wav\"", "frame": 40}"#),
    agent_only = "07 §15.2: a person places a sound by importing it or by Paste; an agent places an existing asset again",
)]
pub(crate) fn sound_placement_add(cx: &mut Cx, p: AddParams) -> Result<AddResult, CommandError> {
    let element = sound_element(cx, &p.element_id, "/elementId")?;
    let frame = frame_of(p.frame, "/frame")?;
    if p.library_item_id.is_some() {
        return Err(CommandError::with_details(
            tt_registry::codes::COMMAND_NOT_IMPLEMENTED,
            "Library sound items come with the Library (M9)",
            json!({ "pointer": "/libraryItemId", "owner": "M9 C9.1" }),
        ));
    }
    let Some(r) = p.asset_id.as_deref() else {
        return Err(err(tt_registry::codes::ARG_INVALID, "give assetId", json!({ "pointer": "/assetId" })));
    };
    let asset = sound_asset(cx, r, "/assetId")?;
    let duration = match cx.session().audio.assets.get(&asset) {
        Some(i) => i.duration,
        None => return Err(asset_missing(cx, &asset)),
    };
    let (placement_id, span) = place_sound(cx, &element, &asset, duration, frame, p.on_overlap.mode())?;
    Ok(AddResult { placement_id, start_frame: span.start, stop_frame: span.stop })
}

// ----- sound.asset.list / .get -----------------------------------------------------------------------------------------

/// `sound.asset.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListParams {
    /// Only assets whose file is missing.
    #[serde(default)]
    missing_only: bool,
    /// Only assets no placement uses.
    #[serde(default)]
    unused_only: bool,
}

/// `{assets}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ListResult {
    assets: Vec<Value>,
}

/// The path an asset's file was imported from or is linked at.
fn asset_path(a: &tt_model::entities::asset::Asset) -> Option<String> {
    a.link()
        .as_ref()
        .and_then(|l| l.absolute_path.clone().or_else(|| l.path.clone()))
        .or_else(|| a.source_path().clone())
}

/// One asset's members common to the list and the get.
fn asset_json(cx: &Cx, a: &tt_model::entities::asset::Asset) -> serde_json::Map<String, Value> {
    let id = a.id().as_str();
    let info = cx.session().audio.assets.get(id);
    let missing = !present(cx.session(), a);
    let mut m = serde_json::Map::new();
    m.insert("assetId".into(), json!(id));
    m.insert("name".into(), json!(a.name()));
    m.insert("channels".into(), json!(info.map(|i| i.channels)));
    m.insert("bitDepth".into(), json!(info.and_then(|i| i.bit_depth)));
    m.insert("sampleRate".into(), json!(info.map(|i| i.sample_rate)));
    m.insert("durationSec".into(), json!(info.map(|i| i.duration)));
    m.insert("missing".into(), json!(missing));
    m
}

#[command(
    id = "sound.asset.list",
    kind = query,
    label = "List sound assets",
    scopes = [read],
    needs_project,
    example(title = "Every sound asset", params = "{}"),
    example(title = "Sounds no placement uses", params = r#"{"unusedOnly": true}"#),
    agent_only = "07 §15.2: the window lists sound assets in Project › Media (M8 C8.3b, doc.asset.list)",
)]
pub(crate) fn sound_asset_list(cx: &mut Cx, p: ListParams) -> Result<ListResult, CommandError> {
    let doc = cx.document()?;
    let used = users(doc);
    let mut assets = Vec::new();
    for a in doc.project().assets().iter().filter(|a| *a.kind() == AssetKind::Sound) {
        let mut m = asset_json(cx, a);
        let count = used.get(a.id().as_str()).map_or(0, Vec::len);
        let missing = m.get("missing").and_then(Value::as_bool).unwrap_or(false);
        if (p.missing_only && !missing) || (p.unused_only && count > 0) {
            continue;
        }
        m.insert("placementCount".into(), json!(count));
        assets.push(Value::Object(m));
    }
    Ok(ListResult { assets })
}

/// `{assetId}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AssetParams {
    /// The sound asset.
    asset_id: String,
}

#[command(
    id = "sound.asset.get",
    kind = query,
    label = "Get a sound asset",
    scopes = [read],
    needs_project,
    example(title = "The line's format and users", params = r#"{"assetId": "asset:\"line1.wav\""}"#),
    agent_only = "07 §15.2: the window shows a sound's format in Properties (M8 C8.1b) and its users in Project › Media (C8.3b)",
)]
pub(crate) fn sound_asset_get(cx: &mut Cx, p: AssetParams) -> Result<Value, CommandError> {
    let id = sound_asset(cx, &p.asset_id, "/assetId")?;
    let doc = cx.document()?;
    let a = doc.project().assets().iter().find(|a| a.id().as_str() == id).ok_or_else(|| internal("asset"))?;
    let mut m = asset_json(cx, a);
    m.insert("fileSize".into(), json!(a.size()));
    let used: Vec<Value> = users(doc)
        .remove(&id)
        .unwrap_or_default()
        .into_iter()
        .map(|(pl, e)| json!({ "placementId": pl, "elementId": e }))
        .collect();
    m.insert("usedBy".into(), Value::Array(used));
    Ok(Value::Object(m))
}

// ----- sound.asset.relink ------------------------------------------------------------------------------------------------

/// `{assetId, path}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RelinkParams {
    /// The sound asset.
    asset_id: String,
    /// The new file (absolute).
    path: String,
}

/// `{assetId, durationSec, durationChanged}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RelinkResult {
    asset_id: String,
    duration_sec: f64,
    duration_changed: bool,
}

#[command(
    id = "sound.asset.relink",
    kind = action,
    label = "Relink Sound",
    scopes = [edit, files_read],
    undo = "Relink Sound",
    needs_project,
    example(title = "Point the line at a new file", params = r#"{"assetId": "asset:\"line1.wav\"", "path": "/tmp/line-take2.wav"}"#),
    gui = "Project › Media › Relink (M8 C8.3b, doc.asset.relink); the missing-sound notice's Relink (M8 C8.1b)",
)]
pub(crate) fn sound_asset_relink(cx: &mut Cx, p: RelinkParams) -> Result<RelinkResult, CommandError> {
    let id = sound_asset(cx, &p.asset_id, "/assetId")?;
    let path = crate::persistence::path_param(cx, &p.path, "/path")?;
    let file = take_or_prepare(cx, &path)?;
    let old = cx.session().audio.assets.get(&id).map(|i| i.duration);
    let duration = file.duration();
    let doc = cx.document()?;
    let index = doc.project().assets().iter().position(|a| a.id().as_str() == id).ok_or_else(|| internal("asset"))?;
    let a = &doc.project().assets()[index];
    let embedded = *a.storage() == AssetStorage::Embedded;
    // An entry of its own for these bytes (C81A-R2-01): undone, the record names the entry it named before, which stays
    // as it was (a missing one stays missing), as the staged bytes are not taken back from the project's store.
    let short = file.sha256.get(..12).unwrap_or(&file.sha256);
    let entry = format!("media/{id}-{short}.{}", file.probe.stream.format.extension());
    let base = format!("/assets/{index}");
    let mut ops = vec![
        op("replace", &format!("{base}/mediaType"), Some(json!(file.probe.stream.format.media_type()))),
        op("replace", &format!("{base}/size"), Some(json!(file.bytes.len() as u64))),
        op("replace", &format!("{base}/sha256"), Some(json!(file.sha256))),
        op("replace", &format!("{base}/sourcePath"), Some(json!(file.path.display().to_string()))),
    ];
    if embedded {
        ops.push(op("replace", &format!("{base}/entry"), Some(json!(entry))));
    } else {
        let link = json!({ "kind": "file", "path": file.path.display().to_string(),
                           "absolutePath": file.path.display().to_string(), "libraryId": null, "itemId": null,
                           "versionId": null });
        ops.push(op("replace", &format!("{base}/link"), Some(link)));
    }
    cx.patch_entries(vec![(EntryKey::Project, ops)])?;
    if embedded && !cx.dry_run() {
        cx.stage_blob(entry, file.bytes.to_vec());
    }
    // A placement whose out-point passes the new duration is clamped to it, and its stop frame by 07 line 76.
    let rate = fps(cx.document()?);
    let doc = cx.document()?.clone();
    for e in doc.elements().filter(|e| *e.element_type() == ElementType::Sound) {
        let mut ps = Placements::read(cx, e.id())?;
        let mut changed = false;
        for pl in ps.list.iter_mut().filter(|pl| sm::asset_of(pl) == id) {
            let s = span_of(pl);
            if s.out_point > duration {
                let mut n = Span { out_point: duration, in_point: s.in_point.min(duration * 0.999_999), ..s };
                let natural = n.natural_end(rate).unwrap_or(n.start);
                n.stop = s.stop.min(natural).max(n.start);
                sm::set_span(pl, &n);
                changed = true;
            }
        }
        if changed {
            ps.write(cx)?;
        }
    }
    if !cx.dry_run() {
        let a = &mut cx.session_mut().audio;
        a.assets.insert(id.clone(), file.info());
        a.loaded.insert(file.sha256.clone(), file.loaded.clone());
        a.missing.remove(&id);
    }
    remember_recent(cx, &file);
    let duration_changed = old.is_none_or(|d| (d - duration).abs() > 1e-9);
    Ok(RelinkResult { asset_id: id, duration_sec: duration, duration_changed })
}

// ----- open, background decoding, on-demand loading ------------------------------------------------------------------------

/// The bytes of an asset: its package entry, or its linked file. `None` when missing.
fn asset_bytes(s: &Session, a: &tt_model::entities::asset::Asset, limit: u64) -> Option<(Arc<[u8]>, u64)> {
    let p = s.project.as_ref()?;
    match a.entry() {
        Some(entry) => {
            let size = p.store.blobs.size(entry)?;
            let mut out = Vec::new();
            let mut r = p.store.blobs.reader(entry, size).ok()?;
            std::io::Read::read_to_end(&mut std::io::Read::take(&mut r, limit), &mut out).ok()?;
            Some((out.into(), size))
        }
        None => {
            let path = asset_path(a)?;
            let size = std::fs::metadata(&path).ok()?.len();
            let mut out = Vec::new();
            let f = std::fs::File::open(&path).ok()?;
            std::io::Read::read_to_end(&mut std::io::Read::take(f, limit), &mut out).ok()?;
            Some((out.into(), size))
        }
    }
}

/// Whether the document holds the bytes its record names now: the package entry, or the linked file (C81A-R2-01). The
/// session's decoded sounds and the per-user cache are found by content, so they never stand in for bytes the document
/// does not hold: an undone relink names its earlier entry again, and a missing one is missing again.
pub(crate) fn holds_bytes(s: &Session, a: &tt_model::entities::asset::Asset) -> bool {
    let Some(p) = s.project.as_ref() else { return false };
    match a.entry() {
        Some(entry) => p.store.blobs.size(entry).is_some(),
        None => asset_path(a).is_some_and(|path| Path::new(&path).is_file()),
    }
}

/// Whether an asset can sound: the document holds its bytes and they were read as a sound (`missing: false`).
pub(crate) fn present(s: &Session, a: &tt_model::entities::asset::Asset) -> bool {
    let id = a.id().as_str();
    !s.audio.missing.contains(id) && s.audio.assets.contains_key(id) && holds_bytes(s, a)
}

/// A project was opened: every sound asset's format is read from its bytes' header, missing ones are announced once
/// (`sound.asset.missing`, MED-03), and sounds not yet in the per-user cache are decoded in the background.
pub(crate) fn project_opened(s: &mut Session) {
    let a = &mut s.audio;
    a.assets.clear();
    a.missing.clear();
    a.editor = None;
    let Some(p) = s.project.as_ref() else { return };
    let sounds: Vec<tt_model::entities::asset::Asset> =
        p.doc.project().assets().iter().filter(|x| *x.kind() == AssetKind::Sound).cloned().collect();
    let cache = cache_of(s);
    // The folder's bound keeps the open project's sounds and applies at once, off the document thread (C81A-R1S-03).
    cache.keep_only(sounds.iter().map(|x| x.sha256().clone()).collect());
    let pruning = cache.clone();
    let _ = std::thread::Builder::new().name("tt-pcm-bound".into()).spawn(move || pruning.bound_folder());
    let mut events = Vec::new();
    let mut to_build = Vec::new();
    for asset in sounds {
        let id = asset.id().as_str().to_owned();
        let Some((head, size)) = asset_bytes(s, &asset, PROBE_HEAD) else {
            s.audio.missing.insert(id.clone());
            events.push(json!({ "assetId": id, "path": asset_path(&asset) }));
            continue;
        };
        let sha = asset.sha256().clone();
        match (cache.open(&sha), cache.peaks(&sha), probe::probe(head, size)) {
            (Some(source), Some(_), Ok(pr)) => {
                let loaded = Loaded { source };
                s.audio.assets.insert(id, info_of(&pr, &loaded));
                s.audio.loaded.insert(sha, loaded);
            }
            (_, _, Ok(pr)) => {
                s.audio.assets.insert(
                    id.clone(),
                    AssetInfo {
                        format: pr.stream.format.name().to_owned(),
                        channels: u32::from(pr.stream.channels),
                        bit_depth: pr.stream.bit_depth,
                        sample_rate: pr.stream.rate,
                        duration: pr.duration,
                        file_size: size,
                    },
                );
                to_build.push((id, asset));
            }
            // Bytes that are not a sound any more: the asset is treated as missing.
            (_, _, Err(_)) => {
                s.audio.missing.insert(id.clone());
                events.push(json!({ "assetId": id, "path": asset_path(&asset) }));
            }
        }
    }
    for e in events {
        s.emit("sound.asset.missing", e);
    }
    for (id, asset) in to_build {
        build_in_background(s, &id, &asset);
    }
}

/// Decodes an asset's bytes into the cache on a thread of its own; the session takes the result on the document thread
/// and `sound.waveform.ready` follows.
fn build_in_background(s: &mut Session, id: &str, asset: &tt_model::entities::asset::Asset) {
    let sha = asset.sha256().clone();
    if s.audio.loaded.contains_key(&sha) || s.audio.building.contains(&sha) {
        return;
    }
    let Some(poster) = s.env.poster.clone() else { return };
    let Some((bytes, _)) = asset_bytes(s, asset, decode::MAX_FILE_BYTES) else { return };
    let generation = s.project.as_ref().map_or(0, |p| p.generation);
    s.audio.building.insert(sha.clone());
    let cache = cache_of(s);
    let id = id.to_owned();
    let spawned = std::thread::Builder::new().name("tt-sound-decode".into()).spawn(move || {
        let done = decode_bytes(bytes, &sha, &cache).ok();
        let _ = poster.run(std::time::Duration::from_secs(600), move |core| {
            let Some(s) = core.session_mut() else { return };
            s.audio.building.remove(&sha);
            if s.project.as_ref().map_or(0, |p| p.generation) != generation {
                return;
            }
            install_loaded(s, &id, &sha, done);
        });
    });
    if spawned.is_err() {
        s.audio.building.remove(asset.sha256());
    }
}

/// Takes a finished decode into the session and announces it.
fn install_loaded(s: &mut Session, id: &str, sha: &str, done: Option<Loaded>) {
    match done {
        Some(l) => {
            if let Some(info) = s.audio.assets.get_mut(id) {
                info.duration = l.source.frames() as f64 / f64::from(l.source.rate().max(1));
                info.channels = u32::from(l.source.channels());
                info.sample_rate = l.source.rate();
            }
            let fresh = !s.audio.loaded.contains_key(sha);
            s.audio.loaded.insert(sha.to_owned(), l);
            if fresh {
                s.emit("sound.waveform.ready", json!({ "assetId": id }));
            }
        }
        None => {
            s.audio.missing.insert(id.to_owned());
        }
    }
}

/// The decoded sound of an asset: from the session, else decoded now (the document thread waits; `wait: true`).
///
/// # Errors
/// `sound.assetMissing`; the decoder's refusals.
pub(crate) fn loaded_now(cx: &mut Cx, asset: &str) -> Result<Loaded, CommandError> {
    let doc = cx.document()?;
    let a = doc
        .project()
        .assets()
        .iter()
        .find(|x| x.id().as_str() == asset)
        .cloned()
        .ok_or_else(|| asset_missing(cx, asset))?;
    if !holds_bytes(cx.session(), &a) {
        return Err(asset_missing(cx, asset));
    }
    if let Some(l) = cx.session().audio.loaded.get(a.sha256()) {
        return Ok(l.clone());
    }
    let (bytes, _) = asset_bytes(cx.session(), &a, decode::MAX_FILE_BYTES).ok_or_else(|| asset_missing(cx, asset))?;
    let cache = cache_of(cx.session());
    let path = asset_path(&a).unwrap_or_default();
    let l = decode_bytes(bytes, a.sha256(), &cache).map_err(|e| decode_error(&e, &path))?;
    let sha = a.sha256().clone();
    install_loaded(cx.session_mut(), asset, &sha, Some(l.clone()));
    Ok(l)
}

/// The decoded sound of an asset when the session holds it; otherwise a background decode is started (`wait: false`).
pub(crate) fn loaded_or_start(cx: &mut Cx, asset: &str) -> Option<Loaded> {
    let a = cx.document().ok()?.project().assets().iter().find(|x| x.id().as_str() == asset).cloned()?;
    if !holds_bytes(cx.session(), &a) {
        return None;
    }
    if let Some(l) = cx.session().audio.loaded.get(a.sha256()) {
        return Some(l.clone());
    }
    build_in_background(cx.session_mut(), asset, &a);
    None
}

// ----- events --------------------------------------------------------------------------------------------------------------

/// `sound.asset.missing` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetMissing {
    asset_id: String,
    path: Option<String>,
}

#[command(
    id = "sound.asset.missing",
    kind = event,
    label = "Sound asset missing",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn sound_asset_missing(_cx: &mut Cx, _p: NoParams) -> Result<AssetMissing, CommandError> {
    Err(event_not_invocable("sound.asset.missing"))
}

/// `sound.waveform.ready` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WaveformReady {
    asset_id: String,
}

#[command(
    id = "sound.waveform.ready",
    kind = event,
    label = "Sound waveform ready",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn sound_waveform_ready(_cx: &mut Cx, _p: NoParams) -> Result<WaveformReady, CommandError> {
    Err(event_not_invocable("sound.waveform.ready"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C81A-R1S-01: a call's preparation is kept however many other callers prepared files since; it goes only when its
    /// own call takes or discards it.
    #[test]
    fn a_preparation_stays_until_its_own_call_takes_it() {
        let prepared = PreparedSounds::default();
        let refusal = || Err(CommandError::new("sound.importFailed", "a stand-in preparation"));
        let first = prepared.put(PathBuf::from("first.wav"), refusal());
        let others: Vec<u64> = (0..20).map(|i| prepared.put(PathBuf::from(format!("{i}.wav")), refusal())).collect();
        prepared.select(Some(first));
        assert!(prepared.take(Path::new("first.wav")).is_some(), "the first call's preparation was kept");
        assert!(prepared.take(Path::new("first.wav")).is_none(), "taken once");
        prepared.select(None);
        for id in others {
            prepared.discard(id);
        }
        assert!(prepared.entries.lock().is_ok_and(|e| e.is_empty()));
    }
}
