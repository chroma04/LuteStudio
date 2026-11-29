//! Pitch names and historical temperaments.

use serde::{Deserialize, Serialize};

pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
pub const NOTE_NAMES_ASCII: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];

/// "E4", "B♭3", ... for a (possibly fractional) MIDI note number.
pub fn pitch_name(midi: f32) -> String {
    let m = midi.round() as i32;
    let pc = m.rem_euclid(12) as usize;
    let oct = m.div_euclid(12) - 1;
    let dev = ((midi - m as f32) * 100.0).round() as i32;
    if dev == 0 {
        format!("{}{}", NOTE_NAMES[pc], oct)
    } else {
        format!("{}{}{:+}¢", NOTE_NAMES[pc], oct, dev)
    }
}

pub fn pitch_class_name(pc: u8) -> &'static str {
    NOTE_NAMES[(pc % 12) as usize]
}

/// Parse "E4", "Bb3", "F#2", "c5".
pub fn parse_pitch(s: &str) -> Option<f32> {
    let s = s.trim();
    let mut chars = s.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let base = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let (acc, num) = if let Some(r) = rest.strip_prefix('#').or_else(|| rest.strip_prefix('♯')) {
        (1, r)
    } else if let Some(r) = rest.strip_prefix('b').or_else(|| rest.strip_prefix('♭')) {
        (-1, r)
    } else {
        (0, rest.as_str())
    };
    let oct: i32 = num.parse().ok()?;
    Some(((oct + 1) * 12 + base + acc) as f32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Temperament {
    #[default]
    Equal,
    QuarterCommaMeantone,
    SixthCommaMeantone,
    Pythagorean,
    WerckmeisterIII,
    Vallotti,
    Just,
}

impl Temperament {
    pub const ALL: [Temperament; 7] = [
        Temperament::Equal,
        Temperament::QuarterCommaMeantone,
        Temperament::SixthCommaMeantone,
        Temperament::Pythagorean,
        Temperament::WerckmeisterIII,
        Temperament::Vallotti,
        Temperament::Just,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Temperament::Equal => "Equal (12-TET)",
            Temperament::QuarterCommaMeantone => "¼-comma meantone",
            Temperament::SixthCommaMeantone => "⅙-comma meantone",
            Temperament::Pythagorean => "Pythagorean",
            Temperament::WerckmeisterIII => "Werckmeister III",
            Temperament::Vallotti => "Vallotti",
            Temperament::Just => "Just intonation (5-limit)",
        }
    }

    /// Deviation from equal temperament in cents for each pitch class, with C as the root.
    fn table(self) -> [f64; 12] {
        match self {
            Temperament::Equal => [0.0; 12],
            Temperament::QuarterCommaMeantone => [0.0, -24.0, -6.8, 10.3, -13.7, 3.4, -20.5, -3.4, -27.4, -10.3, 6.8, -17.1],
            Temperament::SixthCommaMeantone => [0.0, -9.8, -3.3, 5.9, -6.5, 2.0, -11.7, -1.6, -13.0, -4.9, 3.9, -8.1],
            Temperament::Pythagorean => [0.0, 13.7, 3.9, -9.8, 7.8, -2.0, 11.7, 2.0, 15.6, 5.9, -3.9, 9.8],
            Temperament::WerckmeisterIII => [0.0, -9.8, -7.8, -5.9, -9.8, -2.0, -11.7, -3.9, -7.8, -11.7, -3.9, -7.8],
            Temperament::Vallotti => [0.0, -5.9, -3.9, -2.0, -7.8, 2.0, -7.8, -2.0, -3.9, -5.9, 0.0, -9.8],
            Temperament::Just => [0.0, 11.7, 3.9, 15.6, -13.7, -2.0, -9.8, 2.0, 13.7, -15.6, -3.9, -11.7],
        }
    }

    /// Deviation (cents) of pitch class `pc` when the temperament is rooted on `root`,
    /// normalised so that the reference pitch A stays exact.
    pub fn offset(self, pc: i32, root: u8) -> f64 {
        let t = self.table();
        let rel = |p: i32| t[(p - root as i32).rem_euclid(12) as usize];
        rel(pc) - rel(9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_roundtrip() {
        for m in 30..90 {
            let n = pitch_name(m as f32).replace('♯', "#").replace('♭', "b");
            assert_eq!(parse_pitch(&n), Some(m as f32), "{n}");
        }
    }

    #[test]
    fn meantone_thirds_are_pure() {
        // C-E major third in 1/4-comma meantone is 386.3 cents.
        let t = Temperament::QuarterCommaMeantone;
        let third = 400.0 + t.offset(4, 0) - t.offset(0, 0);
        assert!((third - 386.3).abs() < 0.2, "{third}");
        assert_eq!(t.offset(9, 0), 0.0);
    }
}
