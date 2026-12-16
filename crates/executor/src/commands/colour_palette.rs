//! Palette and style commands (03 §1, §3, §4, §16.3; M7 C7.1a, design note 1 §4.1–§4.3): `colour.palette.*` but
//! import and export, `colour.style.*`.
//!
//! Each command replaces the palette entry whole and, when palettes or styles come and go, patches every scene's style
//! map and the project's palette list in the same transaction, so one undo restores all of it (03 §3.4).

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_colour::value::{self as cv, SwatchIn};
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::palette::{Palette, SolidValue, SwatchKind, SwatchValue};
use tt_model::value::Colour;
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, command};

use super::colour_model::{self as m, editable, invalid_value, not_found, palette_ref, scene_style};
use super::colour_swatch::{self as sw, set_current, swatch_schema};
use super::draw::{err, op};
use crate::cx::Cx;

type Changes = Vec<(EntryKey, Vec<PatchOp>)>;

/// The schema of a palette object (03 §12.3) as a parameter: a swatch's `colourId`, `name` and `deformable` may be
/// left out (a new swatch, the default name, not deformable).
/// A palette object given as an argument (ruling G-18 item 2): spec A declares it only as an object, so its contents are
/// judged by the value reader of design note 1 §5 (`colour.invalidValue`); the schema refuses nothing inside it.
fn palette_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "description": "A palette object (03 §12.3): {id?, styles: [{id?, name}] (1 to 1,024), swatches: [{colourId?, \
                        name?, kind, deformable?, values}] (at most 65,536)}. Checked by the value reader \
                        (colour.invalidValue)."
    })
}

/// The schema of a palette object as an answer, with the optional per-swatch additions.
fn palette_answer_schema(g: &mut SchemaGenerator) -> Schema {
    let s = swatch_schema(g);
    json_schema!({
        "type": "object",
        "required": ["id", "name", "styles", "swatches", "hidden"],
        "properties": {
            "id": { "type": "string" },
            "name": { "type": "string" },
            "styles": { "type": "array", "items": {
                "type": "object", "required": ["id", "name"],
                "properties": { "id": { "type": "string" }, "name": { "type": "string" } } } },
            "swatches": { "type": "array", "items": s },
            "hidden": { "type": "boolean" }
        }
    })
}

/// The schema of a SwatchSpec list (03 §16.3).
/// SwatchSpecs given as an argument (ruling G-18 item 2): their contents are judged by the value reader of design note
/// 1 §5 (`colour.invalidValue`, the 65,536 bound included), so the schema refuses nothing inside the list.
fn swatch_specs_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "array",
        "description": "SwatchSpecs (03 §16.3): {name?, kind?, deformable?, value?, values?}, at most 65,536; values are \
                        keyed by style name or id. Checked by the value reader (colour.invalidValue)."
    })
}

fn id_map_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "description": "Old id → new id for the palette, every style and every swatch.",
        "additionalProperties": { "type": "string" }
    })
}

// ----- shared -------------------------------------------------------------------------------------------------------

fn style_json(id: &Id, name: &str) -> Value {
    json!({ "id": id.as_str(), "type": "paletteStyle", "rev": 0, "name": name })
}

fn palette_obj(id: &Id, name: &str, styles: Vec<Value>, swatches: Vec<Value>) -> Value {
    json!({ "id": id.as_str(), "type": "palette", "rev": 0, "name": name, "styles": styles, "swatches": swatches,
            "hidden": false })
}

/// The ops adding a palette to every scene's map with `style`.
fn scenes_add(doc: &Document, palette: &Id, style: &Id) -> Changes {
    m::scene_maps(doc, |_| vec![op("add", &m::map_pointer(palette), Some(json!(style.as_str())))])
}

/// The ops reassigning scenes whose map selects a style in `gone` to `to`; also the scenes reassigned.
fn scenes_reassign(doc: &Document, palette: &Id, gone: &[Id], to: &Id) -> (Changes, Vec<String>) {
    let mut moved = Vec::new();
    let changes = m::scene_maps(doc, |s| match s.palette_styles().get(palette) {
        Some(st) if gone.contains(st) => {
            moved.push(s.id().as_str().to_owned());
            vec![op("replace", &m::map_pointer(palette), Some(json!(to.as_str())))]
        }
        _ => Vec::new(),
    });
    (changes, moved)
}

/// A palette name: the one given (unique among palettes, else `colour.nameExists`) or `Palette N`.
fn palette_name(doc: &Document, given: Option<&str>, except: Option<&Id>) -> Result<String, CommandError> {
    let used: Vec<String> = doc.palettes().filter(|p| Some(p.id()) != except).map(|p| p.name().clone()).collect();
    match given {
        Some(n) => {
            let n = m::name(n, ObjectType::Palette, "/name")?;
            if used.contains(&n) {
                return Err(m::name_exists("palette", &n, "/name"));
            }
            Ok(n)
        }
        None => Ok(m::numbered(used.iter().map(String::as_str), "Palette")),
    }
}

fn style_name(p: &Palette, given: Option<&str>, except: Option<&Id>) -> Result<String, CommandError> {
    let used: Vec<String> = p.styles().iter().filter(|s| Some(s.id()) != except).map(|s| s.name().clone()).collect();
    match given {
        Some(n) => {
            let n = m::name(n, ObjectType::PaletteStyle, "/name")?;
            if used.contains(&n) {
                return Err(m::name_exists("style", &n, "/name"));
            }
            Ok(n)
        }
        None => Ok(m::numbered(used.iter().map(String::as_str), "Style")),
    }
}

fn len_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Brings in a texture value given by file path (a value from a palette object may also name a project texture).
/// Takes in a value of a `palette.set` object: a texture's `image` that names an entry of the package, or one the
/// palette already references (as `colour.palette.get` answers it, even when its bytes are missing and it draws grey),
/// is kept as it is, so a palette read can be set back unchanged (03 §16.3, the round trip; ruling G-18). Any other
/// `image` is a file to import.
/// The palette object with each texture value that omits `image` given the stored one: a value of a texture swatch the
/// palette holds, for a style it holds, keeps that style's image (its size too, unless given). So an agent sets a
/// texture swatch's tile or deformable flag without naming its image, and the read object sets back unchanged as well
/// (03 line 1082's round trip; ruling G-18). Anything else is left for the value reader to judge.
fn with_stored_images(object: &Value, pal: &Palette) -> Value {
    let mut out = object.clone();
    let Some(swatches) = out.get_mut("swatches").and_then(Value::as_array_mut) else { return out };
    for s in swatches {
        let Some(stored) = s
            .get("colourId")
            .and_then(Value::as_str)
            .and_then(|c| pal.swatches().iter().find(|x| x.colour_id().as_str() == c))
        else {
            continue;
        };
        let Some(values) = s.get_mut("values").and_then(Value::as_object_mut) else { continue };
        for (style, v) in values.iter_mut() {
            let Some(o) = v.as_object_mut() else { continue };
            if o.contains_key("image") {
                continue;
            }
            let Some(SwatchValue::Texture(t)) =
                stored.values().iter().find(|(k, _)| k.as_str() == style).map(|(_, v)| v)
            else {
                continue;
            };
            o.insert("image".to_owned(), json!(t.image));
            for (key, side) in [("width", t.width), ("height", t.height)] {
                if let Some(n) = side {
                    o.entry(key).or_insert(json!(n));
                }
            }
        }
    }
    out
}

fn intake_value(
    cx: &mut Cx,
    v: &mut SwatchValue,
    pointer: &str,
    referenced: &std::collections::BTreeSet<String>,
) -> Result<(), CommandError> {
    if let SwatchValue::Texture(t) = v
        && !referenced.contains(&t.image)
        && !super::colour_texture::is_project_texture(cx, &t.image)
    {
        let path = t.image.clone();
        let (entry, w, h) = super::colour_texture::intake(cx, &path, &format!("{pointer}/image"))?;
        t.image = entry;
        t.width = Some(w);
        t.height = Some(h);
    }
    Ok(())
}

// ----- colour.palette.list ------------------------------------------------------------------------------------------

/// `colour.palette.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteListParams {
    /// Also list hidden internal palettes (03 §1.2).
    #[serde(default)]
    include_hidden: bool,
}

/// A style's id and name.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct StyleRef {
    /// Style id.
    id: String,
    /// Name.
    name: String,
}

/// One listed palette.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListedPalette {
    /// Palette id.
    id: String,
    /// Name.
    name: String,
    /// Hidden internal palette.
    hidden: bool,
    /// Styles in order.
    styles: Vec<StyleRef>,
    /// Number of swatches.
    swatch_count: u32,
}

/// `{palettes, currentPaletteId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteListResult {
    /// Palettes in list order.
    palettes: Vec<ListedPalette>,
    /// The current palette (`null` when no palette is visible).
    current_palette_id: Option<String>,
}

#[command(
    id = "colour.palette.list",
    kind = query,
    label = "List palettes",
    scopes = [read],
    needs_project,
    example(title = "The project's palettes", params = "{}"),
    gui = "Colour panel: the palette selector (M7 C7.1)",
)]
pub(crate) fn colour_palette_list(cx: &mut Cx, p: PaletteListParams) -> Result<PaletteListResult, CommandError> {
    let doc = cx.document()?;
    let palettes = doc
        .palettes()
        .filter(|pal| p.include_hidden || !*pal.hidden())
        .map(|pal| ListedPalette {
            id: pal.id().as_str().to_owned(),
            name: pal.name().clone(),
            hidden: *pal.hidden(),
            styles: pal
                .styles()
                .iter()
                .map(|s| StyleRef { id: s.id().as_str().to_owned(), name: s.name().clone() })
                .collect(),
            swatch_count: len_u32(pal.swatches().len()),
        })
        .collect();
    let current = crate::app::current_colour_of(cx.app(), doc).0.map(|c| c.as_str().to_owned());
    Ok(PaletteListResult { palettes, current_palette_id: current })
}

// ----- colour.palette.get -------------------------------------------------------------------------------------------

/// `colour.palette.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteGetParams {
    /// The palette.
    palette_id: String,
    /// Add `usageCount` to each swatch.
    #[serde(default)]
    include_usage: bool,
    /// Add a base64 PNG `thumbnail` to each swatch.
    #[serde(default)]
    thumbnails: bool,
    /// Thumbnail side in pixels.
    #[serde(default = "thirty_two")]
    #[schemars(range(min = 8, max = 256))]
    thumbnail_size: u32,
}

fn thirty_two() -> u32 {
    32
}

/// The palette object.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(transparent)]
pub(crate) struct PaletteObject(#[schemars(schema_with = "palette_answer_schema")] Value);

#[command(
    id = "colour.palette.get",
    kind = query,
    label = "Get a palette",
    scopes = [read],
    needs_project,
    example(title = "The Main palette with usage counts", params = r#"{"paletteId": "palette:\"Main\"", "includeUsage": true}"#),
    gui = "Colour panel: the swatch list and its thumbnails (M7 C7.1)",
)]
pub(crate) fn colour_palette_get(cx: &mut Cx, p: PaletteGetParams) -> Result<PaletteObject, CommandError> {
    if p.thumbnails {
        return cx.read_off(move |cx| palette_object(cx, &p));
    }
    palette_object(cx, &p)
}

/// The palette, each swatch with its picture when the call asks.
fn palette_object(cx: &mut Cx, p: &PaletteGetParams) -> Result<PaletteObject, CommandError> {
    if !(8..=256).contains(&p.thumbnail_size) {
        return Err(m::bad(
            "/thumbnailSize",
            format!("thumbnailSize {} is outside 8 to 256", p.thumbnail_size),
            json!({ "minimum": 8, "maximum": 256 }),
        ));
    }
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = doc.palette(&pid).ok_or_else(|| not_found("palette", &p.palette_id, "/paletteId"))?;
    if p.thumbnails {
        super::colour_texture::check_thumbnails(pal.swatches().len(), p.thumbnail_size, "/thumbnails")?;
    }
    let mut v = m::palette_json(pal);
    let usage = if p.include_usage { Some(sw::usage_counts(cx, &doc)?) } else { None };
    let style = m::shown_style(cx, pal)?;
    if let Some(list) = v.get_mut("swatches").and_then(Value::as_array_mut) {
        for (s, j) in pal.swatches().iter().zip(list.iter_mut()) {
            let Some(o) = j.as_object_mut() else { continue };
            if let Some(u) = &usage {
                o.insert("usageCount".into(), json!(u.get(s.colour_id().as_str()).copied().unwrap_or(0)));
            }
            if p.thumbnails
                && let Some(val) = style.as_ref().and_then(|st| s.values().get(st))
            {
                let png = super::colour_texture::thumbnail(cx, *s.kind(), val, p.thumbnail_size)?;
                o.insert("thumbnail".into(), json!(png));
            }
        }
    }
    Ok(PaletteObject(v))
}

/// Default names `<prefix> N` for many new objects at once: the counter only moves forward, so naming n objects is
/// O(n log n), not quadratic (65,536 swatches in one call, SI-251).
#[derive(Default)]
pub(crate) struct NewNames {
    /// Names already taken.
    pub(crate) used: std::collections::BTreeSet<String>,
    n: u64,
}

impl NewNames {
    /// The next free `<prefix> N`.
    pub(crate) fn next(&mut self, prefix: &str) -> String {
        loop {
            self.n = self.n.saturating_add(1);
            let c = format!("{prefix} {}", self.n);
            if !self.used.contains(&c) {
                self.used.insert(c.clone());
                return c;
            }
        }
    }
}

// ----- colour.palette.create ----------------------------------------------------------------------------------------

/// The palettes `colour.palette.create` starts from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Preset {
    /// One black swatch, or the swatches given.
    #[default]
    Blank,
    /// The default palette of 03 §1.8.
    Default,
}

/// `colour.palette.create` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteCreateParams {
    /// Name (default `Palette N`).
    #[serde(default)]
    name: Option<String>,
    /// Starting content.
    #[serde(default)]
    preset: Preset,
    /// Style names in order (default `["Default"]`).
    #[serde(default)]
    #[schemars(length(min = 1, max = 1024))]
    styles: Option<Vec<String>>,
    /// Swatches (03 §16.3 SwatchSpec).
    #[serde(default)]
    #[schemars(schema_with = "swatch_specs_schema")]
    swatches: Option<Vec<Value>>,
    /// Make it the current palette.
    #[serde(default = "yes")]
    make_current: bool,
}

fn yes() -> bool {
    true
}

/// `{paletteId, styleIds, colourIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteCreated {
    /// The new palette.
    palette_id: String,
    /// Its styles in order.
    style_ids: Vec<String>,
    /// Its swatches in order.
    colour_ids: Vec<String>,
}

/// A SwatchSpec read: its kind, name, `deformable` and a value per style.
type SpecValues = (SwatchKind, Option<String>, bool, IndexMap<Id, SwatchValue>);

/// One SwatchSpec against new styles `(id, name)`: values keyed by style name or id, `value` for every style.
fn spec_values(cx: &mut Cx, v: &Value, pointer: &str, styles: &[(Id, String)]) -> Result<SpecValues, CommandError> {
    let Some(o) = v.as_object() else {
        return Err(m::bad(pointer, "a swatch spec is an object", json!({})));
    };
    for k in o.keys() {
        if !["name", "kind", "deformable", "value", "values"].contains(&k.as_str()) {
            return Err(m::bad(&format!("{pointer}/{k}"), format!("unknown member `{k}`"), json!({})));
        }
    }
    let kind = match o.get("kind") {
        None | Some(Value::Null) => SwatchKind::Solid,
        Some(k) => cv::kind(k, "").map_err(|e| invalid_value(&e, &format!("{pointer}/kind")))?,
    };
    let name = match o.get("name") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(m::name(s, ObjectType::Swatch, &format!("{pointer}/name"))?),
        Some(_) => return Err(m::bad(&format!("{pointer}/name"), "name is a string", json!({}))),
    };
    let deformable = match o.get("deformable") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(m::bad(&format!("{pointer}/deformable"), "deformable is true or false", json!({}))),
    };
    let mut values = IndexMap::new();
    match (o.get("value"), o.get("values")) {
        (Some(val), None) => {
            let one = sw::command_value(cx, kind, val, &format!("{pointer}/value"))?;
            for (id, _) in styles {
                values.insert(id.clone(), one.clone());
            }
        }
        (None, Some(Value::Object(map))) => {
            for (k, val) in map {
                let ptr = format!("{pointer}/values/{}", tt_model::pointer::escape(k));
                let Some((id, _)) = styles.iter().find(|(id, n)| id.as_str() == k || n == k) else {
                    return Err(err(
                        "colour.invalidValue",
                        format!("the palette has no style `{k}`"),
                        json!({ "pointer": ptr, "rule": "unknownStyle" }),
                    ));
                };
                values.insert(id.clone(), sw::command_value(cx, kind, val, &ptr)?);
            }
            if let Some((id, n)) = styles.iter().find(|(id, _)| !values.contains_key(id)) {
                return Err(err(
                    "colour.invalidValue",
                    format!("values has no entry for the style `{n}`"),
                    json!({ "pointer": format!("{pointer}/values"), "rule": "missingStyle", "styleId": id.as_str() }),
                ));
            }
        }
        (None, None) if kind != SwatchKind::Texture => {
            let one = match kind {
                SwatchKind::Solid => SwatchValue::Solid(SolidValue { rgba: Colour::BLACK }),
                _ => SwatchValue::Gradient(tt_model::entities::palette::GradientValue {
                    stops: tt_colour::gradient::from_solid(Colour::BLACK),
                }),
            };
            for (id, _) in styles {
                values.insert(id.clone(), one.clone());
            }
        }
        (None, None) => {
            return Err(err(
                "colour.invalidValue",
                "a texture swatch needs an image: give value.image (a file path)",
                json!({ "pointer": format!("{pointer}/value"), "rule": "image" }),
            ));
        }
        _ => return Err(m::bad(pointer, "give value or values (an object), not both", json!({}))),
    }
    Ok((kind, name, deformable, values))
}

#[command(
    id = "colour.palette.create",
    kind = action,
    label = "Add Palette",
    scopes = [edit],
    undo = "Add Palette",
    needs_project,
    example(title = "Add a blank palette", params = r#"{"name": "Props"}"#),
    example(title = "Add a palette with two styles and two swatches", params = r##"{"name": "Sky", "styles": ["Day", "Night"], "swatches": [{"name": "Blue", "values": {"Day": {"rgba": "#3080FFFF"}, "Night": {"rgba": "#102040FF"}}}, {"name": "Cloud", "value": {"rgba": "#FFFFFFFF"}}]}"##),
    gui = "Colour panel menu: Add Palette (M7 C7.1)",
)]
pub(crate) fn colour_palette_create(cx: &mut Cx, p: PaletteCreateParams) -> Result<PaletteCreated, CommandError> {
    let doc = cx.document()?.clone();
    if doc.palettes().count() >= cv::MAX_PALETTES {
        let e = tt_colour::value::Invalid::bound(
            "",
            "palettes",
            cv::MAX_PALETTES as u64,
            doc.palettes().count() as u64 + 1,
        );
        return Err(invalid_value(&e, ""));
    }
    let name = palette_name(&doc, p.name.as_deref(), None)?;
    let pid = m::new_id(cx, ObjectType::Palette)?;
    let names: Vec<String> = match (&p.styles, p.preset) {
        (Some(list), _) => {
            let mut out: Vec<String> = Vec::new();
            for (i, n) in list.iter().enumerate() {
                let n = m::name(n, ObjectType::PaletteStyle, &format!("/styles/{i}"))?;
                if out.contains(&n) {
                    return Err(m::name_exists("style", &n, &format!("/styles/{i}")));
                }
                out.push(n);
            }
            if out.is_empty() {
                return Err(m::bad("/styles", "a palette has at least one style", json!({})));
            }
            out
        }
        (None, _) => vec!["Default".to_owned()],
    };
    let mut styles: Vec<(Id, String)> = Vec::new();
    for n in names {
        styles.push((m::new_id(cx, ObjectType::PaletteStyle)?, n));
    }
    let mut swatches: Vec<Value> = Vec::new();
    let mut colour_ids: Vec<String> = Vec::new();
    let mut names = NewNames::default();
    match (&p.swatches, p.preset) {
        (Some(specs), _) => {
            if specs.len() > cv::MAX_SWATCHES {
                let e = tt_colour::value::Invalid::bound("", "swatches", cv::MAX_SWATCHES as u64, specs.len() as u64);
                return Err(invalid_value(&e, "/swatches"));
            }
            // Given names first, so a default `New N` never takes one of them.
            for s in specs {
                if let Some(n) = s.get("name").and_then(Value::as_str) {
                    names.used.insert(tt_model::name::normalize(n));
                }
            }
            for (i, s) in specs.iter().enumerate() {
                let (kind, name, deformable, values) = spec_values(cx, s, &format!("/swatches/{i}"), &styles)?;
                let id = m::new_id(cx, ObjectType::Swatch)?;
                let name = name.unwrap_or_else(|| names.next("New"));
                colour_ids.push(id.as_str().to_owned());
                swatches.push(sw::new_swatch_json(&id, &name, kind, deformable, &values));
            }
        }
        (None, Preset::Default) => {
            for (i, rgba) in tt_model::defaults::default_palette_colours().iter().enumerate() {
                let c = cv::colour(&json!(rgba), "").map_err(|e| invalid_value(&e, ""))?;
                let values: IndexMap<Id, SwatchValue> =
                    styles.iter().map(|(id, _)| (id.clone(), SwatchValue::Solid(SolidValue { rgba: c }))).collect();
                let id = m::new_id(cx, ObjectType::Swatch)?;
                colour_ids.push(id.as_str().to_owned());
                swatches.push(sw::new_swatch_json(
                    &id,
                    &format!("Colour {}", i + 1),
                    SwatchKind::Solid,
                    false,
                    &values,
                ));
            }
        }
        (None, Preset::Blank) => {
            let values: IndexMap<Id, SwatchValue> = styles
                .iter()
                .map(|(id, _)| (id.clone(), SwatchValue::Solid(SolidValue { rgba: Colour::BLACK })))
                .collect();
            let id = m::new_id(cx, ObjectType::Swatch)?;
            colour_ids.push(id.as_str().to_owned());
            swatches.push(sw::new_swatch_json(&id, "New 1", SwatchKind::Solid, false, &values));
        }
    }
    let style_values: Vec<Value> = styles.iter().map(|(id, n)| style_json(id, n)).collect();
    let mut changes: Changes = vec![
        (EntryKey::Project, vec![op("add", "/palettes/-", Some(json!({ "id": pid.as_str(), "type": "palette" })))]),
        (EntryKey::Palette(pid.clone()), vec![op("add", "", Some(palette_obj(&pid, &name, style_values, swatches)))]),
    ];
    let first = styles.first().map(|(id, _)| id.clone()).ok_or_else(|| m::bad("/styles", "no style", json!({})))?;
    changes.extend(scenes_add(&doc, &pid, &first));
    cx.patch_entries(changes)?;
    cx.set_label("Add Palette");
    m::palette_changed(cx, &pid, "created");
    if p.make_current {
        let first_colour = colour_ids.first().and_then(|c| Id::parse(c).ok());
        set_current(cx, &pid, first_colour.as_ref().map(|c| (c, 0)));
    }
    Ok(PaletteCreated {
        palette_id: pid.as_str().to_owned(),
        style_ids: styles.iter().map(|(id, _)| id.as_str().to_owned()).collect(),
        colour_ids,
    })
}

// ----- colour.palette.set -------------------------------------------------------------------------------------------

/// How `colour.palette.set` combines the object with the palette.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SetMode {
    /// Update and add; keep what the object does not name.
    #[default]
    Merge,
    /// Also remove styles and swatches the object does not name.
    Replace,
}

/// `colour.palette.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteSetParams {
    /// The palette.
    palette_id: String,
    /// A palette object (03 §12.3); its `id`, when given, is the palette's.
    #[schemars(schema_with = "palette_schema")]
    palette: Value,
    /// Merge or replace.
    #[serde(default)]
    mode: SetMode,
}

/// `{paletteId, created, updated, removed}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteSetResult {
    /// The palette.
    palette_id: String,
    /// Styles and swatches created.
    created: Vec<String>,
    /// Styles and swatches updated.
    updated: Vec<String>,
    /// Styles and swatches removed.
    removed: Vec<String>,
}

#[command(
    id = "colour.palette.set",
    precheck = crate::prechecks::colour_palette_target,
    kind = action,
    label = "Edit Palette",
    scopes = [edit],
    undo = "Edit Palette",
    needs_project,
    example(title = "Add a swatch to Effects by merging a palette object", params = r##"{"paletteId": "palette:\"Effects\"", "palette": {"styles": [{"id": "sty_01K742SG0BHZ6HZ10GCCZF61NC", "name": "Default"}], "swatches": [{"name": "Spark", "kind": "solid", "values": {"sty_01K742SG0BHZ6HZ10GCCZF61NC": {"rgba": "#FFE000FF"}}}]}}"##),
    agent_only = "explicit palette objects are the agent form of editing (03 §16.1 item 3); the window edits a palette through the swatch and style commands it binds",
)]
pub(crate) fn colour_palette_set(cx: &mut Cx, p: PaletteSetParams) -> Result<PaletteSetResult, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let object = with_stored_images(&p.palette, pal);
    let input = cv::palette(&object, "").map_err(|e| invalid_value(&e, "/palette"))?;
    if let Some(given) = &input.id
        && given != pid.as_str()
    {
        return Err(m::bad("/palette/id", "the object's id is not the palette's", json!({ "given": given })));
    }
    let mut created = Vec::new();
    let mut updated = Vec::new();
    let mut removed = Vec::new();
    // Styles: (id, name), the object's keys mapped to ids.
    let mut styles: Vec<(Id, String)> = Vec::new();
    let mut key_of: BTreeMap<String, Id> = BTreeMap::new();
    if p.mode == SetMode::Merge {
        styles.extend(pal.styles().iter().map(|s| (s.id().clone(), s.name().clone())));
    }
    for (i, s) in input.styles.iter().enumerate() {
        let ptr = format!("/palette/styles/{i}/name");
        let n = m::name(&s.name, ObjectType::PaletteStyle, &ptr)?;
        let existing = s.id.as_ref().and_then(|id| pal.styles().iter().find(|x| x.id().as_str() == id));
        let id = match existing {
            Some(x) => {
                if *x.name() != n {
                    updated.push(x.id().as_str().to_owned());
                }
                x.id().clone()
            }
            None => {
                let id = m::new_id(cx, ObjectType::PaletteStyle)?;
                created.push(id.as_str().to_owned());
                id
            }
        };
        key_of.insert(s.id.clone().unwrap_or_else(|| s.name.clone()), id.clone());
        match styles.iter_mut().find(|(x, _)| *x == id) {
            Some(slot) => slot.1 = n,
            None => styles.push((id, n)),
        }
    }
    for (i, (_, n)) in styles.iter().enumerate() {
        if styles[..i].iter().any(|(_, x)| x == n) {
            return Err(m::name_exists("style", n, "/palette/styles"));
        }
    }
    let gone_styles: Vec<Id> =
        pal.styles().iter().map(|s| s.id().clone()).filter(|id| !styles.iter().any(|(x, _)| x == id)).collect();
    removed.extend(gone_styles.iter().map(|s| s.as_str().to_owned()));
    let first_style =
        styles.first().map(|(id, _)| id.clone()).ok_or_else(|| m::bad("/palette/styles", "no style", json!({})))?;
    // Swatches.
    let others: BTreeMap<String, String> = doc
        .palettes()
        .filter(|x| x.id() != &pid)
        .flat_map(|x| x.swatches().iter().map(|s| (s.colour_id().as_str().to_owned(), x.id().as_str().to_owned())))
        .collect();
    let mut out: Vec<Value> = Vec::new();
    let mut named: Vec<Id> = Vec::new();
    let mut new_names = NewNames::default();
    // The texture entries the palette references now (kept as they are when given back).
    let referenced: std::collections::BTreeSet<String> = pal
        .swatches()
        .iter()
        .flat_map(|s| s.values().values())
        .filter_map(|v| match v {
            SwatchValue::Texture(t) => Some(t.image.clone()),
            _ => None,
        })
        .collect();
    // Indexes, so a 65,536-swatch object is not matched quadratically (SI-251).
    let by_id: BTreeMap<&str, usize> =
        pal.swatches().iter().enumerate().map(|(i, s)| (s.colour_id().as_str(), i)).collect();
    new_names.used.extend(pal.swatches().iter().map(|s| s.name().clone()));
    new_names.used.extend(input.swatches.iter().filter_map(|s| s.name.as_deref().map(tt_model::name::normalize)));
    for (i, s) in input.swatches.iter().enumerate() {
        let ptr = format!("/palette/swatches/{i}");
        let SwatchIn { colour_id, name, kind, deformable, values } = s;
        if let Some(c) = colour_id
            && others.contains_key(c)
        {
            return Err(err(
                "colour.invalidValue",
                format!("the colour id `{c}` belongs to another palette"),
                json!({ "pointer": format!("{ptr}/colourId"), "rule": "colourIdInUse", "paletteId": others[c] }),
            ));
        }
        let old = colour_id.as_deref().and_then(|c| by_id.get(c)).and_then(|i| pal.swatches().get(*i));
        if let Some(o) = old
            && (*o.kind() == SwatchKind::Texture) != (*kind == SwatchKind::Texture)
        {
            return Err(err(
                "colour.kindChangeNotAllowed",
                "a texture swatch stays a texture and a colour swatch cannot become one",
                json!({ "pointer": format!("{ptr}/kind") }),
            ));
        }
        let mut vals: IndexMap<Id, SwatchValue> = IndexMap::new();
        for (k, v) in values {
            let Some(id) = key_of.get(k) else { continue };
            let mut v = v.clone();
            intake_value(cx, &mut v, &format!("{ptr}/values/{}", tt_model::pointer::escape(k)), &referenced)?;
            vals.insert(id.clone(), v);
        }
        // Styles the object does not name keep the swatch's value, else take its first given one.
        let fallback = vals.values().next().cloned();
        for (sid, _) in &styles {
            if !vals.contains_key(sid) {
                let keep = old.and_then(|o| o.values().get(sid)).filter(|v| sw_kind_fits(v, *kind)).cloned();
                if let Some(v) = keep.or_else(|| fallback.clone()) {
                    vals.insert(sid.clone(), v);
                }
            }
        }
        let id = match old {
            Some(o) => o.colour_id().clone(),
            None => m::new_id(cx, ObjectType::Swatch)?,
        };
        let name = match name {
            Some(n) => m::name(n, ObjectType::Swatch, &format!("{ptr}/name"))?,
            None => match old {
                Some(o) => o.name().clone(),
                None => new_names.next("New"),
            },
        };
        let deformable = deformable.or(old.map(|o| *o.deformable())).unwrap_or(false);
        let j = sw::new_swatch_json(&id, &name, *kind, deformable, &vals);
        match old {
            Some(o) => {
                if m::swatch_json(o).get("values") != j.get("values")
                    || *o.name() != name
                    || *o.kind() != *kind
                    || *o.deformable() != deformable
                {
                    updated.push(id.as_str().to_owned());
                }
            }
            None => created.push(id.as_str().to_owned()),
        }
        named.push(id);
        out.push(j);
    }
    // Replace (ruling G-17 item 3): the object's list is the palette's, in the object's order; swatches it does not
    // name are removed. Merge keeps the palette's order, updates in place, keeps what the object does not name and
    // appends the new ones in the object's order.
    let named_at: BTreeMap<&Id, usize> = named.iter().enumerate().map(|(i, id)| (id, i)).collect();
    let mut swatches: Vec<Value> = Vec::new();
    let mut order: Vec<&Id> = Vec::new();
    if p.mode == SetMode::Replace {
        removed.extend(
            pal.swatches()
                .iter()
                .filter(|s| !named_at.contains_key(s.colour_id()))
                .map(|s| s.colour_id().as_str().to_owned()),
        );
        order.extend(named.iter());
        swatches = out;
    } else {
        for s in pal.swatches() {
            if let Some(pos) = named_at.get(s.colour_id()) {
                swatches.push(out[*pos].clone());
            } else {
                let mut j = m::swatch_json(s);
                let mut touched = !gone_styles.is_empty();
                let first = s.values().values().next().cloned();
                if let Some(o) = j.get_mut("values").and_then(Value::as_object_mut) {
                    for g in &gone_styles {
                        o.remove(g.as_str());
                    }
                    for (sid, _) in &styles {
                        if !o.contains_key(sid.as_str())
                            && let Some(v) = &first
                        {
                            o.insert(sid.as_str().to_owned(), cv::value_json(v));
                            touched = true;
                        }
                    }
                }
                if touched {
                    updated.push(s.colour_id().as_str().to_owned());
                }
                swatches.push(j);
            }
        }
        for (id, j) in named.iter().zip(out) {
            if !by_id.contains_key(id.as_str()) {
                swatches.push(j);
            }
        }
        order.extend(pal.swatches().iter().map(|s| s.colour_id()));
        order.extend(named.iter().filter(|id| !by_id.contains_key(id.as_str())));
    }
    if swatches.len() > cv::MAX_SWATCHES {
        let e = tt_colour::value::Invalid::bound("", "swatches", cv::MAX_SWATCHES as u64, swatches.len() as u64);
        return Err(invalid_value(&e, "/palette/swatches"));
    }
    let mut pj = m::palette_json(pal);
    if let Some(o) = pj.as_object_mut() {
        o.insert("styles".into(), Value::Array(styles.iter().map(|(id, n)| style_json(id, n)).collect()));
        o.insert("swatches".into(), Value::Array(swatches));
    }
    // An order change alone is a change: one step, event `edited` (ruling G-17 item 3).
    let reordered = !styles.iter().map(|(id, _)| id).eq(pal.styles().iter().map(|s| s.id()))
        || !order.iter().copied().eq(pal.swatches().iter().map(|s| s.colour_id()));
    if created.is_empty() && updated.is_empty() && removed.is_empty() && !reordered {
        return Ok(PaletteSetResult { palette_id: pid.as_str().to_owned(), created, updated, removed });
    }
    let mut changes: Changes = vec![m::replace(&pid, pj)];
    changes.extend(scenes_reassign(&doc, &pid, &gone_styles, &first_style).0);
    cx.patch_entries(changes)?;
    cx.set_label("Edit Palette");
    m::palette_changed(cx, &pid, "edited");
    Ok(PaletteSetResult { palette_id: pid.as_str().to_owned(), created, updated, removed })
}

fn sw_kind_fits(v: &SwatchValue, kind: SwatchKind) -> bool {
    matches!(
        (v, kind),
        (SwatchValue::Solid(_), SwatchKind::Solid)
            | (SwatchValue::Gradient(_), SwatchKind::LinearGradient | SwatchKind::RadialGradient)
            | (SwatchValue::Texture(_), SwatchKind::Texture)
    )
}

// ----- colour.palette.duplicate -------------------------------------------------------------------------------------

/// `colour.palette.duplicate` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteDuplicateParams {
    /// The palette.
    palette_id: String,
    /// Name of the copy (default: the source's, made unique).
    #[serde(default)]
    name: Option<String>,
}

/// `{paletteId, idMap}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteDuplicated {
    /// The copy.
    palette_id: String,
    /// Old id → new id.
    #[schemars(schema_with = "id_map_schema")]
    id_map: Map<String, Value>,
}

#[command(
    id = "colour.palette.duplicate",
    precheck = crate::prechecks::colour_palette_target,
    kind = action,
    label = "Duplicate Palette",
    scopes = [edit],
    undo = "Duplicate Palette",
    needs_project,
    example(title = "Duplicate Main", params = r#"{"paletteId": "palette:\"Main\""}"#),
    gui = "Colour panel menu: Duplicate Palette (M7 C7.1)",
)]
pub(crate) fn colour_palette_duplicate(
    cx: &mut Cx,
    p: PaletteDuplicateParams,
) -> Result<PaletteDuplicated, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    if doc.palettes().count() >= cv::MAX_PALETTES {
        let e = tt_colour::value::Invalid::bound(
            "",
            "palettes",
            cv::MAX_PALETTES as u64,
            doc.palettes().count() as u64 + 1,
        );
        return Err(invalid_value(&e, ""));
    }
    let name = match &p.name {
        Some(n) => palette_name(&doc, Some(n), None)?,
        None => {
            let used = m::palette_names(&doc);
            m::unique(used.iter().map(String::as_str), pal.name())
        }
    };
    let new = m::new_id(cx, ObjectType::Palette)?;
    let mut map = Map::new();
    map.insert(pid.as_str().to_owned(), json!(new.as_str()));
    let mut style_ids: BTreeMap<Id, Id> = BTreeMap::new();
    let mut styles = Vec::new();
    for s in pal.styles() {
        let id = m::new_id(cx, ObjectType::PaletteStyle)?;
        map.insert(s.id().as_str().to_owned(), json!(id.as_str()));
        styles.push(style_json(&id, s.name()));
        style_ids.insert(s.id().clone(), id);
    }
    let mut swatches = Vec::new();
    let mut first_colour = None;
    for s in pal.swatches() {
        let id = m::new_id(cx, ObjectType::Swatch)?;
        map.insert(s.colour_id().as_str().to_owned(), json!(id.as_str()));
        let values: IndexMap<Id, SwatchValue> =
            s.values().iter().filter_map(|(k, v)| style_ids.get(k).map(|n| (n.clone(), v.clone()))).collect();
        swatches.push(sw::new_swatch_json(&id, s.name(), *s.kind(), *s.deformable(), &values));
        if first_colour.is_none() {
            first_colour = Some(id);
        }
    }
    // Inserted after the source in the project's list.
    let at = doc.project().palettes().ids().iter().position(|x| *x == pid).map_or(0, |i| i + 1);
    let mut changes: Changes = vec![
        (
            EntryKey::Project,
            vec![op("add", &format!("/palettes/{at}"), Some(json!({ "id": new.as_str(), "type": "palette" })))],
        ),
        (EntryKey::Palette(new.clone()), vec![op("add", "", Some(palette_obj(&new, &name, styles, swatches)))]),
    ];
    // A palette added later shows its first style in every scene (03 §1.2), a copy too (ruling G-17 item 4).
    let first = pal.styles().first().and_then(|s| style_ids.get(s.id())).cloned();
    changes.extend(m::scene_maps(&doc, |_| {
        first.as_ref().map(|st| vec![op("add", &m::map_pointer(&new), Some(json!(st.as_str())))]).unwrap_or_default()
    }));
    cx.patch_entries(changes)?;
    cx.set_label("Duplicate Palette");
    m::palette_changed(cx, &new, "created");
    set_current(cx, &new, first_colour.as_ref().map(|c| (c, 0)));
    Ok(PaletteDuplicated { palette_id: new.as_str().to_owned(), id_map: map })
}

// ----- colour.palette.rename ----------------------------------------------------------------------------------------

/// `colour.palette.rename` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteRenameParams {
    /// The palette.
    palette_id: String,
    /// The new name.
    name: String,
}

/// `{paletteId, name}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteRenamed {
    /// The palette.
    palette_id: String,
    /// Its name.
    name: String,
}

#[command(
    id = "colour.palette.rename",
    precheck = crate::prechecks::colour_palette_target,
    kind = action,
    label = "Rename Palette",
    scopes = [edit],
    undo = "Rename Palette",
    needs_project,
    example(title = "Rename Effects to FX", params = r#"{"paletteId": "palette:\"Effects\"", "name": "FX"}"#),
    gui = "Colour panel menu: Rename Palette (M7 C7.1)",
)]
pub(crate) fn colour_palette_rename(cx: &mut Cx, p: PaletteRenameParams) -> Result<PaletteRenamed, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let name = palette_name(&doc, Some(&p.name), Some(&pid))?;
    if name != *pal.name() {
        cx.patch_entries(vec![(EntryKey::Palette(pid.clone()), vec![op("replace", "/name", Some(json!(name)))])])?;
        cx.set_label("Rename Palette");
        m::palette_changed(cx, &pid, "renamed");
    }
    Ok(PaletteRenamed { palette_id: pid.as_str().to_owned(), name })
}

// ----- colour.palette.delete ----------------------------------------------------------------------------------------

/// 03 §3.4: the last visible palette is not deleted (one function for the precheck and the handler).
///
/// # Errors
/// `colour.lastPalette`.
pub(crate) fn last_palette(doc: &Document, pid: &Id) -> Result<(), CommandError> {
    let visible = doc.palettes().filter(|x| !*x.hidden()).count();
    if visible <= 1 && doc.palette(pid).is_some_and(|x| !*x.hidden()) {
        return Err(err(
            "colour.lastPalette",
            "the last visible palette cannot be deleted",
            json!({ "pointer": "/paletteId", "paletteId": pid.as_str() }),
        ));
    }
    Ok(())
}

/// 03 §4.4: a palette's only style is not deleted (one function for the precheck and the handler).
///
/// # Errors
/// `colour.lastStyle`.
pub(crate) fn last_style(pal: &Palette) -> Result<(), CommandError> {
    if pal.styles().len() <= 1 {
        return Err(err(
            "colour.lastStyle",
            "a palette's only style cannot be deleted",
            json!({ "pointer": "/styleId", "paletteId": pal.id().as_str() }),
        ));
    }
    Ok(())
}

/// `colour.palette.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteDeleteParams {
    /// The palette.
    palette_id: String,
    /// Delete it and all its styles (without it the call answers `needs_confirmation`).
    #[serde(default)]
    confirm: bool,
}

/// `{deleted, orphanedReferences}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteDeleted {
    /// Deleted.
    deleted: bool,
    /// Uses left pointing at its colours (drawn from their recovery copy, else grey).
    orphaned_references: u64,
}

#[command(
    id = "colour.palette.delete",
    precheck = crate::prechecks::colour_palette_delete,
    kind = action,
    label = "Remove Palette",
    scopes = [edit],
    undo = "Remove Palette",
    needs_project,
    example(title = "Delete the Effects palette", params = r#"{"paletteId": "palette:\"Effects\"", "confirm": true}"#),
    gui = "Colour panel menu: Delete Palette, after the confirmation (M7 C7.1)",
)]
pub(crate) fn colour_palette_delete(cx: &mut Cx, p: PaletteDeleteParams) -> Result<PaletteDeleted, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    last_palette(&doc, &pid)?;
    let usage = sw::usage_counts(cx, &doc)?;
    let count: u64 = pal.swatches().iter().map(|s| usage.get(s.colour_id().as_str()).copied().unwrap_or(0)).sum();
    if !p.confirm {
        return Err(err(
            "colour.needsConfirmation",
            format!("delete the palette `{}` and all its styles? {count} use(s) of its colours remain", pal.name()),
            json!({
                "x-needsConfirmation": true,
                "consequences": { "usageCount": count, "paletteId": pid.as_str(), "styles": pal.styles().len(),
                                  "swatches": pal.swatches().len() },
                "retryWith": { "confirm": true },
            }),
        ));
    }
    let at = doc.project().palettes().ids().iter().position(|x| *x == pid).unwrap_or(0);
    let mut changes: Changes = vec![
        (EntryKey::Project, vec![op("remove", &format!("/palettes/{at}"), None)]),
        (EntryKey::Palette(pid.clone()), vec![op("remove", "", None)]),
    ];
    changes.extend(m::scene_maps(&doc, |s| {
        if s.palette_styles().contains_key(&pid) { vec![op("remove", &m::map_pointer(&pid), None)] } else { Vec::new() }
    }));
    cx.patch_entries(changes)?;
    cx.set_label("Remove Palette");
    m::palette_changed(cx, &pid, "deleted");
    Ok(PaletteDeleted { deleted: true, orphaned_references: count })
}

// ----- colour.palette.select ----------------------------------------------------------------------------------------

/// `colour.palette.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PaletteSelectParams {
    /// The palette.
    palette_id: String,
}

/// `{paletteId, currentColourId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaletteSelected {
    /// The current palette.
    palette_id: String,
    /// Its first swatch, now current (`null` for an empty palette).
    current_colour_id: Option<String>,
}

#[command(
    id = "colour.palette.select",
    precheck = crate::prechecks::colour_palette_target,
    kind = ui,
    label = "Select a palette",
    scopes = [ui],
    needs_project,
    example(title = "Make Effects the current palette", params = r#"{"paletteId": "palette:\"Effects\""}"#),
    gui = "Colour panel: the palette selector (M7 C7.1)",
)]
pub(crate) fn colour_palette_select(cx: &mut Cx, p: PaletteSelectParams) -> Result<PaletteSelected, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let first = pal.swatches().first().map(|s| s.colour_id().clone());
    set_current(cx, &pid, first.as_ref().map(|c| (c, 0)));
    Ok(PaletteSelected { palette_id: pid.as_str().to_owned(), current_colour_id: first.map(|c| c.as_str().to_owned()) })
}

// ----- colour.style.list --------------------------------------------------------------------------------------------

/// `{paletteId}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StyleListParams {
    /// The palette.
    palette_id: String,
}

/// One listed style.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListedStyle {
    /// Style id.
    id: String,
    /// Name.
    name: String,
    /// Index in the palette.
    index: u32,
    /// Scenes whose map selects it, in scene order.
    scene_ids: Vec<String>,
}

/// `{styles}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct StyleListResult {
    /// Styles in order.
    styles: Vec<ListedStyle>,
}

#[command(
    id = "colour.style.list",
    kind = query,
    label = "List styles",
    scopes = [read],
    needs_project,
    example(title = "Main's styles and the scenes using each", params = r#"{"paletteId": "palette:\"Main\""}"#),
    gui = "Colour panel: the style selector (M7 C7.1)",
)]
pub(crate) fn colour_style_list(cx: &mut Cx, p: StyleListParams) -> Result<StyleListResult, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?;
    let pal = doc.palette(&pid).ok_or_else(|| not_found("palette", &p.palette_id, "/paletteId"))?;
    let styles = pal
        .styles()
        .iter()
        .enumerate()
        .map(|(i, s)| ListedStyle {
            id: s.id().as_str().to_owned(),
            name: s.name().clone(),
            index: len_u32(i),
            scene_ids: doc
                .scenes()
                .filter(|sc| scene_style(doc, Some(sc.id()), pal).as_ref() == Some(s.id()))
                .map(|sc| sc.id().as_str().to_owned())
                .collect(),
        })
        .collect();
    Ok(StyleListResult { styles })
}

// ----- colour.style.duplicate ---------------------------------------------------------------------------------------

/// `colour.style.duplicate` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StyleDuplicateParams {
    /// The palette.
    palette_id: String,
    /// The source style (default: the current scene's).
    #[serde(default)]
    style_id: Option<String>,
    /// Name of the copy (default `Style N`).
    #[serde(default)]
    name: Option<String>,
    /// Select the copy for the scene.
    #[serde(default = "yes")]
    select_for_scene: bool,
    /// That scene (default: current).
    #[serde(default)]
    scene_id: Option<String>,
}

/// `{styleId, name}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StyleNamed {
    /// The style.
    style_id: String,
    /// Its name.
    name: String,
}

fn scene_or_current(cx: &Cx, given: Option<&str>) -> Result<Id, CommandError> {
    match given {
        Some(s) => {
            let key = cx.resolve_as(s, ObjectType::Scene).map_err(|_| not_found("scene", s, "/sceneId"))?;
            Ok(Id::parse(&key)?)
        }
        None => {
            cx.app().scene.clone().ok_or_else(|| {
                err("render.noScene", "the project has no current scene", json!({ "pointer": "/sceneId" }))
            })
        }
    }
}

#[command(
    id = "colour.style.duplicate",
    precheck = crate::prechecks::colour_palette_target,
    kind = action,
    label = "Duplicate Style",
    scopes = [edit],
    undo = "Duplicate Style",
    needs_project,
    example(title = "Copy Main's current style as Dusk", params = r#"{"paletteId": "palette:\"Main\"", "name": "Dusk"}"#),
    gui = "Colour panel: the style selector's Duplicate Style (M7 C7.1)",
)]
pub(crate) fn colour_style_duplicate(cx: &mut Cx, p: StyleDuplicateParams) -> Result<StyleNamed, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    if pal.styles().len() >= cv::MAX_STYLES {
        let e = tt_colour::value::Invalid::bound("", "styles", cv::MAX_STYLES as u64, pal.styles().len() as u64 + 1);
        return Err(invalid_value(&e, "/paletteId"));
    }
    let src = m::style_or_current(cx, pal, p.style_id.as_deref(), "/styleId")?;
    let scene = if p.select_for_scene { Some(scene_or_current(cx, p.scene_id.as_deref())?) } else { None };
    let name = style_name(pal, p.name.as_deref(), None)?;
    let id = m::new_id(cx, ObjectType::PaletteStyle)?;
    let mut pj = m::palette_json(pal);
    let at = pal.styles().iter().position(|s| *s.id() == src).map_or(0, |i| i + 1);
    if let Some(list) = pj.get_mut("styles").and_then(Value::as_array_mut) {
        list.insert(at.min(list.len()), style_json(&id, &name));
    }
    if let Some(list) = pj.get_mut("swatches").and_then(Value::as_array_mut) {
        for s in list {
            if let Some(vals) = s.get_mut("values").and_then(Value::as_object_mut)
                && let Some(v) = vals.get(src.as_str()).cloned()
            {
                vals.insert(id.as_str().to_owned(), v);
            }
        }
    }
    let mut changes: Changes = vec![m::replace(&pid, pj)];
    if let Some(sc) = &scene {
        changes
            .push((EntryKey::Scene(sc.clone()), vec![op("replace", &m::map_pointer(&pid), Some(json!(id.as_str())))]));
    }
    cx.patch_entries(changes)?;
    cx.set_label("Duplicate Style");
    m::style_changed(cx, &pid, &id, "created");
    if let Some(sc) = &scene {
        m::scene_style_changed(cx, sc, &pid, &id);
    }
    Ok(StyleNamed { style_id: id.as_str().to_owned(), name })
}

// ----- colour.style.rename ------------------------------------------------------------------------------------------

/// `colour.style.rename` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StyleRenameParams {
    /// The palette.
    palette_id: String,
    /// The style.
    style_id: String,
    /// The new name.
    name: String,
}

#[command(
    id = "colour.style.rename",
    precheck = crate::prechecks::colour_palette_target,
    kind = action,
    label = "Rename Style",
    scopes = [edit],
    undo = "Rename Style",
    needs_project,
    example(title = "Rename Main's Night style to Evening", params = r#"{"paletteId": "palette:\"Main\"", "styleId": "palette:\"Main\"/style:\"Night\"", "name": "Evening"}"#),
    gui = "Colour panel: the style selector's Rename Style (M7 C7.1)",
)]
pub(crate) fn colour_style_rename(cx: &mut Cx, p: StyleRenameParams) -> Result<StyleNamed, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let sid = m::style_ref(cx, pal, &p.style_id, "/styleId")?;
    let name = style_name(pal, Some(&p.name), Some(&sid))?;
    let i = pal.styles().iter().position(|s| *s.id() == sid).unwrap_or(0);
    if pal.styles().get(i).is_some_and(|s| *s.name() != name) {
        cx.patch_entries(vec![(
            EntryKey::Palette(pid.clone()),
            vec![op("replace", &format!("/styles/{i}/name"), Some(json!(name)))],
        )])?;
        cx.set_label("Rename Style");
        m::style_changed(cx, &pid, &sid, "renamed");
    }
    Ok(StyleNamed { style_id: sid.as_str().to_owned(), name })
}

// ----- colour.style.delete ------------------------------------------------------------------------------------------

/// `colour.style.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StyleDeleteParams {
    /// The palette.
    palette_id: String,
    /// The style.
    style_id: String,
    /// The style scenes that used it take (default: the first remaining).
    #[serde(default)]
    replacement_style_id: Option<String>,
}

/// `{reassignedSceneIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StyleDeleted {
    /// Scenes now on the replacement style.
    reassigned_scene_ids: Vec<String>,
}

#[command(
    id = "colour.style.delete",
    precheck = crate::prechecks::colour_style_delete,
    kind = action,
    label = "Delete Style",
    scopes = [edit],
    undo = "Delete Style",
    needs_project,
    example(title = "Delete Main's Night style", params = r#"{"paletteId": "palette:\"Main\"", "styleId": "palette:\"Main\"/style:\"Night\""}"#),
    gui = "Colour panel: the style selector's Delete Style (M7 C7.1)",
)]
pub(crate) fn colour_style_delete(cx: &mut Cx, p: StyleDeleteParams) -> Result<StyleDeleted, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let sid = m::style_ref(cx, pal, &p.style_id, "/styleId")?;
    last_style(pal)?;
    let to = match &p.replacement_style_id {
        Some(r) => {
            let t = m::style_ref(cx, pal, r, "/replacementStyleId")?;
            if t == sid {
                return Err(m::bad("/replacementStyleId", "a style cannot replace itself", json!({})));
            }
            t
        }
        None => pal
            .styles()
            .iter()
            .map(|s| s.id().clone())
            .find(|s| *s != sid)
            .ok_or_else(|| not_found("style", "@first", "/replacementStyleId"))?,
    };
    let mut pj = m::palette_json(pal);
    if let Some(list) = pj.get_mut("styles").and_then(Value::as_array_mut) {
        list.retain(|s| s.get("id").and_then(Value::as_str) != Some(sid.as_str()));
    }
    if let Some(list) = pj.get_mut("swatches").and_then(Value::as_array_mut) {
        for s in list {
            if let Some(vals) = s.get_mut("values").and_then(Value::as_object_mut) {
                vals.remove(sid.as_str());
            }
        }
    }
    let (scene_changes, moved) = scenes_reassign(&doc, &pid, std::slice::from_ref(&sid), &to);
    let mut changes: Changes = vec![m::replace(&pid, pj)];
    changes.extend(scene_changes);
    cx.patch_entries(changes)?;
    cx.set_label("Delete Style");
    m::style_changed(cx, &pid, &sid, "deleted");
    for s in &moved {
        if let Ok(sc) = Id::parse(s) {
            m::scene_style_changed(cx, &sc, &pid, &to);
        }
    }
    Ok(StyleDeleted { reassigned_scene_ids: moved })
}

// ----- colour.style.select ------------------------------------------------------------------------------------------

/// `colour.style.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StyleSelectParams {
    /// The palette.
    palette_id: String,
    /// The style.
    style_id: String,
    /// The scene (default: current).
    #[serde(default)]
    scene_id: Option<String>,
}

/// `{sceneId, paletteId, styleId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StyleSelected {
    /// The scene.
    scene_id: String,
    /// The palette.
    palette_id: String,
    /// The style now selected.
    style_id: String,
}

#[command(
    id = "colour.style.select",
    precheck = crate::prechecks::colour_style_select,
    kind = action,
    label = "Style Change",
    scopes = [edit],
    undo = "Style Change",
    needs_project,
    example(title = "Show the current scene in Main's Night style", params = r#"{"paletteId": "palette:\"Main\"", "styleId": "palette:\"Main\"/style:\"Night\""}"#),
    gui = "Colour panel: the style selector (M7 C7.1)",
)]
pub(crate) fn colour_style_select(cx: &mut Cx, p: StyleSelectParams) -> Result<StyleSelected, CommandError> {
    let pid = palette_ref(cx, &p.palette_id, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = doc.palette(&pid).ok_or_else(|| not_found("palette", &p.palette_id, "/paletteId"))?;
    let sid = m::style_ref(cx, pal, &p.style_id, "/styleId")?;
    let scene = scene_or_current(cx, p.scene_id.as_deref())?;
    let sc = doc.scene(&scene).ok_or_else(|| not_found("scene", scene.as_str(), "/sceneId"))?;
    if sc.palette_styles().get(&pid) != Some(&sid) {
        let kind = if sc.palette_styles().contains_key(&pid) { "replace" } else { "add" };
        cx.patch_entries(vec![(
            EntryKey::Scene(scene.clone()),
            vec![op(kind, &m::map_pointer(&pid), Some(json!(sid.as_str())))],
        )])?;
        cx.set_label("Style Change");
        m::scene_style_changed(cx, &scene, &pid, &sid);
    }
    Ok(StyleSelected {
        scene_id: scene.as_str().to_owned(),
        palette_id: pid.as_str().to_owned(),
        style_id: sid.as_str().to_owned(),
    })
}
