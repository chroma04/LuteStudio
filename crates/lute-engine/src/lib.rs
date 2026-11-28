//! # lute-engine
//!
//! Sequencing and real-time rendering for LuteStudio: compiles tablature into physical
//! performance events, plays them through the instrument models with a mixer, room and
//! limiter, and renders projects offline to WAV.

pub mod compile;
pub mod engine;

pub use compile::{compile, CompiledSong};
pub use engine::{Command, Engine, EngineHandle, Shared};

use lute_dsp::instrument::Instrument;
use lute_model::{Project, Track};

/// Build the physical instrument for a track.
pub fn build_instrument(project: &Project, track: &Track, sr: f64) -> Box<Instrument> {
    let cfg = track.instrument.to_config(project.a4, project.quality, track.id.wrapping_mul(0x9E37) ^ track.instrument.body.seed);
    Box::new(Instrument::new(&cfg, sr))
}

/// Effective linear gain of a track, honouring mute and solo.
pub fn track_gain(project: &Project, track: &Track) -> f32 {
    let any_solo = project.tracks.iter().any(|t| t.solo);
    if track.mute || (any_solo && !track.solo) {
        0.0
    } else {
        lute_dsp::util::db_to_gain(track.volume_db)
    }
}

pub fn master_command(project: &Project) -> Command {
    Command::SetMaster { gain: lute_dsp::util::db_to_gain(project.master_db), reverb_mix: project.reverb_mix, room: project.room }
}

/// Render a whole project offline. `progress` receives values in 0..1.
pub fn render_project(project: &Project, sr: f64, tail_s: f64, mut progress: impl FnMut(f32)) -> (Vec<f32>, Vec<f32>) {
    let mut e = Engine::offline(sr);
    for t in &project.tracks {
        e.apply(Command::SetTrack { id: t.id, instrument: build_instrument(project, t, sr) });
        e.apply(Command::SetMix { id: t.id, gain: track_gain(project, t), pan: t.pan, send: t.reverb_send });
    }
    e.apply(master_command(project));
    let song = compile(project, sr);
    let total = song.length as usize + (tail_s * sr) as usize;
    e.apply(Command::SetSong(Box::new(song)));
    e.apply(Command::Play);
    let mut l = vec![0f32; total];
    let mut r = vec![0f32; total];
    let block = 4096;
    let mut pos = 0;
    while pos < total {
        let n = block.min(total - pos);
        let (a, b) = (&mut l[pos..pos + n], &mut r[pos..pos + n]);
        e.process(a, b);
        pos += n;
        progress(pos as f32 / total as f32);
    }
    (l, r)
}

/// Write a stereo 24-bit WAV file.
pub fn write_wav(path: &std::path::Path, l: &[f32], r: &[f32], sr: u32) -> Result<(), hound::Error> {
    let spec = hound::WavSpec { channels: 2, sample_rate: sr, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec)?;
    let scale = 8_388_607.0f32;
    for (a, b) in l.iter().zip(r.iter()) {
        w.write_sample((a.clamp(-1.0, 1.0) * scale) as i32)?;
        w.write_sample((b.clamp(-1.0, 1.0) * scale) as i32)?;
    }
    w.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demos_render_cleanly() {
        for d in lute_model::demo::DEMOS {
            let p = (d.build)();
            let start = std::time::Instant::now();
            let (l, r) = render_project(&p, 44100.0, 2.0, |_| {});
            let secs = l.len() as f64 / 44100.0;
            let el = start.elapsed().as_secs_f64();
            let peak = l.iter().chain(r.iter()).fold(0f32, |a, b| a.max(b.abs()));
            let rms = (l.iter().map(|x| x * x).sum::<f32>() / l.len() as f32).sqrt();
            eprintln!("{}: {:.1}s rendered in {:.2}s ({:.1}x), peak {:.3}, rms {:.4}", d.name, secs, el, secs / el, peak, rms);
            assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
            assert!(peak > 0.05 && peak <= 1.0, "peak {peak}");
            assert!(rms > 0.005, "rms {rms}");
        }
    }

    #[test]
    fn realtime_engine_plays_and_seeks() {
        let p = lute_model::demo::etude();
        let (mut e, mut h) = Engine::new(48000.0);
        for t in &p.tracks {
            h.send(Command::SetTrack { id: t.id, instrument: build_instrument(&p, t, 48000.0) });
        }
        h.send(Command::SetSong(Box::new(compile(&p, 48000.0))));
        h.send(Command::Play);
        let mut l = vec![0f32; 512];
        let mut r = vec![0f32; 512];
        for _ in 0..200 {
            e.process(&mut l, &mut r);
        }
        assert!(h.shared.playhead.load(std::sync::atomic::Ordering::Relaxed) >= 512 * 200);
        h.send(Command::Seek(48000 * 10));
        h.send(Command::SetSong(Box::new(compile(&p, 48000.0))));
        e.process(&mut l, &mut r);
        h.collect_garbage();
        assert!(e.position() >= 48000 * 10);
    }
}
