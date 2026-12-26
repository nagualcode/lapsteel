//! The instrument, stage by stage (see `docs/CIRCUIT.md`):
//!
//! key → player (which string, where the bar goes, when it rolls) → pick →
//! string (two polarisations of a stiff, lossy waveguide) ⇄ steel bar (a
//! moving end that slides, hums over the windings and leaks a little past
//! itself) → pickup flux (or a koa body and a microphone) → tone circuit →
//! volume pedal → valve amplifier, loudspeaker, spring reverb.

pub mod bar;
#[cfg(test)]
mod bench;
pub mod body;
pub mod combo;
pub mod echo;
pub mod engine;
pub mod lagoon;
pub mod mna;
pub mod output;
pub mod pack;
pub mod pickup;
pub mod player;
pub mod prewar;
pub mod resample;
pub mod reverb;
pub mod simd;
pub mod space;
pub mod speaker;
mod speaker_data;
pub mod stage_amp;
pub mod string;
pub mod strings;
#[cfg(test)]
mod trials;
pub mod triode;
pub mod valve;

use simd::F4;

/// Strings on the instrument (six-string tunings leave two unused).
pub const NS: usize = 8;

/// Internal samples per control tick (bar position, damping, glides). Every
/// stage works on blocks of this length.
pub const TICK: usize = 16;

/// Host samples the stages after the amplifier take at a time: a tick is one
/// or two of these, depending on the host's rate.
pub const HOP: usize = 8;

#[inline]
pub fn midi_hz(note: f64, a4: f64) -> f64 {
    a4 * 2f64.powf((note - 69.0) / 12.0)
}

/// The larger and the smaller of two: one instruction, where `f32::max` and
/// `min` spend half a dozen on what to do with a NaN (here the second value
/// wins).
#[inline(always)]
pub fn larger(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}
#[inline(always)]
pub fn smaller(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// e^(−x) for x ≥ 0, to better than 1e-13. Most of the losses it is asked
/// about are small, and a few terms of the series are enough.
#[inline]
pub fn exp_neg(x: f64) -> f64 {
    if x < 0.02 {
        1.0 - x * (1.0 - x * (1.0 / 2.0) * (1.0 - x * (1.0 / 3.0) * (1.0 - x * (1.0 / 4.0) * (1.0 - x * (1.0 / 5.0) * (1.0 - x * (1.0 / 6.0))))))
    } else {
        (-x).exp()
    }
}

/// Current of a rectifier that charges a condenser once every cycle of
/// `phase` (0..1): a gulp over a quarter of it, nothing in between; less its
/// mean, which is 1.
pub fn gulp(phase: f64) -> f64 {
    let x = (phase - 0.5) * 4.0;
    if x.abs() < 0.5 { 4.0 * 2.0 * (std::f64::consts::PI * x).cos().powi(2) - 1.0 } else { -1.0 }
}

/// Small deterministic PRNG (xorshift32) with a cheap Gaussian.
#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        let mut r = Self(seed | 1);
        for _ in 0..6 {
            r.next_u32();
        }
        r
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [0, 1).
    #[inline]
    pub fn uni(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// Uniform in [-1, 1).
    #[inline]
    pub fn bi(&mut self) -> f32 {
        2.0 * self.uni() - 1.0
    }
    /// Approximately N(0, 1): sum of four uniforms, rescaled.
    #[inline]
    pub fn gauss(&mut self) -> f32 {
        let s = self.uni() + self.uni() + self.uni() + self.uni();
        (s - 2.0) * 1.732_050_8
    }
}

/// A slow sine as four turning vectors, a sample apart.
#[derive(Clone, Copy)]
pub struct Phasor {
    x: F4,
    y: F4,
    /// Four samples' turn: cosine and sine.
    turn: (F4, F4),
}

impl Phasor {
    pub fn new(hz: f64, fs: f64) -> Self {
        let w = std::f64::consts::TAU * hz / fs;
        let at = |f: fn(f64) -> f64| F4::new(std::array::from_fn(|i| f(w * (i + 1) as f64) as f32));
        Self { x: at(f64::cos), y: at(f64::sin), turn: (F4::splat((4.0 * w).cos() as f32), F4::splat((4.0 * w).sin() as f32)) }
    }
    /// The next tick of it.
    #[inline(always)]
    pub fn block(&mut self) -> [f32; TICK] {
        let mut out = [0.0f32; TICK];
        let (c, s) = self.turn;
        for out in out.chunks_exact_mut(4) {
            out.copy_from_slice(&self.y.array());
            (self.x, self.y) = (self.x * c - self.y * s, self.x * s + self.y * c);
        }
        // Rounding would let the length drift; this pulls it back to one.
        let m = F4::splat(1.5) - F4::splat(0.5) * (self.x * self.x + self.y * self.y);
        (self.x, self.y) = (self.x * m, self.y * m);
        out
    }
}

/// One-pole smoother that lands exactly on its target.
#[derive(Clone, Copy)]
pub struct Smooth {
    pub v: f32,
    pub k: f32,
}

impl Smooth {
    pub fn new(v: f32, k: f32) -> Self {
        Self { v, k }
    }
    /// Returns true while moving.
    #[inline]
    pub fn step(&mut self, target: f32) -> bool {
        let d = target - self.v;
        if d.abs() < 1e-5 {
            self.v = target;
            false
        } else {
            self.v += d * self.k;
            true
        }
    }
}

/// y[n] = u[n] + a·y[n−1], worked out four samples at a time from the last
/// output and the inputs alone. One after another, each sample would have to
/// wait for the arithmetic of the one before.
#[derive(Clone, Copy)]
pub struct Recur {
    a: f32,
    /// What the last output and the first three inputs put into the next
    /// four outputs.
    c: [F4; 4],
}

impl Recur {
    pub fn new(a: f64) -> Self {
        let p = [1.0, a, a * a, a * a * a, a * a * a * a].map(|v| v as f32);
        Self { a: p[1], c: [F4::new([p[1], p[2], p[3], p[4]]), F4::new([1.0, p[1], p[2], p[3]]), F4::new([0.0, 1.0, p[1], p[2]]), F4::new([0.0, 0.0, 1.0, p[1]])] }
    }
    /// Four inputs in, four outputs out.
    #[inline(always)]
    pub fn four(&self, y: &mut f32, u: F4) -> F4 {
        // Only the last output has to wait for the four before.
        let [u0, u1, u2, u3] = u.array();
        let new = (self.c[1] * F4::splat(u0) + self.c[2] * F4::splat(u1)) + (self.c[3] * F4::splat(u2) + F4::new([0.0, 0.0, 0.0, u3]));
        let out = new + self.c[0] * F4::splat(*y);
        *y = out.array()[3];
        out
    }

    /// `u` in, y out, in place; `y` is the last output.
    #[inline(always)]
    pub fn run<const N: usize>(&self, y: &mut f32, u: &mut [f32; N]) {
        let mut u = u.chunks_exact_mut(4);
        for u in &mut u {
            u.copy_from_slice(&self.four(y, F4::of(u)).array());
        }
        for u in u.into_remainder() {
            *u += self.a * *y;
            *y = *u;
        }
    }
}

/// First-order high-pass (bilinear).
#[derive(Clone, Copy)]
pub struct HighPass {
    b: f32,
    a: Recur,
    x1: f32,
    y1: f32,
}

impl HighPass {
    pub fn new(fc: f64, fs: f64) -> Self {
        let k = (std::f64::consts::PI * fc / fs).tan();
        Self { b: (1.0 / (1.0 + k)) as f32, a: Recur::new((1.0 - k) / (1.0 + k)), x1: 0.0, y1: 0.0 }
    }
    #[inline(always)]
    pub fn block<const N: usize>(&mut self, x: &mut [f32; N]) {
        let mut last = self.x1;
        for x in x.iter_mut() {
            let now = *x;
            *x = self.b * (now - last);
            last = now;
        }
        self.x1 = last;
        self.a.run(&mut self.y1, x);
    }
    pub fn clear(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

/// First-order low-pass (bilinear).
#[derive(Clone, Copy)]
pub struct LowPass {
    b: f32,
    a: Recur,
    x1: f32,
    y1: f32,
}

impl LowPass {
    pub fn new(fc: f64, fs: f64) -> Self {
        let k = (std::f64::consts::PI * fc.min(0.49 * fs) / fs).tan();
        Self { b: (k / (1.0 + k)) as f32, a: Recur::new((1.0 - k) / (1.0 + k)), x1: 0.0, y1: 0.0 }
    }
    #[inline(always)]
    pub fn block<const N: usize>(&mut self, x: &mut [f32; N]) {
        let mut last = self.x1;
        for x in x.iter_mut() {
            let now = *x;
            *x = self.b * (now + last);
            last = now;
        }
        self.x1 = last;
        self.a.run(&mut self.y1, x);
    }
    pub fn clear(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

/// RBJ biquad (transposed direct form II). In double precision: at these low
/// frequencies and high rates, single leaves a rumble of rounding errors
/// 60–85 dB under the music, and a scalar costs the same either way.
#[derive(Clone, Copy, Default)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

#[derive(Clone, Copy)]
pub enum Bq {
    Lp,
    Hp,
    Peak(f64),
    /// High shelf, gain in dB.
    High(f64),
}

impl Biquad {
    pub fn new(kind: Bq, f: f64, q: f64, fs: f64) -> Self {
        let mut b = Self::default();
        b.set(kind, f, q, fs);
        b
    }
    pub fn set(&mut self, kind: Bq, f: f64, q: f64, fs: f64) {
        let w = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) / fs;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Bq::Lp => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            Bq::Hp => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            Bq::Peak(db) => {
                let a = 10f64.powf(db / 40.0);
                (1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a)
            }
            Bq::High(db) => {
                let a = 10f64.powf(db / 40.0);
                let r = 2.0 * a.sqrt() * al;
                (
                    a * ((a + 1.0) + (a - 1.0) * c + r),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                    a * ((a + 1.0) + (a - 1.0) * c - r),
                    (a + 1.0) - (a - 1.0) * c + r,
                    2.0 * ((a - 1.0) - (a + 1.0) * c),
                    (a + 1.0) - (a - 1.0) * c - r,
                )
            }
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }
    #[inline(always)]
    pub fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
    pub fn clear(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// tanh, rational approximation (smooth, monotone, |err| < 2.5 %).
#[inline]
pub fn tanh_fast(x: f32) -> f32 {
    let x = smaller(larger(x, -3.0), 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Audio-taper pot: fraction of the track below the wiper.
#[inline]
pub fn audio_taper(x: f64) -> f64 {
    ((10f64.powf(2.0 * x.clamp(0.0, 1.0)) - 1.0) / 99.0).clamp(0.0, 1.0)
}
