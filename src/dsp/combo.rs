//! The small amplifier that was sold in the same box as the steel: one
//! 12AX7, one 6V6 in single-ended class A, a valve rectifier, a little
//! feedback, and an eight-inch loudspeaker. Circuit values of the classic
//! 5 W student amp [SCH]:
//!
//! 68k input → V1A (100k plate, 1.5k cathode bypassed) → 20 nF → 1 MΩ audio
//! Volume → V1B (100k, 1.5k unbypassed, 22k feedback from the speaker) →
//! 20 nF → 6V6 (220k grid leak, 470 Ω ‖ 25 µF cathode) → 7 kΩ : 3.2 Ω.
//!
//! One half of the wave runs into the 6V6's grid, the other runs out of
//! current: it leans before it breaks, and what it adds is mostly octave.

use super::triode::{Koren, Stage, T12AX7};
use super::{HighPass, LowPass, Rng, audio_taper};

/// Koren's 6V6GT [ART].
struct Pentode;

impl Pentode {
    const MU: f64 = 10.7;
    const EX: f64 = 1.31;
    const KG1: f64 = 1672.0;
    const KG2: f64 = 4500.0;
    const KP: f64 = 41.16;
    const KVB: f64 = 12.7;

    fn e1(vgk: f64, vg2: f64) -> f64 {
        let a = Self::KP * (1.0 / Self::MU + vgk / vg2);
        vg2 / Self::KP * if a > 30.0 { a } else { a.exp().ln_1p() }
    }
    fn plate(vgk: f64, vpk: f64, vg2: f64) -> f64 {
        let e = Self::e1(vgk, vg2);
        2.0 * e.powf(Self::EX) / Self::KG1 * (vpk.max(0.0) / Self::KVB).atan()
    }
    fn screen(vgk: f64, vg2: f64) -> f64 {
        let x = vgk + vg2 / Self::MU;
        if x <= 0.0 { 0.0 } else { x.powf(1.5) / Self::KG2 }
    }
}

const B_PLUS: f64 = 325.0;
const RA: f64 = 7000.0;
const RK: f64 = 470.0;
/// Turns ratio 7 kΩ : 3.2 Ω.
const RATIO: f64 = 46.8;
/// Feedback fraction at V1B's cathode: 1.5k against 22k.
const BETA: f32 = 0.0638;
const TAB: usize = 4097;
const U_MAX: f32 = 9.0;

/// V1B and the 6V6 as one curve (grid volts in, speaker volts out), closed
/// by the feedback; bias drift and supply sag move it slowly.
struct Output {
    v: Vec<f32>,
    i: Vec<f32>,
    inv: f32,
    i0: f32,
    gain_v1b: f32,
    u: f32,
    /// Cathode bias drift, V, and its rate.
    bias: f32,
    k_bias: f32,
    sag: f32,
    k_sag: f32,
}

impl Output {
    fn new(fs: f64) -> Self {
        // Quiescent point of the 6V6 with its cathode resistor.
        let vg2 = 300.0;
        let mut vk = 18.0;
        for _ in 0..200 {
            let i = Pentode::plate(-vk, B_PLUS - vk, vg2 - vk) + Pentode::screen(-vk, vg2 - vk);
            vk = 0.8 * vk + 0.2 * RK * i;
        }
        let i0 = Pentode::plate(-vk, B_PLUS - vk, vg2 - vk);
        // V1B: cathode follower-ish degeneration, solved per point.
        let v1b = |vg: f64| -> f64 {
            // Find the plate current with an unbypassed cathode resistor.
            let (mut lo, mut hi) = (0.0f64, 3.5e-3);
            for _ in 0..60 {
                let i = 0.5 * (lo + hi);
                let vk = 1500.0 * i;
                let vp = 270.0 - 100e3 * i - vk;
                if koren(&T12AX7, vg - vk, vp) > i { lo = i } else { hi = i }
            }
            270.0 - 100e3 * 0.5 * (lo + hi)
        };
        let vp0 = v1b(0.0);
        let mut v = Vec::with_capacity(TAB);
        let mut cur = Vec::with_capacity(TAB);
        for k in 0..TAB {
            let u = f64::from(-U_MAX + 2.0 * U_MAX * k as f32 / (TAB - 1) as f32);
            // The grid of the 6V6: free below zero, conducting above.
            let drive = v1b(u) - vp0;
            let vgk = drive - vk;
            let vgk = if vgk > -1.0 { -1.0 + 3.2 * ((vgk + 1.0) / 3.2).tanh() } else { vgk };
            // Load line about the resting point (the transformer lets the
            // plate swing above the supply).
            let (mut lo, mut hi) = (0.0f64, 0.2);
            for _ in 0..50 {
                let i = 0.5 * (lo + hi);
                let vpk = B_PLUS - vk - RA * (i - i0);
                if Pentode::plate(vgk, vpk, vg2 - vk) > i { lo = i } else { hi = i }
            }
            let i = 0.5 * (lo + hi);
            v.push((RA * (i - i0) / RATIO) as f32);
            cur.push((i + Pentode::screen(vgk, vg2 - vk)) as f32);
        }
        let mid = TAB / 2;
        let gain_v1b = ((v1b(0.05) - v1b(-0.05)) / 0.1) as f32;
        let i_rest = cur[mid];
        Self {
            v,
            i: cur,
            inv: (TAB - 1) as f32 / (2.0 * U_MAX),
            i0: i_rest,
            gain_v1b,
            u: 0.0,
            bias: 0.0,
            k_bias: (1.0 / (RK * 25e-6 * fs)) as f32,
            sag: 1.0,
            k_sag: (1.0 / (0.030 * fs)) as f32,
        }
    }

    #[inline]
    fn open(&self, u: f32) -> (f32, f32, f32) {
        let x = ((u + U_MAX) * self.inv).clamp(0.0, (TAB - 2) as f32);
        let k = x as usize;
        let t = x - k as f32;
        let dv = self.v[k + 1] - self.v[k];
        (self.v[k] + t * dv, dv * self.inv, self.i[k] + t * (self.i[k + 1] - self.i[k]))
    }

    /// `x`: volts at V1B's grid. Returns speaker volts.
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        // V1B inverts, the 6V6 inverts again and the transformer is wired so
        // that the feedback is negative: u = x − β·V with V rising in −u.
        let off = self.bias / self.gain_v1b;
        let mut u = self.u;
        for _ in 0..2 {
            let (v, dv, _) = self.open(u + off);
            let f = u - x - BETA * v * self.sag;
            u -= f / (1.0 - BETA * dv * self.sag).max(0.05);
        }
        self.u = u;
        let (v, _, i) = self.open(u + off);
        // More current than at rest: the cathode climbs (bias gets colder)
        // and the valve rectifier drops the supply.
        let di = i - self.i0;
        self.bias += (-(di * RK as f32) - self.bias) * self.k_bias;
        self.sag += ((1.0 - 3.6 * di.max(0.0)).max(0.7) - self.sag) * self.k_sag;
        v * self.sag
    }

    fn clear(&mut self) {
        self.u = 0.0;
        self.bias = 0.0;
        self.sag = 1.0;
    }
}

fn koren(t: &Koren, vgk: f64, vpk: f64) -> f64 {
    t.ip(vgk, vpk)
}

pub struct Combo {
    in_hp: HighPass,
    v1a: Stage,
    c1: HighPass,
    miller: LowPass,
    out: Output,
    ot_hp: HighPass,
    ot_lp: LowPass,
    /// One tone knob, as on the bigger sister: treble bleed against a
    /// bypass capacitor.
    tilt_lp: LowPass,
    noise: Rng,
    hum: (f32, f32),
    rot: (f32, f32),
    /// Volume knob as last seen, and the pot's share at that rotation.
    pot: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
pub struct ComboKnobs {
    /// 0..1 rotation.
    pub volume: f32,
    pub treble: f32,
    pub bass: f32,
}

impl Combo {
    pub fn new(fs: f64) -> Self {
        let w = std::f64::consts::TAU * 120.0 / fs;
        Self {
            in_hp: HighPass::new(8.0, fs),
            v1a: Stage::new(T12AX7, 270.0, 100e3, 1500.0, 34e3, 8.0),
            c1: HighPass::new(16.0, fs),
            miller: LowPass::new(11_000.0, fs),
            out: Output::new(fs),
            ot_hp: HighPass::new(62.0, fs),
            ot_lp: LowPass::new(9_500.0, fs),
            tilt_lp: LowPass::new(720.0, fs),
            noise: Rng::new(0x5F1),
            hum: (1.0, 0.0),
            rot: (w.cos() as f32, w.sin() as f32),
            pot: (-1.0, 0.0),
        }
    }

    /// Volts at the jack in, volts at the voice coil out.
    #[inline]
    pub fn run(&mut self, vin: f32, k: &ComboKnobs, noise: f32) -> f32 {
        // Uniform, with the variance of the hiss: one draw per sample.
        let hiss = if noise > 0.0 { self.noise.bi() * 1.9e-5 * noise } else { 0.0 };
        let a = self.c1.run(self.v1a.run(self.in_hp.run(vin) + hiss));
        // Volume pot, then the tone network around it.
        if self.pot.0 != k.volume {
            self.pot = (k.volume, audio_taper(f64::from(k.volume)) as f32);
        }
        let x = self.miller.run(a * self.pot.1);
        let low = self.tilt_lp.run(x);
        let x = low * (0.45 + 1.1 * k.bass) + (x - low) * (0.30 + 1.4 * k.treble);
        let ripple = if noise > 0.0 {
            let (c, s) = self.rot;
            let (p, q) = self.hum;
            self.hum = (p * c - q * s, p * s + q * c);
            if self.hum.1.abs() < 1e-3 && self.hum.0 > 0.0 {
                let m = (self.hum.0 * self.hum.0 + self.hum.1 * self.hum.1).sqrt();
                self.hum = (self.hum.0 / m, self.hum.1 / m);
            }
            self.hum.1 * 3e-4 * noise
        } else {
            0.0
        };
        let v = self.out.run(x + ripple);
        self.ot_lp.run(self.ot_hp.run(v))
    }

    pub fn clear(&mut self) {
        self.in_hp.clear();
        self.c1.clear();
        self.miller.clear();
        self.out.clear();
        self.ot_hp.clear();
        self.ot_lp.clear();
        self.tilt_lp.clear();
    }

    #[cfg(test)]
    fn rest_ma(&self) -> f32 {
        self.out.i0 * 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(vol: f32, amp: f32) -> (f64, f64, f64) {
        let fs = 96_000.0;
        let mut a = Combo::new(fs);
        let k = ComboKnobs { volume: vol, treble: 0.5, bass: 0.5 };
        let f = 440.0;
        let n = 48_000;
        let mut h = [(0.0f64, 0.0f64); 3];
        for i in 0..2 * n {
            let ph = std::f64::consts::TAU * f * f64::from(i) / fs;
            let y = f64::from(a.run(amp * ph.sin() as f32, &k, 0.0));
            if i >= n {
                for (m, z) in h.iter_mut().enumerate() {
                    let p = ph * (m + 1) as f64;
                    z.0 += y * p.cos();
                    z.1 += y * p.sin();
                }
            }
        }
        let m = |z: (f64, f64)| (z.0 * z.0 + z.1 * z.1).sqrt() * 2.0 / f64::from(n);
        (m(h[0]), m(h[1]), m(h[2]))
    }

    /// Bias of a healthy student amp: 6V6 between 35 and 60 mA with screen.
    #[test]
    fn the_valve_idles_where_it_should() {
        let a = Combo::new(96_000.0);
        assert!((32.0..62.0).contains(&a.rest_ma()), "{} mA", a.rest_ma());
    }

    /// Quiet playing is clean; louder leans into the second harmonic first;
    /// five watts are five watts.
    #[test]
    fn it_leans_before_it_breaks() {
        let (f1, h2, h3) = drive(0.35, 0.02);
        assert!(h2 / f1 < 0.03, "clean: {f1:.3} {h2:.4} {h3:.4}");
        let (g1, g2, g3) = drive(0.55, 0.09);
        assert!(g2 > g3, "second harmonic should lead: {g1:.2} {g2:.3} {g3:.3}");
        assert!(g2 / g1 > 1.5 * h2 / f1, "no lean: {} {}", g2 / g1, h2 / f1);
        let (p1, ..) = drive(1.0, 0.3);
        // Peak volts across 3.2 Ω: 5 W is 5.7 V.
        assert!((3.0..10.0).contains(&p1), "{p1} V");
    }

    /// Two tones 110 Hz apart: whatever the amplifier adds falls on
    /// multiples of 110 Hz. Anything between them would be aliasing or a
    /// solver that does not settle.
    #[test]
    fn distortion_stays_on_the_grid() {
        let fs = 96_000.0;
        for (volume, amp) in [(0.4f32, 0.15f64), (1.0, 0.3)] {
            let mut a = Combo::new(fs);
            let k = ComboKnobs { volume, treble: 0.6, bass: 0.4 };
            let n = 96_000usize;
            let x: Vec<f64> = (0..2 * n)
                .map(|i| {
                    let t = i as f64 / fs;
                    let w = std::f64::consts::TAU;
                    f64::from(a.run((amp * ((w * 440.0 * t).sin() + (w * 550.0 * t).sin())) as f32, &k, 0.0))
                })
                .skip(n)
                .collect();
            // One second: every multiple of 1 Hz is an exact bin.
            let bin = |f: f64| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, v) in x.iter().enumerate() {
                    let p = std::f64::consts::TAU * f * i as f64 / fs;
                    re += v * p.cos();
                    im += v * p.sin();
                }
                (re * re + im * im).sqrt() / n as f64
            };
            let on = bin(440.0).max(bin(550.0));
            let mut off = 0.0f64;
            for i in 1..60 {
                off = off.max(bin(110.0 * f64::from(i) + 37.0)).max(bin(110.0 * f64::from(i) + 64.0));
            }
            let rel = 20.0 * (off / on).log10();
            assert!(rel < -70.0, "volume {volume}: {rel:.1} dB off the grid");
        }
    }
}
