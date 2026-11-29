//! Integration-style tests of the physical model: pitch, harmonics, decay, stability, speed.

use crate::body::{BodyConfig, BodyKind};
use crate::events::{Pluck, StringEvent, Technique};
use crate::instrument::{Instrument, InstrumentConfig, OutputConfig, Quality};
use crate::material::{StringMaterial, StringSpec};
use crate::string::StringSetup;
use crate::util::{Rng, TAU};

const SR: f64 = 48000.0;

fn et_frets(n: usize) -> Vec<f64> {
    (0..=n).map(|i| i as f64).collect()
}

fn guitar(quality: Quality) -> InstrumentConfig {
    let tuning = [
        (329.63, StringMaterial::Nylon, 0.71),
        (246.94, StringMaterial::Nylon, 0.81),
        (196.0, StringMaterial::Nylon, 1.02),
        (146.83, StringMaterial::NylonWound, 0.75),
        (110.0, StringMaterial::NylonWound, 0.90),
        (82.41, StringMaterial::NylonWound, 1.10),
    ];
    InstrumentConfig {
        strings: tuning
            .iter()
            .enumerate()
            .map(|(i, &(f, m, g))| StringSetup {
                spec: StringSpec { length_m: 0.65, freq_hz: f, material: m, gauge_mm: g },
                fret_semis: et_frets(19),
                fretless: false,
                detune_cents: 0.0,
                seed: i as u64,
            })
            .collect(),
        body: BodyConfig::default(),
        output: OutputConfig::Acoustic { width: 0.7, mic_distance: 0.3 },
        quality,
        sympathetic: 0.5,
        fret_noise: 0.5,
        attack_noise: 0.5,
        buzz: 0.0,
    }
}

fn render(inst: &mut Instrument, seconds: f64) -> Vec<f32> {
    let n = (seconds * SR) as usize;
    let mut l = vec![0f32; n];
    let mut r = vec![0f32; n];
    inst.render(&mut l, &mut r);
    l.iter().zip(r.iter()).map(|(a, b)| 0.5 * (a + b)).collect()
}

/// Goertzel power at frequency f.
fn power_at(x: &[f32], f: f64) -> f64 {
    let w = TAU * f / SR;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for (i, &v) in x.iter().enumerate() {
        // Hann window
        let win = 0.5 - 0.5 * (TAU * i as f64 / (x.len() - 1) as f64).cos();
        let s = v as f64 * win + c * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    s1 * s1 + s2 * s2 - c * s1 * s2
}

fn peak_freq(x: &[f32], expected: f64, cents_range: f64) -> f64 {
    let mut best = (0.0, expected);
    let steps = 400;
    for i in 0..=steps {
        let c = -cents_range + 2.0 * cents_range * i as f64 / steps as f64;
        let f = expected * 2f64.powf(c / 1200.0);
        let p = power_at(x, f);
        if p > best.0 {
            best = (p, f);
        }
    }
    best.1
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

#[test]
fn open_string_pitch_is_accurate() {
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 4, velocity: 0.5, ..Default::default() }));
    let y = render(&mut inst, 2.0);
    let seg = &y[(0.6 * SR) as usize..(1.8 * SR) as usize];
    let f = peak_freq(seg, 110.0, 40.0);
    assert!(cents(f, 110.0).abs() < 4.0, "measured {f} Hz");
}

#[test]
fn twelfth_fret_is_an_octave_and_inharmonic_partials_are_sharp() {
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 5, fret: 12.0, velocity: 0.4, ..Default::default() }));
    let y = render(&mut inst, 1.6);
    let seg = &y[(0.4 * SR) as usize..(1.5 * SR) as usize];
    let f = peak_freq(seg, 164.82, 40.0);
    assert!(cents(f, 164.82).abs() < 5.0, "measured {f}");
    // 8th partial should be measurably sharp of 8 x f0 because of bending stiffness.
    let f8 = peak_freq(seg, 8.0 * f, 30.0);
    assert!(cents(f8, 8.0 * f) > 0.2, "8th partial {f8} vs {}", 8.0 * f);
}

#[test]
fn natural_harmonic_suppresses_odd_partials() {
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 4, velocity: 0.6, harmonic: Some(0.5), ..Default::default() }));
    let y = render(&mut inst, 1.0);
    let seg = &y[(0.2 * SR) as usize..];
    let p1 = power_at(seg, 110.0);
    let p2 = power_at(seg, 220.0 * 1.0003);
    assert!(p2 > 30.0 * p1, "fundamental should be suppressed: p1 {p1} p2 {p2}");

    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 4, velocity: 0.6, ..Default::default() }));
    let y = render(&mut inst, 1.0);
    let seg = &y[(0.2 * SR) as usize..];
    let q1 = power_at(seg, 110.0);
    assert!(q1 > 10.0 * p1);
}

#[test]
fn notes_decay_and_release_damps_quickly() {
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 1, fret: 3.0, velocity: 0.7, ..Default::default() }));
    let y = render(&mut inst, 4.0);
    let early = rms(&y[(0.05 * SR) as usize..(0.25 * SR) as usize]);
    let late = rms(&y[(3.5 * SR) as usize..]);
    assert!(early > 1e-3, "too quiet: {early}");
    assert!(late < early * 0.3, "should decay: {early} -> {late}");

    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 1, fret: 3.0, velocity: 0.7, ..Default::default() }));
    let _ = render(&mut inst, 0.3);
    inst.handle(&StringEvent::Release { string: 1, damp: 1.0 });
    let y = render(&mut inst, 1.2);
    let after = rms(&y[(0.9 * SR) as usize..]);
    assert!(after < early * 0.003, "release should damp: {early} -> {after}");
}

#[test]
fn louder_plucks_are_brighter() {
    let centroid = |vel: f32| {
        let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
        inst.handle(&StringEvent::Pluck(Pluck { string: 3, velocity: vel, technique: Technique::Nail, ..Default::default() }));
        let y = render(&mut inst, 0.4);
        let seg = &y[(0.02 * SR) as usize..(0.3 * SR) as usize];
        let (mut num, mut den) = (0.0, 0.0);
        for k in 1..40 {
            let f = peak_freq(seg, 146.83 * k as f64, 40.0);
            let p = power_at(seg, f).sqrt();
            num += f * p;
            den += p;
        }
        num / den
    };
    let (soft, loud) = (centroid(0.2), centroid(0.95));
    assert!(loud > soft * 1.08, "centroid soft {soft} loud {loud}");
}

#[test]
fn every_body_and_random_performance_is_stable() {
    let mut rng = Rng::new(3);
    for (i, kind) in BodyKind::ALL.iter().enumerate() {
        let mut cfg = guitar(if i % 2 == 0 { Quality::High } else { Quality::Eco });
        cfg.body = BodyConfig::for_kind(*kind);
        cfg.sympathetic = 1.0;
        cfg.buzz = 0.5;
        if *kind == BodyKind::SolidBody {
            cfg.output = OutputConfig::Electric { pickups: [(0.16, 1.0), (0.04, 0.5)], amp: Default::default() };
        }
        let mut inst = Instrument::new(&cfg, SR);
        let mut out_l = vec![0f32; 1024];
        let mut out_r = vec![0f32; 1024];
        for step in 0..120 {
            let s = (rng.unit() * 6.0) as u16;
            let ev = match step % 7 {
                0..=2 => StringEvent::Pluck(Pluck {
                    string: s,
                    fret: (rng.unit() * 12.0).floor(),
                    velocity: rng.unit(),
                    position: 0.05 + rng.unit() * 0.4,
                    technique: Technique::ALL[(rng.unit() * 5.0) as usize % 5],
                    angle: rng.unit() * 1.5,
                    harmonic: if rng.unit() < 0.1 { Some(0.25) } else { None },
                    dead: rng.unit() < 0.05,
                    palm_mute: if rng.unit() < 0.2 { rng.unit() } else { 0.0 },
                    ..Default::default()
                }),
                3 => StringEvent::Slide { string: s, fret: (rng.unit() * 12.0).floor(), cents: 0.0, time: 0.1 },
                4 => StringEvent::HammerOn { string: s, fret: (rng.unit() * 12.0).floor(), cents: 0.0, strength: rng.unit() },
                5 => StringEvent::Squeak { string: s, intensity: 1.0, time: 0.1 },
                _ => StringEvent::Release { string: s, damp: rng.unit() },
            };
            inst.handle(&ev);
            out_l.iter_mut().for_each(|x| *x = 0.0);
            out_r.iter_mut().for_each(|x| *x = 0.0);
            inst.render(&mut out_l, &mut out_r);
            for v in out_l.iter().chain(out_r.iter()) {
                assert!(v.is_finite() && v.abs() < 50.0, "{kind:?} unstable: {v}");
            }
        }
    }
}

#[test]
fn sympathetic_strings_ring() {
    // Pluck the A string at the 5th fret (D3) and listen for the open D string resonating.
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 4, fret: 5.0, velocity: 0.8, ..Default::default() }));
    let _ = render(&mut inst, 1.0);
    let open_d = inst.string(3).unwrap().view().level;
    let open_e1 = inst.string(0).unwrap().view().level;
    assert!(open_d > 0.0, "open D should be excited");
    assert!(open_d > open_e1, "D (unison) should ring more than high E: {open_d} vs {open_e1}");
}

#[test]
fn renders_faster_than_real_time() {
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    let start = std::time::Instant::now();
    let mut l = vec![0f32; 4800];
    let mut r = vec![0f32; 4800];
    for i in 0..20 {
        for s in 0..6u16 {
            inst.handle(&StringEvent::Pluck(Pluck { string: s, fret: (i % 5) as f32, velocity: 0.8, ..Default::default() }));
        }
        inst.render(&mut l, &mut r);
    }
    let elapsed = start.elapsed().as_secs_f64();
    let rt = 2.0 / elapsed;
    eprintln!("6-string guitar, all strings ringing: {rt:.1}x real time");
    assert!(rt > 1.0, "real-time factor {rt}");
}

#[test]
#[ignore]
fn debug_print() {
    for vel in [0.2f32, 0.95] {
        let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
        inst.handle(&StringEvent::Pluck(Pluck { string: 3, velocity: vel, technique: Technique::Nail, ..Default::default() }));
        let y = render(&mut inst, 0.4);
        let seg = &y[(0.02 * SR) as usize..(0.3 * SR) as usize];
        let mut v = vec![];
        for k in [1, 2, 4, 8, 12, 16, 24] {
            let f = peak_freq(seg, 146.83 * k as f64, 30.0);
            v.push((k, (10.0 * power_at(seg, f).log10()) as i32));
        }
        let pk = y.iter().fold(0f32, |a, b| a.max(b.abs()));
        eprintln!("vel {vel}: peak {pk:.3} {v:?}");
    }
    let mut inst = Instrument::new(&guitar(Quality::Standard), SR);
    inst.handle(&StringEvent::Pluck(Pluck { string: 4, fret: 5.0, velocity: 0.8, ..Default::default() }));
    let _ = render(&mut inst, 1.0);
    for s in 0..6 {
        eprintln!("string {s} level {:e}", inst.string(s).unwrap().view().level);
    }
    for kind in [BodyKind::Classical, BodyKind::RenaissanceLute, BodyKind::Dreadnought] {
        let m = crate::body::BodyModel::new(&BodyConfig::for_kind(kind), 128);
        let fs: Vec<f64> = (0..40).map(|i| 70.0 * (4000.0f64 / 70.0).powf(i as f64 / 39.0)).collect();
        let r = m.radiation_response(&fs);
        let line: Vec<String> = fs.iter().zip(r.iter()).map(|(f, v)| format!("{:.0}:{:.0}", f, 20.0 * v.log10())).collect();
        eprintln!("{kind:?} {}", line.join(" "));
        eprintln!("  first modes {:?}", m.modes.iter().take(6).map(|x| (x.freq as i32, (x.gain * 100.0) as i32)).collect::<Vec<_>>());
    }
}
