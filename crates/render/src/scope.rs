//! Offscreen scopes of the final renderer (06 §6; M7 C7.2a, design note `reviews/M7-design-render-pipeline.md` §4): a
//! scope's items are drawn into a transparent premultiplied RGBA8 image of their own, the scope's operation changes that
//! image, and the result is composited into what encloses it at an integer offset.
//!
//! The operations are scalar integer or `f64` arithmetic in a fixed order, on one thread, so equal scenes give equal
//! bytes. The images held at once are bounded ([`MAX_OFFSCREEN_BYTES`]); a scene that would pass the bound is refused
//! before any pixel is drawn ([`check_offscreen`]), never drawn without its effect.

use tt_anim::num::{cos_deg, sin_deg};

pub use crate::bounds::fit;
use crate::{El, Item, bounds};
use vello_cpu::kurbo;

/// The most bytes of offscreen images held at once in one render (768 MiB; ruling G-10 condition 4).
pub const MAX_OFFSCREEN_BYTES: u64 = 805_306_368;
/// The tag of no scope.
pub const NO_SCOPE: usize = usize::MAX;
/// The deepest nesting of scopes.
pub const MAX_NESTING: usize = 32;
/// The largest blur radius in the scene's output pixels (06 §3.5).
pub const MAX_BLUR_RADIUS: f64 = 100.0;
/// The largest blur radius in a picture's own pixels (ruling G-29 item 1): [`MAX_BLUR_RADIUS`] at the largest scale a
/// render can ask for, the widest picture (8,192) of the narrowest camera (16). A scope past it is refused, never drawn
/// with less.
pub const MAX_KERNEL_RADIUS: f64 = MAX_BLUR_RADIUS * 512.0;

/// A colour transform (06 §3.2): `c' = c * mult + add` on straight colour, `add` on the 0-255 scale; red, green, blue,
/// alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColourTransform {
    /// The multipliers.
    pub mult: [f64; 4],
    /// The additions.
    pub add: [f64; 4],
}

impl ColourTransform {
    /// Changes nothing.
    pub const IDENTITY: Self = Self { mult: [1.0; 4], add: [0.0; 4] };

    /// `inner` first, then this one, as one transform with no clamp between them (06 §3.2).
    #[must_use]
    pub fn after(&self, inner: &Self) -> Self {
        let mut out = Self::IDENTITY;
        let parts = self.mult.iter().zip(&self.add).zip(inner.mult.iter().zip(&inner.add));
        for ((m, a), ((m2, a2), (m1, a1))) in out.mult.iter_mut().zip(&mut out.add).zip(parts) {
            *m = m2 * m1;
            *a = a2 + m2 * a1;
        }
        out
    }

    /// One channel, clamped to 0-255.
    fn channel(&self, c: usize, v: f64) -> f64 {
        let (m, a) = (self.mult.get(c).copied().unwrap_or(1.0), self.add.get(c).copied().unwrap_or(0.0));
        (v * m + a).clamp(0.0, 255.0)
    }

    /// An alpha on the 0-255 scale transformed; 0 stays 0.
    #[must_use]
    pub fn alpha(&self, a: f64) -> f64 {
        if a > 0.0 { self.channel(3, a) } else { 0.0 }
    }

    /// Whether it makes something that is seen, of one level of alpha or more, fully transparent.
    #[must_use]
    pub fn fades(&self) -> bool {
        self.alpha(1.0) < 0.5
    }

    /// Whether `alpha`, on the 0-255 scale, is seen before it and fully transparent after it.
    #[must_use]
    pub fn fades_out(&self, alpha: f64) -> bool {
        alpha >= 0.5 && self.alpha(alpha) < 0.5
    }

    /// A straight-alpha colour transformed; one with alpha 0 is unchanged (06 §3.2).
    #[must_use]
    pub fn apply(&self, colour: [u8; 4]) -> [u8; 4] {
        if colour[3] == 0 { colour } else { self.straight(colour.map(f64::from)) }
    }

    /// A straight colour that is not clear, on the 0-255 scale, transformed.
    pub(crate) fn straight(&self, colour: [f64; 4]) -> [u8; 4] {
        let mut out = [0; 4];
        for (c, (o, v)) in out.iter_mut().zip(colour).enumerate() {
            *o = half_up(self.channel(c, v));
        }
        out
    }
}

/// What a frame with effects is made of, back to front, in the frame's pixel space. Scopes stand among items, never
/// inside one, so nothing that walks a drawing's items meets a scope.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// Items drawn in place.
    Items(Vec<Item>),
    /// A few small pictures drawn at many places.
    Batch(Batch),
    /// Nodes drawn as one image that an effect changes.
    Scope(Scope),
}

/// A few small pictures drawn at many places: a particle block (M7 C7.3a). Each place is one picture: where its items
/// overlap, its opacity counts once (ruling G-31 item 5).
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    /// The pictures, each in a space of its own.
    pub variants: Vec<Variant>,
    /// Where they are drawn, back to front.
    pub places: Vec<Stamp>,
}

/// One picture of a [`Batch`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Variant {
    /// What it draws, back to front.
    pub items: Vec<Item>,
    /// Only what is inside this outline is drawn (even-odd): a piece of a broken picture.
    pub cut: Option<Vec<El>>,
}

impl Variant {
    /// The part of a picture inside an outline. It keeps the items that can touch the outline's box.
    #[must_use]
    pub fn piece(picture: &[Item], outline: Vec<El>) -> Self {
        let box_of = |item: &Item| bounds::reach(std::slice::from_ref(item), kurbo::Affine::IDENTITY);
        let own = bounds::outline(&outline);
        let met = |item: &&Item| match (box_of(item), own) {
            (Some(a), Some(b)) => a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1,
            _ => false,
        };
        Self { items: picture.iter().filter(met).cloned().collect(), cut: Some(outline) }
    }

    /// The least and the greatest corner of what it can touch, in its own space; `None` for one that draws nothing.
    #[must_use]
    pub fn bounds(&self) -> Option<[f64; 4]> {
        self.reach().map(|r| [r.x0, r.y0, r.x1, r.y1])
    }

    /// What it can touch.
    pub(crate) fn reach(&self) -> Option<kurbo::Rect> {
        let own = bounds::reach(&self.items, kurbo::Affine::IDENTITY);
        match &self.cut {
            None => own,
            // Its box and not their common part, which may be empty: a piece of nothing is seldom.
            Some(outline) => own.and_then(|_| bounds::outline(outline)),
        }
    }
}

impl Stamp {
    /// Whether it is drawn in a layer of its own: one that is not opaque or that is cut.
    pub(crate) fn layered(&self, cut: bool) -> bool {
        self.alpha > 0.0 && (self.alpha < 1.0 || cut)
    }

    /// The whole pixels its layer covers, for a picture within `own`, and one more on each side.
    pub(crate) fn layer(&self, own: kurbo::Rect, base: kurbo::Affine) -> kurbo::Rect {
        (base * kurbo::Affine::new(self.transform)).transform_rect_bbox(own).inflate(1.0, 1.0).expand()
    }
}

impl Batch {
    /// The bytes of the largest layer one of its places is drawn in, within the pixel box `target`.
    fn layer_bytes(&self, target: [i32; 4]) -> u64 {
        let target = kurbo::Rect::new(target[0].into(), target[1].into(), target[2].into(), target[3].into());
        let boxes: Vec<_> = self.variants.iter().map(|v| v.reach().map(|own| (own, v.cut.is_some()))).collect();
        let of = |p: &Stamp| {
            let (own, cut) = (*boxes.get(usize::try_from(p.variant).ok()?)?)?;
            let held = p.layered(cut).then(|| p.layer(own, kurbo::Affine::IDENTITY).intersect(target))?;
            // Whole pixels within the target.
            Some(held.width() as u64 * held.height() as u64 * 4)
        };
        self.places.iter().filter_map(of).max().unwrap_or(0)
    }
}

impl From<Vec<Item>> for Variant {
    fn from(items: Vec<Item>) -> Self {
        Self { items, cut: None }
    }
}

/// One place of a [`Batch`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stamp {
    /// The picture's space to the frame's pixels.
    pub transform: [f64; 6],
    /// Which picture; nothing is drawn for one the batch does not have.
    pub variant: u32,
    /// Opacity, 0 to 1.
    pub alpha: f32,
}

/// What a scope does with its image.
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeKind {
    /// Keep the image where the mask covers it, in proportion to the mask's alpha; inverted: where it does not.
    Clip {
        /// The mask.
        mask: Vec<Node>,
        /// Keep what the mask leaves out.
        inverted: bool,
    },
    /// Transform the image's colours as one picture.
    Flatten(ColourTransform),
    /// Blur the image.
    Blur {
        /// The radius in the picture's pixels, 0 to [`MAX_KERNEL_RADIUS`].
        radius: f64,
        /// `None`: in all directions. Degrees, 0 = east, counter-clockwise: along that line only.
        angle: Option<f64>,
    },
    /// One colour in the image's shape.
    Silhouette {
        /// The colour.
        colour: [u8; 3],
        /// Percent, 0 to 100.
        opacity: u8,
    },
}

/// Nodes drawn as one image.
#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    /// The operation.
    pub kind: ScopeKind,
    /// The image's pixel box `[x0, y0, x1, y1]` in the frame's pixel space, as [`fit`] sets it. Nothing is drawn when it
    /// is empty.
    pub bounds: [i32; 4],
    /// What the image holds, back to front.
    pub nodes: Vec<Node>,
    /// The caller's name for the scope, given back in a refusal.
    pub tag: usize,
}

impl Scope {
    /// Width and height of the image; `None` when it is empty.
    #[must_use]
    pub fn size(&self) -> Option<(u32, u32)> {
        let [x0, y0, x1, y1] = self.bounds;
        let side = |a: i32, b: i32| u32::try_from(i64::from(b) - i64::from(a)).ok().filter(|n| *n > 0);
        side(x0, x1).zip(side(y0, y1))
    }
}

/// A scope that would pass a bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Scopes nested deeper than [`MAX_NESTING`].
    Nesting {
        /// The scope that is one too deep.
        tag: usize,
        /// Its depth.
        depth: usize,
    },
    /// More offscreen bytes at once than the bound.
    Offscreen {
        /// The scope whose image would pass it, or that the layer of a batch's place stands in; [`NO_SCOPE`] for a
        /// layer in none.
        tag: usize,
        /// The bytes held when it opens.
        held: u64,
        /// The bytes it asks for.
        next: u64,
        /// The bound.
        max: u64,
    },
    /// A blur wider than [`MAX_KERNEL_RADIUS`].
    Radius {
        /// The blur.
        tag: usize,
        /// Its radius in the picture's pixels, rounded up.
        pixels: u64,
    },
}

/// The pixel operations the scopes cost beside drawing what they hold: each image composited once and its operation
/// once a pixel; a blur in all directions six passes; a blur along a line one for each of its samples. The boxes are
/// [`fit`]'s.
#[must_use]
pub fn work(nodes: &[Node]) -> u64 {
    nodes.iter().fold(0, |sum: u64, node| {
        let Node::Scope(s) = node else { return sum };
        let Some((w, h)) = s.size() else { return sum };
        let (passes, inside) = match &s.kind {
            ScopeKind::Clip { mask, .. } => (2, work(mask)),
            ScopeKind::Flatten(_) | ScopeKind::Silhouette { .. } => (1, 0),
            ScopeKind::Blur { radius, angle } => (Kernel::new(*radius, *angle).passes(), 0),
        };
        let own = (u64::from(w) * u64::from(h)).saturating_mul(passes + 1);
        sum.saturating_add(own).saturating_add(inside).saturating_add(work(&s.nodes))
    })
}

/// Walks the scopes as the renderer opens and closes them and refuses the first that would pass a bound: an image is
/// 4 bytes a pixel, a clip's mask 1 byte a pixel beside its content (the mask is drawn first, in an image of its own
/// that is freed once its alpha is kept), and a blur along a line a second image while it is applied. A batch's places
/// that fade or are cut are each drawn in a layer, one after another: the largest counts, 4 bytes a pixel of the part in
/// the picture it is drawn into (ruling G-56 item 5). Answers the most bytes held at once for a frame of `size`.
///
/// # Errors
/// [`Refused`], before any pixel is drawn.
pub fn check_offscreen(nodes: &[Node], size: (u32, u32), max: u64) -> Result<u64, Refused> {
    let side = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
    let mut peak = 0;
    let frame = Target { tag: NO_SCOPE, bounds: [0, 0, side(size.0), side(size.1)] };
    walk(nodes, &frame, 0, 0, max, &mut peak)?;
    Ok(peak)
}

/// What nodes are drawn into: the frame or a scope's image.
struct Target {
    tag: usize,
    bounds: [i32; 4],
}

/// Counts an image of `next` bytes opened for scope `tag` while `held` are held; answers the new total.
fn open(tag: usize, max: u64, peak: &mut u64, held: u64, next: u64) -> Result<u64, Refused> {
    let total = held.saturating_add(next);
    if total > max {
        return Err(Refused::Offscreen { tag, held, next, max });
    }
    *peak = (*peak).max(total);
    Ok(total)
}

fn walk(nodes: &[Node], target: &Target, depth: usize, held: u64, max: u64, peak: &mut u64) -> Result<(), Refused> {
    for node in nodes {
        let s = match node {
            Node::Items(_) => continue,
            Node::Batch(b) => {
                open(target.tag, max, peak, held, b.layer_bytes(target.bounds))?;
                continue;
            }
            Node::Scope(s) => s,
        };
        let depth = depth + 1;
        if depth > MAX_NESTING {
            return Err(Refused::Nesting { tag: s.tag, depth });
        }
        let Some((w, h)) = s.size() else { continue };
        if let ScopeKind::Blur { radius, .. } = &s.kind
            && *radius > MAX_KERNEL_RADIUS
        {
            return Err(Refused::Radius { tag: s.tag, pixels: radius.ceil() as u64 });
        }
        let pixels = u64::from(w) * u64::from(h);
        let own = Target { tag: s.tag, bounds: s.bounds };
        let mut held = held;
        if let ScopeKind::Clip { mask, .. } = &s.kind {
            let inside = open(s.tag, max, peak, held, pixels * 4)?;
            walk(mask, &own, depth, inside, max, peak)?;
            held += pixels;
        }
        let inside = open(s.tag, max, peak, held, pixels * 4)?;
        walk(&s.nodes, &own, depth, inside, max, peak)?;
        // A blur along a line reads the image while it writes another.
        if let ScopeKind::Blur { angle: Some(_), .. } = &s.kind {
            open(s.tag, max, peak, inside, pixels * 4)?;
        }
    }
    Ok(())
}

/// The nearest whole number, halves up, of a value known to be within 0-255.
fn half_up(v: f64) -> u8 {
    // The clamp makes the cast exact for every input, NaN included (0).
    (v + 0.5).clamp(0.0, 255.0) as u8
}

/// `c * m / 255` to the nearest whole number (a half cannot occur: 255 is odd).
fn scaled(c: u8, m: u8) -> u8 {
    u8::try_from((u32::from(c) * u32::from(m) + 127) / 255).unwrap_or(u8::MAX)
}

/// Keeps the image in proportion to `mask`, one alpha a pixel (inverted: to what it leaves).
pub(crate) fn clip(image: &mut [u8], mask: &[u8], inverted: bool) {
    for (px, m) in image.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        let m = if inverted { 255 - m } else { *m };
        px.iter_mut().for_each(|c| *c = scaled(*c, m));
    }
}

/// Transforms the image's straight colours. A straight colour keeps its fraction until it is premultiplied again, so the
/// identity gives back every pixel exactly.
pub(crate) fn flatten(image: &mut [u8], t: &ColourTransform) {
    for px in image.as_chunks_mut::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        let was = f64::from(px[3]);
        let alpha = half_up(t.channel(3, was));
        for (c, v) in px[..3].iter_mut().enumerate() {
            let straight = t.channel(c, f64::from(*v) * 255.0 / was);
            *v = half_up(straight * f64::from(alpha) / 255.0);
        }
        px[3] = alpha;
    }
}

/// One colour at the image's alpha times the opacity.
pub(crate) fn silhouette(image: &mut [u8], colour: [u8; 3], opacity: u8) {
    let opacity = u32::from(opacity.min(100));
    for px in image.as_chunks_mut::<4>().0 {
        let alpha = u8::try_from((u32::from(px[3]) * opacity + 50) / 100).unwrap_or(u8::MAX);
        for (v, c) in px[..3].iter_mut().zip(colour) {
            *v = scaled(c, alpha);
        }
        px[3] = alpha;
    }
}

/// A blur's weights, in whole numbers, so every machine rounds alike.
#[derive(Debug, Clone, PartialEq)]
pub enum Kernel {
    /// No blur.
    None,
    /// Three equal box passes on each axis: `core` pixels on each side at weight 256, then one more on each side at
    /// `end`.
    Boxes {
        /// Full-weight pixels on each side of the centre.
        core: usize,
        /// The weight of the next pixel on each side, 0 to 256.
        end: u32,
    },
    /// One pass: each output pixel is the weighted mean of the pixels at these offsets.
    Line {
        /// `(dx, dy, weight)`, y down.
        taps: Vec<(i32, i32, u32)>,
        /// The weights' sum.
        sum: u32,
    },
}

impl Kernel {
    /// The kernel of a blur (06 §3.5, SI-259). In all directions: three boxes whose variance is that of a Gaussian of
    /// standard deviation `radius / 3`. Along a line: a box of length `radius` centred on the pixel, sampled at unit
    /// steps between pixels, the two end samples weighted by the fraction. A radius of 1 or less smears no further than
    /// the pixel itself, so a line that short is no blur. A radius past [`MAX_KERNEL_RADIUS`] answers the kernel at it,
    /// for the box of a scope that [`check_offscreen`] then refuses.
    #[must_use]
    pub fn new(radius: f64, angle: Option<f64>) -> Self {
        let radius = if radius.is_finite() { radius.clamp(0.0, MAX_KERNEL_RADIUS) } else { 0.0 };
        match angle {
            _ if radius <= 0.0 => Self::None,
            None => Self::boxes(radius),
            Some(a) => Self::line(radius, a),
        }
    }

    fn boxes(radius: f64) -> Self {
        // A box of `2k + 1` whole taps and two of weight f has the variance (S + 2 f (k+1)^2) / (2k + 1 + 2f), with
        // S = k (k+1) (2k+1) / 3. k is the widest whole box not past the wanted variance; f makes up the rest.
        let want = (radius / 3.0) * (radius / 3.0) / 3.0;
        let mut core = 0_u32;
        while f64::from((core + 1) * (core + 2)) / 3.0 <= want {
            core += 1;
        }
        let (k, next) = (f64::from(core), f64::from(core + 1));
        let spread = k * next * (2.0 * k + 1.0) / 3.0;
        let end = (want * (2.0 * k + 1.0) - spread) / (2.0 * (next * next - want));
        let end = (end * 256.0 + 0.5).clamp(0.0, 256.0) as u32;
        if core == 0 && end == 0 { Self::None } else { Self::Boxes { core: core as usize, end } }
    }

    fn line(length: f64, angle: f64) -> Self {
        if length <= 1.0 || !angle.is_finite() {
            return Self::None;
        }
        let (dx, dy) = (cos_deg(angle), -sin_deg(angle));
        let half = (length - 1.0) / 2.0;
        let whole = half.floor() as i32;
        let mut weights: std::collections::BTreeMap<(i32, i32), f64> = std::collections::BTreeMap::new();
        for t in -(whole + 1)..=whole + 1 {
            let tap = if t.abs() > whole { half - f64::from(whole) } else { 1.0 };
            let (x, y) = (f64::from(t) * dx, f64::from(t) * dy);
            let (x0, y0) = (x.floor(), y.floor());
            let (fx, fy) = (x - x0, y - y0);
            for (ox, wx) in [(0, 1.0 - fx), (1, fx)] {
                for (oy, wy) in [(0, 1.0 - fy), (1, fy)] {
                    *weights.entry((y0 as i32 + oy, x0 as i32 + ox)).or_default() += tap * wx * wy;
                }
            }
        }
        // A whole sample weighs 4,096; on a line so long that 255 times the weights' sum would pass 32 bits, less.
        // (`weights` holds at most four entries a sample, each rounded up by at most a half.)
        let one = (f64::from(1 << 24) / (length + 4.0) - 3.0).floor().min(4096.0);
        let taps: Vec<(i32, i32, u32)> =
            weights.into_iter().map(|((y, x), w)| (x, y, (w * one + 0.5) as u32)).filter(|(_, _, w)| *w > 0).collect();
        let sum = taps.iter().map(|(_, _, w)| *w).sum();
        Self::Line { taps, sum }
    }

    /// What the kernel costs, in operations a pixel.
    #[must_use]
    pub fn passes(&self) -> u64 {
        match self {
            Self::None => 0,
            Self::Boxes { .. } => 6,
            Self::Line { taps, .. } => taps.len() as u64,
        }
    }

    /// How far a pixel's colour can travel along x and along y: what a blurred image's box grows by on each side
    /// (ruling G-10 condition 1).
    #[must_use]
    pub fn reach(&self) -> (i32, i32) {
        match self {
            Self::None => (0, 0),
            Self::Boxes { core, end } => {
                let pass = i32::try_from(core + usize::from(*end > 0)).unwrap_or(i32::MAX);
                (pass.saturating_mul(3), pass.saturating_mul(3))
            }
            Self::Line { taps, .. } => {
                (taps.iter().map(|t| t.0.abs()).max().unwrap_or(0), taps.iter().map(|t| t.1.abs()).max().unwrap_or(0))
            }
        }
    }

    /// Blurs a premultiplied image of `width` pixels a row; what lies outside it is transparent. `go` is asked between
    /// rows of work.
    pub(crate) fn apply(
        &self,
        image: &mut [u8],
        width: usize,
        go: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        match self {
            Self::None => {}
            Self::Boxes { core, end } => {
                for _ in 0..3 {
                    across(image, width, *core, *end, go)?;
                }
                for _ in 0..3 {
                    down(image, width, *core, *end, go)?;
                }
            }
            Self::Line { taps, sum } => smear(image, width, taps, *sum, go)?,
        }
        Ok(())
    }
}

/// Rows between two asks of the caller's `go`.
const ROWS_A_STEP: usize = 64;

/// The weighted mean of a box: `core` at weight 256, `ends` at `end`; rounded half up.
fn boxed(core: u32, ends: u32, end: u32, total: u32) -> u8 {
    u8::try_from((core * 256 + ends * end + total / 2) / total.max(1)).unwrap_or(u8::MAX)
}

/// The box's whole weight.
fn weight(core: usize, end: u32) -> u32 {
    (u32::try_from(core).unwrap_or(0) * 2 + 1) * 256 + end * 2
}

/// One box pass along each row.
fn across(
    image: &mut [u8],
    width: usize,
    core: usize,
    end: u32,
    go: &mut dyn FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let total = weight(core, end);
    // The row with `core + 1` transparent pixels on each side, so no tap leaves it.
    let pad = core + 1;
    let mut row = vec![[0_u8; 4]; width + 2 * pad];
    for (y, out) in image.chunks_exact_mut(width * 4).enumerate() {
        if y % ROWS_A_STEP == 0 {
            go()?;
        }
        let pixels = out.as_chunks_mut::<4>().0;
        let Some(middle) = row.get_mut(pad..pad + width) else { return Ok(()) };
        middle.copy_from_slice(pixels);
        let mut sum = [0_u32; 4];
        for px in row.iter().skip(1).take(2 * core + 1) {
            add(&mut sum, px);
        }
        // The window moves one pixel a step: `first` is its left end tap, `last` its right.
        let (firsts, lasts) = (row.iter(), row.iter().skip(2 * core + 2));
        for ((px, (first, after)), last) in pixels.iter_mut().zip(firsts.zip(row.iter().skip(1))).zip(lasts) {
            for (c, v) in px.iter_mut().enumerate() {
                *v = boxed(sum[c], u32::from(first[c]) + u32::from(last[c]), end, total);
            }
            add(&mut sum, last);
            take(&mut sum, after);
        }
    }
    Ok(())
}

fn add(sum: &mut [u32; 4], px: &[u8; 4]) {
    sum.iter_mut().zip(px).for_each(|(s, v)| *s += u32::from(*v));
}

fn take(sum: &mut [u32; 4], px: &[u8; 4]) {
    sum.iter_mut().zip(px).for_each(|(s, v)| *s -= u32::from(*v));
}

/// One box pass down each column, a row at a time.
fn down(
    image: &mut [u8],
    width: usize,
    core: usize,
    end: u32,
    go: &mut dyn FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let total = weight(core, end);
    let stride = width * 4;
    let rows = image.len() / stride.max(1);
    let empty = vec![0_u8; stride];
    // The rows still to be read once their place is written: `core + 2` of them, a ring.
    let keep = core + 2;
    let mut ring = vec![0_u8; stride * keep];
    let mut sums = vec![0_u32; stride];
    for row in image.chunks_exact(stride).take(core + 1) {
        sums.iter_mut().zip(row).for_each(|(s, v)| *s += u32::from(*v));
    }
    for y in 0..rows {
        if y % ROWS_A_STEP == 0 {
            go()?;
        }
        // Keep this row as it was, then write its place.
        let (head, below) = image.split_at_mut((y + 1) * stride);
        let here = &mut head[y * stride..];
        ring[(y % keep) * stride..][..stride].copy_from_slice(here);
        let last = below.get(core * stride..(core + 1) * stride).unwrap_or(&empty);
        let first = match y.checked_sub(core + 1) {
            Some(n) => &ring[(n % keep) * stride..][..stride],
            None => &empty,
        };
        for (((v, s), a), b) in here.iter_mut().zip(&sums).zip(first).zip(last) {
            *v = boxed(*s, u32::from(*a) + u32::from(*b), end, total);
        }
        // The window's next first whole row leaves it, and `last` enters.
        let after = match y.checked_sub(core) {
            Some(n) => &ring[(n % keep) * stride..][..stride],
            None => &empty,
        };
        for ((s, a), b) in sums.iter_mut().zip(after).zip(last) {
            *s = *s + u32::from(*b) - u32::from(*a);
        }
    }
    Ok(())
}

/// The pass of a blur along a line.
fn smear(
    image: &mut [u8],
    width: usize,
    taps: &[(i32, i32, u32)],
    sum: u32,
    go: &mut dyn FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let source = image.to_vec();
    let pixels = source.as_chunks::<4>().0;
    let rows = pixels.len() / width.max(1);
    let mut sums = vec![[0_u32; 4]; width];
    for (y, out) in image.chunks_exact_mut(width.max(1) * 4).enumerate() {
        if y % ROWS_A_STEP == 0 {
            go()?;
        }
        sums.fill([0; 4]);
        for (dx, dy, w) in taps {
            let Some(row) = y.checked_add_signed(*dy as isize).filter(|r| *r < rows) else { continue };
            let from = &pixels[row * width..][..width];
            let shift = dx.unsigned_abs() as usize;
            if shift >= width {
                continue;
            }
            let (to, from) =
                if *dx >= 0 { (&mut sums[..width - shift], &from[shift..]) } else { (&mut sums[shift..], from) };
            for (s, px) in to.iter_mut().zip(from) {
                s.iter_mut().zip(px).for_each(|(s, v)| *s += u32::from(*v) * w);
            }
        }
        for (px, s) in out.as_chunks_mut::<4>().0.iter_mut().zip(&sums) {
            *px = s.map(|v| u8::try_from((v + sum / 2) / sum.max(1)).unwrap_or(u8::MAX));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ruling G-29 item 1: at [`MAX_KERNEL_RADIUS`] no sum passes 32 bits (an overflow stops a debug build), and a row
    /// wider than the kernel that is opaque white all over stays white at its middle.
    #[test]
    fn the_sums_fit_at_the_widest_blur() {
        let go = &mut || Ok(());
        let boxes = Kernel::new(MAX_KERNEL_RADIUS, None);
        let Kernel::Boxes { core, end } = boxes else { panic!("{boxes:?}") };
        let total = u64::from(weight(core, end));
        assert_eq!(total, (2 * core as u64 + 1) * 256 + 2 * u64::from(end));
        assert!(255 * total + total / 2 <= u64::from(u32::MAX), "core {core}");
        let width = 2 * core + 5;
        let mut row = vec![255_u8; width * 4];
        across(&mut row, width, core, end, go).unwrap();
        assert_eq!(row[width / 2 * 4..][..4], [255; 4]);
        let mut column = vec![255_u8; width * 4];
        down(&mut column, 1, core, end, go).unwrap();
        assert_eq!(column[width / 2 * 4..][..4], [255; 4]);

        for angle in [0.0, 33.0, 90.0] {
            let Kernel::Line { taps, sum } = Kernel::new(MAX_KERNEL_RADIUS, Some(angle)) else { panic!("no line") };
            let exact: u64 = taps.iter().map(|t| u64::from(t.2)).sum();
            assert_eq!(exact, u64::from(sum), "{angle} degrees");
            assert!(255 * exact + exact / 2 <= u64::from(u32::MAX), "{angle} degrees: {exact}");
        }
        // A blur of the parameter's range at the product's usual scales keeps its full weights.
        let Kernel::Line { sum, .. } = Kernel::new(800.0, Some(0.0)) else { panic!("no line") };
        assert_eq!(sum, 800 * 4096);
    }
}
