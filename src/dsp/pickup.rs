//! The magnetic pickup: what a steel string does to the flux, and the coil,
//! pots and cable the voltage has to get through.
//!
//! The string is magnetised by the pole under it and its flux through the
//! coil falls with distance. Moving straight up and down, the string changes
//! the distance directly and the voltage follows the motion; moving sideways,
//! it passes the pole twice per cycle and the voltage carries mostly the
//! second harmonic. US 2,089,171 (the first lap steel pickup) describes
//! exactly this, and the law below reproduces it:
//!
//!   Φ ∝ [ ((h + z)² + y²) / h² ]^(−q)
//!
//! with h the gap, z vertical and y lateral displacement. The coil voltage is
//! −dΦ/dt. The finite length of string the coil sees (the aperture) is a
//! low-pass on each string, set by its own wave speed.

use super::mna::Net;
use super::simd::F4;
use super::{TICK, audio_taper};

/// Volts per (unit relative flux per second): 1 mm of motion at 440 Hz over
/// the pickup gives a few hundred millivolts.
pub const EMF: f32 = 1.8e-4;

/// How a kind of pickup senses the string.
#[derive(Clone, Copy, PartialEq)]
pub struct Sense {
    /// String to pole, m.
    pub gap: f32,
    /// Field fall-off exponent (on the squared distance).
    pub q: f32,
    /// Length of string seen, m.
    pub aperture: f32,
    /// Coil: resistance (Ω), inductance (H), self-capacitance (F).
    pub r: f64,
    pub l: f64,
    pub c: f64,
}

/// Wide horseshoe magnets around the strings: the string sits in a strong,
/// fairly even field, so the voltage is big and nearly linear.
/// Coil resistance: replica maker's data, 6.7 kΩ [MAN]; inductance estimated
/// from wire and turns [INFER].
pub const HORSESHOE: Sense = Sense { gap: 6.5e-3, q: 0.95, aperture: 24e-3, r: 6700.0, l: 2.9, c: 110e-12 };

/// A narrow single coil under a wooden plank's strings: nearer, brighter,
/// more curved.
pub const PLANK: Sense = Sense { gap: 4.2e-3, q: 1.15, aperture: 9e-3, r: 7600.0, l: 2.3, c: 90e-12 };

/// Relative flux against displacement, ready to be worked out for four
/// strings at a time.
#[derive(Clone, Copy)]
pub struct Law {
    /// 1/h, −q, and the next two terms of the series.
    ih: F4,
    q: F4,
    c2: F4,
    c3: F4,
}

impl Sense {
    /// (1 + e)^(−q) − 1 to third order, e = 2x + x² + y², x = z/h.
    pub fn law(&self) -> Law {
        let q = self.q;
        let c2 = 0.5 * q * (q + 1.0);
        let c3 = c2 * (q + 2.0) * (1.0 / 3.0);
        Law { ih: F4::splat(1.0 / self.gap), q: F4::splat(-q), c2: F4::splat(c2), c3: F4::splat(c3) }
    }
}

impl Law {
    /// Relative flux for displacements (m) from rest, `z` along the pole and
    /// `y` across it; zero at rest.
    #[inline(always)]
    pub fn flux(&self, z: F4, y: F4) -> F4 {
        let x = z * self.ih;
        let yy = y * self.ih;
        let e = (x * (F4::splat(2.0) + x) + yy * yy).max(F4::splat(-0.6)).min(F4::splat(0.9));
        e * (self.q + e * (self.c2 - e * self.c3))
    }
}

/// Coil → tone and volume pots → cable → 1 MΩ.
pub struct Circuit {
    net: Net,
    e_l: usize,
    e_c: usize,
    e_tone: usize,
    set: Option<(Sense, f32)>,
}

impl Circuit {
    pub fn new(fs: f64) -> Self {
        // 1 after the coil's resistance, 2 the hot end (after L), 3 between
        // the tone pot and its capacitor.
        let mut net: Net = Net::new(3, 1, HORSESHOE.r, 2, fs);
        let e_l = net.l(1, 2, HORSESHOE.l);
        let e_c = net.c(2, 0, 700e-12);
        net.r(2, 0, 250e3); // volume pot, full up
        net.r(2, 0, 1e6); // amplifier input
        net.r(1, 2, 900e3); // eddy losses in the poles and magnets
        let e_tone = net.r(2, 3, 250e3);
        net.c(3, 0, 22e-9);
        let mut s = Self { net, e_l, e_c, e_tone, set: None };
        s.set(&HORSESHOE, 1.0);
        s
    }

    /// `tone` 0..1 (rotation).
    pub fn set(&mut self, s: &Sense, tone: f32) {
        if self.set == Some((*s, tone)) {
            return;
        }
        self.set = Some((*s, tone));
        self.net.set_source(s.r);
        self.net.set(self.e_l, s.l);
        // Coil plus four metres of cable.
        self.net.set(self.e_c, s.c + 480e-12);
        self.net.set(self.e_tone, (250e3 * audio_taper(f64::from(tone))).max(150.0));
        self.net.build();
    }

    /// Volts in the coil in, volts at the jack out.
    pub fn block(&mut self, x: &mut [f32; TICK]) {
        self.net.block(x);
    }

    /// The coil has stopped ringing.
    pub fn is_still(&self) -> bool {
        self.net.is_still()
    }

    pub fn clear(&mut self) {
        self.net.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn harmonics(vertical: bool, amp: f32) -> [f64; 3] {
        let n = 2048;
        let phi: Vec<f32> = (0..n)
            .map(|k| {
                let d = amp * (std::f32::consts::TAU * k as f32 / n as f32).sin();
                let (z, y) = if vertical { (d, 0.0) } else { (0.0, d) };
                HORSESHOE.law().flux(F4::splat(z), F4::splat(y)).array()[0]
            })
            .collect();
        std::array::from_fn(|h| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (k, p) in phi.iter().enumerate() {
                let a = std::f64::consts::TAU * (h + 1) as f64 * k as f64 / n as f64;
                re += f64::from(*p) * a.cos();
                im += f64::from(*p) * a.sin();
            }
            // The voltage is the derivative: weight by the harmonic number.
            (h + 1) as f64 * (re * re + im * im).sqrt()
        })
    }

    /// US 2,089,171: along the pole the fundamental, across it the octave.
    #[test]
    fn sideways_motion_sounds_the_octave() {
        let v = harmonics(true, 0.4e-3);
        assert!(v[0] > 6.0 * v[1], "vertical: {v:?}");
        let h = harmonics(false, 0.4e-3);
        assert!(h[1] > 20.0 * h[0], "lateral: {h:?}");
        assert!(v[0] > 8.0 * h[1], "the pickup should favour vertical motion: {v:?} {h:?}");
    }

    fn level(c: &mut Circuit, f: f64, fs: f64) -> f64 {
        c.clear();
        let n = (fs * 0.3) as usize / TICK;
        let mut acc = 0.0;
        for k in 0..n {
            let mut y = std::array::from_fn(|i| (std::f64::consts::TAU * f * (k * TICK + i) as f64 / fs).sin() as f32);
            c.block(&mut y);
            if k >= n / 2 {
                acc += y.iter().map(|y| f64::from(*y).powi(2)).sum::<f64>();
            }
        }
        10.0 * (acc / ((n - n / 2) * TICK) as f64 * 2.0).log10()
    }

    /// Open, the coil rings between 3 and 4.5 kHz; with the tone pot closed
    /// the top is gone.
    #[test]
    fn the_coil_has_a_presence_peak_and_a_tone_control() {
        let fs = 96_000.0;
        let mut c = Circuit::new(fs);
        let base = level(&mut c, 300.0, fs);
        let peak = (20..70).map(|k| (level(&mut c, 100.0 * f64::from(k), fs), 100 * k)).fold((-99.0, 0), |a, b| if b.0 > a.0 { b } else { a });
        assert!((2800..5000).contains(&peak.1) && peak.0 - base > 2.0 && peak.0 - base < 14.0, "peak {:.1} dB at {} Hz", peak.0 - base, peak.1);
        c.set(&HORSESHOE, 0.0);
        let dark = level(&mut c, 4000.0, fs) - level(&mut c, 300.0, fs);
        assert!(dark < -12.0, "{dark}");
    }
}
