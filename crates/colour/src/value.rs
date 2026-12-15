//! Swatch values and palette objects as JSON (03 §12.3), read with every rule of §12.3 and the bounds of SI-251. One
//! reader serves the commands that take values (`colour.swatch.create`, `colour.swatch.set`, `colour.palette.set`,
//! `colour.palette.create`) and the palette file (`colour.palette.import`), so a value means the same everywhere.
//!
//! Unknown members are ignored (03 §12.3 "Unknown fields are ignored on read"), so `colour.palette.get`'s answer
//! (with `type`, `rev`, `usageCount`, `thumbnail`) round-trips through `colour.palette.set` (03 §16.4).

use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use tt_model::entities::palette::{GradientStop, GradientValue, SolidValue, SwatchKind, SwatchValue, TextureValue};
use tt_model::value::Colour;

use crate::gradient;

/// Most stops in one gradient value (SI-251).
pub const MAX_STOPS: usize = 256;
/// Most swatches one call or one imported palette carries (SI-251; a palette may still grow one swatch at a time).
pub const MAX_SWATCHES: usize = 65_536;
/// Most styles one palette object carries (the same bound as swatches; SI-251).
pub const MAX_STYLES: usize = 1_024;
/// Most palettes in one import (SI-251).
pub const MAX_PALETTES: usize = 1_024;
/// Largest texture side in pixels (SI-251, ruling G-7: the final renderer's texture bound).
pub const MAX_TEXTURE_SIDE: u32 = 4_096;
/// Longest texture entry path or file path in a value.
pub const MAX_IMAGE_PATH: usize = 1_024;

/// A refused value: `colour.invalidValue` with where and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Invalid {
    /// JSON pointer of the offending member, relative to the caller's root.
    pub pointer: String,
    /// The rule broken (`kind`, `colour`, `stops`, `position`, `missingStyle`, `unknownStyle`, `bound`, `type`, …).
    pub rule: &'static str,
    /// A sentence for the error message.
    pub message: String,
    /// For a bound: `{limit, maximum, actual}`.
    pub bound: Option<(&'static str, u64, u64)>,
}

impl Invalid {
    fn new(pointer: &str, rule: &'static str, message: impl Into<String>) -> Self {
        Self { pointer: pointer.to_owned(), rule, message: message.into(), bound: None }
    }

    /// A bound broken.
    #[must_use]
    pub fn bound(pointer: &str, limit: &'static str, maximum: u64, actual: u64) -> Self {
        Self {
            pointer: pointer.to_owned(),
            rule: "bound",
            message: format!("{limit} is {actual}, more than the most allowed, {maximum}"),
            bound: Some((limit, maximum, actual)),
        }
    }

    /// The error details: `{pointer, rule}` plus `{limit, maximum, actual}` for a bound.
    #[must_use]
    pub fn details(&self) -> Value {
        let mut d = json!({ "pointer": self.pointer, "rule": self.rule });
        if let (Some((limit, maximum, actual)), Some(m)) = (self.bound, d.as_object_mut()) {
            m.insert("limit".into(), json!(limit));
            m.insert("maximum".into(), json!(maximum));
            m.insert("actual".into(), json!(actual));
        }
        d
    }
}

fn object<'a>(v: &'a Value, ptr: &str, what: &str) -> Result<&'a Map<String, Value>, Invalid> {
    v.as_object().ok_or_else(|| Invalid::new(ptr, "type", format!("{what} must be an object")))
}

/// Parses `#RRGGBB` / `#RRGGBBAA`.
///
/// # Errors
/// `colour` rule.
pub fn colour(v: &Value, ptr: &str) -> Result<Colour, Invalid> {
    v.as_str()
        .and_then(|s| Colour::parse(s).ok())
        .ok_or_else(|| Invalid::new(ptr, "colour", "a colour is written #RRGGBB or #RRGGBBAA"))
}

/// The swatch kind named by `v` (`solid`, `linearGradient`, `radialGradient`, `texture`).
///
/// # Errors
/// `kind` rule.
pub fn kind(v: &Value, ptr: &str) -> Result<SwatchKind, Invalid> {
    match v.as_str() {
        Some("solid") => Ok(SwatchKind::Solid),
        Some("linearGradient") => Ok(SwatchKind::LinearGradient),
        Some("radialGradient") => Ok(SwatchKind::RadialGradient),
        Some("texture") => Ok(SwatchKind::Texture),
        _ => Err(Invalid::new(ptr, "kind", "kind is solid, linearGradient, radialGradient or texture")),
    }
}

/// The JSON name of a kind.
#[must_use]
pub fn kind_name(k: SwatchKind) -> &'static str {
    match k {
        SwatchKind::Solid => "solid",
        SwatchKind::LinearGradient => "linearGradient",
        SwatchKind::RadialGradient => "radialGradient",
        SwatchKind::Texture => "texture",
    }
}

/// A stop list: 2 to [`MAX_STOPS`] stops, each `{position: 0–1, rgba}`, returned sorted (stably) by position.
///
/// # Errors
/// `stops`, `position`, `colour`, `bound` rules.
pub fn stops(v: &Value, ptr: &str) -> Result<Vec<GradientStop>, Invalid> {
    let list = v.as_array().ok_or_else(|| Invalid::new(ptr, "type", "stops must be a list"))?;
    if list.len() > MAX_STOPS {
        return Err(Invalid::bound(ptr, "stops", MAX_STOPS as u64, list.len() as u64));
    }
    if list.len() < 2 {
        return Err(Invalid::new(ptr, "stops", "a gradient has at least two stops"));
    }
    let mut out = Vec::with_capacity(list.len());
    for (i, s) in list.iter().enumerate() {
        let p = format!("{ptr}/{i}");
        let o = object(s, &p, "a stop")?;
        let position =
            o.get("position")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && (0.0..=1.0).contains(x))
                .ok_or_else(|| Invalid::new(&format!("{p}/position"), "position", "a stop's position is 0 to 1"))?;
        let rgba = colour(o.get("rgba").unwrap_or(&Value::Null), &format!("{p}/rgba"))?;
        // -0.0 is stored as 0.0 (ruling G-17 item 7): equal positions keep their given order in the stable sort.
        let position = if position == 0.0 { 0.0 } else { position };
        out.push(GradientStop { position, rgba });
    }
    gradient::sort(&mut out);
    Ok(out)
}

fn side(o: &Map<String, Value>, key: &'static str, ptr: &str) -> Result<Option<u32>, Invalid> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let p = format!("{ptr}/{key}");
            let n = v
                .as_u64()
                .filter(|n| *n >= 1)
                .ok_or_else(|| Invalid::new(&p, "type", format!("{key} is a whole number of pixels, at least 1")))?;
            if n > u64::from(MAX_TEXTURE_SIDE) {
                return Err(Invalid::bound(&p, key, u64::from(MAX_TEXTURE_SIDE), n));
            }
            Ok(Some(n as u32))
        }
    }
}

/// A value of the given kind (03 §12.3): solid `{rgba}`, gradient `{stops}`, texture `{image, tile?}` (tile on when
/// absent, 03 §5.2; `width`/`height` informative, bounded).
///
/// # Errors
/// `colour.invalidValue` rules: `kind` (the shape does not suit the kind), `colour`, `stops`, `position`, `image`,
/// `bound`.
pub fn value(kind: SwatchKind, v: &Value, ptr: &str) -> Result<SwatchValue, Invalid> {
    let o = object(v, ptr, "a value")?;
    match kind {
        SwatchKind::Solid => match o.get("rgba") {
            Some(c) => Ok(SwatchValue::Solid(SolidValue { rgba: colour(c, &format!("{ptr}/rgba"))? })),
            None => Err(Invalid::new(ptr, "kind", "a solid value is {rgba}")),
        },
        SwatchKind::LinearGradient | SwatchKind::RadialGradient => match o.get("stops") {
            Some(s) => Ok(SwatchValue::Gradient(GradientValue { stops: stops(s, &format!("{ptr}/stops"))? })),
            None => Err(Invalid::new(ptr, "kind", "a gradient value is {stops}")),
        },
        SwatchKind::Texture => {
            let Some(image) = o.get("image") else {
                return Err(Invalid::new(ptr, "kind", "a texture value is {image, tile}"));
            };
            let p = format!("{ptr}/image");
            let image = image
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| Invalid::new(&p, "image", "image is a non-empty path"))?;
            if image.len() > MAX_IMAGE_PATH {
                return Err(Invalid::bound(&p, "image", MAX_IMAGE_PATH as u64, image.len() as u64));
            }
            let tile = match o.get("tile") {
                None | Some(Value::Null) => true,
                Some(t) => {
                    t.as_bool().ok_or_else(|| Invalid::new(&format!("{ptr}/tile"), "type", "tile is true or false"))?
                }
            };
            Ok(SwatchValue::Texture(TextureValue {
                image: image.to_owned(),
                tile,
                width: side(o, "width", ptr)?,
                height: side(o, "height", ptr)?,
            }))
        }
    }
}

/// A §12.3 value as JSON (the stored form).
#[must_use]
pub fn value_json(v: &SwatchValue) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// One style of a palette object.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleIn {
    /// The id given, if any.
    pub id: Option<String>,
    /// The name.
    pub name: String,
}

/// One swatch of a palette object, its values read against its kind.
#[derive(Debug, Clone, PartialEq)]
pub struct SwatchIn {
    /// The colour id given (`colourId`, or `id`), if any.
    pub colour_id: Option<String>,
    /// The name (default `New N` is the caller's).
    pub name: Option<String>,
    /// The kind.
    pub kind: SwatchKind,
    /// The deformable flag, if given.
    pub deformable: Option<bool>,
    /// Values by style key (a style id, or for a palette object whose styles carry no ids, the style's name).
    pub values: IndexMap<String, SwatchValue>,
}

/// A palette object (03 §12.3) as read.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteIn {
    /// The id given, if any.
    pub id: Option<String>,
    /// The name given, if any.
    pub name: Option<String>,
    /// The styles in order (at least one).
    pub styles: Vec<StyleIn>,
    /// The swatches in order.
    pub swatches: Vec<SwatchIn>,
}

fn opt_string(o: &Map<String, Value>, key: &str, ptr: &str) -> Result<Option<String>, Invalid> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Invalid::new(&format!("{ptr}/{key}"), "type", format!("{key} is a string"))),
    }
}

/// A swatch object: `{colourId?, name?, kind, deformable?, values}` with every value read against `kind` and every
/// key one of `style_keys` (none missing when `complete`).
///
/// # Errors
/// As [`value`], plus `missingStyle` and `unknownStyle`.
pub fn swatch(v: &Value, ptr: &str, style_keys: &[String], complete: bool) -> Result<SwatchIn, Invalid> {
    let o = object(v, ptr, "a swatch")?;
    let colour_id = match opt_string(o, "colourId", ptr)? {
        Some(c) => Some(c),
        None => opt_string(o, "id", ptr)?,
    };
    let kind = kind(o.get("kind").unwrap_or(&Value::Null), &format!("{ptr}/kind"))?;
    let deformable = match o.get("deformable") {
        None | Some(Value::Null) => None,
        Some(d) => Some(
            d.as_bool()
                .ok_or_else(|| Invalid::new(&format!("{ptr}/deformable"), "type", "deformable is true or false"))?,
        ),
    };
    let vp = format!("{ptr}/values");
    let raw = object(o.get("values").unwrap_or(&Value::Null), &vp, "values")?;
    let mut values = IndexMap::new();
    for (k, val) in raw {
        let p = format!("{vp}/{}", tt_model::pointer::escape(k));
        if !style_keys.iter().any(|s| s == k) {
            return Err(Invalid::new(&p, "unknownStyle", format!("the palette has no style `{k}`")));
        }
        values.insert(k.clone(), value(kind, val, &p)?);
    }
    if complete && let Some(missing) = style_keys.iter().find(|s| !values.contains_key(*s)) {
        return Err(Invalid::new(&vp, "missingStyle", format!("values has no entry for the style `{missing}`")));
    }
    Ok(SwatchIn { colour_id, name: opt_string(o, "name", ptr)?, kind, deformable, values })
}

/// A palette object (03 §12.3): `{id?, name?, styles: [{id?, name}], swatches: [...]}`. Each swatch's `values` has
/// exactly one entry per style (03 §12.3 "MUST contain exactly one entry per style"), keyed by the style's id (or,
/// for a style without an id, its name).
///
/// # Errors
/// As [`swatch`], plus `styles` (none), `bound` (more than [`MAX_STYLES`] styles or [`MAX_SWATCHES`] swatches),
/// `duplicate` (two styles with one key, two swatches with one colour id).
pub fn palette(v: &Value, ptr: &str) -> Result<PaletteIn, Invalid> {
    let o = object(v, ptr, "a palette")?;
    let sp = format!("{ptr}/styles");
    let styles_raw = o
        .get("styles")
        .and_then(Value::as_array)
        .ok_or_else(|| Invalid::new(&sp, "styles", "a palette has a list of styles, at least one"))?;
    if styles_raw.len() > MAX_STYLES {
        return Err(Invalid::bound(&sp, "styles", MAX_STYLES as u64, styles_raw.len() as u64));
    }
    if styles_raw.is_empty() {
        return Err(Invalid::new(&sp, "styles", "a palette has at least one style"));
    }
    let mut styles = Vec::with_capacity(styles_raw.len());
    let mut keys: Vec<String> = Vec::with_capacity(styles_raw.len());
    for (i, s) in styles_raw.iter().enumerate() {
        let p = format!("{sp}/{i}");
        let so = object(s, &p, "a style")?;
        let id = opt_string(so, "id", &p)?;
        let name = opt_string(so, "name", &p)?
            .ok_or_else(|| Invalid::new(&format!("{p}/name"), "type", "a style has a name"))?;
        let key = id.clone().unwrap_or_else(|| name.clone());
        if keys.contains(&key) {
            return Err(Invalid::new(&p, "duplicate", format!("two styles have the key `{key}`")));
        }
        keys.push(key);
        styles.push(StyleIn { id, name });
    }
    let wp = format!("{ptr}/swatches");
    let swatches_raw = match o.get("swatches") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a.as_slice(),
        Some(_) => return Err(Invalid::new(&wp, "type", "swatches is a list")),
    };
    if swatches_raw.len() > MAX_SWATCHES {
        return Err(Invalid::bound(&wp, "swatches", MAX_SWATCHES as u64, swatches_raw.len() as u64));
    }
    let mut swatches = Vec::with_capacity(swatches_raw.len());
    let mut ids = std::collections::BTreeSet::new();
    for (i, s) in swatches_raw.iter().enumerate() {
        let p = format!("{wp}/{i}");
        let sw = swatch(s, &p, &keys, true)?;
        if let Some(c) = &sw.colour_id
            && !ids.insert(c.clone())
        {
            return Err(Invalid::new(&p, "duplicate", format!("two swatches have the colour id `{c}`")));
        }
        swatches.push(sw);
    }
    Ok(PaletteIn { id: opt_string(o, "id", ptr)?, name: opt_string(o, "name", ptr)?, styles, swatches })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_their_kind() {
        assert!(value(SwatchKind::Solid, &json!({ "rgba": "#102030" }), "").is_ok());
        assert_eq!(value(SwatchKind::Solid, &json!({ "stops": [] }), "").map_err(|e| e.rule), Err("kind"));
        let two = json!({ "stops": [{ "position": 1, "rgba": "#000000FF" }, { "position": 0, "rgba": "#FFFFFFFF" }] });
        let Ok(SwatchValue::Gradient(g)) = value(SwatchKind::LinearGradient, &two, "") else {
            unreachable!("a two-stop gradient is a gradient value")
        };
        assert_eq!(g.stops[0].position, 0.0);
        let one = json!({ "stops": [{ "position": 0, "rgba": "#000000FF" }] });
        assert_eq!(value(SwatchKind::RadialGradient, &one, "").map_err(|e| e.rule), Err("stops"));
        let out =
            json!({ "stops": [{ "position": 1.5, "rgba": "#000000FF" }, { "position": 0, "rgba": "#000000FF" }] });
        assert_eq!(value(SwatchKind::RadialGradient, &out, "").map_err(|e| e.pointer), Err("/stops/0/position".into()));
    }

    #[test]
    fn stops_are_bounded_at_256() {
        let at = |n: usize| json!({ "stops": (0..n).map(|_| json!({ "position": 0.5, "rgba": "#000000FF" })).collect::<Vec<_>>() });
        assert!(value(SwatchKind::LinearGradient, &at(MAX_STOPS), "").is_ok());
        let e = value(SwatchKind::LinearGradient, &at(MAX_STOPS + 1), "");
        assert_eq!(e.map_err(|e| e.bound), Err(Some(("stops", 256, 257))));
    }

    #[test]
    fn a_palette_needs_one_value_per_style_and_unique_ids() {
        let p = json!({ "styles": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }],
            "swatches": [{ "colourId": "c", "kind": "solid", "values": { "a": { "rgba": "#000000" } } }] });
        assert_eq!(palette(&p, "").map_err(|e| e.rule), Err("missingStyle"));
        let p = json!({ "styles": [{ "id": "a", "name": "A" }],
            "swatches": [{ "colourId": "c", "kind": "solid", "values": { "a": { "rgba": "#000000" } } },
                         { "colourId": "c", "kind": "solid", "values": { "a": { "rgba": "#000000" } } }] });
        assert_eq!(palette(&p, "").map_err(|e| e.rule), Err("duplicate"));
    }
}
