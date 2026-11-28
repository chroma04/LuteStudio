//! Basic IIR building blocks.

use crate::util::TAU;

/// Transposed direct-form II biquad.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self::identity()
    }
}

impl Biquad {
    pub fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    fn from_coefs(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0: (b0 / a0) as f32,
            b1: (b1 / a0) as f32,
            b2: (b2 / a0) as f32,
            a1: (a1 / a0) as f32,
            a2: (a2 / a0) as f32,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Replace coefficients while keeping the filter state (for smooth modulation).
    pub fn set_from(&mut self, other: &Biquad) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }

    fn w(freq: f64, sr: f64) -> f64 {
        TAU * (freq.clamp(1.0, sr * 0.49)) / sr
    }

    pub fn lowpass(freq: f64, q: f64, sr: f64) -> Self {
        let w = Self::w(freq, sr);
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        Self::from_coefs((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    pub fn highpass(freq: f64, q: f64, sr: f64) -> Self {
        let w = Self::w(freq, sr);
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        Self::from_coefs((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// Constant 0 dB peak gain band-pass.
    pub fn bandpass(freq: f64, q: f64, sr: f64) -> Self {
        let w = Self::w(freq, sr);
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        Self::from_coefs(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    pub fn peaking(freq: f64, q: f64, gain_db: f64, sr: f64) -> Self {
        let w = Self::w(freq, sr);
        let (s, c) = w.sin_cos();
        let a = 10f64.powf(gain_db / 40.0);
        let alpha = s / (2.0 * q);
        Self::from_coefs(1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a)
    }

    pub fn low_shelf(freq: f64, gain_db: f64, sr: f64) -> Self {
        let w = Self::w(freq, sr);
        let (s, c) = w.sin_cos();
        let a = 10f64.powf(gain_db / 40.0);
        let alpha = s / 2.0 * (2.0f64).sqrt();
        let sa = 2.0 * a.sqrt() * alpha;
        Self::from_coefs(
            a * ((a + 1.0) - (a - 1.0) * c + sa),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - sa),
            (a + 1.0) + (a - 1.0) * c + sa,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - sa,
        )
    }

    pub fn high_shelf(freq: f64, gain_db: f64, sr: f64) -> Self {
        let w = Self::w(freq, sr);
        let (s, c) = w.sin_cos();
        let a = 10f64.powf(gain_db / 40.0);
        let alpha = s / 2.0 * (2.0f64).sqrt();
        let sa = 2.0 * a.sqrt() * alpha;
        Self::from_coefs(
            a * ((a + 1.0) + (a - 1.0) * c + sa),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - sa),
            (a + 1.0) - (a - 1.0) * c + sa,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - sa,
        )
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Magnitude response at `freq` (used by UI plots).
    pub fn magnitude(&self, freq: f64, sr: f64) -> f64 {
        let w = TAU * freq / sr;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let nr = self.b0 as f64 + self.b1 as f64 * c1 + self.b2 as f64 * c2;
        let ni = -(self.b1 as f64 * s1 + self.b2 as f64 * s2);
        let dr = 1.0 + self.a1 as f64 * c1 + self.a2 as f64 * c2;
        let di = -(self.a1 as f64 * s1 + self.a2 as f64 * s2);
        ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
    }
}

/// One-pole low-pass, `y += a (x - y)`.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    a: f32,
    pub y: f32,
}

impl OnePole {
    pub fn new(cutoff: f64, sr: f64) -> Self {
        let mut f = Self::default();
        f.set_cutoff(cutoff, sr);
        f
    }

    pub fn set_cutoff(&mut self, cutoff: f64, sr: f64) {
        self.a = (1.0 - (-TAU * cutoff.clamp(0.1, sr * 0.49) / sr).exp()) as f32;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

/// DC-blocking high-pass (one zero at DC, one pole close to it).
#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    pub fn new(cutoff: f64, sr: f64) -> Self {
        Self { r: (1.0 - TAU * cutoff / sr).clamp(0.9, 0.99999) as f32, x1: 0.0, y1: 0.0 }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowpass_passes_dc_blocks_nyquist() {
        let f = Biquad::lowpass(1000.0, 0.707, 48000.0);
        assert!((f.magnitude(1.0, 48000.0) - 1.0).abs() < 1e-3);
        assert!(f.magnitude(23000.0, 48000.0) < 0.01);
    }

    #[test]
    fn peaking_gain() {
        let f = Biquad::peaking(1000.0, 1.0, 6.0, 48000.0);
        let g = 20.0 * f.magnitude(1000.0, 48000.0).log10();
        assert!((g - 6.0).abs() < 0.05);
    }
}
