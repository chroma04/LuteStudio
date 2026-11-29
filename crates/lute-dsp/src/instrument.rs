//! A complete instrument: a set of modal strings coupled through a common bridge to a modal
//! body (acoustic) or to magnetic pickups and an amplifier (electric).

use crate::amp::{Amp, AmpParams};
use crate::body::{BodyConfig, BodyModel, BodyResonator};
use crate::events::StringEvent;
use crate::filters::Biquad;
use crate::string::{ModalString, OutputMode, StringQuality, StringSetup, StringView, CONTROL_BLOCK};
use crate::util::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Quality {
    Eco,
    #[default]
    Standard,
    High,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Eco, Quality::Standard, Quality::High];

    pub fn label(self) -> &'static str {
        match self {
            Quality::Eco => "Eco",
            Quality::Standard => "Standard",
            Quality::High => "High",
        }
    }

    /// (max partials per string, highest partial frequency, body modes, sympathetic enabled)
    pub fn params(self) -> (usize, f64, usize, bool) {
        match self {
            Quality::Eco => (48, 9000.0, 64, false),
            Quality::Standard => (96, 14000.0, 128, true),
            Quality::High => (176, 19000.0, 224, true),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutputConfig {
    /// Microphones in front of an acoustic body.
    Acoustic { width: f32, mic_distance: f32 },
    /// Magnetic pickups (distance from bridge in metres, weight) into an amplifier.
    Electric { pickups: [(f64, f64); 2], amp: AmpParams },
}

#[derive(Clone, Debug)]
pub struct InstrumentConfig {
    pub strings: Vec<StringSetup>,
    pub body: BodyConfig,
    pub output: OutputConfig,
    pub quality: Quality,
    /// Sympathetic resonance amount 0..1.
    pub sympathetic: f32,
    /// Finger squeak amount 0..1.
    pub fret_noise: f32,
    /// Finger/nail/pick contact noise amount 0..1.
    pub attack_noise: f32,
    /// Fret buzz amount 0..1.
    pub buzz: f32,
}

pub struct Instrument {
    sr: f64,
    strings: Vec<ModalString>,
    body_model: BodyModel,
    body: BodyResonator,
    amp: Option<Amp>,
    prev_total: [f32; CONTROL_BLOCK],
    prev_self: Vec<[f32; CONTROL_BLOCK]>,
    knock_t: f32,
    knock_len: f32,
    knock_amp: f32,
    knock_lp: Biquad,
    rng: Rng,
    silent_blocks: u32,
    /// Level trim so that light, low-tension instruments are not much quieter than steel ones.
    out_trim: f32,
}

impl Instrument {
    pub fn new(cfg: &InstrumentConfig, sr: f64) -> Self {
        let (max_modes, max_freq, body_modes, sym_ok) = cfg.quality.params();
        let quality = StringQuality { max_modes, max_freq };
        let (mode, width, mic) = match cfg.output {
            OutputConfig::Acoustic { width, mic_distance } => (OutputMode::Bridge, width, mic_distance),
            OutputConfig::Electric { pickups, .. } => (OutputMode::Pickup { points: pickups }, 0.5, 0.0),
        };
        let body_model = BodyModel::new(&cfg.body, body_modes);
        let body = BodyResonator::new(&body_model, sr, width, mic);
        let mut strings: Vec<ModalString> = cfg
            .strings
            .iter()
            .map(|s| {
                let mut ms = ModalString::new(s, sr, quality, mode);
                ms.sym_amount = if sym_ok { cfg.sympathetic.clamp(0.0, 1.0) as f64 } else { 0.0 };
                ms.squeak_amount = cfg.fret_noise.clamp(0.0, 2.0);
                ms.attack_amount = cfg.attack_noise.clamp(0.0, 2.0);
                ms.buzz_amount = cfg.buzz.clamp(0.0, 1.0);
                ms
            })
            .collect();
        // Prime coefficients so idle strings can resonate sympathetically right away.
        for s in strings.iter_mut() {
            s.control(&body_model.admittance, CONTROL_BLOCK as f64 / sr);
        }
        let amp = match cfg.output {
            OutputConfig::Electric { amp, .. } => Some(Amp::new(sr, amp)),
            _ => None,
        };
        let n = strings.len();
        let avg_t = strings.iter().map(|s| s.phys.tension_n).sum::<f64>() / n.max(1) as f64;
        let out_trim = ((70.0 / avg_t.max(1.0)).powf(0.6)).clamp(0.6, 2.2) as f32;
        Self {
            sr,
            strings,
            body_model,
            body,
            amp,
            prev_total: [0.0; CONTROL_BLOCK],
            prev_self: vec![[0.0; CONTROL_BLOCK]; n],
            knock_t: 1.0,
            knock_len: 1.0,
            knock_amp: 0.0,
            knock_lp: Biquad::lowpass(900.0, 0.7, sr),
            rng: Rng::new(99),
            silent_blocks: 0,
            out_trim,
        }
    }

    pub fn string_count(&self) -> usize {
        self.strings.len()
    }

    pub fn body_model(&self) -> &BodyModel {
        &self.body_model
    }

    pub fn total_modes(&self) -> usize {
        self.strings.iter().map(|s| s.mode_count() * 2).sum::<usize>() + self.body.mode_count()
    }

    pub fn active_modes(&self) -> usize {
        self.strings.iter().map(|s| s.active_modes() * 2).sum::<usize>() + self.body.mode_count()
    }

    pub fn handle(&mut self, ev: &StringEvent) {
        self.silent_blocks = 0;
        let adm = &self.body_model.admittance;
        match *ev {
            StringEvent::Pluck(p) => {
                if let Some(s) = self.strings.get_mut(p.string as usize) {
                    s.pluck(&p, adm);
                }
            }
            StringEvent::HammerOn { string, fret, cents, strength } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.hammer_on(fret, cents, strength, adm);
                }
            }
            StringEvent::PullOff { string, fret, cents, strength } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.pull_off(fret, cents, strength, adm);
                }
            }
            StringEvent::Slide { string, fret, cents, time } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.slide(fret, cents, time);
                }
            }
            StringEvent::SetFret { string, fret, cents } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.set_fret(fret, cents);
                }
            }
            StringEvent::Bend { string, shape } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.bend(shape);
                }
            }
            StringEvent::Vibrato { string, depth_cents, rate_hz, delay_s, style } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.vibrato(depth_cents, rate_hz, delay_s, style);
                }
            }
            StringEvent::Release { string, damp } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.release(damp);
                }
            }
            StringEvent::PalmMute { string, amount } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.palm_mute(amount);
                }
            }
            StringEvent::Squeak { string, intensity, time } => {
                if let Some(s) = self.strings.get_mut(string as usize) {
                    s.squeak(intensity, time);
                }
            }
            StringEvent::BodyKnock { strength, .. } => {
                self.knock_t = 0.0;
                self.knock_len = (0.0025 * self.sr) as f32;
                self.knock_amp = strength.clamp(0.0, 2.0) * 3.0;
            }
            StringEvent::AllOff => {
                for s in self.strings.iter_mut() {
                    s.all_off();
                }
            }
            StringEvent::Reset => {
                for s in self.strings.iter_mut() {
                    s.reset();
                }
                self.body.reset();
                self.prev_total = [0.0; CONTROL_BLOCK];
                for p in self.prev_self.iter_mut() {
                    *p = [0.0; CONTROL_BLOCK];
                }
            }
        }
    }

    /// True when every string is idle and the body has rung out for a while.
    pub fn is_silent(&self) -> bool {
        self.silent_blocks > (self.sr as u32 / CONTROL_BLOCK as u32) * 2
    }

    /// Render `out_l.len()` samples, adding into the outputs.
    pub fn render(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        let mut start = 0;
        while start < n {
            let len = (n - start).min(CONTROL_BLOCK);
            self.render_block(&mut out_l[start..start + len], &mut out_r[start..start + len]);
            start += len;
        }
    }

    fn render_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len();
        let dt = n as f64 / self.sr;
        let adm = &self.body_model.admittance;
        let mut bridge = [0f32; CONTROL_BLOCK];
        let mut any_active = false;
        for (j, s) in self.strings.iter_mut().enumerate() {
            s.control(adm, dt);
            let mut sym = [0f32; CONTROL_BLOCK];
            if s.sym_amount > 0.0 {
                let ps = &self.prev_self[j];
                for i in 0..n {
                    sym[i] = self.prev_total[i] - ps[i];
                }
            }
            let mut own = [0f32; CONTROL_BLOCK];
            s.render(&mut own[..n], &sym[..n]);
            for i in 0..n {
                bridge[i] += own[i];
            }
            self.prev_self[j] = own;
            if !s.is_idle() {
                any_active = true;
            }
        }
        self.prev_total = bridge;
        if self.amp.is_none() {
            for b in bridge.iter_mut().take(n) {
                *b *= self.out_trim;
            }
        }

        // Golpe / body knock.
        if self.knock_t < self.knock_len {
            for b in bridge.iter_mut().take(n) {
                if self.knock_t < self.knock_len {
                    let x = self.knock_t / self.knock_len;
                    let pulse = (std::f32::consts::PI * x).sin();
                    let nz = self.rng.bipolar() * 0.3;
                    *b += self.knock_lp.process(pulse + nz) * self.knock_amp;
                    self.knock_t += 1.0;
                }
            }
        }

        if let Some(amp) = self.amp.as_mut() {
            let mut mono = [0f32; CONTROL_BLOCK];
            amp.process(&bridge[..n], &mut mono[..n]);
            for i in 0..n {
                out_l[i] += mono[i] * 0.3;
                out_r[i] += mono[i] * 0.3;
            }
        } else {
            self.body.process(&bridge[..n], out_l, out_r);
        }
        if any_active {
            self.silent_blocks = 0;
        } else {
            self.silent_blocks = self.silent_blocks.saturating_add(1);
        }
    }

    pub fn views(&self, out: &mut [StringView]) {
        for (o, s) in out.iter_mut().zip(self.strings.iter()) {
            *o = s.view();
        }
    }

    pub fn string(&self, i: usize) -> Option<&ModalString> {
        self.strings.get(i)
    }
}
