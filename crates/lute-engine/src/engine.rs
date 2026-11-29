//! The real-time engine: sequencer, instruments, mixer, room and limiter.
//!
//! The engine runs on the audio thread. It never allocates or frees memory while processing:
//! new songs and instruments arrive pre-built through a lock-free queue, and replaced ones are
//! handed back to the UI thread to be dropped there.

use crate::compile::CompiledSong;
use lute_dsp::dynamics::Limiter;
use lute_dsp::events::StringEvent;
use lute_dsp::instrument::Instrument;
use lute_dsp::reverb::{Reverb, RoomParams};
use lute_dsp::string::StringView;
use lute_dsp::util::Smoothed;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

pub const MAX_TRACKS: usize = 32;
pub const MAX_STRINGS: usize = 32;
pub const MAX_BLOCK: usize = 8192;
const SUB: usize = lute_dsp::CONTROL_BLOCK;

pub enum Command {
    SetSong(Box<CompiledSong>),
    /// Add a track or replace its instrument.
    SetTrack {
        id: u64,
        instrument: Box<Instrument>,
    },
    RemoveTrack(u64),
    SetMix {
        id: u64,
        gain: f32,
        pan: f32,
        send: f32,
    },
    SetMaster {
        gain: f32,
        reverb_mix: f32,
        room: RoomParams,
    },
    Play,
    Stop,
    Seek(u64),
    SetLoop(Option<(u64, u64)>),
    SetMetronome(bool),
    Live {
        id: u64,
        ev: StringEvent,
    },
}

/// Objects retired by the audio thread, to be dropped elsewhere.
pub enum Garbage {
    Song(Box<CompiledSong>),
    Instrument(Box<Instrument>),
}

#[derive(Default)]
pub struct TrackMeter {
    pub id: AtomicU64,
    pub level: [AtomicU32; MAX_STRINGS],
    pub fret: [AtomicU32; MAX_STRINGS],
    pub semis: [AtomicU32; MAX_STRINGS],
    pub peak: AtomicU32,
}

/// State published by the audio thread for the UI.
pub struct Shared {
    pub sample_rate: f64,
    pub playhead: AtomicU64,
    pub playing: AtomicBool,
    pub cpu: AtomicU32,
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
    pub active_modes: AtomicU32,
    pub tracks: Vec<TrackMeter>,
}

impl Shared {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            playhead: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            cpu: AtomicU32::new(0),
            peak_l: AtomicU32::new(0),
            peak_r: AtomicU32::new(0),
            active_modes: AtomicU32::new(0),
            tracks: (0..MAX_TRACKS).map(|_| TrackMeter::default()).collect(),
        }
    }

    pub fn load(a: &AtomicU32) -> f32 {
        f32::from_bits(a.load(Ordering::Relaxed))
    }

    /// Find the meter slot for a track id.
    pub fn track(&self, id: u64) -> Option<&TrackMeter> {
        self.tracks.iter().find(|t| t.id.load(Ordering::Relaxed) == id)
    }
}

fn store(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

struct TrackRt {
    id: u64,
    inst: Box<Instrument>,
    gain: Smoothed,
    pan: Smoothed,
    send: f32,
    song_idx: Option<usize>,
    cursor: usize,
    peak: f32,
}

struct Metronome {
    on: bool,
    phase: f32,
    env: f32,
    freq: f32,
}

pub struct Engine {
    sr: f64,
    tracks: Vec<TrackRt>,
    song: Option<Box<CompiledSong>>,
    playing: bool,
    pos: u64,
    loop_range: Option<(u64, u64)>,
    reverb: Reverb,
    limiter: Limiter,
    master: Smoothed,
    reverb_mix: Smoothed,
    rx: Option<Consumer<Command>>,
    gc: Option<Producer<Garbage>>,
    shared: Arc<Shared>,
    mix_l: Vec<f32>,
    mix_r: Vec<f32>,
    send_l: Vec<f32>,
    send_r: Vec<f32>,
    trk_l: Vec<f32>,
    trk_r: Vec<f32>,
    views: [StringView; MAX_STRINGS],
    metro: Metronome,
    peak_l: f32,
    peak_r: f32,
    /// Retired objects when no garbage channel exists (offline use).
    retired: Vec<Garbage>,
}

/// Handles for the UI side of an engine.
pub struct EngineHandle {
    pub tx: Producer<Command>,
    pub gc: Consumer<Garbage>,
    pub shared: Arc<Shared>,
}

impl EngineHandle {
    pub fn send(&mut self, cmd: Command) -> bool {
        self.tx.push(cmd).is_ok()
    }

    /// Drop everything the audio thread has retired.
    pub fn collect_garbage(&mut self) {
        while let Ok(g) = self.gc.pop() {
            drop(g);
        }
    }
}

impl Engine {
    /// Create a real-time engine and the UI-side handle that controls it.
    pub fn new(sr: f64) -> (Engine, EngineHandle) {
        let (tx, rx) = RingBuffer::new(4096);
        let (gtx, grx) = RingBuffer::new(4096);
        let shared = Arc::new(Shared::new(sr));
        let mut e = Self::offline(sr);
        e.rx = Some(rx);
        e.gc = Some(gtx);
        e.shared = shared.clone();
        (e, EngineHandle { tx, gc: grx, shared })
    }

    /// An engine driven directly through [`Engine::apply`] (offline rendering, tests).
    pub fn offline(sr: f64) -> Engine {
        Engine {
            sr,
            tracks: Vec::with_capacity(MAX_TRACKS),
            song: None,
            playing: false,
            pos: 0,
            loop_range: None,
            reverb: Reverb::new(sr, RoomParams::default()),
            limiter: Limiter::new(sr),
            master: Smoothed::new(1.0).with_time(0.03, sr as f32),
            reverb_mix: Smoothed::new(0.2).with_time(0.05, sr as f32),
            rx: None,
            gc: None,
            shared: Arc::new(Shared::new(sr)),
            mix_l: vec![0.0; MAX_BLOCK],
            mix_r: vec![0.0; MAX_BLOCK],
            send_l: vec![0.0; MAX_BLOCK],
            send_r: vec![0.0; MAX_BLOCK],
            trk_l: vec![0.0; SUB],
            trk_r: vec![0.0; SUB],
            views: [StringView::default(); MAX_STRINGS],
            metro: Metronome { on: false, phase: 0.0, env: 0.0, freq: 1000.0 },
            peak_l: 0.0,
            peak_r: 0.0,
            retired: Vec::new(),
        }
    }

    pub fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    pub fn position(&self) -> u64 {
        self.pos
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    fn retire(&mut self, g: Garbage) {
        if let Some(gc) = self.gc.as_mut() {
            if let Err(rtrb::PushError::Full(g)) = gc.push(g) {
                // Never free on the audio thread: leak rather than block.
                std::mem::forget(g);
            }
        } else {
            self.retired.push(g);
        }
    }

    fn relink(&mut self) {
        let song = self.song.as_deref();
        let pos = self.pos;
        for t in self.tracks.iter_mut() {
            t.song_idx = song.and_then(|s| s.tracks.iter().position(|ct| ct.id == t.id));
            t.cursor = match (song, t.song_idx) {
                (Some(s), Some(i)) => s.tracks[i].events.partition_point(|e| e.sample < pos),
                _ => 0,
            };
        }
    }

    fn seek_to(&mut self, pos: u64) {
        self.pos = pos;
        for t in self.tracks.iter_mut() {
            t.inst.handle(&StringEvent::AllOff);
        }
        self.relink();
    }

    pub fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::SetSong(song) => {
                if let Some(old) = self.song.replace(song) {
                    self.retire(Garbage::Song(old));
                }
                self.relink();
            }
            Command::SetTrack { id, instrument } => {
                if let Some(t) = self.tracks.iter_mut().find(|t| t.id == id) {
                    let old = std::mem::replace(&mut t.inst, instrument);
                    self.retire(Garbage::Instrument(old));
                } else if self.tracks.len() < MAX_TRACKS {
                    self.tracks.push(TrackRt {
                        id,
                        inst: instrument,
                        gain: Smoothed::new(1.0).with_time(0.02, (self.sr / SUB as f64) as f32),
                        pan: Smoothed::new(0.0).with_time(0.02, (self.sr / SUB as f64) as f32),
                        send: 1.0,
                        song_idx: None,
                        cursor: 0,
                        peak: 0.0,
                    });
                } else {
                    self.retire(Garbage::Instrument(instrument));
                }
                self.relink();
            }
            Command::RemoveTrack(id) => {
                if let Some(i) = self.tracks.iter().position(|t| t.id == id) {
                    let t = self.tracks.swap_remove(i);
                    self.retire(Garbage::Instrument(t.inst));
                }
            }
            Command::SetMix { id, gain, pan, send } => {
                if let Some(t) = self.tracks.iter_mut().find(|t| t.id == id) {
                    t.gain.set(gain);
                    t.pan.set(pan.clamp(-1.0, 1.0));
                    t.send = send;
                }
            }
            Command::SetMaster { gain, reverb_mix, room } => {
                self.master.set(gain);
                self.reverb_mix.set(reverb_mix);
                if room != self.reverb.params() {
                    self.reverb.set_params(room);
                }
            }
            Command::Play => {
                self.playing = true;
                self.relink();
            }
            Command::Stop => {
                self.playing = false;
                for t in self.tracks.iter_mut() {
                    t.inst.handle(&StringEvent::AllOff);
                }
            }
            Command::Seek(p) => self.seek_to(p),
            Command::SetLoop(r) => self.loop_range = r.filter(|(a, b)| b > a),
            Command::SetMetronome(on) => self.metro.on = on,
            Command::Live { id, ev } => {
                if let Some(t) = self.tracks.iter_mut().find(|t| t.id == id) {
                    t.inst.handle(&ev);
                }
            }
        }
    }

    /// Render into two output buffers (overwrites them).
    pub fn process(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let started = std::time::Instant::now();
        if let Some(mut rx) = self.rx.take() {
            while let Ok(cmd) = rx.pop() {
                self.apply(cmd);
            }
            self.rx = Some(rx);
        }
        let n = out_l.len().min(out_r.len());
        let mut done = 0;
        while done < n {
            let len = (n - done).min(MAX_BLOCK);
            self.process_chunk(len);
            out_l[done..done + len].copy_from_slice(&self.mix_l[..len]);
            out_r[done..done + len].copy_from_slice(&self.mix_r[..len]);
            done += len;
        }
        // Publish state for the UI.
        let sh = &self.shared;
        sh.playhead.store(self.pos, Ordering::Relaxed);
        sh.playing.store(self.playing, Ordering::Relaxed);
        store(&sh.peak_l, self.peak_l);
        store(&sh.peak_r, self.peak_r);
        let mut modes = 0usize;
        for (slot, t) in self.tracks.iter().enumerate().take(MAX_TRACKS) {
            let m = &sh.tracks[slot];
            m.id.store(t.id, Ordering::Relaxed);
            store(&m.peak, t.peak);
            let count = t.inst.string_count().min(MAX_STRINGS);
            t.inst.views(&mut self.views[..count]);
            for i in 0..count {
                store(&m.level[i], self.views[i].level);
                store(&m.fret[i], self.views[i].fret);
                store(&m.semis[i], self.views[i].semis);
            }
            modes += t.inst.active_modes();
        }
        for meter in sh.tracks.iter().skip(self.tracks.len()) {
            meter.id.store(0, Ordering::Relaxed);
        }
        sh.active_modes.store(modes as u32, Ordering::Relaxed);
        let budget = n as f64 / self.sr;
        let load = started.elapsed().as_secs_f64() / budget.max(1e-9);
        let prev = Shared::load(&sh.cpu);
        store(&sh.cpu, (prev * 0.9 + load as f32 * 0.1).min(10.0));
    }

    fn process_chunk(&mut self, n: usize) {
        self.mix_l[..n].iter_mut().for_each(|x| *x = 0.0);
        self.mix_r[..n].iter_mut().for_each(|x| *x = 0.0);
        self.send_l[..n].iter_mut().for_each(|x| *x = 0.0);
        self.send_r[..n].iter_mut().for_each(|x| *x = 0.0);
        let mut off = 0;
        while off < n {
            let len = (n - off).min(SUB);
            // Loop wrap.
            if self.playing {
                if let Some((a, b)) = self.loop_range {
                    if self.pos >= b {
                        self.seek_to(a);
                    }
                }
            }
            let block_end = self.pos + len as u64;
            for t in self.tracks.iter_mut() {
                if self.playing {
                    if let (Some(song), Some(si)) = (self.song.as_deref(), t.song_idx) {
                        let evs = &song.tracks[si].events;
                        while t.cursor < evs.len() && evs[t.cursor].sample < block_end {
                            t.inst.handle(&evs[t.cursor].ev);
                            t.cursor += 1;
                        }
                    }
                }
                let g = t.gain.step();
                let p = t.pan.step();
                if t.inst.is_silent() && g == t.gain.target {
                    t.peak *= 0.9;
                    continue;
                }
                self.trk_l[..len].iter_mut().for_each(|x| *x = 0.0);
                self.trk_r[..len].iter_mut().for_each(|x| *x = 0.0);
                t.inst.render(&mut self.trk_l[..len], &mut self.trk_r[..len]);
                // Constant-power pan applied as a balance on the stereo image.
                let ang = (p + 1.0) * std::f32::consts::FRAC_PI_4;
                let gl = g * (ang.cos() * std::f32::consts::SQRT_2).min(1.0);
                let gr = g * (ang.sin() * std::f32::consts::SQRT_2).min(1.0);
                let mut pk = 0.0f32;
                for i in 0..len {
                    let l = self.trk_l[i] * gl;
                    let r = self.trk_r[i] * gr;
                    pk = pk.max(l.abs()).max(r.abs());
                    self.mix_l[off + i] += l;
                    self.mix_r[off + i] += r;
                    self.send_l[off + i] += l * t.send;
                    self.send_r[off + i] += r * t.send;
                }
                t.peak = pk.max(t.peak * 0.995);
            }
            // Metronome click.
            if self.playing && self.metro.on {
                if let Some(song) = self.song.as_deref() {
                    let beat = song.samples_per_tick * song.ticks_per_beat as f64;
                    for i in 0..len {
                        let s = self.pos + i as u64;
                        let bpos = s as f64 / beat;
                        if (bpos - bpos.floor()) * beat < 1.0 {
                            let downbeat = (bpos.floor() as i64) % song.beats_per_bar.max(1) == 0;
                            self.metro.env = 0.35;
                            self.metro.freq = if downbeat { 1760.0 } else { 1175.0 };
                        }
                        if self.metro.env > 1e-4 {
                            self.metro.phase += std::f32::consts::TAU * self.metro.freq / self.sr as f32;
                            let v = self.metro.phase.sin() * self.metro.env;
                            self.metro.env *= 0.9975;
                            self.mix_l[off + i] += v;
                            self.mix_r[off + i] += v;
                        }
                    }
                }
            }
            if self.playing {
                self.pos = block_end;
                if self.loop_range.is_none() {
                    if let Some(song) = self.song.as_deref() {
                        let tail = (4.0 * self.sr) as u64;
                        if self.pos > song.length + tail {
                            self.playing = false;
                        }
                    }
                }
            }
            off += len;
        }
        // Room.
        let wet = self.reverb_mix.step();
        for _ in 1..(n / SUB).max(1) {
            self.reverb_mix.step();
        }
        let (ml, mr) = (&mut self.mix_l[..n], &mut self.mix_r[..n]);
        self.reverb.process(&self.send_l[..n], &self.send_r[..n], ml, mr, wet);
        // Master gain + limiter.
        for i in 0..n {
            let g = self.master.step();
            self.mix_l[i] *= g;
            self.mix_r[i] *= g;
        }
        self.limiter.process(&mut self.mix_l[..n], &mut self.mix_r[..n]);
        let mut pl = 0f32;
        let mut pr = 0f32;
        for i in 0..n {
            pl = pl.max(self.mix_l[i].abs());
            pr = pr.max(self.mix_r[i].abs());
        }
        self.peak_l = pl.max(self.peak_l * 0.97);
        self.peak_r = pr.max(self.peak_r * 0.97);
    }
}
