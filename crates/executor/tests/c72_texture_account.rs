//! M7 C7.2a builder test of the final renderer's account of texture memory (design note
//! `reviews/M7-design-render-pipeline.md`, ruling G-35 item 4). It lowers a process-wide bound through a test hook, so it
//! is a binary of its own: the other effect tests (`c72_effects`) also run in builds without the hooks. It runs in
//! `check properties`, in the step with the hooks. Builder-owned.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test")]

mod common;

#[path = "c13_support/mod.rs"]
mod c13_support;
mod c33_support;
#[path = "c72/support.rs"]
mod support;

use serde_json::json;

use crate::c33_support::{clear, square};
use crate::common::*;
use crate::support::*;

/// Puts the product's bound back, also when a test fails.
struct Unbound;

impl Drop for Unbound {
    fn drop(&mut self) {
        tt_executor::hooks::set_held_texture_bound(0);
    }
}

/// Ruling G-35 item 4: the textures as read and what a colour transform makes of them are one account, checked whichever
/// comes next. Two textures, one of them transformed, are three; a byte less refuses, in both drawing orders. (The hook
/// is the process's, so this binary has this test alone.)
#[test]
fn one_account_holds_the_textures_read_and_the_transformed_ones() {
    let dir = crate::c13_support::tmp();
    let _put_back = Unbound;
    let one = 64 * 64 * 4;
    for transformed in ["Low", "Top"] {
        let h = fixture();
        clear(&h);
        for (name, half, rgb) in [("Low", 150.0, [200u8, 40, 40]), ("Top", 50.0, [40, 40, 200])] {
            let file = dir.join(format!("{name}-{transformed}.png"));
            let px: Vec<u8> = (0..64 * 64).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
            std::fs::write(&file, tt_render::encode_png(&px, 64, 64).unwrap()).unwrap();
            let c = json!({ "kind": "texture", "value": { "image": file.to_string_lossy() }, "makeCurrent": false });
            let c = ok(&h, "colour.swatch.create", c)["colourId"].as_str().unwrap().to_owned();
            square(&h, name, half, &c);
        }
        let tint = json!({ "name": "Tinted", "childIds": [el(transformed)], "startFrame": 1, "duration": 48,
            "params": { "addGreen": 90, "flatten": false } });
        effect(&h, "colourTransform", tint);
        let call = || {
            let p = json!({ "sceneId": INTRO, "frame": 1, "width": 480, "height": 270, "quality": "final" });
            run(&h, "render.frame.run", p)
        };
        tt_executor::hooks::set_held_texture_bound(0);
        let free = call().result.unwrap()["pixelsSha256"].clone();
        tt_executor::hooks::set_held_texture_bound(3 * one);
        assert_eq!(call().result.unwrap()["pixelsSha256"], free, "{transformed}");
        tt_executor::hooks::set_held_texture_bound(3 * one - 1);
        let e = call().error.unwrap();
        let held = json!({ "limit": 3 * one - 1, "held": 2 * one, "next": one });
        assert_eq!((e.code.as_str(), &*e.details), ("limit.exceeded", &held), "{transformed}");
        tt_executor::hooks::set_held_texture_bound(0);
    }
    let _ = std::fs::remove_dir_all(dir);
}
