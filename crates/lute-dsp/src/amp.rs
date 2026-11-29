//! Compact guitar amplifier for solid-body instruments: pickup resonance, a tube-like
//! asymmetric preamp with 2x oversampling, a passive-style tone stack and a speaker cabinet.

use crate::filters::Biquad;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AmpParams {
    /// Preamp drive 0..1 (clean .. crunch).
    pub drive: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    /// Output level 0..1.
    pub level: f32,
}

impl Default for AmpParams {
    fn default() -> Self {
        Self { drive: 0.25, bass: 0.5, mid: 0.5, treble: 0.55, level: 0.6 }
    }
}

pub struct Amp {
    pickup: Biquad,
    pre_hp: Biquad,
    up_lp: [Biquad; 2],
    down_lp: [Biquad; 2],
    tone: [Biquad; 3],
    cab: [Biquad; 4],
    drive: f32,
    level: f32,
    last: f32,
}

impl Amp {
    pub fn new(sr: f64, p: AmpParams) -> Self {
        let os = sr * 2.0;
        let mut a = Self {
            pickup: Biquad::lowpass(4200.0, 2.2, sr),
            pre_hp: Biquad::highpass(70.0, 0.7, sr),
            up_lp: [Biquad::lowpass(sr * 0.45, 0.54, os), Biquad::lowpass(sr * 0.45, 1.31, os)],
            down_lp: [Biquad::lowpass(sr * 0.45, 0.54, os), Biquad::lowpass(sr * 0.45, 1.31, os)],
            tone: [Biquad::identity(); 3],
            cab: [
                Biquad::highpass(75.0, 0.8, sr),
                Biquad::peaking(110.0, 1.2, 3.0, sr),
                Biquad::peaking(2400.0, 2.0, 2.5, sr),
                Biquad::lowpass(5200.0, 0.9, sr),
            ],
            drive: 1.0,
            level: 1.0,
            last: 0.0,
        };
        a.set_params(p, sr);
        a
    }

    pub fn set_params(&mut self, p: AmpParams, sr: f64) {
        self.drive = 1.0 + 30.0 * p.drive.clamp(0.0, 1.0).powi(2);
        self.level = 0.25 + 1.2 * p.level.clamp(0.0, 1.0);
        let t = &mut self.tone;
        t[0] = Biquad::low_shelf(160.0, ((p.bass - 0.5) * 18.0) as f64, sr);
        t[1] = Biquad::peaking(650.0, 0.8, ((p.mid - 0.5) * 14.0) as f64, sr);
        t[2] = Biquad::high_shelf(2800.0, ((p.treble - 0.5) * 18.0) as f64, sr);
    }

    #[inline]
    fn shape(x: f32) -> f32 {
        // Asymmetric soft saturation, roughly triode-like.
        let bias = 0.18;
        (x + bias).tanh() - bias.tanh()
    }

    pub fn process(&mut self, x: &[f32], out: &mut [f32]) {
        let d = self.drive;
        let comp = 1.0 / (1.0 + 0.35 * (d - 1.0)).sqrt();
        for (i, &s) in x.iter().enumerate() {
            let s = self.pre_hp.process(self.pickup.process(s)) * d;
            // 2x oversampling: linear interpolation then anti-aliasing low-pass.
            let mid = 0.5 * (s + self.last);
            self.last = s;
            let mut y = 0.0;
            for v in [mid, s] {
                let u0 = self.up_lp[0].process(v);
                let u = self.up_lp[1].process(u0);
                let w = Self::shape(u);
                let w0 = self.down_lp[0].process(w);
                y = self.down_lp[1].process(w0);
            }
            let mut y = y * comp;
            for f in self.tone.iter_mut() {
                y = f.process(y);
            }
            for f in self.cab.iter_mut() {
                y = f.process(y);
            }
            out[i] = y * self.level;
        }
    }
}
