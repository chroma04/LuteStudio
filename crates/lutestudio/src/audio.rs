//! Audio output: a cpal stream driving the engine, with a silent real-time fallback when no
//! device is available (so the app still works — playhead, visuals — on headless machines).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use lute_engine::{Engine, EngineHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct AudioSystem {
    pub handle: EngineHandle,
    pub sample_rate: f64,
    pub device: String,
    pub is_null: bool,
    _stream: Option<cpal::Stream>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for AudioSystem {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const SCRATCH: usize = 16384;

fn run_engine<T: cpal::SizedSample + cpal::FromSample<f32>>(
    engine: &mut Engine,
    data: &mut [T],
    channels: usize,
    l: &mut [f32],
    r: &mut [f32],
) {
    let frames = data.len() / channels.max(1);
    let mut done = 0;
    while done < frames {
        let n = (frames - done).min(SCRATCH);
        engine.process(&mut l[..n], &mut r[..n]);
        for i in 0..n {
            let base = (done + i) * channels;
            if channels == 1 {
                data[base] = T::from_sample(0.5 * (l[i] + r[i]));
            } else {
                data[base] = T::from_sample(l[i]);
                data[base + 1] = T::from_sample(r[i]);
                for c in 2..channels {
                    data[base + c] = T::from_sample(0.0);
                }
            }
        }
        done += n;
    }
}

impl AudioSystem {
    pub fn start() -> AudioSystem {
        match Self::start_cpal() {
            Ok(a) => a,
            Err(e) => {
                eprintln!("LuteStudio: no audio output ({e}); running silently.");
                Self::start_null(48000.0)
            }
        }
    }

    fn start_cpal() -> Result<AudioSystem, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no default output device")?;
        let name = device.description().map(|d| d.to_string()).unwrap_or_else(|_| "Default output".into());
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let mut config: cpal::StreamConfig = supported.into();
        config.buffer_size = cpal::BufferSize::Fixed(512);
        let sr = config.sample_rate as f64;
        let channels = config.channels as usize;

        let build = |config: cpal::StreamConfig| -> Result<(cpal::Stream, EngineHandle), String> {
            let (mut engine, handle) = Engine::new(sr);
            let mut l = vec![0f32; SCRATCH];
            let mut r = vec![0f32; SCRATCH];
            let err = |e| eprintln!("audio stream error: {e}");
            let stream = match format {
                cpal::SampleFormat::F32 => device.build_output_stream(
                    config,
                    move |d: &mut [f32], _: &cpal::OutputCallbackInfo| run_engine(&mut engine, d, channels, &mut l, &mut r),
                    err,
                    None,
                ),
                cpal::SampleFormat::I16 => device.build_output_stream(
                    config,
                    move |d: &mut [i16], _: &cpal::OutputCallbackInfo| run_engine(&mut engine, d, channels, &mut l, &mut r),
                    err,
                    None,
                ),
                cpal::SampleFormat::I32 => device.build_output_stream(
                    config,
                    move |d: &mut [i32], _: &cpal::OutputCallbackInfo| run_engine(&mut engine, d, channels, &mut l, &mut r),
                    err,
                    None,
                ),
                cpal::SampleFormat::U16 => device.build_output_stream(
                    config,
                    move |d: &mut [u16], _: &cpal::OutputCallbackInfo| run_engine(&mut engine, d, channels, &mut l, &mut r),
                    err,
                    None,
                ),
                other => return Err(format!("unsupported sample format {other:?}")),
            }
            .map_err(|e| e.to_string())?;
            Ok((stream, handle))
        };
        // Prefer a small fixed buffer for low latency; fall back to the device default.
        let (stream, handle) = match build(config.clone()) {
            Ok(x) => x,
            Err(_) => {
                let mut c = config.clone();
                c.buffer_size = cpal::BufferSize::Default;
                build(c)?
            }
        };
        stream.play().map_err(|e| e.to_string())?;
        Ok(AudioSystem {
            handle,
            sample_rate: sr,
            device: name,
            is_null: false,
            _stream: Some(stream),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        })
    }

    /// Run the engine on a timer thread without producing sound.
    pub fn start_null(sr: f64) -> AudioSystem {
        let (mut engine, handle) = Engine::new(sr);
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("lutestudio-null-audio".into())
            .spawn(move || {
                let block = 512usize;
                let mut l = vec![0f32; block];
                let mut r = vec![0f32; block];
                let start = std::time::Instant::now();
                let mut frames: u64 = 0;
                while !stop2.load(Ordering::Relaxed) {
                    engine.process(&mut l, &mut r);
                    frames += block as u64;
                    let target = std::time::Duration::from_secs_f64(frames as f64 / sr);
                    let el = start.elapsed();
                    if target > el {
                        std::thread::sleep(target - el);
                    }
                }
            })
            .ok();
        AudioSystem {
            handle,
            sample_rate: sr,
            device: "No audio device (silent)".into(),
            is_null: true,
            _stream: None,
            stop,
            thread,
        }
    }
}
