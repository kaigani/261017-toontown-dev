//! # tt-colour — colour engine
//!
//! The pure colour library of 03 (no document access): RGB ↔ HSB conversion ([`hsb`]), Tint Offset and Tint Blend
//! ([`tint`], 03 §4.5–§4.6), gradient stops ([`gradient`], 03 §6.4) and the palette JSON of 03 §12.3 read with its
//! rules and bounds ([`value`]). The commands over palettes, styles and swatches live in the executor
//! (`commands/colour_*.rs`) and call these functions, so the window's preview (`dryRun`) and the commit are one
//! computation.
//!
//! Every function uses only `+ − × ÷` and rounding on finite values: the same inputs give the same outputs on every
//! platform (determinism, 06 §4.6 and 09 §11).
//!
//! Spec sections: 03 §1; 03 §3–§5; 03 §7; 03 §9–§12. Milestones: M2 (model and paint), M7 (complete).

pub mod gradient;
pub mod hsb;
pub mod tint;
pub mod value;

/// Crate name as linked into the engine (the headless self-test lists it to prove the crate is present).
pub const NAME: &str = env!("CARGO_PKG_NAME");

/// Spec sections this crate is responsible for.
pub const SPEC_SECTIONS: &[&str] = &["03 §1", "03 §3–§5", "03 §7", "03 §9–§12"];

/// Milestone(s) in which this crate receives its implementation (plan §4).
pub const MILESTONE: &str = "M2 (model and paint), M7 (complete)";
