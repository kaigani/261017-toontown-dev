//! Tint Offset and Tint Blend over a style (03 §4.5, §4.6, §16.3; M7 C7.1a, design note 1 §4.5):
//! `colour.tintOffset.apply` and `colour.tintBlend.apply`.
//!
//! Every solid swatch and every gradient stop of the target style is changed by `tt-colour`'s maths; texture swatches
//! are left as they are. `dryRun` answers the same `changed` list and changes nothing, so the dialog's live preview and
//! its commit are one computation.

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_colour::tint;
use tt_colour::value as cv;
use tt_model::document::EntryKey;
use tt_model::entities::palette::{GradientValue, SolidValue, SwatchValue};
use tt_model::value::Colour;
use tt_registry::{CommandError, command};

use super::colour_model::{self as m, editable, palette_or_current, style_or_current};
use super::draw::op;
use crate::cx::Cx;

/// One changed swatch.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Changed {
    /// The colour.
    colour_id: String,
    /// Its value in the style before (03 §12.3).
    #[schemars(schema_with = "super::colour_swatch::value_schema")]
    before: Value,
    /// After.
    #[schemars(schema_with = "super::colour_swatch::value_schema")]
    after: Value,
}

/// `{changed}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct TintResult {
    /// The swatches whose value changes, in palette order.
    changed: Vec<Changed>,
}

fn channels_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "minimum": -255, "maximum": 255, "default": 0 })
}

/// Applies `f` to every solid colour and gradient stop of a style, stages the palette and emits the event.
fn apply(
    cx: &mut Cx,
    palette: Option<&str>,
    style: Option<&str>,
    dry_run: bool,
    label: &'static str,
    f: &dyn Fn([u8; 4]) -> [u8; 4],
) -> Result<TintResult, CommandError> {
    let pid = palette_or_current(cx, palette, "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let sid = style_or_current(cx, pal, style, "/styleId")?;
    let on = |c: Colour| {
        let [r, g, b, a] = f(c.channels());
        Colour::rgba(r, g, b, a)
    };
    let mut changed = Vec::new();
    let mut ops = Vec::new();
    for (i, s) in pal.swatches().iter().enumerate() {
        let Some(v) = s.values().get(&sid) else { continue };
        let after = match v {
            SwatchValue::Solid(x) => SwatchValue::Solid(SolidValue { rgba: on(x.rgba) }),
            SwatchValue::Gradient(g) => {
                let mut stops = g.stops.clone();
                for st in &mut stops {
                    st.rgba = on(st.rgba);
                }
                SwatchValue::Gradient(GradientValue { stops })
            }
            SwatchValue::Texture(_) => continue,
        };
        if after != *v {
            let aj = cv::value_json(&after);
            ops.push(op(
                "replace",
                &format!("/swatches/{i}/values/{}", tt_model::pointer::escape(sid.as_str())),
                Some(aj.clone()),
            ));
            changed.push(Changed {
                colour_id: s.colour_id().as_str().to_owned(),
                before: cv::value_json(v),
                after: aj,
            });
        }
    }
    if !dry_run && !ops.is_empty() {
        cx.patch_entries(vec![(EntryKey::Palette(pid.clone()), ops)])?;
        cx.set_label(label);
        m::style_changed(cx, &pid, &sid, "tinted");
    }
    Ok(TintResult { changed })
}

/// Tint Offset's mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ModeParam {
    /// Red, green and blue.
    #[default]
    Rgb,
    /// Hue, saturation and brightness.
    Hsb,
}

/// `colour.tintOffset.apply` parameters (03 §16.3).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct OffsetParams {
    /// The palette (default: current).
    #[serde(default)]
    palette_id: Option<String>,
    /// The style (default: the current scene's).
    #[serde(default)]
    style_id: Option<String>,
    /// Which offsets apply.
    #[serde(default)]
    mode: ModeParam,
    /// Red offset.
    #[serde(default)]
    #[schemars(schema_with = "channels_schema")]
    red: i32,
    /// Green offset.
    #[serde(default)]
    #[schemars(schema_with = "channels_schema")]
    green: i32,
    /// Blue offset.
    #[serde(default)]
    #[schemars(schema_with = "channels_schema")]
    blue: i32,
    /// Hue offset in degrees.
    #[serde(default)]
    #[schemars(range(min = -360.0, max = 360.0))]
    hue: f64,
    /// Saturation offset in percentage points.
    #[serde(default)]
    #[schemars(range(min = -100.0, max = 100.0))]
    saturation: f64,
    /// Brightness offset in percentage points.
    #[serde(default)]
    #[schemars(range(min = -100.0, max = 100.0))]
    brightness: f64,
    /// Alpha offset.
    #[serde(default)]
    #[schemars(schema_with = "channels_schema")]
    alpha: i32,
    /// Share of the offsets applied, 0 to 100.
    #[serde(default = "hundred")]
    #[schemars(range(min = 0.0, max = 100.0))]
    blending: f64,
    /// Answer the changes without making them.
    #[serde(default)]
    dry_run: bool,
}

fn hundred() -> f64 {
    100.0
}

fn fifty() -> f64 {
    50.0
}

/// The parameter ranges of 03 §16.3, held by the handler too (the argument sweep; F-127).
fn range(pointer: &str, v: f64, lo: f64, hi: f64) -> Result<(), CommandError> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(m::bad(pointer, format!("{v} is outside {lo} to {hi}"), json!({ "minimum": lo, "maximum": hi })))
    }
}

#[command(
    id = "colour.tintOffset.apply",
    precheck = crate::prechecks::colour_palette_or_current_target,
    kind = action,
    label = "Offset Style",
    scopes = [edit],
    undo = "Offset Style",
    needs_project,
    example(title = "Darken Main's current style", params = r#"{"paletteId": "palette:\"Main\"", "red": -40, "green": -40, "blue": -40}"#),
    example(title = "Preview a hue shift of Main's Night style", params = r#"{"paletteId": "palette:\"Main\"", "styleId": "palette:\"Main\"/style:\"Night\"", "mode": "hsb", "hue": 30, "dryRun": true}"#),
    gui = "Colour panel menu: Tint Offset, its dialog's OK (M7 C7.1)",
)]
pub(crate) fn colour_tint_offset_apply(cx: &mut Cx, p: OffsetParams) -> Result<TintResult, CommandError> {
    for (ptr, v) in [("/red", p.red), ("/green", p.green), ("/blue", p.blue), ("/alpha", p.alpha)] {
        range(ptr, f64::from(v), -255.0, 255.0)?;
    }
    range("/hue", p.hue, -360.0, 360.0)?;
    range("/saturation", p.saturation, -100.0, 100.0)?;
    range("/brightness", p.brightness, -100.0, 100.0)?;
    range("/blending", p.blending, 0.0, 100.0)?;
    let o = tint::Offset {
        mode: match p.mode {
            ModeParam::Rgb => tint::Mode::Rgb,
            ModeParam::Hsb => tint::Mode::Hsb,
        },
        red: p.red,
        green: p.green,
        blue: p.blue,
        hue: p.hue,
        saturation: p.saturation,
        brightness: p.brightness,
        alpha: p.alpha,
        blending: p.blending,
    };
    apply(cx, p.palette_id.as_deref(), p.style_id.as_deref(), p.dry_run, "Offset Style", &|c| tint::offset(c, &o))
}

/// `colour.tintBlend.apply` parameters (03 §16.3).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BlendParams {
    /// The palette (default: current).
    #[serde(default)]
    palette_id: Option<String>,
    /// The style (default: the current scene's).
    #[serde(default)]
    style_id: Option<String>,
    /// The colour blended in.
    #[serde(default = "black")]
    colour: Colour,
    /// How much of it, 0 to 100.
    #[serde(default = "fifty")]
    #[schemars(range(min = 0.0, max = 100.0))]
    blending: f64,
    /// Answer the changes without making them.
    #[serde(default)]
    dry_run: bool,
}

fn black() -> Colour {
    Colour::BLACK
}

#[command(
    id = "colour.tintBlend.apply",
    precheck = crate::prechecks::colour_palette_or_current_target,
    kind = action,
    label = "Blend Style",
    scopes = [edit],
    undo = "Blend Style",
    needs_project,
    example(title = "Blend a quarter of dark blue into Main's current style", params = r##"{"paletteId": "palette:\"Main\"", "colour": "#102060FF", "blending": 25}"##),
    gui = "Colour panel menu: Tint Blend, its dialog's OK (M7 C7.1)",
)]
pub(crate) fn colour_tint_blend_apply(cx: &mut Cx, p: BlendParams) -> Result<TintResult, CommandError> {
    range("/blending", p.blending, 0.0, 100.0)?;
    let colour = p.colour.channels();
    let blending = p.blending;
    apply(cx, p.palette_id.as_deref(), p.style_id.as_deref(), p.dry_run, "Blend Style", &|c| {
        tint::blend(c, colour, blending)
    })
}
