//! Turns a tablature score into a timeline of physical performance events.
//!
//! This is where notation becomes playing: courses are expanded into their strings with a
//! natural stagger, strums are spread across the courses, slurs become hammer-ons and pull-offs,
//! slides glide the fretting finger, shifts on wound strings squeak, notes end with the finger
//! lifting (or ring on), and a deterministic humanisation gives every note a little life.

use lute_dsp::events::{BendShape, Pluck, StringEvent, Technique};
use lute_dsp::util::{hash64, hash_bipolar, hash_unit};
use lute_model::score::*;
use lute_model::InstrumentDef;

#[derive(Clone, Copy, Debug)]
pub struct TimedEvent {
    pub sample: u64,
    pub ev: StringEvent,
}

#[derive(Clone, Debug, Default)]
pub struct CompiledTrack {
    pub id: u64,
    pub events: Vec<TimedEvent>,
}

#[derive(Clone, Debug, Default)]
pub struct CompiledSong {
    pub tracks: Vec<CompiledTrack>,
    /// Sample position of the end of the last note.
    pub length: u64,
    pub sample_rate: f64,
    pub samples_per_tick: f64,
    pub ticks_per_beat: i64,
    pub beats_per_bar: i64,
}

pub fn compile(project: &Project, sr: f64) -> CompiledSong {
    let spt = project.seconds_per_tick() * sr;
    let tracks: Vec<CompiledTrack> = project.tracks.iter().map(|t| compile_track(project, t, sr)).collect();
    let length = (project.end_tick() as f64 * spt) as u64;
    CompiledSong {
        tracks,
        length,
        sample_rate: sr,
        samples_per_tick: spt,
        ticks_per_beat: project.ticks_per_beat(),
        beats_per_bar: project.time_sig.0 as i64,
    }
}

fn default_angle(t: Technique) -> f32 {
    match t {
        Technique::Flesh | Technique::Nail => 0.85,
        Technique::Thumb => 0.6,
        Technique::Pick => 0.55,
        Technique::Rasgueado => 0.95,
    }
}

/// Touch point of a harmonic as a fraction of the vibrating length from the bridge.
fn harmonic_touch(inst: &InstrumentDef, course: usize, stopped: f32, h: Harmonic, written: u8, position: f32) -> Option<f32> {
    let open = inst.courses[course].pitch();
    let semis = inst.fret_semis(open);
    let s = |f: f32| -> f64 {
        let i = (f.max(0.0).round() as usize).min(semis.len() - 1);
        semis[i]
    };
    let capo = inst.capo as f32;
    match h {
        Harmonic::None => None,
        Harmonic::Natural => {
            let touch = written as f32 + capo;
            Some(2f64.powf(-(s(touch) - s(capo)) / 12.0) as f32)
        }
        Harmonic::Artificial(o) => {
            let touch = stopped + o as f32;
            Some(2f64.powf(-(s(touch) - s(stopped)) / 12.0) as f32)
        }
        Harmonic::Pinch => Some((position * 2f64.powf(s(stopped) / 12.0) as f32).clamp(0.02, 0.98)),
    }
}

struct Emitter {
    sr: f64,
    events: Vec<TimedEvent>,
}

impl Emitter {
    fn at(&mut self, seconds: f64, ev: StringEvent) {
        let sample = (seconds.max(0.0) * self.sr).round() as u64;
        self.events.push(TimedEvent { sample, ev });
    }
}

pub fn compile_track(project: &Project, track: &Track, sr: f64) -> CompiledTrack {
    let inst = &track.instrument;
    let course_strings = inst.course_strings();
    let mut notes: Vec<&Note> = track.notes.iter().filter(|n| (n.course as usize) < inst.course_count()).collect();
    notes.sort_by_key(|n| (n.tick, n.course, n.id));
    let spt = project.seconds_per_tick();
    let hz = track.humanize;
    let mut em = Emitter { sr, events: Vec::with_capacity(notes.len() * 6) };

    // Strum offsets: per tick, order the strummed courses and spread them.
    let mut strum_offset: std::collections::HashMap<u64, f64> = std::collections::HashMap::new();
    let mut i = 0;
    while i < notes.len() {
        let mut j = i;
        while j < notes.len() && notes[j].tick == notes[i].tick {
            j += 1;
        }
        let group = &notes[i..j];
        if let Some(dir) = group.iter().map(|n| n.art.strum).find(|s| *s != Strum::None) {
            let mut order: Vec<&Note> = group.to_vec();
            // Courses are numbered from the treble; a down-stroke starts on the bass.
            order.sort_by_key(|n| n.course);
            if dir == Strum::Down {
                order.reverse();
            }
            let total = group.iter().map(|n| n.art.strum_ms).fold(0.0f32, f32::max).max(1.0) as f64 / 1000.0;
            let k = order.len().max(2) - 1;
            for (idx, n) in order.iter().enumerate() {
                // Strums accelerate slightly through the stroke.
                let x = idx as f64 / k as f64;
                let shaped = x.powf(0.9);
                strum_offset.insert(n.id, shaped * total);
            }
        }
        i = j;
    }

    // Index helpers for previous/next note on each course.
    let ncourses = inst.course_count();
    let mut by_course: Vec<Vec<usize>> = vec![Vec::new(); ncourses];
    for (idx, n) in notes.iter().enumerate() {
        by_course[n.course as usize].push(idx);
    }
    let mut prev_of = vec![None; notes.len()];
    let mut next_of = vec![None; notes.len()];
    for list in &by_course {
        for w in list.windows(2) {
            prev_of[w[1]] = Some(w[0]);
            next_of[w[0]] = Some(w[1]);
        }
    }
    let contiguous = |a: &Note, b: &Note| b.tick - a.end() <= PPQ / 8 && b.tick > a.tick;

    for (idx, n) in notes.iter().enumerate() {
        let a = &n.art;
        let course = n.course as usize;
        let cdef = &inst.courses[course];
        let strings = &course_strings[course];
        let seed = hash64(n.id ^ track.id.rotate_left(32));
        let human_t = if a.strum == Strum::None { hz.timing_ms as f64 * 0.001 * 0.6 * hash_bipolar(seed ^ 1) } else { 0.0 };
        let start = project.tick_to_seconds(n.tick) + human_t + strum_offset.get(&n.id).copied().unwrap_or(0.0);
        let dur = n.dur as f64 * spt;
        let stopped = if cdef.fretted {
            if a.harmonic == Harmonic::Natural {
                inst.capo as f32
            } else {
                n.fret as f32 + inst.capo as f32
            }
        } else {
            0.0
        };
        let cents = n.cents;
        let prev = prev_of[idx].map(|p| notes[p]);
        let next = next_of[idx].map(|p| notes[p]);
        let prev_cont = prev.filter(|p| contiguous(p, n));
        let next_cont = next.filter(|x| contiguous(n, x) && (x.art.legato != Legato::None || x.art.tie));

        let technique = a.technique.unwrap_or(inst.default_technique);
        let mut velocity = a.velocity * if a.accent { 1.22 } else { 1.0 };
        velocity *= 1.0 + 0.12 * hz.velocity * hash_bipolar(seed ^ 2) as f32;
        let velocity = velocity.clamp(0.02, 1.0);
        let mut position = a.position.unwrap_or(inst.default_position);
        position += 0.018 * hz.position * hash_bipolar(seed ^ 3) as f32;
        let position = position.clamp(0.03, 0.5);
        let mut angle = if a.stroke == Stroke::Rest { 0.32 } else { default_angle(technique) };
        if a.strum == Strum::Up {
            angle += 0.1;
        }
        angle += 0.08 * hash_bipolar(seed ^ 4) as f32;
        let brightness = a.brightness + if a.stroke == Stroke::Rest { 0.08 } else { 0.0 };
        let pitch_up = |p: &Note| inst.note_pitch(course, n.fret as f32, n.cents) >= inst.note_pitch(course, p.fret as f32, p.cents);

        // Shift squeak on wound strings.
        if let Some(p) = prev {
            if prev_cont.is_none() || a.legato == Legato::None {
                let jump = (n.fret as i32 - p.fret as i32).abs();
                let gap = (n.tick - p.tick) as f64 * spt;
                if jump >= 2 && gap < 1.5 && cdef.fretted && !a.tie {
                    let r = 0.5 + 0.5 * hash_unit(seed ^ 5);
                    let intensity = ((0.25 + 0.07 * jump as f64) * r).min(1.2) as f32;
                    for &s in strings {
                        em.at(start - 0.075, StringEvent::Squeak { string: s, intensity, time: 0.07 });
                    }
                }
            }
        }

        // Attack.
        match (a.legato, prev_cont) {
            _ if a.tie && prev_cont.is_some() => {
                if prev_cont.map(|p| p.fret) != Some(n.fret) {
                    for &s in strings {
                        em.at(start, StringEvent::SetFret { string: s, fret: stopped, cents });
                    }
                }
            }
            (Legato::Slur, Some(p)) => {
                for &s in strings {
                    let strength = (0.45 + 0.6 * velocity).min(1.2);
                    let ev = if pitch_up(p) {
                        StringEvent::HammerOn { string: s, fret: stopped, cents, strength }
                    } else {
                        StringEvent::PullOff { string: s, fret: stopped, cents, strength }
                    };
                    em.at(start, ev);
                }
            }
            (Legato::Slide, Some(p)) => {
                let jump = (n.fret as f32 - p.fret as f32).abs();
                let prev_dur = p.dur as f64 * spt;
                let t = (0.045 + 0.014 * jump as f64).min(0.3).min(prev_dur * 0.6).max(0.02);
                for &s in strings {
                    em.at(start - t, StringEvent::Slide { string: s, fret: stopped, cents, time: t as f32 });
                }
            }
            _ => {
                let harmonic = harmonic_touch(inst, course, stopped, a.harmonic, n.fret, position);
                let reps: Vec<(f64, f32)> = if a.tremolo > 0 {
                    let step = PPQ as f64 / a.tremolo as f64 * spt;
                    let count = ((dur / step).floor() as usize).max(1);
                    (0..count).map(|k| (k as f64 * step, if k % 2 == 0 { 1.0 } else { 0.85 })).collect()
                } else {
                    vec![(0.0, 1.0)]
                };
                for (rk, &(dt, vscale)) in reps.iter().enumerate() {
                    for (si, &s) in strings.iter().enumerate() {
                        let stagger = if si == 0 {
                            0.0
                        } else {
                            inst.course_spread_ms as f64 * 0.001 * (0.6 + 0.6 * hash_unit(seed ^ (10 + si as u64)))
                        };
                        let svel = if si == 0 { velocity } else { velocity * (0.82 + 0.12 * hash_unit(seed ^ (20 + si as u64)) as f32) };
                        let ang = if rk % 2 == 1 { angle + 0.15 } else { angle };
                        em.at(
                            start + dt + stagger,
                            StringEvent::Pluck(Pluck {
                                string: s,
                                fret: stopped,
                                cents,
                                velocity: svel * vscale,
                                position,
                                technique,
                                angle: ang,
                                brightness,
                                harmonic,
                                dead: a.dead,
                                palm_mute: a.palm_mute,
                            }),
                        );
                    }
                }
            }
        }

        // Pitch modulation.
        if let Some(points) = &a.bend {
            let pts: Vec<(f32, f32)> = points.iter().map(|&(t, v)| ((t as f64 * dur) as f32, v)).collect();
            let shape = BendShape::from_points(&pts);
            for &s in strings {
                em.at(start + 0.0005, StringEvent::Bend { string: s, shape });
            }
        }
        if let Some(v) = a.vibrato {
            for &s in strings {
                em.at(
                    start + 0.0005,
                    StringEvent::Vibrato {
                        string: s,
                        depth_cents: v.depth_cents,
                        rate_hz: v.rate_hz,
                        delay_s: (v.delay as f64 * dur) as f32,
                        style: inst.vibrato_style,
                    },
                );
            }
        }

        // End of the note.
        let sounding = if a.staccato { dur * 0.5 } else { dur };
        let end = start + sounding;
        if next_cont.is_some() {
            continue;
        }
        let next_soon = next.map(|x| project.tick_to_seconds(x.tick) - end < 0.03).unwrap_or(false);
        match a.slide_out {
            SlideOut::Down | SlideOut::Up => {
                let t = 0.14f64.min(sounding * 0.5);
                let target = if a.slide_out == SlideOut::Down { (stopped - 7.0).max(0.0) } else { (stopped + 7.0).min(inst.frets as f32) };
                for &s in strings {
                    em.at(end - t, StringEvent::Slide { string: s, fret: target, cents, time: t as f32 });
                    em.at(end, StringEvent::Release { string: s, damp: 1.0 });
                }
                continue;
            }
            SlideOut::None => {}
        }
        let open = stopped == 0.0 || !cdef.fretted;
        let ring = a.let_ring || (open && inst.let_ring_open && !a.dead && a.palm_mute == 0.0);
        if ring || next_soon {
            continue;
        }
        let damp = if a.staccato {
            1.6
        } else if a.dead {
            2.0
        } else {
            0.9
        };
        for &s in strings {
            em.at(end - 0.004, StringEvent::Release { string: s, damp });
        }
    }

    for k in &track.knocks {
        em.at(project.tick_to_seconds(k.tick), StringEvent::BodyKnock { strength: k.strength, position: 0.5 });
    }

    em.events.sort_by_key(|e| e.sample);
    CompiledTrack { id: track.id, events: em.events }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_compiles_to_sorted_events() {
        for d in lute_model::demo::DEMOS {
            let p = (d.build)();
            let song = compile(&p, 48000.0);
            assert_eq!(song.tracks.len(), p.tracks.len());
            for t in &song.tracks {
                assert!(!t.events.is_empty());
                assert!(t.events.windows(2).all(|w| w[0].sample <= w[1].sample));
            }
        }
    }

    #[test]
    fn slur_becomes_hammer_on() {
        let p = lute_model::demo::blues();
        let song = compile(&p, 48000.0);
        assert!(song.tracks[0].events.iter().any(|e| matches!(e.ev, StringEvent::HammerOn { .. })));
        assert!(song.tracks[0].events.iter().any(|e| matches!(e.ev, StringEvent::Slide { .. })));
        assert!(song.tracks[0].events.iter().any(|e| matches!(e.ev, StringEvent::Bend { .. })));
    }
}
