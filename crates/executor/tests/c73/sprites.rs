//! What under an effect's `sprites` is a sprite, and that an edit of it is in the next picture (06 §3.8.6; G-31 item 9;
//! design note §7): one case a row of the note's table.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{clear, drawing_at, render, solids, square};
use crate::common::*;
use crate::support::*;

const FRAME: i64 = 30;

struct Fall {
    h: ExecutorHandle,
    id: String,
    /// The two squares' colours, and their elements.
    colours: [[u8; 4]; 2],
    squares: [String; 2],
}

/// Hail with nothing attached, and two squares of different colours beside it.
fn fall() -> Fall {
    let h = fixture();
    clear(&h);
    let blocks = json!([{ "type": "hail", "seed": 5, "static": { "duration": 48, "simulationStart": -60 } }]);
    let id = effect(&h, "natureParticles", json!({ "startFrame": 1, "blocks": blocks }));
    // The first colour is the squares' edges'.
    let c = &solids(&h, 3)[1..];
    let squares = [square(&h, "One", 30.0, &c[0].0), square(&h, "Two", 30.0, &c[1].0)];
    Fall { h, id, colours: [c[0].1, c[1].1], squares }
}

impl Fall {
    fn attach(&self, elements: &[&str]) {
        let p = json!({ "effectId": self.id, "slot": "sprites", "elementIds": elements });
        ok(&self.h, "fx.paramElement.add", p);
    }

    fn particles(&self) -> Value {
        ok(&self.h, "fx.particles.get", json!({ "effectId": self.id, "frame": FRAME }))["particles"].clone()
    }

    /// Shows or hides elements. A square that is not attached stands in the scene and is drawn there.
    fn visible(&self, ids: &[&str], visible: bool) {
        let p = json!({ "elementIds": ids, "scope": "scene", "visible": visible });
        ok(&self.h, "element.visibility.set", p);
    }

    /// The sprites the particles have.
    fn variants(&self) -> BTreeSet<u64> {
        self.particles().as_array().unwrap().iter().map(|p| p["variant"].as_u64().unwrap()).collect()
    }

    fn picture(&self) -> Vec<u8> {
        let p = json!({ "sceneId": INTRO, "frame": FRAME, "width": 480, "height": 270, "background": "transparent" });
        render(&self.h, p).rgba
    }

    /// Which of the squares' colours are in the picture.
    fn shows(&self) -> [bool; 2] {
        let px = self.picture();
        self.colours.map(|c| px.as_chunks::<4>().0.contains(&c))
    }
}

/// A drawing each, locked or not, wherever its element stands.
#[test]
fn each_drawing_is_a_sprite_locked_or_not_and_its_place_is_nothing() {
    let f = fall();
    let [one, two] = [f.squares[0].as_str(), f.squares[1].as_str()];
    let own = f.particles();
    f.attach(&[one, two]);
    assert_ne!(f.particles(), own);
    assert_eq!((f.variants(), f.shows()), (BTreeSet::from([0, 1]), [true, true]));
    let (particles, picture) = (f.particles(), f.picture());
    ok(&f.h, "element.lock.set", json!({ "elementIds": [one, two], "locked": true }));
    assert!(f.particles() == particles && f.picture() == picture, "a lock guards edits, not use");
    ok(&f.h, "element.lock.set", json!({ "elementIds": [one, two], "locked": false }));
    let place = json!({ "nodeIds": [one], "target": "static", "position": { "x": 4, "y": 2 }, "rotation": 30 });
    ok(&f.h, "anim.transform.set", place);
    assert!(f.picture() == picture, "only the artwork is used");
}

/// What is hidden, or stands under something hidden, is none; with none left the block has its own sprites again.
#[test]
fn a_hidden_one_is_none_and_none_at_all_gives_the_blocks_own() {
    let f = fall();
    let [one, two] = [f.squares[0].as_str(), f.squares[1].as_str()];
    f.visible(&[one, two], false);
    let (own, plain) = (f.particles(), f.picture());
    f.attach(&[one, two]);
    assert!(f.particles() == own && f.picture() == plain, "its own");
    f.visible(&[one], true);
    assert_eq!((f.variants(), f.shows()), (BTreeSet::from([0]), [true, false]));
    f.visible(&[one], false);
    assert!(f.particles() == own && f.picture() == plain, "its own");
    f.visible(&[one, two], true);
    assert_eq!(f.shows(), [true, true]);
}

/// Under a peg or an effect the elements inside count, and what the peg or the effect does is nothing.
#[test]
fn a_peg_and_an_effect_stand_for_what_is_in_them() {
    let f = fall();
    let [one, two] = [f.squares[0].as_str(), f.squares[1].as_str()];
    f.attach(&[one, two]);
    let (particles, picture) = (f.particles(), f.picture());
    let peg = ok(&f.h, "element.parentPeg.create", json!({ "elementIds": [one, two] }))["pegId"].clone();
    // A new effect stands at the scene's top level, so it goes into the peg by itself, with the second square in it.
    let blur = effect(&f.h, "blur", json!({ "startFrame": 1, "duration": 48 }));
    set(&f.h, &blur, 1, json!({ "radius": 40 }));
    ok(&f.h, "element.parent.set", json!({ "elementIds": [blur], "parentId": peg }));
    ok(&f.h, "element.parent.set", json!({ "elementIds": [two], "parentId": blur }));
    ok(&f.h, "anim.transform.set", json!({ "nodeIds": [peg], "target": "static", "position": { "x": 5, "y": 1 } }));
    assert_eq!(f.variants(), BTreeSet::from([0, 1]));
    assert!(f.particles() == particles, "as many as before, in the same order");
    assert!(f.picture() == picture, "only the artwork is used");
    f.visible(&[&blur], false);
    assert_eq!((f.variants(), f.shows()), (BTreeSet::from([0]), [true, false]), "nothing under a hidden one");
}

/// An empty drawing and a deleted one are none; an undo brings the deleted one back as it was.
#[test]
fn an_empty_and_a_deleted_drawing_are_none() {
    let f = fall();
    let [one, two] = [f.squares[0].as_str(), f.squares[1].as_str()];
    let empty =
        ok(&f.h, "element.create", json!({ "type": "drawing", "name": "Empty", "sceneId": INTRO }))["elementIds"][0]
            .as_str()
            .unwrap()
            .to_owned();
    ok(&f.h, "element.drawing.create", json!({ "elementId": empty, "name": "1", "exposeFrom": 1, "exposeTo": 48 }));
    f.attach(&[&empty, one, two]);
    assert_eq!((f.variants(), f.shows()), (BTreeSet::from([0, 1]), [true, true]));
    let (particles, picture) = (f.particles(), f.picture());
    let d = drawing_at(&f.h, two, 1);
    ok(&f.h, "element.drawing.delete", json!({ "drawingIds": [d], "ifInUse": "clearCells" }));
    assert_eq!((f.variants(), f.shows()), (BTreeSet::from([0]), [true, false]));
    ok(&f.h, "edit.undo", json!({}));
    assert!(f.particles() == particles && f.picture() == picture);
}

/// An edit of a sprite's artwork is in the next picture, and leaves the simulation as it was.
#[test]
fn an_edit_of_a_sprite_is_in_the_next_picture() {
    let f = fall();
    let [one, two] = [f.squares[0].as_str(), f.squares[1].as_str()];
    f.visible(&[two], false);
    f.attach(&[one]);
    let (particles, picture) = (f.particles(), f.picture());
    assert_eq!(f.shows(), [true, false]);
    let c = &solids(&f.h, 3)[1..];
    let paint = json!({ "drawingId": drawing_at(&f.h, one, 1), "points": [{ "x": 0, "y": 0 }], "colourId": c[1].0 });
    ok(&f.h, "colour.paint.apply", paint);
    assert_eq!(f.shows(), [false, true]);
    assert!(f.particles() == particles);
    ok(&f.h, "edit.undo", json!({}));
    assert!(f.picture() == picture);
    // The same of a swatch's colour, and of the drawing a cell shows.
    let other = json!({ "colourId": c[0].0, "rgba": "#12FE56FF" });
    ok(&f.h, "colour.swatch.set", other);
    assert!(f.picture().as_chunks::<4>().0.contains(&[0x12, 0xFE, 0x56, 0xFF]));
    assert!(f.particles() == particles);
    ok(&f.h, "edit.undo", json!({}));
    f.attach(&[two]);
    f.visible(&[two], true);
    assert_eq!((f.variants(), f.shows()), (BTreeSet::from([0, 1]), [true, true]));
}
