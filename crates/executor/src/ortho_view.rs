//! The Top and Side views' orthographic mapping (05 §3.3-§3.4; M6 C6.1; design note 1 §2; SI-227).
//!
//! Each view has a 2-D document space in fields with y up, its *plane*: Top (u, w) = (X, −Z), so screen right is +X and
//! screen up is −Z (the camera toward the bottom); Side (u, w) = (−Z, Y), so screen right is −Z and screen up is +Y (the
//! camera at the left). The axis a view does not show is its *depth* axis (Top: Y; Side: X). The plane maps to view
//! pixels by the generic view transform (01 §6.5) at the default camera's pixels per field (SI-227), so pan, zoom and
//! rotation are the same state as in the other views.

use serde_json::json;
use tt_model::Id;
use tt_registry::CommandError;

use crate::camera_view::{Matrix, apply, invert};
use crate::cx::Cx;
use crate::shell::{self, Point, ViewType, ViewWindow};

/// One orthographic view's mapping at a frame.
#[derive(Debug, Clone)]
pub(crate) struct Ortho {
    /// The view window.
    pub view_id: String,
    /// The scene shown.
    pub scene: Id,
    /// The scene frame shown.
    pub frame: u32,
    /// Top or Side.
    pub ty: ViewType,
    /// View pixels per field at zoom 1 (the default camera's at the table plane, SI-227).
    pub ppf: f64,
    /// Plane coordinates (fields, y up) → view pixels.
    pub plane_to_view: Matrix,
    /// View pixels → plane coordinates.
    pub view_to_plane: Matrix,
}

impl Ortho {
    /// A scene point → plane coordinates.
    #[must_use]
    pub fn to_plane(&self, p: [f64; 3]) -> Point {
        match self.ty {
            ViewType::Side => Point { x: -p[2], y: p[1] },
            _ => Point { x: p[0], y: -p[2] },
        }
    }

    /// Plane coordinates and the depth axis's value → a scene point.
    #[must_use]
    pub fn scene_of_plane(&self, q: Point, depth: f64) -> [f64; 3] {
        match self.ty {
            ViewType::Side => [depth, q.y, -q.x],
            _ => [q.x, depth, -q.y],
        }
    }

    /// A scene point → view pixels.
    #[must_use]
    pub fn scene_to_view(&self, p: [f64; 3]) -> Point {
        apply(&self.plane_to_view, self.to_plane(p))
    }

    /// View pixels → the scene point with `depth` on the depth axis.
    #[must_use]
    pub fn view_to_scene(&self, v: Point, depth: f64) -> [f64; 3] {
        self.scene_of_plane(apply(&self.view_to_plane, v), depth)
    }

    /// A view-pixel delta → a world-space delta along the two visible axes (the depth axis unchanged; 05 §3.5): a
    /// vector through the linear parts only.
    #[must_use]
    pub fn delta_to_world(&self, dx: f64, dy: f64) -> [f64; 3] {
        let m = &self.view_to_plane;
        let (du, dw) = (m[0] * dx + m[2] * dy, m[1] * dx + m[3] * dy);
        match self.ty {
            ViewType::Side => [0.0, dw, -du],
            _ => [du, 0.0, -dw],
        }
    }

    /// The view's zoom: its view pixels per field over [`Self::ppf`] (the mapping's scale; the view has no shear).
    #[must_use]
    pub fn zoom(&self) -> f64 {
        let m = &self.plane_to_view;
        m[0].hypot(m[1]) / self.ppf
    }

    /// The view pixels per field the overlay's 2-pixel thinning uses (docs/canvas-format.md §14.2): the zoom's
    /// power-of-two bucket, so a pan or a zoom within the bucket keeps every thinned part as it was.
    #[must_use]
    pub fn thinned_at(&self) -> f64 {
        let z = self.zoom();
        // The bucket holds the zoom table's values two by two (1 and 1.5, 2 and 3, 0.5 and 0.667): the 2-pixel rule is
        // at most 3 pixels on screen before the parts are thinned again.
        let bucket = if z.is_finite() && z > 0.0 { 2f64.powf(z.log2().floor()) } else { 1.0 };
        self.ppf * bucket
    }

    /// A 2-D *scene* point of `pointer` and `view.coordinates.convert` (SI-227: the visible axes' scene values, Top
    /// (X, Z), Side (Z, Y)) → plane coordinates, and back.
    #[must_use]
    pub fn scene2_to_plane(&self, s: Point) -> Point {
        match self.ty {
            ViewType::Side => Point { x: -s.x, y: s.y },
            _ => Point { x: s.x, y: -s.y },
        }
    }

    /// See [`Self::scene2_to_plane`].
    #[must_use]
    pub fn plane_to_scene2(&self, q: Point) -> Point {
        match self.ty {
            ViewType::Side => Point { x: -q.x, y: q.y },
            _ => Point { x: q.x, y: -q.y },
        }
    }
}

/// The pixels per field of a Top or Side view at zoom 1: the project camera's output width ÷ 12 (05 §1.2; SI-227).
pub(crate) fn pixels_per_field(cx: &Cx) -> f64 {
    let width = cx.document().map_or(1920.0, |d| f64::from(*d.project().camera_width()));
    shell::pixels_per_unit(ViewType::Top, width)
}

/// The Top or Side view mapping of window `w` at frame `frame` (default: the current frame).
///
/// # Errors
/// `arg.invalid` when `w` is not a Top or Side view; `no.project`; `render.noScene`.
pub(crate) fn ortho_at(cx: &Cx, w: &ViewWindow, frame: Option<u32>) -> Result<Ortho, CommandError> {
    if !matches!(w.ty, ViewType::Top | ViewType::Side) {
        return Err(CommandError::with_details(
            tt_registry::codes::ARG_INVALID,
            format!("`{}` is a {} view, not a Top or Side view", w.view_id, w.ty.as_str()),
            json!({ "viewId": w.view_id, "viewType": w.ty }),
        ));
    }
    let scene = crate::camera_view::current_scene(cx)?;
    let ppf = pixels_per_field(cx);
    let t = w.transform();
    let plane_to_view = shell::doc_to_view_matrix(&t, w.size, ppf);
    let view_to_plane = invert(&plane_to_view).unwrap_or_else(|| shell::view_to_doc_matrix(&t, w.size, ppf));
    Ok(Ortho {
        view_id: w.view_id.clone(),
        scene,
        frame: frame.unwrap_or(cx.app().frame).max(1),
        ty: w.ty,
        ppf,
        plane_to_view,
        view_to_plane,
    })
}

/// [`ortho_at`] at the current frame.
///
/// # Errors
/// As [`ortho_at`].
pub(crate) fn ortho(cx: &Cx, w: &ViewWindow) -> Result<Ortho, CommandError> {
    ortho_at(cx, w, None)
}

/// The refusal of a drawing-plane request in a Top or Side view (05 line 322: drawing tools work in the Drawing and
/// Camera views; SI-227).
pub(crate) fn no_drawing_plane(w: &ViewWindow, pointer: &str) -> CommandError {
    CommandError::with_details(
        tt_registry::codes::ARG_INVALID,
        format!(
            "the {} view shows the scene edge-on: it has no drawing plane (drawing tools and drawing points are the \
             Drawing and Camera views', 05 §3.2)",
            w.ty.as_str()
        ),
        json!({ "viewId": w.view_id, "viewType": w.ty, "pointer": pointer }),
    )
}
