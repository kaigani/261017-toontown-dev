//! The built-in sprite sets of the particle effects (06 §3.8.5, §3.8.6; design note reviews/M7-design-particles.md §7):
//! `sprites.json`, which `scripts/gen-sprites.py` makes.

use std::sync::OnceLock;

use serde::Deserialize;
use tt_fx::engine::Flight;
use tt_fx::types::Kind;
use tt_model::entities::effect::ParticleType;
use tt_model::entities::palette::{SwatchKind, SwatchValue};
use tt_render::{El, Item, Paint, Rule};
use tt_vector::geom::{P, Rect};

/// A set of sprites.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SpriteSet {
    /// `builtin.sprites.<family>.<name>`.
    pub id: String,
    pub name: String,
    /// The particle types it is for.
    pub types: Vec<ParticleType>,
    pub palette: SetPalette,
    /// How they fly, where the artwork says it and not the particle type (SI-280).
    #[serde(default)]
    flight: SetFlight,
    /// The pictures a birth chooses from.
    pub variants: Vec<Vec<Shape>>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum SetFlight {
    #[default]
    Type,
    Along,
    Tumbling,
    Rising,
}

/// The colours of a set, with the ids its palette has in every project.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPalette {
    pub id: String,
    pub name: String,
    pub swatches: Vec<SetSwatch>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetSwatch {
    pub id: String,
    pub name: String,
    pub kind: SwatchKind,
    pub value: SwatchValue,
}

/// One painted shape, in drawing units about the sprite's origin.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Shape {
    /// Its colour's place in the palette.
    pub c: usize,
    /// Closed contours, even-odd: a start, then lines `[x, y]` and cubics of six numbers.
    p: Vec<Vec<Vec<f64>>>,
    /// The gradient's unit square to the shape; the shape's box when absent.
    #[serde(default)]
    m: Option<[f64; 6]>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    sets: Vec<SpriteSet>,
}

impl SpriteSet {
    /// How its sprites fly.
    pub(crate) const fn flight(&self) -> Flight {
        match self.flight {
            SetFlight::Type => Flight::Type,
            SetFlight::Along => Flight::Along,
            SetFlight::Tumbling => Flight::Tumbling,
            SetFlight::Rising => Flight::Rising,
        }
    }

    /// Whether the set is for a particle type.
    pub(crate) fn fits(&self, ty: ParticleType) -> bool {
        self.types.contains(&ty)
    }

    /// A variant in the set's own colours, and its box.
    pub(crate) fn items(&self, variant: usize) -> (Vec<Item>, Rect) {
        let mut out = Vec::new();
        let mut bounds: Option<Rect> = None;
        for shape in self.variants.get(variant).into_iter().flatten() {
            let Some(swatch) = self.palette.swatches.get(shape.c) else { continue };
            let (path, matrix) = shape.path();
            if let Some(b) = shape.bounds() {
                bounds = Some(bounds.map_or(b, |all| all.union(b)));
            }
            out.extend(swatch.paint(matrix).map(|paint| Item::Fill { path, rule: Rule::EvenOdd, paint }));
        }
        (out, bounds.unwrap_or_else(|| Rect::of(P { x: 0.0, y: 0.0 })))
    }
}

impl SetSwatch {
    /// The set's own value as a paint; `matrix` takes a gradient's unit square to the shape.
    pub(crate) fn paint(&self, matrix: Option<[f64; 6]>) -> Option<Paint> {
        match &self.value {
            SwatchValue::Solid(s) => Some(Paint::Solid(s.rgba.channels())),
            SwatchValue::Gradient(g) => Some(Paint::Radial {
                stops: g.stops.iter().map(|s| (s.position as f32, s.rgba.channels())).collect(),
                unit_to_pixel: matrix?,
            }),
            SwatchValue::Texture(_) => None,
        }
    }
}

impl Shape {
    /// Its path and the matrix its gradient takes.
    pub(crate) fn path(&self) -> (Vec<El>, Option<[f64; 6]>) {
        let mut out = Vec::new();
        for contour in &self.p {
            for (i, seg) in contour.iter().enumerate() {
                match *seg.as_slice() {
                    [x, y] if i == 0 => out.push(El::MoveTo(x, y)),
                    [x, y] => out.push(El::LineTo(x, y)),
                    [x1, y1, x2, y2, x, y] => out.push(El::CubicTo(x1, y1, x2, y2, x, y)),
                    _ => {}
                }
            }
            out.push(El::Close);
        }
        let of_box = self.bounds().map(|b| [b.max_x - b.min_x, 0.0, 0.0, b.max_y - b.min_y, b.min_x, b.min_y]);
        (out, self.m.or(of_box))
    }

    /// The box of its points, the curves' controls included.
    fn bounds(&self) -> Option<Rect> {
        self.p.iter().flatten().flat_map(|seg| seg.as_chunks::<2>().0).fold(None, |b: Option<Rect>, &[x, y]| {
            let q = P { x, y };
            Some(b.map_or_else(|| Rect::of(q), |r| r.with(q)))
        })
    }
}

/// Every set, in the file's order; none when the file cannot be read (a test reads it).
pub(crate) fn sets() -> &'static [SpriteSet] {
    static SETS: OnceLock<Vec<SpriteSet>> = OnceLock::new();
    SETS.get_or_init(|| {
        serde_json::from_str::<File>(include_str!("sprites.json"))
            .ok()
            .filter(|f| f.version == 1)
            .map(|f| f.sets)
            .unwrap_or_default()
    })
}

/// A set by its id.
pub(crate) fn set(id: &str) -> Option<&'static SpriteSet> {
    sets().iter().find(|s| s.id == id)
}

/// The set a block without one of its own is drawn with.
pub(crate) fn default_set(kind: Kind) -> &'static str {
    match (kind.ty(), kind.variant()) {
        (ParticleType::Rain, _) => "builtin.sprites.rain.streaks",
        (ParticleType::Snow, _) => "builtin.sprites.snow.flakes",
        (ParticleType::Hail, _) => "builtin.sprites.hail.stones",
        (ParticleType::Fog, _) => "builtin.sprites.drift.fog",
        (ParticleType::Cloud, _) => "builtin.sprites.cloud.fair",
        (ParticleType::Eruption, _) => "builtin.sprites.eruption.lava",
        (ParticleType::Shatter, _) => "builtin.sprites.shatter.masonry",
        (ParticleType::Magic, Some("glitter")) => "builtin.sprites.magic.glitter",
        (ParticleType::Magic, Some("bubbles")) => "builtin.sprites.magic.bubbles",
        (ParticleType::Magic, _) => "builtin.sprites.magic.stars",
        (ParticleType::Explosion, Some("electricSparks")) => "builtin.sprites.explosion.electric",
        (ParticleType::Explosion, Some("fireworks")) => "builtin.sprites.explosion.fireworks",
        (ParticleType::Explosion, _) => "builtin.sprites.explosion.blast",
        (ParticleType::Splash, _) => "builtin.sprites.splash.water",
        (ParticleType::Fire, Some("smoke")) => "builtin.sprites.fire.smoke",
        (ParticleType::Fire, Some("sparks")) => "builtin.sprites.fire.sparks",
        (ParticleType::Fire, _) => "builtin.sprites.fire.flames",
        (ParticleType::Celestial, Some("lightBurst")) => "builtin.sprites.celestial.light",
        (ParticleType::Celestial, Some("meteorRain")) => "builtin.sprites.celestial.meteors",
        (ParticleType::Celestial, _) => "builtin.sprites.celestial.fire",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use tt_fx::types::{TYPES, variants};

    use super::*;

    /// 06 §3.8.5: at least 3 variants a set, 20 for fog and cloud, each with colours of its own; every type and variant
    /// has a set, and no id is used twice.
    /// The loader knows the sets by their names.
    #[test]
    fn the_names_of_the_sets_are_the_engines() {
        let ids: Vec<&str> = sets().iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, tt_fx::types::SPRITE_SETS);
    }

    #[test]
    fn every_set_is_whole() {
        assert!(sets().len() >= 40, "{}", sets().len());
        let mut ids = BTreeSet::new();
        for s in sets() {
            assert!(ids.insert(s.id.as_str()) && ids.insert(s.palette.id.as_str()), "{}", s.id);
            assert!(s.id.starts_with("builtin.sprites.") && !s.name.is_empty() && !s.types.is_empty(), "{}", s.id);
            tt_model::Id::parse(&s.palette.id).unwrap();
            for c in &s.palette.swatches {
                tt_model::Id::parse(&c.id).unwrap();
                assert!(ids.insert(c.id.as_str()) && !c.name.is_empty(), "{}", c.id);
                assert_eq!(c.kind == SwatchKind::Solid, matches!(c.value, SwatchValue::Solid(_)), "{}", c.id);
                assert_eq!(
                    c.kind == SwatchKind::RadialGradient,
                    matches!(c.value, SwatchValue::Gradient(_)),
                    "{}",
                    c.id
                );
            }
            let least = if s.fits(ParticleType::Fog) || s.fits(ParticleType::Cloud) { 20 } else { 3 };
            assert!(s.variants.len() >= least, "{}: {}", s.id, s.variants.len());
            let mut used = BTreeSet::new();
            for v in &s.variants {
                assert!(!v.is_empty(), "{}", s.id);
                for shape in v {
                    assert!(shape.c < s.palette.swatches.len(), "{}", s.id);
                    used.insert(shape.c);
                    for contour in &shape.p {
                        assert!(contour.len() > 2 && contour[0].len() == 2, "{}", s.id);
                        assert!(contour.iter().all(|seg| seg.len() == 2 || seg.len() == 6), "{}", s.id);
                        assert!(contour.iter().flatten().all(|v| v.is_finite() && v.abs() < 1000.0), "{}", s.id);
                    }
                }
            }
            assert_eq!(used.len(), s.palette.swatches.len(), "{}: a colour nothing uses", s.id);
        }
        for ty in TYPES {
            for variant in variants(ty).iter().map(|v| Some(*v)).chain([None]) {
                let kind = Kind::new(ty, variant).unwrap();
                assert!(set(default_set(kind)).is_some_and(|s| s.fits(ty)), "{ty:?} {variant:?}");
            }
        }
    }
}
