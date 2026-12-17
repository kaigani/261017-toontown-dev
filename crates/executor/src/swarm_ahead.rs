//! What a played frame finds ready (M7 C7.3b, design note `reviews/M7-design-particles-window.md` §3.3). While a scene
//! plays, each answer to a Camera view has the particles of the next frame stepped beside it, and the first frame of a
//! block that begins within the next [`AHEAD`] frames, whose simulation may start long before it shows. The range's first
//! frame is one of these when it plays again. Nothing is sent, and no request waits for it.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::ElementType;
use tt_model::entities::scene::TreeNode;

use crate::commands::fx_blocks::Blocks;
use crate::particles;
use crate::planar::SharedCache;
use crate::swarm_jobs::{INLINE_STEPS, SwarmJobs};

/// How far a block's beginning is seen.
const AHEAD: usize = 24;

/// Most steps made ahead for one block: a first frame further than this is simulated when a view asks for it.
const MOST_STEPS: u64 = 4 * INLINE_STEPS;

/// The frames played after `now`, the next first, at most [`AHEAD`] and each once.
pub(crate) fn played(now: u32, (first, last): (u32, u32), loops: bool) -> Vec<u32> {
    let mut out = Vec::with_capacity(AHEAD);
    let mut at = now;
    while out.len() < AHEAD {
        at = match at.checked_add(1).filter(|f| *f <= last) {
            Some(f) => f,
            None if loops => first,
            None => break,
        };
        if at == now {
            break;
        }
        out.push(at);
        // A range of which the current frame is no part.
        if at == first && out.len() > 1 && out.first() == Some(&first) {
            out.pop();
            break;
        }
    }
    out
}

const fn is_particles(ty: ElementType) -> bool {
    matches!(ty, ElementType::ParticleNature | ElementType::ParticleImpact)
}

/// Prepares the frames on a thread of their own, unless the ones before are still being prepared. `first`: the range's,
/// where a block may be long under way.
pub(crate) fn start(
    doc: &Document,
    scene: &Id,
    (frames, first): (Vec<u32>, u32),
    cache: &SharedCache,
    swarms: &Arc<SwarmJobs>,
) {
    if frames.is_empty()
        || !doc.elements().any(|e| is_particles(*e.element_type()))
        || swarms.preparing.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let (doc, scene, cache, own) = (doc.clone(), scene.clone(), cache.clone(), Free(Arc::clone(swarms)));
    // Without the thread `own` is dropped here, and the frames are stepped when they are asked for.
    let _ = std::thread::Builder::new().name("tt-particles-ahead".to_owned()).spawn(move || {
        let _own = own;
        let Some(scene) = doc.scene(&scene) else { return };
        prepare(&doc, scene.tree(), (&frames, first), &cache);
    });
}

/// Says that nothing is being prepared, however the thread ends.
struct Free(Arc<SwarmJobs>);

impl Drop for Free {
    fn drop(&mut self) {
        self.0.preparing.store(false, Ordering::Release);
    }
}

fn prepare(doc: &Document, nodes: &[TreeNode], (frames, first): (&[u32], u32), cache: &SharedCache) {
    for n in nodes {
        let Some(e) = doc.element(&n.id).filter(|e| *e.visible_in_scene()) else { continue };
        prepare(doc, &n.children, (frames, first), cache);
        if !is_particles(*e.element_type()) {
            continue;
        }
        let Ok(blocks) = Blocks::read(e.blocks().as_ref()) else { continue };
        for (i, f) in frames.iter().enumerate() {
            if i > 0 && *f != first && !blocks.list.iter().any(|b| b.first() == *f) {
                continue;
            }
            // A block that cannot be stepped says so when its frame is asked for.
            if let (Ok(Some((b, input, sprites))), Ok(frame)) =
                (particles::shown(doc, e, Some(n), *f), i32::try_from(*f))
            {
                let _ = particles::step_ahead(doc, cache, &sprites, (&b.id, &input), frame, MOST_STEPS);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_played_next() {
        assert_eq!(played(3, (1, 6), false), [4, 5, 6]);
        assert_eq!(played(3, (1, 6), true), [4, 5, 6, 1, 2], "each once");
        assert_eq!(played(6, (1, 6), false), Vec::<u32>::new());
        assert_eq!(played(6, (4, 6), true), [4, 5]);
        assert_eq!(played(5, (5, 5), true), Vec::<u32>::new());
        assert_eq!(played(1, (1, 1000), true), (2..26).collect::<Vec<_>>());
        assert_eq!(played(990, (1, 1000), true)[9..12], [1000, 1, 2]);
        // Outside the range, as before a first tick.
        assert_eq!(played(20, (4, 6), true), [4, 5, 6]);
        assert_eq!(played(u32::MAX, (1, 6), false), Vec::<u32>::new());
    }
}
