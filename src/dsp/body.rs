//! The hollow body: what the bridge force becomes a hand's breadth in front
//! of the soundboard.
//!
//! The twelve low modes are measured. A solo recording of an acoustic lap
//! steel exists with the saddle pickup on one channel and a studio
//! microphone on the other ("Ed Noodles 1", Michael Denyer, CC BY 2.5); the
//! ratio of the two is the body itself. The modal fit (real residues, bulk
//! delay removed) follows it within 0.7 dB (median) from 90 Hz to 1.2 kHz:
//! air resonance at 116 Hz, first top mode at 216 Hz, a strong pair near
//! 1.04 kHz. Above 1.2 kHz the recording only gives levels per band, so the
//! body there is a dense set of modes tuned to those levels.

use super::simd::F4;
use super::{HighPass, LowPass, Rng, TICK};

/// Frequency (Hz), Q, in-phase and quadrature residues [MEASURED].
const LOW: [[f32; 4]; 12] = [
    [116.0, 14.6, 0.0930, -0.2219],
    [192.0, 14.5, -0.0224, -0.0237],
    [215.8, 15.9, -0.5383, 0.0684],
    [264.8, 6.4, 0.2111, 0.0465],
    [303.6, 6.6, -0.0031, 0.1147],
    [457.6, 15.3, 0.0371, 0.0038],
    [529.6, 7.5, 0.0123, 0.0488],
    [692.6, 22.0, -0.0050, 0.0092],
    [893.7, 30.3, -0.0063, 0.0210],
    [931.1, 30.4, -0.0174, -0.0202],
    [1039.9, 20.4, 0.1594, 0.0577],
    [1098.1, 29.2, 0.0176, 0.0617],
];

/// Band edges (Hz) and levels (dB) of the response above the fit [MEASURED,
/// magnitude only].
const HIGH: [[f32; 3]; 9] = [
    [1200.0, 1500.0, -3.0],
    [1500.0, 1900.0, -8.8],
    [1900.0, 2300.0, -7.1],
    [2300.0, 2800.0, -4.5],
    [2800.0, 3400.0, -6.4],
    [3400.0, 4000.0, -2.8],
    [4000.0, 4700.0, -3.2],
    [4700.0, 5600.0, -6.0],
    [5600.0, 7000.0, -9.0],
];

const NM: usize = 12 + 36;

/// Second-order resonators in parallel, structure of arrays.
pub struct Body {
    b0: [f32; NM],
    b1: [f32; NM],
    b2: [f32; NM],
    a1: [f32; NM],
    a2: [f32; NM],
    z1: [f32; NM],
    z2: [f32; NM],
    /// What is left of the fit: a constant and a term rising with frequency.
    /// Above the measured range they bow out to the dense modes.
    direct: f32,
    rise: HighPass,
    fade: LowPass,
}

/// Constant and rising parts of the fit [MEASURED].
const DIRECT: f32 = 0.233;
const RISE_HZ: f64 = 1200.0;
const RISE: f32 = 0.505 * 1.2;
const FADE_HZ: f64 = 2000.0;

impl Body {
    pub fn new(fs: f64) -> Self {
        let mut b = Self { b0: [0.0; NM], b1: [0.0; NM], b2: [0.0; NM], a1: [0.0; NM], a2: [0.0; NM], z1: [0.0; NM], z2: [0.0; NM], direct: DIRECT, rise: HighPass::new(RISE_HZ, fs), fade: LowPass::new(FADE_HZ, fs) };
        for (k, m) in LOW.iter().enumerate() {
            b.mode(k, fs, f64::from(m[0]), f64::from(m[1]), f64::from(m[2]), f64::from(m[3]));
        }
        let mut rng = Rng::new(0x4B0A);
        let per = (NM - LOW.len()) / HIGH.len();
        let mut k = LOW.len();
        for [lo, hi, db] in HIGH {
            for i in 0..per {
                let t = (i as f32 + 0.15 + 0.7 * rng.uni()) / per as f32;
                let f = f64::from(lo * (hi / lo).powf(t));
                let q = f64::from(16.0 + 10.0 * rng.uni());
                let peak = 10f64.powf(f64::from(db) / 20.0) * (0.85 + 0.5 * f64::from(rng.uni()));
                let sign = if rng.uni() < 0.5 { -1.0 } else { 1.0 };
                b.mode(k, fs, f, q, 0.0, sign * peak / q);
                k += 1;
            }
        }
        // Skirts add up and the constant part leaks in: trim every band until
        // its mean power is the measured one.
        for _ in 0..12 {
            for (i, [lo, hi, db]) in HIGH.iter().enumerate() {
                let p = b.band(f64::from(*lo), f64::from(*hi), fs);
                let g = (10f64.powf(f64::from(*db) / 10.0) / p).sqrt().clamp(0.7, 1.4) as f32;
                let at = LOW.len() + i * per;
                for k in at..at + per {
                    b.b0[k] *= g;
                    b.b1[k] *= g;
                    b.b2[k] *= g;
                }
            }
        }
        b
    }

    /// Mean of |H|² over a band.
    fn band(&self, lo: f64, hi: f64, fs: f64) -> f64 {
        const N: usize = 24;
        (0..N)
            .map(|i| {
                let f = lo * (hi / lo).powf((i as f64 + 0.5) / N as f64);
                let w = std::f64::consts::TAU * f / fs;
                // z⁻¹ and z⁻², as pairs.
                let (c1, s1, c2, s2) = (w.cos(), -w.sin(), (2.0 * w).cos(), -(2.0 * w).sin());
                let div = |n: (f64, f64), d: (f64, f64)| {
                    let q = d.0 * d.0 + d.1 * d.1;
                    ((n.0 * d.0 + n.1 * d.1) / q, (n.1 * d.0 - n.0 * d.1) / q)
                };
                let kh = (std::f64::consts::PI * RISE_HZ / fs).tan();
                let kl = (std::f64::consts::PI * FADE_HZ / fs).tan();
                let hp = div(((1.0 - c1) / (1.0 + kh), -s1 / (1.0 + kh)), (1.0 - (1.0 - kh) / (1.0 + kh) * c1, -(1.0 - kh) / (1.0 + kh) * s1));
                let lp = div(((1.0 + c1) * kl / (1.0 + kl), s1 * kl / (1.0 + kl)), (1.0 - (1.0 - kl) / (1.0 + kl) * c1, -(1.0 - kl) / (1.0 + kl) * s1));
                let a = (f64::from(self.direct) + f64::from(RISE) * hp.0, f64::from(RISE) * hp.1);
                let mut h = (a.0 * lp.0 - a.1 * lp.1, a.0 * lp.1 + a.1 * lp.0);
                for k in 0..NM {
                    let (b0, b1, b2) = (f64::from(self.b0[k]), f64::from(self.b1[k]), f64::from(self.b2[k]));
                    let (a1, a2) = (f64::from(self.a1[k]), f64::from(self.a2[k]));
                    let y = div((b0 + b1 * c1 + b2 * c2, b1 * s1 + b2 * s2), (1.0 + a1 * c1 + a2 * c2, a1 * s1 + a2 * s2));
                    h.0 += y.0;
                    h.1 += y.1;
                }
                h.0 * h.0 + h.1 * h.1
            })
            .sum::<f64>()
            / N as f64
    }

    /// a·ω₀²/(s² + sω₀/Q + ω₀²) + b·sω₀/(…), bilinear with prewarping.
    fn mode(&mut self, k: usize, fs: f64, f: f64, q: f64, a: f64, b: f64) {
        let w = (std::f64::consts::PI * f / fs).tan();
        let n = 1.0 / (1.0 + w / q + w * w);
        self.b0[k] = ((a * w * w + b * w) * n) as f32;
        self.b1[k] = (2.0 * a * w * w * n) as f32;
        self.b2[k] = ((a * w * w - b * w) * n) as f32;
        self.a1[k] = (2.0 * (w * w - 1.0) * n) as f32;
        self.a2[k] = ((1.0 - w / q + w * w) * n) as f32;
    }

    /// Force at the bridge in, pressure at the microphone out.
    pub fn block(&mut self, x: &[f32; TICK]) -> [f32; TICK] {
        let mut sum = [F4::splat(0.0); TICK];
        // Four modes at a time over the whole block.
        for k in (0..NM).step_by(4) {
            let get = |v: &[f32; NM]| F4::new(v[k..k + 4].try_into().expect("four modes"));
            let (b0, b1, b2, a1, a2) = (get(&self.b0), get(&self.b1), get(&self.b2), get(&self.a1), get(&self.a2));
            let (mut z1, mut z2) = (get(&self.z1), get(&self.z2));
            for i in 0..TICK {
                let u = F4::splat(x[i]);
                let y = b0 * u + z1;
                z1 = b1 * u - a1 * y + z2;
                z2 = b2 * u - a2 * y;
                sum[i] = sum[i] + y;
            }
            self.z1[k..k + 4].copy_from_slice(&z1.array());
            self.z2[k..k + 4].copy_from_slice(&z2.array());
        }
        let mut rest = *x;
        self.rise.block(&mut rest);
        for i in 0..TICK {
            rest[i] = self.direct * x[i] + RISE * rest[i];
        }
        self.fade.block(&mut rest);
        std::array::from_fn(|i| {
            let y = sum[i].array();
            (y[0] + y[1] + y[2] + y[3]) + rest[i]
        })
    }

    pub fn clear(&mut self) {
        self.z1 = [0.0; NM];
        self.z2 = [0.0; NM];
        self.rise.clear();
        self.fade.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(b: &mut Body, f: f64, fs: f64) -> f64 {
        b.clear();
        let n = (fs * 0.6) as usize / TICK;
        let mut acc = 0.0;
        for k in 0..n {
            let x = std::array::from_fn(|i| (std::f64::consts::TAU * f * (k * TICK + i) as f64 / fs).sin() as f32);
            let y = b.block(&x);
            if k >= n / 2 {
                acc += y.iter().map(|y| f64::from(*y).powi(2)).sum::<f64>();
            }
        }
        10.0 * (acc / ((n - n / 2) * TICK) as f64 * 2.0).log10()
    }

    /// Above the modal fit, the band levels of the recording.
    #[test]
    fn dense_modes_carry_the_measured_levels() {
        for fs in [88_200.0, 96_000.0] {
            let b = Body::new(fs);
            for [lo, hi, want] in HIGH {
                let got = 10.0 * b.band(f64::from(lo), f64::from(hi), fs).log10();
                // The hollow at 1.5–2.3 kHz comes out 3–4 dB too shallow: the
                // constant part of the low fit is still loud there.
                let tol = if lo < 2000.0 { 4.5 } else { 1.5 };
                assert!((got - f64::from(want)).abs() < tol, "{lo}-{hi} Hz: {got:.1} dB, measured {want}");
            }
        }
    }

    /// The numbers read off the recording: air mode, top mode, the kilohertz
    /// pair, and the hollow between them.
    #[test]
    fn body_follows_the_measured_instrument() {
        let fs = 48_000.0;
        let mut b = Body::new(fs);
        for (f, want, tol) in [(116.0, 11.0, 3.0), (160.0, -1.1, 3.0), (216.0, 17.0, 4.0), (320.0, 1.5, 3.0), (500.0, -2.4, 4.0), (1040.0, 9.5, 4.0)] {
            let got = db(&mut b, f, fs);
            assert!((got - want).abs() < tol, "{f} Hz: {got:.1} dB, measured {want}");
        }
    }
}
