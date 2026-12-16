//! A Drop Shadow's handles in the Camera view (06 §3.4; M7 C7.2b, design note `reviews/M7-design-effects-window.md`
//! §6): with the Transform tool and a Drop Shadow as the current element, the shadow's box takes the selection's place.
//! A drag is one map in the effect's own space, in fields, and ends in one `fx.dropShadow.transform.set`.

use serde_json::{Value, json};
use tt_model::Id;
use tt_model::entities::element::ElementType;
use tt_registry::CommandError;

use crate::camera_view::{Chain, Matrix, apply, compose, invert};
use crate::commands::render_list::RenderList;
use crate::cx::Cx;
use crate::effect_scene;
use crate::gesture::HANDLE_PX;
use crate::scene_gesture::{Command, HandleAt, SCENE_TRANSFORM, SKEW_OUT_PX};
use crate::shell::Point;

/// The least a drag makes an axis of the shadow: a shadow drawn as a line has no handles to bring it back with.
pub(crate) const MIN_SCALE: f64 = 0.01;

/// What a press on the shadow grabbed. Corner 0 is top-left and the others follow clockwise, side 0 is the top, as the
/// selection's; top and right are those of the effect's own space before the shadow's transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Moves it.
    Inside,
    /// Scales it about the opposite corner.
    Corner(usize),
    /// Scales it along one axis, about the opposite side.
    Side(usize),
    /// Slants it along the top (0) or the right (1) side.
    Skew(usize),
}

/// A shadow with handles, as the view shows it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shadow {
    pub effect: Id,
    /// Its transform in the effect's own space, in fields.
    pub matrix: Matrix,
    /// The effect's own space at the depth of its origin → camera output pixels.
    pub plane: Matrix,
    /// The elements' box in the effect's own space before the transform: left, bottom, right, top.
    pub bounds: [f64; 4],
    /// The effect's own space → view pixels.
    to_view: Matrix,
}

/// The shadow's part of the scene answer (`docs/canvas-format.md` §24.7): the window draws the handles from it and makes
/// a drag's map as [`dragged`] does.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShadowHandles {
    /// The Drop Shadow.
    pub effect_id: String,
    /// Its transform in the effect's own space, in fields.
    pub matrix: [f64; 6],
    /// The effect's own space at the depth of its origin → camera output pixels.
    pub plane: [f64; 6],
    /// The elements' box in that space before the transform: left, bottom, right, top.
    pub bounds: [f64; 4],
    /// The box's corners in view pixels: top-left, top-right, bottom-right, bottom-left.
    pub corners: [[f64; 2]; 4],
    /// The handles in view pixels: `corner`, `side`, and `skew` 0 (the top) and 1 (the right).
    pub handles: Vec<HandleAt>,
}

/// The shadow whose handles the Camera view shows for acting tool `tool`: the current element, when it is an unlocked
/// Drop Shadow that acts at the frame. `None` too for one whose transform draws nothing, or behind the camera.
pub(crate) fn shown(cx: &Cx, chain: &Chain, list: &RenderList, tool: &str) -> Result<Option<Shadow>, CommandError> {
    let Some(id) = cx.app().element.as_ref().filter(|_| tool == SCENE_TRANSFORM) else { return Ok(None) };
    let doc = cx.document()?;
    if !doc.element(id).is_some_and(|e| *e.element_type() == ElementType::DropShadow && !*e.locked()) {
        return Ok(None);
    }
    let Some(s) = list.shown.as_ref().and_then(|s| effect_scene::silhouette(list, s, id)) else { return Ok(None) };
    let to_view = compose(&chain.output_to_view, &s.plane);
    if invert(&to_view).is_none() || invert(&s.matrix).is_none() {
        return Ok(None);
    }
    Ok(Some(Shadow { effect: id.clone(), matrix: s.matrix, plane: s.plane, bounds: s.bounds, to_view }))
}

impl Shadow {
    fn corner(&self, i: usize) -> Point {
        let [left, bottom, right, top] = self.bounds;
        Point { x: if matches!(i, 1 | 2) { right } else { left }, y: if i < 2 { top } else { bottom } }
    }

    fn in_view(&self, p: Point) -> Point {
        apply(&compose(&self.to_view, &self.matrix), p)
    }

    /// Whether the box is wide (0) or high (1) enough to scale and slant along that axis.
    fn has(&self, axis: usize) -> bool {
        let [left, bottom, right, top] = self.bounds;
        let size = if axis == 0 { right - left } else { top - bottom };
        size.is_finite() && size > 1e-9
    }

    /// The handles in the order a press tries them: corners, sides, slants.
    pub(crate) fn handles(&self) -> Vec<(Part, Point)> {
        let c: Vec<Point> = (0..4).map(|i| self.in_view(self.corner(i))).collect();
        let mid = |a: usize, b: usize| Point { x: (c[a].x + c[b].x) / 2.0, y: (c[a].y + c[b].y) / 2.0 };
        let sides = [mid(0, 1), mid(1, 2), mid(2, 3), mid(3, 0)];
        let centre = mid(0, 2);
        let mut out = Vec::new();
        if self.has(0) && self.has(1) {
            out.extend(c.iter().enumerate().map(|(i, p)| (Part::Corner(i), *p)));
        }
        // The top and the bottom scale the height, the right and the left the width.
        out.extend(sides.iter().enumerate().filter(|(i, _)| self.has((i + 1) % 2)).map(|(i, p)| (Part::Side(i), *p)));
        for (i, s) in sides.iter().enumerate().take(2).filter(|(i, _)| self.has((i + 1) % 2)) {
            let (dx, dy) = (s.x - centre.x, s.y - centre.y);
            let far = dx.hypot(dy);
            if far > 1e-9 {
                let k = SKEW_OUT_PX / far;
                out.push((Part::Skew(i), Point { x: s.x + dx * k, y: s.y + dy * k }));
            }
        }
        out
    }

    /// What view point `v` grabs.
    pub(crate) fn part_at(&self, v: Point) -> Option<Part> {
        let near = |p: &Point| (p.x - v.x).hypot(p.y - v.y) <= HANDLE_PX;
        if let Some((part, _)) = self.handles().iter().find(|(_, p)| near(p)) {
            return Some(*part);
        }
        let u = apply(&invert(&compose(&self.to_view, &self.matrix))?, v);
        let [left, bottom, right, top] = self.bounds;
        (u.x >= left && u.x <= right && u.y >= bottom && u.y <= top).then_some(Part::Inside)
    }

    /// The answer's member.
    pub(crate) fn answer(&self) -> ShadowHandles {
        let at = |p: Point| [p.x, p.y];
        let handles = self.handles().into_iter().filter_map(|(part, p)| {
            let (kind, index) = part.named()?;
            Some(HandleAt { kind: kind.to_owned(), index, at: at(p) })
        });
        ShadowHandles {
            effect_id: self.effect.as_str().to_owned(),
            matrix: self.matrix,
            plane: self.plane,
            bounds: self.bounds,
            corners: [0, 1, 2, 3].map(|i| at(self.in_view(self.corner(i)))),
            handles: handles.collect(),
        }
    }

    /// The command of a drag of `part` from view point `from` to `to`.
    pub(crate) fn command(&self, part: Part, from: Point, to: Point, constrain: bool) -> Option<Command> {
        let back = invert(&self.to_view)?;
        let m = dragged(&self.matrix, &self.bounds, part, apply(&back, from), apply(&back, to), constrain)?;
        let t = tt_anim::num::tidy;
        let matrix = json!({
            "xAxis": { "x": t(m[0]), "y": t(m[1]) },
            "yAxis": { "x": t(m[2]), "y": t(m[3]) },
            "origin": { "x": t(m[4]), "y": t(m[5]) },
        });
        Some(("fx.dropShadow.transform.set".to_owned(), json!({ "effectId": self.effect.as_str(), "matrix": matrix })))
    }
}

impl Part {
    fn named(self) -> Option<(&'static str, usize)> {
        match self {
            Self::Inside => None,
            Self::Corner(i) => Some(("corner", i)),
            Self::Side(i) => Some(("side", i)),
            Self::Skew(i) => Some(("skew", i)),
        }
    }

    /// The press's answer to the window.
    pub(crate) fn to_json(self, effect: &Id) -> Value {
        let (handle, index) = self.named().unwrap_or(("inside", 0));
        json!({ "kind": "shadow", "effectId": effect.as_str(), "handle": handle, "index": index })
    }
}

/// The shadow's transform `m` after `part` is dragged from `from` to `to`, points of the effect's own space in fields;
/// `bounds` is the elements' box before the transform. The window's `shadowDrag.ts` is the same map.
///
/// - Inside: the origin follows; `constrain` keeps the longer of the two ways.
/// - A corner, a side: the box before the transform is scaled about the opposite one, so a slanted shadow keeps its
///   slant; `constrain` scales a corner by one factor. An axis stops at [`MIN_SCALE`].
/// - A slant: the side slides along itself, the opposite one stays.
pub(crate) fn dragged(
    m: &Matrix,
    bounds: &[f64; 4],
    part: Part,
    from: Point,
    to: Point,
    constrain: bool,
) -> Option<Matrix> {
    let [left, bottom, right, top] = *bounds;
    if part == Part::Inside {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let (dx, dy) = match (constrain, dx.abs() >= dy.abs()) {
            (false, _) => (dx, dy),
            (true, true) => (dx, 0.0),
            (true, false) => (0.0, dy),
        };
        return Some([m[0], m[1], m[2], m[3], m[4] + dx, m[5] + dy]);
    }
    let back = invert(m)?;
    let (a, b) = (apply(&back, from), apply(&back, to));
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (w, h) = (right - left, top - bottom);
    // The axis's length after the scale, not the factor, stops: a second drag gets no further than the first. A factor of
    // zero within rounding does not turn the axis over.
    let held = |s: f64, axis: f64| {
        let least = if axis > 0.0 { (MIN_SCALE / axis).min(1.0) } else { 1.0 };
        if s.abs() >= least {
            s
        } else if s < -1e-9 {
            -least
        } else {
            least
        }
    };
    let (lx, ly) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
    let scaled = |sx: f64, sy: f64, ox: f64, oy: f64| {
        let (sx, sy) = (held(sx, lx), held(sy, ly));
        compose(m, &[sx, 0.0, 0.0, sy, ox * (1.0 - sx), oy * (1.0 - sy)])
    };
    Some(match part {
        Part::Corner(i) => {
            // The way from the opposite corner to this one.
            let (wide, high) = (if matches!(i, 1 | 2) { w } else { -w }, if i < 2 { h } else { -h });
            let (ox, oy) = (if wide > 0.0 { left } else { right }, if high > 0.0 { bottom } else { top });
            if constrain {
                let k = ((wide + dx) * wide + (high + dy) * high) / (wide * wide + high * high);
                // One factor for both axes, at the stop too.
                let k = held(k, lx.min(ly));
                scaled(k, k, ox, oy)
            } else {
                scaled((wide + dx) / wide, (high + dy) / high, ox, oy)
            }
        }
        Part::Side(0) => scaled(1.0, (h + dy) / h, 0.0, bottom),
        Part::Side(1) => scaled((w + dx) / w, 1.0, left, 0.0),
        Part::Side(2) => scaled(1.0, (h - dy) / h, 0.0, top),
        Part::Side(_) => scaled((w - dx) / w, 1.0, right, 0.0),
        Part::Skew(0) => {
            let k = dx / h;
            compose(m, &[1.0, 0.0, k, 1.0, -k * bottom, 0.0])
        }
        Part::Skew(_) => {
            let k = dy / w;
            compose(m, &[1.0, k, 0.0, 1.0, 0.0, -k * left])
        }
        Part::Inside => return None,
    })
    .filter(|m| m.iter().all(|v| v.is_finite()))
}
