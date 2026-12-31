//! The user's drawing settings (02 §5, §6.2-6.3, §7.7, §10, §12.3; M4 C4.2, reviews/M4-design-gestures.md §1): the
//! active tool and the last-used tool per group, per-tool options, the global drawing toggles, symmetry, tablet input
//! settings and the drawing aids. User scope: kept in [`crate::ui::UiState`] (so rollback and savepoints carry it), not
//! undoable (02 §12.1), and written to the `drawing` settings file whenever it changes, under the settings files'
//! version, shape and corrupt-file rules (ADR-0021 decision 13; ruling D-7d). Pens and the current pens are project
//! scope and live elsewhere (the document; the project's `session.json`).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Tool groups in palette order with their tools in order (02 §5.1).
pub const GROUPS: &[(&str, &[&str])] = &[
    ("select", &["select", "contourEditor", "perspective", "repositionAll"]),
    ("brush", &["brush", "pencil", "rectangle", "ellipse", "polyline", "line"]),
    ("paint", &["paint", "unpaint", "paintUnpainted", "dropper", "closeGap", "stroke", "editTexture"]),
    ("eraser", &["eraser", "cutter", "scissor"]),
    ("navigate", &["zoom", "grabber"]),
    ("text", &["text"]),
];

/// The group of a tool.
#[must_use]
pub fn group_of(tool: &str) -> Option<&'static str> {
    GROUPS.iter().find(|(_, tools)| tools.contains(&tool)).map(|(g, _)| *g)
}

/// Whether `tool` is a tool id.
#[must_use]
pub fn is_tool(tool: &str) -> bool {
    group_of(tool).is_some()
}

/// The options a tool has, with their defaults (02 §7.7; the option commands of 02 §13.2). Tools without options have
/// none (02 §1.3: "a tool with no options says so").
#[must_use]
pub fn default_options(tool: &str) -> Map<String, Value> {
    let v = match tool {
        "select" => json!({ "rectRule": "inside" }),
        // 02 §7.7 line 707 (design note 4 §8; SI-188): the envelope's mapping, sent with every Perspective gesture.
        "perspective" => json!({ "mapping": "auto" }),
        "pencil" | "rectangle" | "ellipse" | "line" => json!({ "thicknessSource": "penMax", "thickness": null }),
        "polyline" => json!({ "snap": true, "snapRadius": 8, "thicknessSource": "penMax", "thickness": null }),
        "text" => json!({ "font": null, "size": 36, "bold": false, "italic": false, "baseline": "normal", "kerning": 0,
                          "autoKern": true, "align": "left", "leftMargin": 0, "rightMargin": 0, "indent": 0,
                          "lineSpacing": 0, "outlineColourId": null }),
        _ => json!({}),
    };
    v.as_object().cloned().unwrap_or_default()
}

/// Checks one option value of a tool; `Err` names the reason (`tool.notApplicable` for an unknown option,
/// `tool.valueOutOfRange` for a value outside its range).
///
/// # Errors
/// `(code, message)`.
pub fn check_option(tool: &str, key: &str, v: &Value) -> Result<(), (&'static str, String)> {
    let defaults = default_options(tool);
    if !defaults.contains_key(key) {
        return Err(("tool.notApplicable", format!("the {tool} tool has no option `{key}`")));
    }
    let num = |lo: f64, hi: f64| v.as_f64().is_some_and(|x| x.is_finite() && (lo..=hi).contains(&x));
    let ok = match (tool, key) {
        ("select", "rectRule") => matches!(v.as_str(), Some("inside" | "intersect")),
        ("perspective", "mapping") => matches!(v.as_str(), Some("auto" | "projective" | "bilinear")),
        (_, "thicknessSource") => matches!(v.as_str(), Some("penMax" | "fixed")),
        (_, "thickness") => v.is_null() || num(0.0, 100.0),
        ("polyline", "snap") | ("text", "bold" | "italic" | "autoKern") => v.is_boolean(),
        ("polyline", "snapRadius") => num(1.0, 50.0),
        ("text", "font") => v.is_null() || v.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 256),
        ("text", "size") => num(1.0, 512.0),
        ("text", "baseline") => matches!(v.as_str(), Some("normal" | "subscript" | "superscript")),
        ("text", "kerning") => v.as_i64().is_some_and(|k| (-60..=60).contains(&k)),
        ("text", "align") => matches!(v.as_str(), Some("left" | "centre" | "right" | "justify")),
        // 02 §7.6.1: margins 0-1000 du, indent and line spacing -99-1000 du (C42A-R1-03).
        ("text", "leftMargin" | "rightMargin") => num(0.0, 1000.0),
        ("text", "indent" | "lineSpacing") => num(-99.0, 1000.0),
        ("text", "outlineColourId") => v.is_null() || v.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 256),
        _ => true,
    };
    if ok { Ok(()) } else { Err(("tool.valueOutOfRange", format!("`{key}` of the {tool} tool is out of range"))) }
}

/// An onion-skin count is 0-3 (02 §10.2): the one rule of `drawAid.onionSkin.set` and of a restored file.
#[must_use]
pub fn onion_count_ok(n: i64) -> bool {
    (0..=3).contains(&n)
}

/// A colour as the aids store it (`#RRGGBBAA`), or `None` when `c` is not `#RRGGBB` or `#RRGGBBAA`: the one rule of the
/// colour-taking aid commands and of a restored file.
#[must_use]
pub fn aid_colour(c: &str) -> Option<String> {
    tt_model::value::Colour::parse(c).ok().map(|c| c.to_string())
}

/// Symmetry (02 §6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct SymmetrySetting {
    /// `none`, `mirror` or `kaleidoscope`.
    pub mode: String,
    /// Angle, 0-360°.
    pub angle: f64,
    /// Mirrors, 2-16.
    pub mirrors: i64,
}

impl Default for SymmetrySetting {
    fn default() -> Self {
        Self { mode: "none".into(), angle: 0.0, mirrors: 6 }
    }
}

/// Tablet input settings (02 §6.3).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct TabletSetting {
    /// The tablet acts as a mouse.
    pub ignore_tablet: bool,
    /// Portrait-mode correction.
    pub portrait_correction: bool,
    /// Compatibility handling.
    pub compatibility_mode: bool,
    /// The input interface: `alternative`, or `null` for the platform default (01 §7.3 `tablet.alternativeInput`).
    pub input_interface: Option<String>,
}

/// The grid (02 §10.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Grid {
    /// Shown.
    pub visible: bool,
    /// `normal`, `field12` or `field16`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Drawn over the drawings.
    pub overlay: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self { visible: false, ty: "normal".into(), overlay: false }
    }
}

/// Onion skin (02 §10.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct OnionSkin {
    /// Master switch.
    pub enabled: bool,
    /// Previous drawings, 0-3.
    pub previous: i64,
    /// Next drawings, 0-3.
    pub next: i64,
}

impl Default for OnionSkin {
    fn default() -> Self {
        Self { enabled: false, previous: 1, next: 0 }
    }
}

/// Onion-skin appearance (02 §10.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct OnionSkinStyle {
    /// Outlines only.
    pub outline: bool,
    /// Semi-transparent.
    pub transparency: bool,
    /// Tinted.
    pub colour_shading: bool,
    /// Tint of previous drawings.
    pub previous_colour: String,
    /// Tint of next drawings.
    pub next_colour: String,
}

impl Default for OnionSkinStyle {
    fn default() -> Self {
        Self {
            outline: false,
            transparency: true,
            colour_shading: true,
            previous_colour: "#FF0000FF".into(),
            next_colour: "#00C000FF".into(),
        }
    }
}

/// Light-table shading (02 §10.3-10.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Shade {
    /// The auto light table is washed out.
    pub auto: bool,
    /// Static light-table entries are washed out.
    #[serde(rename = "static")]
    pub stat: bool,
}

impl Default for Shade {
    fn default() -> Self {
        Self { auto: true, stat: true }
    }
}

/// Camera-view selection display (02 §10.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct SelectionDisplay {
    /// Outline on selection.
    pub outline_on_selection: bool,
    /// Box highlighting.
    pub box_highlighting: bool,
    /// Selection always visible (01 §7.3 `staging.selection.alwaysVisible`). Default off, M4's, which a reviewer test
    /// pins (`c43a_r1_review` case 6; ruling F-15: kept and sent to the orchestrator), where 01 says on.
    pub keep_selection_visible: bool,
}

impl Default for SelectionDisplay {
    fn default() -> Self {
        Self { outline_on_selection: false, box_highlighting: true, keep_selection_visible: false }
    }
}

/// Drawing View background (02 §10.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Background {
    /// Colour.
    pub colour: String,
    /// Use the scene's background colour instead.
    pub use_scene_colour: bool,
}

impl Default for Background {
    fn default() -> Self {
        Self { colour: "#F0F0F0FF".into(), use_scene_colour: false }
    }
}

/// The drawing aids (02 §10).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Aids {
    /// Grid.
    pub grid: Grid,
    /// Onion skin.
    pub onion_skin: OnionSkin,
    /// Onion-skin appearance.
    pub onion_skin_style: OnionSkinStyle,
    /// Auto light table on.
    pub auto_light_table: bool,
    /// Light-table shading.
    pub light_table_shade: Shade,
    /// The static light-table panel shown.
    pub static_light_table_panel: bool,
    /// Show Strokes.
    pub strokes: bool,
    /// Show current drawing on top (Camera View).
    pub current_on_top: bool,
    /// Selection display.
    /// Background.
    pub background: Background,
}

/// The Exposure Sheet's panels and display options (04 §12.2: the panels' shown state is remembered across sessions;
/// §12.4: the display options are persisted; M5 C5.2a), kept with the user's view settings in this file. The
/// light-table panel's shown state is the aids' ([`Aids::static_light_table_panel`]): one state with
/// `drawAid.staticLightTablePanel.set` (ruling E-57).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct XsheetView {
    /// The element list panel shown (04 §12.2, optional: hidden by default).
    pub element_list: bool,
    /// The toolbar shown (04 §12.1).
    pub toolbar: bool,
    /// Thumbnails in cells (04 §12.4).
    pub thumbnails: bool,
    /// The drawing name repeated in every held cell (otherwise a hold line, 04 §12.3).
    pub exposure_text: bool,
    /// The element-name prefix in cell labels (`<element>-<drawing>`, 04 §12.3).
    pub element_names: bool,
    /// Element and cell note indicators.
    pub notes: bool,
}

impl Default for XsheetView {
    fn default() -> Self {
        Self {
            element_list: false,
            toolbar: true,
            thumbnails: false,
            exposure_text: false,
            element_names: false,
            notes: true,
        }
    }
}

/// Everything in this module.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct DrawingSettings {
    /// The active tool.
    pub active_tool: String,
    /// The tool each group shows (its last-used tool).
    pub last_in_group: BTreeMap<String, String>,
    /// Options per tool (only tools with options; missing keys take their defaults).
    pub options: BTreeMap<String, Map<String, Value>>,
    /// Draw Behind.
    pub place_behind: bool,
    /// Draw on Top Layer.
    pub draw_top_layer: bool,
    /// Snap to Contour.
    pub snap_to_contour: bool,
    /// Symmetry.
    pub symmetry: SymmetrySetting,
    /// Tablet input.
    pub tablet: TabletSetting,
    /// Drawing aids.
    pub aids: Aids,
    /// The Exposure Sheet's panels and display options (M5 C5.2a).
    pub xsheet: XsheetView,
    /// The scene views' display options without a 01 §7.3 key (05 §4; SI-226; M6 C6.1).
    pub staging: StagingDisplay,
    /// The motion recording options (05 §14.2; M6 ruling F-64, SI-238: no 01 §7.3 key).
    pub recording: RecordOptions,
    /// The renderer options without a 01 §7.3 key (06 §6.9; SI-265; M7 C7.2).
    pub renderer: crate::commands::fx_view::RendererOptions,
    /// The effect preview's settings (06 §5.2: remembered; no 01 §7.3 key, as the renderer's; M7 C7.3).
    pub effect_preview: crate::commands::fx_preview::PreviewOptions,
}

/// The motion recording options (05 §14.2): kept per user with the view settings, as [`StagingDisplay`] (M6 ruling F-64;
/// SI-238), read and written by `anim.record.options.get` and `.set`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordOptions {
    /// Frames recorded per second of real time = the scene's frame rate × this (0.1-10; default 1).
    pub capture_speed: f64,
    /// Smoothing of the recorded values (0-100; default 50).
    pub smoothness: u32,
    /// Extend the animated drawings' exposures to cover the recorded frames (default on).
    pub auto_extend_exposure: bool,
}

impl Default for RecordOptions {
    fn default() -> Self {
        Self { capture_speed: 1.0, smoothness: 50, auto_extend_exposure: true }
    }
}

impl RecordOptions {
    /// The capture speed's range (05 §14.2).
    pub const CAPTURE_SPEED: (f64, f64) = (0.1, 10.0);
    /// The smoothness's range (05 §14.2).
    pub const SMOOTHNESS: (u32, u32) = (0, 100);
}

/// The seven display options of 05 §4 that 01 §7.3 gives no key (SI-226): persisted with the user's view settings in this
/// file, as the Exposure Sheet's display options are. Smooth paths and smooth tool furniture are the 01 keys
/// `display.smoothMotionPaths` and `display.smoothToolOverlays`; *effects in views* is set by
/// `fx.allEffects.set` (06 §2.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct StagingDisplay {
    /// Show all pegs' paths (default off).
    pub all_pegs: bool,
    /// Pivot paths (default off).
    pub pivot_path: bool,
    /// Peg ghosts (default off).
    pub peg_ghosts: bool,
    /// Element arms while rotating pegs (default off).
    pub arms: bool,
    /// Frame markers on paths (default on).
    pub frame_markers: bool,
    /// Bone influence envelopes (default off).
    pub envelopes: bool,
    /// Effects in the interactive views (default on; `fx.allEffects.set`).
    pub effects: bool,
}

impl Default for StagingDisplay {
    fn default() -> Self {
        Self {
            all_pegs: false,
            pivot_path: false,
            peg_ghosts: false,
            arms: false,
            frame_markers: true,
            envelopes: false,
            effects: true,
        }
    }
}

impl Default for DrawingSettings {
    fn default() -> Self {
        Self {
            active_tool: "select".into(),
            last_in_group: BTreeMap::new(),
            options: BTreeMap::new(),
            place_behind: false,
            draw_top_layer: false,
            snap_to_contour: false,
            symmetry: SymmetrySetting::default(),
            tablet: TabletSetting::default(),
            aids: Aids::default(),
            xsheet: XsheetView::default(),
            staging: StagingDisplay::default(),
            recording: RecordOptions::default(),
            renderer: crate::commands::fx_view::RendererOptions::default(),
            effect_preview: crate::commands::fx_preview::PreviewOptions::default(),
        }
    }
}

impl DrawingSettings {
    /// A tool's options: its defaults, overlaid with the stored values that still pass their checks (a stored value that
    /// fails is stale and falls back, as preferences do).
    #[must_use]
    pub fn options_of(&self, tool: &str) -> Map<String, Value> {
        let mut out = default_options(tool);
        if let Some(stored) = self.options.get(tool) {
            for (k, v) in stored {
                if check_option(tool, k, v).is_ok() {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        out
    }

    /// The tool a group shows (its last-used tool, else its first).
    #[must_use]
    pub fn shown_in_group(&self, group: &str) -> &str {
        let first = GROUPS.iter().find(|(g, _)| *g == group).and_then(|(_, t)| t.first().copied()).unwrap_or("select");
        self.last_in_group.get(group).map_or(first, String::as_str)
    }

    /// Restores stored settings, falling back member by member: a top-level member of the wrong form takes its
    /// default, an unknown tool is dropped, and an out-of-range option falls back when read ([`Self::options_of`]).
    #[must_use]
    pub fn from_stored(v: &Value) -> Self {
        let mut s = Self::default();
        let mut m = serde_json::to_value(&s).ok().and_then(|d| d.as_object().cloned()).unwrap_or_default();
        if let Some(stored) = v.as_object() {
            for (k, x) in stored {
                if m.contains_key(k) {
                    let mut trial = m.clone();
                    trial.insert(k.clone(), x.clone());
                    if serde_json::from_value::<Self>(Value::Object(trial)).is_ok() {
                        m.insert(k.clone(), x.clone());
                    }
                }
            }
        }
        if let Ok(parsed) = serde_json::from_value::<Self>(Value::Object(m)) {
            s = parsed;
        }
        if !is_tool(&s.active_tool) {
            s.active_tool = "select".into();
        }
        s.last_in_group.retain(|g, t| group_of(t) == Some(g.as_str()));
        s.options.retain(|t, _| is_tool(t));
        s.sanitize();
        s
    }

    /// Replaces every member outside its domain by its default, member by member, with the same rules the commands
    /// apply (C42A-R1-04): a stale value in a file of the right shape falls back alone and its siblings survive.
    pub fn sanitize(&mut self) {
        let d = Self::default();
        let colour = |c: &str| aid_colour(c).is_some();
        let sym = &mut self.symmetry;
        if !matches!(sym.mode.as_str(), "none" | "mirror" | "kaleidoscope") {
            sym.mode = d.symmetry.mode.clone();
        }
        if !(sym.angle.is_finite() && (0.0..=360.0).contains(&sym.angle)) {
            sym.angle = d.symmetry.angle;
        }
        if !(2..=16).contains(&sym.mirrors) {
            sym.mirrors = d.symmetry.mirrors;
        }
        if self.tablet.input_interface.as_ref().is_some_and(|s| s.is_empty() || s.len() > 64) {
            self.tablet.input_interface = None;
        }
        let a = &mut self.aids;
        if !matches!(a.grid.ty.as_str(), "normal" | "field12" | "field16") {
            a.grid.ty = d.aids.grid.ty.clone();
        }
        if !onion_count_ok(a.onion_skin.previous) {
            a.onion_skin.previous = d.aids.onion_skin.previous;
        }
        if !onion_count_ok(a.onion_skin.next) {
            a.onion_skin.next = d.aids.onion_skin.next;
        }
        let st = &mut a.onion_skin_style;
        if !colour(&st.previous_colour) {
            st.previous_colour = d.aids.onion_skin_style.previous_colour.clone();
        }
        if !colour(&st.next_colour) {
            st.next_colour = d.aids.onion_skin_style.next_colour.clone();
        }
        if !colour(&a.background.colour) {
            a.background.colour = d.aids.background.colour.clone();
        }
        self.renderer.sanitize();
        let r = &mut self.recording;
        let (lo, hi) = RecordOptions::CAPTURE_SPEED;
        if !(r.capture_speed.is_finite() && (lo..=hi).contains(&r.capture_speed)) {
            r.capture_speed = d.recording.capture_speed;
        }
        if r.smoothness > RecordOptions::SMOOTHNESS.1 {
            r.smoothness = d.recording.smoothness;
        }
    }

    /// The stored form.
    #[must_use]
    pub fn to_stored(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// The whole-file shape of the `drawing` settings file: an object whose members, when present, are objects or
/// scalars of the right kind (a file that is not this shape is corrupt, ADR-0021 decision 13).
///
/// # Errors
/// What is wrong.
pub fn shape(d: &Value) -> Result<(), String> {
    let Some(m) = d.as_object() else { return Err("not an object".into()) };
    // The top-level scalars by name (C42A-R1-28), then every member against the defaults' kinds.
    for k in ["placeBehind", "drawTopLayer", "snapToContour"] {
        if m.get(k).is_some_and(|v| !v.is_boolean()) {
            return Err(format!("`{k}` is not a boolean"));
        }
    }
    if m.get("activeTool").is_some_and(|v| !v.is_string()) {
        return Err("`activeTool` is not a string".into());
    }
    let defaults = DrawingSettings::default().to_stored();
    kinds(d, &defaults, "")
}

/// The JSON kind of a value (numbers are one kind: the domain checks tell integers from fractions).
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Every member of `v` that the defaults know has the defaults' kind (a `null` default admits a string: the optional
/// members); `lastInGroup` maps groups to strings and `options` tools to objects. Unknown members are ignored (a newer
/// minor version may add some). A wrong kind is a wrong shape (ADR-0021 decision 13); a value of the right kind outside
/// its domain is stale and falls back alone ([`DrawingSettings::sanitize`]).
fn kinds(v: &Value, defaults: &Value, path: &str) -> Result<(), String> {
    let (Some(m), Some(dm)) = (v.as_object(), defaults.as_object()) else { return Ok(()) };
    for (k, x) in m {
        let here = format!("{path}/{k}");
        match k.as_str() {
            "lastInGroup" if path.is_empty() => {
                let Some(groups) = x.as_object() else { return Err(format!("`{here}` is not an object")) };
                if let Some((g, _)) = groups.iter().find(|(_, t)| !t.is_string()) {
                    return Err(format!("`{here}/{g}` is not a string"));
                }
            }
            "options" if path.is_empty() => {
                let Some(tools) = x.as_object() else { return Err(format!("`{here}` is not an object")) };
                if let Some((t, _)) = tools.iter().find(|(_, o)| !o.is_object()) {
                    return Err(format!("`{here}/{t}` is not an object"));
                }
            }
            _ => {
                let Some(dx) = dm.get(k) else { continue };
                let ok = kind(x) == kind(dx) || (dx.is_null() && x.is_string());
                if !ok {
                    return Err(format!("`{here}` is a {}, not a {}", kind(x), kind(dx)));
                }
                if dx.is_object() {
                    kinds(x, dx, &here)?;
                }
            }
        }
    }
    Ok(())
}
