//! # lute-dsp
//!
//! Real-time physical modelling of plucked lute-family instruments.
//!
//! * [`string::ModalString`] — stiff, lossy strings in two polarisations with analytic
//!   excitations (pluck position, contact width, release, angle), left-hand techniques
//!   (fretted/fretless slides, hammer-ons, pull-offs, bends, vibrato, harmonics), amplitude
//!   dependent pitch, finger squeaks, fret buzz and sympathetic coupling.
//! * [`body::BodyModel`] — procedurally generated modal bodies whose bridge admittance feeds
//!   back into string decay and whose radiation produces a decorrelated stereo image.
//! * [`instrument::Instrument`] — strings + bridge + body (or pickups + amp).
//! * [`reverb::Reverb`] and [`dynamics::Limiter`] for the master bus.

#![allow(clippy::needless_range_loop)]

pub mod amp;
pub mod body;
pub mod dynamics;
pub mod events;
pub mod filters;
pub mod instrument;
pub mod material;
pub mod reverb;
pub mod string;
pub mod util;

pub use body::{BodyConfig, BodyKind};
pub use events::{BendShape, Pluck, StringEvent, Technique, VibratoStyle};
pub use instrument::{Instrument, InstrumentConfig, OutputConfig, Quality};
pub use material::{StringMaterial, StringSpec};
pub use string::{StringSetup, StringView, CONTROL_BLOCK};

#[cfg(test)]
mod tests;
