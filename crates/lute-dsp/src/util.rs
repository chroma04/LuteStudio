//! Small numeric helpers shared by the DSP modules.

pub const PI: f64 = std::f64::consts::PI;
pub const TAU: f64 = std::f64::consts::TAU;

/// Convert a (possibly fractional) MIDI note number into Hz for the given A4 reference.
#[inline]
pub fn midi_to_hz(midi: f64, a4: f64) -> f64 {
    a4 * 2f64.powf((midi - 69.0) / 12.0)
}

/// Convert a frequency to a fractional MIDI note number.
#[inline]
pub fn hz_to_midi(hz: f64, a4: f64) -> f64 {
    69.0 + 12.0 * (hz / a4).log2()
}

#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub fn gain_to_db(g: f32) -> f32 {
    20.0 * g.max(1e-9).log10()
}

#[inline]
pub fn cents_to_ratio(cents: f64) -> f64 {
    2f64.powf(cents / 1200.0)
}

#[inline]
pub fn semis_to_ratio(semis: f64) -> f64 {
    2f64.powf(semis / 12.0)
}

/// Smooth cubic ease used for glides (0..1 -> 0..1).
#[inline]
pub fn smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Stateless 64-bit hash (SplitMix64 finaliser). Used for deterministic per-note "randomness",
/// so that humanisation and wood irregularities are reproducible across renders.
#[inline]
pub fn hash64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Hash to a float in [-1, 1).
#[inline]
pub fn hash_bipolar(x: u64) -> f64 {
    (hash64(x) >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
}

/// Hash to a float in [0, 1).
#[inline]
pub fn hash_unit(x: u64) -> f64 {
    (hash64(x) >> 11) as f64 / (1u64 << 53) as f64
}

/// Tiny, fast, deterministic PRNG (xorshift64*). Real-time safe.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: hash64(seed) | 1 }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in [0, 1).
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in [-1, 1).
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    #[inline]
    pub fn unit_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    #[inline]
    pub fn bipolar_f64(&mut self) -> f64 {
        self.unit_f64() * 2.0 - 1.0
    }

    /// Approximately Gaussian (Irwin–Hall with 4 samples), unit variance.
    #[inline]
    pub fn gauss(&mut self) -> f32 {
        let s = self.unit() + self.unit() + self.unit() + self.unit();
        (s - 2.0) * 1.732_050_8
    }
}

/// One-pole parameter smoother (per-sample or per-block, depending on how `coef` is set).
#[derive(Clone, Copy, Debug)]
pub struct Smoothed {
    pub value: f32,
    pub target: f32,
    coef: f32,
}

impl Smoothed {
    pub fn new(value: f32) -> Self {
        Self { value, target: value, coef: 0.0 }
    }

    /// Configure the smoothing time constant (seconds) for a given update rate (Hz).
    pub fn with_time(mut self, seconds: f32, rate: f32) -> Self {
        self.set_time(seconds, rate);
        self
    }

    pub fn set_time(&mut self, seconds: f32, rate: f32) {
        self.coef = if seconds <= 0.0 { 0.0 } else { (-1.0 / (seconds * rate)).exp() };
    }

    #[inline]
    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
    }

    #[inline]
    pub fn step(&mut self) -> f32 {
        self.value = self.target + (self.value - self.target) * self.coef;
        self.value
    }
}

/// Number of SIMD-friendly lanes used by the modal banks.
pub const LANES: usize = 8;
pub type Lane = [f32; LANES];
pub const ZERO_LANE: Lane = [0.0; LANES];

#[inline]
pub fn chunks_for(n: usize) -> usize {
    n.div_ceil(LANES)
}

#[inline]
pub fn lane_sum(l: &Lane) -> f32 {
    ((l[0] + l[4]) + (l[1] + l[5])) + ((l[2] + l[6]) + (l[3] + l[7]))
}

#[inline]
pub fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        x.sin() / x
    }
}

/// Flush values that are too small to matter (avoids denormal slowdowns).
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_roundtrip() {
        assert!((midi_to_hz(69.0, 440.0) - 440.0).abs() < 1e-9);
        assert!((hz_to_midi(midi_to_hz(40.3, 415.0), 415.0) - 40.3).abs() < 1e-9);
    }

    #[test]
    fn rng_ranges() {
        let mut r = Rng::new(7);
        for _ in 0..10_000 {
            let u = r.unit();
            assert!((0.0..1.0).contains(&u));
            let b = r.bipolar();
            assert!((-1.0..1.0).contains(&b));
        }
    }
}
