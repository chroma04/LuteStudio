//! Master-bus protection: a gentle look-ahead peak limiter with a soft-clip safety stage.

pub struct Limiter {
    sr: f32,
    ceiling: f32,
    release: f32,
    env: f32,
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    pos: usize,
    peak_hold: Vec<f32>,
    /// Gain reduction of the last processed block (linear, 1 = none).
    pub reduction: f32,
}

impl Limiter {
    pub fn new(sr: f64) -> Self {
        let la = ((0.0015 * sr) as usize).max(1);
        Self {
            sr: sr as f32,
            ceiling: 0.94,
            release: (-1.0 / (0.12 * sr as f32)).exp(),
            env: 0.0,
            delay_l: vec![0.0; la],
            delay_r: vec![0.0; la],
            pos: 0,
            peak_hold: vec![0.0; la],
            reduction: 1.0,
        }
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        self.ceiling = crate::util::db_to_gain(db.min(0.0));
    }

    pub fn latency(&self) -> usize {
        self.delay_l.len()
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let la = self.delay_l.len();
        let mut min_gain = 1.0f32;
        let _ = self.sr;
        for i in 0..l.len() {
            let peak = l[i].abs().max(r[i].abs());
            self.peak_hold[self.pos] = peak;
            // Peak over the look-ahead window.
            let mut wpk = 0.0f32;
            for &p in self.peak_hold.iter() {
                wpk = wpk.max(p);
            }
            if wpk > self.env {
                self.env = wpk;
            } else {
                self.env = wpk + (self.env - wpk) * self.release;
            }
            let g = if self.env > self.ceiling { self.ceiling / self.env } else { 1.0 };
            min_gain = min_gain.min(g);
            let dl = self.delay_l[self.pos];
            let dr = self.delay_r[self.pos];
            self.delay_l[self.pos] = l[i];
            self.delay_r[self.pos] = r[i];
            self.pos = (self.pos + 1) % la;
            l[i] = soft_clip(dl * g);
            r[i] = soft_clip(dr * g);
        }
        self.reduction = min_gain;
    }
}

#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a < 0.95 {
        x
    } else {
        let s = x.signum();
        let over = a - 0.95;
        s * (0.95 + 0.05 * (over / 0.05).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_peaks() {
        let mut lim = Limiter::new(48000.0);
        let mut l: Vec<f32> = (0..4800).map(|i| 3.0 * (i as f32 * 0.05).sin()).collect();
        let mut r = l.clone();
        lim.process(&mut l, &mut r);
        assert!(l.iter().all(|x| x.abs() <= 1.0));
    }
}
