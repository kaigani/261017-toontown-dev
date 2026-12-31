//! Swatch commands and the colour reads (03 §2.4, §5, §6.3–§6.6, §7.5, §16.3; M7 C7.1a, design note 1 §3, §4.4,
//! §4.6): `colour.swatch.*`, `colour.current.get`, `colour.usage.list`, `colour.sceneStyles.get`,
//! `colour.autoColourUpdate.set` and the four change events of palettes, styles, swatches and scene styles.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_colour::value as cv;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::drawing::{Drawing, StrokeKind};
use tt_model::entities::palette::{GradientValue, Palette, SolidValue, SwatchKind, SwatchValue};
use tt_model::value::{COLOUR_PATTERN, Colour};
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, command};
use tt_vector::drawing as vd;

use super::colour_model::{
    self as m, colour_ref, editable, invalid_value, not_found, palette_or_current, scene_style, style_or_current,
};
use super::common::NoParams;
use super::draw::{err, op};
use crate::cx::Cx;

/// The kinds of 03 §1.4 as a parameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum KindParam {
    /// One colour per style.
    #[default]
    Solid,
    /// A linear gradient.
    LinearGradient,
    /// A radial gradient.
    RadialGradient,
    /// A bitmap texture.
    Texture,
}

impl KindParam {
    pub(crate) fn kind(self) -> SwatchKind {
        match self {
            Self::Solid => SwatchKind::Solid,
            Self::LinearGradient => SwatchKind::LinearGradient,
            Self::RadialGradient => SwatchKind::RadialGradient,
            Self::Texture => SwatchKind::Texture,
        }
    }
}

/// The JSON schema of a swatch value (03 §12.3): solid `{rgba}`, gradient `{stops}`, texture `{image, tile?}` (in a
/// command `image` is a file path to import, 03 §16.3; in a palette object an entry under `textures/`). The bounds the
/// schema does not state (256 stops, a texture's size) are checked by the value reader with `colour.invalidValue`.
pub(crate) fn value_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "description": "A swatch value (03 §12.3): {rgba}, {stops} or {image, tile}.",
        "oneOf": [
            { "type": "object", "required": ["rgba"],
              "properties": { "rgba": { "type": "string", "pattern": COLOUR_PATTERN } } },
            { "type": "object", "required": ["stops"],
              "properties": { "stops": { "type": "array", "minItems": 2, "maxItems": 100_000, "items": {
                  "type": "object", "required": ["position", "rgba"],
                  "properties": { "position": { "type": "number", "minimum": 0, "maximum": 1 },
                                  "rgba": { "type": "string", "pattern": COLOUR_PATTERN } } } } } },
            { "type": "object", "required": ["image"],
              "properties": { "image": { "type": "string", "minLength": 1, "maxLength": 1024 },
                              "tile": { "type": "boolean" },
                              "width": { "type": "integer", "minimum": 1 },
                              "height": { "type": "integer", "minimum": 1 } } }
        ]
    })
}

/// The JSON schema of a swatch value given as an argument (`value`; ruling G-18 item 2). Spec A declares it only as an
/// object, so its contents are judged by the one value reader of design note 1 §5 and answer `colour.invalidValue`:
/// the schema describes the form and refuses nothing inside it.
pub(crate) fn value_arg_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "description": "A swatch value (03 §12.3): {rgba}, {stops: [{position, rgba}]} (2 to 256 stops, positions 0 to 1) \
                        or {image, tile?}. Its contents are checked by the value reader (colour.invalidValue)."
    })
}

/// The JSON schema of `values` given as an argument: a value per style, its contents judged as [`value_arg_schema`]'s.
pub(crate) fn values_arg_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "description": "A value per style id (03 §16.3 SwatchSpec `values`), each a swatch value (03 §12.3). Its \
                        contents are checked by the value reader (colour.invalidValue)."
    })
}

/// The JSON schema of `values`: a value per style id.
pub(crate) fn values_schema(g: &mut SchemaGenerator) -> Schema {
    let v = value_schema(g);
    json_schema!({
        "type": "object",
        "description": "A value per style id (03 §16.3 SwatchSpec `values`). Every key names a style of the palette, so \
                        there are at most as many as its styles (1,024).",
        "additionalProperties": v
    })
}

/// The same as an argument, optional.
fn opt_value_schema(g: &mut SchemaGenerator) -> Schema {
    value_arg_schema(g)
}

/// The JSON schema of a swatch object (03 §12.3), as `colour.palette.get` answers it.
pub(crate) fn swatch_schema(g: &mut SchemaGenerator) -> Schema {
    let values = values_schema(g);
    json_schema!({
        "type": "object",
        "required": ["colourId", "name", "kind", "deformable", "values"],
        "properties": {
            "colourId": { "type": "string" },
            "name": { "type": "string" },
            "kind": { "enum": ["solid", "linearGradient", "radialGradient", "texture"] },
            "deformable": { "type": "boolean" },
            "values": values
        }
    })
}

fn opt_swatch_schema(g: &mut SchemaGenerator) -> Schema {
    let s = swatch_schema(g);
    json_schema!({ "anyOf": [s, { "type": "null" }] })
}

// ----- reading values -----------------------------------------------------------------------------------------------

/// A value read for `kind` from a command parameter: for a texture, `image` is a file path imported into the project
/// (03 §16.3), unless it already names a texture entry of the project (a value copied from `colour.swatch.get`).
///
/// # Errors
/// `colour.invalidValue`, and texture intake's refusals.
pub(crate) fn command_value(
    cx: &mut Cx,
    kind: SwatchKind,
    v: &Value,
    pointer: &str,
) -> Result<SwatchValue, CommandError> {
    let mut val = cv::value(kind, v, "").map_err(|e| invalid_value(&e, pointer))?;
    if let SwatchValue::Texture(t) = &mut val
        && !super::colour_texture::is_project_texture(cx, &t.image)
    {
        let path = t.image.clone();
        let (entry, w, h) = super::colour_texture::intake(cx, &path, &format!("{pointer}/image"))?;
        t.image = entry;
        t.width = Some(w);
        t.height = Some(h);
    }
    Ok(val)
}

fn kind_param(k: SwatchKind) -> KindParam {
    match k {
        SwatchKind::Solid => KindParam::Solid,
        SwatchKind::LinearGradient => KindParam::LinearGradient,
        SwatchKind::RadialGradient => KindParam::RadialGradient,
        SwatchKind::Texture => KindParam::Texture,
    }
}

fn size_of(v: &SwatchValue) -> (Option<u32>, Option<u32>) {
    match v {
        SwatchValue::Texture(t) => (t.width, t.height),
        _ => (None, None),
    }
}

fn index_u32(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// The scene a `sceneId` parameter names, else the current one.
pub(crate) fn scene_param(cx: &Cx, given: Option<&str>, pointer: &str) -> Result<Option<Id>, CommandError> {
    match given {
        Some(s) => {
            let key = cx.resolve_as(s, ObjectType::Scene).map_err(|_| not_found("scene", s, pointer))?;
            Ok(Some(Id::parse(&key)?))
        }
        None => Ok(crate::camera_view::shown_scene(cx.app(), cx.document()?)),
    }
}

/// Sets the current palette and colour (03 §2.4) and emits `colour.current.changed` when they change.
pub(crate) fn set_current(cx: &mut Cx, palette: &Id, colour: Option<(&Id, usize)>) {
    let before = (cx.app().colour.clone(), cx.app().palette.clone());
    {
        let app = cx.app_mut();
        app.palette = Some(palette.clone());
        if let Some((c, i)) = colour {
            app.colour = Some((c.clone(), palette.clone()));
            app.colour_index = i;
        } else {
            app.colour = None;
        }
    }
    if (cx.app().colour.clone(), cx.app().palette.clone()) != before {
        let payload = current_changed_payload(cx.app());
        cx.emit("colour.current.changed", payload);
    }
}

// ----- colour.swatch.list -------------------------------------------------------------------------------------------

/// `colour.swatch.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SwatchListParams {
    /// The palette (default: current).
    #[serde(default)]
    palette_id: Option<String>,
    /// The style (default: the scene's).
    #[serde(default)]
    style_id: Option<String>,
    /// The scene whose style is used (default: current).
    #[serde(default)]
    scene_id: Option<String>,
    /// Only swatches of this kind.
    #[serde(default)]
    kind: Option<KindParam>,
    /// Count each swatch's uses.
    #[serde(default)]
    include_usage: bool,
}

/// One listed swatch.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListedSwatch {
    /// Colour id.
    colour_id: String,
    /// Name.
    name: String,
    /// Kind.
    kind: KindParam,
    /// Index in the palette.
    index: u32,
    /// Deformable flag.
    deformable: bool,
    /// Value in the style (03 §12.3); a texture's carries `width` and `height`.
    #[schemars(schema_with = "value_schema")]
    value: Value,
    /// Uses (with `includeUsage`).
    #[serde(skip_serializing_if = "Option::is_none")]
    usage_count: Option<u64>,
}

/// `colour.swatch.list` result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwatchListResult {
    /// The palette.
    palette_id: String,
    /// The style the values are of.
    style_id: String,
    /// The swatches in palette order.
    swatches: Vec<ListedSwatch>,
}

#[command(
    id = "colour.swatch.list",
    kind = query,
    label = "List swatches",
    scopes = [read],
    needs_project,
    example(title = "The current palette's swatches", params = "{}"),
    example(title = "The Main palette's linear gradients in its Night style", params = r#"{"paletteId": "palette:\"Main\"", "styleId": "palette:\"Main\"/style:\"Night\"", "kind": "linearGradient"}"#),
    gui = "Colour panel: the swatch list (M7 C7.1)",
)]
pub(crate) fn colour_swatch_list(cx: &mut Cx, p: SwatchListParams) -> Result<SwatchListResult, CommandError> {
    let pid = palette_or_current(cx, p.palette_id.as_deref(), "/paletteId")?;
    let scene = scene_param(cx, p.scene_id.as_deref(), "/sceneId")?;
    let doc = cx.document()?.clone();
    let pal = doc.palette(&pid).ok_or_else(|| not_found("palette", pid.as_str(), "/paletteId"))?;
    let style = match &p.style_id {
        Some(s) => m::style_ref(cx, pal, s, "/styleId")?,
        None => scene_style(&doc, scene.as_ref(), pal).ok_or_else(|| not_found("style", "@scene", "/styleId"))?,
    };
    let usage = if p.include_usage { Some(usage_counts(cx, &doc)?) } else { None };
    let mut swatches = Vec::new();
    for (i, s) in pal.swatches().iter().enumerate() {
        if p.kind.is_some_and(|k| k.kind() != *s.kind()) {
            continue;
        }
        swatches.push(ListedSwatch {
            colour_id: s.colour_id().as_str().to_owned(),
            name: s.name().clone(),
            kind: kind_param(*s.kind()),
            index: index_u32(i),
            deformable: *s.deformable(),
            value: s.values().get(&style).map_or(Value::Null, cv::value_json),
            usage_count: usage.as_ref().map(|u| u.get(s.colour_id().as_str()).copied().unwrap_or(0)),
        });
    }
    Ok(SwatchListResult { palette_id: pid.as_str().to_owned(), style_id: style.as_str().to_owned(), swatches })
}

// ----- colour.swatch.get --------------------------------------------------------------------------------------------

/// `colour.swatch.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SwatchGetParams {
    /// The colour.
    colour_id: String,
    /// The scene whose style resolves the value (default: current).
    #[serde(default)]
    scene_id: Option<String>,
    /// Add a PNG thumbnail.
    #[serde(default)]
    thumbnail: bool,
    /// Thumbnail side in pixels.
    #[serde(default = "sixty_four")]
    #[schemars(range(min = 8, max = 512))]
    thumbnail_size: u32,
}

fn sixty_four() -> u32 {
    64
}

/// `colour.swatch.get` result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwatchGetResult {
    /// The palette.
    palette_id: String,
    /// Index in the palette.
    index: u32,
    /// The swatch with every style (03 §12.3).
    #[schemars(schema_with = "swatch_schema")]
    swatch: Value,
    /// The value for the scene's style.
    #[schemars(schema_with = "value_schema")]
    resolved: Value,
    /// Texture width.
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<u32>,
    /// Texture height.
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<u32>,
    /// Base64 PNG of the resolved value over the checker (with `thumbnail`).
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail: Option<String>,
}

#[command(
    id = "colour.swatch.get",
    kind = query,
    label = "Get a swatch",
    scopes = [read],
    needs_project,
    example(title = "The Sky swatch with a thumbnail", params = r#"{"colourId": "palette:\"Main\"/swatch:\"Sky\"", "thumbnail": true, "thumbnailSize": 32}"#),
    gui = "Colour panel: the colour editor and the texture properties (M7 C7.1)",
)]
pub(crate) fn colour_swatch_get(cx: &mut Cx, p: SwatchGetParams) -> Result<SwatchGetResult, CommandError> {
    if p.thumbnail {
        return cx.read_off(move |cx| swatch_object(cx, &p));
    }
    swatch_object(cx, &p)
}

/// The swatch, with its picture when the call asks.
fn swatch_object(cx: &mut Cx, p: &SwatchGetParams) -> Result<SwatchGetResult, CommandError> {
    if !(8..=512).contains(&p.thumbnail_size) {
        return Err(m::bad(
            "/thumbnailSize",
            format!("thumbnailSize {} is outside 8 to 512", p.thumbnail_size),
            json!({ "minimum": 8, "maximum": 512 }),
        ));
    }
    let (pid, index, colour) = colour_ref(cx, &p.colour_id, "/colourId")?;
    let scene = scene_param(cx, p.scene_id.as_deref(), "/sceneId")?;
    let doc = cx.document()?.clone();
    let pal = doc.palette(&pid).ok_or_else(|| not_found("palette", pid.as_str(), "/colourId"))?;
    let sw = pal.swatches().get(index).ok_or_else(|| not_found("colour", colour.as_str(), "/colourId"))?;
    let style = scene_style(&doc, scene.as_ref(), pal).ok_or_else(|| not_found("style", "@scene", "/sceneId"))?;
    let resolved = sw.values().get(&style).cloned();
    let (width, height) = resolved.as_ref().map_or((None, None), size_of);
    let thumbnail = match (&resolved, p.thumbnail) {
        (Some(v), true) => Some(super::colour_texture::thumbnail(cx, *sw.kind(), v, p.thumbnail_size)?),
        _ => None,
    };
    Ok(SwatchGetResult {
        palette_id: pid.as_str().to_owned(),
        index: index_u32(index),
        swatch: m::swatch_json(sw),
        resolved: resolved.as_ref().map_or(Value::Null, cv::value_json),
        width,
        height,
        thumbnail,
    })
}

// ----- colour.swatch.create -----------------------------------------------------------------------------------------

/// `colour.swatch.create` parameters (03 §16.3 SwatchSpec plus placement).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SwatchCreateParams {
    /// The palette (default: current).
    #[serde(default)]
    palette_id: Option<String>,
    /// Name (default `New N`, or `Texture` for a texture).
    #[serde(default)]
    name: Option<String>,
    /// Kind.
    #[serde(default)]
    kind: KindParam,
    /// One value for every style.
    #[serde(default)]
    #[schemars(schema_with = "opt_value_schema")]
    value: Option<Value>,
    /// A value per style id.
    #[serde(default)]
    #[schemars(schema_with = "values_arg_schema")]
    values: Option<Map<String, Value>>,
    /// Copy kind, values and the deformable flag from this colour.
    #[serde(default)]
    copy_from: Option<String>,
    /// Gradient or texture follows bone deformation.
    #[serde(default)]
    deformable: Option<bool>,
    /// Index in the palette (default: after the current swatch, else at the end).
    #[serde(default)]
    index: Option<u32>,
    /// Make it the current colour.
    #[serde(default = "yes")]
    make_current: bool,
}

fn yes() -> bool {
    true
}

/// `{colourId, paletteId, index}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwatchCreated {
    /// The new colour id.
    colour_id: String,
    /// Its palette.
    palette_id: String,
    /// Its index.
    index: u32,
}

/// Values per style id from a `values` parameter: every key a style of the palette, every style given.
///
/// # Errors
/// `colour.invalidValue`.
pub(crate) fn values_param(
    cx: &mut Cx,
    pal: &Palette,
    kind: SwatchKind,
    vals: &Map<String, Value>,
    complete: bool,
) -> Result<IndexMap<Id, SwatchValue>, CommandError> {
    let styles: Vec<Id> = pal.styles().iter().map(|s| s.id().clone()).collect();
    let mut out = IndexMap::new();
    for (k, v) in vals {
        let ptr = format!("/values/{}", tt_model::pointer::escape(k));
        let st = styles.iter().find(|s| s.as_str() == k).cloned().or_else(|| {
            cx.resolve_as(k, ObjectType::PaletteStyle)
                .ok()
                .and_then(|r| styles.iter().find(|s| s.as_str() == r).cloned())
        });
        let Some(st) = st else {
            return Err(err(
                "colour.invalidValue",
                format!("the palette has no style `{k}`"),
                json!({ "pointer": ptr, "rule": "unknownStyle" }),
            ));
        };
        let value = command_value(cx, kind, v, &ptr)?;
        out.insert(st, value);
    }
    if complete && let Some(missing) = styles.iter().find(|s| !out.contains_key(*s)) {
        return Err(err(
            "colour.invalidValue",
            format!("values has no entry for the style `{}`", missing.as_str()),
            json!({ "pointer": "/values", "rule": "missingStyle", "styleId": missing.as_str() }),
        ));
    }
    out.sort_by_cached_key(|k, _| styles.iter().position(|s| s == k).unwrap_or(usize::MAX));
    Ok(out)
}

/// 03 §5.1 item 2: the current swatch's value in the current scene's style, as the new kind asks; black when there is
/// none. A texture has no default: it needs an image.
fn default_value(cx: &Cx, kind: SwatchKind) -> Result<SwatchValue, CommandError> {
    let doc = cx.document()?;
    let (cur_pal, cur) = crate::app::current_colour_of(cx.app(), doc);
    let base = cur_pal
        .as_ref()
        .and_then(|p| doc.palette(p))
        .zip(cur)
        .and_then(|(pal, (_, i))| {
            let st = m::shown_style(cx, pal).ok()??;
            pal.swatches().get(i).and_then(|s| s.values().get(&st).cloned())
        })
        .map_or(Colour::BLACK, |v| match v {
            SwatchValue::Solid(s) => s.rgba,
            SwatchValue::Gradient(g) => tt_colour::gradient::to_solid(&g.stops),
            SwatchValue::Texture(_) => Colour::BLACK,
        });
    match kind {
        SwatchKind::Solid => Ok(SwatchValue::Solid(SolidValue { rgba: base })),
        SwatchKind::LinearGradient | SwatchKind::RadialGradient => {
            Ok(SwatchValue::Gradient(GradientValue { stops: tt_colour::gradient::from_solid(base) }))
        }
        SwatchKind::Texture => Err(err(
            "colour.invalidValue",
            "a texture swatch needs an image: give value.image (a file path)",
            json!({ "pointer": "/value", "rule": "image" }),
        )),
    }
}

/// A new swatch's JSON object (03 §12.3).
pub(crate) fn new_swatch_json(
    id: &Id,
    name: &str,
    kind: SwatchKind,
    deformable: bool,
    values: &IndexMap<Id, SwatchValue>,
) -> Value {
    let vals: Map<String, Value> = values.iter().map(|(k, v)| (k.as_str().to_owned(), cv::value_json(v))).collect();
    json!({
        "colourId": id.as_str(), "type": "swatch", "rev": 0, "name": name, "kind": cv::kind_name(kind),
        "deformable": deformable, "values": vals,
    })
}

#[command(
    id = "colour.swatch.create",
    precheck = crate::prechecks::colour_palette_or_current_target,
    kind = action,
    label = "Add Colour",
    scopes = [edit],
    undo = "Add Colour",
    needs_project,
    example(title = "Add an orange swatch to the current palette", params = r##"{"name": "Orange", "value": {"rgba": "#FF8000FF"}}"##),
    example(title = "Add a two-stop linear gradient to Main", params = r##"{"paletteId": "palette:\"Main\"", "kind": "linearGradient", "value": {"stops": [{"position": 0, "rgba": "#000000FF"}, {"position": 1, "rgba": "#FFFFFFFF"}]}, "makeCurrent": false}"##),
    gui = "Colour panel: Add Colour and Add Texture (M7 C7.1)",
)]
pub(crate) fn colour_swatch_create(cx: &mut Cx, p: SwatchCreateParams) -> Result<SwatchCreated, CommandError> {
    let pid = palette_or_current(cx, p.palette_id.as_deref(), "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    if pal.swatches().len() >= cv::MAX_SWATCHES {
        let e =
            tt_colour::value::Invalid::bound("", "swatches", cv::MAX_SWATCHES as u64, pal.swatches().len() as u64 + 1);
        return Err(invalid_value(&e, "/paletteId"));
    }
    let (kind, values, deformable) = if let Some(src) = &p.copy_from {
        let (sp, si, _) = colour_ref(cx, src, "/copyFrom")?;
        let spal = doc.palette(&sp).ok_or_else(|| not_found("colour", src, "/copyFrom"))?;
        let s = spal.swatches().get(si).ok_or_else(|| not_found("colour", src, "/copyFrom"))?;
        let mut values = IndexMap::new();
        // By style id when the palettes share it; else the source's value at the same style position; else its first.
        for (i, st) in pal.styles().iter().enumerate() {
            let v = s
                .values()
                .get(st.id())
                .or_else(|| spal.styles().get(i).and_then(|x| s.values().get(x.id())))
                .or_else(|| s.values().values().next())
                .cloned()
                .ok_or_else(|| not_found("colour", src, "/copyFrom"))?;
            values.insert(st.id().clone(), v);
        }
        (*s.kind(), values, p.deformable.unwrap_or(*s.deformable()))
    } else {
        let kind = p.kind.kind();
        let values = match (&p.values, &p.value) {
            (Some(vals), None) => values_param(cx, pal, kind, vals, true)?,
            (Some(_), Some(_)) => {
                return Err(m::bad("/values", "give value or values, not both", json!({})));
            }
            (None, given) => {
                let one = match given {
                    Some(v) => command_value(cx, kind, v, "/value")?,
                    None => default_value(cx, kind)?,
                };
                pal.styles().iter().map(|s| (s.id().clone(), one.clone())).collect()
            }
        };
        (kind, values, p.deformable.unwrap_or(false))
    };
    let name = match &p.name {
        Some(n) => m::name(n, ObjectType::Swatch, "/name")?,
        None if kind == SwatchKind::Texture => "Texture".to_owned(),
        None => m::numbered(pal.swatches().iter().map(|s| s.name().as_str()), "New"),
    };
    let n = pal.swatches().len();
    let index = match p.index {
        Some(i) => {
            let i = usize::try_from(i).unwrap_or(usize::MAX);
            if i > n {
                return Err(m::bad(
                    "/index",
                    format!("index {i} is past the end of the palette ({n} swatches)"),
                    json!({ "length": n }),
                ));
            }
            i
        }
        None => match crate::app::current_colour_of(cx.app(), &doc) {
            (Some(cp), Some((_, ci))) if cp == pid => ci + 1,
            _ => n,
        },
    };
    let id = m::new_id(cx, ObjectType::Swatch)?;
    cx.patch_entries(vec![(
        EntryKey::Palette(pid.clone()),
        vec![op("add", &format!("/swatches/{index}"), Some(new_swatch_json(&id, &name, kind, deformable, &values)))],
    )])?;
    cx.set_label(if kind == SwatchKind::Texture { "Add Texture" } else { "Add Colour" });
    m::swatch_changed(cx, &pid, &id, None, "created");
    if p.make_current {
        set_current(cx, &pid, Some((&id, index)));
    }
    Ok(SwatchCreated {
        colour_id: id.as_str().to_owned(),
        palette_id: pid.as_str().to_owned(),
        index: index_u32(index),
    })
}

// ----- colour.swatch.set --------------------------------------------------------------------------------------------

/// `colour.swatch.set` parameters (03 §16.3).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SwatchSetParams {
    /// The colour.
    colour_id: String,
    /// The style to edit, or `"all"` (default: the current scene's style).
    #[serde(default)]
    style_id: Option<String>,
    /// New name (every style).
    #[serde(default)]
    name: Option<String>,
    /// New kind (every style): solid and the two gradients convert into each other; a texture never converts.
    #[serde(default)]
    kind: Option<KindParam>,
    /// Solid colour of the target style(s).
    #[serde(default)]
    rgba: Option<Colour>,
    /// Gradient stops of the target style(s).
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    stops: Option<Vec<Value>>,
    /// Texture image of the target style(s): a file path to import.
    #[serde(default)]
    #[schemars(length(min = 1, max = 4096))]
    image: Option<String>,
    /// Texture tile flag of the target style(s).
    #[serde(default)]
    tile: Option<bool>,
    /// Deformable flag (every style).
    #[serde(default)]
    deformable: Option<bool>,
    /// A value per style id.
    #[serde(default)]
    #[schemars(schema_with = "values_arg_schema")]
    values: Option<Map<String, Value>>,
}

/// `{swatch}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SwatchSetResult {
    /// The swatch after the edit (03 §12.3).
    #[schemars(schema_with = "swatch_schema")]
    swatch: Value,
}

fn kind_change_refused(pointer: &str) -> CommandError {
    err(
        "colour.kindChangeNotAllowed",
        "a texture swatch stays a texture and a colour swatch cannot become one; create a new swatch instead",
        json!({ "pointer": pointer }),
    )
}

/// Converts a value to another colour kind (03 §6.4): solid → gradient keeps the colour at both ends, gradient →
/// solid keeps the colour at the middle, linear ↔ radial keeps the stops.
fn convert(v: &SwatchValue, to: SwatchKind) -> SwatchValue {
    match (v, to) {
        (SwatchValue::Solid(s), SwatchKind::LinearGradient | SwatchKind::RadialGradient) => {
            SwatchValue::Gradient(GradientValue { stops: tt_colour::gradient::from_solid(s.rgba) })
        }
        (SwatchValue::Gradient(g), SwatchKind::Solid) => {
            SwatchValue::Solid(SolidValue { rgba: tt_colour::gradient::to_solid(&g.stops) })
        }
        _ => v.clone(),
    }
}

#[command(
    id = "colour.swatch.set",
    precheck = crate::prechecks::colour_colour_target,
    kind = action,
    label = "Edit Colour",
    scopes = [edit],
    undo = "Edit Colour",
    needs_project,
    example(title = "Make Skin lighter in the current style", params = r##"{"colourId": "palette:\"Main\"/swatch:\"Skin\"", "rgba": "#FFE0C8FF"}"##),
    example(title = "Turn Ink into a radial gradient in every style", params = r#"{"colourId": "palette:\"Main\"/swatch:\"Ink\"", "kind": "radialGradient", "styleId": "all"}"#),
    gui = "Colour panel: the colour editor, the texture properties and the swatch's Deformable toggle (M7 C7.1)",
)]
pub(crate) fn colour_swatch_set(cx: &mut Cx, p: SwatchSetParams) -> Result<SwatchSetResult, CommandError> {
    let (pid, index, colour) = colour_ref(cx, &p.colour_id, "/colourId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/colourId")?;
    let sw = pal.swatches().get(index).cloned().ok_or_else(|| not_found("colour", &p.colour_id, "/colourId"))?;
    let old_kind = *sw.kind();
    let texture = old_kind == SwatchKind::Texture;
    let targets: Vec<Id> = match p.style_id.as_deref() {
        Some("all") => pal.styles().iter().map(|s| s.id().clone()).collect(),
        given => vec![style_or_current(cx, pal, given, "/styleId")?],
    };
    let mut values = sw.values().clone();
    let mut kind = old_kind;
    if let Some(k) = p.kind {
        let to = k.kind();
        if (to == SwatchKind::Texture) != texture {
            return Err(kind_change_refused("/kind"));
        }
        if to != old_kind {
            for v in values.values_mut() {
                *v = convert(v, to);
            }
            kind = to;
        }
    }
    if texture && (p.rgba.is_some() || p.stops.is_some()) {
        return Err(kind_change_refused(if p.rgba.is_some() { "/rgba" } else { "/stops" }));
    }
    if !texture && (p.image.is_some() || p.tile.is_some()) {
        return Err(kind_change_refused(if p.image.is_some() { "/image" } else { "/tile" }));
    }
    if let Some(c) = p.rgba {
        if kind != SwatchKind::Solid {
            return Err(err(
                "colour.invalidValue",
                "rgba sets a solid colour; this swatch is a gradient (give stops)",
                json!({ "pointer": "/rgba", "rule": "kind" }),
            ));
        }
        for st in &targets {
            values.insert(st.clone(), SwatchValue::Solid(SolidValue { rgba: c }));
        }
    }
    if let Some(stops) = &p.stops {
        if kind == SwatchKind::Solid {
            return Err(err(
                "colour.invalidValue",
                "stops set a gradient; this swatch is solid (give rgba, or kind with stops)",
                json!({ "pointer": "/stops", "rule": "kind" }),
            ));
        }
        // The bound before the list is copied (ruling G-17 item 11).
        if stops.len() > cv::MAX_STOPS {
            let e = tt_colour::value::Invalid::bound("", "stops", cv::MAX_STOPS as u64, stops.len() as u64);
            return Err(invalid_value(&e, "/stops"));
        }
        let s = cv::stops(&Value::Array(stops.clone()), "").map_err(|e| invalid_value(&e, "/stops"))?;
        for st in &targets {
            values.insert(st.clone(), SwatchValue::Gradient(GradientValue { stops: s.clone() }));
        }
    }
    if let Some(image) = &p.image {
        let (entry, w, h) = if super::colour_texture::is_project_texture(cx, image) {
            let (w, h) = values
                .values()
                .find_map(|v| match v {
                    SwatchValue::Texture(t) if t.image == *image => Some((t.width.unwrap_or(1), t.height.unwrap_or(1))),
                    _ => None,
                })
                .unwrap_or((1, 1));
            (image.clone(), w, h)
        } else {
            super::colour_texture::intake(cx, image, "/image")?
        };
        for st in &targets {
            if let Some(SwatchValue::Texture(t)) = values.get_mut(st) {
                t.image.clone_from(&entry);
                t.width = Some(w);
                t.height = Some(h);
            }
        }
    }
    if let Some(tile) = p.tile {
        for st in &targets {
            if let Some(SwatchValue::Texture(t)) = values.get_mut(st) {
                t.tile = tile;
            }
        }
    }
    if let Some(vals) = &p.values {
        for (k, v) in values_param(cx, pal, kind, vals, false)? {
            values.insert(k, v);
        }
    }
    let name = match &p.name {
        Some(n) => m::name(n, ObjectType::Swatch, "/name")?,
        None => sw.name().clone(),
    };
    let deformable = p.deformable.unwrap_or(*sw.deformable());
    let values_changed = values != *sw.values();
    let changed = values_changed || kind != old_kind || name != *sw.name() || deformable != *sw.deformable();
    let mut sj = m::swatch_json(&sw);
    if let Some(o) = sj.as_object_mut() {
        o.insert("name".into(), json!(name));
        o.insert("kind".into(), json!(cv::kind_name(kind)));
        o.insert("deformable".into(), json!(deformable));
        let vals: Map<String, Value> = values.iter().map(|(k, v)| (k.as_str().to_owned(), cv::value_json(v))).collect();
        o.insert("values".into(), Value::Object(vals));
    }
    if changed {
        cx.patch_entries(vec![(
            EntryKey::Palette(pid.clone()),
            vec![op("replace", &format!("/swatches/{index}"), Some(sj.clone()))],
        )])?;
        // One session of the colour editor is one step (03 §5.3).
        if let Some(run) = super::colour_ui::editor_run(cx, &colour) {
            cx.set_run(run);
        }
        // 03 §15.2: the deformable flag alone is its own step; a texture swatch's edit is "Edit Texture".
        let only_flag = !values_changed && kind == old_kind && name == *sw.name();
        cx.set_label(if only_flag {
            "Change Deformable Attribute"
        } else if texture {
            "Edit Texture"
        } else {
            "Edit Colour"
        });
        let changed_styles: Vec<Id> =
            values.iter().filter(|(k, v)| sw.values().get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
        let one = match changed_styles.as_slice() {
            [s] if kind == old_kind && name == *sw.name() => Some(s.clone()),
            _ => None,
        };
        m::swatch_changed(cx, &pid, &colour, one.as_ref(), "edited");
    }
    Ok(SwatchSetResult { swatch: sj })
}

// ----- colour.swatch.delete -----------------------------------------------------------------------------------------

/// `colour.swatch.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SwatchDeleteParams {
    /// The colour.
    colour_id: String,
    /// Recolour every use to this colour in the same step (03 §5.4, §9.3).
    #[serde(default)]
    replace_with: Option<String>,
}

/// `{orphanedReferences, replaced}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwatchDeleted {
    /// Uses left referring to the deleted colour (drawn from their recovery copy, else grey).
    orphaned_references: u64,
    /// Uses recoloured to `replaceWith`.
    replaced: u64,
}

#[command(
    id = "colour.swatch.delete",
    precheck = crate::prechecks::colour_colour_target,
    kind = action,
    label = "Remove Colour",
    scopes = [edit],
    undo = "Remove Colour",
    needs_project,
    example(title = "Delete the Glow swatch", params = r#"{"colourId": "palette:\"Main\"/swatch:\"Glow\""}"#),
    example(title = "Delete Ink, recolouring its uses to Skin", params = r#"{"colourId": "palette:\"Main\"/swatch:\"Ink\"", "replaceWith": "palette:\"Main\"/swatch:\"Skin\""}"#),
    gui = "Colour panel: Delete Colour (M7 C7.1)",
)]
pub(crate) fn colour_swatch_delete(cx: &mut Cx, p: SwatchDeleteParams) -> Result<SwatchDeleted, CommandError> {
    let (pid, index, colour) = colour_ref(cx, &p.colour_id, "/colourId")?;
    editable(cx.document()?, &pid, "/colourId")?;
    let before = usage_counts(cx, &cx.document()?.clone())?.get(colour.as_str()).copied().unwrap_or(0);
    let mut replaced = 0u64;
    if let Some(r) = &p.replace_with {
        let (_, _, to) = colour_ref(cx, r, "/replaceWith")?;
        if to == colour {
            return Err(m::bad("/replaceWith", "a colour cannot replace itself", json!({})));
        }
        let params = super::colour_edit::RecolourParams::replace(colour.as_str(), to.as_str());
        // What the recolour skipped is reported in its own form (ruling G-17 item 5, finding SA-06): spec A's result
        // has no member for it, so as warnings `colour.recolourSkipped` naming the locked drawings and the protected
        // colours (SI-264; the M7 list of spec A additions).
        let (locked, protected) = match super::colour_edit::colour_recolour_apply(cx, params) {
            // A protected colour keeps its uses (SI-061): they stay orphaned, and the swatch is still deleted.
            Err(e) if e.code == "colour.protected" => (Vec::new(), vec![colour.as_str().to_owned()]),
            other => {
                let r = other?;
                (r.skipped_locked, r.skipped_protected)
            }
        };
        if !locked.is_empty() {
            cx.warn(
                "colour.recolourSkipped",
                format!("{} locked drawing(s) keep their uses of the deleted colour (orphaned)", locked.len()),
                locked,
            );
        }
        if !protected.is_empty() {
            cx.warn(
                "colour.recolourSkipped",
                "a protected colour keeps its uses (SI-061); they stay orphaned".to_owned(),
                protected,
            );
        }
        // What recolouring left (locked drawings, SI-061 protection) stays orphaned.
        let after = usage_counts(cx, &cx.document()?.clone())?.get(colour.as_str()).copied().unwrap_or(0);
        replaced = before.saturating_sub(after);
    }
    let orphaned = before.saturating_sub(replaced);
    cx.patch_entries(vec![(EntryKey::Palette(pid.clone()), vec![op("remove", &format!("/swatches/{index}"), None)])])?;
    cx.set_label("Remove Colour");
    m::swatch_changed(cx, &pid, &colour, None, "deleted");
    Ok(SwatchDeleted { orphaned_references: orphaned, replaced })
}

// ----- colour.swatch.move -------------------------------------------------------------------------------------------

/// `colour.swatch.move` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SwatchMoveParams {
    /// The colour.
    colour_id: String,
    /// The new index, 0-based, within the palette.
    index: u32,
}

/// `{colourId, index}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwatchMoved {
    /// The colour.
    colour_id: String,
    /// Its index.
    index: u32,
}

#[command(
    id = "colour.swatch.move",
    precheck = crate::prechecks::colour_colour_target,
    kind = action,
    label = "Move Colour",
    scopes = [edit],
    undo = "Move Colour",
    needs_project,
    example(title = "Move Ink to the front of Main", params = r#"{"colourId": "palette:\"Main\"/swatch:\"Ink\"", "index": 0}"#),
    gui = "Colour panel: drag a swatch within the list (M7 C7.1)",
)]
pub(crate) fn colour_swatch_move(cx: &mut Cx, p: SwatchMoveParams) -> Result<SwatchMoved, CommandError> {
    let (pid, index, colour) = colour_ref(cx, &p.colour_id, "/colourId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/colourId")?;
    let n = pal.swatches().len();
    let to = usize::try_from(p.index).unwrap_or(usize::MAX);
    if to >= n {
        return Err(m::bad(
            "/index",
            format!("index {to} is past the last swatch (the palette has {n})"),
            json!({ "length": n }),
        ));
    }
    if to != index {
        cx.patch_entries(vec![(
            EntryKey::Palette(pid.clone()),
            vec![
                op("remove", &format!("/swatches/{index}"), None),
                op("add", &format!("/swatches/{to}"), Some(m::swatch_json(&pal.swatches()[index]))),
            ],
        )])?;
        cx.set_label("Move Colour");
        m::swatch_changed(cx, &pid, &colour, None, "moved");
    }
    Ok(SwatchMoved { colour_id: colour.as_str().to_owned(), index: p.index })
}

// ----- colour.current.get -------------------------------------------------------------------------------------------

/// `{paletteId, colourId, styleId, swatch}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CurrentGetResult {
    /// The current palette.
    palette_id: String,
    /// The current colour (`null` when the current palette is empty, 03 §2.4).
    colour_id: Option<String>,
    /// The current scene's style of the palette.
    style_id: String,
    /// The current swatch (03 §12.3), or `null`.
    #[schemars(schema_with = "opt_swatch_schema")]
    swatch: Value,
}

#[command(
    id = "colour.current.get",
    kind = query,
    label = "Get the current colour",
    scopes = [read],
    needs_project,
    example(title = "The current palette, colour and style", params = "{}"),
    gui = "Colour panel: the selected swatch and the palette and style selectors (M7 C7.1)",
)]
pub(crate) fn colour_current_get(cx: &mut Cx, _p: NoParams) -> Result<CurrentGetResult, CommandError> {
    let doc = cx.document()?;
    let (pal, colour) = crate::app::current_colour_of(cx.app(), doc);
    let pid = pal.ok_or_else(|| not_found("palette", "@current", ""))?;
    let p = doc.palette(&pid).ok_or_else(|| not_found("palette", pid.as_str(), ""))?;
    let style = m::shown_style(cx, p)?.ok_or_else(|| not_found("style", "@scene", ""))?;
    let swatch = colour.as_ref().and_then(|(_, i)| p.swatches().get(*i)).map_or(Value::Null, m::swatch_json);
    Ok(CurrentGetResult {
        palette_id: pid.as_str().to_owned(),
        colour_id: colour.map(|(c, _)| c.as_str().to_owned()),
        style_id: style.as_str().to_owned(),
        swatch,
    })
}

/// The payload of `colour.current.changed`: the current palette and colour (`null` when the palette is empty).
pub(crate) fn current_changed_payload(app: &crate::app::AppContext) -> Value {
    json!({
        "paletteId": app.palette.as_ref().map(|p| p.as_str()),
        "colourId": app.colour.as_ref().map(|(c, _)| c.as_str()),
    })
}

// ----- colour.sceneStyles.get ---------------------------------------------------------------------------------------

/// `colour.sceneStyles.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SceneStylesParams {
    /// The scene (default: current).
    #[serde(default)]
    scene_id: Option<String>,
}

/// `{sceneId, styles}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SceneStylesResult {
    /// The scene.
    scene_id: String,
    /// Palette id → style id, in palette order.
    styles: IndexMap<String, String>,
}

#[command(
    id = "colour.sceneStyles.get",
    kind = query,
    label = "Get a scene's styles",
    scopes = [read],
    needs_project,
    example(title = "The current scene's style of every palette", params = "{}"),
    gui = "Colour panel: the style selector shows the current scene's style (M7 C7.1)",
)]
pub(crate) fn colour_scene_styles_get(cx: &mut Cx, p: SceneStylesParams) -> Result<SceneStylesResult, CommandError> {
    let scene = scene_param(cx, p.scene_id.as_deref(), "/sceneId")?
        .ok_or_else(|| err("render.noScene", "the project has no current scene", json!({ "pointer": "/sceneId" })))?;
    let doc = cx.document()?;
    doc.scene(&scene).ok_or_else(|| not_found("scene", scene.as_str(), "/sceneId"))?;
    let mut styles = IndexMap::new();
    for pal in doc.palettes() {
        if let Some(st) = scene_style(doc, Some(&scene), pal) {
            styles.insert(pal.id().as_str().to_owned(), st.as_str().to_owned());
        }
    }
    Ok(SceneStylesResult { scene_id: scene.as_str().to_owned(), styles })
}

// ----- colour.usage.list --------------------------------------------------------------------------------------------

/// `colour.usage.list` parameters (03 §16.3).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct UsageParams {
    /// Only this colour.
    #[serde(default)]
    colour_id: Option<String>,
    /// Only this palette's colours.
    #[serde(default)]
    palette_id: Option<String>,
    /// Scope.
    #[serde(default)]
    scope: super::colour_recovery::Scope,
    /// The scene of `scene` scope (default: current).
    #[serde(default)]
    scene_id: Option<String>,
    /// The elements of `element` scope.
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    element_ids: Option<Vec<String>>,
    /// The drawings of `drawing` scope.
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    drawing_ids: Option<Vec<String>>,
    /// List the pens that use the colours.
    #[serde(default = "yes")]
    include_pens: bool,
    /// List the object ids of every use.
    #[serde(default)]
    include_object_ids: bool,
}

/// One colour's uses in one drawing.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Use {
    /// The colour.
    colour_id: String,
    /// The element whose drawing bank holds the drawing (`null` for a drawing no element shows).
    element_id: Option<String>,
    /// The drawing.
    drawing_id: String,
    /// Scenes containing that element.
    scene_ids: Vec<String>,
    /// Painted zones.
    zones: u64,
    /// Pencil lines.
    lines: u64,
    /// Brush strokes.
    brush_strokes: u64,
    /// Text objects.
    texts: u64,
    /// The objects (with `includeObjectIds`): zone ids, stroke ids and text node ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    object_ids: Option<Vec<String>>,
}

/// A pen bound to a colour.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PenUse {
    /// The pen.
    pen_id: String,
    /// Its colour.
    colour_id: String,
}

/// `{uses, pens, total}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct UsageResult {
    /// Uses per drawing and colour, in drawing order then colour id order.
    uses: Vec<Use>,
    /// Pens bound to the colours.
    pens: Vec<PenUse>,
    /// Every use counted: zones, lines, brush strokes and texts, and pens when listed.
    total: u64,
}

/// One drawing's uses: colour → ([zones, lines, brush strokes, texts], object ids).
type Counts = BTreeMap<String, ([u64; 4], Vec<String>)>;

/// Most drawings whose uses are kept (per thread; the document thread answers the queries). Past it, the entries of
/// drawings no longer held by any document go first, then every entry: the cache never changes an answer, only its
/// cost.
const KEPT_USES: usize = 100_000;

/// A drawing's kept uses: the drawing they were counted from (a revision repeats across a reopen; the drawing's
/// allocation does not while it is held: `Document::drawing_shared`) and the counts.
type KeptUses = (std::sync::Weak<Drawing>, std::sync::Arc<Counts>);

thread_local! {
    static USES: std::cell::RefCell<BTreeMap<Id, KeptUses>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// The uses of a drawing as the document holds it: kept per drawing allocation, so a repeated query (the Colour
/// panel's counts, a palette's usage) counts only the drawings changed since (plan §6: `colour.usage.list` over the
/// plan's scale).
fn drawing_uses(cx: &Cx, d: &std::sync::Arc<Drawing>) -> Result<std::sync::Arc<Counts>, CommandError> {
    let kept = USES.with(|u| {
        u.borrow()
            .get(d.id())
            .filter(|(w, _)| std::ptr::eq(w.as_ptr(), std::sync::Arc::as_ptr(d)))
            .map(|(_, c)| c.clone())
    });
    if let Some(c) = kept {
        return Ok(c);
    }
    let counts = std::sync::Arc::new(drawing_counts(cx, d)?);
    USES.with(|u| {
        let mut all = u.borrow_mut();
        if all.len() >= KEPT_USES {
            all.retain(|_, (w, _)| w.strong_count() > 0);
            if all.len() >= KEPT_USES {
                all.clear();
            }
        }
        all.insert(d.id().clone(), (std::sync::Arc::downgrade(d), counts.clone()));
    });
    Ok(counts)
}

/// Every colour use of one drawing: strokes and text nodes from the content, painted zones from the planar maps (the
/// same sources as `colour.recolour.apply`).
fn drawing_counts(cx: &Cx, d: &Drawing) -> Result<Counts, CommandError> {
    let mut out = Counts::new();
    for o in vd::objects(d) {
        if let Some(s) = vd::stroke_at(d, &o.pointer) {
            let slot = match s.kind() {
                StrokeKind::Pencil => 1,
                StrokeKind::Brush => 2,
                StrokeKind::Invisible => continue,
            };
            if let Some(c) = s.colour_id() {
                let e = out.entry(c.as_str().to_owned()).or_default();
                e.0[slot] += 1;
                e.1.push(o.id.clone());
            }
        } else if let Some(content) = vd::node_at(d, &o.pointer).and_then(vd::text_content) {
            let mut seen: Vec<&str> = Vec::new();
            for r in &content.runs {
                if let Some(c) = r.colour_id.as_deref()
                    && !seen.contains(&c)
                {
                    seen.push(c);
                    let e = out.entry(c.to_owned()).or_default();
                    e.0[3] += 1;
                    e.1.push(o.id.clone());
                }
            }
        }
    }
    for lz in crate::planar::drawing_zones(&cx.planar_cache(), d)? {
        for (z, f) in lz.fills.iter().enumerate() {
            let Some(c) = f.as_ref().and_then(|f| f.colour_id.clone()) else { continue };
            let e = out.entry(c).or_default();
            e.0[0] += 1;
            if let Some(zone) = lz.map.zones.get(z) {
                e.1.push(zone.id.clone());
            }
        }
    }
    Ok(out)
}

/// Every colour's number of uses over the project's drawings (zones, lines, brush strokes and texts).
///
/// # Errors
/// As the planar maps.
pub(crate) fn usage_counts(cx: &Cx, doc: &Document) -> Result<BTreeMap<String, u64>, CommandError> {
    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    for d in doc.drawings() {
        let Some(d) = doc.drawing_shared(d.id()) else { continue };
        for (c, (n, _)) in drawing_uses(cx, d)?.iter() {
            *out.entry(c.clone()).or_default() += n.iter().sum::<u64>();
        }
    }
    Ok(out)
}

#[command(
    id = "colour.usage.list",
    kind = query,
    label = "List colour uses",
    scopes = [read],
    needs_project,
    example(title = "Where the project uses every colour", params = "{}"),
    example(title = "Where the current scene uses the Main palette", params = r#"{"paletteId": "palette:\"Main\"", "scope": "scene", "includeObjectIds": true}"#),
    gui = "Colour panel: a swatch's usage tooltip and the counts in Delete Colour and Remove Palette (M7 C7.1)",
)]
pub(crate) fn colour_usage_list(cx: &mut Cx, p: UsageParams) -> Result<UsageResult, CommandError> {
    let only_colour = match &p.colour_id {
        Some(c) => Some(colour_ref(cx, c, "/colourId")?.2.as_str().to_owned()),
        None => None,
    };
    let only_palette: Option<Vec<String>> = match &p.palette_id {
        Some(r) => {
            let pid = m::palette_ref(cx, r, "/paletteId")?;
            let doc = cx.document()?;
            Some(
                doc.palette(&pid)
                    .map(|pl| pl.swatches().iter().map(|s| s.colour_id().as_str().to_owned()).collect())
                    .unwrap_or_default(),
            )
        }
        None => None,
    };
    let wanted = |c: &str| {
        only_colour.as_deref().is_none_or(|x| x == c) && only_palette.as_ref().is_none_or(|l| l.iter().any(|x| x == c))
    };
    let drawings = super::colour_recovery::scoped(
        cx,
        p.scope,
        p.scene_id.as_deref(),
        p.element_ids.as_deref(),
        p.drawing_ids.as_deref(),
    )?;
    let doc = cx.document()?.clone();
    // The element and scenes of each drawing bank.
    let mut owner: BTreeMap<Id, (String, Vec<String>)> = BTreeMap::new();
    for e in doc.elements() {
        if let Some(b) = e.drawing_bank_id() {
            let entry = owner.entry(b.clone()).or_insert_with(|| (e.id().as_str().to_owned(), Vec::new()));
            if let Some(s) = doc.scene_of(e.id())
                && !entry.1.iter().any(|x| x == s.as_str())
            {
                entry.1.push(s.as_str().to_owned());
            }
        }
    }
    let mut uses = Vec::new();
    let mut total = 0u64;
    let mut seen: std::collections::BTreeSet<&Id> = std::collections::BTreeSet::new();
    for did in &drawings {
        if !seen.insert(did) {
            continue;
        }
        let Some(d) = doc.drawing_shared(did) else { continue };
        let own = doc.bank_of(did).and_then(|b| owner.get(b));
        for (c, (n, ids)) in drawing_uses(cx, d)?.iter() {
            if !wanted(c) {
                continue;
            }
            total = total.saturating_add(n.iter().sum::<u64>());
            uses.push(Use {
                colour_id: c.clone(),
                element_id: own.map(|o| o.0.clone()),
                drawing_id: did.as_str().to_owned(),
                scene_ids: own.map(|o| o.1.clone()).unwrap_or_default(),
                zones: n[0],
                lines: n[1],
                brush_strokes: n[2],
                texts: n[3],
                object_ids: p.include_object_ids.then(|| ids.clone()),
            });
        }
    }
    let mut pens = Vec::new();
    if p.include_pens {
        for pen in doc.project().pens() {
            if let Some(c) = pen.colour_id()
                && wanted(c.as_str())
            {
                pens.push(PenUse { pen_id: pen.id().as_str().to_owned(), colour_id: c.as_str().to_owned() });
                total = total.saturating_add(1);
            }
        }
    }
    Ok(UsageResult { uses, pens, total })
}

// ----- colour.autoColourUpdate.set ----------------------------------------------------------------------------------

/// `{enabled}`.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnabledParams {
    /// On or off.
    enabled: bool,
}

#[command(
    id = "colour.autoColourUpdate.set",
    kind = toggle,
    label = "Auto Colour Update",
    scopes = [edit],
    undo = "Auto Colour Update",
    needs_project,
    example(title = "Let pasted templates overwrite swatch values", params = r#"{"enabled": true}"#),
    gui = "Colour panel menu: Auto Colour Update (M7 C7.1)",
)]
pub(crate) fn colour_auto_colour_update_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledParams, CommandError> {
    let current = *cx.document()?.project().auto_colour_update();
    if current != p.enabled {
        cx.patch_entries(vec![(EntryKey::Project, vec![op("replace", "/autoColourUpdate", Some(json!(p.enabled)))])])?;
        cx.set_label("Auto Colour Update");
    }
    Ok(EnabledParams { enabled: p.enabled })
}

// ----- the change events --------------------------------------------------------------------------------------------

/// `colour.palette.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteChanged {
    /// The palette.
    palette_id: String,
    /// `created`, `deleted`, `renamed`, `imported` or `edited`.
    change: String,
}

#[command(
    id = "colour.palette.changed",
    kind = event,
    label = "Palette changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn colour_palette_changed(_cx: &mut Cx, _p: NoParams) -> Result<PaletteChanged, CommandError> {
    Err(super::common::event_not_invocable("colour.palette.changed"))
}

/// `colour.style.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StyleChanged {
    /// The palette.
    palette_id: String,
    /// The style.
    style_id: String,
    /// `created`, `renamed`, `deleted` or `tinted`.
    change: String,
}

#[command(
    id = "colour.style.changed",
    kind = event,
    label = "Style changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn colour_style_changed(_cx: &mut Cx, _p: NoParams) -> Result<StyleChanged, CommandError> {
    Err(super::common::event_not_invocable("colour.style.changed"))
}

/// `colour.swatch.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwatchChanged {
    /// The palette.
    palette_id: String,
    /// The colour.
    colour_id: String,
    /// The one style whose value changed, when only one did.
    #[serde(skip_serializing_if = "Option::is_none")]
    style_id: Option<String>,
    /// `created`, `edited`, `moved` or `deleted`.
    change: String,
}

#[command(
    id = "colour.swatch.changed",
    kind = event,
    label = "Swatch changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn colour_swatch_changed(_cx: &mut Cx, _p: NoParams) -> Result<SwatchChanged, CommandError> {
    Err(super::common::event_not_invocable("colour.swatch.changed"))
}

/// `colour.sceneStyle.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SceneStyleChanged {
    /// The scene.
    scene_id: String,
    /// The palette.
    palette_id: String,
    /// The style now selected.
    style_id: String,
}

#[command(
    id = "colour.sceneStyle.changed",
    kind = event,
    label = "Scene style changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn colour_scene_style_changed(_cx: &mut Cx, _p: NoParams) -> Result<SceneStyleChanged, CommandError> {
    Err(super::common::event_not_invocable("colour.sceneStyle.changed"))
}
