//! What the page of a particle effect shows (06 §2.11, §3.8.2; design note reviews/M7-design-particles-window.md §6.1; M7
//! C7.3b): one read for the window, of the functions behind `fx.block.get`, `fx.params.get` and `fx.keyframe.list`. It
//! steps no block: the particle count is there when somebody has simulated the frame, else `null`.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tt_registry::CommandError;

use super::fx_block_values::{At, values};
use super::fx_blocks::Block;
use super::timing::{element, internal};
use crate::cx::Cx;
use crate::particles;

/// The page of `effect` at a scene frame (default: the current one): the block that shows it, else the nearest.
///
/// # Errors
/// `fx.notFound`, `fx.wrongType`; the refusals of a frame.
pub(crate) fn page(cx: &Cx, effect: &str, frame: Option<i64>) -> Result<Value, CommandError> {
    let asked = super::fx::read_frame(cx, frame)? as i64;
    let at = At::find(cx, effect, None, Some(asked))?;
    let (open, shown) = (&at.open, at.frame);
    let (b, blocks) = (open.block()?, &open.blocks);
    let (first, last) = blocks.span().ok_or_else(|| internal("an effect's blocks"))?;
    let beside = |i: Option<usize>| i.and_then(|i| blocks.list.get(i)).map(Block::first);
    let keyed: BTreeSet<u32> = blocks.list.iter().flat_map(Block::keyed).collect();
    let doc = cx.document()?;
    let node = doc.scenes().find_map(|s| tt_anim::hierarchy::find(s.tree(), &open.effect));
    let own = element(doc, &open.effect)?;
    let inside = b.shows(asked);
    Ok(json!({
        "effectId": open.effect.as_str(),
        "asked": asked,
        "frame": shown,
        "inside": inside,
        "first": first,
        "last": last,
        "count": blocks.list.len(),
        "previousBlock": beside(open.at.checked_sub(1)),
        "nextBlock": beside(open.at.checked_add(1)),
        "block": open.out()?,
        "known": b.ty.known().is_some(),
        "bounces": b.kind().is_some_and(|k| k.bounces()),
        "values": values(b, shown)?,
        "isKeyframe": inside && b.keyed().contains(&shown),
        "animated": !b.keyed().is_empty(),
        "previousKey": keyed.iter().rev().find(|f| i64::from(**f) < asked),
        "nextKey": keyed.iter().find(|f| i64::from(**f) > asked),
        "drawings": node.map_or(0, |n| particles::attached(doc, own, n).len()),
        "liveCount": super::fx_particles::count_kept(cx, open, asked)?,
    }))
}
