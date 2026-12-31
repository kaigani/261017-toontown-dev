//! The pixel boxes of scopes (M7 C7.2a, design note `reviews/M7-design-render-pipeline.md` §4.1; ruling G-10
//! condition 2): a box holds every pixel its content can touch, and no more of the frame than can be seen.

use vello_cpu::kurbo;

use crate::scope::{Batch, Kernel, Node, Scope, ScopeKind};
use crate::{El, Item};

/// The smallest and largest x and y.
type Reach = Option<kurbo::Rect>;

/// Pixels a box grows by on each side: curves are drawn as lines within a quarter pixel, in single precision.
const MARGIN: f64 = 1.0;

fn join(a: Reach, b: Reach) -> Reach {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.union(b)),
        (a, b) => a.or(b),
    }
}

/// The box of a path's anchors and controls, grown by `grow`, through `map`. A curve lies inside its controls' box.
fn path(els: &[El], grow: f64, map: kurbo::Affine) -> Reach {
    let mut own: Reach = None;
    let mut add = |x: f64, y: f64| own = join(own, Some(kurbo::Rect::new(x, y, x, y)));
    for el in els {
        match *el {
            El::MoveTo(x, y) | El::LineTo(x, y) => add(x, y),
            El::CubicTo(x1, y1, x2, y2, x, y) => {
                add(x1, y1);
                add(x2, y2);
                add(x, y);
            }
            El::Close => {}
        }
    }
    own.map(|r| map.transform_rect_bbox(r.inflate(grow, grow)))
}

/// The box of an outline.
pub(crate) fn outline(els: &[El]) -> Reach {
    path(els, 0.0, kurbo::Affine::IDENTITY)
}

/// What `items` can touch under `map`. Joins and caps are round, so a stroke goes half its width past its path.
pub(crate) fn reach(items: &[Item], map: kurbo::Affine) -> Reach {
    items.iter().fold(None, |all, item| {
        let own = match item {
            Item::Fill { path: p, .. } => path(p, 0.0, map),
            Item::Stroke { path: p, width, .. } => path(p, width.abs() / 2.0, map),
            Item::Layer { transform, items } => reach(items, map * kurbo::Affine::new(*transform)),
            Item::Mosaic { clip, .. } => path(clip, 0.0, map),
        };
        join(all, own)
    })
}

/// What a batch can touch: the box of every place, its own picture's through its map.
fn batch(b: &Batch) -> Reach {
    let own: Vec<Reach> = b.variants.iter().map(crate::scope::Variant::reach).collect();
    b.places.iter().filter(|p| p.alpha > 0.0).fold(None, |all, p| {
        let one = usize::try_from(p.variant).ok().and_then(|i| own.get(i).copied().flatten());
        join(all, one.map(|r| kurbo::Affine::new(p.transform).transform_rect_bbox(r)))
    })
}

/// The part two boxes share; empty when there is none.
fn meet(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    let m = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if m[0] < m[2] && m[1] < m[3] { m } else { [0; 4] }
}

fn grown(b: [i32; 4], (x, y): (i32, i32)) -> [i32; 4] {
    [b[0].saturating_sub(x), b[1].saturating_sub(y), b[2].saturating_add(x), b[3].saturating_add(y)]
}

/// The whole pixels of a box inside `within`. Not-a-number counts as everything: the box then holds all of `within`.
fn pixels(r: kurbo::Rect, within: [i32; 4]) -> [i32; 4] {
    let low = |v: f64, all: i32| if v.is_nan() { all } else { (v - MARGIN).floor() as i32 };
    let high = |v: f64, all: i32| if v.is_nan() { all } else { (v + MARGIN).ceil() as i32 };
    meet([low(r.x0, within[0]), low(r.y0, within[1]), high(r.x1, within[2]), high(r.y1, within[3])], within)
}

fn both(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    let empty = |b: [i32; 4]| b[0] >= b[2] || b[1] >= b[3];
    match (empty(a), empty(b)) {
        (true, _) => b,
        (_, true) => a,
        _ => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
    }
}

/// Sets [`Scope::bounds`] of every scope in `nodes` from what it holds, keeping only what can be seen in the pixel box
/// `within`, and answers the box of `nodes` there. A blur sees its kernel's reach past `within`, so content just
/// outside bleeds in; its image grows by the same reach. A mask that is not inverted bounds what it clips.
pub fn fit(nodes: &mut [Node], within: [i32; 4]) -> [i32; 4] {
    nodes.iter_mut().fold([0; 4], |all, node| {
        both(
            all,
            match node {
                Node::Items(items) => reach(items, kurbo::Affine::IDENTITY).map_or([0; 4], |r| pixels(r, within)),
                Node::Batch(b) => batch(b).map_or([0; 4], |r| pixels(r, within)),
                Node::Scope(s) => scope(s, within),
            },
        )
    })
}

fn scope(s: &mut Scope, within: [i32; 4]) -> [i32; 4] {
    s.bounds = match &mut s.kind {
        ScopeKind::Blur { radius, angle } => {
            let by = Kernel::new(*radius, *angle).reach();
            let seen = grown(within, by);
            match fit(&mut s.nodes, seen) {
                held if held[0] < held[2] => meet(grown(held, by), seen),
                _ => [0; 4],
            }
        }
        ScopeKind::Clip { mask, inverted } => {
            let held = fit(&mut s.nodes, within);
            let cut = fit(mask, held);
            if *inverted { held } else { cut }
        }
        ScopeKind::Flatten(_) | ScopeKind::Silhouette { .. } => fit(&mut s.nodes, within),
    };
    meet(s.bounds, within)
}
