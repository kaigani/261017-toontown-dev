//! The blocks of a particle effect (06 §3.8.2, §3.8.3, §8.4; design note reviews/M7-design-particles.md §4; M7 C7.3a):
//! reading, adding, removing and setting them. The rules of the list are in [`super::fx_blocks`]; a block's keyframed
//! values are the `fx.params.*` and `fx.keyframe.*` commands'.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::exposure as x;
use tt_fx::types::{Kind, cap, variants};
use tt_model::document::EntryKey;
use tt_model::entities::effect::{BlockStatic, DynamicParam, ParticleType, StoredType};
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, codes, command};

use super::fx::{FRAMES, ranged};
use super::fx_block_values as values;
use super::fx_blocks::{Block, Blocks, Changed, Dropped};
use super::fx_params::{BLOCK_FIXED, BLOCK_VALUES, Domain, FxType, Param};
use super::fx_preset::Preset;
use super::fx_preset_block as preset;
use super::fx_values::{effect_id, wrong_type};
use super::timing::{Budget, Changes, element, err, internal, op, to_json};
use crate::cx::Cx;
use crate::sprites;

/// Frames a block added after the last one has, when the scene is long enough.
const APPENDED: u32 = 24;
/// The seeds a block may have.
const SEEDS: (i64, i64) = (0, u32::MAX as i64);
/// The most blocks an effect may have.
const MAX_BLOCKS: usize = 1000;
/// The longest pre-roll, in frames (06 §3.8.3).
const PRE_ROLL: i64 = 999;

// ----- reading and storing ------------------------------------------------------------------------------------------

/// An effect with its blocks and one of them.
pub(crate) struct Open {
    pub effect: Id,
    pub ty: FxType,
    pub blocks: Blocks,
    pub at: usize,
}

impl Open {
    /// The block the call is about.
    ///
    /// # Errors
    /// `internal`: the place was found in the list.
    pub(crate) fn block(&self) -> Result<&Block, CommandError> {
        self.blocks.list.get(self.at).ok_or_else(|| internal("block"))
    }

    pub(crate) fn block_mut(&mut self) -> Result<&mut Block, CommandError> {
        self.blocks.list.get_mut(self.at).ok_or_else(|| internal("block"))
    }

    pub(crate) fn out(&self) -> Result<BlockOut, CommandError> {
        BlockOut::of(self.block()?, self.at)
    }
}

/// A particle effect with its blocks.
///
/// # Errors
/// `fx.notFound`; `fx.wrongType` for an effect of another type.
pub(crate) fn open_effect(cx: &Cx, r: &str, pointer: &str) -> Result<(Id, FxType, Blocks), CommandError> {
    let (id, ty) = effect_id(cx, r, pointer)?;
    if !ty.is_particles() {
        return Err(wrong_type(ty, pointer, "only particle effects have blocks"));
    }
    let blocks = Blocks::read(element(cx.document()?, &id)?.blocks().as_ref())?;
    Ok((id, ty, blocks))
}

/// A block by its reference.
///
/// # Errors
/// `fx.notFound`.
pub(crate) fn open_block(cx: &Cx, r: &str, pointer: &str) -> Result<Open, CommandError> {
    let missing = || err("fx.notFound", format!("no block `{r}`"), json!({ "pointer": pointer, "ref": r }));
    let key = cx.resolve_as(r, ObjectType::ParticleBlock).map_err(|_| missing())?;
    let doc = cx.document()?;
    let Some(EntryKey::Element(effect)) = doc.locate(&key).map(|l| l.entry.clone()) else { return Err(missing()) };
    let e = element(doc, &effect)?;
    let ty = FxType::of(*e.element_type()).ok_or_else(missing)?;
    let blocks = Blocks::read(e.blocks().as_ref())?;
    let at = blocks.list.iter().position(|b| b.id.as_str() == key).ok_or_else(missing)?;
    Ok(Open { effect, ty, blocks, at })
}

/// The block of an effect that shows a frame.
pub(crate) fn open_at(cx: &Cx, effect: &str, frame: i64) -> Result<Open, CommandError> {
    let (id, ty, blocks) = open_effect(cx, effect, "/effectId")?;
    let at = blocks.at(frame).ok_or_else(|| outside(&blocks, frame))?;
    Ok(Open { effect: id, ty, blocks, at })
}

fn outside(blocks: &Blocks, frame: i64) -> CommandError {
    let (first, last) = blocks.span().unwrap_or((0, 0));
    err(
        "fx.frameOutsideSpan",
        format!("frame {frame} is outside the effect's frames {first} to {last}"),
        json!({ "pointer": "/frame", "frame": frame, "startFrame": first, "endFrame": last }),
    )
}

/// Stores an effect's blocks with the bar that is their union, and says what went and what changed by it.
///
/// # Errors
/// `cell.frameOutOfRange` past the last frame a bar may have; the staging's refusals.
pub(crate) fn store(cx: &mut Cx, effect: &Id, blocks: &Blocks) -> Result<(), CommandError> {
    let doc = cx.document()?.clone();
    let e = element(&doc, effect)?;
    let mut ops = record_ops(e, blocks)?;
    let mut moved = false;
    if let Some((first, last)) = blocks.span() {
        in_scene(first, last)?;
        for (path, was, now) in
            [("/start", *e.start(), first), ("/duration", *e.duration(), last.saturating_sub(first) + 1)]
        {
            if was != Some(now) {
                ops.push(op("replace", path, Some(json!(now))));
                moved = true;
            }
        }
    }
    let mut changes = Changes::default();
    changes.push(EntryKey::Element(effect.clone()), ops);
    changes.stage(cx)?;
    preset::install_new(cx, &Blocks::read(e.blocks().as_ref())?, blocks)?;
    if moved {
        super::element::state_by_scene(cx, &doc, std::slice::from_ref(effect), "timing");
    }
    announce(cx, blocks);
    Ok(())
}

/// The change of the stored list; none where it is the same.
pub(crate) fn record_ops(
    e: &tt_model::entities::element::Element,
    blocks: &Blocks,
) -> Result<Vec<tt_model::change::PatchOp>, CommandError> {
    if Blocks::read(e.blocks().as_ref())?.list == blocks.list {
        return Ok(Vec::new());
    }
    Ok(vec![op("add", "/blocks", Some(blocks.records()?))])
}

/// The blocks of a particle effect whose bar becomes `(start, duration)`. The whole bar moved takes every block with it;
/// a new length is the last block's, its keyframes in proportion with `scale`. With `left` the bar's left end was moved:
/// the first block's first frame (G-31 condition 2).
///
/// # Errors
/// `fx.valueBelowMinimum` where the block at that end would have no frame left: a block is removed by name.
pub(crate) fn retimed(
    e: &tt_model::entities::element::Element,
    (start, duration): (u32, u32),
    left: bool,
    scale: bool,
) -> Result<Blocks, CommandError> {
    let mut blocks = Blocks::read(e.blocks().as_ref())?;
    let Some((first, last)) = blocks.span() else { return Ok(blocks) };
    let end = blocks.list.len().saturating_sub(1);
    let none_left = |b: &Block, frames: i64| {
        err(
            "fx.valueBelowMinimum",
            format!("the block at that end would have {frames} frames; a block has at least 1"),
            json!({ "pointer": "/duration", "param": "duration", "value": frames, "min": 1, "blockId": b.id.as_str() }),
        )
        .hint("fx.block.remove takes a block away")
    };
    if left {
        if let Some(b) = blocks.list.first().filter(|b| start > b.last()) {
            return Err(none_left(b, i64::from(b.last()) - i64::from(start) + 1));
        }
        blocks.start_at(0, start);
        return Ok(blocks);
    }
    blocks.shift(i64::from(start) - i64::from(first));
    let by = i64::from(duration) - (i64::from(last) - i64::from(first) + 1);
    if by != 0
        && let Some(b) = blocks.list.last()
    {
        let frames = i64::from(b.fixed.duration) + by;
        match u32::try_from(frames) {
            Ok(n) if n >= 1 => blocks.resize(end, n, scale),
            _ => return Err(none_left(b, frames)),
        }
    }
    Ok(blocks)
}

fn in_scene(first: u32, last: u32) -> Result<(), CommandError> {
    if first >= 1 && last as usize <= x::MAX_FRAMES {
        return Ok(());
    }
    Err(err(
        "cell.frameOutOfRange",
        format!("the blocks would span frames {first}-{last}; bars lie within 1-{}", x::MAX_FRAMES),
        json!({ "start": first, "end": last }),
    ))
}

/// The warnings of a change of blocks (G-31 conditions 1 and 2).
pub(crate) fn announce(cx: &mut Cx, blocks: &Blocks) {
    let mut gone: BTreeMap<&Id, Vec<u32>> = BTreeMap::new();
    for Dropped { block, frames } in &blocks.dropped {
        gone.entry(block).or_default().extend(frames);
    }
    for (block, frames) in gone {
        let list = frames.iter().take(20).map(u32::to_string).collect::<Vec<_>>().join(", ");
        let more = if frames.len() > 20 { " and later ones" } else { "" };
        cx.warn(
            "fx.keyframesDropped",
            format!("the block lost its keyframes at frames {list}{more}"),
            vec![block.as_str().to_owned()],
        );
    }
    let mut why: Vec<(&Id, Vec<&str>)> = Vec::new();
    for (block, c) in &blocks.changed {
        let reason = match c {
            Changed::EarlierStart => "its simulation starts at another frame",
            Changed::Index => "its place among the effect's blocks, which its random choices depend on, is another one",
        };
        match why.iter_mut().find(|(b, _)| *b == block) {
            Some((_, list)) if !list.contains(&reason) => list.push(reason),
            Some(_) => {}
            None => why.push((block, vec![reason])),
        }
    }
    for (block, reasons) in why {
        cx.warn(
            "fx.blockPictureChanged",
            format!("the block's picture changes: {}", reasons.join("; ")),
            vec![block.as_str().to_owned()],
        );
    }
}

/// A new seed, from the transaction's own stream of ids: the same document and call give the same one (11 P7).
pub(crate) fn new_seed(cx: &mut Cx) -> Result<u32, CommandError> {
    let id = cx.new_id(ObjectType::ParticleBlock)?;
    let h = id
        .as_str()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    Ok(((h >> 32) ^ (h & 0xffff_ffff)) as u32)
}

/// A block of an effect type's first particle type over a bar: what a new particle effect has.
pub(crate) fn first_block(cx: &mut Cx, ty: FxType, first: u32, duration: u32) -> Result<Block, CommandError> {
    let of = *ty.particle_types().first().ok_or_else(|| internal("a particle effect without types"))?;
    let kind = Kind::new(of, None).ok_or_else(|| internal("a type without a default variant"))?;
    let id = cx.new_id(ObjectType::ParticleBlock)?;
    let seed = new_seed(cx)?;
    Ok(Block::new(id, kind, seed, first, duration))
}

/// A particle type by its name, of either effect type.
///
/// # Errors
/// `fx.particleTypeInvalid`.
pub(crate) fn particle_type_named(name: &str, at: &str) -> Result<ParticleType, CommandError> {
    serde_json::from_value::<ParticleType>(json!(name)).map_err(|_| {
        let known = tt_fx::types::TYPES;
        err(
            "fx.particleTypeInvalid",
            format!("no particle type `{name}`"),
            json!({ "pointer": at, "particleType": name, "known": known }),
        )
    })
}

/// A particle type and variant a call names for an effect.
///
/// # Errors
/// `fx.particleTypeInvalid`, `fx.variantInvalid`.
pub(crate) fn kind_of(ty: FxType, name: &str, variant: Option<&str>, at: &str) -> Result<Kind, CommandError> {
    let known = ty.particle_types();
    let of =
        serde_json::from_value::<ParticleType>(json!(name)).ok().filter(|t| known.contains(t)).ok_or_else(|| {
            err(
                "fx.particleTypeInvalid",
                format!("{} has no particle type `{name}`", ty.display_name()),
                json!({ "pointer": format!("{at}/type"), "particleType": name, "known": known }),
            )
        })?;
    variant_of(of, variant, at)
}

fn variant_of(of: ParticleType, variant: Option<&str>, at: &str) -> Result<Kind, CommandError> {
    Kind::new(of, variant).ok_or_else(|| {
        err(
            "fx.variantInvalid",
            format!("that particle type has no variant `{}`", variant.unwrap_or_default()),
            json!({ "pointer": format!("{at}/variant"), "variant": variant, "particleType": of, "known": variants(of) }),
        )
    })
}

// ----- shapes -------------------------------------------------------------------------------------------------------

/// A particle block (06 §8.4). Its frames are scene frames.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BlockOut {
    /// The block.
    id: String,
    /// Its place in the effect, 0 the first.
    index: u32,
    /// The particle type, one of `fx.types.list`'s; of a block that another version made, the name the file has.
    #[serde(rename = "type")]
    #[schemars(with = "String")]
    ty: StoredType,
    /// The variant; `null` for a type without variants.
    variant: Option<String>,
    /// The preset it was last given; `null` for none.
    preset_id: Option<String>,
    /// What its random choices come from.
    seed: u32,
    /// The built-in artwork; `null` for the type's own.
    sprite_set_id: Option<String>,
    /// The values that are the same for the whole block.
    #[serde(rename = "static")]
    fixed: BlockStatic,
    /// The values that take keyframes: `{value}`, or `{keyframes: [{frame, value}]}`.
    dynamic: BTreeMap<String, DynamicParam>,
}

impl BlockOut {
    /// Whether a value has a keyframe.
    pub(crate) fn animated(&self) -> bool {
        self.dynamic.values().any(|p| matches!(p, DynamicParam::Keyframes { .. }))
    }

    pub(crate) fn of(b: &Block, index: usize) -> Result<Self, CommandError> {
        Ok(Self {
            id: b.id.as_str().to_owned(),
            index: u32::try_from(index).map_err(internal)?,
            ty: b.ty.clone(),
            variant: b.variant.clone(),
            preset_id: b.preset.clone(),
            seed: b.seed,
            sprite_set_id: b.sprites.clone(),
            fixed: b.fixed.clone(),
            dynamic: b.dynamic.clone(),
        })
    }
}

/// A block of `fx.block.list`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BlockSummary {
    /// The block.
    id: String,
    /// Its place in the effect, 0 the first.
    index: u32,
    /// The particle type, one of `fx.types.list`'s; of a block that another version made, the name the file has.
    #[serde(rename = "type")]
    #[schemars(with = "String")]
    ty: StoredType,
    /// The variant; `null` for a type without variants.
    variant: Option<String>,
    /// The preset it was last given; `null` for none.
    preset_id: Option<String>,
    /// What its random choices come from.
    seed: u32,
    /// Its first scene frame.
    first_frame: u32,
    /// Its frames.
    duration: u32,
    /// Whether a value has a keyframe.
    animated: bool,
}

/// `{block}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct BlockResult {
    /// The block now.
    block: BlockOut,
}

/// A block of `fx.create`: a block (06 §8.4) without its `id` and `index`, every member optional.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BlockSpec {
    /// The particle type (default: the effect type's first).
    #[serde(default, rename = "type")]
    ty: Option<String>,
    /// The variant (default: the type's).
    #[serde(default)]
    variant: Option<String>,
    /// A preset to start from: it sets the type and the variant, and the other members stand over its own.
    #[serde(default)]
    preset_id: Option<String>,
    /// The seed, 0 to 4294967295 (default: a new one).
    #[serde(default)]
    seed: Option<i64>,
    /// Built-in artwork of the type.
    #[serde(default)]
    sprite_set_id: Option<String>,
    /// Settings by name. `duration` is 24 frames by default, for the last block what is left of the call's `duration`;
    /// `firstFrame` follows from the blocks before.
    #[serde(default, rename = "static")]
    fixed: Map<String, Value>,
    /// Keyframed values by name: a number, `{value}` or `{keyframes: [{frame, value}]}` in scene frames.
    #[serde(default)]
    dynamic: Map<String, Value>,
}

fn too_many(pointer: &str, count: usize) -> CommandError {
    err(
        "doc.limitExceeded",
        format!("an effect has at most {MAX_BLOCKS} blocks"),
        json!({ "pointer": pointer, "count": count, "maximum": MAX_BLOCKS }),
    )
}

/// A checked block of `fx.create`.
#[derive(Debug)]
pub(crate) struct Laid {
    kind: Kind,
    length: u32,
    preset: Option<Preset>,
}

/// The length of each block of `fx.create` and of all of them: `total` when the call gives one.
///
/// # Errors
/// `doc.limitExceeded`; the refusals of `fx.block.set` for the frames; `arg.invalid` where they do not add up.
pub(crate) fn laid_out(
    cx: &Cx,
    specs: &[BlockSpec],
    ty: FxType,
    start: u32,
    total: Option<u32>,
) -> Result<(Vec<Laid>, u32), CommandError> {
    let bad = |at: String, why: String| err(codes::ARG_INVALID, why, json!({ "pointer": at }));
    if specs.is_empty() {
        return Err(bad("/blocks".to_owned(), "a particle effect has at least one block".to_owned()));
    }
    if specs.len() > MAX_BLOCKS {
        return Err(too_many("/blocks", specs.len()));
    }
    let default = ty.particle_types().first().map(to_json).transpose()?.unwrap_or_default();
    let mut out: Vec<Laid> = Vec::with_capacity(specs.len());
    let mut used: u32 = 0;
    for (i, s) in specs.iter().enumerate() {
        let at = format!("/blocks/{i}");
        let (preset, kind) = match &s.preset_id {
            Some(id) => {
                let (p, kind) = preset::named(cx, id, ty, (s.ty.as_deref(), s.variant.as_deref()), &at)?;
                (Some(p), kind)
            }
            None => {
                let name = s.ty.as_deref().or(default.as_str()).unwrap_or_default();
                (None, kind_of(ty, name, s.variant.as_deref(), &at)?)
            }
        };
        if let Some(id) = &s.sprite_set_id {
            sprite_set(&json!(id), kind.ty(), &format!("{at}/spriteSetId"))?;
        }
        s.seed.map_or(Ok(()), |v| ranged("seed", v, SEEDS)).map_err(|mut e| {
            e.details["pointer"] = json!(format!("{at}/seed"));
            e
        })?;
        let first = start.saturating_add(used);
        let frames = format!("{at}/static/duration");
        let length = match s.fixed.get("duration") {
            Some(v) => {
                let v = fixed_param("duration", &frames)?.check(v, false, &mut Vec::new(), &frames)?;
                v.as_u64().and_then(|v| u32::try_from(v).ok()).ok_or_else(|| internal("a whole number"))?
            }
            None if i + 1 == specs.len() => total.map_or(APPENDED, |t| t.saturating_sub(used)).max(1),
            None => APPENDED,
        };
        if s.fixed.get("firstFrame").is_some_and(|v| v.as_f64() != Some(f64::from(first))) {
            return Err(bad(
                format!("{at}/static/firstFrame"),
                format!("the blocks are consecutive: this one starts at frame {first}"),
            ));
        }
        used = used.saturating_add(length);
        out.push(Laid { kind, length, preset });
    }
    if total.is_some_and(|t| t != used) {
        return Err(bad("/duration".to_owned(), format!("the blocks have {used} frames together")));
    }
    in_scene(start, start.saturating_add(used).saturating_sub(1))?;
    Ok((out, used))
}

/// The blocks `fx.create` is given, with ids and seeds of their own.
///
/// # Errors
/// [`laid_out`]'s and those of `fx.params.set`.
pub(crate) fn from_specs(
    cx: &mut Cx,
    specs: &[BlockSpec],
    ty: FxType,
    start: u32,
    budget: &mut Budget,
) -> Result<Blocks, CommandError> {
    let (laid, _) = laid_out(cx, specs, ty, start, None)?;
    let mut first = start;
    let mut blocks = Blocks::default();
    for ((s, Laid { kind, length, preset }), i) in specs.iter().zip(laid).zip(0..) {
        let id = cx.new_id(ObjectType::ParticleBlock)?;
        let seed = match s.seed {
            Some(v) => u32::try_from(v).map_err(internal)?,
            None => new_seed(cx)?,
        };
        let mut b = Block::new(id.clone(), kind, seed, first, length);
        if let Some(p) = &preset {
            preset::put(&mut b, p)?;
            if s.seed.is_some() {
                b.seed = seed;
            }
        }
        if s.sprite_set_id.is_some() {
            b.sprites.clone_from(&s.sprite_set_id);
        }
        // By itself, so the frames it is given cannot move its neighbours.
        let mut open = Open { effect: id, ty, blocks: Blocks { list: vec![b], ..Blocks::default() }, at: 0 };
        let fixed: Map<String, Value> = s
            .fixed
            .iter()
            .filter(|(k, _)| *k != "firstFrame" && *k != "duration")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        apply_fixed(&mut open, &fixed, &format!("/blocks/{i}/static"), false, &mut Vec::new())?;
        for name in s.dynamic.keys() {
            takes_keyframes(name)?;
        }
        let g = values::given(
            open.block()?,
            ty,
            &s.dynamic,
            &format!("/blocks/{i}/dynamic"),
            false,
            &mut Vec::new(),
            budget,
        )?;
        values::fill(open.block_mut()?, &g);
        first = first.saturating_add(length);
        blocks.list.append(&mut open.blocks.list);
    }
    Ok(blocks)
}

// ----- prechecks ----------------------------------------------------------------------------------------------------

/// The commands on one block: it exists.
pub(crate) fn precheck_block(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    v.get("blockId").and_then(Value::as_str).map_or(Ok(()), |r| open_block(cx, r, "/blockId").map(|_| ()))
}

/// The commands on an effect's blocks: it exists and is a particle effect.
pub(crate) fn precheck_blocks(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    v.get("effectId").and_then(Value::as_str).map_or(Ok(()), |r| open_effect(cx, r, "/effectId").map(|_| ()))
}

// ----- fx.block.list / fx.block.get ---------------------------------------------------------------------------------

/// `fx.block.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListParams {
    /// The particle effect.
    effect_id: String,
}

/// `{blocks}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ListResult {
    /// In order.
    blocks: Vec<BlockSummary>,
}

#[command(
    id = "fx.block.list",
    precheck = precheck_blocks,
    kind = query,
    label = "List a particle effect's blocks",
    scopes = [read],
    needs_project,
    example(title = "The blocks of the Snow effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Snow\""}"#),
    agent_only = "agents survey an effect's blocks (06 §8.1 item 9); the window reads fx.get, which has them whole",
)]
pub(crate) fn fx_block_list(cx: &mut Cx, p: ListParams) -> Result<ListResult, CommandError> {
    let (_, _, blocks) = open_effect(cx, &p.effect_id, "/effectId")?;
    let blocks = blocks.list.iter().zip(0..).map(|(b, index)| BlockSummary {
        id: b.id.as_str().to_owned(),
        index,
        ty: b.ty.clone(),
        variant: b.variant.clone(),
        preset_id: b.preset.clone(),
        seed: b.seed,
        first_frame: b.first(),
        duration: b.fixed.duration,
        animated: !b.keyed().is_empty(),
    });
    Ok(ListResult { blocks: blocks.collect() })
}

/// `fx.block.get` parameters: `blockId`, or `effectId` and `frame`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetParams {
    /// The block.
    #[serde(default)]
    block_id: Option<String>,
    /// The particle effect, with `frame`.
    #[serde(default)]
    effect_id: Option<String>,
    /// The scene frame the block shows.
    #[serde(default)]
    frame: Option<i64>,
}

#[command(
    id = "fx.block.get",
    precheck = precheck_block,
    kind = query,
    label = "Full block record",
    scopes = [read],
    needs_project,
    example(title = "The block of the Snow effect at frame 6", params = r#"{"effectId": "scene:\"Intro\"/element:\"Snow\"", "frame": 6}"#),
    agent_only = "agents read one block (06 §8.1 item 9); the window reads fx.get, which has them whole",
)]
pub(crate) fn fx_block_get(cx: &mut Cx, p: GetParams) -> Result<BlockOut, CommandError> {
    match (&p.block_id, &p.effect_id, p.frame) {
        (Some(b), None, None) => open_block(cx, b, "/blockId")?.out(),
        (None, Some(e), Some(f)) => open_at(cx, e, f)?.out(),
        _ => {
            Err(err(codes::ARG_INVALID, "give `blockId`, or `effectId` and `frame`", json!({ "pointer": "/blockId" })))
        }
    }
}

// ----- fx.block.add -------------------------------------------------------------------------------------------------

/// `fx.block.add` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AddParams {
    /// The particle effect.
    effect_id: String,
    /// The new block's first scene frame (default: the current one): inside a block, which then ends before it, or
    /// just after the last one.
    #[serde(default)]
    frame: Option<i64>,
    /// The particle type (default: that of the block it follows, where this version knows it, else the effect type's
    /// first).
    #[serde(default, rename = "type")]
    ty: Option<String>,
    /// The variant (default: the type's).
    #[serde(default)]
    variant: Option<String>,
    /// A preset to start from.
    #[serde(default)]
    preset_id: Option<String>,
    /// The seed, 0 to 4294967295 (default: a new one).
    #[serde(default)]
    seed: Option<i64>,
}

/// `{blockId, startFrame, duration}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddResult {
    /// The new block.
    block_id: String,
    /// Its first scene frame.
    start_frame: u32,
    /// Its frames.
    duration: u32,
}

/// Where a new block goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The effect has none yet: over its whole bar.
    Only,
    /// Inside this block, from the frame to its end.
    Split(usize),
    /// After the last one.
    After,
}

fn place(
    cx: &Cx,
    p: &AddParams,
    ty: FxType,
    blocks: &Blocks,
    frame: i64,
) -> Result<(Place, Kind, Option<Preset>), CommandError> {
    p.seed.map_or(Ok(()), |s| ranged("seed", s, SEEDS))?;
    if blocks.list.len() >= MAX_BLOCKS {
        return Err(too_many("/effectId", blocks.list.len() + 1));
    }
    let first = ty.particle_types().first().copied().ok_or_else(|| internal("a particle effect's types"))?;
    let (place, from) = match (blocks.list.last(), blocks.at(frame)) {
        (None, _) => (Place::Only, first),
        (Some(_), Some(i)) => {
            let b = blocks.list.get(i).ok_or_else(|| internal("block"))?;
            if i64::from(b.first()) == frame {
                return Err(err(
                    "fx.blockStartExists",
                    format!("a block already starts at frame {frame}"),
                    json!({ "pointer": "/frame", "frame": frame, "blockId": b.id.as_str() }),
                ));
            }
            (Place::Split(i), b.ty.known().unwrap_or(first))
        }
        (Some(b), None) if frame == i64::from(b.last()) + 1 => (Place::After, b.ty.known().unwrap_or(first)),
        _ => return Err(outside(blocks, frame)),
    };
    let (kind, preset) = match (&p.preset_id, &p.ty) {
        (Some(id), _) => {
            let (preset, kind) = preset::named(cx, id, ty, (p.ty.as_deref(), p.variant.as_deref()), "")?;
            (kind, Some(preset))
        }
        (None, Some(name)) => (kind_of(ty, name, p.variant.as_deref(), "")?, None),
        (None, None) => (variant_of(from, p.variant.as_deref(), "")?, None),
    };
    Ok((place, kind, preset))
}

/// `fx.block.add`'s precheck: the handler's own place and kind.
pub(crate) fn precheck_add(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<AddParams>(v.clone()) else { return Ok(()) };
    let (_, ty, blocks) = open_effect(cx, &p.effect_id, "/effectId")?;
    place(cx, &p, ty, &blocks, p.frame.unwrap_or_else(|| i64::from(cx.app().frame))).map(|_| ())
}

#[command(
    id = "fx.block.add",
    precheck = precheck_add,
    kind = action,
    label = "Add Particle Block",
    scopes = [edit],
    undo = "Add Particle Block",
    needs_project,
    example(title = "Hail from frame 12 on in the Snow effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Snow\"", "frame": 12, "type": "hail"}"#),
    gui = "Properties: a particle effect's Add Block (06 §3.8.2; M7 C7.3b)",
)]
pub(crate) fn fx_block_add(cx: &mut Cx, p: AddParams) -> Result<AddResult, CommandError> {
    let (effect, ty, mut blocks) = open_effect(cx, &p.effect_id, "/effectId")?;
    let frame = p.frame.unwrap_or_else(|| i64::from(cx.app().frame));
    let (at, kind, preset) = place(cx, &p, ty, &blocks, frame)?;
    let doc = cx.document()?.clone();
    let (first, duration) = match at {
        Place::Only => {
            let e = element(&doc, &effect)?;
            (e.start().unwrap_or(1), e.duration().unwrap_or(1).max(1))
        }
        Place::Split(i) => {
            let last = blocks.list.get(i).map_or(0, Block::last);
            let first = u32::try_from(frame).map_err(internal)?;
            (first, last.saturating_sub(first) + 1)
        }
        Place::After => {
            let last = blocks.span().map_or(0, |s| s.1);
            let scene = doc.scene_of(&effect).cloned().ok_or_else(|| internal("scene"))?;
            let left = super::element::scene_len(&doc, &scene).saturating_sub(last);
            (last.saturating_add(1), if left == 0 { APPENDED } else { left.min(APPENDED) })
        }
    };
    let id = cx.new_id(ObjectType::ParticleBlock)?;
    let seed = match p.seed {
        Some(s) => u32::try_from(s).map_err(internal)?,
        None => new_seed(cx)?,
    };
    let mut new = Block::new(id.clone(), kind, seed, first, duration);
    if let Some(preset) = &preset {
        preset::put(&mut new, preset)?;
        if p.seed.is_some() {
            new.seed = seed;
        }
    }
    match at {
        Place::Split(i) => blocks.split(i, new),
        Place::Only | Place::After => blocks.list.push(new),
    }
    store(cx, &effect, &blocks)?;
    Ok(AddResult { block_id: id.as_str().to_owned(), start_frame: first, duration })
}

// ----- fx.block.remove ----------------------------------------------------------------------------------------------

/// `fx.block.remove` parameters: `blockId`; or an effect (default: the current element) and a frame (default: the
/// current one).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RemoveParams {
    /// The block.
    #[serde(default)]
    block_id: Option<String>,
    /// The particle effect (default: the current element).
    #[serde(default)]
    effect_id: Option<String>,
    /// A scene frame the block shows (default: the current one).
    #[serde(default)]
    frame: Option<i64>,
}

/// `{mergedIntoBlockId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoveResult {
    /// The block that has its frames now: the one before it, or after it when it was the first.
    merged_into_block_id: String,
}

fn to_remove(cx: &Cx, p: &RemoveParams) -> Result<Open, CommandError> {
    let open = match &p.block_id {
        Some(b) => {
            if p.effect_id.is_some() || p.frame.is_some() {
                return Err(err(
                    codes::ARG_INVALID,
                    "give `blockId`, or an effect and a frame",
                    json!({ "pointer": "/blockId" }),
                ));
            }
            open_block(cx, b, "/blockId")?
        }
        None => {
            let current = || cx.app().element.as_ref().map(|i| i.as_str().to_owned());
            let effect = p.effect_id.clone().or_else(current).ok_or_else(|| {
                err(
                    codes::COMMAND_DISABLED,
                    "there is no current element and no block or effect was given",
                    json!({ "reason": "noElement" }),
                )
            })?;
            open_at(cx, &effect, p.frame.unwrap_or_else(|| i64::from(cx.app().frame)))?
        }
    };
    if open.blocks.list.len() < 2 {
        return Err(err(
            "fx.lastBlock",
            "the only block of an effect cannot be removed",
            json!({ "effectId": open.effect.as_str() }),
        )
        .hint("delete the effect instead (element.delete)"));
    }
    Ok(open)
}

/// `fx.block.remove`'s precheck: the handler's own block.
pub(crate) fn precheck_remove(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<RemoveParams>(v.clone()) else { return Ok(()) };
    to_remove(cx, &p).map(|_| ())
}

#[command(
    id = "fx.block.remove",
    precheck = precheck_remove,
    kind = action,
    label = "Remove Particle Block",
    scopes = [edit],
    undo = "Remove Particle Block",
    needs_project,
    example(title = "The block of the Snow effect at frame 30", params = r#"{"effectId": "scene:\"Intro\"/element:\"Snow\"", "frame": 30}"#),
    gui = "Properties: a particle effect's Remove Block (06 §3.8.2; M7 C7.3b)",
)]
pub(crate) fn fx_block_remove(cx: &mut Cx, p: RemoveParams) -> Result<RemoveResult, CommandError> {
    let mut open = to_remove(cx, &p)?;
    let into = open.blocks.remove(open.at).ok_or_else(|| internal("a second block"))?;
    store(cx, &open.effect, &open.blocks)?;
    Ok(RemoveResult { merged_into_block_id: into.as_str().to_owned() })
}

// ----- fx.block.set -------------------------------------------------------------------------------------------------

/// `fx.block.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SetParams {
    /// The block.
    block_id: String,
    /// New values by name: `background`, `simulationStart`, `firstFrame`, `duration`, `maxParticles`,
    /// `lifetimeFrames`, `fade`, `areaWidth`, `areaHeight`, `areaDepth`, `floorLevel`, `spriteSetId`. The blocks stay
    /// consecutive: a first frame moves the end of the block before it, a duration the blocks after it.
    values: Map<String, Value>,
    /// Hold values outside their range to it instead of refusing them. `maxParticles` is always held to its type's
    /// greatest.
    #[serde(default)]
    clamp: bool,
}

/// `{block, clamped}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SetResult {
    /// The block now.
    block: BlockOut,
    /// The values held to their range.
    clamped: Vec<String>,
}

/// A fixed parameter of a block by name.
pub(super) fn fixed_param(name: &str, at: &str) -> Result<&'static Param, CommandError> {
    BLOCK_FIXED.iter().find(|p| p.name == name).ok_or_else(|| {
        let e = err(
            "fx.unknownParameter",
            format!("a block has no setting `{name}`"),
            json!({ "pointer": at, "param": name,
                    "known": BLOCK_FIXED.iter().map(|p| p.name).chain(["spriteSetId"]).collect::<Vec<_>>() }),
        );
        match name {
            "type" | "variant" => e.hint("fx.block.type.set changes a block's type and variant"),
            "seed" => e.hint("fx.block.seed.set changes a block's seed"),
            _ if BLOCK_VALUES.iter().any(|p| p.name == name) => {
                e.hint("it takes keyframes: fx.params.set with `blockId` changes it")
            }
            _ => e,
        }
    })
}

/// Refuses a name that is no keyframed value of a block.
///
/// # Errors
/// `fx.notAnimatable` for a setting, `fx.unknownParameter` for any other name.
pub(crate) fn takes_keyframes(name: &str) -> Result<(), CommandError> {
    if BLOCK_VALUES.iter().any(|p| p.name == name) {
        return Ok(());
    }
    fixed_param(name, "/param")?;
    Err(err("fx.notAnimatable", format!("`{name}` takes no keyframes"), json!({ "pointer": "/param", "param": name })))
}

/// A frame of a block checked against the ones it may have there.
fn in_range(
    p: &Param,
    v: i64,
    (min, max): (i64, i64),
    pointer: &str,
    clamp: bool,
    clamped: &mut Vec<String>,
) -> Result<i64, CommandError> {
    let narrow = |v: i64| i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX });
    let here = Param { domain: Domain::Int(narrow(min), narrow(max)), ..*p };
    Ok(here.check_number(v as f64, clamp, clamped, &format!("{pointer}/{}", p.name))? as i64)
}

#[command(
    id = "fx.block.set",
    precheck = precheck_block,
    kind = action,
    label = "Change Particle Settings",
    scopes = [edit],
    undo = "Change Particle Settings",
    needs_project,
    example(title = "The Snow effect's first block with a pre-roll of 40 frames", params = r#"{"blockId": "scene:\"Intro\"/element:\"Snow\"/particleBlock:#1", "values": {"simulationStart": -39}}"#),
    gui = "Properties: a particle effect's fields (06 §3.8.3; M7 C7.3b)",
)]
pub(crate) fn fx_block_set(cx: &mut Cx, p: SetParams) -> Result<SetResult, CommandError> {
    let mut open = open_block(cx, &p.block_id, "/blockId")?;
    let mut clamped = Vec::new();
    apply_fixed(&mut open, &p.values, "/values", p.clamp, &mut clamped)?;
    store(cx, &open.effect, &open.blocks)?;
    Ok(SetResult { block: open.out()?, clamped })
}

/// A sprite set a call names for a block of a type; `null` for the type's own.
///
/// # Errors
/// `fx.notFound`, `fx.spriteSetIncompatible`; `arg.invalid` for what is no text.
pub(super) fn sprite_set(v: &Value, ty: ParticleType, at: &str) -> Result<Option<String>, CommandError> {
    if v.is_null() {
        return Ok(None);
    }
    let id = v.as_str().ok_or_else(|| {
        err(codes::ARG_INVALID, "a sprite set is named by its id, or `null`", json!({ "pointer": at }))
    })?;
    let hint = "fx.spriteSet.list with `particleType` names the sets of a type";
    let set = sprites::set(id).ok_or_else(|| {
        err("fx.notFound", format!("no sprite set `{id}`"), json!({ "pointer": at, "ref": id })).hint(hint)
    })?;
    if !set.fits(ty) {
        return Err(err(
            "fx.spriteSetIncompatible",
            format!("the sprite set {} is not for this particle type", set.name),
            json!({ "pointer": at, "spriteSetId": id, "particleType": ty, "particleTypes": set.types }),
        )
        .hint(hint));
    }
    Ok(Some(id.to_owned()))
}

/// Gives a block settings by name.
///
/// # Errors
/// `fx.unknownParameter`, `fx.valueBelowMinimum`, `fx.valueAboveMaximum`; `arg.invalid` for a value of another kind.
pub(crate) fn apply_fixed(
    open: &mut Open,
    values: &Map<String, Value>,
    pointer: &str,
    clamp: bool,
    clamped: &mut Vec<String>,
) -> Result<(), CommandError> {
    // The frames of a block are its effect's; the rest of it belongs to a type that this version knows.
    let own = |name: &str| !matches!(name, "simulationStart" | "firstFrame" | "duration");
    let ty = if values.keys().any(|k| own(k)) { Some(open.block()?.type_here()?) } else { open.block()?.ty.known() };
    let most = ty.map_or(u32::MAX, cap);
    let mut frames: BTreeMap<&str, i64> = BTreeMap::new();
    let mut fixed = to_json(&open.block()?.fixed)?;
    for (name, v) in values {
        let at = format!("{pointer}/{}", tt_model::pointer::escape(name));
        if name == "spriteSetId" {
            let ty = open.block()?.type_here()?;
            open.block_mut()?.sprites = sprite_set(v, ty, &at)?;
            continue;
        }
        let q = fixed_param(name, &at)?;
        // 06 §3.8.3: a count typed above the type's greatest is held to it, whether or not the call asks.
        let v = match v.as_f64().filter(|n| q.name == "maxParticles" && *n > f64::from(most)) {
            Some(n) => {
                q.check_whole(n, &at)?;
                clamped.push(q.name.to_owned());
                json!(most)
            }
            None => q.check(v, clamp, clamped, &at)?,
        };
        match q.name {
            "simulationStart" | "firstFrame" | "duration" => {
                frames.insert(q.name, v.as_i64().ok_or_else(|| internal("a whole number"))?);
            }
            _ => fixed[q.name] = v,
        }
    }
    open.block_mut()?.fixed = serde_json::from_value(fixed).map_err(internal)?;
    set_frames(open, &frames, pointer, clamp, clamped)
}

/// The frames a call gives a block, the first one first: what the others may be depends on it.
fn set_frames(
    open: &mut Open,
    given: &BTreeMap<&str, i64>,
    pointer: &str,
    clamp: bool,
    clamped: &mut Vec<String>,
) -> Result<(), CommandError> {
    let whole = |v: i64| u32::try_from(v).map_err(internal);
    if let Some(v) = given.get("firstFrame") {
        // At least one frame is left to the block before it and to itself.
        let before = open.at.checked_sub(1).and_then(|i| open.blocks.list.get(i));
        let least = before.map_or(FRAMES.0, |b| i64::from(b.first()) + 1);
        let most = i64::from(open.block()?.last());
        let q = fixed_param("firstFrame", "/values/firstFrame")?;
        let first = in_range(q, *v, (least, most), pointer, clamp, clamped)?;
        open.blocks.start_at(open.at, whole(first)?);
    }
    if let Some(v) = given.get("duration") {
        open.blocks.resize(open.at, whole(*v)?, false);
    }
    if let Some(v) = given.get("simulationStart") {
        let first = i64::from(open.block()?.first());
        let q = fixed_param("simulationStart", "/values/simulationStart")?;
        let start = in_range(q, *v, (first - PRE_ROLL, first), pointer, clamp, clamped)?;
        open.block_mut()?.fixed.simulation_start = i32::try_from(start).map_err(internal)?;
    }
    Ok(())
}

// ----- fx.block.type.set / .seed.set / .defaults.apply --------------------------------------------------------------

/// `fx.block.type.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TypeSetParams {
    /// The block.
    block_id: String,
    /// The particle type, one its effect offers.
    #[serde(rename = "type")]
    ty: String,
    /// The variant (default: the type's).
    #[serde(default)]
    variant: Option<String>,
}

/// Loads a kind's defaults; the keyframes go, and the warning names them.
fn load(open: &mut Open, kind: Kind) -> Result<(), CommandError> {
    let b = open.block_mut()?;
    let (block, frames) = (b.id.clone(), b.keyed().into_iter().collect::<Vec<_>>());
    b.load_defaults(kind);
    if !frames.is_empty() {
        open.blocks.dropped.push(Dropped { block, frames });
    }
    Ok(())
}

#[command(
    id = "fx.block.type.set",
    precheck = precheck_block,
    kind = action,
    label = "Change Particle Type",
    scopes = [edit],
    undo = "Change Particle Type",
    needs_project,
    example(title = "The Snow effect's first block as rain", params = r#"{"blockId": "scene:\"Intro\"/element:\"Snow\"/particleBlock:#1", "type": "rain"}"#),
    gui = "Properties: a particle effect's type and variant (06 §3.8.3; M7 C7.3b)",
)]
pub(crate) fn fx_block_type_set(cx: &mut Cx, p: TypeSetParams) -> Result<BlockResult, CommandError> {
    let mut open = open_block(cx, &p.block_id, "/blockId")?;
    let kind = kind_of(open.ty, &p.ty, p.variant.as_deref(), "")?;
    load(&mut open, kind)?;
    store(cx, &open.effect, &open.blocks)?;
    Ok(BlockResult { block: open.out()? })
}

/// `fx.block.seed.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SeedSetParams {
    /// The block.
    block_id: String,
    /// The seed, 0 to 4294967295 (default: a new one).
    #[serde(default)]
    seed: Option<i64>,
}

/// `{seed}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SeedResult {
    /// The block's seed now.
    seed: u32,
}

#[command(
    id = "fx.block.seed.set",
    precheck = precheck_block,
    kind = action,
    label = "Set a block's seed, or draw a new random one",
    scopes = [edit],
    undo = "Change Particle Seed",
    needs_project,
    example(title = "Another snowfall of the same kind", params = r#"{"blockId": "scene:\"Intro\"/element:\"Snow\"/particleBlock:#1"}"#),
    gui = "Properties: a particle effect's seed and New Seed (06 §3.8.3; M7 C7.3b)",
)]
pub(crate) fn fx_block_seed_set(cx: &mut Cx, p: SeedSetParams) -> Result<SeedResult, CommandError> {
    let mut open = open_block(cx, &p.block_id, "/blockId")?;
    let seed = match p.seed {
        Some(s) => {
            ranged("seed", s, SEEDS)?;
            u32::try_from(s).map_err(internal)?
        }
        None => new_seed(cx)?,
    };
    open.block()?.type_here()?;
    open.block_mut()?.seed = seed;
    store(cx, &open.effect, &open.blocks)?;
    Ok(SeedResult { seed })
}

fn yes() -> bool {
    true
}

/// `fx.block.defaults.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DefaultsParams {
    /// The block.
    block_id: String,
    /// Keep its pre-roll; without this its simulation starts at its first frame. Its frames stay either way.
    #[serde(default = "yes")]
    keep_timing: bool,
    /// Keep its seed; without this it gets a new one.
    #[serde(default = "yes")]
    keep_seed: bool,
}

#[command(
    id = "fx.block.defaults.apply",
    precheck = precheck_block,
    kind = action,
    label = "Reset to Defaults",
    scopes = [edit],
    undo = "Reset to Defaults",
    needs_project,
    example(title = "The Snow effect's first block as a new snow block is", params = r#"{"blockId": "scene:\"Intro\"/element:\"Snow\"/particleBlock:#1"}"#),
    gui = "Properties: a particle effect's Reset to Defaults (06 §2.11; M7 C7.3b)",
)]
pub(crate) fn fx_block_defaults_apply(cx: &mut Cx, p: DefaultsParams) -> Result<BlockResult, CommandError> {
    let mut open = open_block(cx, &p.block_id, "/blockId")?;
    open.block()?.type_here()?;
    let kind = open.block()?.kind().ok_or_else(|| internal("a block's kind"))?;
    load(&mut open, kind)?;
    let seed = if p.keep_seed { None } else { Some(new_seed(cx)?) };
    let b = open.block_mut()?;
    if !p.keep_timing {
        b.fixed.simulation_start = i32::try_from(b.fixed.first_frame).map_err(internal)?;
    }
    b.seed = seed.unwrap_or(b.seed);
    store(cx, &open.effect, &open.blocks)?;
    Ok(BlockResult { block: open.out()? })
}
