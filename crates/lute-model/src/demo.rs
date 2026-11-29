//! Built-in demonstration projects (original material) that exercise the instrument models.

use crate::presets;
use crate::score::*;
use lute_dsp::reverb::RoomPreset;
use lute_dsp::Technique;

pub struct Demo {
    pub name: &'static str,
    pub build: fn() -> Project,
}

pub const DEMOS: &[Demo] = &[
    Demo { name: "Étude in A minor — classical guitar", build: etude },
    Demo { name: "Pavane — Renaissance lute (French tablature, A=415)", build: pavane },
    Demo { name: "Porch Blues — steel-string (bends, slides, palm mute)", build: blues },
    Demo { name: "Taqsim sketch — fretless oud", build: taqsim },
];

struct B<'a> {
    p: &'a mut Project,
    t: usize,
}

impl B<'_> {
    fn note(&mut self, tick: i64, dur: i64, course: u8, fret: u8, f: impl FnOnce(&mut Articulation)) -> NoteId {
        let id = self.p.alloc_id();
        let mut art = Articulation::default();
        f(&mut art);
        self.p.tracks[self.t].notes.push(Note { id, tick, dur, course: course - 1, fret, cents: 0.0, art });
        id
    }

    fn pitch(&mut self, tick: i64, dur: i64, pitch: &str, max_fret: u8, f: impl FnOnce(&mut Articulation)) -> NoteId {
        let midi = crate::pitch::parse_pitch(pitch).expect("pitch");
        let inst = &self.p.tracks[self.t].instrument;
        let (c, fr) = inst
            .positions_for_pitch(midi)
            .into_iter()
            .filter(|&(_, fr)| fr <= max_fret)
            .min_by_key(|&(c, _)| c)
            .unwrap_or_else(|| panic!("no position for {pitch}"));
        self.note(tick, dur, c as u8 + 1, fr, f)
    }
}

const Q: i64 = PPQ;
const E: i64 = PPQ / 2;
const S: i64 = PPQ / 4;

pub fn etude() -> Project {
    let mut p = Project::new();
    p.title = "Étude in A minor".into();
    p.composer = "LuteStudio demo".into();
    p.tempo_bpm = 76.0;
    p.time_sig = (3, 4);
    p.room = RoomPreset::Salon.params();
    p.room_preset = Some(RoomPreset::Salon);
    p.reverb_mix = 0.2;
    let t = p.add_track(presets::classical());
    p.tracks[t].name = "Guitar".into();
    let mut b = B { p: &mut p, t };
    let bar = 3 * Q;
    // (bass course, bass fret, [c3, c2, c1] frets)
    let chords: [(u8, u8, [u8; 3]); 8] = [
        (5, 0, [2, 1, 0]), // Am
        (4, 0, [2, 3, 1]), // Dm
        (6, 3, [0, 0, 1]), // G7
        (5, 3, [0, 1, 0]), // C
        (4, 3, [2, 1, 0]), // Fmaj7
        (4, 0, [2, 3, 1]), // Dm
        (6, 0, [1, 0, 0]), // E7
        (5, 0, [2, 1, 0]), // Am
    ];
    // Section A: p i m a m i arpeggios.
    for (i, &(bc, bf, up)) in chords.iter().enumerate() {
        let t0 = i as i64 * bar;
        let swell = 0.48 + 0.06 * ((i % 4) as f32);
        b.note(t0, bar, bc, bf, |a| {
            a.velocity = swell + 0.1;
            a.technique = Some(Technique::Thumb);
            a.let_ring = true;
        });
        for (j, &c) in [3u8, 2, 1, 2, 3].iter().enumerate() {
            let fret = up[(3 - c) as usize];
            b.note(t0 + (j as i64 + 1) * E, E, c, fret, |a| {
                a.velocity = swell - 0.06 + if c == 1 { 0.06 } else { 0.0 };
                a.let_ring = true;
                a.position = Some(0.12);
            });
        }
    }
    // Section B: melody with slurs on the first course, rest strokes and vibrato.
    let slur_to = [1u8, 3, 3, 1, 1, 3, 1, 1];
    for (i, &(bc, bf, up)) in chords.iter().enumerate() {
        let t0 = (8 + i) as i64 * bar;
        let swell = 0.52 + 0.05 * ((i % 4) as f32);
        b.note(t0, bar, bc, bf, |a| {
            a.velocity = swell + 0.08;
            a.technique = Some(Technique::Thumb);
            a.let_ring = true;
        });
        b.note(t0 + E, E, 3, up[0], |a| {
            a.velocity = swell - 0.08;
            a.let_ring = true;
        });
        b.note(t0 + 2 * E, E, 2, up[1], |a| {
            a.velocity = swell - 0.05;
            a.let_ring = true;
        });
        let base = up[2];
        b.note(t0 + 3 * E, S, 1, base, |a| {
            a.velocity = swell + 0.12;
            a.stroke = Stroke::Rest;
            a.position = Some(0.1);
        });
        b.note(t0 + 3 * E + S, S, 1, slur_to[i], |a| {
            a.velocity = swell;
            a.legato = Legato::Slur;
        });
        b.note(t0 + 4 * E, E, 1, base, |a| {
            a.velocity = swell;
            a.legato = Legato::Slur;
            a.let_ring = true;
        });
        b.note(t0 + 5 * E, E, 2, up[1], |a| {
            a.velocity = swell - 0.05;
            a.let_ring = true;
            if i == 7 {
                a.vibrato = Some(Vibrato::default());
            }
        });
    }
    // Coda: natural harmonics at the 12th fret, then a strummed A minor chord.
    let t0 = 16 * bar;
    for (j, c) in [5u8, 4, 3, 2, 1].iter().enumerate() {
        b.note(t0 + j as i64 * E, bar - j as i64 * E, *c, 12, |a| {
            a.velocity = 0.62;
            a.harmonic = Harmonic::Natural;
            a.let_ring = true;
            a.position = Some(0.2);
        });
    }
    let t1 = 17 * bar;
    for (c, f) in [(5u8, 0u8), (4, 2), (3, 2), (2, 1), (1, 0)] {
        b.note(t1, bar * 2, c, f, |a| {
            a.velocity = 0.6;
            a.strum = Strum::Down;
            a.strum_ms = 70.0;
            a.technique = Some(Technique::Flesh);
            a.position = Some(0.2);
            if c == 1 {
                a.vibrato = Some(Vibrato { depth_cents: 14.0, rate_hz: 5.0, delay: 0.25 });
            }
        });
    }
    p
}

pub fn pavane() -> Project {
    let mut p = Project::new();
    p.title = "Pavane".into();
    p.composer = "LuteStudio demo".into();
    p.tempo_bpm = 72.0;
    p.time_sig = (4, 4);
    p.a4 = 415.0;
    p.room = RoomPreset::Chapel.params();
    p.room_preset = Some(RoomPreset::Chapel);
    p.reverb_mix = 0.26;
    let t = p.add_track(presets::ren_lute6());
    p.tracks[t].name = "Lute".into();
    let mut b = B { p: &mut p, t };
    let h = 2 * Q;
    // Chord shapes as (course, fret).
    let gm: &[(u8, u8)] = &[(6, 0), (5, 2), (4, 2), (3, 1), (2, 0), (1, 0)];
    let f: &[(u8, u8)] = &[(5, 0), (4, 0), (3, 0), (2, 3), (1, 2)];
    let d: &[(u8, u8)] = &[(5, 2), (4, 1), (3, 0), (2, 0), (1, 2)];
    let bb: &[(u8, u8)] = &[(6, 3), (5, 2), (4, 0), (3, 1), (2, 0), (1, 3)];
    let chords1 = [gm, f, gm, d, bb, f, gm, d];
    for (i, ch) in chords1.iter().enumerate() {
        for &(c, fr) in ch.iter() {
            b.note(i as i64 * h, h, c, fr, |a| {
                a.velocity = if c >= 5 { 0.55 } else { 0.47 };
                a.strum = Strum::Down;
                a.strum_ms = 28.0;
            });
        }
    }
    // Final chord of the first strain.
    for &(c, fr) in gm {
        b.note(8 * h, 2 * h, c, fr, |a| {
            a.velocity = 0.5;
            a.strum = Strum::Down;
            a.strum_ms = 45.0;
            a.let_ring = true;
        });
    }
    // Second strain: divisions over bass notes.
    let start = 10 * h;
    let basses: [(u8, u8); 8] = [(6, 0), (4, 0), (6, 0), (5, 2), (6, 3), (4, 0), (6, 0), (5, 2)];
    let melody: [[&str; 4]; 8] = [
        ["D5", "C5", "Bb4", "A4"],
        ["C5", "Bb4", "A4", "G4"],
        ["Bb4", "A4", "G4", "F4"],
        ["A4", "G4", "F#4", "E4"],
        ["D4", "F4", "Bb4", "D5"],
        ["C5", "A4", "F4", "A4"],
        ["G4", "Bb4", "D5", "C5"],
        ["Bb4", "A4", "G4", "F#4"],
    ];
    for i in 0..8 {
        let t0 = start + i as i64 * h;
        let (bc, bf) = basses[i];
        b.note(t0, h, bc, bf, |a| {
            a.velocity = 0.55;
            a.technique = Some(Technique::Thumb);
        });
        for (j, n) in melody[i].iter().enumerate() {
            b.pitch(t0 + j as i64 * E, E, n, 7, |a| {
                a.velocity = if j == 0 { 0.6 } else { 0.5 };
            });
        }
    }
    for &(c, fr) in gm {
        b.note(start + 8 * h, 2 * h, c, fr, |a| {
            a.velocity = 0.52;
            a.strum = Strum::Down;
            a.strum_ms = 60.0;
            a.let_ring = true;
            if c == 1 {
                a.vibrato = Some(Vibrato { depth_cents: 12.0, rate_hz: 4.5, delay: 0.3 });
            }
        });
    }
    p
}

pub fn blues() -> Project {
    let mut p = Project::new();
    p.title = "Porch Blues".into();
    p.composer = "LuteStudio demo".into();
    p.tempo_bpm = 92.0;
    p.time_sig = (4, 4);
    p.room = RoomPreset::Studio.params();
    p.room_preset = Some(RoomPreset::Studio);
    p.reverb_mix = 0.16;
    let t = p.add_track(presets::steel());
    p.tracks[t].name = "Acoustic".into();
    let mut b = B { p: &mut p, t };
    let bar = 4 * Q;
    let long = Q * 2 / 3;
    let short = Q / 3;
    // Bars 1-2: palm-muted shuffle on the low strings.
    for m in 0..2 {
        for beat in 0..4 {
            let t0 = m * bar + beat * Q;
            let up = if beat % 2 == 0 { 2 } else { 4 };
            for (dt, d) in [(0, long), (long, short)] {
                b.note(t0 + dt, d, 6, 0, |a| {
                    a.palm_mute = 0.55;
                    a.velocity = if dt == 0 { 0.7 } else { 0.55 };
                });
                b.note(t0 + dt, d, 5, up, |a| {
                    a.palm_mute = 0.45;
                    a.velocity = if dt == 0 { 0.66 } else { 0.5 };
                });
            }
        }
    }
    // Bar 3: E7 strums.
    let e7: [(u8, u8); 6] = [(6, 0), (5, 2), (4, 0), (3, 1), (2, 0), (1, 0)];
    for (k, (dt, dir)) in [
        (0, Strum::Down),
        (long, Strum::Up),
        (Q, Strum::Down),
        (Q + long, Strum::Up),
        (2 * Q, Strum::Down),
        (3 * Q, Strum::Down),
        (3 * Q + long, Strum::Up),
    ]
    .iter()
    .enumerate()
    {
        for &(c, fr) in e7.iter() {
            if *dir == Strum::Up && c >= 5 {
                continue;
            }
            b.note(2 * bar + dt, if k == 4 { Q } else { short.max(Q / 2) }, c, fr, |a| {
                a.strum = *dir;
                a.strum_ms = 16.0;
                a.velocity = if *dir == Strum::Down { 0.72 } else { 0.5 };
                a.accent = k == 4;
            });
        }
    }
    // Bar 4: lick with hammer-on, quarter-tone curl and vibrato.
    let t0 = 3 * bar;
    b.note(t0, long, 3, 0, |a| a.velocity = 0.7);
    b.note(t0 + long, short, 3, 2, |a| {
        a.legato = Legato::Slur;
        a.velocity = 0.6;
    });
    b.note(t0 + Q, E, 2, 3, |a| a.velocity = 0.7);
    b.note(t0 + Q + E, E, 2, 0, |a| a.velocity = 0.6);
    b.note(t0 + 2 * Q, Q, 1, 3, |a| {
        a.velocity = 0.75;
        a.bend = Some(BendPreset::Quarter.points());
    });
    b.note(t0 + 3 * Q, Q, 1, 0, |a| {
        a.velocity = 0.65;
        a.vibrato = Some(Vibrato { depth_cents: 22.0, rate_hz: 6.0, delay: 0.2 });
    });
    // Bar 5: slide up, full bend on the B string, resolve.
    let t0 = 4 * bar;
    b.note(t0, E, 3, 7, |a| a.velocity = 0.7);
    b.note(t0 + E, Q, 3, 9, |a| {
        a.legato = Legato::Slide;
        a.velocity = 0.7;
    });
    b.note(t0 + Q + E, Q + E, 2, 10, |a| {
        a.velocity = 0.8;
        a.bend = Some(BendPreset::BendRelease.points());
    });
    b.note(t0 + 3 * Q, Q, 2, 8, |a| {
        a.velocity = 0.65;
        a.vibrato = Some(Vibrato { depth_cents: 25.0, rate_hz: 6.2, delay: 0.1 });
    });
    // Bar 6: final E9-ish chord with a slide into the top note.
    let t0 = 5 * bar;
    for &(c, fr) in [(6u8, 0u8), (5, 7), (4, 6), (3, 7), (2, 7)].iter() {
        b.note(t0, bar, c, fr, |a| {
            a.strum = Strum::Down;
            a.strum_ms = 40.0;
            a.velocity = 0.68;
            a.let_ring = true;
            if c == 2 {
                a.vibrato = Some(Vibrato { depth_cents: 18.0, rate_hz: 5.5, delay: 0.3 });
            }
        });
    }
    p
}

pub fn taqsim() -> Project {
    let mut p = Project::new();
    p.title = "Taqsim sketch".into();
    p.composer = "LuteStudio demo".into();
    p.tempo_bpm = 66.0;
    p.time_sig = (4, 4);
    p.room = RoomPreset::Hall.params();
    p.room_preset = Some(RoomPreset::Hall);
    p.reverb_mix = 0.24;
    let t = p.add_track(presets::oud());
    p.tracks[t].name = "Oud".into();
    let mut b = B { p: &mut p, t };
    // Maqam Rast on C: C D E-half-flat F G A B-half-flat C. Course 1 = C4, course 2 = G3.
    // (course, fret, cents, dur)
    let line: [(u8, u8, f32, i64); 14] = [
        (2, 0, 0.0, Q),     // G3
        (2, 2, 0.0, E),     // A3
        (2, 3, -50.0, E),   // B half-flat
        (1, 0, 0.0, Q),     // C4
        (1, 2, 0.0, E),     // D4
        (1, 3, -50.0, E),   // E half-flat
        (1, 5, 0.0, Q + E), // F4
        (1, 3, -50.0, E),
        (1, 2, 0.0, E),
        (1, 0, 0.0, E),
        (2, 3, -50.0, E),
        (2, 2, 0.0, E),
        (2, 0, 0.0, Q * 2),
        (3, 0, 0.0, Q * 2), // D3 drone answer
    ];
    let mut tick = 0;
    for (i, &(c, f, cents, d)) in line.iter().enumerate() {
        let id = b.note(tick, d, c, f, |a| {
            a.velocity = 0.55 + 0.1 * ((i % 3) as f32) / 2.0;
            a.technique = Some(Technique::Pick);
            if d >= Q + E {
                a.vibrato = Some(Vibrato { depth_cents: 16.0, rate_hz: 5.0, delay: 0.2 });
            }
            if i == 4 || i == 8 {
                a.legato = Legato::Slide;
            }
        });
        b.p.tracks[t].note_mut(id).unwrap().cents = cents;
        tick += d;
    }
    // Tremolo on the tonic to close.
    b.note(tick, 2 * Q, 1, 0, |a| {
        a.tremolo = 8;
        a.velocity = 0.5;
        a.technique = Some(Technique::Pick);
    });
    b.note(tick + 2 * Q, 2 * Q, 1, 0, |a| {
        a.velocity = 0.6;
        a.let_ring = true;
        a.vibrato = Some(Vibrato { depth_cents: 14.0, rate_hz: 4.5, delay: 0.3 });
    });
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demos_build() {
        for d in DEMOS {
            let p = (d.build)();
            assert!(!p.tracks.is_empty());
            assert!(p.tracks.iter().all(|t| !t.notes.is_empty()));
            for t in &p.tracks {
                for n in &t.notes {
                    assert!((n.course as usize) < t.instrument.course_count(), "{}", d.name);
                }
            }
        }
    }
}
