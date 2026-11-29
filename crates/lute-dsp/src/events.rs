//! Performance events understood by the instrument model. These are deliberately
//! physical ("pluck this string here, with this part of the finger") rather than MIDI-like.

use serde::{Deserialize, Serialize};

/// What excites the string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Technique {
    /// Flesh of the fingertip (dolce, warm).
    Flesh,
    /// Nail with a little flesh — the modern classical tone.
    #[default]
    Nail,
    /// Plectrum / pick / risha.
    Pick,
    /// Side of the thumb (very warm, round).
    Thumb,
    /// Back of the nails flicking outwards, as in rasgueado.
    Rasgueado,
}

impl Technique {
    pub const ALL: [Technique; 5] = [Technique::Flesh, Technique::Nail, Technique::Pick, Technique::Thumb, Technique::Rasgueado];

    pub fn label(self) -> &'static str {
        match self {
            Technique::Flesh => "Flesh",
            Technique::Nail => "Nail",
            Technique::Pick => "Pick",
            Technique::Thumb => "Thumb",
            Technique::Rasgueado => "Rasgueado",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Technique::Flesh => "fl",
            Technique::Nail => "n",
            Technique::Pick => "pk",
            Technique::Thumb => "p",
            Technique::Rasgueado => "ras",
        }
    }

    /// Physical parameters of the contact: (contact width m, base release cutoff Hz,
    /// residual of the previous vibration after the contact, attack-noise centre Hz,
    /// attack-noise decay s, attack-noise level).
    pub fn contact(self) -> ContactModel {
        match self {
            Technique::Flesh => ContactModel {
                width_m: 0.009,
                cutoff_hz: 1900.0,
                residual: 0.10,
                noise_hz: 800.0,
                noise_decay_s: 0.0016,
                noise_level: 0.25,
            },
            Technique::Nail => ContactModel {
                width_m: 0.0035,
                cutoff_hz: 4800.0,
                residual: 0.18,
                noise_hz: 3200.0,
                noise_decay_s: 0.0009,
                noise_level: 0.55,
            },
            Technique::Pick => ContactModel {
                width_m: 0.0012,
                cutoff_hz: 8500.0,
                residual: 0.35,
                noise_hz: 4200.0,
                noise_decay_s: 0.0007,
                noise_level: 0.8,
            },
            Technique::Thumb => {
                ContactModel { width_m: 0.013, cutoff_hz: 1150.0, residual: 0.08, noise_hz: 550.0, noise_decay_s: 0.0022, noise_level: 0.3 }
            }
            Technique::Rasgueado => ContactModel {
                width_m: 0.004,
                cutoff_hz: 6200.0,
                residual: 0.25,
                noise_hz: 2600.0,
                noise_decay_s: 0.0015,
                noise_level: 1.0,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ContactModel {
    pub width_m: f64,
    pub cutoff_hz: f64,
    pub residual: f32,
    pub noise_hz: f64,
    pub noise_decay_s: f64,
    pub noise_level: f32,
}

/// Vibrato technique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum VibratoStyle {
    /// Classical / lute: rocking the finger along the string, pitch goes both ways.
    #[default]
    Axial,
    /// Steel-string / electric: pushing the string sideways, pitch only rises.
    Lateral,
}

/// Up to eight (time s, semitones) breakpoints, linearly interpolated, held after the last one.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct BendShape {
    pub points: [(f32, f32); 8],
    pub len: u8,
}

impl BendShape {
    pub fn from_points(pts: &[(f32, f32)]) -> Self {
        let mut s = BendShape::default();
        for (i, p) in pts.iter().take(8).enumerate() {
            s.points[i] = *p;
            s.len = (i + 1) as u8;
        }
        s
    }

    pub fn value_at(&self, t: f32) -> f32 {
        let n = self.len as usize;
        if n == 0 {
            return 0.0;
        }
        let pts = &self.points[..n];
        if t <= pts[0].0 {
            return pts[0].1;
        }
        for w in pts.windows(2) {
            let (t0, v0) = w[0];
            let (t1, v1) = w[1];
            if t <= t1 {
                let span = (t1 - t0).max(1e-6);
                let x = ((t - t0) / span).clamp(0.0, 1.0);
                // Smooth the transition a little: real bends accelerate and settle.
                let x = x * x * (3.0 - 2.0 * x);
                return v0 + (v1 - v0) * x;
            }
        }
        pts[n - 1].1
    }

    pub fn duration(&self) -> f32 {
        if self.len == 0 {
            0.0
        } else {
            self.points[self.len as usize - 1].0
        }
    }
}

/// A right-hand excitation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pluck {
    pub string: u16,
    /// Fret coordinate (may be fractional on fretless instruments).
    pub fret: f32,
    /// Additional microtonal offset in cents.
    pub cents: f32,
    /// 0..1 dynamic.
    pub velocity: f32,
    /// Plucking point as a fraction of the *open* scale length, measured from the bridge.
    pub position: f32,
    pub technique: Technique,
    /// Angle of the pluck relative to the soundboard normal in radians.
    /// Small = rest stroke (apoyando) driving the top directly; larger = free stroke.
    pub angle: f32,
    /// Tone offset in octaves of release cutoff (-1..1).
    pub brightness: f32,
    /// Harmonic touch point as a fraction of the vibrating length from the bridge.
    pub harmonic: Option<f32>,
    /// Fret-hand mute (dead note / "x").
    pub dead: bool,
    /// Palm mute amount 0..1.
    pub palm_mute: f32,
}

impl Default for Pluck {
    fn default() -> Self {
        Self {
            string: 0,
            fret: 0.0,
            cents: 0.0,
            velocity: 0.6,
            position: 0.13,
            technique: Technique::Nail,
            angle: 0.75,
            brightness: 0.0,
            harmonic: None,
            dead: false,
            palm_mute: 0.0,
        }
    }
}

/// Everything the sequencer can ask a string (or the instrument) to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StringEvent {
    Pluck(Pluck),
    /// Left-hand hammer-on (or tap): the finger strikes the string down onto a fret.
    HammerOn {
        string: u16,
        fret: f32,
        cents: f32,
        strength: f32,
    },
    /// Left-hand pull-off: the finger leaves the string sideways, plucking it.
    PullOff {
        string: u16,
        fret: f32,
        cents: f32,
        strength: f32,
    },
    /// The stopping finger glides to a new position over `time` seconds.
    Slide {
        string: u16,
        fret: f32,
        cents: f32,
        time: f32,
    },
    /// Silent repositioning of the stopping finger.
    SetFret {
        string: u16,
        fret: f32,
        cents: f32,
    },
    Bend {
        string: u16,
        shape: BendShape,
    },
    Vibrato {
        string: u16,
        depth_cents: f32,
        rate_hz: f32,
        delay_s: f32,
        style: VibratoStyle,
    },
    /// The note ends: fret finger lifts (if any) and the string is damped by `damp` (0 = let ring).
    Release {
        string: u16,
        damp: f32,
    },
    /// Right-hand palm mute applied to a string from now on.
    PalmMute {
        string: u16,
        amount: f32,
    },
    /// Finger squeak on a wound string during a position shift.
    Squeak {
        string: u16,
        intensity: f32,
        time: f32,
    },
    /// Knock on the soundboard (golpe) — excites only the body.
    BodyKnock {
        strength: f32,
        position: f32,
    },
    /// Damp everything quickly (stop button).
    AllOff,
    /// Immediately silence everything (seek / reset).
    Reset,
}

impl StringEvent {
    pub fn string(&self) -> Option<u16> {
        match *self {
            StringEvent::Pluck(p) => Some(p.string),
            StringEvent::HammerOn { string, .. }
            | StringEvent::PullOff { string, .. }
            | StringEvent::Slide { string, .. }
            | StringEvent::SetFret { string, .. }
            | StringEvent::Bend { string, .. }
            | StringEvent::Vibrato { string, .. }
            | StringEvent::Release { string, .. }
            | StringEvent::PalmMute { string, .. }
            | StringEvent::Squeak { string, .. } => Some(string),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bend_interpolates_and_holds() {
        let b = BendShape::from_points(&[(0.0, 0.0), (0.1, 2.0)]);
        assert_eq!(b.value_at(-1.0), 0.0);
        assert!((b.value_at(0.05) - 1.0).abs() < 1e-6);
        assert_eq!(b.value_at(5.0), 2.0);
    }
}
