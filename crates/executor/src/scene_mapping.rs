//! One mapping type for the three scene views (05 §3; M6 C6.1; design note 1 §2): the Camera view's chain (M4 C4.3,
//! unchanged) or a Top / Side view's orthographic mapping. Every path that maps a scene view takes it from [`of`].

use serde_json::json;
use tt_model::Id;
use tt_registry::CommandError;

use crate::camera_view::{self, Chain};
use crate::commands::anim_common::{eval_error, evaluator};
use crate::cx::Cx;
use crate::ortho_view::{self, Ortho};
use crate::shell::{Point, ViewType, ViewWindow};

/// A scene view's mapping at a frame.
#[derive(Debug, Clone)]
pub(crate) enum SceneMapping {
    /// The Camera view (through the current camera).
    Camera(Box<Chain>),
    /// The Top or Side view.
    Ortho(Ortho),
}

impl SceneMapping {
    /// The scene frame shown.
    #[must_use]
    pub fn frame(&self) -> u32 {
        match self {
            Self::Camera(c) => c.frame,
            Self::Ortho(o) => o.frame,
        }
    }

    /// The scene shown.
    #[must_use]
    pub fn scene(&self) -> &Id {
        match self {
            Self::Camera(c) => &c.scene,
            Self::Ortho(o) => &o.scene,
        }
    }

    /// A scene point → view pixels (`None` at or behind the Camera view's near plane).
    #[must_use]
    pub fn scene_to_view(&self, p: [f64; 3]) -> Option<Point> {
        match self {
            Self::Camera(c) => camera_view::scene_to_output(c, p).map(|o| camera_view::apply(&c.output_to_view, o)),
            Self::Ortho(o) => Some(o.scene_to_view(p)),
        }
    }

    /// A view-pixel delta from `a` to `b` → node `node`'s parent-space delta (05 §3.5): Camera view X/Y at the node's
    /// depth (M4's rule, SI-150); Top view X/Z; Side view Z/Y. A vector through the linear parts, never the difference of
    /// two converted points (ruling D-28's note).
    ///
    /// # Errors
    /// The evaluator's refusals; `inspect.behindCamera`; `anim.valueOutOfRange` for a singular parent.
    pub fn delta_to_parent(&self, cx: &Cx, node: &Id, a: Point, b: Point) -> Result<[f64; 3], CommandError> {
        match self {
            Self::Camera(c) => {
                let (dx, dy) = crate::scene_gesture::parent_delta(cx, c, node, a, b)?;
                Ok([dx, dy, 0.0])
            }
            Self::Ortho(o) => {
                let doc = cx.document()?;
                let mut ev = evaluator(doc, "moving in the scene view");
                let world = o.delta_to_world(b.x - a.x, b.y - a.y);
                let parent =
                    ev.parent_world(node, f64::from(o.frame)).map_err(eval_error)?.inverse().ok_or_else(|| {
                        CommandError::with_details(
                            "anim.valueOutOfRange",
                            "the parent's world matrix is singular",
                            json!({ "nodeId": node.as_str() }),
                        )
                    })?;
                let m = &parent.0;
                Ok([
                    m[0] * world[0] + m[1] * world[1] + m[2] * world[2],
                    m[4] * world[0] + m[5] * world[1] + m[6] * world[2],
                    m[8] * world[0] + m[9] * world[1] + m[10] * world[2],
                ])
            }
        }
    }
}

/// The mapping of scene view window `w` at the current frame.
///
/// # Errors
/// `arg.invalid` for a Drawing view; the chain's refusals (`render.noCamera`, `render.noScene`); the evaluator's.
pub(crate) fn of(cx: &Cx, w: &ViewWindow) -> Result<SceneMapping, CommandError> {
    match w.ty {
        ViewType::Camera => Ok(SceneMapping::Camera(Box::new(camera_view::chain(cx, w)?))),
        ViewType::Top | ViewType::Side => Ok(SceneMapping::Ortho(ortho_view::ortho(cx, w)?)),
        ViewType::Drawing => Err(CommandError::with_details(
            tt_registry::codes::ARG_INVALID,
            format!("`{}` shows the Drawing view, not a scene view", w.view_id),
            json!({ "viewId": w.view_id, "viewType": w.ty }),
        )),
    }
}
