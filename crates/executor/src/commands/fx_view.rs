//! What the compositor draws, what lies under a view point, and the renderer's options (06 §6.8, §6.9, §8.3; M7 C7.2a).
//!
//! Seven of the options are 01 §7.3's preference keys under 06's names, written as `prefs.set` writes them; the other
//! four have no key there and are kept with the user's view settings (SI-265).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::matrix::Mat4;
use tt_anim::num::tidy;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::ElementType;
use tt_registry::{CommandError, codes, command};
use tt_render::scope::ColourTransform;

use super::anim_common::{eval_error, evaluator};
use super::common::{NoParams, event_not_invocable};
use super::fx::ranged;
use super::inspect::{HitOut, hits_over};
use super::render::{Quality, output_size, scene_param};
use super::render_list::{self, Overrides, RenderList, Request};
use super::render_tree::{self, Draw, Kind, Placed};
use super::timing::err;
use crate::cx::Cx;
use crate::particles::{self, Swarm};

// ----- fx.renderList.get --------------------------------------------------------------------------------------------

/// `fx.renderList.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RenderListParams {
    /// The scene (default: the current one).
    #[serde(default)]
    scene_id: Option<String>,
    /// Scene frame.
    frame: i64,
    /// `final`: what a final render draws; `draft`: what the views draw, the all-effects switch honoured.
    #[serde(default)]
    quality: Quality,
    /// After the row of a particle block, a row for each of its particles, back to front.
    #[serde(default)]
    include_particles: bool,
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ItemKind {
    /// A drawing with strokes or fills.
    Vector,
    /// An image, or a drawing that holds bitmaps only.
    Bitmap,
    /// A drawing that holds text only.
    Text,
    /// The particles of a block; with `includeParticles` then each of them, in a row of its own.
    Particles,
    /// What follows, to the matching `scopeEnd`, is drawn as one image that the effect changes.
    ScopeBegin,
    /// The end of the innermost open scope.
    ScopeEnd,
}

/// A scope's operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ScopeName {
    /// Kept inside the mask, whose items come first, each with `role: "mask"`.
    Clip,
    /// Its colours transformed as one picture.
    Flatten,
    /// Blurred.
    Blur,
    /// One colour in the items' shape: a shadow.
    ShadowPass,
}

/// What an item is for, beside content (SI-261).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ItemRole {
    /// Part of a clip's mask: its shape counts and it is not drawn.
    Mask,
}

/// `{mult, add}`, each red, green, blue, alpha.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub(crate) struct ColourOut {
    /// Factors, 0 to 1.
    mult: [f64; 4],
    /// Added after the factors, −255 to 255.
    add: [f64; 4],
}

impl From<ColourTransform> for ColourOut {
    fn from(t: ColourTransform) -> Self {
        Self { mult: t.mult.map(tidy), add: t.add.map(tidy) }
    }
}

/// One row of the render list.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RenderItem {
    /// Its place, 0 drawn first.
    order: u32,
    /// The element; of a scope, its effect.
    element_id: String,
    /// The drawing shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    drawing_id: Option<String>,
    /// What it is.
    kind: ItemKind,
    /// Of a scope: what the effect does with the image.
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<ScopeName>,
    /// Of a scope: the effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    effect_id: Option<String>,
    /// `mask`: part of a clip's mask. Absent: content.
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<ItemRole>,
    /// Where it is in the scene, 16 numbers row-major; a shadow's copy already moved.
    world_matrix: Vec<f64>,
    /// The colour transform applied to it: of a drawing, the ones above it that need no image of their own.
    colour_transform: ColourOut,
}

/// `{items}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RenderItems {
    /// Back to front.
    items: Vec<RenderItem>,
}

/// What a drawing is made of, for its row's kind.
fn drawing_kind(doc: &Document, element: ElementType, drawing: Option<&Id>) -> ItemKind {
    use tt_model::entities::drawing::{DrawingNode, NodeKind};
    fn leaves(nodes: &[DrawingNode], text: &mut bool, bitmap: &mut bool, vector: &mut bool) {
        for n in nodes {
            match n.kind() {
                NodeKind::Text => *text = true,
                NodeKind::Bitmap => *bitmap = true,
                NodeKind::Group => leaves(n.children().as_deref().unwrap_or_default(), text, bitmap, vector),
                // An empty layer draws nothing: zones are bounded by strokes.
                NodeKind::Layer => *vector |= n.strokes().as_ref().is_some_and(|s| !s.is_empty()),
            }
        }
    }
    let (mut text, mut bitmap, mut vector) = (false, false, false);
    if let Some(d) = drawing.and_then(|d| doc.drawing(d)) {
        leaves(d.nodes(), &mut text, &mut bitmap, &mut vector);
    }
    match (text, bitmap, vector) {
        _ if element == ElementType::Image => ItemKind::Bitmap,
        (true, false, false) => ItemKind::Text,
        (false, true, false) => ItemKind::Bitmap,
        _ => ItemKind::Vector,
    }
}

/// The most rows an answer with every particle has.
const MAX_ROWS: usize = 10_000;

/// Walks what a frame draws into rows.
struct Rows<'a> {
    doc: &'a Document,
    cache: crate::planar::SharedCache,
    list: &'a RenderList,
    /// The world matrices of the effects with a scope.
    worlds: std::collections::BTreeMap<Id, Mat4>,
    /// A row for each particle.
    particles: bool,
    out: Vec<RenderItem>,
}

impl Rows<'_> {
    fn push(&mut self, item: RenderItem) {
        let order = u32::try_from(self.out.len()).unwrap_or(u32::MAX);
        self.out.push(RenderItem { order, ..item });
    }

    fn drawing(&mut self, p: &Placed, mask: bool) {
        let Some(e) = self.list.entries.get(p.entry).filter(|_| p.live) else { return };
        let world = p.moved.as_ref().map_or(e.world, |m| m.mul(&e.world));
        self.push(RenderItem {
            order: 0,
            element_id: e.id.as_str().to_owned(),
            drawing_id: e.drawing.as_ref().map(|d| d.as_str().to_owned()),
            kind: drawing_kind(self.doc, e.kind, e.drawing.as_ref()),
            scope: None,
            effect_id: None,
            role: mask.then_some(ItemRole::Mask),
            world_matrix: world.0.map(tidy).to_vec(),
            colour_transform: p.colour.into(),
        });
    }

    /// The row of a particle block, and those of its particles.
    fn swarm(&mut self, s: &Swarm, mask: bool) -> Result<(), CommandError> {
        if !s.live {
            return Ok(());
        }
        let world = s.moved.map_or(s.world, |m| m.mul(&s.world));
        let row = |drawing_id: Option<String>, at: &Mat4| RenderItem {
            order: 0,
            element_id: s.effect.as_str().to_owned(),
            drawing_id,
            kind: ItemKind::Particles,
            scope: None,
            effect_id: Some(s.effect.as_str().to_owned()),
            role: mask.then_some(ItemRole::Mask),
            world_matrix: at.0.map(tidy).to_vec(),
            colour_transform: s.colour.into(),
        };
        self.push(row(None, &world));
        if !self.particles {
            return Ok(());
        }
        let of = particles::stepped(self.doc, &self.cache, &s.sprites, (&s.block, &s.input), s.frame)?;
        let places = of.places;
        if self.out.len().saturating_add(places.len()) > MAX_ROWS {
            return Err(err(
                "limit.exceeded",
                format!("the list has more than {MAX_ROWS} rows with every particle"),
                json!({ "limit": "renderItems", "max": MAX_ROWS, "pointer": "/includeParticles" }),
            )
            .hint("fx.particles.get answers one block's particles"));
        }
        for (p, at) in particles::ordered(&places, &world) {
            // A shatter's particle is a piece of one drawing.
            let variant = of.broken.as_ref().map_or(p.variant, |b| b.picture);
            self.push(row(s.sprites.drawing(variant), &at));
        }
        Ok(())
    }

    fn walk(&mut self, draws: &[Draw], mask: bool) -> Result<(), CommandError> {
        for d in draws {
            let g = match d {
                Draw::One(p) => {
                    self.drawing(p, mask);
                    continue;
                }
                Draw::Particles(s) => {
                    self.swarm(s, mask)?;
                    continue;
                }
                Draw::Scope(g) => g,
            };
            let (scope, colour) = match &g.kind {
                Kind::Clip { .. } => (ScopeName::Clip, ColourTransform::IDENTITY),
                Kind::Flatten(t) => (ScopeName::Flatten, *t),
                Kind::Blur { .. } => (ScopeName::Blur, ColourTransform::IDENTITY),
                Kind::Shadow { .. } => (ScopeName::ShadowPass, ColourTransform::IDENTITY),
            };
            let id = g.effect.as_str().to_owned();
            let begin = RenderItem {
                order: 0,
                element_id: id.clone(),
                drawing_id: None,
                kind: ItemKind::ScopeBegin,
                scope: Some(scope),
                effect_id: Some(id),
                role: mask.then_some(ItemRole::Mask),
                world_matrix: self.worlds.get(&g.effect).unwrap_or(&Mat4::IDENTITY).0.map(tidy).to_vec(),
                colour_transform: colour.into(),
            };
            let end = RenderItem { kind: ItemKind::ScopeEnd, ..begin.clone() };
            self.push(begin);
            if let Kind::Clip { mask, .. } = &g.kind {
                self.walk(mask, true)?;
            }
            self.walk(&g.draws, mask)?;
            self.push(end);
        }
        Ok(())
    }
}

/// The effects that have a scope in `draws`.
fn scoped(draws: &[Draw], out: &mut std::collections::BTreeSet<Id>) {
    for d in draws {
        if let Draw::Scope(g) = d {
            out.insert(g.effect.clone());
            if let Kind::Clip { mask, .. } = &g.kind {
                scoped(mask, out);
            }
            scoped(&g.draws, out);
        }
    }
}

#[command(
    id = "fx.renderList.get",
    kind = query,
    label = "Compositor output for a frame: ordered drawables with transforms, colour transfo",
    scopes = [read],
    needs_project,
    example(title = "What frame 1 of the Intro scene is made of", params = r#"{"sceneId": "scene:\"Intro\"", "frame": 1}"#),
    agent_only = "agents verify order, scopes and transforms without pixels (06 §8.1 item 9); the views draw it",
)]
pub(crate) fn fx_render_list_get(cx: &mut Cx, p: RenderListParams) -> Result<RenderItems, CommandError> {
    ranged("frame", p.frame, super::fx::FRAMES)?;
    if p.include_particles { cx.read_off(move |cx| render_items(cx, &p)) } else { render_items(cx, &p) }
}

fn render_items(cx: &mut Cx, p: &RenderListParams) -> Result<RenderItems, CommandError> {
    let scene = scene_param(cx, p.scene_id.as_deref())?;
    let doc = cx.document()?.clone();
    let (width, height) = output_size(&doc, None, None, 1.0)?;
    let req = Request {
        scene: &scene,
        frame: u32::try_from(p.frame).unwrap_or(1),
        camera: None,
        width,
        height,
        only: None,
        overrides: &Overrides::NONE,
        never_wait: false,
        effects: p.quality == Quality::Final || super::anim_display::effects_shown(cx),
        stand: None,
    };
    let mut ev = evaluator(&doc, "reading the render list");
    let list = render_list::build(&doc, &req, &mut ev)?;
    let mut ids = std::collections::BTreeSet::new();
    scoped(&list.draws, &mut ids);
    let mut worlds = std::collections::BTreeMap::new();
    for id in ids {
        // Where the picture has the effect: displaced by the Shakes above it, as its elements are.
        let world = ev.world(&id, p.frame as f64).map_err(eval_error)?;
        let shift = render_tree::shift_above(&doc, &mut ev, &id, p.frame as f64)?;
        worlds.insert(id, render_list::moved_by(&world, shift));
    }
    drop(ev);
    for w in &list.warnings {
        let of = |k: &str| w.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let code = of("code");
        let why = match code.as_str() {
            "fx.shadowDegenerate" => "the shadow's transform flattens it to a line: no shadow is drawn",
            _ => "an effect could not be drawn as it is set",
        };
        cx.warn(&code, why, vec![of("effectId")]);
    }
    let cache = cx.planar_cache();
    let mut rows = Rows { doc: &doc, cache, list: &list, worlds, particles: p.include_particles, out: Vec::new() };
    rows.walk(&list.draws, false)?;
    Ok(RenderItems { items: rows.out })
}

// ----- fx.hitTest.run -----------------------------------------------------------------------------------------------

/// The largest radius, view pixels.
const MAX_RADIUS: i64 = 20;

fn three() -> i64 {
    3
}

/// `fx.hitTest.run` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct HitParams {
    /// The view (`view.list`).
    view_id: String,
    /// View pixels from the view's left edge.
    x: f64,
    /// View pixels from its top edge.
    y: f64,
    /// How far around the point to look, in whole view pixels, 0 to 20.
    #[serde(default = "three")]
    radius: i64,
}

/// One object under the point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PickHit {
    /// The object: one of a drawing, or an element seen edge-on in a Top or Side view.
    object_id: String,
    /// `zone`, `brush`, `pencil`, `text`, `bitmap`; `element` or `camera` in a Top or Side view.
    kind: String,
    /// The element it is in.
    element_id: String,
}

/// `{hits}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PickHits {
    /// Top-most first.
    hits: Vec<PickHit>,
}

/// Merges the hits of one more point, top-most first, into `all`: an object goes just before the next one of its own
/// point that is there already. Objects of one drawing that no point has together stay in the order found, the nearest
/// to the asked point first.
fn merge(all: &mut Vec<PickHit>, more: Vec<HitOut>) {
    let mut before = all.len();
    for h in more.into_iter().rev() {
        let h = PickHit { object_id: h.object_id, kind: h.kind, element_id: h.element_id };
        match all.iter().position(|a| *a == h) {
            Some(at) => before = at,
            None => all.insert(before, h),
        }
    }
}

#[command(
    id = "fx.hitTest.run",
    kind = query,
    label = "Identify pickable objects under a view position",
    scopes = [read],
    needs_project,
    example(title = "What is under a point of the Camera view", params = r#"{"viewId": "cameraView", "x": 400, "y": 300}"#),
    agent_only = "agents pick as a click does, with its tolerance (06 §6.8); inspect.hitTest answers one exact point",
)]
pub(crate) fn fx_hit_test_run(cx: &mut Cx, p: HitParams) -> Result<PickHits, CommandError> {
    ranged("radius", p.radius, (0, MAX_RADIUS))?;
    if !(p.x.is_finite() && p.y.is_finite()) {
        return Err(super::common::invalid("/x", "the point must be finite"));
    }
    let r = i32::try_from(p.radius).unwrap_or(0);
    // Every view pixel within the radius, the asked one first.
    let mut around: Vec<(i32, i32)> = (-r..=r)
        .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
        .filter(|(dx, dy)| dx * dx + dy * dy <= r * r)
        .collect();
    around.sort_by_key(|(dx, dy)| (dx * dx + dy * dy, *dy, *dx));
    let points: Vec<crate::shell::Point> = around
        .into_iter()
        .map(|(dx, dy)| crate::shell::Point { x: p.x + f64::from(dx), y: p.y + f64::from(dy) })
        .collect();
    cx.read_off(move |cx| picked(cx, &p.view_id, &points, f64::from(r)))
}

/// What a view shows at any of `points`, top-most first.
fn picked(cx: &Cx, view: &str, points: &[crate::shell::Point], near: f64) -> Result<PickHits, CommandError> {
    let (found, ranks) = hits_over(cx, view, points, near)?;
    let mut hits = Vec::new();
    for one in found {
        merge(&mut hits, one);
    }
    // Elements as they are drawn, whatever point found them.
    hits.sort_by_key(|h| ranks.get(&h.element_id).copied().unwrap_or(0));
    Ok(PickHits { hits })
}

// ----- fx.renderer.options.* ----------------------------------------------------------------------------------------

/// The renderer options without a key in 01 §7.3, kept with the user's view settings (SI-265).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct RendererOptions {
    /// Redraw only an overlay while a drawing tool works.
    pub overlay_buffering: bool,
    /// Filtered sampling of images and textures in final renders.
    pub final_high_quality_textures: bool,
    /// The final renderer's texture cache, MB (`null`: the recommended value).
    #[serde(rename = "finalTextureCacheMB")]
    pub final_texture_cache_mb: Option<u32>,
    /// The effect preview's cache, MB.
    #[serde(rename = "previewCacheMB")]
    pub preview_cache_mb: u32,
}

impl Default for RendererOptions {
    fn default() -> Self {
        Self {
            overlay_buffering: true,
            final_high_quality_textures: true,
            final_texture_cache_mb: None,
            preview_cache_mb: 200,
        }
    }
}

impl RendererOptions {
    /// The range of the final renderer's texture cache, MB.
    pub const TEXTURE_CACHE: (i64, i64) = (64, 65_536);
    /// The range of the effect preview's cache, MB (06 §6.9).
    pub const PREVIEW_CACHE: (i64, i64) = (50, 4_000);

    /// A value outside its range falls back to the default alone.
    pub(crate) fn sanitize(&mut self) {
        let inside = |v: u32, (lo, hi): (i64, i64)| (lo..=hi).contains(&i64::from(v));
        if self.final_texture_cache_mb.is_some_and(|v| !inside(v, Self::TEXTURE_CACHE)) {
            self.final_texture_cache_mb = None;
        }
        if !inside(self.preview_cache_mb, Self::PREVIEW_CACHE) {
            self.preview_cache_mb = Self::default().preview_cache_mb;
        }
    }
}

/// The options that are preferences: 06's name, the 01 §7.3 key, and whether it applies after a restart.
const KEYED: [(&str, &str, bool); 7] = [
    ("interactiveAntialiasing", "display.antiAliasing", false),
    ("antialiasToolOverlays", super::anim_display::SMOOTH_TOOLS_KEY, false),
    ("smoothMotionPaths", super::anim_display::SMOOTH_PATHS_KEY, false),
    ("filterTextures", "display.smoothBitmaps", false),
    ("fastCentrelineStrokes", "display.fastPencilRendering", true),
    ("displayBitmapMaxSize", "display.bitmapPreviewMaxSize", false),
    ("bitmapMemoryPercent", "display.cacheMemoryPercent", false),
];

/// Whether a preference key is one of the renderer's options.
pub(crate) fn option_of_key(key: &str) -> Option<(&'static str, bool)> {
    KEYED.iter().find(|(_, k, _)| *k == key).map(|(name, _, restart)| (*name, *restart))
}

/// The texture cache recommended for a machine: an eighth of its memory, 256 MB to 2 GB; 512 MB when it is not known.
fn recommended_cache(memory_mb: Option<u64>) -> u32 {
    memory_mb.map_or(512, |mb| u32::try_from((mb / 8).clamp(256, 2_048)).unwrap_or(2_048))
}

/// Every option's value now.
pub(crate) fn options(cx: &Cx) -> Map<String, Value> {
    let mut out: Map<String, Value> =
        KEYED.iter().map(|(name, key, _)| ((*name).to_owned(), cx.pref(key).unwrap_or(Value::Null))).collect();
    let o = cx.ui().drawing().renderer;
    let cache = o.final_texture_cache_mb.unwrap_or_else(|| recommended_cache(tt_persist::host::memory_mb()));
    out.insert("overlayBuffering".into(), json!(o.overlay_buffering));
    out.insert("finalHighQualityTextures".into(), json!(o.final_high_quality_textures));
    out.insert("finalTextureCacheMB".into(), json!(cache));
    out.insert("previewCacheMB".into(), json!(o.preview_cache_mb));
    out
}

/// Announces changed options, from whichever command changed them.
pub(crate) fn announce(cx: &mut Cx, values: &Map<String, Value>, restart: bool) {
    cx.emit("fx.renderer.options.changed", json!({ "values": values, "restartRequired": restart }));
}

/// Whether a render samples images and textures filtered: a final one by its own option, a draft as the views do.
pub(crate) fn smooth_textures(cx: &Cx, quality: Quality) -> bool {
    match quality {
        Quality::Final => cx.ui().drawing().renderer.final_high_quality_textures,
        Quality::Draft => cx.pref("display.smoothBitmaps").and_then(|v| v.as_bool()).unwrap_or(true),
    }
}

/// `{values}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct OptionsOut {
    /// `interactiveAntialiasing`, `antialiasToolOverlays`, `smoothMotionPaths`, `filterTextures`,
    /// `fastCentrelineStrokes`, `displayBitmapMaxSize` (0: no cap), `bitmapMemoryPercent`, `overlayBuffering`,
    /// `finalHighQualityTextures`, `finalTextureCacheMB` and `previewCacheMB`.
    values: Map<String, Value>,
}

#[command(
    id = "fx.renderer.options.get",
    kind = query,
    label = "Display-quality and renderer options",
    scopes = [read],
    needs_project,
    example(title = "The renderer's options", params = "{}"),
    gui = "Preferences: Display (06 §6.9; M7 C7.2b)",
)]
pub(crate) fn fx_renderer_options_get(cx: &mut Cx, _p: NoParams) -> Result<OptionsOut, CommandError> {
    Ok(OptionsOut { values: options(cx) })
}

/// `fx.renderer.options.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OptionsSetParams {
    /// New values by option name (`fx.renderer.options.get` lists them); the others stay.
    values: Map<String, Value>,
}

/// `{values, restartRequired}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OptionsSet {
    /// Every option now.
    values: Map<String, Value>,
    /// Whether a change of this call waits for a restart.
    restart_required: bool,
}

fn wrong(name: &str, what: &str) -> CommandError {
    err(
        codes::ARG_INVALID,
        format!("`{name}` takes {what}"),
        json!({ "pointer": format!("/values/{name}"), "option": name }),
    )
}

/// A whole number of megabytes in a range.
fn megabytes(name: &str, v: &Value, range: (i64, i64)) -> Result<u32, CommandError> {
    let n = v.as_i64().ok_or_else(|| wrong(name, "a whole number of megabytes"))?;
    ranged(name, n, range).map_err(|mut e| {
        e.details["pointer"] = json!(format!("/values/{name}"));
        e
    })?;
    Ok(u32::try_from(n).unwrap_or(0))
}

#[command(
    id = "fx.renderer.options.set",
    kind = ui,
    label = "Change display-quality and renderer options",
    scopes = [ui],
    needs_project,
    example(title = "Filtered textures in the views, unfiltered in final renders", params = r#"{"values": {"filterTextures": true, "finalHighQualityTextures": false}}"#),
    gui = "Preferences: Display (06 §6.9; M7 C7.2b)",
)]
pub(crate) fn fx_renderer_options_set(cx: &mut Cx, p: OptionsSetParams) -> Result<OptionsSet, CommandError> {
    let before = options(cx);
    let mut own = cx.ui().drawing().renderer;
    let mut keyed = Map::new();
    let themes = cx.session().env.settings.theme_ids();
    for (name, v) in &p.values {
        if let Some((_, key, _)) = KEYED.iter().find(|(n, _, _)| n == name) {
            let v = crate::prefs::validate(key, v, &themes).map_err(|mut e| {
                e.details["pointer"] = json!(format!("/values/{name}"));
                e
            })?;
            keyed.insert((*key).to_owned(), v);
            continue;
        }
        let flag = || v.as_bool().ok_or_else(|| wrong(name, "true or false"));
        match name.as_str() {
            "overlayBuffering" => own.overlay_buffering = flag()?,
            "finalHighQualityTextures" => own.final_high_quality_textures = flag()?,
            "finalTextureCacheMB" => {
                own.final_texture_cache_mb = Some(megabytes(name, v, RendererOptions::TEXTURE_CACHE)?);
            }
            "previewCacheMB" => own.preview_cache_mb = megabytes(name, v, RendererOptions::PREVIEW_CACHE)?,
            _ => {
                return Err(err(
                    codes::ARG_INVALID,
                    format!("there is no renderer option `{name}`"),
                    json!({ "pointer": format!("/values/{}", tt_model::pointer::escape(name)), "option": name,
                            "known": before.keys().collect::<Vec<_>>() }),
                ));
            }
        }
    }
    // The keys announce themselves wherever they are set; the others are only set here.
    if !keyed.is_empty() {
        super::prefs::stage(cx, keyed)?;
    }
    let was = cx.ui().drawing().renderer;
    if own != was {
        cx.ui_mut().drawing_mut().renderer = own;
        super::fx_preview::options_changed(cx, &was);
        let now = options(cx);
        let changed =
            now.into_iter().filter(|(k, v)| !KEYED.iter().any(|(n, _, _)| n == k) && before.get(k) != Some(v));
        let changed: Map<String, Value> = changed.collect();
        if !changed.is_empty() {
            announce(cx, &changed, false);
        }
    }
    let values = options(cx);
    let restart_required = KEYED.iter().any(|(n, _, restart)| *restart && before.get(*n) != values.get(*n));
    if restart_required {
        cx.warn(
            "fx.optionRequiresRestart",
            "`fastCentrelineStrokes` applies when the application starts again",
            vec![],
        );
    }
    Ok(OptionsSet { values, restart_required })
}

/// `fx.renderer.options.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OptionsChanged {
    /// The options that changed, with their values now.
    values: Map<String, Value>,
    /// Whether one of them waits for a restart.
    restart_required: bool,
}

#[command(
    id = "fx.renderer.options.changed",
    kind = event,
    label = "Renderer options changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn fx_renderer_options_changed(_cx: &mut Cx, _p: NoParams) -> Result<OptionsChanged, CommandError> {
    Err(event_not_invocable("fx.renderer.options.changed"))
}

// ----- fx.renderer.capabilities.get ---------------------------------------------------------------------------------

/// What the window's canvas draws with, as the window reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayDevice {
    /// The views are drawn by a graphics processor.
    pub gpu: bool,
    /// The longest side of a texture it takes, in pixels.
    pub max_texture: u32,
    /// It smooths edges.
    pub antialiasing: bool,
}

/// `{gpuAccelerated, maxTextureSize, interactiveAntialiasingSupported, systemMemoryMB, recommendedTextureCacheMB}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Capabilities {
    /// Whether the views are drawn by a graphics processor (`false` without a window).
    gpu_accelerated: bool,
    /// The longest side of a texture the views take; without a window, of an image the final renderer takes.
    max_texture_size: u32,
    /// Whether the views can smooth edges. Final renders always do.
    interactive_antialiasing_supported: bool,
    /// The computer's memory in MB (`null` when it cannot be read).
    #[serde(rename = "systemMemoryMB")]
    system_memory_mb: Option<u64>,
    /// The texture cache recommended for it, in MB.
    #[serde(rename = "recommendedTextureCacheMB")]
    recommended_texture_cache_mb: u32,
}

#[command(
    id = "fx.renderer.capabilities.get",
    kind = query,
    label = "Renderer capabilities and computed recommendations",
    scopes = [read],
    needs_project,
    example(title = "What this computer's renderer can do", params = "{}"),
    gui = "Preferences: Display, the recommended cache size (06 §6.9; M7 C7.2b)",
)]
pub(crate) fn fx_renderer_capabilities_get(cx: &mut Cx, _p: NoParams) -> Result<Capabilities, CommandError> {
    let device = cx.session().display_device;
    let memory = tt_persist::host::memory_mb();
    Ok(Capabilities {
        gpu_accelerated: device.is_some_and(|d| d.gpu),
        max_texture_size: device.map_or(super::draw_render::MAX_TEXTURE_SIDE, |d| d.max_texture),
        interactive_antialiasing_supported: device.is_some_and(|d| d.antialiasing),
        system_memory_mb: memory,
        recommended_texture_cache_mb: recommended_cache(memory),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &str) -> HitOut {
        HitOut::of("el", id, "zone")
    }

    /// The order of two objects comes from a point where both lie; a point that has one alone does not turn it.
    #[test]
    fn merged_hits_keep_the_order_of_the_point_that_has_both() {
        let ids = |v: &[PickHit]| v.iter().map(|h| h.object_id.clone()).collect::<Vec<_>>().join(" ");
        let mut all = Vec::new();
        merge(&mut all, vec![hit("low")]);
        merge(&mut all, vec![hit("top"), hit("low")]);
        merge(&mut all, vec![hit("middle"), hit("low")]);
        assert_eq!(ids(&all), "top middle low");
        merge(&mut all, vec![hit("top"), hit("low"), hit("floor")]);
        assert_eq!(ids(&all), "top middle low floor");
        merge(&mut all, vec![]);
        assert_eq!(all.len(), 4);
    }

    /// The recommendation follows the memory, within its bounds, and has an answer when the memory is not known.
    #[test]
    fn the_recommended_cache_is_an_eighth_of_the_memory_within_bounds() {
        let got = [Some(1_024), Some(8_192), Some(65_536), None].map(recommended_cache);
        assert_eq!(got, [256, 1_024, 2_048, 512]);
    }
}
