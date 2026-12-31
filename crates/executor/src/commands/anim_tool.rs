//! The scene-planning tool (05 §5.0, §19.3; M4 C4.3a; M6 C6.1): `anim.tool.set`, `anim.tool.get`, `anim.tool.changed`.
//! Select and Transform are C4.3's; Rotate, Skew, Scale and *cycle rotate tools* C6.1's; Motion and Record C6.2's and the
//! bone tools C6.3a's (ruling F-2; their gestures in `bone_gesture`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tt_registry::{CommandError, command};

use super::common::NoParams;
use crate::cx::Cx;

/// A scene-planning tool (05 line 1217).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SceneTool {
    /// Select (05 §5.1): static values.
    Select,
    /// Transform (05 §5.2): keyed at the current frame.
    Transform,
    /// Motion recording.
    Record,
    /// Rotate.
    Rotate,
    /// Skew.
    Skew,
    /// Scale.
    Scale,
    /// Motion.
    Motion,
    /// Bone tools (§13.4).
    BoneCreate,
    BoneSetup,
    BoneManipulate,
    BoneInverse,
    BoneForward,
    BoneInfluence,
    BoneParent,
}

impl SceneTool {
    fn name(self) -> String {
        serde_json::to_value(self).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
    }
}

/// The scene tool ids `anim.tool.set` takes (SI-148: a Camera view request's `tool` among them is a scene tool).
pub(crate) const SCENE_TOOLS: &[&str] = &[
    "select",
    "transform",
    "record",
    "rotate",
    "skew",
    "scale",
    "motion",
    "boneCreate",
    "boneSetup",
    "boneManipulate",
    "boneInverse",
    "boneForward",
    "boneInfluence",
    "boneParent",
];

/// `anim.tool.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ToolParams {
    /// The tool.
    tool: SceneTool,
    /// Cycle between Rotate and Skew (05 §5.0's *cycle rotate tools*).
    #[serde(default)]
    cycle_rotate: bool,
}

/// `{tool}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ToolResult {
    /// The scene-planning tool.
    tool: String,
}

/// The tool `anim.tool.set` selects (05 §5.0 line 393's *cycle rotate tools*: Rotate becomes Skew and Skew Rotate; from
/// any other tool the cycle starts at `tool` when that is Rotate or Skew, else at Rotate).
fn chosen(current: &str, tool: &str, cycle: bool) -> String {
    if !cycle {
        return tool.to_owned();
    }
    match current {
        "rotate" => "skew".to_owned(),
        "skew" => "rotate".to_owned(),
        _ if tool == "skew" => "skew".to_owned(),
        _ => "rotate".to_owned(),
    }
}

#[command(
    id = "anim.tool.set",
    kind = ui,
    label = "Select a scene tool",
    scopes = [ui],
    needs_project,
    example(title = "The Transform tool", params = r#"{"tool": "transform"}"#),
    example(title = "Cycle the rotate tools", params = r#"{"tool": "rotate", "cycleRotate": true}"#),
    gui = "the scene views' tools and the Animation tools palette (05 §5); wired in M4 C4.3, M6 C6.1",
)]
pub(crate) fn anim_tool_set(cx: &mut Cx, p: ToolParams) -> Result<ToolResult, CommandError> {
    let tool = chosen(&cx.ui().shell().scene_tool, &p.tool.name(), p.cycle_rotate);
    let shell = cx.ui_mut().shell_mut();
    let changed = shell.scene_tool != tool;
    let left_motion = changed && shell.scene_tool == "motion";
    shell.scene_tool.clone_from(&tool);
    // A Camera view now runs the scene tools (SI-148). The same scene tool chosen again after a drawing tool is a change
    // of the tool the view runs, and is announced, or a window would go on showing ink while presses move elements.
    let family = !std::mem::replace(&mut shell.scene_family, true);
    // Ruling F-99 item 5: the generic edit commands act on a selected motion point under any tool (05 lines 458, 1088),
    // so the point selection is kept honest: leaving the Motion tool clears the selected motion points (the function
    // editor's other selected keys stay).
    if left_motion {
        let ctx = super::common::EditContext::FunctionEditor;
        let before = super::edit::selection_in(cx, ctx);
        let kept: Vec<String> =
            before.iter().filter(|r| cx.resolve_as(r, tt_model::ObjectType::MotionPoint).is_err()).cloned().collect();
        if kept.len() != before.len() {
            cx.app_mut().set_selection(ctx.as_str(), kept);
        }
    }
    // Ruling F-102 item 1 (05 line 1032): choosing the Motion recording tool (the palette, its key or an agent) shows its
    // panel and brings its tab forward; closing the panel later leaves the tool chosen. View state: the arrangement's
    // change is announced with the invocation (`workspace.changed`), and no undo step is made.
    if tool == "record" {
        cx.ui_mut().set_panel("motionRecording", Some(true), None, false, None)?;
    }
    if changed || family {
        cx.emit("anim.tool.changed", json!({ "tool": tool }));
    }
    Ok(ToolResult { tool })
}

#[command(
    id = "anim.tool.get",
    kind = query,
    label = "Get the scene tool",
    scopes = [read],
    needs_project,
    example(title = "The scene-planning tool", params = "{}"),
    gui = "the scene views' tools and the Animation tools palette (05 §5); wired in M4 C4.3, M6 C6.1",
)]
pub(crate) fn anim_tool_get(cx: &mut Cx, _p: NoParams) -> Result<ToolResult, CommandError> {
    Ok(ToolResult { tool: cx.ui().shell().scene_tool.clone() })
}

/// `anim.tool.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ToolChanged {
    /// The scene-planning tool now.
    tool: String,
}

#[command(
    id = "anim.tool.changed",
    kind = event,
    label = "Scene tool changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn anim_tool_changed(_cx: &mut Cx, _p: NoParams) -> Result<ToolChanged, CommandError> {
    Err(super::common::event_not_invocable("anim.tool.changed"))
}
