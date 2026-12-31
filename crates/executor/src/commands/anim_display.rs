//! The scene views' display options, peg-only mode, snap last keyframe and the scene-planning preferences (05 §4, §6.1,
//! §6.5, §16, §19.3; M6 C6.1; design note 3 §2): `anim.display.*`, `anim.pegOnlyMode.set`, `anim.snapLastKey.set`,
//! `anim.prefs.*`.
//!
//! Where each value lives (SI-226, SI-231, 05 line 1429): smooth paths and smooth tool furniture are the 01 §7.3 keys
//! `display.smoothMotionPaths` and `display.smoothToolOverlays`; the six other display options have no key and are kept
//! with the user's view settings ([`crate::drawing::StagingDisplay`]); peg-only mode, snap last keyframe and every
//! member of `anim.prefs.*` are the `staging.*` keys, so `prefs.set` and these commands reach one state.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_registry::{CommandError, command};

use super::common::NoParams;
use crate::cx::Cx;
use crate::drawing::StagingDisplay;

/// The 01 §7.3 key of smooth paths (05 line 378; SI-226).
pub(crate) const SMOOTH_PATHS_KEY: &str = "display.smoothMotionPaths";
/// The 01 §7.3 key of smooth tool furniture (05 line 379; SI-226).
pub(crate) const SMOOTH_TOOLS_KEY: &str = "display.smoothToolOverlays";
/// Peg-only mode (05 §6.1, §16; SI-117).
pub(crate) const PEG_ONLY_KEY: &str = "staging.pegOnlyMode";
/// Snap last keyframe (05 §6.5; SI-231).
pub(crate) const SNAP_LAST_KEY: &str = "staging.keyframes.snapLastFrame";

/// `anim.prefs.*` members and their 01 §7.3 keys (design note 3 §2).
pub(crate) const PREF_KEYS: &[(&str, &str)] = &[
    ("defaultTension", "staging.motionPoint.defaultTension"),
    ("defaultContinuity", "staging.motionPoint.defaultContinuity"),
    ("defaultBias", "staging.motionPoint.defaultBias"),
    ("units", "staging.units.coordinate"),
    ("displayUnits", "staging.units.showSuffix"),
    ("boxHighlighting", "staging.selection.boxHighlight"),
    ("keepSelectionVisible", "staging.selection.alwaysVisible"),
    ("linearByDefault", "staging.keyframes.linearVelocity"),
    ("constantKeysByDefault", "staging.keyframes.constantByDefault"),
    ("depthNudgeStep", "staging.depthNudgeStep"),
];

/// The `anim.display.changed` option a preference key is (05 line 1317: "a display option or preference of this
/// area"), `None` for keys of other areas. `prefs.set`, `prefs.reset` and the commands of this module all stage keys
/// through `prefs::stage`, which raises the event once per changed key: one state, one event.
pub(crate) fn option_of_key(key: &str) -> Option<&'static str> {
    match key {
        SMOOTH_PATHS_KEY => Some("smoothPaths"),
        SMOOTH_TOOLS_KEY => Some("antialiasToolOverlays"),
        PEG_ONLY_KEY => Some("pegOnlyMode"),
        SNAP_LAST_KEY => Some("snapLastKey"),
        k => PREF_KEYS.iter().find(|(_, key)| *key == k).map(|(m, _)| *m),
    }
}

/// The Camera view's selection display (02 §10.7) lives in the 01 §7.3 keys (ruling F-15: one state):
/// `drawAid.selectionDisplay.set`, `anim.prefs.set` and `prefs.set` write them; the views read them.
pub(crate) const SELECTION_KEYS: [(&str, &str); 3] = [
    ("outlineOnSelection", "staging.selection.outline"),
    ("boxHighlighting", "staging.selection.boxHighlight"),
    ("keepSelectionVisible", "staging.selection.alwaysVisible"),
];

/// The selection display now, from the 01 §7.3 keys (their catalogue defaults: outline off, box on, always visible off
/// as M4 had it, ruling F-15).
pub(crate) fn selection_display(cx: &Cx) -> crate::drawing::SelectionDisplay {
    let d = crate::drawing::SelectionDisplay::default();
    crate::drawing::SelectionDisplay {
        outline_on_selection: pref_bool(cx, SELECTION_KEYS[0].1, d.outline_on_selection),
        box_highlighting: pref_bool(cx, SELECTION_KEYS[1].1, d.box_highlighting),
        keep_selection_visible: pref_bool(cx, SELECTION_KEYS[2].1, d.keep_selection_visible),
    }
}

fn pref_bool(cx: &Cx, key: &str, default: bool) -> bool {
    cx.pref(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

/// Whether peg-only mode is on (05 §6.1).
pub(crate) fn peg_only(cx: &Cx) -> bool {
    pref_bool(cx, PEG_ONLY_KEY, false)
}

/// The display options as one value (the scene views and `anim.display.get` read this).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Display {
    /// Show all pegs' paths.
    pub all_pegs: bool,
    /// Pivot paths.
    pub pivot_path: bool,
    /// Peg ghosts.
    pub peg_ghosts: bool,
    /// Element arms while rotating pegs.
    pub arms: bool,
    /// Frame markers on paths.
    pub frame_markers: bool,
    /// Effects in the views (`fx.allEffects.set`, 06 §2.9).
    pub effects: bool,
    /// Bone influence envelopes.
    pub envelopes: bool,
    /// Anti-aliased motion paths (`display.smoothMotionPaths`).
    pub smooth_paths: bool,
    /// Anti-aliased tool furniture (`display.smoothToolOverlays`).
    pub antialias_tool_overlays: bool,
}

/// Whether the interactive views, and drafts, draw effects (06 §2.9).
pub(crate) fn effects_shown(cx: &Cx) -> bool {
    cx.ui().drawing().staging.effects
}

/// Sets whether they do; announces a change as the other display options are announced.
pub(crate) fn show_effects(cx: &mut Cx, enabled: bool) {
    set_staging(cx, "effects", enabled, |s| &mut s.effects);
}

/// The display options now.
pub(crate) fn display(cx: &Cx) -> Display {
    let s = cx.ui().drawing().staging;
    Display {
        all_pegs: s.all_pegs,
        pivot_path: s.pivot_path,
        peg_ghosts: s.peg_ghosts,
        arms: s.arms,
        frame_markers: s.frame_markers,
        effects: s.effects,
        envelopes: s.envelopes,
        smooth_paths: pref_bool(cx, SMOOTH_PATHS_KEY, true),
        antialias_tool_overlays: pref_bool(cx, SMOOTH_TOOLS_KEY, true),
    }
}

fn announce(cx: &mut Cx, option: &str, value: Value) {
    cx.emit("anim.display.changed", json!({ "option": option, "value": value }));
}

/// `{enabled}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnabledParams {
    /// On or off.
    enabled: bool,
}

/// `{enabled}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct EnabledResult {
    /// The option now.
    enabled: bool,
}

/// Sets one option kept with the view settings; announces a change.
fn set_staging(
    cx: &mut Cx,
    option: &str,
    enabled: bool,
    f: impl FnOnce(&mut StagingDisplay) -> &mut bool,
) -> EnabledResult {
    let slot = f(&mut cx.ui_mut().drawing_mut().staging);
    let changed = *slot != enabled;
    *slot = enabled;
    if changed {
        announce(cx, option, json!(enabled));
    }
    EnabledResult { enabled }
}

/// Sets one option that is a preference key (its `prefs.changed` and `anim.display.changed` come with the key's
/// staging, [`option_of_key`]).
fn set_key(cx: &mut Cx, key: &str, enabled: bool) -> Result<EnabledResult, CommandError> {
    super::timeline::write_pref(cx, key, json!(enabled), "/enabled")?;
    Ok(EnabledResult { enabled })
}

#[command(
    id = "anim.display.allPegs.set",
    kind = toggle,
    label = "Show all pegs' paths",
    scopes = [ui],
    needs_project,
    example(title = "Show every peg's path", params = r#"{"enabled": true}"#),
    gui = "View > Staging Display and the scene views' context menu: Show All Pegs (M6 C6.1)",
)]
pub(crate) fn anim_display_all_pegs_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    Ok(set_staging(cx, "allPegs", p.enabled, |s| &mut s.all_pegs))
}

#[command(
    id = "anim.display.pivotPath.set",
    kind = toggle,
    label = "Show pivot paths",
    scopes = [ui],
    needs_project,
    example(title = "Show pivot paths", params = r#"{"enabled": true}"#),
    gui = "View > Staging Display and the scene views' context menu: Pivot Path (M6 C6.1)",
)]
pub(crate) fn anim_display_pivot_path_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    Ok(set_staging(cx, "pivotPath", p.enabled, |s| &mut s.pivot_path))
}

#[command(
    id = "anim.display.pegGhosts.set",
    kind = toggle,
    label = "Show peg ghosts",
    scopes = [ui],
    needs_project,
    example(title = "Show peg ghosts", params = r#"{"enabled": true}"#),
    gui = "View > Staging Display and the scene views' context menu: Peg Ghosts (M6 C6.1)",
)]
pub(crate) fn anim_display_peg_ghosts_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    Ok(set_staging(cx, "pegGhosts", p.enabled, |s| &mut s.peg_ghosts))
}

#[command(
    id = "anim.display.arms.set",
    kind = toggle,
    label = "Show element arms",
    scopes = [ui],
    needs_project,
    example(title = "Show element arms while rotating pegs", params = r#"{"enabled": true}"#),
    gui = "View > Staging Display and the scene views' context menu: Element Arms (M6 C6.1)",
)]
pub(crate) fn anim_display_arms_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    Ok(set_staging(cx, "arms", p.enabled, |s| &mut s.arms))
}

#[command(
    id = "anim.display.frameMarkers.set",
    kind = toggle,
    label = "Show frame markers",
    scopes = [ui],
    needs_project,
    example(title = "Hide frame markers", params = r#"{"enabled": false}"#),
    gui = "View > Staging Display and the scene views' context menu: Frame Markers (M6 C6.1)",
)]
pub(crate) fn anim_display_frame_markers_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    Ok(set_staging(cx, "frameMarkers", p.enabled, |s| &mut s.frame_markers))
}

#[command(
    id = "anim.display.envelopes.set",
    kind = toggle,
    label = "Show bone envelopes",
    scopes = [ui],
    needs_project,
    example(title = "Show bone influence envelopes", params = r#"{"enabled": true}"#),
    gui = "View > Staging Display and the scene views' context menu: Bone Envelopes (M6 C6.1)",
)]
pub(crate) fn anim_display_envelopes_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    Ok(set_staging(cx, "envelopes", p.enabled, |s| &mut s.envelopes))
}

#[command(
    id = "anim.display.smoothPaths.set",
    kind = toggle,
    label = "Smooth paths",
    scopes = [ui],
    needs_project,
    example(title = "Draw motion paths without anti-aliasing", params = r#"{"enabled": false}"#),
    gui = "View > Staging Display and the scene views' context menu: Smooth Paths (M6 C6.1)",
)]
pub(crate) fn anim_display_smooth_paths_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    set_key(cx, SMOOTH_PATHS_KEY, p.enabled)
}

#[command(
    id = "anim.display.antialiasToolOverlays.set",
    kind = toggle,
    label = "Smooth tool furniture",
    scopes = [ui],
    needs_project,
    example(title = "Draw tool furniture without anti-aliasing", params = r#"{"enabled": false}"#),
    gui = "View > Staging Display and the scene views' context menu: Smooth Tool Furniture (M6 C6.1)",
)]
pub(crate) fn anim_display_antialias_tool_overlays_set(
    cx: &mut Cx,
    p: EnabledParams,
) -> Result<EnabledResult, CommandError> {
    set_key(cx, SMOOTH_TOOLS_KEY, p.enabled)
}

#[command(
    id = "anim.display.get",
    kind = query,
    label = "Get display options",
    scopes = [read],
    needs_project,
    example(title = "The scene views' display options", params = "{}"),
    agent_only = "the window reads the same state from the scene answer (its overlays) and from the availability marks (the display items' checks); one state, tested by c61b_display_state (ruling F-44)",
)]
pub(crate) fn anim_display_get(cx: &mut Cx, _p: NoParams) -> Result<Display, CommandError> {
    Ok(display(cx))
}

/// `anim.display.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct DisplayChanged {
    /// The option or preference (an `anim.display.get` or `anim.prefs.get` member, `pegOnlyMode`, `snapLastKey`, or
    /// `recording`: the motion recording options, `anim.record.options.get`'s answer).
    option: String,
    /// Its value now.
    value: Value,
}

#[command(
    id = "anim.display.changed",
    kind = event,
    label = "Display option changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn anim_display_changed(_cx: &mut Cx, _p: NoParams) -> Result<DisplayChanged, CommandError> {
    Err(super::common::event_not_invocable("anim.display.changed"))
}

#[command(
    id = "anim.pegOnlyMode.set",
    kind = toggle,
    label = "Peg-only mode",
    scopes = [ui],
    needs_project,
    example(title = "Pick elements' parent pegs in the scene views", params = r#"{"enabled": true}"#),
    gui = "Animation menu: Peg-Only Mode; the Animation tools palette (M6 C6.1)",
)]
pub(crate) fn anim_peg_only_mode_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    set_key(cx, PEG_ONLY_KEY, p.enabled)
}

#[command(
    id = "anim.snapLastKey.set",
    kind = toggle,
    label = "Snap last keyframe",
    scopes = [ui],
    needs_project,
    example(title = "Hold still at the end of extended channels", params = r#"{"enabled": true}"#),
    gui = "Animation menu: Snap Last Keyframe (M6 C6.1)",
)]
pub(crate) fn anim_snap_last_key_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    set_key(cx, SNAP_LAST_KEY, p.enabled)
}

// ----- anim.prefs.* -------------------------------------------------------------------------------------------------

/// Units of distances (05 §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Units {
    /// Fields (default).
    Fields,
    /// Inches.
    Inches,
    /// Centimetres.
    Centimetres,
}

/// The scene-planning preferences (05 §16, A line 1310).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Prefs {
    /// Default tension of new motion points.
    default_tension: f64,
    /// Default continuity.
    default_continuity: f64,
    /// Default bias.
    default_bias: f64,
    /// Display unit of distances.
    units: Units,
    /// Show unit and direction suffixes.
    display_units: bool,
    /// Use box highlighting.
    box_highlighting: bool,
    /// Selection always visible.
    keep_selection_visible: bool,
    /// Create linear spline.
    linear_by_default: bool,
    /// Create constant keyframes.
    constant_keys_by_default: bool,
    /// Depth nudge step (fields).
    depth_nudge_step: f64,
}

fn read_prefs(cx: &Cx) -> Prefs {
    let num = |k: &str, d: f64| cx.pref(k).and_then(|v| v.as_f64()).unwrap_or(d);
    let units = match cx.pref("staging.units.coordinate").as_ref().and_then(Value::as_str) {
        Some("inches") => Units::Inches,
        Some("centimetres") => Units::Centimetres,
        _ => Units::Fields,
    };
    Prefs {
        default_tension: num("staging.motionPoint.defaultTension", 0.0),
        default_continuity: num("staging.motionPoint.defaultContinuity", 0.0),
        default_bias: num("staging.motionPoint.defaultBias", 0.0),
        units,
        display_units: pref_bool(cx, "staging.units.showSuffix", true),
        box_highlighting: pref_bool(cx, "staging.selection.boxHighlight", true),
        keep_selection_visible: pref_bool(cx, "staging.selection.alwaysVisible", false),
        linear_by_default: pref_bool(cx, "staging.keyframes.linearVelocity", true),
        constant_keys_by_default: pref_bool(cx, "staging.keyframes.constantByDefault", false),
        depth_nudge_step: num("staging.depthNudgeStep", 0.01),
    }
}

#[command(
    id = "anim.prefs.get",
    kind = query,
    label = "Get scene-planning preferences",
    scopes = [read],
    needs_project,
    example(title = "The scene-planning preferences", params = "{}"),
    agent_only = "the typed read of the staging preference keys of 01 §7.3 (05 line 1429), which the Preferences dialog reads with prefs.list (ruling F-6)",
)]
pub(crate) fn anim_prefs_get(cx: &mut Cx, _p: NoParams) -> Result<Prefs, CommandError> {
    Ok(read_prefs(cx))
}

/// `anim.prefs.set` parameters (every member optional).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PrefsParams {
    /// −1…1.
    #[serde(default)]
    #[schemars(range(min = -1.0, max = 1.0))]
    default_tension: Option<f64>,
    /// −1…1.
    #[serde(default)]
    #[schemars(range(min = -1.0, max = 1.0))]
    default_continuity: Option<f64>,
    /// −1…1.
    #[serde(default)]
    #[schemars(range(min = -1.0, max = 1.0))]
    default_bias: Option<f64>,
    /// Display unit of distances.
    #[serde(default)]
    units: Option<Units>,
    /// Show unit suffixes.
    #[serde(default)]
    display_units: Option<bool>,
    /// Use box highlighting.
    #[serde(default)]
    box_highlighting: Option<bool>,
    /// Selection always visible.
    #[serde(default)]
    keep_selection_visible: Option<bool>,
    /// Create linear spline.
    #[serde(default)]
    linear_by_default: Option<bool>,
    /// Create constant keyframes.
    #[serde(default)]
    constant_keys_by_default: Option<bool>,
    /// Depth nudge step, 0.0001…1 field.
    #[serde(default)]
    #[schemars(range(min = 0.0001, max = 1.0))]
    depth_nudge_step: Option<f64>,
}

/// `{prefs}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PrefsResult {
    /// The preferences now.
    prefs: Prefs,
}

#[command(
    id = "anim.prefs.set",
    kind = ui,
    label = "Set scene-planning preferences",
    scopes = [prefs],
    needs_project,
    example(title = "A larger depth nudge and constant keyframes", params = r#"{"depthNudgeStep": 0.05, "constantKeysByDefault": true}"#),
    agent_only = "the typed write of the staging preference keys of 01 §7.3 (05 line 1429), which the Preferences dialog edits with prefs.set (ruling F-6)",
)]
pub(crate) fn anim_prefs_set(cx: &mut Cx, p: PrefsParams) -> Result<PrefsResult, CommandError> {
    let given: [(&str, Option<Value>); 10] = [
        ("defaultTension", p.default_tension.map(|v| json!(v))),
        ("defaultContinuity", p.default_continuity.map(|v| json!(v))),
        ("defaultBias", p.default_bias.map(|v| json!(v))),
        ("units", p.units.map(|v| json!(v))),
        ("displayUnits", p.display_units.map(|v| json!(v))),
        ("boxHighlighting", p.box_highlighting.map(|v| json!(v))),
        ("keepSelectionVisible", p.keep_selection_visible.map(|v| json!(v))),
        ("linearByDefault", p.linear_by_default.map(|v| json!(v))),
        ("constantKeysByDefault", p.constant_keys_by_default.map(|v| json!(v))),
        ("depthNudgeStep", p.depth_nudge_step.map(|v| json!(v))),
    ];
    let themes = cx.session().env.settings.theme_ids();
    let mut values = Map::new();
    // Every value is checked against its key first: one invalid value changes nothing (01 §12.1 rule 15).
    for (member, v) in given {
        let Some(v) = v else { continue };
        let key = PREF_KEYS.iter().find(|(m, _)| *m == member).map_or("", |(_, k)| *k);
        let v = crate::prefs::validate(key, &v, &themes).map_err(|mut e| {
            if let Some(m) = e.details.as_object_mut() {
                m.insert("pointer".into(), json!(format!("/{member}")));
            }
            e
        })?;
        values.insert(key.to_owned(), v);
    }
    super::prefs::stage(cx, values)?;
    Ok(PrefsResult { prefs: read_prefs(cx) })
}
