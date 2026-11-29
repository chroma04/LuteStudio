//! Factory instruments: modern guitars and historical lutes.
//! Strings are specified by target tension (as string makers do); gauges are derived.

use crate::instrument::*;
use crate::pitch::{parse_pitch, Temperament};
use lute_dsp::amp::AmpParams;
use lute_dsp::body::{BodyConfig, BodyKind};
use lute_dsp::material::StringMaterial::{self, *};
use lute_dsp::{Technique, VibratoStyle};

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub build: fn() -> InstrumentDef,
}

pub const PRESETS: &[Preset] = &[
    Preset { id: "classical", name: "Classical Guitar", category: "Guitars", build: classical },
    Preset { id: "romantic", name: "Romantic Guitar (c.1830)", category: "Guitars", build: romantic },
    Preset { id: "steel", name: "Steel-String Dreadnought", category: "Guitars", build: steel },
    Preset { id: "twelve", name: "12-String Acoustic", category: "Guitars", build: twelve },
    Preset { id: "archtop", name: "Archtop Jazz Guitar", category: "Guitars", build: archtop },
    Preset { id: "electric", name: "Electric Guitar", category: "Guitars", build: electric },
    Preset { id: "baroque-guitar", name: "Baroque Guitar (5 course)", category: "Historical", build: baroque_guitar },
    Preset { id: "vihuela", name: "Vihuela de mano", category: "Historical", build: vihuela },
    Preset { id: "ren-lute-6", name: "Renaissance Lute (6 course)", category: "Lutes", build: ren_lute6 },
    Preset { id: "ren-lute-8", name: "Renaissance Lute (8 course)", category: "Lutes", build: ren_lute8 },
    Preset { id: "baroque-lute", name: "Baroque Lute (13 course, d minor)", category: "Lutes", build: baroque_lute },
    Preset { id: "archlute", name: "Archlute (14 course)", category: "Lutes", build: archlute },
    Preset { id: "theorbo", name: "Theorbo in A (14 course)", category: "Lutes", build: theorbo },
    Preset { id: "oud", name: "Oud (Arabic, fretless)", category: "World", build: oud },
    Preset { id: "mandolin", name: "Mandolin", category: "World", build: mandolin },
];

pub fn preset(id: &str) -> Option<InstrumentDef> {
    PRESETS.iter().find(|p| p.id == id).map(|p| (p.build)())
}

fn p(name: &str) -> f32 {
    parse_pitch(name).unwrap_or_else(|| panic!("bad pitch {name}"))
}

fn st(pitch: &str, mat: StringMaterial, kg: f32, len: f32) -> StringDef {
    let pt = p(pitch);
    StringDef { pitch: pt, material: mat, gauge_mm: gauge_for_tension(mat, len, pt, kg, 440.0) }
}

fn single(pitch: &str, mat: StringMaterial, kg: f32, len: f32) -> CourseDef {
    CourseDef { strings: vec![st(pitch, mat, kg, len)], fretted: true, length_mm: None }
}

fn unison(pitch: &str, mat: StringMaterial, kg: f32, len: f32) -> CourseDef {
    CourseDef { strings: vec![st(pitch, mat, kg, len), st(pitch, mat, kg, len)], fretted: true, length_mm: None }
}

/// Octave course: fundamental string plus a thinner string an octave higher.
fn octave(pitch: &str, mat: StringMaterial, kg: f32, high_mat: StringMaterial, len: f32) -> CourseDef {
    let low = st(pitch, mat, kg, len);
    let hp = low.pitch + 12.0;
    let high = StringDef { pitch: hp, material: high_mat, gauge_mm: gauge_for_tension(high_mat, len, hp, kg * 0.8, 440.0) };
    CourseDef { strings: vec![low, high], fretted: true, length_mm: None }
}

fn diapason(mut c: CourseDef, len: f32) -> CourseDef {
    c.fretted = false;
    c.length_mm = Some(len);
    c
}

#[allow(clippy::too_many_arguments)]
fn base(
    name: &str,
    preset: &str,
    courses: Vec<CourseDef>,
    scale: f32,
    frets: u8,
    body: BodyKind,
    tech: Technique,
    vib: VibratoStyle,
) -> InstrumentDef {
    InstrumentDef {
        name: name.to_string(),
        preset: preset.to_string(),
        courses,
        scale_mm: scale,
        bass_scale_mm: None,
        frets,
        fretless: false,
        temperament: Temperament::Equal,
        temperament_root: 0,
        capo: 0,
        course_spread_ms: 2.5,
        course_detune_cents: 1.6,
        body: BodyConfig::for_kind(body),
        output: OutputDef::default(),
        sound: SoundSettings::default(),
        default_technique: tech,
        default_position: 0.13,
        vibrato_style: vib,
        let_ring_open: true,
    }
}

pub fn classical() -> InstrumentDef {
    let l = 650.0;
    base(
        "Classical Guitar",
        "classical",
        vec![
            single("E4", Nylon, 7.4, l),
            single("B3", Nylon, 6.0, l),
            single("G3", Nylon, 5.4, l),
            single("D3", NylonWound, 7.3, l),
            single("A2", NylonWound, 7.3, l),
            single("E2", NylonWound, 7.2, l),
        ],
        l,
        19,
        BodyKind::Classical,
        Technique::Nail,
        VibratoStyle::Axial,
    )
}

pub fn romantic() -> InstrumentDef {
    let l = 630.0;
    let mut d = base(
        "Romantic Guitar",
        "romantic",
        vec![
            single("E4", Gut, 5.6, l),
            single("B3", Gut, 4.8, l),
            single("G3", Gut, 4.4, l),
            single("D3", GutWound, 5.2, l),
            single("A2", GutWound, 5.4, l),
            single("E2", GutWound, 5.4, l),
        ],
        l,
        18,
        BodyKind::Parlor,
        Technique::Flesh,
        VibratoStyle::Axial,
    );
    d.body.top_mass = 0.85;
    d.body.size = 0.92;
    d.default_position = 0.16;
    d
}

pub fn steel() -> InstrumentDef {
    let l = 645.0;
    let mut d = base(
        "Steel-String Dreadnought",
        "steel",
        vec![
            single("E4", SteelPlain, 10.6, l),
            single("B3", SteelPlain, 10.0, l),
            single("G3", BronzeWound, 11.8, l),
            single("D3", BronzeWound, 12.6, l),
            single("A2", BronzeWound, 11.8, l),
            single("E2", BronzeWound, 9.8, l),
        ],
        l,
        20,
        BodyKind::Dreadnought,
        Technique::Pick,
        VibratoStyle::Lateral,
    );
    d.default_position = 0.17;
    d.let_ring_open = false;
    d
}

pub fn twelve() -> InstrumentDef {
    let l = 645.0;
    let mut d = base(
        "12-String Acoustic",
        "twelve",
        vec![
            unison("E4", SteelPlain, 10.6, l),
            unison("B3", SteelPlain, 10.0, l),
            octave("G3", BronzeWound, 11.0, SteelPlain, l),
            octave("D3", BronzeWound, 11.8, SteelPlain, l),
            octave("A2", BronzeWound, 11.0, SteelPlain, l),
            octave("E2", BronzeWound, 9.6, BronzeWound, l),
        ],
        l,
        19,
        BodyKind::Dreadnought,
        Technique::Pick,
        VibratoStyle::Lateral,
    );
    d.body.size = 1.06;
    d.course_spread_ms = 3.5;
    d.course_detune_cents = 2.5;
    d.default_position = 0.17;
    d.let_ring_open = false;
    d
}

pub fn archtop() -> InstrumentDef {
    let l = 635.0;
    let mut d = base(
        "Archtop Jazz Guitar",
        "archtop",
        vec![
            single("E4", SteelPlain, 13.0, l),
            single("B3", SteelPlain, 12.5, l),
            single("G3", FlatWound, 14.0, l),
            single("D3", FlatWound, 14.5, l),
            single("A2", FlatWound, 14.0, l),
            single("E2", FlatWound, 12.5, l),
        ],
        l,
        20,
        BodyKind::Archtop,
        Technique::Pick,
        VibratoStyle::Lateral,
    );
    d.default_position = 0.22;
    d.let_ring_open = false;
    d
}

pub fn electric() -> InstrumentDef {
    let l = 648.0;
    let mut d = base(
        "Electric Guitar",
        "electric",
        vec![
            single("E4", SteelPlain, 7.4, l),
            single("B3", SteelPlain, 7.0, l),
            single("G3", SteelPlain, 7.5, l),
            single("D3", NickelWound, 8.3, l),
            single("A2", NickelWound, 8.8, l),
            single("E2", NickelWound, 7.9, l),
        ],
        l,
        22,
        BodyKind::SolidBody,
        Technique::Pick,
        VibratoStyle::Lateral,
    );
    d.output = OutputDef::Electric { pickup: PickupSelect::Neck, amp: AmpParams::default() };
    d.default_position = 0.12;
    d.sound.sympathetic = 0.3;
    d.sound.buzz = 0.1;
    d.let_ring_open = false;
    d
}

pub fn baroque_guitar() -> InstrumentDef {
    let l = 680.0;
    let mut d = base(
        "Baroque Guitar",
        "baroque-guitar",
        vec![
            single("E4", Gut, 4.4, l),
            unison("B3", Gut, 3.6, l),
            unison("G3", Gut, 3.4, l),
            unison("D4", Gut, 3.4, l),
            unison("A3", Gut, 3.2, l),
        ],
        l,
        10,
        BodyKind::BaroqueGuitar,
        Technique::Flesh,
        VibratoStyle::Axial,
    );
    d.default_position = 0.18;
    d.temperament = Temperament::QuarterCommaMeantone;
    d.temperament_root = 2;
    d
}

pub fn vihuela() -> InstrumentDef {
    let l = 580.0;
    base(
        "Vihuela de mano",
        "vihuela",
        vec![
            single("G4", Gut, 4.0, l),
            unison("D4", Gut, 3.5, l),
            unison("A3", Gut, 3.3, l),
            unison("F3", Gut, 3.3, l),
            octave("C3", GutWound, 3.4, Gut, l),
            octave("G2", GutWound, 3.6, Gut, l),
        ],
        l,
        10,
        BodyKind::Vihuela,
        Technique::Flesh,
        VibratoStyle::Axial,
    )
    .with(|d| {
        d.default_position = 0.17;
        d.temperament = Temperament::SixthCommaMeantone;
    })
}

fn lute_courses(l: f32, n: usize) -> Vec<CourseDef> {
    let mut c = vec![
        single("G4", Gut, 3.8, l),
        unison("D4", Gut, 3.3, l),
        unison("A3", Gut, 3.1, l),
        octave("F3", Gut, 3.1, Gut, l),
        octave("C3", GutWound, 3.2, Gut, l),
        octave("G2", GutWound, 3.4, Gut, l),
    ];
    let extra = ["F2", "D2", "C2"];
    for e in extra.iter().take(n.saturating_sub(6)) {
        c.push(octave(e, GutWound, 3.5, Gut, l));
    }
    c
}

pub fn ren_lute6() -> InstrumentDef {
    let l = 600.0;
    base("Renaissance Lute", "ren-lute-6", lute_courses(l, 6), l, 8, BodyKind::RenaissanceLute, Technique::Flesh, VibratoStyle::Axial).with(
        |d| {
            d.default_position = 0.19;
            d.course_spread_ms = 3.0;
            d.course_detune_cents = 2.2;
            d.temperament = Temperament::SixthCommaMeantone;
            d.temperament_root = 7;
        },
    )
}

pub fn ren_lute8() -> InstrumentDef {
    let l = 610.0;
    base("Renaissance Lute (8c)", "ren-lute-8", lute_courses(l, 8), l, 8, BodyKind::RenaissanceLute, Technique::Flesh, VibratoStyle::Axial)
        .with(|d| {
            d.default_position = 0.19;
            d.course_spread_ms = 3.0;
            d.course_detune_cents = 2.2;
            d.body.size = 1.05;
            d.temperament = Temperament::SixthCommaMeantone;
            d.temperament_root = 7;
        })
}

pub fn baroque_lute() -> InstrumentDef {
    let l = 700.0;
    let bass = 820.0;
    let mut courses = vec![
        single("F4", Gut, 3.6, l),
        unison("D4", Gut, 3.4, l),
        unison("A3", Gut, 3.2, l),
        unison("F3", Gut, 3.2, l),
        octave("D3", GutWound, 3.3, Gut, l),
        octave("A2", GutWound, 3.4, Gut, l),
    ];
    for n in ["G2", "F2", "E2", "D2", "C2", "Bb1", "A1"] {
        courses.push(diapason(octave(n, GutWound, 3.6, Gut, bass), bass));
    }
    base("Baroque Lute", "baroque-lute", courses, l, 9, BodyKind::BaroqueLute, Technique::Flesh, VibratoStyle::Axial).with(|d| {
        d.default_position = 0.16;
        d.course_spread_ms = 3.2;
        d.course_detune_cents = 2.0;
        d.temperament = Temperament::Vallotti;
    })
}

pub fn archlute() -> InstrumentDef {
    let l = 670.0;
    let bass = 1400.0;
    let mut courses = vec![
        single("G4", Gut, 3.8, l),
        unison("D4", Gut, 3.5, l),
        unison("A3", Gut, 3.3, l),
        unison("F3", Gut, 3.3, l),
        unison("C3", GutWound, 3.5, l),
        unison("G2", GutWound, 3.6, l),
    ];
    for n in ["F2", "E2", "D2", "C2", "B1", "A1", "G1", "F1"] {
        courses.push(diapason(single(n, GutWound, 4.2, bass), bass));
    }
    base("Archlute", "archlute", courses, l, 10, BodyKind::BaroqueLute, Technique::Flesh, VibratoStyle::Axial).with(|d| {
        d.default_position = 0.17;
        d.body.size = 1.08;
        d.temperament = Temperament::SixthCommaMeantone;
        d.temperament_root = 7;
    })
}

pub fn theorbo() -> InstrumentDef {
    let l = 880.0;
    let bass = 1600.0;
    let mut courses = vec![
        single("A3", Gut, 4.6, l),
        single("E3", Gut, 4.6, l),
        single("B3", Gut, 5.0, l),
        single("G3", Gut, 5.0, l),
        single("D3", GutWound, 5.2, l),
        single("A2", GutWound, 5.6, l),
    ];
    for n in ["G2", "F2", "E2", "D2", "C2", "B1", "A1", "G1"] {
        courses.push(diapason(single(n, GutWound, 5.6, bass), bass));
    }
    base("Theorbo", "theorbo", courses, l, 10, BodyKind::Theorbo, Technique::Flesh, VibratoStyle::Axial).with(|d| {
        d.default_position = 0.15;
        d.sound.sympathetic = 0.8;
        d.temperament = Temperament::QuarterCommaMeantone;
        d.temperament_root = 2;
    })
}

pub fn oud() -> InstrumentDef {
    let l = 610.0;
    let mut d = base(
        "Oud",
        "oud",
        vec![
            unison("C4", Nylon, 4.2, l),
            unison("G3", Nylon, 4.0, l),
            unison("D3", NylonWound, 4.2, l),
            unison("A2", NylonWound, 4.4, l),
            unison("F2", NylonWound, 4.6, l),
            single("C2", NylonWound, 5.0, l),
        ],
        l,
        24,
        BodyKind::Oud,
        Technique::Pick,
        VibratoStyle::Axial,
    );
    d.fretless = true;
    d.default_position = 0.2;
    d.course_spread_ms = 1.5;
    d
}

pub fn mandolin() -> InstrumentDef {
    let l = 350.0;
    let mut d = base(
        "Mandolin",
        "mandolin",
        vec![
            unison("E5", SteelPlain, 7.3, l),
            unison("A4", SteelPlain, 7.4, l),
            unison("D4", BronzeWound, 8.2, l),
            unison("G3", BronzeWound, 9.0, l),
        ],
        l,
        20,
        BodyKind::Mandolin,
        Technique::Pick,
        VibratoStyle::Lateral,
    );
    d.default_position = 0.2;
    d.course_spread_ms = 2.0;
    d.let_ring_open = false;
    d
}

trait With {
    fn with(self, f: impl FnOnce(&mut Self)) -> Self;
}

impl With for InstrumentDef {
    fn with(mut self, f: impl FnOnce(&mut Self)) -> Self {
        f(&mut self);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lute_dsp::instrument::{Instrument, Quality};

    #[test]
    fn presets_build_and_have_sane_tensions() {
        for pr in PRESETS {
            let d = (pr.build)();
            assert!(!d.courses.is_empty(), "{}", pr.id);
            for (ci, c) in d.courses.iter().enumerate() {
                let len = d.course_scale_mm(ci);
                for s in &c.strings {
                    let kg = tension_kg(s, len, 440.0);
                    assert!(kg > 1.5 && kg < 25.0, "{} course {ci} tension {kg}", pr.id);
                    assert!(s.gauge_mm > 0.15 && s.gauge_mm < 3.5, "{} gauge {}", pr.id, s.gauge_mm);
                }
            }
            let cfg = d.to_config(440.0, Quality::Eco, 1);
            assert_eq!(cfg.strings.len(), d.string_count());
            let _ = Instrument::new(&cfg, 44100.0);
        }
    }

    #[test]
    fn capo_and_temperament_pitch() {
        let mut g = classical();
        assert_eq!(g.note_pitch(0, 0.0, 0.0), 64.0);
        g.capo = 2;
        assert_eq!(g.note_pitch(0, 0.0, 0.0), 66.0);
        assert_eq!(g.note_pitch(5, 3.0, 0.0), 45.0);
        let lute = ren_lute6();
        assert!((lute.note_pitch(0, 0.0, 0.0) - 67.0).abs() < 0.2);
        assert!(g.positions_for_pitch(64.0).len() >= 3);
    }
}
