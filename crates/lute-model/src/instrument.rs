//! Musician-facing instrument definitions (courses, strings, frets, body) and their translation
//! into the physical model.

use crate::pitch::Temperament;
use lute_dsp::amp::AmpParams;
use lute_dsp::body::BodyConfig;
use lute_dsp::instrument::{InstrumentConfig, OutputConfig, Quality};
use lute_dsp::material::{StringMaterial, StringSpec};
use lute_dsp::string::StringSetup;
use lute_dsp::util::{hash64, hash_bipolar, midi_to_hz, PI};
use lute_dsp::{Technique, VibratoStyle};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StringDef {
    /// Open pitch as a MIDI note number.
    pub pitch: f32,
    pub material: StringMaterial,
    pub gauge_mm: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourseDef {
    /// The strings of the course. The first one defines the written pitch.
    pub strings: Vec<StringDef>,
    /// Stopped on the fingerboard (false for diapasons / off-board basses).
    pub fretted: bool,
    /// Vibrating length override in millimetres (extended basses), otherwise the scale length.
    #[serde(default)]
    pub length_mm: Option<f32>,
}

impl CourseDef {
    pub fn pitch(&self) -> f32 {
        self.strings.first().map(|s| s.pitch).unwrap_or(60.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PickupSelect {
    Neck,
    NeckMiddle,
    #[default]
    Middle,
    MiddleBridge,
    Bridge,
    NeckBridge,
}

impl PickupSelect {
    pub const ALL: [PickupSelect; 6] = [
        PickupSelect::Neck,
        PickupSelect::NeckMiddle,
        PickupSelect::Middle,
        PickupSelect::MiddleBridge,
        PickupSelect::Bridge,
        PickupSelect::NeckBridge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PickupSelect::Neck => "Neck",
            PickupSelect::NeckMiddle => "Neck + middle",
            PickupSelect::Middle => "Middle",
            PickupSelect::MiddleBridge => "Middle + bridge",
            PickupSelect::Bridge => "Bridge",
            PickupSelect::NeckBridge => "Neck + bridge",
        }
    }

    /// Pickup positions as fractions of the scale length from the bridge, with weights.
    pub fn points(self) -> [(f64, f64); 2] {
        let (n, m, b) = (0.248, 0.152, 0.063);
        match self {
            PickupSelect::Neck => [(n, 1.0), (0.0, 0.0)],
            PickupSelect::NeckMiddle => [(n, 0.7), (m, 0.7)],
            PickupSelect::Middle => [(m, 1.0), (0.0, 0.0)],
            PickupSelect::MiddleBridge => [(m, 0.7), (b, 0.9)],
            PickupSelect::Bridge => [(b, 1.3), (0.0, 0.0)],
            PickupSelect::NeckBridge => [(n, 0.7), (b, 0.9)],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum OutputDef {
    Acoustic { width: f32, mic_distance: f32 },
    Electric { pickup: PickupSelect, amp: AmpParams },
}

impl Default for OutputDef {
    fn default() -> Self {
        OutputDef::Acoustic { width: 0.75, mic_distance: 0.35 }
    }
}

/// Extra-physical behaviours of the instrument as played.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundSettings {
    pub sympathetic: f32,
    pub fret_noise: f32,
    pub attack_noise: f32,
    pub buzz: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self { sympathetic: 0.6, fret_noise: 0.6, attack_noise: 0.6, buzz: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InstrumentDef {
    pub name: String,
    /// Preset this definition was derived from (informational).
    #[serde(default)]
    pub preset: String,
    /// Courses from the highest-pitched (first course) downwards.
    pub courses: Vec<CourseDef>,
    /// Treble-side scale length in millimetres.
    pub scale_mm: f32,
    /// Bass-side scale length for fanned frets (multi-scale), if any.
    #[serde(default)]
    pub bass_scale_mm: Option<f32>,
    pub frets: u8,
    pub fretless: bool,
    pub temperament: Temperament,
    pub temperament_root: u8,
    pub capo: u8,
    /// Milliseconds between the strings of a course when plucked together.
    pub course_spread_ms: f32,
    /// Detuning between the strings of a course (cents).
    pub course_detune_cents: f32,
    pub body: BodyConfig,
    pub output: OutputDef,
    pub sound: SoundSettings,
    pub default_technique: Technique,
    /// Default plucking point as a fraction of the scale length from the bridge.
    pub default_position: f32,
    pub vibrato_style: VibratoStyle,
    /// Whether open strings ring on by default (lute and classical practice).
    pub let_ring_open: bool,
}

impl InstrumentDef {
    pub fn course_count(&self) -> usize {
        self.courses.len()
    }

    pub fn fretted_courses(&self) -> usize {
        self.courses.iter().filter(|c| c.fretted).count()
    }

    pub fn string_count(&self) -> usize {
        self.courses.iter().map(|c| c.strings.len()).sum()
    }

    /// Physical string indices for each course.
    pub fn course_strings(&self) -> Vec<Vec<u16>> {
        let mut idx = 0u16;
        self.courses
            .iter()
            .map(|c| {
                let v: Vec<u16> = (0..c.strings.len() as u16).map(|i| idx + i).collect();
                idx += c.strings.len() as u16;
                v
            })
            .collect()
    }

    /// Course of each physical string.
    pub fn string_course(&self) -> Vec<usize> {
        self.courses.iter().enumerate().flat_map(|(ci, c)| std::iter::repeat_n(ci, c.strings.len())).collect()
    }

    /// Vibrating length (mm) of a course, including fanned frets and extended basses.
    pub fn course_scale_mm(&self, course: usize) -> f32 {
        let c = &self.courses[course];
        if let Some(l) = c.length_mm {
            return l;
        }
        match self.bass_scale_mm {
            Some(bass) if self.courses.len() > 1 => {
                let fretted: Vec<usize> = (0..self.courses.len()).filter(|&i| self.courses[i].fretted).collect();
                let pos = fretted.iter().position(|&i| i == course).unwrap_or(0) as f32;
                let t = pos / (fretted.len().max(2) - 1) as f32;
                self.scale_mm + (bass - self.scale_mm) * t
            }
            _ => self.scale_mm,
        }
    }

    /// Semitone offsets of each fret position for a string of the given open pitch,
    /// realising the temperament exactly (as with "true temperament" fretting).
    pub fn fret_semis(&self, open_pitch: f32) -> Vec<f64> {
        let pc = open_pitch.round() as i32;
        let base = self.temperament.offset(pc, self.temperament_root);
        let max = if self.fretless { 36 } else { self.frets as i32 + self.capo as i32 + 1 };
        (0..=max)
            .map(|n| n as f64 + (self.temperament.offset(pc + n, self.temperament_root) - base) / 100.0)
            .collect()
    }

    /// Distance of fret `n` from the nut as a fraction of the scale length (for drawing).
    pub fn fret_fraction(&self, open_pitch: f32, n: f32) -> f32 {
        if n <= 0.0 {
            return 0.0;
        }
        let semis = if self.fretless {
            n as f64
        } else {
            let s = self.fret_semis(open_pitch);
            let i = (n.floor() as usize).min(s.len() - 1);
            let t = (n - n.floor()) as f64;
            if i + 1 < s.len() {
                s[i] * (1.0 - t) + s[i + 1] * t
            } else {
                s[i]
            }
        };
        (1.0 - 2f64.powf(-semis / 12.0)) as f32
    }

    /// Written pitch of a note on a course (MIDI, includes capo and temperament).
    pub fn note_pitch(&self, course: usize, fret: f32, cents: f32) -> f32 {
        let Some(c) = self.courses.get(course) else { return 60.0 };
        let open = c.pitch();
        let sounding = if c.fretted { fret + self.capo as f32 } else { 0.0 };
        let temper = if self.fretless {
            0.0
        } else {
            let s = self.fret_semis(open);
            let i = (sounding.round().max(0.0) as usize).min(s.len() - 1);
            (s[i] - i as f64) as f32
        };
        let open_t = self.temperament.offset(open.round() as i32, self.temperament_root) as f32 / 100.0;
        open + sounding + temper + open_t + cents / 100.0
    }

    /// Which (course, fret) combinations produce a given pitch (for re-fingering).
    pub fn positions_for_pitch(&self, midi: f32) -> Vec<(usize, u8)> {
        let mut v = Vec::new();
        for (ci, c) in self.courses.iter().enumerate() {
            let rel = midi - c.pitch() - if c.fretted { self.capo as f32 } else { 0.0 };
            let f = rel.round();
            if (rel - f).abs() > 0.3 {
                continue;
            }
            if c.fretted && f >= 0.0 && f <= self.frets as f32 {
                v.push((ci, f as u8));
            } else if !c.fretted && f == 0.0 {
                v.push((ci, 0));
            }
        }
        v
    }

    /// Build the physical model description.
    pub fn to_config(&self, a4: f64, quality: Quality, seed: u64) -> InstrumentConfig {
        let mut strings = Vec::new();
        for (ci, c) in self.courses.iter().enumerate() {
            let len = self.course_scale_mm(ci) as f64 / 1000.0;
            let n = c.strings.len();
            for (si, s) in c.strings.iter().enumerate() {
                let open_t = self.temperament.offset(s.pitch.round() as i32, self.temperament_root);
                let mut detune = 0.0;
                if n > 1 {
                    let side = if si % 2 == 0 { -0.5 } else { 0.5 };
                    let h = hash_bipolar(seed ^ hash64((ci * 16 + si) as u64));
                    detune = self.course_detune_cents as f64 * (side + 0.35 * h);
                }
                let fret_semis = if c.fretted { self.fret_semis(s.pitch) } else { vec![0.0] };
                strings.push(StringSetup {
                    spec: StringSpec {
                        length_m: len,
                        freq_hz: midi_to_hz(s.pitch as f64 + open_t / 100.0, a4),
                        material: s.material,
                        gauge_mm: s.gauge_mm as f64,
                    },
                    fret_semis,
                    fretless: self.fretless && c.fretted,
                    detune_cents: detune,
                    seed: hash64(seed ^ ((ci as u64) << 8) ^ si as u64),
                });
            }
        }
        let output = match self.output {
            OutputDef::Acoustic { width, mic_distance } => OutputConfig::Acoustic { width, mic_distance },
            OutputDef::Electric { pickup, amp } => {
                let scale = self.scale_mm as f64 / 1000.0;
                let pts = pickup.points();
                OutputConfig::Electric { pickups: [(pts[0].0 * scale, pts[0].1), (pts[1].0 * scale, pts[1].1)], amp }
            }
        };
        let buzz = self.sound.buzz;
        InstrumentConfig {
            strings,
            body: self.body,
            output,
            quality,
            sympathetic: self.sound.sympathetic,
            fret_noise: self.sound.fret_noise,
            attack_noise: self.sound.attack_noise,
            buzz,
        }
    }
}

/// Gauge (mm) giving the requested tension (kg) for a string.
pub fn gauge_for_tension(material: StringMaterial, length_mm: f32, pitch: f32, tension_kg: f32, a4: f64) -> f32 {
    let f = midi_to_hz(pitch as f64, a4);
    let l = length_mm as f64 / 1000.0;
    let t = tension_kg as f64 * 9.80665;
    let mu = t / (2.0 * l * f).powi(2);
    let rho = material.props().density;
    let d = (4.0 * mu / (PI * rho)).sqrt();
    (d * 1000.0) as f32
}

/// Tension in kg of a string definition on a given vibrating length.
pub fn tension_kg(s: &StringDef, length_mm: f32, a4: f64) -> f32 {
    StringSpec {
        length_m: length_mm as f64 / 1000.0,
        freq_hz: midi_to_hz(s.pitch as f64, a4),
        material: s.material,
        gauge_mm: s.gauge_mm as f64,
    }
    .tension_kg() as f32
}
