//! Stereo room: early reflections + 8-line feedback delay network with frequency-dependent decay.

use crate::filters::{Biquad, OnePole};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomParams {
    /// Relative room size (0.3 .. 2.5).
    pub size: f32,
    /// Mid-frequency RT60 in seconds.
    pub decay_s: f32,
    /// High-frequency damping 0..1 (1 = very dull).
    pub damping: f32,
    pub predelay_ms: f32,
    /// Early reflection level 0..1.
    pub early: f32,
    /// Stereo width 0..1.
    pub width: f32,
}

impl Default for RoomParams {
    fn default() -> Self {
        RoomPreset::Chamber.params()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoomPreset {
    Studio,
    Chamber,
    Salon,
    Hall,
    Chapel,
}

impl RoomPreset {
    pub const ALL: [RoomPreset; 5] = [RoomPreset::Studio, RoomPreset::Chamber, RoomPreset::Salon, RoomPreset::Hall, RoomPreset::Chapel];

    pub fn label(self) -> &'static str {
        match self {
            RoomPreset::Studio => "Studio booth",
            RoomPreset::Chamber => "Chamber",
            RoomPreset::Salon => "Wooden salon",
            RoomPreset::Hall => "Concert hall",
            RoomPreset::Chapel => "Stone chapel",
        }
    }

    pub fn params(self) -> RoomParams {
        match self {
            RoomPreset::Studio => RoomParams { size: 0.45, decay_s: 0.45, damping: 0.55, predelay_ms: 3.0, early: 0.7, width: 0.8 },
            RoomPreset::Chamber => RoomParams { size: 0.9, decay_s: 1.25, damping: 0.45, predelay_ms: 9.0, early: 0.6, width: 0.9 },
            RoomPreset::Salon => RoomParams { size: 0.75, decay_s: 0.95, damping: 0.6, predelay_ms: 6.0, early: 0.75, width: 0.85 },
            RoomPreset::Hall => RoomParams { size: 1.6, decay_s: 2.2, damping: 0.4, predelay_ms: 22.0, early: 0.45, width: 1.0 },
            RoomPreset::Chapel => RoomParams { size: 2.2, decay_s: 3.8, damping: 0.3, predelay_ms: 30.0, early: 0.4, width: 1.0 },
        }
    }
}

const N: usize = 8;
const BASE_LEN: [usize; N] = [1153, 1361, 1559, 1777, 1993, 2251, 2503, 2777];
const ER_TAPS_L: [(f32, f32); 6] = [(0.0043, 0.80), (0.0101, 0.62), (0.0157, 0.50), (0.0213, 0.43), (0.0291, 0.33), (0.0377, 0.26)];
const ER_TAPS_R: [(f32, f32); 6] = [(0.0051, 0.78), (0.0093, 0.60), (0.0171, 0.52), (0.0239, 0.40), (0.0307, 0.31), (0.0401, 0.25)];

struct DelayLine {
    buf: Vec<f32>,
    pos: usize,
}

impl DelayLine {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(2)], pos: 0 }
    }

    #[inline]
    fn read(&self, delay: usize) -> f32 {
        let len = self.buf.len();
        let d = delay.min(len - 1);
        self.buf[(self.pos + len - d) % len]
    }

    #[inline]
    fn read_frac(&self, delay: f32) -> f32 {
        let d0 = delay.floor();
        let t = delay - d0;
        let a = self.read(d0 as usize);
        let b = self.read(d0 as usize + 1);
        a + (b - a) * t
    }

    #[inline]
    fn write(&mut self, x: f32) {
        self.pos = (self.pos + 1) % self.buf.len();
        self.buf[self.pos] = x;
    }

    fn clear(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
    }
}

pub struct Reverb {
    sr: f32,
    params: RoomParams,
    pre: DelayLine,
    er: DelayLine,
    lines: Vec<DelayLine>,
    lens: [f32; N],
    gains: [f32; N],
    damp: [OnePole; N],
    lfo_phase: f32,
    in_hp: Biquad,
    in_lp: Biquad,
}

impl Reverb {
    pub fn new(sr: f64, params: RoomParams) -> Self {
        let max_scale = 2.6 * sr as f32 / 48000.0;
        let lines = BASE_LEN.iter().map(|&l| DelayLine::new((l as f32 * max_scale) as usize + 64)).collect();
        let mut r = Self {
            sr: sr as f32,
            params,
            pre: DelayLine::new((0.1 * sr) as usize + 4),
            er: DelayLine::new((0.06 * sr) as usize + 4),
            lines,
            lens: [0.0; N],
            gains: [0.0; N],
            damp: [OnePole::default(); N],
            lfo_phase: 0.0,
            in_hp: Biquad::highpass(90.0, 0.7, sr),
            in_lp: Biquad::lowpass(9000.0, 0.7, sr),
        };
        r.set_params(params);
        r
    }

    pub fn set_params(&mut self, p: RoomParams) {
        self.params = p;
        let scale = p.size.clamp(0.3, 2.5) * self.sr / 48000.0;
        let rt = p.decay_s.clamp(0.1, 12.0);
        for i in 0..N {
            self.lens[i] = BASE_LEN[i] as f32 * scale;
            // Gain for a mid-frequency RT60.
            let t = self.lens[i] / self.sr;
            self.gains[i] = 10f32.powf(-3.0 * t / rt);
            // HF damping: lower cutoff for more damping.
            let fc = 16000.0 * (1.0 - p.damping.clamp(0.0, 1.0)).powf(1.6) + 1200.0;
            self.damp[i].set_cutoff(fc as f64, self.sr as f64);
        }
    }

    pub fn params(&self) -> RoomParams {
        self.params
    }

    pub fn clear(&mut self) {
        self.pre.clear();
        self.er.clear();
        for l in self.lines.iter_mut() {
            l.clear();
        }
    }

    /// Process a stereo send and return wet signal added into `out_l/out_r`.
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32], wet: f32) {
        if wet <= 0.0 {
            return;
        }
        let pre = (self.params.predelay_ms.clamp(0.0, 90.0) * 0.001 * self.sr) as usize;
        let early = self.params.early.clamp(0.0, 1.0);
        let width = self.params.width.clamp(0.0, 1.0);
        let lfo_inc = std::f32::consts::TAU * 0.37 / self.sr;
        let norm = 1.0 / (N as f32).sqrt();
        for i in 0..in_l.len() {
            let x = self.in_lp.process(self.in_hp.process(0.5 * (in_l[i] + in_r[i])));
            self.pre.write(x);
            let xp = self.pre.read(pre);
            self.er.write(xp);
            let mut el = 0.0;
            let mut er = 0.0;
            let sz = self.params.size.clamp(0.3, 2.5);
            for (t, g) in ER_TAPS_L {
                el += self.er.read((t * sz.min(1.4) * self.sr) as usize) * g;
            }
            for (t, g) in ER_TAPS_R {
                er += self.er.read((t * sz.min(1.4) * self.sr) as usize) * g;
            }
            // FDN.
            self.lfo_phase = (self.lfo_phase + lfo_inc) % std::f32::consts::TAU;
            let m = self.lfo_phase.sin() * 6.0;
            let mut s = [0f32; N];
            for k in 0..N {
                let mod_amt = if k % 3 == 0 {
                    m
                } else if k % 3 == 1 {
                    -m * 0.7
                } else {
                    0.0
                };
                let v = self.lines[k].read_frac((self.lens[k] + mod_amt).max(2.0));
                s[k] = self.damp[k].process(v) * self.gains[k];
            }
            // Fast Walsh–Hadamard transform (orthogonal mixing).
            let mut h = 1;
            while h < N {
                let mut j = 0;
                while j < N {
                    for k in j..j + h {
                        let a = s[k];
                        let b = s[k + h];
                        s[k] = a + b;
                        s[k + h] = a - b;
                    }
                    j += h * 2;
                }
                h *= 2;
            }
            let inj = xp * 0.35 + (el + er) * 0.15;
            for k in 0..N {
                let v = s[k] * norm + if k % 2 == 0 { inj } else { -inj };
                self.lines[k].write(crate::util::flush(v));
            }
            let tail_l = s[0] - s[2] + s[4] - s[6] + 0.5 * (s[1] + s[5]);
            let tail_r = s[1] - s[3] + s[5] - s[7] + 0.5 * (s[2] + s[6]);
            let tl = tail_l * norm * 0.5;
            let tr = tail_r * norm * 0.5;
            let mid = 0.5 * (tl + tr);
            let side = 0.5 * (tl - tr) * width;
            out_l[i] += wet * ((mid + side) + el * early * 0.35);
            out_r[i] += wet * ((mid - side) + er * early * 0.35);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverb_decays() {
        let mut r = Reverb::new(48000.0, RoomPreset::Hall.params());
        let n = 48000 * 6;
        let mut il = vec![0f32; n];
        il[0] = 1.0;
        let ir = il.clone();
        let mut ol = vec![0f32; n];
        let mut or = vec![0f32; n];
        r.process(&il, &ir, &mut ol, &mut or, 1.0);
        let early: f32 = ol[4800..24000].iter().map(|x| x * x).sum();
        let late: f32 = ol[n - 24000..].iter().map(|x| x * x).sum();
        assert!(early > 0.0 && late < early * 1e-3, "early {early} late {late}");
        assert!(ol.iter().all(|x| x.is_finite()));
    }
}
