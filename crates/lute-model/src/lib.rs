//! # lute-model
//!
//! The musical side of LuteStudio: instrument definitions (courses, strings, frets,
//! temperaments, bodies), factory presets of guitars and lutes, the tablature score model and
//! project serialisation.

pub mod demo;
pub mod instrument;
pub mod pitch;
pub mod presets;
pub mod score;
pub mod tabtext;

pub use instrument::{CourseDef, InstrumentDef, OutputDef, PickupSelect, SoundSettings, StringDef};
pub use pitch::{pitch_name, Temperament};
pub use score::*;
