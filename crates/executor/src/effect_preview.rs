//! A drag's values before its release (M7 C7.2b; design note `reviews/M7-design-effects-window.md` §2): a slider of an
//! effect's page, a Timeline parameter row or a shadow's handle holds its command here, and the Camera view's scene
//! answer runs it as a dry run, so the held picture is the one the release commits.
//!
//! One hold at a time. Only the window's own scene answer reads it ([`crate::run::Core::canvas_scene`]); every other
//! reader, an agent's included, answers the document. It is in no undo step and in no file.
//!
//! The drag's press is kept beside it (ruling G-46 item 1): the effect as the press found it, under a number the release
//! names. The kernel compares the two in the release's own call, so no change by someone else is written over, whatever
//! the window has shown by then. The hold may go before the press does: a change of the effect ends the hold, and the
//! press still knows what it began from.

use serde_json::{Map, Value, json};
use tt_model::Id;
use tt_model::document::Document;
use tt_registry::{CommandError, codes};

use crate::commands::anim_common::data_of;
use crate::commands::fx_block::{BlockOut, open_block};
use crate::commands::fx_blocks::Blocks;
use crate::commands::fx_params::{FxType, constants};
use crate::commands::fx_values::effect_id;
use crate::commands::timing::Budget;
use crate::session::Session;
use crate::types::{InvokeOptions, Origin};

/// The commands a drag may hold: those that a release on an effect's controls sends.
const VALUES: &str = "fx.params.set";
const TRANSFORM: &str = "fx.dropShadow.transform.set";
/// A particle block's settings (M7 C7.3b).
const SETTINGS: &str = "fx.block.set";

/// The value a drag holds.
#[derive(Debug, Clone)]
pub(crate) struct Hold {
    /// The project's identifier and its opening.
    project: (String, u64),
    scene: Option<Id>,
    frame: u32,
    effect: Id,
    /// The document revision the hold last agreed with, and the effect as it is there.
    rev: u64,
    seen: String,
    command: &'static str,
    params: Value,
}

/// A drag's press: what its release is compared with.
#[derive(Debug, Clone)]
struct Press {
    number: u64,
    project: (String, u64),
    frame: u32,
    effect: Id,
    found: Value,
}

/// The presses of effects' sliders: one at a time, each with a number of its own.
#[derive(Debug, Clone, Default)]
pub(crate) struct Presses {
    last: u64,
    now: Option<Press>,
}

impl Presses {
    /// The release `number` has been answered: its press is over.
    pub(crate) fn end(&mut self, number: u64) {
        if self.now.as_ref().is_some_and(|p| p.number == number) {
            self.now = None;
        }
    }
}

/// An effect as a release is compared with it: its values, its animation, its frames and what the gestures of the scene
/// views compare. No revision, so a change and its undo are no change.
fn found(doc: &Document, id: &Id) -> Option<Value> {
    let e = doc.element(id)?;
    let data = data_of(doc, id, &mut Budget::new("reading a pressed effect")).ok()?;
    let mut target = crate::scene_gesture::target_state(doc, std::slice::from_ref(id));
    // The stored channels carry revisions; `data` has their keys without.
    target.get_mut(0)?.as_object_mut()?.remove("channels");
    let blocks = Blocks::read(e.blocks().as_ref()).ok()?;
    let blocks: Vec<BlockOut> = blocks.list.iter().zip(0..).map_while(|(b, i)| BlockOut::of(b, i).ok()).collect();
    Some(json!({
        "target": target,
        "blocks": blocks,
        "animation": format!("{data:?}"),
        "timing": [e.start(), e.duration(), e.loops(), e.loop_type(), e.position_loop(), e.cycle_length()],
    }))
}

fn changed(reason: &str, m: &str) -> CommandError {
    CommandError::with_details("gesture.targetChanged", m.to_owned(), json!({ "reason": reason }))
}

/// The gesture rule for a release that names its press (ruling G-46 item 1; E-23): the press is the newest one, of this
/// project and frame, and the effect is as it found it.
///
/// # Errors
/// `gesture.targetChanged` with `reason` `unknownPress`, `frame` or `value`.
pub(crate) fn release_rule(cx: &crate::cx::Cx, command: &str, params: &Value, number: u64) -> Result<(), CommandError> {
    let s = cx.session();
    let unknown = || changed("unknownPress", "the drag's press is no longer known; nothing was changed");
    let press = s.fx_press.now.as_ref().filter(|p| p.number == number).ok_or_else(unknown)?;
    let text = |k: &str| params.get(k).and_then(Value::as_str);
    let named = match (text("effectId"), text("blockId")) {
        (Some(effect), _) => effect_id(cx, effect, "/effectId").map(|(id, _)| id),
        (None, block) => open_block(cx, block.unwrap_or_default(), "/blockId").map(|b| b.effect),
    };
    let (project, _, frame) = place(s).ok_or_else(unknown)?;
    if ![VALUES, TRANSFORM, SETTINGS].contains(&command)
        || project != press.project
        || named.ok().is_none_or(|id| id != press.effect)
    {
        return Err(unknown());
    }
    if frame != press.frame {
        return Err(changed("frame", "the current frame changed during the drag; nothing was changed"));
    }
    if found(cx.document()?, &press.effect).as_ref() != Some(&press.found) {
        return Err(changed("value", "the effect changed during the drag; nothing was changed"));
    }
    Ok(())
}

/// Where a session stands: the project's identifier and opening, the scene shown and the frame.
fn place(s: &Session) -> Option<((String, u64), Option<Id>, u32)> {
    let p = s.project.as_ref()?;
    let project = (p.doc.project().id().as_str().to_owned(), p.generation);
    Some((project, crate::camera_view::shown_scene(&s.app, &p.doc), s.app.frame))
}

/// An effect as a change of it by anyone shows: its revision, its constants and its animation (a curve it shares is
/// stored beside it). `None` when it is gone.
fn effect_state(doc: &Document, id: &Id) -> Option<String> {
    let e = doc.element(id)?;
    let ty = FxType::of(*e.element_type())?;
    let rev = doc.locate(id.as_str())?.rev;
    let data = data_of(doc, id, &mut Budget::new("reading a held effect")).ok()?;
    Some(format!("{rev} {:?} {data:?}", constants(e, ty)))
}

impl Hold {
    /// Whether the hold still stands for this session: the same project, scene and frame, and the effect unchanged.
    pub(crate) fn stands(&mut self, s: &Session) -> bool {
        if place(s) != Some((self.project.clone(), self.scene.clone(), self.frame)) {
            return false;
        }
        let Some(p) = s.project.as_ref() else { return false };
        let rev = p.doc.document_rev();
        if rev != self.rev {
            if effect_state(&p.doc, &self.effect).as_deref() != Some(self.seen.as_str()) {
                return false;
            }
            self.rev = rev;
        }
        true
    }

    pub(crate) fn is_of(&self, command: &str) -> bool {
        self.command == command
    }
}

/// Drops the session's hold when it no longer stands (after every call that is no dry run).
pub(crate) fn settle(s: &mut Session) {
    if let Some(mut h) = s.fx_hold.take()
        && h.stands(s)
    {
        s.fx_hold = Some(h);
    }
}

fn bad(pointer: &str, m: &str) -> CommandError {
    CommandError::with_details(codes::ARG_INVALID, m.to_owned(), json!({ "pointer": pointer }))
}

impl crate::run::Core {
    /// Takes a drag's value, or drops it (`null`). The command runs once as a dry run, so a value the release would be
    /// refused for is refused here, and the hold goes.
    pub(crate) fn hold_effect(&mut self, request: &Value) -> Result<Value, CommandError> {
        if let Some(s) = self.session_mut() {
            s.fx_hold = None;
        }
        if request.is_null() {
            return Ok(json!({ "held": false }));
        }
        let given = request.as_object().ok_or_else(|| bad("", "the preview is an object or null"))?;
        const VALUE: [&str; 4] = ["values", "matrix", "transform", "settings"];
        const TAKES: [&str; 7] = ["effectId", "frame", "values", "matrix", "transform", "settings", "press"];
        if let Some(k) = given.keys().find(|k| !TAKES.contains(&k.as_str())) {
            return Err(bad(&format!("/{k}"), &format!("the preview takes no `{k}`")));
        }
        let effect =
            given.get("effectId").and_then(Value::as_str).ok_or_else(|| bad("/effectId", "`effectId` is required"))?;
        let frame = given
            .get("frame")
            .and_then(Value::as_u64)
            .and_then(|f| u32::try_from(f).ok())
            .ok_or_else(|| bad("/frame", "`frame` is required: the frame the drag began at"))?;
        let (project, scene, now) = self.session().and_then(place).ok_or_else(crate::cx::no_project)?;
        if now != frame {
            return Err(CommandError::with_details(
                "gesture.targetChanged",
                format!("the drag began at frame {frame}; the current frame is {now}"),
                json!({ "reason": "frame", "frame": frame, "currentFrame": now }),
            ));
        }
        let (id, _) = self
            .with_lent_session(|cx| effect_id(cx, effect, "/effectId"))
            .unwrap_or_else(|| Err(crate::cx::no_project()))?;
        let doc = self.session().and_then(|s| s.project.as_ref()).map(|p| p.doc.clone());
        let doc = doc.ok_or_else(crate::cx::no_project)?;
        let mut params = Map::new();
        // A transform names no other effect: the effect's own id goes in after it.
        let whose = json!(id.as_str());
        let command = match (given.get("press"), VALUE.map(|k| given.get(k))) {
            (Some(Value::Bool(true)), [None, None, None, None]) => {
                let found = found(&doc, &id).ok_or_else(|| CommandError::internal("the effect could not be read"))?;
                let s = self.session_mut().ok_or_else(crate::cx::no_project)?;
                let number = s.fx_press.last.saturating_add(1);
                s.fx_press = Presses { last: number, now: Some(Press { number, project, frame, effect: id, found }) };
                return Ok(json!({ "held": false, "press": number }));
            }
            (Some(_), _) => return Err(bad("/press", "`press` is true, and comes without a value")),
            (None, [Some(v), None, None, None]) => {
                params.insert("values".to_owned(), v.clone());
                params.insert("frame".to_owned(), json!(frame));
                params.insert("effectId".to_owned(), whose);
                VALUES
            }
            (None, [None, Some(m), None, None]) => {
                params.insert("matrix".to_owned(), m.clone());
                params.insert("effectId".to_owned(), whose);
                TRANSFORM
            }
            (None, [None, None, Some(t), None]) => {
                params.extend(t.as_object().ok_or_else(|| bad("/transform", "`transform` is an object"))?.clone());
                params.insert("effectId".to_owned(), whose);
                TRANSFORM
            }
            (None, [None, None, None, Some(s)]) => {
                params = s.as_object().ok_or_else(|| bad("/settings", "`settings` is an object"))?.clone();
                let block = params.get("blockId").and_then(Value::as_str).unwrap_or_default().to_owned();
                let of = self
                    .with_lent_session(|cx| open_block(cx, &block, "/settings/blockId"))
                    .unwrap_or_else(|| Err(crate::cx::no_project()))?;
                if of.effect != id {
                    return Err(bad("/settings/blockId", "the block belongs to another effect"));
                }
                SETTINGS
            }
            _ => return Err(bad("/values", "give one of `values`, `matrix`, `transform` and `settings`, or `press`")),
        };
        let seen = effect_state(&doc, &id).ok_or_else(|| CommandError::internal("the effect could not be read"))?;
        let params = Value::Object(params);
        let hold = Hold { project, scene, frame, effect: id, rev: doc.document_rev(), seen, command, params };
        self.held(&hold, |_| Ok(()))?;
        if let Some(s) = self.session_mut() {
            s.fx_hold = Some(hold);
        }
        Ok(json!({ "held": true }))
    }

    /// Runs a hold's command as a dry run and `read` on the document it would leave.
    fn held<T>(
        &mut self,
        hold: &Hold,
        read: impl FnOnce(&mut crate::cx::Cx) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let entry = self
            .registry()
            .get(hold.command)
            .copied()
            .ok_or_else(|| CommandError::internal(format!("unregistered command `{}`", hold.command)))?;
        let params = hold.params.clone();
        let mut out = None;
        let env = self.run_staged(&Origin::User, hold.command, entry.id(), "preview", true, |cx| {
            crate::run::run_step(cx, &entry, params, &InvokeOptions::default())?;
            // Contained here: what `read` runs is no handler, and an unwinding step would take the session with it.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(cx)));
            out =
                Some(made.unwrap_or_else(|_| Err(CommandError::internal("the preview's picture could not be built")))?);
            Ok(Value::Null)
        });
        match (env.error, out) {
            (Some(e), _) => Err(e),
            (None, Some(v)) => Ok(v),
            (None, None) => Err(CommandError::internal("the preview answered nothing")),
        }
    }

    /// `read` on the document as the held drag would leave it; `None` without a hold that stands. A hold whose command
    /// is refused now is dropped.
    pub(crate) fn with_hold<T>(
        &mut self,
        read: impl FnOnce(&mut crate::cx::Cx) -> Result<T, CommandError>,
    ) -> Option<T> {
        let mut hold = self.session()?.fx_hold.clone()?;
        let stands = self.session().is_some_and(|s| hold.stands(s));
        let out = if stands { self.held(&hold, read).ok() } else { None };
        if out.is_none()
            && let Some(s) = self.session_mut()
        {
            s.fx_hold = None;
        }
        out
    }
}
