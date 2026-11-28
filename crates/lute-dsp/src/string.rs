//! Modal model of a single vibrating string.
//!
//! Each string is a bank of complex one-pole resonators (one per transverse partial) in two
//! polarisations (perpendicular to the soundboard and parallel to it). Partial frequencies follow
//! the stiff-string law `f_k = k f0 sqrt(1 + B k^2)`, decay rates combine material losses with
//! energy drained into the body through the bridge admittance, and excitations are computed
//! analytically from the geometry of the pluck (position, contact width, release, angle).
//!
//! Because partials are explicit, the left-hand techniques are modelled directly:
//! * natural/artificial harmonics damp every partial without a node at the touch point,
//! * fretted slides step through the frets (or glide on fretless instruments),
//! * the pitch rises with amplitude (tension modulation) and relaxes as the note decays,
//! * replucking a sounding string first damps the old vibration under the finger.

use crate::body::AdmittanceTable;
use crate::events::{BendShape, Pluck, Technique, VibratoStyle};
use crate::filters::Biquad;
use crate::material::{StringPhysics, StringSpec};
use crate::util::{chunks_for, lane_sum, smoothstep, Lane, Rng, LANES, PI, TAU, ZERO_LANE};

/// Control-rate block size in samples. Events are applied and coefficients refreshed per block.
pub const CONTROL_BLOCK: usize = 32;
/// Number of low chunks (of `LANES` partials) that take part in sympathetic resonance.
pub const SYM_CHUNKS: usize = 3;

const POL_COUPLING: [f64; 2] = [1.0, 0.18];

#[derive(Clone, Copy)]
struct Chunk {
    re: Lane,
    im: Lane,
    cr: Lane,
    ci: Lane,
    g: Lane,
    sym: Lane,
}

const EMPTY_CHUNK: Chunk =
    Chunk { re: ZERO_LANE, im: ZERO_LANE, cr: ZERO_LANE, ci: ZERO_LANE, g: ZERO_LANE, sym: ZERO_LANE };

/// How the string's motion is turned into the instrument's output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutputMode {
    /// Transverse force on the bridge (acoustic instruments): feeds the body.
    Bridge,
    /// Magnetic pickups at the given distances from the bridge (metres) with weights.
    Pickup { points: [(f64, f64); 2] },
}

/// Static description of one physical string inside an instrument.
#[derive(Clone, Debug)]
pub struct StringSetup {
    pub spec: StringSpec,
    /// Pitch offset in semitones of each fret relative to the open string (index 0 = open).
    pub fret_semis: Vec<f64>,
    pub fretless: bool,
    pub detune_cents: f64,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct StringQuality {
    pub max_modes: usize,
    pub max_freq: f64,
}

/// Snapshot of a string's state for visualisation.
#[derive(Clone, Copy, Debug, Default)]
pub struct StringView {
    /// RMS slope of the string (dimensionless), a good loudness proxy.
    pub level: f32,
    /// Current stopping position in (fractional) frets.
    pub fret: f32,
    /// Current pitch offset from the open string in semitones (including bends).
    pub semis: f32,
}

pub struct ModalString {
    sr: f64,
    pub phys: StringPhysics,
    fret_semis: Vec<f64>,
    fretless: bool,
    detune: f64,
    n_modes: usize,
    chunks: usize,
    pols: [Vec<Chunk>; 2],
    kk: Vec<Lane>,
    freq: Vec<f64>,
    jit_f: Vec<f64>,
    jit_d: Vec<f64>,
    pol_split: f64,
    pol_out: [f32; 2],
    output: OutputMode,
    max_freq: f64,
    kappa: f64,

    // Left hand.
    finger: f64,
    slide_from: f64,
    slide_to: f64,
    slide_t: f64,
    slide_dur: f64,
    sliding: bool,
    stop_semis: f64,
    cents: f64,
    last_pos_m: f64,
    finger_speed: f64,

    // Modulators.
    bend: BendShape,
    bend_t: f32,
    bend_val: f64,
    vib_depth: f64,
    vib_rate: f64,
    vib_delay: f64,
    vib_t: f64,
    vib_phase: f64,
    vib_style: VibratoStyle,
    vib_val: f64,
    tmod_cents: f64,

    // Damping state.
    release: f64,
    release_target: f64,
    palm: f64,
    dead: f64,
    touch_pos: f64,
    touch_amt: f64,
    touch_timer: f64,

    // Cached coefficient key.
    key_semis: f64,
    key_damp: [f64; 5],
    coef_chunks: usize,
    active_chunks: usize,
    slope2: f64,
    idle: bool,

    // Sympathetic resonance.
    pub sym_amount: f64,

    // Noises.
    rng: Rng,
    attack_env: f32,
    attack_decay: f32,
    attack_bp: Biquad,
    squeak_env: f32,
    squeak_target: f32,
    squeak_bp1: Biquad,
    squeak_bp2: Biquad,
    squeak_event: Option<(f64, f64, f64)>,
    pub squeak_amount: f32,
    pub attack_amount: f32,
    pub buzz_amount: f32,
    buzz_hp: Biquad,
}

impl ModalString {
    pub fn new(setup: &StringSetup, sr: f64, quality: StringQuality, output: OutputMode) -> Self {
        let phys = setup.spec.physics();
        let max_freq = quality.max_freq.min(sr * 0.46);
        let n_modes = ((max_freq / phys.freq_hz).floor() as usize).clamp(4, quality.max_modes.max(4));
        let chunks = chunks_for(n_modes);
        let mut rng = Rng::new(setup.seed ^ 0x5717_1A6);
        let mut jit_f = vec![0.0; chunks * LANES];
        let mut jit_d = vec![1.0; chunks * LANES];
        let mut kk = vec![ZERO_LANE; chunks];
        for i in 0..chunks * LANES {
            let k = (i + 1) as f64;
            jit_f[i] = rng.gauss() as f64 * 1.2e-4 * (k / 8.0).sqrt().min(2.5);
            jit_d[i] = 1.0 + 0.12 * rng.bipolar_f64();
            kk[i / LANES][i % LANES] = (k * k) as f32;
        }
        let m = phys.material;
        let d = setup.spec.gauge_mm * 1e-3 * m.core_ratio;
        let ea = m.young * PI * d * d / 4.0;
        let kappa = ea / (8.0 * phys.tension_n) * m.tension_mod;
        let pol_out = match output {
            OutputMode::Bridge => [1.0, 0.22],
            OutputMode::Pickup { .. } => [1.0, 0.8],
        };
        let mut s = Self {
            sr,
            phys,
            fret_semis: if setup.fret_semis.is_empty() { vec![0.0] } else { setup.fret_semis.clone() },
            fretless: setup.fretless,
            detune: setup.detune_cents,
            n_modes,
            chunks,
            pols: [vec![EMPTY_CHUNK; chunks], vec![EMPTY_CHUNK; chunks]],
            kk,
            freq: vec![0.0; chunks * LANES],
            jit_f,
            jit_d,
            pol_split: 0.0006 + 0.0006 * rng.unit_f64(),
            pol_out,
            output,
            max_freq,
            kappa,
            finger: 0.0,
            slide_from: 0.0,
            slide_to: 0.0,
            slide_t: 0.0,
            slide_dur: 0.0,
            sliding: false,
            stop_semis: 0.0,
            cents: 0.0,
            last_pos_m: 0.0,
            finger_speed: 0.0,
            bend: BendShape::default(),
            bend_t: 0.0,
            bend_val: 0.0,
            vib_depth: 0.0,
            vib_rate: 5.5,
            vib_delay: 0.0,
            vib_t: 0.0,
            vib_phase: 0.0,
            vib_style: VibratoStyle::Axial,
            vib_val: 0.0,
            tmod_cents: 0.0,
            release: 0.0,
            release_target: 0.0,
            palm: 0.0,
            dead: 0.0,
            touch_pos: 0.5,
            touch_amt: 0.0,
            touch_timer: 0.0,
            key_semis: f64::NAN,
            key_damp: [0.0; 5],
            coef_chunks: 0,
            active_chunks: 0,
            slope2: 0.0,
            idle: true,
            sym_amount: 0.0,
            rng,
            attack_env: 0.0,
            attack_decay: 0.0,
            attack_bp: Biquad::bandpass(2000.0, 0.8, sr),
            squeak_env: 0.0,
            squeak_target: 0.0,
            squeak_bp1: Biquad::bandpass(1000.0, 5.0, sr),
            squeak_bp2: Biquad::bandpass(2000.0, 5.0, sr),
            squeak_event: None,
            squeak_amount: 1.0,
            attack_amount: 1.0,
            buzz_amount: 0.0,
            buzz_hp: Biquad::highpass(900.0, 0.7, sr),
        };
        s.coef_chunks = 0;
        s
    }

    pub fn mode_count(&self) -> usize {
        self.n_modes
    }

    pub fn active_modes(&self) -> usize {
        self.active_chunks * LANES
    }

    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Semitone offset of the stopping point for a (continuous) finger coordinate.
    fn stop_semis_for(&self, finger: f64) -> f64 {
        if finger <= 0.0 {
            return 0.0;
        }
        if self.fretless {
            return finger;
        }
        // Fretted: the string is stopped by the fret just under the finger -> stepped glissandi.
        let n = finger.round().clamp(0.0, (self.fret_semis.len() - 1) as f64) as usize;
        self.fret_semis[n]
    }

    /// Exact (unquantised) semitone offset for a fractional finger coordinate.
    fn continuous_semis(&self, finger: f64) -> f64 {
        if self.fretless || finger <= 0.0 {
            return finger.max(0.0);
        }
        let max = (self.fret_semis.len() - 1) as f64;
        let f = finger.clamp(0.0, max);
        let i = f.floor() as usize;
        let t = f - i as f64;
        if i + 1 < self.fret_semis.len() {
            self.fret_semis[i] * (1.0 - t) + self.fret_semis[i + 1] * t
        } else {
            self.fret_semis[i]
        }
    }

    #[inline]
    fn lambda(&self) -> f64 {
        2f64.powf(-self.stop_semis / 12.0)
    }

    fn pitch_semis(&self) -> f64 {
        self.stop_semis + self.bend_val + self.vib_val + (self.tmod_cents + self.cents + self.detune) / 100.0
    }

    fn damp_key(&self) -> [f64; 5] {
        [self.release, self.palm, self.dead, self.touch_amt, self.touch_pos]
    }

    /// Recompute resonator coefficients for the first `upto` chunks.
    fn update_coefs(&mut self, adm: &AdmittanceTable, upto: usize) {
        let upto = upto.min(self.chunks);
        let lam = self.lambda();
        let lv = self.phys.length_m * lam;
        let f0 = self.phys.freq_hz * 2f64.powf(self.pitch_semis() / 12.0);
        let b = self.phys.inharm_b / (lam * lam);
        let m = self.phys.material;
        let fretted_extra = if self.stop_semis > 0.01 { 0.35 } else { 0.0 };
        let bridge_base = 2.0 * f0 * self.phys.z0;
        let sr = self.sr;
        let inv_sr = 1.0 / sr;
        let t = self.phys.tension_n;
        let (rel, palm, dead, touch, tpos) = (self.release, self.palm, self.dead, self.touch_amt, self.touch_pos);
        let sym_scale = self.sym_amount * 0.15 / (PI * sr);
        for i in 0..upto * LANES {
            let k = (i + 1) as f64;
            let c = i / LANES;
            let l = i % LANES;
            let fk = k * f0 * (1.0 + b * k * k).sqrt() * (1.0 + self.jit_f[i]);
            self.freq[i] = fk;
            if i >= self.n_modes || fk >= self.max_freq {
                for p in 0..2 {
                    let ch = &mut self.pols[p][c];
                    ch.cr[l] = 0.0;
                    ch.ci[l] = 0.0;
                    ch.g[l] = 0.0;
                    ch.sym[l] = 0.0;
                    ch.re[l] = 0.0;
                    ch.im[l] = 0.0;
                }
                continue;
            }
            let fk_k = fk * 1e-3;
            let mut sigma = (m.b1 + m.b2 * fk + m.b3 * fk * fk) * self.jit_d[i] + fretted_extra;
            sigma += rel * (30.0 + 15.0 * fk_k);
            sigma += palm * (5.0 + 30.0 * fk_k);
            sigma += dead * (160.0 + 60.0 * fk_k);
            if touch > 0.0 {
                let s = (k * PI * tpos).sin();
                sigma += touch * 1500.0 * s * s;
            }
            let rey = adm.re_y(fk);
            let gain = match self.output {
                OutputMode::Bridge => t * k * PI / lv,
                OutputMode::Pickup { points } => {
                    let mut g = 0.0;
                    for (x, w) in points {
                        if w != 0.0 {
                            g += w * (k * PI * (x / lv).min(1.0)).sin();
                        }
                    }
                    g * TAU * fk * t / (self.phys.length_m * self.phys.freq_hz * 2.0 * TAU)
                }
            };
            let sym = if c < SYM_CHUNKS { sym_scale * rey / k } else { 0.0 };
            for p in 0..2 {
                let fp = if p == 0 { fk } else { fk * (1.0 + self.pol_split) };
                let s = sigma + POL_COUPLING[p] * bridge_base * rey;
                let x = s * inv_sr;
                let r = (1.0 - x + x * x * 0.5 - x * x * x / 6.0).clamp(0.0, 0.999_999_9);
                let w = TAU * fp * inv_sr;
                let (sn, cs) = w.sin_cos();
                let ch = &mut self.pols[p][c];
                ch.cr[l] = (r * cs) as f32;
                ch.ci[l] = (r * sn) as f32;
                ch.g[l] = (gain * self.pol_out[p] as f64) as f32;
                ch.sym[l] = (sym * POL_COUPLING[p]) as f32;
            }
        }
        self.key_semis = self.pitch_semis();
        self.key_damp = self.damp_key();
        self.coef_chunks = self.coef_chunks.max(upto);
    }

    fn scale_state(&mut self, s: f32) {
        for p in 0..2 {
            for c in self.pols[p].iter_mut() {
                for l in 0..LANES {
                    c.re[l] *= s;
                    c.im[l] *= s;
                }
            }
        }
    }

    fn reset_modulators(&mut self) {
        self.bend = BendShape::default();
        self.bend_t = 0.0;
        self.bend_val = 0.0;
        self.vib_depth = 0.0;
        self.vib_val = 0.0;
        self.vib_t = 0.0;
    }

    fn snap_finger(&mut self, fret: f64, cents: f64) {
        self.finger = fret.max(0.0);
        self.sliding = false;
        self.stop_semis = self.stop_semis_for(self.finger);
        self.cents = cents;
        self.last_pos_m = self.phys.length_m * (1.0 - 2f64.powf(-self.continuous_semis(self.finger) / 12.0));
    }

    fn activate(&mut self, adm: &AdmittanceTable) {
        self.idle = false;
        self.active_chunks = self.chunks;
        self.coef_chunks = 0;
        self.update_coefs(adm, self.chunks);
    }

    /// Add a displacement-shaped excitation (a pluck released from rest).
    #[allow(clippy::too_many_arguments)]
    fn excite_displacement(
        &mut self,
        beta: f64,
        h: f64,
        width_m: f64,
        cutoff: f64,
        angle: f64,
        harmonic: Option<f64>,
        extra_lp: f64,
        phase_jitter: f64,
    ) {
        let lv = self.phys.length_m * self.lambda();
        let beta = beta.clamp(0.012, 0.988);
        let wn = width_m / lv;
        let (sv, cv) = angle.sin_cos();
        let denom = PI * PI * beta * (1.0 - beta);
        for i in 0..self.n_modes {
            let fk = self.freq[i];
            if fk <= 0.0 || fk >= self.max_freq {
                continue;
            }
            let k = (i + 1) as f64;
            let mut a = 2.0 * h * (k * PI * beta).sin() / (k * k * denom);
            let wx = k * PI * wn * 0.5;
            a *= (-0.5 * wx * wx).exp();
            a /= (1.0 + (fk / cutoff).powi(4)).sqrt();
            if extra_lp > 0.0 {
                a /= 1.0 + extra_lp * (fk / 800.0).powi(2);
            }
            if let Some(tp) = harmonic {
                let s = (k * PI * tp).sin();
                a *= 1.0 - 0.92 * s * s;
            }
            let j = phase_jitter * (k / 12.0).min(1.0);
            let ph0 = j * self.rng.bipolar_f64();
            let ph1 = j * self.rng.bipolar_f64();
            let c = i / LANES;
            let l = i % LANES;
            let (s0, c0) = ph0.sin_cos();
            let (s1, c1) = ph1.sin_cos();
            let a0 = a * cv;
            let a1 = a * sv;
            self.pols[0][c].re[l] += (a0 * c0) as f32;
            self.pols[0][c].im[l] += (a0 * s0) as f32;
            self.pols[1][c].re[l] += (a1 * c1) as f32;
            self.pols[1][c].im[l] += (a1 * s1) as f32;
        }
    }

    /// Add a velocity-shaped excitation (the string is struck).
    fn excite_velocity(&mut self, beta: f64, amp: f64, width_m: f64, cutoff: f64, angle: f64) {
        let lv = self.phys.length_m * self.lambda();
        let wn = width_m / lv;
        let (sv, cv) = angle.sin_cos();
        for i in 0..self.n_modes {
            let fk = self.freq[i];
            if fk <= 0.0 || fk >= self.max_freq {
                continue;
            }
            let k = (i + 1) as f64;
            let wx = k * PI * wn * 0.5;
            let a = amp * 2.0 * (k * PI * beta).sin() / (k * PI) * (-0.5 * wx * wx).exp()
                / (1.0 + (fk / cutoff).powi(2));
            let c = i / LANES;
            let l = i % LANES;
            self.pols[0][c].im[l] -= (a * cv) as f32;
            self.pols[1][c].im[l] -= (a * sv) as f32;
        }
    }

    fn start_attack_noise(&mut self, center: f64, decay_s: f64, level: f32) {
        self.attack_env = level * self.attack_amount;
        self.attack_decay = (-1.0 / (decay_s * self.sr)).exp() as f32;
        self.attack_bp = Biquad::bandpass(center, 0.9, self.sr);
    }

    pub fn pluck(&mut self, p: &Pluck, adm: &AdmittanceTable) {
        let c = p.technique.contact();
        let residual = if p.dead { 0.05 } else { c.residual };
        self.scale_state(residual);
        self.reset_modulators();
        self.release = 0.0;
        self.release_target = 0.0;
        self.dead = if p.dead { 1.0 } else { 0.0 };
        self.palm = p.palm_mute.clamp(0.0, 1.0) as f64;
        self.snap_finger(p.fret as f64, p.cents as f64);
        if let Some(h) = p.harmonic {
            self.touch_pos = h.clamp(0.01, 0.99) as f64;
            self.touch_amt = 1.0;
            self.touch_timer = if p.technique == Technique::Pick { 0.018 } else { 0.035 };
        } else {
            self.touch_amt = 0.0;
        }
        self.activate(adm);

        let lv = self.phys.length_m * self.lambda();
        let vel = p.velocity.clamp(0.0, 1.0) as f64;
        let beta = p.position as f64 * self.phys.length_m / lv;
        let h = 0.0034 * vel.powf(1.35) + 0.00006;
        let cutoff = c.cutoff_hz * (0.15 + 1.6 * vel).powf(1.6) * 2f64.powf(p.brightness as f64);
        let mut amp = h;
        if p.dead {
            amp *= 0.5;
        }
        let harmonic = p.harmonic.map(|x| x as f64);
        self.excite_displacement(beta, amp, c.width_m, cutoff, p.angle as f64, harmonic, self.palm * 3.0, 0.12);
        let nl = c.noise_level * (vel as f32).powf(1.2) * 0.05 * if p.dead { 2.0 } else { 1.0 };
        self.start_attack_noise(c.noise_hz * (0.7 + 0.6 * vel), c.noise_decay_s, nl);
    }

    pub fn hammer_on(&mut self, fret: f32, cents: f32, strength: f32, adm: &AdmittanceTable) {
        self.scale_state(0.85);
        self.reset_modulators();
        self.release = 0.0;
        self.release_target = 0.0;
        self.dead = 0.0;
        self.touch_amt = 0.0;
        self.snap_finger(fret as f64, cents as f64);
        self.activate(adm);
        let lv = self.phys.length_m * self.lambda();
        let s = strength.clamp(0.0, 1.5) as f64;
        let beta = 1.0 - (0.008 / lv).min(0.2);
        self.excite_velocity(beta, 0.0011 * s.powf(1.2), 0.010, 2500.0 * (0.6 + s), 0.2);
        self.start_attack_noise(450.0, 0.0025, 0.012 * s as f32);
    }

    pub fn pull_off(&mut self, fret: f32, cents: f32, strength: f32, adm: &AdmittanceTable) {
        let old_lv = self.phys.length_m * self.lambda();
        self.scale_state(0.8);
        self.reset_modulators();
        self.release = 0.0;
        self.release_target = 0.0;
        self.dead = 0.0;
        self.touch_amt = 0.0;
        self.snap_finger(fret as f64, cents as f64);
        self.activate(adm);
        let lv = self.phys.length_m * self.lambda();
        let s = strength.clamp(0.0, 1.5) as f64;
        let beta = old_lv / lv;
        self.excite_displacement(beta.min(0.97), 0.0016 * s, 0.008, 1800.0 * (0.6 + s), 1.15, None, 0.0, 0.2);
        self.start_attack_noise(700.0, 0.002, 0.01 * s as f32);
    }

    pub fn slide(&mut self, fret: f32, cents: f32, time: f32) {
        self.slide_from = self.finger;
        self.slide_to = (fret as f64).max(0.0);
        self.slide_t = 0.0;
        self.slide_dur = (time as f64).max(0.004);
        self.sliding = true;
        self.cents = cents as f64;
        self.release = 0.0;
        self.release_target = 0.0;
    }

    pub fn set_fret(&mut self, fret: f32, cents: f32) {
        self.snap_finger(fret as f64, cents as f64);
    }

    pub fn bend(&mut self, shape: BendShape) {
        self.bend = shape;
        self.bend_t = 0.0;
    }

    pub fn vibrato(&mut self, depth_cents: f32, rate_hz: f32, delay_s: f32, style: VibratoStyle) {
        self.vib_depth = depth_cents.max(0.0) as f64;
        self.vib_rate = rate_hz.clamp(0.5, 15.0) as f64;
        self.vib_delay = delay_s.max(0.0) as f64;
        self.vib_style = style;
        self.vib_t = 0.0;
    }

    pub fn release(&mut self, damp: f32) {
        let d = damp.clamp(0.0, 4.0) as f64;
        if d <= 0.001 {
            return;
        }
        self.release_target = self.release_target.max(d);
        self.vib_depth = 0.0;
    }

    pub fn palm_mute(&mut self, amount: f32) {
        self.palm = amount.clamp(0.0, 1.0) as f64;
    }

    pub fn squeak(&mut self, intensity: f32, time: f32) {
        if self.phys.material.squeak > 0.0 {
            self.squeak_event = Some((0.0, (time as f64).max(0.02), intensity.clamp(0.0, 2.0) as f64));
        }
    }

    pub fn all_off(&mut self) {
        self.release_target = self.release_target.max(1.5);
        self.vib_depth = 0.0;
        self.sliding = false;
    }

    pub fn reset(&mut self) {
        for p in 0..2 {
            for c in self.pols[p].iter_mut() {
                c.re = ZERO_LANE;
                c.im = ZERO_LANE;
            }
        }
        self.reset_modulators();
        self.release = 0.0;
        self.release_target = 0.0;
        self.palm = 0.0;
        self.dead = 0.0;
        self.touch_amt = 0.0;
        self.finger = 0.0;
        self.stop_semis = 0.0;
        self.sliding = false;
        self.tmod_cents = 0.0;
        self.attack_env = 0.0;
        self.squeak_env = 0.0;
        self.squeak_event = None;
        self.idle = true;
        self.active_chunks = 0;
        self.slope2 = 0.0;
        self.key_semis = f64::NAN;
    }

    /// Advance modulators by one control block and refresh coefficients when needed.
    pub fn control(&mut self, adm: &AdmittanceTable, dt: f64) {
        // Finger movement.
        if self.sliding {
            self.slide_t += dt;
            let x = smoothstep(self.slide_t / self.slide_dur);
            self.finger = self.slide_from + (self.slide_to - self.slide_from) * x;
            if self.slide_t >= self.slide_dur {
                self.finger = self.slide_to;
                self.sliding = false;
            }
        }
        let target = self.stop_semis_for(self.finger);
        if (target - self.stop_semis).abs() > 1e-9 {
            // The string rolls over the fret crown in a couple of milliseconds.
            let a = 1.0 - (-dt / 0.0025).exp();
            self.stop_semis += (target - self.stop_semis) * a;
            if (target - self.stop_semis).abs() < 1e-4 {
                self.stop_semis = target;
            }
        }
        let pos_m = self.phys.length_m * (1.0 - 2f64.powf(-self.continuous_semis(self.finger) / 12.0));
        let inst_speed = (pos_m - self.last_pos_m).abs() / dt;
        self.last_pos_m = pos_m;
        self.finger_speed += (inst_speed - self.finger_speed) * (1.0 - (-dt / 0.01).exp());

        // Bend and vibrato.
        if self.bend.len > 0 {
            self.bend_t += dt as f32;
            self.bend_val = self.bend.value_at(self.bend_t) as f64;
        }
        if self.vib_depth > 0.0 {
            self.vib_t += dt;
            let env = smoothstep((self.vib_t - self.vib_delay) / 0.3);
            let wobble = 1.0 + 0.05 * (self.vib_t * 0.73 * TAU).sin();
            self.vib_phase = (self.vib_phase + TAU * self.vib_rate * wobble * dt) % TAU;
            let d = self.vib_depth / 100.0 * env;
            self.vib_val = match self.vib_style {
                VibratoStyle::Axial => d * self.vib_phase.sin(),
                VibratoStyle::Lateral => d * (0.5 - 0.5 * self.vib_phase.cos()),
            };
        } else if self.vib_val != 0.0 {
            self.vib_val *= (-dt / 0.03).exp();
            if self.vib_val.abs() < 1e-5 {
                self.vib_val = 0.0;
            }
        }

        // Harmonic touch: the finger leaves the string shortly after the pluck.
        if self.touch_amt > 0.0 {
            self.touch_timer -= dt;
            if self.touch_timer <= 0.0 {
                self.touch_amt *= (-dt / 0.004).exp();
                if self.touch_amt < 0.01 {
                    self.touch_amt = 0.0;
                }
            }
        }
        // Damping ramps in quickly but not instantly (avoids clicks).
        self.release += (self.release_target - self.release) * (1.0 - (-dt / 0.006).exp());

        // Energy and the active partial range.
        let mut s2 = 0.0f64;
        let mut last_active = 0usize;
        for c in 0..self.active_chunks.min(self.chunks) {
            let mut acc = ZERO_LANE;
            let mut mx = 0f32;
            for p in 0..2 {
                let ch = &self.pols[p][c];
                for l in 0..LANES {
                    let e = ch.re[l] * ch.re[l] + ch.im[l] * ch.im[l];
                    acc[l] += e * self.kk[c][l];
                    mx = mx.max(e);
                }
            }
            s2 += lane_sum(&acc) as f64;
            if mx > 1e-17 {
                last_active = c + 1;
            }
        }
        self.slope2 = s2;
        let lv = self.phys.length_m * self.lambda();
        let strain2 = s2 * (PI / lv).powi(2);
        let dfrac = self.kappa * strain2;
        let tm_target = (1200.0 * (1.0 + dfrac).log2()).min(60.0);
        self.tmod_cents += (tm_target - self.tmod_cents) * (1.0 - (-dt / 0.004).exp());

        let noisy = self.attack_env > 1e-6 || self.squeak_env > 1e-6 || self.squeak_event.is_some();
        if self.idle && strain2 > 1e-12 {
            // Woken up by sympathetic resonance.
            self.idle = false;
        } else if !self.idle && strain2 < 1e-15 && !noisy {
            // Fully decayed: the string is free again.
            self.idle = true;
            for p in 0..2 {
                for c in self.pols[p].iter_mut() {
                    c.re = ZERO_LANE;
                    c.im = ZERO_LANE;
                }
            }
            self.release = 0.0;
            self.release_target = 0.0;
            self.dead = 0.0;
            self.palm = 0.0;
            self.tmod_cents = 0.0;
            self.vib_val = 0.0;
            self.bend_val = 0.0;
            self.bend.len = 0;
            if !self.sliding {
                self.snap_finger(0.0, 0.0);
            }
        }
        let sym_floor = if self.sym_amount > 0.0 { SYM_CHUNKS.min(self.chunks) } else { 0 };
        self.active_chunks = if self.idle { sym_floor } else { last_active.max(sym_floor).max(1) };

        // Squeaks: speed of the fretting finger along a wound string.
        let mut speed = if self.sliding { self.finger_speed } else { self.finger_speed * 0.3 };
        if let Some((t, dur, inten)) = self.squeak_event {
            let t2 = t + dt;
            let x = (t2 / dur).min(1.0);
            speed = speed.max(inten * 0.8 * (PI * x).sin());
            self.squeak_event = if t2 >= dur { None } else { Some((t2, dur, inten)) };
        }
        let m = self.phys.material;
        if m.squeak > 0.0 && m.winding_pitch > 0.0 && speed > 0.01 && self.squeak_amount > 0.0 {
            let f = (speed / m.winding_pitch).clamp(150.0, 9000.0);
            self.squeak_bp1.set_from(&Biquad::bandpass(f, 6.0, self.sr));
            self.squeak_bp2.set_from(&Biquad::bandpass((2.0 * f).min(self.sr * 0.45), 6.0, self.sr));
            self.squeak_target = (self.squeak_amount as f64 * m.squeak * 0.05 * (speed / 0.5).powf(0.8)) as f32;
        } else {
            self.squeak_target = 0.0;
        }

        // Refresh resonator coefficients when the pitch or damping moved.
        let need = self.active_chunks.max(if self.idle { 0 } else { 1 });
        if need > 0 {
            let dk = self.damp_key();
            let damp_changed = dk.iter().zip(self.key_damp.iter()).any(|(a, b)| (a - b).abs() > 1e-3 * (1.0 + b.abs()));
            let pitch_changed = !((self.pitch_semis() - self.key_semis).abs() < 4e-4);
            if pitch_changed || damp_changed || need > self.coef_chunks {
                self.coef_chunks = 0;
                self.update_coefs(adm, need);
            }
        }
    }

    /// Render one block (at most `CONTROL_BLOCK` samples), adding the string's output to `out`.
    /// `sym_in` is the bridge force produced by the *other* strings during the previous block.
    pub fn render(&mut self, out: &mut [f32], sym_in: &[f32]) {
        let n = out.len().min(CONTROL_BLOCK);
        let mut bv = [0f32; CONTROL_BLOCK];
        let mut bh = [0f32; CONTROL_BLOCK];
        let ac = self.active_chunks.min(self.chunks);
        if ac > 0 {
            let use_sym = self.sym_amount > 0.0 && sym_in.len() >= n;
            for p in 0..2 {
                let buf = if p == 0 { &mut bv } else { &mut bh };
                let chunks = &mut self.pols[p][..ac];
                if use_sym {
                    render_chunks_sym(chunks, &mut buf[..n], &sym_in[..n]);
                } else {
                    render_chunks(chunks, &mut buf[..n]);
                }
            }
        }
        let buzz = self.buzz_amount;
        let thr = 0.5 * (1.6 - buzz.min(1.0));
        for i in 0..n {
            let v = bv[i];
            let mut y = v + bh[i];
            if buzz > 0.0 {
                let e = v.abs() - thr;
                let b = if e > 0.0 { e * v.signum() } else { 0.0 };
                y += self.buzz_hp.process(b) * buzz * 0.8;
            }
            if self.attack_env > 1e-7 {
                let nz = self.rng.bipolar() * self.attack_env;
                self.attack_env *= self.attack_decay;
                y += self.attack_bp.process(nz) * 3.0;
            }
            if self.squeak_target > 0.0 || self.squeak_env > 1e-7 {
                self.squeak_env += (self.squeak_target - self.squeak_env) * 0.004;
                let nz = self.rng.bipolar() * self.squeak_env;
                y += (self.squeak_bp1.process(nz) + 0.5 * self.squeak_bp2.process(nz)) * 4.0;
            }
            out[i] += y;
        }
        // Denormal protection.
        for p in 0..2 {
            for c in self.pols[p][..ac].iter_mut() {
                for l in 0..LANES {
                    if c.re[l].abs() < 1e-18 {
                        c.re[l] = 0.0;
                    }
                    if c.im[l].abs() < 1e-18 {
                        c.im[l] = 0.0;
                    }
                }
            }
        }
    }

    pub fn view(&self) -> StringView {
        let lv = self.phys.length_m * self.lambda();
        let slope = (PI / lv) * (self.slope2 * 0.5).sqrt();
        StringView {
            level: slope as f32,
            fret: if self.fretless { self.finger as f32 } else { self.finger as f32 },
            semis: self.pitch_semis() as f32,
        }
    }

    /// Current fundamental frequency in Hz (including modulations).
    pub fn current_f0(&self) -> f64 {
        self.phys.freq_hz * 2f64.powf(self.pitch_semis() / 12.0)
    }
}

#[inline]
fn render_chunks(chunks: &mut [Chunk], out: &mut [f32]) {
    for o in out.iter_mut() {
        let mut acc = ZERO_LANE;
        for c in chunks.iter_mut() {
            for l in 0..LANES {
                let r = c.re[l];
                let i = c.im[l];
                let nr = r * c.cr[l] - i * c.ci[l];
                let ni = r * c.ci[l] + i * c.cr[l];
                c.re[l] = nr;
                c.im[l] = ni;
                acc[l] += nr * c.g[l];
            }
        }
        *o += lane_sum(&acc);
    }
}

#[inline]
fn render_chunks_sym(chunks: &mut [Chunk], out: &mut [f32], sym_in: &[f32]) {
    let nsym = chunks.len().min(SYM_CHUNKS);
    for (o, x) in out.iter_mut().zip(sym_in.iter()) {
        let x = x.clamp(-20.0, 20.0);
        let mut acc = ZERO_LANE;
        for (ci, c) in chunks.iter_mut().enumerate() {
            if ci < nsym {
                for l in 0..LANES {
                    let r = c.re[l];
                    let i = c.im[l];
                    let nr = r * c.cr[l] - i * c.ci[l] + x * c.sym[l];
                    let ni = r * c.ci[l] + i * c.cr[l];
                    c.re[l] = nr;
                    c.im[l] = ni;
                    acc[l] += nr * c.g[l];
                }
            } else {
                for l in 0..LANES {
                    let r = c.re[l];
                    let i = c.im[l];
                    let nr = r * c.cr[l] - i * c.ci[l];
                    let ni = r * c.ci[l] + i * c.cr[l];
                    c.re[l] = nr;
                    c.im[l] = ni;
                    acc[l] += nr * c.g[l];
                }
            }
        }
        *o += lane_sum(&acc);
    }
}
