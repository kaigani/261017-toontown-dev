//! The effect preview and a block's simulation as jobs (06 §5.2, §8.3; design note reviews/M7-design-particles.md §9 and
//! §10; M7 C7.3a).
//!
//! The preview renders with `render.frame.run`'s own code, so a kept frame is the frame an export writes. One job
//! renders at a time, whoever asked for it; the frames are the current scene's, kept by size and frame in
//! [`crate::preview_cache`]. A frame is taken from the document as it is when its turn comes, so the frames after an
//! edit show the edit.

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_model::Id;
use tt_model::document::Document;
use tt_registry::{CommandError, command};

use super::common::{Job, NoParams, event_not_invocable};
use super::fx::{FRAMES, ranged};
use super::fx_particles::asked;
use super::fx_view::RendererOptions;
use super::render;
use super::render_list::{Overrides, Request};
use super::timeline::{effective_range, length_of};
use super::timing::{element, err};
use crate::cx::{Cx, no_project};
use crate::effect_picture::{KeptPicture, KeptRequest};
use crate::jobs::{JobProgress, JobRecord};
use crate::preview_cache::{Key, Picture, Reach, SharedPreviews, Ticket, lock};
use crate::session::Session;

/// The panel.
const PANEL: &str = "effectPreview";
/// The job's command.
const RENDER: &str = "fx.preview.render";
/// How long the job waits for the document thread.
const POST_TIMEOUT: Duration = Duration::from_secs(600);
/// A frame that edits keep overtaking is begun so many times; then the job goes on to the next.
const TRIES: u32 = 3;
/// A megabyte of the cache.
const MB: u64 = 1 << 20;

// ----- settings -----------------------------------------------------------------------------------------------------

/// A preview's size: of the project's camera resolution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Size {
    /// A quarter of each side.
    #[default]
    Quarter,
    /// Half of each side.
    Half,
    /// The camera's own.
    Full,
}

impl Size {
    fn scale(self) -> f64 {
        match self {
            Self::Quarter => 0.25,
            Self::Half => 0.5,
            Self::Full => 1.0,
        }
    }
}

/// Which frames are rendered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Range {
    /// The current frame.
    #[default]
    Single,
    /// The playback range (09 §2.8).
    PlaybackRange,
    /// From the current frame to the end of the playback range.
    FromCurrent,
}

/// The preview's settings, kept with the user's view settings (06 §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct PreviewOptions {
    /// The size frames are rendered and shown in.
    pub size: Size,
    /// The panel shows the current frame and follows it.
    pub follow_current_frame: bool,
    /// What a render without a range renders.
    pub default_range: Range,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self { size: Size::Quarter, follow_current_frame: true, default_range: Range::Single }
    }
}

#[command(
    id = "fx.preview.options.get",
    kind = query,
    label = "Effect preview settings",
    scopes = [read],
    needs_project,
    example(title = "The effect preview's settings", params = "{}"),
    gui = "Effect preview panel (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_options_get(cx: &mut Cx, _p: NoParams) -> Result<PreviewOptions, CommandError> {
    Ok(cx.ui().drawing().effect_preview)
}

/// `fx.preview.options.set` parameters: what is given changes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct OptionsParams {
    /// The size frames are rendered and shown in.
    #[serde(default)]
    size: Option<Size>,
    /// The panel shows the current frame and follows it.
    #[serde(default)]
    follow_current_frame: Option<bool>,
    /// What a render without a range renders.
    #[serde(default)]
    default_range: Option<Range>,
}

#[command(
    id = "fx.preview.options.set",
    kind = ui,
    label = "Change effect preview settings",
    scopes = [ui],
    needs_project,
    example(title = "Half size, the playback range", params = r#"{"size": "half", "defaultRange": "playbackRange"}"#),
    gui = "Effect preview panel: size, range and Follow current frame (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_options_set(cx: &mut Cx, p: OptionsParams) -> Result<PreviewOptions, CommandError> {
    let was = cx.ui().drawing().effect_preview;
    let now = PreviewOptions {
        size: p.size.unwrap_or(was.size),
        follow_current_frame: p.follow_current_frame.unwrap_or(was.follow_current_frame),
        default_range: p.default_range.unwrap_or(was.default_range),
    };
    if now != was {
        cx.ui_mut().drawing_mut().effect_preview = now;
        // The panel follows a change by any caller. Its own notice: no declared event says it (D-57), and a notice of
        // the shell reaches no agent, who reads `fx.preview.options.get`.
        cx.emit("shell.effectPreview", json!(now));
    }
    Ok(now)
}

// ----- the panel ----------------------------------------------------------------------------------------------------

/// `{panelId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Opened {
    /// The panel, for `window.panel.set`.
    panel_id: &'static str,
}

#[command(
    id = "fx.preview.open",
    kind = ui,
    label = "Open (or focus) the effect preview panel",
    scopes = [ui],
    needs_project,
    example(title = "Show the effect preview", params = "{}"),
    gui = "Properties: an effect's page, Effect Preview (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_open(cx: &mut Cx, _p: NoParams) -> Result<Opened, CommandError> {
    cx.ui_mut().set_panel(PANEL, Some(true), None, true, None)?;
    Ok(Opened { panel_id: PANEL })
}

/// `{}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Closed {}

#[command(
    id = "fx.preview.close",
    kind = ui,
    label = "Close the effect preview panel",
    scopes = [ui],
    needs_project,
    example(title = "Hide the effect preview", params = "{}"),
    gui = "Effect preview panel: its close control (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_close(cx: &mut Cx, _p: NoParams) -> Result<Closed, CommandError> {
    cx.ui_mut().set_panel(PANEL, Some(false), None, false, None)?;
    Ok(Closed {})
}

// ----- fx.preview.render --------------------------------------------------------------------------------------------

/// `fx.preview.render` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RenderParams {
    /// Which frames (default: the settings').
    #[serde(default)]
    range: Option<Range>,
    /// The first frame, in place of the range's.
    #[serde(default)]
    start_frame: Option<i64>,
    /// The last frame, in place of the range's.
    #[serde(default)]
    end_frame: Option<i64>,
    /// The size (default: the settings').
    #[serde(default)]
    size: Option<Size>,
}

/// `{framesRendered}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Rendered {
    /// Frames rendered and kept by this job; frames that were kept before it are not rendered again.
    frames_rendered: u32,
}

/// The frames a call asks for.
fn frames(cx: &Cx, p: &RenderParams, scene: &Id) -> Result<(u32, u32), CommandError> {
    for (name, v) in [("startFrame", p.start_frame), ("endFrame", p.end_frame)] {
        if let Some(v) = v {
            ranged(name, v, FRAMES)?;
        }
    }
    let now = i64::from(render::frame_param(cx, None)?);
    let len = length_of(cx.document()?, scene);
    let (_, first, last) = effective_range(&cx.session().timeline.ranges, scene, len);
    let (first, last) = (i64::from(first), i64::from(last));
    let range = p.range.unwrap_or(cx.ui().drawing().effect_preview.default_range);
    let (from, to) = match range {
        Range::Single => (now, now),
        Range::PlaybackRange => (first, last),
        Range::FromCurrent => (now, last.max(now)),
    };
    let start = p.start_frame.unwrap_or_else(|| p.end_frame.map_or(from, |e| from.min(e)));
    let end = p.end_frame.unwrap_or(to.max(start));
    if end < start {
        ranged("endFrame", end, (start, FRAMES.1))?;
    }
    let frame = |v: i64| u32::try_from(v).unwrap_or(1);
    Ok((frame(start), frame(end)))
}

/// The pixels of a size, refused where one picture would not fit the cache.
///
/// # Errors
/// `fx.previewSizeUnavailable`.
fn pixels(doc: &Document, size: Size, options: &RendererOptions) -> Result<(u32, u32), CommandError> {
    let refused = |message: String, details: Value| {
        err("fx.previewSizeUnavailable", message, details)
            .hint("choose a smaller size, or a larger preview cache (`fx.renderer.options.set previewCacheMB`)")
    };
    let (w, h) = render::output_size(doc, None, None, size.scale()).map_err(|e| {
        let mut details = (*e.details).clone();
        details["pointer"] = json!("/size");
        refused(e.message.clone(), details)
    })?;
    let needed = u64::from(w) * u64::from(h) * 4;
    if needed > budget(options) {
        return Err(refused(
            format!("a frame of {w} x {h} pixels is larger than the preview cache of {} MB", options.preview_cache_mb),
            json!({ "pointer": "/size", "width": w, "height": h, "bytes": needed,
                    "cacheBudgetMB": options.preview_cache_mb }),
        ));
    }
    Ok((w, h))
}

fn budget(options: &RendererOptions) -> u64 {
    u64::from(options.preview_cache_mb) * MB
}

/// The jobs that have not ended, the stopped ones too.
fn unfinished(s: &Session) -> Vec<JobRecord> {
    let mut jobs = s.jobs.list(None, None);
    jobs.retain(|j| j.command_id == RENDER && !j.state.is_final());
    jobs
}

/// The job that renders now.
fn running(s: &Session) -> Option<String> {
    unfinished(s).into_iter().find(|j| j.cancellable).map(|j| j.job_id)
}

#[command(
    id = "fx.preview.render",
    kind = job,
    label = "Render frames into the effect preview cache",
    scopes = [read],
    needs_project,
    example(title = "Frames 1 to 3 of the current scene, a quarter size", params = r#"{"startFrame": 1, "endFrame": 3, "size": "quarter"}"#),
    gui = "Effect preview panel: Render (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_render(cx: &mut Cx, p: RenderParams) -> Result<Job<Rendered>, CommandError> {
    let scene = render::scene_param(cx, None)?;
    let frames = frames(cx, &p, &scene)?;
    let size = p.size.unwrap_or(cx.ui().drawing().effect_preview.size);
    pixels(cx.document()?, size, &cx.ui().drawing().renderer)?;
    if cx.dry_run() {
        return Ok(Job::dry());
    }
    let poster = poster(cx)?;
    // One job renders at a time: the one before it stops at its next check.
    if let Some(last) = running(cx.session()) {
        cx.session().jobs.cancel(&last)?;
    }
    let work = Work { scene, frames, size, generation: cx.project()?.generation, poster };
    let key = cx.origin().session_key();
    let id = cx.session().jobs.submit(RENDER, &key, move |progress| {
        let frames_rendered = work.render_range(progress)?;
        serde_json::to_value(Rendered { frames_rendered }).map_err(|e| CommandError::internal(e.to_string()))
    })?;
    Ok(Job::new(id))
}

fn poster(cx: &Cx) -> Result<crate::Poster, CommandError> {
    cx.session().env.poster.clone().ok_or_else(|| CommandError::internal("the document thread cannot be reached"))
}

/// The frames a job renders.
struct Work {
    scene: Id,
    frames: (u32, u32),
    size: Size,
    generation: u64,
    poster: crate::Poster,
}

/// What one frame is rendered from: the document as it is when its turn comes.
struct Taken {
    doc: Document,
    blobs: tt_persist::container::Blobs,
    cache: crate::planar::SharedCache,
    ticket: Ticket,
    pixels: (u32, u32),
    background: [u8; 4],
    smooth: bool,
}

impl Work {
    fn cache_key(&self, frame: u32) -> Key {
        Key { scene: self.scene.clone(), size: self.size, frame }
    }

    /// Renders the frames in their order; how many. A cancelled job answers what it did.
    fn render_range(&self, progress: &JobProgress) -> Result<u32, CommandError> {
        let (first, last) = self.frames;
        let total = last - first + 1;
        let mut rendered = 0;
        for (n, frame) in (1_u32..).zip(first..=last) {
            if progress.cancelled() {
                break;
            }
            progress.report(f64::from(n - 1) / f64::from(total), &format!("frame {n} of {total}"));
            rendered += u32::from(self.render_one(frame, progress)?);
        }
        // The last frame's event goes out before the job's own end.
        self.poster.run(POST_TIMEOUT, |_| ())?;
        Ok(rendered)
    }

    /// Renders one frame and keeps it; `false` when it is kept already, the job stopped, or edits overtook every try.
    fn render_one(&self, frame: u32, progress: &JobProgress) -> Result<bool, CommandError> {
        for _ in 0..TRIES {
            let Some(taken) = self.begin_frame(frame)? else { return Ok(false) };
            #[cfg(feature = "test-hooks")]
            self.wait_while_held(progress)?;
            let stop = {
                let (p, t) = (progress.clone(), taken.ticket.clone());
                move || p.cancelled() || t.lost()
            };
            let done = tt_vector::work::with_stop(stop, || self.picture_of(&taken, frame));
            match done {
                Ok(picture) => {
                    if self.keep_frame(&taken.ticket, frame, picture, progress)? {
                        return Ok(true);
                    }
                }
                Err(e) if !(progress.cancelled() || taken.ticket.lost()) => {
                    self.drop_ticket(taken.ticket)?;
                    return Err(e);
                }
                Err(_) => {}
            }
            if progress.cancelled() {
                self.drop_ticket(taken.ticket)?;
                return Ok(false);
            }
        }
        Ok(false)
    }

    fn with_project<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Session) -> Result<T, CommandError> + Send + 'static,
    ) -> Result<T, CommandError> {
        let generation = self.generation;
        self.poster.run(POST_TIMEOUT, move |core| {
            // Closed, or another project: there is nothing left to render.
            let s = core.session_mut().ok_or_else(no_project)?;
            if s.project.as_ref().is_none_or(|p| p.generation != generation) {
                return Err(no_project());
            }
            f(s)
        })?
    }

    /// What a frame is rendered from; `None` when it is kept already.
    fn begin_frame(&self, frame: u32) -> Result<Option<Box<Taken>>, CommandError> {
        let (key, size, scene, generation) = (self.cache_key(frame), self.size, self.scene.clone(), self.generation);
        self.with_project(move |s| {
            let p = s.project.as_ref().ok_or_else(no_project)?;
            if p.doc.scene(&scene).is_none() {
                return Err(err("render.noScene", "the scene was deleted", json!({ "sceneId": scene.as_str() })));
            }
            let options = s.ui.drawing().renderer;
            let pixels = pixels(&p.doc, size, &options)?;
            let mut previews = lock(&s.previews);
            if previews.follow(generation).get(&key).is_some() {
                return Ok(None);
            }
            Ok(Some(Box::new(Taken {
                doc: p.doc.clone(),
                blobs: p.store.blobs.clone(),
                cache: s.planar.clone(),
                ticket: previews.begin(&scene),
                pixels,
                background: render::background(&p.doc, &scene, "scene")?,
                smooth: options.final_high_quality_textures,
            })))
        })
    }

    /// The frame as `render.frame.run` makes it.
    fn picture_of(&self, taken: &Taken, frame: u32) -> Result<Picture, CommandError> {
        let (width, height) = taken.pixels;
        let req = Request {
            scene: &self.scene,
            frame,
            camera: None,
            width,
            height,
            only: None,
            overrides: &Overrides::NONE,
            never_wait: false,
            effects: true,
            stand: None,
        };
        let look = (taken.background, taken.smooth);
        let r = render::render_frame(&taken.doc, Some(&taken.blobs), &taken.cache, &req, look, &|| false)?;
        Ok(Picture { width, height, pixels: std::sync::Arc::new(r.pixels) })
    }

    /// Keeps a frame and announces it; `false` when the scene changed meanwhile or the job was stopped.
    fn keep_frame(
        &self,
        ticket: &Ticket,
        frame: u32,
        picture: Picture,
        progress: &JobProgress,
    ) -> Result<bool, CommandError> {
        let (key, ticket, progress, generation) =
            (self.cache_key(frame), ticket.clone(), progress.clone(), self.generation);
        self.with_project(move |s| {
            let budget = budget(&s.ui.drawing().renderer);
            let size = key.size;
            let gone = {
                let mut previews = lock(&s.previews);
                let previews = previews.follow(generation);
                // A stopped job announces nothing more.
                if progress.cancelled() {
                    previews.give_up(&ticket);
                    return Ok(false);
                }
                previews.keep(&ticket, key, picture, budget)
            };
            let Some(gone) = gone else { return Ok(false) };
            s.emit("fx.preview.frameRendered", json!({ "frame": frame, "size": size, "jobId": progress.job_id() }));
            if let Some(payload) = evicted(&gone, s.app.scene.as_ref()) {
                s.emit(INVALIDATED, payload);
            }
            Ok(true)
        })
    }

    fn drop_ticket(&self, ticket: Ticket) -> Result<(), CommandError> {
        self.with_project(move |s| {
            lock(&s.previews).give_up(&ticket);
            Ok(())
        })
    }

    /// A test holds the job between what a frame is rendered from and its pixels.
    #[cfg(feature = "test-hooks")]
    fn wait_while_held(&self, progress: &JobProgress) -> Result<(), CommandError> {
        while !progress.cancelled() && self.with_project(|s| Ok(lock(&s.previews).held))? {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
}

const INVALIDATED: &str = "fx.preview.invalidated";

/// The event's payload.
fn gone(frames: Gone) -> Value {
    serde_json::to_value(Invalidated { frames }).unwrap_or(Value::Null)
}

/// The event's payload for frames that had to go for others: those of the current scene, the one a preview shows.
fn evicted(keys: &[Key], scene: Option<&Id>) -> Option<Value> {
    let frames: std::collections::BTreeSet<u32> =
        keys.iter().filter(|k| scene.is_none_or(|s| *s == k.scene)).map(|k| k.frame).collect();
    (!frames.is_empty()).then(|| gone(Gone::Frames(frames.into_iter().collect())))
}

/// A committed step from `before` to `after`: drops the frames it reaches and gives the payload of
/// `fx.preview.invalidated`, if there were any.
pub(crate) fn reached(
    previews: &SharedPreviews,
    generation: u64,
    before: &Document,
    after: &Document,
) -> Option<Value> {
    let mut previews = lock(previews);
    let previews = previews.of(generation)?;
    if !previews.watching() {
        return None;
    }
    let lost = previews.changed(&Reach::of(before, after));
    (!lost.is_empty()).then(|| gone(Gone::All(All::All)))
}

/// The renderer's options were changed from `was`: the cache keeps to its budget, and frames rendered with another
/// sampling are dropped.
pub(crate) fn options_changed(cx: &mut Cx, was: &RendererOptions) {
    if cx.dry_run() {
        return;
    }
    let now = cx.ui().drawing().renderer;
    let scene = cx.app().scene.clone();
    let payload = {
        let mut previews = lock(&cx.session().previews);
        let went = previews.fit(budget(&now));
        if now.final_high_quality_textures != was.final_high_quality_textures
            && !previews.changed(&Reach::All).is_empty()
        {
            Some(gone(Gone::All(All::All)))
        } else {
            evicted(&went, scene.as_ref())
        }
    };
    if let Some(payload) = payload {
        cx.emit(INVALIDATED, payload);
    }
}

// ----- fx.preview.stop and the cache --------------------------------------------------------------------------------

/// `fx.preview.stop` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StopParams {
    /// Only this job (default: the one that renders).
    #[serde(default)]
    job_id: Option<String>,
}

/// `{stopped}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct StopOut {
    /// Whether a preview was being rendered, and is no more. What it rendered stays.
    stopped: bool,
}

#[command(
    id = "fx.preview.stop",
    kind = ui,
    label = "Stop the running preview render",
    scopes = [ui],
    needs_project,
    example(title = "Stop the preview render, if there is one", params = "{}"),
    gui = "Effect preview panel: Stop (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_stop(cx: &mut Cx, p: StopParams) -> Result<StopOut, CommandError> {
    let job = running(cx.session()).filter(|j| p.job_id.as_ref().is_none_or(|given| given == j));
    if let Some(job) = job.as_ref().filter(|_| !cx.dry_run()) {
        cx.session().jobs.cancel(job)?;
    }
    Ok(StopOut { stopped: job.is_some() })
}

/// `{freedMB}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Freed {
    /// What the dropped frames held.
    #[serde(rename = "freedMB")]
    freed_mb: f64,
}

fn megabytes(bytes: u64) -> f64 {
    (bytes as f64 / MB as f64 * 1000.0).round() / 1000.0
}

#[command(
    id = "fx.preview.cache.delete",
    kind = ui,
    label = "Clear the rendered-frame cache",
    scopes = [ui],
    needs_project,
    example(title = "Let the rendered frames go", params = "{}"),
    gui = "Effect preview panel: Clear cache (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_cache_delete(cx: &mut Cx, _p: NoParams) -> Result<Freed, CommandError> {
    let generation = cx.project()?.generation;
    let freed = {
        let mut previews = lock(&cx.session().previews);
        let dry = cx.dry_run();
        previews.of(generation).map_or(0, |p| if dry { p.bytes() } else { p.clear() })
    };
    if freed > 0 {
        cx.emit(INVALIDATED, gone(Gone::All(All::All)));
    }
    Ok(Freed { freed_mb: megabytes(freed) })
}

/// A kept frame.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Cached {
    /// The frame.
    frame: u32,
    /// Its size.
    size: Size,
}

/// What a size is in pixels.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Pixels {
    /// The size.
    size: Size,
    /// Pixels across, of the project's camera.
    width: u32,
    /// Pixels down.
    height: u32,
}

/// `fx.preview.status.get`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    /// Whether a job renders now.
    rendering: bool,
    /// That job (`job.list` gives its progress to the session that started it).
    #[serde(skip_serializing_if = "Option::is_none")]
    job_id: Option<String>,
    /// What that job does, such as "frame 12 of 96".
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<String>,
    /// How much of it is done, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    progress: Option<f64>,
    /// Whether a job that was stopped has not ended yet.
    stopping: bool,
    /// What the kept frames of every scene hold.
    #[serde(rename = "cacheUsedMB")]
    cache_used_mb: f64,
    /// The most they may hold (`fx.renderer.options.set previewCacheMB`).
    #[serde(rename = "cacheBudgetMB")]
    cache_budget_mb: u32,
    /// The one in percent of the other.
    used_percent: f64,
    /// The kept frames of the current scene, by size and frame.
    cached_frames: Vec<Cached>,
    /// The sizes in pixels. One that is missing cannot be rendered: it is too large, for a picture or for the cache.
    sizes: Vec<Pixels>,
}

#[command(
    id = "fx.preview.status.get",
    kind = query,
    label = "Rendering state and cache usage",
    scopes = [read],
    needs_project,
    example(title = "What is rendered and how full the cache is", params = "{}"),
    gui = "Effect preview panel: progress and the cache's use (06 §5.2; M7 C7.3b)",
)]
pub(crate) fn fx_preview_status_get(cx: &mut Cx, _p: NoParams) -> Result<Status, CommandError> {
    let scene = render::scene_param(cx, None).ok();
    let generation = cx.project()?.generation;
    let options = cx.ui().drawing().renderer;
    let budget_mb = options.preview_cache_mb;
    let sizes = [Size::Quarter, Size::Half, Size::Full].into_iter().filter_map(|size| {
        let (width, height) = pixels(cx.document().ok()?, size, &options).ok()?;
        Some(Pixels { size, width, height })
    });
    let sizes = sizes.collect();
    let (renders, stops): (Vec<_>, Vec<_>) = unfinished(cx.session()).into_iter().partition(|j| j.cancellable);
    let job = renders.into_iter().next();
    let mut previews = lock(&cx.session().previews);
    let previews = previews.of(generation);
    let used = previews.as_ref().map_or(0, |p| p.bytes());
    Ok(Status {
        rendering: job.is_some(),
        step: job.as_ref().map(|j| j.message.clone()).filter(|m| !m.is_empty()),
        progress: job.as_ref().map(|j| j.progress),
        job_id: job.map(|j| j.job_id),
        stopping: !stops.is_empty(),
        cache_used_mb: megabytes(used),
        cache_budget_mb: budget_mb,
        used_percent: (used as f64 / (f64::from(budget_mb) * MB as f64) * 1000.0).round() / 10.0,
        cached_frames: scene
            .zip(previews)
            .map(|(s, p)| p.frames(&s))
            .unwrap_or_default()
            .into_iter()
            .map(|(size, frame)| Cached { frame, size })
            .collect(),
        sizes,
    })
}

/// `fx.preview.frame.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FrameParams {
    /// The frame of the current scene (default: the current one).
    #[serde(default)]
    frame: Option<i64>,
    /// The size (default: the settings').
    #[serde(default)]
    size: Option<Size>,
}

/// A kept frame, or that there is none.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct FrameOut {
    /// Whether the frame is kept in this size as the document is now.
    cached: bool,
    /// Pixels across, also of a frame that is not kept.
    width: u32,
    /// Pixels down.
    height: u32,
    /// The picture, a PNG in base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    png: Option<String>,
}

#[command(
    id = "fx.preview.frame.get",
    kind = query,
    label = "Cached preview render of a frame as PNG",
    scopes = [read],
    needs_project,
    example(title = "Frame 1 as it was rendered, if it was", params = r#"{"frame": 1, "size": "quarter"}"#),
    agent_only = "the panel reads the same kept picture unencoded, so that it follows playback (06 §5.2; host read `preview_picture`)",
)]
pub(crate) fn fx_preview_frame_get(cx: &mut Cx, p: FrameParams) -> Result<FrameOut, CommandError> {
    if let Some(f) = p.frame {
        ranged("frame", f, FRAMES)?;
    }
    cx.read_off(move |cx| kept_frame(cx, &p))
}

/// The kept picture of a frame of the current scene; without pixels, that none is kept.
///
/// # Errors
/// `project.none`; the frame's range; `fx.previewSizeUnavailable`.
pub(crate) fn kept_picture(cx: &Cx, r: &KeptRequest) -> Result<KeptPicture, CommandError> {
    ranged("frame", r.frame, FRAMES)?;
    let (scene, size) = (render::scene_param(cx, None)?, r.size);
    let frame = render::frame_param(cx, u32::try_from(r.frame).ok())?;
    let p = cx.project()?;
    let (document_rev, generation) = (p.doc.document_rev(), p.generation);
    let found = lock(&cx.session().previews).of(generation).and_then(|p| p.get(&Key { scene, size, frame }));
    Ok(match found {
        Some(p) => KeptPicture { document_rev, frame, width: p.width, height: p.height, pixels: Some(p.pixels) },
        None => {
            let (width, height) = pixels(&p.doc, size, &cx.ui().drawing().renderer)?;
            KeptPicture { document_rev, frame, width, height, pixels: None }
        }
    })
}

fn kept_frame(cx: &Cx, p: &FrameParams) -> Result<FrameOut, CommandError> {
    let size = p.size.unwrap_or(cx.ui().drawing().effect_preview.size);
    let frame = render::frame_param(cx, p.frame.and_then(|f| u32::try_from(f).ok()))?;
    let KeptPicture { width, height, pixels, .. } = kept_picture(cx, &KeptRequest { frame: i64::from(frame), size })?;
    let Some(picture) = pixels else { return Ok(FrameOut { cached: false, width, height, png: None }) };
    render::inline_side(cx, width, height).map_err(smaller)?;
    let png =
        tt_render::encode_png(&picture, width, height).map_err(|e| err("render.failed", e.to_string(), json!({})))?;
    render::observe_cancel()?;
    let (side, max_bytes) = render::inline_limits(cx);
    if png.len() as u64 > max_bytes {
        return Err(smaller(err(
            "render.inlineTooLarge",
            format!("a {width} x {height} image of {} bytes is over the inline limits", png.len()),
            json!({ "maxInlinePixels": side, "maxInlineBytes": max_bytes, "width": width, "height": height,
                    "bytes": png.len() }),
        )));
    }
    Ok(FrameOut { cached: true, width, height, png: Some(tt_persist::b64::encode(&png)) })
}

/// This command has no file output: a frame too large for an answer is asked for smaller, or rendered to a file.
fn smaller(e: CommandError) -> CommandError {
    e.hint("ask for a smaller size, or use render.frame.run with output: \"file\"")
}

// ----- events -------------------------------------------------------------------------------------------------------

/// `fx.preview.frameRendered` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FrameRendered {
    /// The frame.
    frame: u32,
    /// Its size.
    size: Size,
    /// The job that rendered it.
    job_id: String,
}

#[command(
    id = "fx.preview.frameRendered",
    kind = event,
    label = "A preview frame finished rendering",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn fx_preview_frame_rendered(_cx: &mut Cx, _p: NoParams) -> Result<FrameRendered, CommandError> {
    Err(event_not_invocable("fx.preview.frameRendered"))
}

/// Every frame, or these.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum All {
    /// Every kept frame of a scene.
    All,
}

/// The frames that went.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Gone {
    /// All of them.
    All(All),
    /// These.
    Frames(Vec<u32>),
}

/// `fx.preview.invalidated` payload.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Invalidated {
    /// `all`: every frame of the scenes the change reaches, for an edit drops a scene's frames together. Frames: those
    /// of the current scene that went, in one size or more, so that the rest fits the cache.
    frames: Gone,
}

#[command(
    id = "fx.preview.invalidated",
    kind = event,
    label = "Preview cache frames invalidated by an edit",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn fx_preview_invalidated(_cx: &mut Cx, _p: NoParams) -> Result<Invalidated, CommandError> {
    Err(event_not_invocable("fx.preview.invalidated"))
}

// ----- fx.simulation.run --------------------------------------------------------------------------------------------

/// `fx.simulation.run` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SimulationParams {
    /// The particle effect.
    effect_id: String,
    /// The block (default: the one that shows `toFrame`).
    #[serde(default)]
    block_id: Option<String>,
    /// The last frame simulated, one the block shows; with `blockId` also one of its pre-roll.
    to_frame: i64,
}

/// `{framesSimulated, peakCount}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Simulated {
    /// Steps made from the block's first, its pre-roll included.
    frames_simulated: u32,
    /// The most particles alive at once on the way.
    peak_count: u32,
}

#[command(
    id = "fx.simulation.run",
    kind = job,
    label = "Pre-simulate a block up to a frame",
    scopes = [read],
    needs_project,
    example(title = "The Snow effect to its frame 12", params = r#"{"effectId": "scene:\"Intro\"/element:\"Snow\"", "toFrame": 12}"#),
    agent_only = "agents warm the cache and read the peak count (06 §8.1 item 11); the views ask for the frames they show",
)]
pub(crate) fn fx_simulation_run(cx: &mut Cx, p: SimulationParams) -> Result<Job<Simulated>, CommandError> {
    if p.block_id.is_none() {
        ranged("toFrame", p.to_frame, FRAMES)?;
    }
    let open = asked(cx, &p.effect_id, p.block_id.as_deref(), p.to_frame).map_err(|mut e| {
        if e.details["pointer"] == "/frame" {
            e.details["pointer"] = json!("/toFrame");
        }
        e
    })?;
    if cx.dry_run() {
        return Ok(Job::dry());
    }
    let (doc, cache) = (cx.document()?.clone(), cx.planar_cache());
    let frame = i32::try_from(p.to_frame).unwrap_or(i32::MAX);
    let key = cx.origin().session_key();
    let id = cx.session().jobs.submit("fx.simulation.run", &key, move |progress| {
        let out = simulate(&doc, &cache, &open, frame, progress)?;
        serde_json::to_value(out).map_err(|e| CommandError::internal(e.to_string()))
    })?;
    Ok(Job::new(id))
}

/// Simulates an open block; a cancelled job answers what it did.
fn simulate(
    doc: &Document,
    cache: &crate::planar::SharedCache,
    open: &super::fx_block::Open,
    frame: i32,
    progress: &JobProgress,
) -> Result<Simulated, CommandError> {
    let mut out = Simulated { frames_simulated: 0, peak_count: 0 };
    let node = doc.scenes().find_map(|s| tt_anim::hierarchy::find(s.tree(), &open.effect));
    let of = crate::particles::of_block(doc, element(doc, &open.effect)?, node, open.block()?, open.at);
    // A block of a type this version does not know has no particles.
    let Some((input, sprites)) = of else { return Ok(out) };
    let total = i64::from(frame) - i64::from(open.block()?.fixed.simulation_start) + 1;
    let each = &mut |count: usize| {
        out.frames_simulated += 1;
        out.peak_count = out.peak_count.max(u32::try_from(count).unwrap_or(u32::MAX));
        if out.frames_simulated.is_multiple_of(24) {
            let done = f64::from(out.frames_simulated) / total.max(1) as f64;
            progress.report(done, &format!("frame {} of {total}", out.frames_simulated));
        }
        !progress.cancelled()
    };
    let stop = {
        let p = progress.clone();
        move || p.cancelled()
    };
    let done = tt_vector::work::with_stop(stop, || {
        crate::particles::simulated_whole(doc, cache, &sprites, &input, frame, each)
    });
    match done {
        // Stopped before its first step, while a drawing was broken into pieces.
        Err(_) if progress.cancelled() => Ok(out),
        Err(e) => Err(e),
        Ok(_) => Ok(out),
    }
}
