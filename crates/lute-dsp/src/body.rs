//! Instrument body model.
//!
//! The body is represented modally: a coupled Helmholtz/top-plate pair at the bottom of the
//! spectrum, orthotropic top-plate and back-plate mode families above it, a few cavity modes and
//! a statistically generated dense high-frequency region. The same modal data gives
//!
//! * the radiation filter (bridge force -> sound at a stereo microphone pair), and
//! * the bridge admittance, which feeds back into each string's partial decay rates, so that
//!   notes falling on strong body resonances die faster — exactly as on a real instrument.

use crate::util::{chunks_for, hash64, Lane, Rng, LANES, PI, TAU, ZERO_LANE};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum BodyKind {
    #[default]
    Classical,
    Dreadnought,
    Parlor,
    Archtop,
    RenaissanceLute,
    BaroqueLute,
    Theorbo,
    Vihuela,
    BaroqueGuitar,
    Oud,
    Mandolin,
    SolidBody,
}

impl BodyKind {
    pub const ALL: [BodyKind; 12] = [
        BodyKind::Classical,
        BodyKind::Dreadnought,
        BodyKind::Parlor,
        BodyKind::Archtop,
        BodyKind::RenaissanceLute,
        BodyKind::BaroqueLute,
        BodyKind::Theorbo,
        BodyKind::Vihuela,
        BodyKind::BaroqueGuitar,
        BodyKind::Oud,
        BodyKind::Mandolin,
        BodyKind::SolidBody,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BodyKind::Classical => "Classical guitar (fan braced)",
            BodyKind::Dreadnought => "Dreadnought (X braced)",
            BodyKind::Parlor => "Parlor guitar",
            BodyKind::Archtop => "Archtop (carved, f-holes)",
            BodyKind::RenaissanceLute => "Renaissance lute (staved bowl)",
            BodyKind::BaroqueLute => "Baroque lute (large bowl)",
            BodyKind::Theorbo => "Theorbo (deep bowl)",
            BodyKind::Vihuela => "Vihuela (flat back, waisted)",
            BodyKind::BaroqueGuitar => "Baroque guitar (small, light)",
            BodyKind::Oud => "Oud (deep bowl, three roses)",
            BodyKind::Mandolin => "Mandolin (bowl back)",
            BodyKind::SolidBody => "Solid body (electric)",
        }
    }

    pub fn is_bowl(self) -> bool {
        matches!(
            self,
            BodyKind::RenaissanceLute
                | BodyKind::BaroqueLute
                | BodyKind::Theorbo
                | BodyKind::Oud
                | BodyKind::Mandolin
        )
    }

    fn base(self) -> KindBase {
        use BodyKind::*;
        // helm, top, back: uncoupled frequencies (Hz). cross: cross-grain stiffness ratio of the
        // braced top. adm: peak bridge admittance (s/kg). q: typical top-mode Q.
        let b = |helm, top, back, cross, aspect, q, adm, back_gain, hf_density, bright| KindBase {
            helm,
            top,
            back,
            cross,
            aspect,
            q,
            adm,
            back_gain,
            hf_density,
            bright,
        };
        match self {
            Classical => b(126.0, 182.0, 235.0, 0.22, 0.78, 28.0, 0.30, 0.55, 11.0, 0.0),
            Dreadnought => b(118.0, 176.0, 220.0, 0.32, 0.80, 34.0, 0.18, 0.45, 13.0, 0.25),
            Parlor => b(140.0, 215.0, 270.0, 0.28, 0.74, 30.0, 0.22, 0.45, 12.0, 0.15),
            Archtop => b(122.0, 235.0, 300.0, 0.45, 0.80, 22.0, 0.12, 0.6, 9.0, 0.1),
            RenaissanceLute => b(142.0, 235.0, 900.0, 0.55, 0.70, 26.0, 0.42, 0.12, 12.0, 0.35),
            BaroqueLute => b(128.0, 205.0, 820.0, 0.55, 0.72, 25.0, 0.40, 0.12, 12.0, 0.25),
            Theorbo => b(108.0, 175.0, 700.0, 0.5, 0.70, 24.0, 0.38, 0.12, 11.0, 0.2),
            Vihuela => b(130.0, 200.0, 250.0, 0.4, 0.68, 26.0, 0.33, 0.5, 11.0, 0.2),
            BaroqueGuitar => b(150.0, 238.0, 290.0, 0.42, 0.66, 24.0, 0.38, 0.5, 11.0, 0.3),
            Oud => b(112.0, 190.0, 760.0, 0.5, 0.78, 22.0, 0.36, 0.14, 10.0, 0.05),
            Mandolin => b(225.0, 420.0, 1300.0, 0.45, 0.80, 30.0, 0.20, 0.15, 10.0, 0.35),
            SolidBody => b(0.0, 190.0, 380.0, 0.9, 0.7, 60.0, 0.006, 0.4, 3.0, 0.0),
        }
    }
}

struct KindBase {
    helm: f64,
    top: f64,
    back: f64,
    cross: f64,
    aspect: f64,
    q: f64,
    adm: f64,
    back_gain: f64,
    hf_density: f64,
    bright: f64,
}

/// User-editable body description.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyConfig {
    pub kind: BodyKind,
    /// Overall size (1 = typical). Larger bodies resonate lower.
    pub size: f32,
    /// Top-plate stiffness relative to typical (spruce ~1.0, cedar ~0.85).
    pub top_stiffness: f32,
    /// Top-plate mass relative to typical; lighter tops couple more strongly.
    pub top_mass: f32,
    /// Soundhole / rose area relative to typical.
    pub soundhole: f32,
    /// Internal damping (scales 1/Q).
    pub damping: f32,
    /// High-frequency radiation tilt (-1..1).
    pub brightness: f32,
    /// "Which piece of wood": seeds the irregularities that make each instrument unique.
    pub seed: u64,
}

impl Default for BodyConfig {
    fn default() -> Self {
        Self {
            kind: BodyKind::Classical,
            size: 1.0,
            top_stiffness: 1.0,
            top_mass: 1.0,
            soundhole: 1.0,
            damping: 1.0,
            brightness: 0.0,
            seed: 1,
        }
    }
}

impl BodyConfig {
    pub fn for_kind(kind: BodyKind) -> Self {
        Self { kind, ..Default::default() }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BodyMode {
    pub freq: f64,
    pub q: f64,
    /// Signed radiation amplitude per newton at the bridge.
    pub gain: f64,
    /// Bridge admittance weight (1/kg, before global normalisation).
    pub adm: f64,
    /// Stereo spread -1..1 (direction of radiation relative to the mic pair).
    pub spread: f64,
    /// Polarity of the right channel relative to the left (spaced-pair decorrelation).
    pub flip: bool,
}

const ADM_BINS: usize = 512;
const ADM_FMIN: f64 = 20.0;
const ADM_FMAX: f64 = 20000.0;

/// Real part of the bridge admittance, tabulated on a log-frequency grid.
#[derive(Clone, Debug)]
pub struct AdmittanceTable {
    re: Vec<f32>,
}

impl AdmittanceTable {
    pub fn flat(value: f32) -> Self {
        Self { re: vec![value; ADM_BINS] }
    }

    fn bin_freq(i: usize) -> f64 {
        ADM_FMIN * (ADM_FMAX / ADM_FMIN).powf(i as f64 / (ADM_BINS - 1) as f64)
    }

    #[inline]
    pub fn re_y(&self, f: f64) -> f64 {
        if f <= ADM_FMIN {
            return self.re[0] as f64;
        }
        let x = (f / ADM_FMIN).ln() / (ADM_FMAX / ADM_FMIN).ln() * (ADM_BINS - 1) as f64;
        if x >= (ADM_BINS - 1) as f64 {
            return self.re[ADM_BINS - 1] as f64;
        }
        let i = x as usize;
        let t = x - i as f64;
        (self.re[i] as f64) * (1.0 - t) + (self.re[i + 1] as f64) * t
    }

    pub fn peak(&self) -> f64 {
        self.re.iter().cloned().fold(0.0f32, f32::max) as f64
    }
}

/// Complete body model: modes plus derived admittance.
#[derive(Clone, Debug)]
pub struct BodyModel {
    pub config: BodyConfig,
    pub modes: Vec<BodyMode>,
    pub admittance: AdmittanceTable,
    /// Level of the broadband "direct" high-frequency path.
    pub direct: f64,
}

impl BodyModel {
    pub fn new(cfg: &BodyConfig, max_modes: usize) -> Self {
        let base = cfg.kind.base();
        let mut rng = Rng::new(hash64(cfg.seed ^ 0xB0D1 ^ ((cfg.kind as u64) << 32)));
        let size = (cfg.size as f64).clamp(0.4, 2.5);
        let stiff = (cfg.top_stiffness as f64).clamp(0.3, 3.0);
        let mass = (cfg.top_mass as f64).clamp(0.3, 3.0);
        let hole = (cfg.soundhole as f64).clamp(0.0, 4.0);
        let damp = (cfg.damping as f64).clamp(0.2, 5.0);
        let bright = (cfg.brightness as f64).clamp(-1.0, 1.0) + base.bright;
        let plate_scale = size.powf(-1.3);
        let mut modes: Vec<BodyMode> = Vec::with_capacity(256);
        let solid = cfg.kind == BodyKind::SolidBody;

        let f_top = base.top * (stiff / mass).sqrt() * plate_scale;

        // --- Coupled Helmholtz / top pair -----------------------------------------------------
        if !solid && hole > 0.01 && base.helm > 0.0 {
            let f_h = base.helm * hole.powf(0.25) / size;
            let kappa: f64 = 0.45;
            let (wh2, wt2) = (f_h * f_h, f_top * f_top);
            let mean = 0.5 * (wh2 + wt2);
            let disc = (0.25 * (wh2 - wt2).powi(2) + kappa * kappa * wh2 * wt2).sqrt();
            let f_a0 = (mean - disc).max(10.0).sqrt();
            let f_t1 = (mean + disc).sqrt();
            modes.push(BodyMode {
                freq: f_a0,
                q: 18.0 / damp,
                gain: 0.95,
                adm: 0.55,
                spread: 0.0,
                flip: false,
            });
            modes.push(BodyMode {
                freq: f_t1,
                q: base.q / damp,
                gain: 1.0,
                adm: 1.0,
                spread: 0.05,
                flip: false,
            });
            // Higher cavity modes (only meaningful for flat-backed bodies).
            if !cfg.kind.is_bowl() {
                for (mult, g) in [(3.6, 0.18), (4.4, 0.12)] {
                    modes.push(BodyMode {
                        freq: f_h * mult * (1.0 + 0.04 * rng.bipolar_f64()),
                        q: 45.0 / damp,
                        gain: g,
                        adm: 0.03,
                        spread: 0.3 * rng.bipolar_f64(),
                        flip: false,
                    });
                }
            }
        } else {
            modes.push(BodyMode { freq: f_top, q: base.q / damp, gain: 0.5, adm: 1.0, spread: 0.0, flip: false });
        }

        // --- Orthotropic plate families ---------------------------------------------------------
        let plate = |modes: &mut Vec<BodyMode>,
                     rng: &mut Rng,
                     f11: f64,
                     cross: f64,
                     aspect: f64,
                     gain_scale: f64,
                     adm_scale: f64,
                     q0: f64,
                     f_min: f64| {
            let dl = 1.0;
            let dc = cross;
            let h = (dl * dc).sqrt() * 0.7;
            let p = |m: f64, n: f64| {
                let x = m / aspect;
                let y = n;
                dc * x.powi(4) + 2.0 * h * x * x * y * y + dl * y.powi(4)
            };
            let p11 = p(1.0, 1.0);
            for m in 1..=9 {
                for n in 1..=9 {
                    let f = f11 * (p(m as f64, n as f64) / p11).sqrt() * (1.0 + 0.045 * rng.bipolar_f64());
                    if f > 7500.0 || f < f_min {
                        continue;
                    }
                    let phi = ((m as f64 * PI * 0.5).sin() * (n as f64 * PI * 0.32).sin()).abs().max(0.15);
                    let monopole = m % 2 == 1 && n % 2 == 1;
                    let eff = if monopole { 1.0 } else { (0.25 + f / 2500.0).min(1.0) };
                    let tilt = (f / 400.0).max(1.0).powf(-0.35);
                    let rnd = 0.55 + 0.9 * rng.unit_f64();
                    let sign = if monopole || rng.unit() < 0.5 { 1.0 } else { -1.0 };
                    let q = q0 * (1.0 + 0.2 * rng.bipolar_f64()) * (f / 200.0).max(1.0).powf(-0.12) / damp;
                    let m_eff = 1.0 + f / 1500.0;
                    modes.push(BodyMode {
                        freq: f,
                        q: q.max(4.0),
                        gain: sign * gain_scale * phi * eff * tilt * rnd,
                        adm: adm_scale * phi * phi / m_eff,
                        spread: rng.bipolar_f64(),
                        flip: f > 1200.0 && rng.unit() < 0.3,
                    });
                }
            }
        };
        // Low top-plate modes follow measured ratios to T(1,1) (a braced, arched top is not a
        // textbook plate); the plate law takes over above them.
        const TOP_TEMPLATE: [(f64, f64, f64, bool); 10] = [
            (1.47, 0.35, 0.45, false), // (2,1) cross-dipole
            (2.05, 0.32, 0.35, false), // (1,2) long dipole
            (2.35, 0.62, 0.55, true),  // (3,1)
            (2.75, 0.26, 0.25, false), // (2,2)
            (2.95, 0.50, 0.40, true),  // (1,3)
            (3.40, 0.30, 0.25, false), // (4,1)
            (3.75, 0.42, 0.30, true),  // (3,3)
            (4.20, 0.30, 0.20, false),
            (4.60, 0.36, 0.22, true),
            (5.10, 0.30, 0.18, false),
        ];
        let spread = 0.75 + base.cross * 0.6;
        for &(ratio, g, a, mono) in TOP_TEMPLATE.iter() {
            let f = f_top * (1.0 + (ratio - 1.0) * spread) * (1.0 + 0.05 * rng.bipolar_f64());
            let sign = if mono || rng.unit() < 0.6 { 1.0 } else { -1.0 };
            modes.push(BodyMode {
                freq: f,
                q: base.q * (0.85 + 0.3 * rng.unit_f64()) / damp,
                gain: sign * g * (0.8 + 0.4 * rng.unit_f64()),
                adm: a,
                spread: rng.bipolar_f64() * (f / 600.0).min(1.0),
                flip: false,
            });
        }
        let template_top = f_top * (1.0 + 4.6 * spread);
        plate(&mut modes, &mut rng, f_top, base.cross, base.aspect, 0.6, 0.5, base.q, template_top);
        let f_back = base.back * plate_scale;
        for (i, &(ratio, g)) in [(1.0, 0.55), (1.55, 0.35), (2.1, 0.4), (2.6, 0.25)].iter().enumerate() {
            let f = f_back * ratio * (1.0 + 0.05 * rng.bipolar_f64());
            modes.push(BodyMode {
                freq: f,
                q: base.q * 1.2 / damp,
                gain: g * base.back_gain * if i == 0 || rng.unit() < 0.6 { 1.0 } else { -1.0 },
                adm: 0.3 * base.back_gain,
                spread: rng.bipolar_f64() * 0.5,
                flip: false,
            });
        }
        plate(&mut modes, &mut rng, f_back, 0.6, base.aspect, 0.3 * base.back_gain, 0.2 * base.back_gain, base.q * 1.2, f_back * 2.9);

        // --- Statistical high-frequency region --------------------------------------------------
        let hf_lo = 1800.0;
        let hf_hi = 9500.0;
        let n_hf = (base.hf_density * (hf_hi - hf_lo) / 1000.0) as usize;
        for _ in 0..n_hf {
            let f = hf_lo + (hf_hi - hf_lo) * rng.unit_f64();
            let tilt = (f / 2000.0).powf(-0.55);
            let sign = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
            modes.push(BodyMode {
                freq: f,
                q: (16.0 + 14.0 * rng.unit_f64()) / damp,
                gain: sign * 0.32 * tilt * (0.3 + rng.unit_f64()),
                adm: 0.02 / (1.0 + f / 1500.0),
                spread: rng.bipolar_f64(),
                flip: rng.unit() < 0.4,
            });
        }

        // Brightness tilt.
        for m in modes.iter_mut() {
            if m.freq > 1000.0 {
                m.gain *= (m.freq / 1000.0).powf(0.35 * bright);
            }
        }

        // Keep the low modes, drop the weakest high ones if we exceed the budget.
        modes.sort_by(|a, b| a.freq.partial_cmp(&b.freq).unwrap());
        if modes.len() > max_modes {
            let keep_low = modes.iter().filter(|m| m.freq < 1200.0).count().min(max_modes);
            let (low, high) = modes.split_at(keep_low);
            let mut high = high.to_vec();
            high.sort_by(|a, b| b.gain.abs().partial_cmp(&a.gain.abs()).unwrap());
            high.truncate(max_modes - keep_low);
            let mut all = low.to_vec();
            all.extend(high);
            all.sort_by(|a, b| a.freq.partial_cmp(&b.freq).unwrap());
            modes = all;
        }

        // Normalise radiation to unit RMS over the main playing range.
        let mut model = BodyModel {
            config: *cfg,
            modes,
            admittance: AdmittanceTable::flat(0.0),
            direct: if solid { 0.0 } else { 0.22 * (1.0 + 0.5 * bright).max(0.2) },
        };
        let probe: Vec<f64> = (0..160).map(|i| 80.0 * (5000.0f64 / 80.0).powf(i as f64 / 159.0)).collect();
        let resp = model.radiation_response(&probe);
        let rms = (resp.iter().map(|r| r * r).sum::<f64>() / resp.len() as f64).sqrt().max(1e-9);
        let radiation_gain = if solid { 0.05 } else { 1.0 };
        for m in model.modes.iter_mut() {
            m.gain *= radiation_gain / rms;
        }

        // Bridge admittance table (real part), normalised to the instrument's peak value.
        let mut re = vec![0f32; ADM_BINS];
        let mut peak = 0.0f64;
        for (i, slot) in re.iter_mut().enumerate() {
            let f = AdmittanceTable::bin_freq(i);
            let mut sum = 0.0;
            for m in &model.modes {
                // Re{ i w / (M (w_m^2 - w^2 + i w w_m / Q)) } with M -> 1/adm
                let w = TAU * f;
                let wm = TAU * m.freq;
                let d_re = wm * wm - w * w;
                let d_im = w * wm / m.q;
                sum += m.adm * (w * d_im) / (d_re * d_re + d_im * d_im);
            }
            peak = peak.max(sum);
            *slot = sum as f32;
        }
        let target_peak = base.adm / mass;
        let scale = if peak > 0.0 { target_peak / peak } else { 0.0 };
        for v in re.iter_mut() {
            *v = (*v as f64 * scale) as f32;
        }
        model.admittance = AdmittanceTable { re };
        model
    }

    /// Magnitude of the force-to-sound response at the given frequencies (linear, mono).
    pub fn radiation_response(&self, freqs: &[f64]) -> Vec<f64> {
        freqs
            .iter()
            .map(|&f| {
                let (mut re, mut im) = (0.0, 0.0);
                let w = f;
                for m in &self.modes {
                    // Resonance normalised to `gain` at its peak.
                    let wm = m.freq;
                    let a = wm * wm - w * w;
                    let b = w * wm / m.q;
                    let den = a * a + b * b;
                    // H = gain * (i b) / (a + i b)
                    let hr = m.gain * (b * b) / den;
                    let hi = m.gain * (b * a) / den;
                    re += hr;
                    im += hi;
                }
                let mut mag = (re * re + im * im).sqrt();
                if f > 2000.0 {
                    mag += self.direct * (1.0 - (2000.0 / f).powi(2));
                }
                mag
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
struct BodyChunk {
    re: Lane,
    im: Lane,
    cr: Lane,
    ci: Lane,
    gl: Lane,
    gr: Lane,
}

/// Real-time stereo modal body resonator.
pub struct BodyResonator {
    chunks: Vec<BodyChunk>,
    hp1: crate::filters::Biquad,
    hp2: crate::filters::Biquad,
    ap_state: f32,
    ap_x1: f32,
    direct: f32,
    gain: f32,
}

impl BodyResonator {
    /// `width` 0..1 controls the stereo spread, `mic_distance` 0 (close) .. 1 (distant).
    pub fn new(model: &BodyModel, sr: f64, width: f32, mic_distance: f32) -> Self {
        let n = model.modes.len();
        let mut chunks = vec![
            BodyChunk { re: ZERO_LANE, im: ZERO_LANE, cr: ZERO_LANE, ci: ZERO_LANE, gl: ZERO_LANE, gr: ZERO_LANE };
            chunks_for(n).max(1)
        ];
        let width = width.clamp(0.0, 1.0) as f64;
        let mic = mic_distance.clamp(0.0, 1.0) as f64;
        for (i, m) in model.modes.iter().enumerate() {
            if m.freq >= sr * 0.45 {
                continue;
            }
            let c = &mut chunks[i / LANES];
            let l = i % LANES;
            let sigma = PI * m.freq / m.q;
            let r = (-sigma / sr).exp();
            let w = TAU * m.freq / sr;
            c.cr[l] = (r * w.cos()) as f32;
            c.ci[l] = (r * w.sin()) as f32;
            let air = (-mic * m.freq / 7000.0).exp();
            let norm = 2.0 * (1.0 - r) * m.gain * air;
            let spread = (m.spread * width * (m.freq / 900.0).min(1.0)).clamp(-1.0, 1.0);
            let theta = PI / 4.0 * (1.0 + spread * 0.85);
            let gl = norm * theta.cos() * std::f64::consts::SQRT_2;
            let mut gr = norm * theta.sin() * std::f64::consts::SQRT_2;
            if m.flip && width > 0.3 {
                gr = -gr;
            }
            c.gl[l] = gl as f32;
            c.gr[l] = gr as f32;
        }
        let air = (-mic * 3.0).exp() as f32;
        Self {
            chunks,
            hp1: crate::filters::Biquad::highpass(2400.0, 0.6, sr),
            hp2: crate::filters::Biquad::highpass(2400.0, 0.6, sr),
            ap_state: 0.0,
            ap_x1: 0.0,
            direct: model.direct as f32 * air.max(0.25),
            gain: 0.3,
        }
    }

    /// Process a block of bridge force into a stereo pair (adds to the outputs).
    pub fn process(&mut self, input: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let g = self.gain;
        for ((x, ol), or) in input.iter().zip(out_l.iter_mut()).zip(out_r.iter_mut()) {
            let x = *x;
            let mut al = ZERO_LANE;
            let mut ar = ZERO_LANE;
            for c in self.chunks.iter_mut() {
                for l in 0..LANES {
                    let r = c.re[l];
                    let i = c.im[l];
                    let nr = r * c.cr[l] - i * c.ci[l] + x;
                    let ni = r * c.ci[l] + i * c.cr[l];
                    c.re[l] = nr;
                    c.im[l] = ni;
                    al[l] += ni * c.gl[l];
                    ar[l] += ni * c.gr[l];
                }
            }
            let hp = self.hp2.process(self.hp1.process(x)) * self.direct;
            // First-order allpass for a decorrelated right-channel direct path.
            let a = 0.6f32;
            let ap = -a * hp + self.ap_x1 + a * self.ap_state;
            self.ap_x1 = hp;
            self.ap_state = ap;
            *ol += (crate::util::lane_sum(&al) + hp) * g;
            *or += (crate::util::lane_sum(&ar) + ap) * g;
        }
        for c in self.chunks.iter_mut() {
            for l in 0..LANES {
                c.re[l] = crate::util::flush(c.re[l]);
                c.im[l] = crate::util::flush(c.im[l]);
            }
        }
    }

    pub fn reset(&mut self) {
        for c in self.chunks.iter_mut() {
            c.re = ZERO_LANE;
            c.im = ZERO_LANE;
        }
        self.hp1.reset();
        self.hp2.reset();
    }

    pub fn mode_count(&self) -> usize {
        self.chunks.len() * LANES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classical_low_resonances_are_plausible() {
        let m = BodyModel::new(&BodyConfig::default(), 160);
        assert!(m.modes[0].freq > 80.0 && m.modes[0].freq < 125.0, "A0 = {}", m.modes[0].freq);
        let t1 = m.modes.iter().find(|x| x.freq > 150.0).unwrap().freq;
        assert!(t1 < 260.0, "T1 = {t1}");
        let peak = m.admittance.peak();
        assert!((peak - 0.30).abs() < 0.01);
    }

    #[test]
    fn all_kinds_build() {
        for k in BodyKind::ALL {
            let m = BodyModel::new(&BodyConfig::for_kind(k), 128);
            assert!(m.modes.len() <= 128 && !m.modes.is_empty());
            assert!(m.modes.iter().all(|x| x.freq.is_finite() && x.gain.is_finite()));
            let mut r = BodyResonator::new(&m, 48000.0, 0.7, 0.3);
            let mut x = vec![0f32; 256];
            x[0] = 1.0;
            let mut l = vec![0f32; 256];
            let mut rr = vec![0f32; 256];
            r.process(&x, &mut l, &mut rr);
            assert!(l.iter().chain(rr.iter()).all(|v| v.is_finite()));
        }
    }
}
