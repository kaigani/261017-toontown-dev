//! Owning milestone/checkpoint of each spec A command not implemented in M1 (plan §4; C12-R1-21).
//!
//! Generated declarations carry the owner `scripts/gen-command-declarations.py` assigns from the plan's milestone
//! table (checkpoint by checkpoint: e.g. `import.movie.run` → M8 C8.3, the transform/channel/key/easing/camera
//! `anim.*` commands → M3 C3.2, motion-path and function-editor UI → M6 C6.2, bones → M6 C6.3). For other ids (the
//! M1 namespaces and hand-written declarations) the namespace rule below applies.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::Status;

/// The milestone (and checkpoint, where the plan names one) that implements a command, e.g. `"M2 C2.3"`.
#[must_use]
pub fn owner_of(id: &str) -> &'static str {
    static GENERATED: OnceLock<BTreeMap<&'static str, &'static str>> = OnceLock::new();
    let generated = GENERATED.get_or_init(|| {
        crate::declared::DECLARED
            .iter()
            .filter_map(|c| match c.decl.status {
                Status::NotImplemented { owner } => Some((c.decl.id, owner)),
                Status::Implemented => None,
            })
            .collect()
    });
    if let Some(owner) = generated.get(id) {
        return owner;
    }
    // Explicit exceptions first.
    let exact: &[(&str, &str)] = &[
        ("anim.evaluate", "M3 C3.2"),
        ("anim.changed", "M3 C3.2"),
        ("anim.transform.set", "M3 C3.2"),
        ("anim.projection.get", "M3 C3.2"),
        ("anim.tool.set", "M4 C4.3"),
        ("anim.tool.get", "M4 C4.3"),
        ("anim.tool.changed", "M4 C4.3"),
        ("anim.view.coords.get", "M4 C4.3"),
        ("anim.loop.set", "M3 C3.2"),
        ("anim.camera.create", "M3 C3.2"),
        ("anim.camera.delete", "M3 C3.2"),
        ("anim.camera.get", "M3 C3.2"),
        ("anim.camera.list", "M3 C3.2"),
        ("anim.camera.set", "M3 C3.2"),
        ("anim.camera.current.get", "M3 C3.2"),
        ("anim.camera.current.set", "M3 C3.2"),
        ("anim.camera.currentChanged", "M3 C3.2"),
        ("anim.function.curveType.set", "M3 C3.2"),
        ("anim.function.get", "M3 C3.2"),
        ("anim.function.key.add", "M3 C3.2"),
        ("anim.function.key.duplicate", "M3 C3.2"),
        ("anim.function.key.remove", "M3 C3.2"),
        ("anim.function.key.set", "M3 C3.2"),
        ("anim.function.list", "M3 C3.2"),
        ("anim.function.preset.apply", "M3 C3.2"),
        ("anim.function.sample", "M3 C3.2"),
        ("anim.function.set", "M3 C3.2"),
        ("anim.key.add", "M3 C3.2"),
        ("anim.key.list", "M3 C3.2"),
        ("anim.key.move", "M3 C3.2"),
        ("anim.key.remove", "M3 C3.2"),
        ("anim.path.get", "M3 C3.2"),
        ("anim.path.lockDepth.set", "M3 C3.2"),
        ("anim.path.point.add", "M3 C3.2"),
        ("anim.path.point.remove", "M3 C3.2"),
        ("anim.path.point.set", "M3 C3.2"),
        ("anim.path.sample", "M3 C3.2"),
        ("anim.path.set", "M3 C3.2"),
        ("anim.segment.set", "M3 C3.2"),
        ("anim.segment.uniform.apply", "M3 C3.2"),
        ("render.frame.run", "M3 C3.3"),
        ("render.limits.get", "M3 C3.3"),
        ("render.range.run", "M3 C3.3"),
        ("inspect.frame.describe", "M3 C3.3"),
        ("inspect.hitTest", "M3 C3.3"),
        ("inspect.coordinates.convert", "M3 C3.3"),
        ("inspect.contactSheet.render", "M3 C3.3"),
        ("inspect.ui.tree", "M4 C4.1"),
        ("inspect.screenshot", "M4 C4.2"),
    ];
    if let Some((_, owner)) = exact.iter().find(|(x, _)| *x == id) {
        return owner;
    }
    // Painting, gap closing, the dropper read-back, colour recovery and the hit test are the planar map's (M2 C2.2
    // ruling).
    if ["colour.paint", "colour.gap", "colour.pick", "colour.recovery", "colour.missing", "draw.hitTest"]
        .iter()
        .any(|p| id.starts_with(p))
    {
        return "M2 C2.2";
    }
    // Fill-mapping edits and recolouring of drawing content come with the drawing commands (C22-R1-10).
    if ["colour.fillMapping", "colour.selection", "colour.recolour"].iter().any(|p| id.starts_with(p)) {
        return "M2 C2.3";
    }
    // Bones and skeletons are C6.3's (05 §13), implemented or not (the generated table lists only stubs).
    if ["anim.bone.", "anim.skeleton."].iter().any(|p| id.starts_with(p)) {
        return "M6 C6.3";
    }
    let namespace = id.split('.').next().unwrap_or_default();
    match namespace {
        // Section 01 shell commands not delivered at kernel level in C1.2 belong to the desktop shell (C4.1); the
        // view windows' navigation comes with the interactive Drawing view (C4.2; ADR-0021 lines 191-192).
        "view" => "M4 C4.2",
        "app" | "edit" | "window" | "workspace" | "prefs" | "keymap" | "ui" => "M4 C4.1",
        "project" => "M1 C1.3",
        "doc" => "M1 C1.3",
        "agent" => "M1 C1.4",
        "checkpoint" | "job" => "M1 C1.2",
        "draw" => "M2 C2.3",
        "drawAid" => "M4 C4.2",
        "tool" => "M4 C4.2",
        "colour" => "M7 C7.1",
        "element" | "cell" | "xsheet" => "M3 C3.1",
        "timeline" => "M5 C5.1",
        "anim" => "M6",
        "fx" => "M7",
        "sound" | "lipsync" | "media" => "M8",
        "library" | "storyline" => "M9",
        "playback" => "M5",
        "render" | "import" | "export" | "capture" | "print" => "M10",
        "inspect" => "M3 C3.3",
        _ => "unassigned",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_inventory_entry_has_an_owner() {
        for e in crate::inventory::INVENTORY {
            assert_ne!(owner_of(e.id), "unassigned", "{}", e.id);
        }
        assert_eq!(owner_of("colour.paint.apply"), "M2 C2.2");
        assert_eq!(owner_of("colour.swatch.add"), "M7 C7.1");
        assert_eq!(owner_of("colour.fillMapping.set"), "M2 C2.3");
        assert_eq!(owner_of("colour.recolour.apply"), "M2 C2.3");
        assert_eq!(owner_of("import.movie.run"), "M8 C8.3");
        assert_eq!(owner_of("anim.key.add"), "M3 C3.2");
        assert_eq!(owner_of("anim.bone.create"), "M6 C6.3");
        assert_eq!(owner_of("draw.stroke.add"), "M2 C2.3");
        assert_eq!(owner_of("render.frame.run"), "M3 C3.3");
    }
}
