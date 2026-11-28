//! Tablature score: projects, tracks, notes and their articulations.

use crate::instrument::InstrumentDef;
use lute_dsp::instrument::Quality;
use lute_dsp::reverb::{RoomParams, RoomPreset};
use lute_dsp::Technique;
use serde::{Deserialize, Serialize};

/// Ticks per quarter note.
pub const PPQ: i64 = 960;
pub type NoteId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Legato {
    #[default]
    None,
    /// Hammer-on or pull-off from the previous note on the course (chosen by pitch direction).
    Slur,
    /// Legato slide from the previous note on the course.
    Slide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SlideOut {
    #[default]
    None,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Harmonic {
    #[default]
    None,
    /// Touch the open string over the written fret.
    Natural,
    /// Stop the written fret and touch `offset` frets higher.
    Artificial(i8),
    /// Pick plus a graze of the thumb at the plucking point.
    Pinch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Stroke {
    /// Tirando: the finger moves across the string.
    #[default]
    Free,
    /// Apoyando: the finger comes to rest on the next string, driving the soundboard.
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Strum {
    #[default]
    None,
    /// From the bass courses towards the treble.
    Down,
    /// From the treble towards the bass.
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vibrato {
    pub depth_cents: f32,
    pub rate_hz: f32,
    /// Onset delay as a fraction of the note length.
    pub delay: f32,
}

impl Default for Vibrato {
    fn default() -> Self {
        Self { depth_cents: 18.0, rate_hz: 5.5, delay: 0.15 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BendPreset {
    Quarter,
    Half,
    Full,
    OneAndHalf,
    BendRelease,
    PreBendRelease,
}

impl BendPreset {
    pub const ALL: [BendPreset; 6] =
        [BendPreset::Quarter, BendPreset::Half, BendPreset::Full, BendPreset::OneAndHalf, BendPreset::BendRelease, BendPreset::PreBendRelease];

    pub fn label(self) -> &'static str {
        match self {
            BendPreset::Quarter => "¼ tone",
            BendPreset::Half => "½ (semitone)",
            BendPreset::Full => "Full (tone)",
            BendPreset::OneAndHalf => "1½ tones",
            BendPreset::BendRelease => "Bend & release",
            BendPreset::PreBendRelease => "Pre-bend & release",
        }
    }

    /// Breakpoints (fraction of note length, semitones).
    pub fn points(self) -> Vec<(f32, f32)> {
        match self {
            BendPreset::Quarter => vec![(0.0, 0.0), (0.25, 0.5)],
            BendPreset::Half => vec![(0.0, 0.0), (0.25, 1.0)],
            BendPreset::Full => vec![(0.0, 0.0), (0.3, 2.0)],
            BendPreset::OneAndHalf => vec![(0.0, 0.0), (0.35, 3.0)],
            BendPreset::BendRelease => vec![(0.0, 0.0), (0.25, 2.0), (0.55, 2.0), (0.85, 0.0)],
            BendPreset::PreBendRelease => vec![(0.0, 2.0), (0.4, 2.0), (0.8, 0.0)],
        }
    }
}

fn default_velocity() -> f32 {
    0.62
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Articulation {
    pub velocity: f32,
    pub technique: Option<Technique>,
    /// Plucking point (fraction of the scale length from the bridge). None = track default.
    pub position: Option<f32>,
    pub stroke: Stroke,
    /// Tone offset -1 (dolce) .. 1 (metallico).
    pub brightness: f32,
    pub legato: Legato,
    pub slide_out: SlideOut,
    /// Bend breakpoints (fraction of note length, semitones).
    pub bend: Option<Vec<(f32, f32)>>,
    pub vibrato: Option<Vibrato>,
    pub harmonic: Harmonic,
    pub palm_mute: f32,
    pub dead: bool,
    /// Ring on after the written duration until the course is played again.
    pub let_ring: bool,
    pub staccato: bool,
    pub accent: bool,
    /// Tremolo picking subdivision per quarter note (0 = off, 4 = 16ths, 8 = 32nds).
    pub tremolo: u8,
    pub strum: Strum,
    /// Total spread of a strum, milliseconds.
    pub strum_ms: f32,
    /// Tied from the previous note on the same course (no new attack).
    pub tie: bool,
}

impl Default for Articulation {
    fn default() -> Self {
        Self {
            velocity: default_velocity(),
            technique: None,
            position: None,
            stroke: Stroke::Free,
            brightness: 0.0,
            legato: Legato::None,
            slide_out: SlideOut::None,
            bend: None,
            vibrato: None,
            harmonic: Harmonic::None,
            palm_mute: 0.0,
            dead: false,
            let_ring: false,
            staccato: false,
            accent: false,
            tremolo: 0,
            strum: Strum::None,
            strum_ms: 30.0,
            tie: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: NoteId,
    pub tick: i64,
    pub dur: i64,
    pub course: u8,
    pub fret: u8,
    /// Microtonal offset (fretless instruments, maqam inflections).
    #[serde(default)]
    pub cents: f32,
    #[serde(default)]
    pub art: Articulation,
}

impl Note {
    pub fn end(&self) -> i64 {
        self.tick + self.dur
    }
}

/// A knock on the soundboard (golpe), not tied to a string.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Knock {
    pub id: NoteId,
    pub tick: i64,
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TabStyle {
    /// Modern numbers on lines, first course on top.
    #[default]
    Numeric,
    /// French lute tablature: letters, first course on top, diapasons below the staff.
    French,
    /// Italian lute tablature: numbers, first course at the bottom.
    Italian,
}

impl TabStyle {
    pub const ALL: [TabStyle; 3] = [TabStyle::Numeric, TabStyle::French, TabStyle::Italian];

    pub fn label(self) -> &'static str {
        match self {
            TabStyle::Numeric => "Modern",
            TabStyle::French => "French",
            TabStyle::Italian => "Italian",
        }
    }

    /// Glyph for a fret number.
    pub fn fret_glyph(self, fret: u8) -> String {
        match self {
            TabStyle::French => {
                // a b c d e f g h i k l m n ... (no j), as in historical sources.
                const L: &[u8] = b"abcdefghiklmnopqrstuvxyz";
                L.get(fret as usize).map(|c| (*c as char).to_string()).unwrap_or_else(|| fret.to_string())
            }
            TabStyle::Italian => {
                if fret == 10 {
                    "X".into()
                } else {
                    fret.to_string()
                }
            }
            TabStyle::Numeric => fret.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Humanize {
    /// Timing scatter, milliseconds (standard deviation-ish).
    pub timing_ms: f32,
    /// Velocity scatter 0..1.
    pub velocity: f32,
    /// Plucking-point scatter 0..1.
    pub position: f32,
}

impl Default for Humanize {
    fn default() -> Self {
        Self { timing_ms: 6.0, velocity: 0.35, position: 0.4 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: u64,
    pub name: String,
    pub instrument: InstrumentDef,
    pub notes: Vec<Note>,
    #[serde(default)]
    pub knocks: Vec<Knock>,
    pub volume_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub reverb_send: f32,
    pub tab_style: TabStyle,
    pub humanize: Humanize,
    pub color: [u8; 3],
}

impl Track {
    pub fn new(id: u64, instrument: InstrumentDef) -> Self {
        let style = match instrument.preset.as_str() {
            "ren-lute-6" | "ren-lute-8" | "baroque-lute" | "theorbo" | "archlute" | "baroque-guitar" => TabStyle::French,
            "vihuela" => TabStyle::Italian,
            _ => TabStyle::Numeric,
        };
        let palette = [[224, 160, 72], [110, 170, 220], [150, 200, 120], [210, 120, 150], [170, 140, 220], [100, 200, 190]];
        Self {
            id,
            name: instrument.name.clone(),
            instrument,
            notes: Vec::new(),
            knocks: Vec::new(),
            volume_db: 0.0,
            pan: 0.0,
            mute: false,
            solo: false,
            reverb_send: 1.0,
            tab_style: style,
            humanize: Humanize::default(),
            color: palette[(id as usize) % palette.len()],
        }
    }

    pub fn note(&self, id: NoteId) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn note_mut(&mut self, id: NoteId) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }

    pub fn sort(&mut self) {
        self.notes.sort_by_key(|n| (n.tick, n.course));
    }

    /// The previous note on the same course that ends at or before `tick` (+ tolerance).
    pub fn previous_on_course(&self, course: u8, tick: i64, exclude: NoteId) -> Option<&Note> {
        self.notes
            .iter()
            .filter(|n| n.course == course && n.id != exclude && n.tick < tick)
            .max_by_key(|n| n.tick)
    }

    pub fn end_tick(&self) -> i64 {
        let n = self.notes.iter().map(|n| n.end()).max().unwrap_or(0);
        let k = self.knocks.iter().map(|k| k.tick + PPQ / 4).max().unwrap_or(0);
        n.max(k)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub title: String,
    #[serde(default)]
    pub composer: String,
    pub tempo_bpm: f64,
    pub time_sig: (u8, u8),
    /// Reference pitch for A4 (440 modern, 415 baroque, 466 venetian, 392 French).
    pub a4: f64,
    pub tracks: Vec<Track>,
    pub room: RoomParams,
    pub room_preset: Option<RoomPreset>,
    pub reverb_mix: f32,
    pub master_db: f32,
    pub quality: Quality,
    pub loop_range: Option<(i64, i64)>,
    pub next_id: u64,
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    pub fn new() -> Self {
        Self {
            version: 1,
            title: "Untitled".into(),
            composer: String::new(),
            tempo_bpm: 84.0,
            time_sig: (4, 4),
            a4: 440.0,
            tracks: Vec::new(),
            room: RoomPreset::Chamber.params(),
            room_preset: Some(RoomPreset::Chamber),
            reverb_mix: 0.22,
            master_db: 0.0,
            quality: Quality::Standard,
            loop_range: None,
            next_id: 1,
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_track(&mut self, instrument: InstrumentDef) -> usize {
        let id = self.alloc_id();
        self.tracks.push(Track::new(id, instrument));
        self.tracks.len() - 1
    }

    pub fn ticks_per_beat(&self) -> i64 {
        PPQ * 4 / self.time_sig.1.max(1) as i64
    }

    pub fn ticks_per_measure(&self) -> i64 {
        self.ticks_per_beat() * self.time_sig.0.max(1) as i64
    }

    pub fn seconds_per_tick(&self) -> f64 {
        60.0 / (self.tempo_bpm.max(1.0) * PPQ as f64)
    }

    pub fn tick_to_seconds(&self, tick: i64) -> f64 {
        tick as f64 * self.seconds_per_tick()
    }

    pub fn seconds_to_tick(&self, s: f64) -> i64 {
        (s / self.seconds_per_tick()).round() as i64
    }

    pub fn end_tick(&self) -> i64 {
        self.tracks.iter().map(|t| t.end_tick()).max().unwrap_or(0)
    }

    /// Length in whole measures, with at least `min` measures.
    pub fn measure_count(&self, min: i64) -> i64 {
        let tpm = self.ticks_per_measure();
        ((self.end_tick() + tpm - 1) / tpm).max(min)
    }

    /// "bar.beat.tick" display of a tick position (1-based bars and beats).
    pub fn bbt(&self, tick: i64) -> (i64, i64, i64) {
        let tpm = self.ticks_per_measure();
        let tpb = self.ticks_per_beat();
        let bar = tick.div_euclid(tpm);
        let rem = tick.rem_euclid(tpm);
        (bar + 1, rem / tpb + 1, rem % tpb)
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        let mut p: Project = serde_json::from_str(s)?;
        // Make sure ids never collide after hand edits.
        let max_id = p
            .tracks
            .iter()
            .flat_map(|t| std::iter::once(t.id).chain(t.notes.iter().map(|n| n.id)).chain(t.knocks.iter().map(|k| k.id)))
            .max()
            .unwrap_or(0);
        p.next_id = p.next_id.max(max_id + 1);
        Ok(p)
    }
}

/// Standard note durations offered by the editor.
pub const DURATIONS: &[(i64, &str)] = &[
    (PPQ * 4, "Whole"),
    (PPQ * 2, "Half"),
    (PPQ, "Quarter"),
    (PPQ / 2, "Eighth"),
    (PPQ / 4, "16th"),
    (PPQ / 8, "32nd"),
];

/// Musical name for a duration in ticks (handles dots and triplets).
pub fn duration_name(ticks: i64) -> String {
    for &(d, name) in DURATIONS {
        if ticks == d {
            return name.to_string();
        }
        if ticks == d * 3 / 2 {
            return format!("Dotted {}", name.to_lowercase());
        }
        if ticks == d * 2 / 3 {
            return format!("{} triplet", name);
        }
    }
    format!("{ticks} ticks")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::classical;

    #[test]
    fn json_roundtrip() {
        let mut p = Project::new();
        let t = p.add_track(classical());
        let id = p.alloc_id();
        p.tracks[t].notes.push(Note { id, tick: 0, dur: PPQ, course: 2, fret: 3, cents: 0.0, art: Articulation::default() });
        let s = p.to_json().unwrap();
        let q = Project::from_json(&s).unwrap();
        assert_eq!(p, q);
    }

    #[test]
    fn bbt_and_french_glyphs() {
        let p = Project::new();
        assert_eq!(p.bbt(0), (1, 1, 0));
        assert_eq!(p.bbt(PPQ * 5 + 10), (2, 2, 10));
        assert_eq!(TabStyle::French.fret_glyph(0), "a");
        assert_eq!(TabStyle::French.fret_glyph(9), "k");
        assert_eq!(duration_name(PPQ * 3 / 2), "Dotted quarter");
    }
}
