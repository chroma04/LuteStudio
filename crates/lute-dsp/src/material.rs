//! String materials and derivation of physical string parameters
//! (tension, linear density, wave impedance, stiffness/inharmonicity, losses).

use crate::util::PI;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum StringMaterial {
    /// Plain rectified nylon (classical trebles).
    #[default]
    Nylon,
    /// Silver-plated copper wound on a nylon multifilament core (classical basses).
    NylonWound,
    /// Plain gut (historical trebles and mid courses).
    Gut,
    /// Wound or "catline/roped" gut basses.
    GutWound,
    /// Synthetic gut substitute (Nylgut / fluorocarbon).
    Synthetic,
    /// Fluorocarbon (PVF) trebles, denser and brighter than nylon.
    Fluorocarbon,
    /// Plain carbon steel.
    SteelPlain,
    /// Phosphor-bronze wound on a hex steel core (acoustic basses).
    BronzeWound,
    /// Nickel-plated steel roundwound (electric basses).
    NickelWound,
    /// Flatwound steel (archtops, mellow).
    FlatWound,
}

impl StringMaterial {
    pub const ALL: [StringMaterial; 10] = [
        StringMaterial::Nylon,
        StringMaterial::NylonWound,
        StringMaterial::Gut,
        StringMaterial::GutWound,
        StringMaterial::Synthetic,
        StringMaterial::Fluorocarbon,
        StringMaterial::SteelPlain,
        StringMaterial::BronzeWound,
        StringMaterial::NickelWound,
        StringMaterial::FlatWound,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StringMaterial::Nylon => "Nylon",
            StringMaterial::NylonWound => "Nylon, silver wound",
            StringMaterial::Gut => "Gut",
            StringMaterial::GutWound => "Gut, wound/roped",
            StringMaterial::Synthetic => "Synthetic gut",
            StringMaterial::Fluorocarbon => "Fluorocarbon",
            StringMaterial::SteelPlain => "Steel, plain",
            StringMaterial::BronzeWound => "Phosphor bronze wound",
            StringMaterial::NickelWound => "Nickel roundwound",
            StringMaterial::FlatWound => "Steel flatwound",
        }
    }

    pub fn is_wound(self) -> bool {
        matches!(
            self,
            StringMaterial::NylonWound
                | StringMaterial::GutWound
                | StringMaterial::BronzeWound
                | StringMaterial::NickelWound
                | StringMaterial::FlatWound
        )
    }

    pub fn is_steel(self) -> bool {
        matches!(
            self,
            StringMaterial::SteelPlain
                | StringMaterial::BronzeWound
                | StringMaterial::NickelWound
                | StringMaterial::FlatWound
        )
    }

    pub fn props(self) -> MaterialProps {
        use StringMaterial::*;
        // Damping model: sigma(f) = b1 + b2 f + b3 f^2  [1/s], amplitude decay rate.
        // Values calibrated against published T60 measurements of guitar and lute strings.
        match self {
            Nylon => MaterialProps {
                density: 1140.0,
                young: 5.0e9,
                core_ratio: 1.0,
                b1: 0.55,
                b2: 2.0e-4,
                b3: 1.35e-6,
                tension_mod: 0.9,
                winding_pitch: 0.0,
                squeak: 0.0,
            },
            NylonWound => MaterialProps {
                density: 6200.0,
                young: 2.2e9,
                core_ratio: 0.55,
                b1: 0.75,
                b2: 3.5e-4,
                b3: 2.4e-6,
                tension_mod: 0.6,
                winding_pitch: 0.33e-3,
                squeak: 1.0,
            },
            Gut => MaterialProps {
                density: 1300.0,
                young: 6.5e9,
                core_ratio: 1.0,
                b1: 0.95,
                b2: 3.5e-4,
                b3: 2.6e-6,
                tension_mod: 0.8,
                winding_pitch: 0.0,
                squeak: 0.05,
            },
            GutWound => MaterialProps {
                density: 3200.0,
                young: 4.0e9,
                core_ratio: 0.7,
                b1: 1.15,
                b2: 4.5e-4,
                b3: 3.4e-6,
                tension_mod: 0.6,
                winding_pitch: 0.45e-3,
                squeak: 0.55,
            },
            Synthetic => MaterialProps {
                density: 1350.0,
                young: 4.5e9,
                core_ratio: 1.0,
                b1: 0.8,
                b2: 3.0e-4,
                b3: 2.1e-6,
                tension_mod: 0.8,
                winding_pitch: 0.0,
                squeak: 0.0,
            },
            Fluorocarbon => MaterialProps {
                density: 1780.0,
                young: 7.0e9,
                core_ratio: 1.0,
                b1: 0.5,
                b2: 1.6e-4,
                b3: 1.0e-6,
                tension_mod: 0.9,
                winding_pitch: 0.0,
                squeak: 0.0,
            },
            SteelPlain => MaterialProps {
                density: 7850.0,
                young: 200e9,
                core_ratio: 1.0,
                b1: 0.28,
                b2: 0.8e-4,
                b3: 4.6e-7,
                tension_mod: 1.3,
                winding_pitch: 0.0,
                squeak: 0.0,
            },
            BronzeWound => MaterialProps {
                density: 6000.0,
                young: 200e9,
                core_ratio: 0.38,
                b1: 0.42,
                b2: 1.2e-4,
                b3: 8.5e-7,
                tension_mod: 1.0,
                winding_pitch: 0.28e-3,
                squeak: 1.2,
            },
            NickelWound => MaterialProps {
                density: 6300.0,
                young: 200e9,
                core_ratio: 0.42,
                b1: 0.35,
                b2: 1.0e-4,
                b3: 7.0e-7,
                tension_mod: 1.0,
                winding_pitch: 0.25e-3,
                squeak: 1.0,
            },
            FlatWound => MaterialProps {
                density: 6600.0,
                young: 200e9,
                core_ratio: 0.45,
                b1: 0.5,
                b2: 2.5e-4,
                b3: 2.4e-6,
                tension_mod: 0.9,
                winding_pitch: 0.0,
                squeak: 0.15,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MaterialProps {
    /// Effective volumetric density (kg/m^3) referred to the outer gauge.
    pub density: f64,
    /// Young's modulus of the load-bearing core (Pa).
    pub young: f64,
    /// Core diameter as a fraction of the outer gauge (for bending stiffness).
    pub core_ratio: f64,
    pub b1: f64,
    pub b2: f64,
    pub b3: f64,
    /// Strength of the amplitude-dependent pitch glide (tension modulation).
    pub tension_mod: f64,
    /// Winding pitch in metres (0 = plain string). Sets the squeak frequency for a given slide speed.
    pub winding_pitch: f64,
    /// How prone the string is to finger squeaks.
    pub squeak: f64,
}

/// User-level description of a single physical string.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StringSpec {
    /// Vibrating length of the open string, in metres.
    pub length_m: f64,
    /// Open-string frequency in Hz.
    pub freq_hz: f64,
    pub material: StringMaterial,
    /// Outer diameter in millimetres.
    pub gauge_mm: f64,
}

/// Derived physical parameters for one string.
#[derive(Clone, Copy, Debug)]
pub struct StringPhysics {
    pub length_m: f64,
    pub freq_hz: f64,
    pub tension_n: f64,
    /// Linear mass density (kg/m).
    pub mu: f64,
    /// Characteristic wave impedance sqrt(T mu) (kg/s).
    pub z0: f64,
    /// Inharmonicity coefficient of the open string.
    pub inharm_b: f64,
    pub material: MaterialProps,
    pub wound: bool,
}

impl StringSpec {
    pub fn physics(&self) -> StringPhysics {
        let m = self.material.props();
        let d = (self.gauge_mm.max(0.05)) * 1e-3;
        let area = PI * d * d / 4.0;
        let mu = m.density * area;
        let l = self.length_m.max(0.05);
        let f = self.freq_hz.max(5.0);
        let tension = mu * (2.0 * l * f).powi(2);
        let dc = d * m.core_ratio;
        // B = pi^3 E d^4 / (64 T L^2)
        let b = PI.powi(3) * m.young * dc.powi(4) / (64.0 * tension * l * l);
        StringPhysics {
            length_m: l,
            freq_hz: f,
            tension_n: tension,
            mu,
            z0: (tension * mu).sqrt(),
            inharm_b: b.clamp(0.0, 0.02),
            material: m,
            wound: self.material.is_wound(),
        }
    }

    /// Tension in kilograms-force (as printed on string makers' charts).
    pub fn tension_kg(&self) -> f64 {
        self.physics().tension_n / 9.80665
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classical_high_e_tension_is_realistic() {
        let s = StringSpec { length_m: 0.65, freq_hz: 329.63, material: StringMaterial::Nylon, gauge_mm: 0.71 };
        let kg = s.tension_kg();
        assert!(kg > 6.5 && kg < 9.5, "tension {kg}");
        let p = s.physics();
        assert!(p.inharm_b > 5e-6 && p.inharm_b < 1e-4, "B {}", p.inharm_b);
    }

    #[test]
    fn steel_low_e_tension_is_realistic() {
        let s = StringSpec { length_m: 0.645, freq_hz: 82.41, material: StringMaterial::BronzeWound, gauge_mm: 1.35 };
        let kg = s.tension_kg();
        assert!(kg > 8.0 && kg < 13.0, "tension {kg}");
    }
}
