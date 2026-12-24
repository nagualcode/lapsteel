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

use super::triode::{Curve, Stage, T12AX7, root};
use super::{HighPass, LowPass, Phasor, Rng, TICK, audio_taper, larger};
use std::sync::LazyLock;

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
const U_MAX: f64 = 9.0;

/// V1B and the 6V6 as one curve: grid volts in; speaker volts and the
/// current drawn from the supply out.
struct OutputCurve {
    vi: Curve<2>,
    gain_v1b: f32,
    /// Where the grid ends up once the feedback has had its say, for the
    /// supply at its best.
    closed: Curve<1>,
}

static OUTPUT: LazyLock<OutputCurve> = LazyLock::new(|| {
    // Quiescent point of the 6V6 with its cathode resistor.
    let vg2 = 300.0;
    let mut vk = 18.0;
    for _ in 0..200 {
        let i = Pentode::plate(-vk, B_PLUS - vk, vg2 - vk) + Pentode::screen(-vk, vg2 - vk);
        vk = 0.8 * vk + 0.2 * RK * i;
    }
    let i0 = Pentode::plate(-vk, B_PLUS - vk, vg2 - vk);
    // V1B, its cathode resistor unbypassed: plate volts for grid volts.
    let v1b = |vg: f64, guess: f64| {
        let i = root(0.0, 3.5e-3, guess, |i| T12AX7.ip(vg - 1500.0 * i, 270.0 - 100e3 * i - 1500.0 * i) - i);
        (270.0 - 100e3 * i, i)
    };
    let (vp0, ip0) = v1b(0.0, 1e-3);
    let (mut last_1b, mut last) = (1e-5, 1e-3);
    let vi = Curve::new(U_MAX, |u| {
        let vp;
        (vp, last_1b) = v1b(u, last_1b);
        // The grid of the 6V6: free below zero, conducting above.
        let vgk = vp - vp0 - vk;
        let vgk = if vgk > -1.0 { -1.0 + 3.2 * ((vgk + 1.0) / 3.2).tanh() } else { vgk };
        // Load line about the resting point (the transformer lets the plate
        // swing above the supply).
        last = root(0.0, 0.2, last, |i| Pentode::plate(vgk, B_PLUS - vk - RA * (i - i0), vg2 - vk) - i);
        [RA * (last - i0) / RATIO, last + Pentode::screen(vgk, vg2 - vk)]
    });
    let mut last = -U_MAX;
    let closed = Curve::new(U_MAX, |y| {
        last = root(-U_MAX - 1.0, U_MAX + 1.0, last, |w| y + f64::from(BETA * vi.at(w as f32)[0]) - w);
        [last]
    });
    OutputCurve { vi, gain_v1b: ((v1b(0.05, ip0).0 - v1b(-0.05, ip0).0) / 0.1) as f32, closed }
});

/// The curve closed by the feedback; bias drift and supply sag move it
/// slowly.
struct Output {
    curve: &'static OutputCurve,
    i0: f32,
    per_gain: f32,
    /// Cathode bias drift, V, where it was heading per sample, and how
    /// quickly it follows.
    bias: f32,
    heading: f32,
    k_bias: f32,
    sag: f32,
    k_sag: f32,
}

impl Output {
    fn new(fs: f64) -> Self {
        Self {
            curve: &OUTPUT,
            i0: OUTPUT.vi.middle()[1],
            per_gain: 1.0 / OUTPUT.gain_v1b,
            bias: 0.0,
            heading: 0.0,
            k_bias: (1.0 / (RK * 25e-6 * fs)) as f32,
            sag: 1.0,
            k_sag: (1.0 / (0.030 * fs)) as f32,
        }
    }

    /// Volts at V1B's grid in, speaker volts out.
    ///
    /// V1B inverts, the 6V6 inverts again and the transformer is wired so
    /// that the feedback is negative: with w the grid volts plus the drift of
    /// the bias, w = x + bias + β·V(w)·sag, V falling. That has to be solved
    /// for every sample, but bias and supply hardly move within a tick. So
    /// all samples of a tick are solved side by side: once with both going on
    /// as they were, which tells what current is drawn, and once more with
    /// both moving as that current makes them.
    fn block(&mut self, x: &mut [f32; TICK]) {
        let mut off: [f32; TICK] = std::array::from_fn(|n| (self.bias + n as f32 * self.heading) * self.per_gain);
        let mut sag = [self.sag; TICK];
        let ([mut w], _) = self.curve.closed.block(&std::array::from_fn(|n| x[n] + off[n]));
        let mut out = [0.0f32; TICK];
        for last in [false, true] {
            // One step of Newton's, and the curve followed that far.
            let ([mut v, mut i], [dv, di]) = self.curve.vi.block(&w);
            for n in 0..TICK {
                let g = BETA * sag[n];
                let step = (off[n] + x[n] + g * v[n] - w[n]) / larger(1.0 - g * dv[n], 0.05);
                w[n] += step;
                v[n] += dv[n] * step;
                i[n] += di[n] * step;
            }
            // More current than at rest: the cathode climbs (bias gets
            // colder) and the valve rectifier drops the supply.
            let cold = i.map(|i| (self.i0 - i) * RK as f32);
            let drop = i.map(|i| larger(1.0 - 3.6 * larger(i - self.i0, 0.0), 0.7));
            let (mut b, mut s) = (self.bias, self.sag);
            for n in 0..TICK {
                (off[n], sag[n]) = (b * self.per_gain, s);
                b += (cold[n] - b) * self.k_bias;
                s += (drop[n] - s) * self.k_sag;
                out[n] = v[n] * s;
            }
            if last {
                self.heading = (b - self.bias) / TICK as f32;
                (self.bias, self.sag) = (b, s);
            }
        }
        *x = out;
    }

    fn clear(&mut self) {
        self.bias = 0.0;
        self.heading = 0.0;
        self.sag = 1.0;
    }
}

static V1A: LazyLock<Curve<1>> = LazyLock::new(|| Stage::curve(T12AX7, 270.0, 100e3, 1500.0, 34e3, 8.0));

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
    hum: Phasor,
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
        Self {
            in_hp: HighPass::new(8.0, fs),
            v1a: Stage::new(&V1A),
            c1: HighPass::new(16.0, fs),
            miller: LowPass::new(11_000.0, fs),
            out: Output::new(fs),
            ot_hp: HighPass::new(62.0, fs),
            ot_lp: LowPass::new(9_500.0, fs),
            tilt_lp: LowPass::new(720.0, fs),
            noise: Rng::new(0x5F1),
            hum: Phasor::new(120.0, fs),
            pot: (-1.0, 0.0),
        }
    }

    /// Volts at the jack in, volts at the voice coil out.
    pub fn block(&mut self, x: &mut [f32; TICK], k: &ComboKnobs, noise: f32) {
        // Volume pot, then the tone network around it.
        if self.pot.0 != k.volume {
            self.pot = (k.volume, audio_taper(f64::from(k.volume)) as f32);
        }
        let (pot, low, high) = (self.pot.1, 0.45 + 1.1 * k.bass, 0.30 + 1.4 * k.treble);
        self.in_hp.block(x);
        if noise > 0.0 {
            // Uniform, with the variance of the hiss: one draw per sample.
            for x in x.iter_mut() {
                *x += self.noise.bi() * 1.9e-5 * noise;
            }
        }
        self.v1a.block(x);
        self.c1.block(x);
        for x in x.iter_mut() {
            *x *= pot;
        }
        self.miller.block(x);
        let mut dark = *x;
        self.tilt_lp.block(&mut dark);
        for n in 0..TICK {
            x[n] = dark[n] * low + (x[n] - dark[n]) * high;
        }
        if noise > 0.0 {
            let hum = self.hum.block();
            for n in 0..TICK {
                x[n] += hum[n] * 3e-4 * noise;
            }
        }
        self.out.block(x);
        self.ot_hp.block(x);
        self.ot_lp.block(x);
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
        for i in (0..2 * n).step_by(TICK) {
            let ph: [f64; TICK] = std::array::from_fn(|j| std::f64::consts::TAU * f * (i as usize + j) as f64 / fs);
            let mut y = ph.map(|ph| amp * ph.sin() as f32);
            a.block(&mut y, &k, 0.0);
            if i >= n {
                for (ph, y) in ph.iter().zip(y) {
                    for (m, z) in h.iter_mut().enumerate() {
                        let p = ph * (m + 1) as f64;
                        z.0 += f64::from(y) * p.cos();
                        z.1 += f64::from(y) * p.sin();
                    }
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
            let x: Vec<f64> = (0..2 * n / TICK)
                .flat_map(|i| {
                    let mut y = std::array::from_fn(|j| {
                        let w = std::f64::consts::TAU * (i * TICK + j) as f64 / fs;
                        (amp * ((w * 440.0).sin() + (w * 550.0).sin())) as f32
                    });
                    a.block(&mut y, &k, 0.0);
                    y
                })
                .skip(n)
                .map(f64::from)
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
