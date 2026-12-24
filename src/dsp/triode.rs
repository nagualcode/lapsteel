//! Triode gain stages of both amplifiers (12AX7/7025).
//!
//! Koren's triode equations; each common-cathode stage (plate resistor,
//! bypassed cathode resistor, grid fed through a source resistance with
//! grid current) is solved on its load line once per process and kept as a
//! dense transfer table: grid signal in → plate signal out (inverting,
//! with the tube's own asymmetry: soft cutoff one way, grid-current
//! flattening the other).

use super::{TICK, larger, smaller};

#[derive(Clone, Copy)]
pub struct Koren {
    mu: f64,
    ex: f64,
    kg1: f64,
    kp: f64,
    kvb: f64,
}

pub const T12AX7: Koren = Koren { mu: 100.0, ex: 1.4, kg1: 1060.0, kp: 600.0, kvb: 300.0 };

impl Koren {
    /// Plate current, A.
    pub fn ip(&self, vgk: f64, vpk: f64) -> f64 {
        if vpk <= 0.0 {
            return 0.0;
        }
        let a = self.kp * (1.0 / self.mu + vgk / (self.kvb + vpk * vpk).sqrt());
        let sp = if a > 30.0 { a } else { a.exp().ln_1p() };
        let e1 = vpk / self.kp * sp;
        if e1 <= 0.0 { 0.0 } else { 2.0 * e1.powf(self.ex) / self.kg1 }
    }
}

/// Grid current when the grid goes positive, A.
fn ig(vgk: f64) -> f64 {
    if vgk > 0.0 { vgk.powf(1.5) / 1500.0 } else { 0.0 }
}

/// Points of the transfer tables.
pub const TABLE: usize = 4097;

/// Curves kept as a dense table with straight lines between the points: `C`
/// quantities against the same volts.
pub struct Curve<const C: usize> {
    y: [[f32; C]; TABLE],
    per_volt: f32,
}

impl<const C: usize> Curve<C> {
    /// `f` over ±`range`, worked out from one end to the other.
    pub fn new(range: f64, mut f: impl FnMut(f64) -> [f64; C]) -> Self {
        let step = 2.0 * range / (TABLE - 1) as f64;
        Self { y: std::array::from_fn(|i| f(-range + step * i as f64).map(|v| v as f32)), per_volt: (1.0 / step) as f32 }
    }

    /// Place of `x` in the table and how far it is from there, in points.
    /// Counted from the middle, where the signal lives and a float is finest.
    #[inline(always)]
    fn place(&self, x: f32) -> (i32, f32) {
        const HALF: f32 = (TABLE / 2) as f32;
        let x = smaller(larger(x * self.per_volt, -HALF), HALF - 1.0);
        let i = (x + HALF) as i32;
        (i, x - (i as f32 - HALF))
    }

    /// The point and the next one.
    #[inline(always)]
    fn pair(&self, i: i32) -> ([f32; C], [f32; C]) {
        let i = (i as u32 as usize).min(TABLE - 2);
        (self.y[i], self.y[i + 1])
    }

    /// Values at `x`.
    #[inline(always)]
    pub fn at(&self, x: f32) -> [f32; C] {
        let (i, t) = self.place(x);
        let (a, b) = self.pair(i);
        std::array::from_fn(|c| a[c] + t * (b[c] - a[c]))
    }

    /// A whole tick of values, and the slope of the first of them.
    #[inline(always)]
    pub fn block(&self, x: &[f32; TICK]) -> ([[f32; TICK]; C], [f32; TICK]) {
        let (mut i, mut t) = ([0i32; TICK], [0.0f32; TICK]);
        for n in 0..TICK {
            (i[n], t[n]) = self.place(x[n]);
        }
        let (mut a, mut d) = ([[0.0f32; TICK]; C], [[0.0f32; TICK]; C]);
        for n in 0..TICK {
            let (p, q) = self.pair(i[n]);
            for c in 0..C {
                a[c][n] = p[c];
                d[c][n] = q[c] - p[c];
            }
        }
        let slope = d[0].map(|d| d * self.per_volt);
        for c in 0..C {
            for n in 0..TICK {
                a[c][n] += t[n] * d[c][n];
            }
        }
        (a, slope)
    }

    /// What the curves are worth at rest.
    pub fn middle(&self) -> [f32; C] {
        self.y[TABLE / 2]
    }
}

/// Root of a decreasing function between two bounds: Newton with a numerical
/// slope from a good guess, bisection whenever that would leave the bracket.
pub fn root(mut lo: f64, mut hi: f64, guess: f64, f: impl Fn(f64) -> f64) -> f64 {
    let tol = 1e-13 * (hi - lo).abs().max(1e-9);
    let mut x = guess.clamp(lo, hi);
    for _ in 0..100 {
        let y = f(x);
        if y > 0.0 { lo = x } else { hi = x }
        let e = 1e-6 * (hi - lo).max(1e-9);
        let slope = (f(x + e) - y) / e;
        let next = x - y / slope;
        let next = if slope < 0.0 && next > lo && next < hi { next } else { 0.5 * (lo + hi) };
        if (next - x).abs() < tol || hi - lo < tol {
            return next;
        }
        x = next;
    }
    x
}

/// One tube with its resistors: volts at the grid's source in, volts at the
/// plate out. The curve depends on nothing a player can turn, so it is
/// worked out once and shared by every instance.
#[derive(Clone, Copy)]
pub struct Stage(&'static Curve<1>);

impl Stage {
    /// `b_plus`, plate resistor `ra`, cathode resistor `rk` (bypassed),
    /// grid source resistance `rg`, table covering ±`range` volts.
    pub fn curve(tube: Koren, b_plus: f64, ra: f64, rk: f64, rg: f64, range: f64) -> Curve<1> {
        let plate = |vg: f64, vk: f64, guess: f64| root(vk, b_plus, guess, |vp| b_plus - ra * tube.ip(vg - vk, vp - vk) - vp);
        // Quiescent point.
        let (mut vk, mut vp) = (1.5, 0.7 * b_plus);
        for _ in 0..60 {
            vp = plate(0.0, vk, vp);
            vk = 0.5 * vk + 0.5 * rk * tube.ip(-vk, vp - vk);
        }
        let vp0 = plate(0.0, vk, vp);
        let mut last = b_plus;
        Curve::new(range, |vin| {
            // Grid: vin − vg = rg·ig(vg − vk).
            let vg = if vin <= vk { vin } else { root(vk, vin, vk + 0.1 * (vin - vk), |vg| vin - vg - rg * ig(vg - vk)) };
            last = plate(vg, vk, last);
            [last - vp0]
        })
    }

    pub fn new(curve: &'static Curve<1>) -> Self {
        Self(curve)
    }

    #[inline(always)]
    pub fn block(&self, x: &mut [f32; TICK]) {
        ([*x], _) = self.0.block(x);
    }

    /// Small-signal gain (for calibration and tests).
    pub fn gain(&self) -> f32 {
        (self.0.at(0.01)[0] - self.0.at(-0.01)[0]) / 0.02
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::LazyLock;

    /// A 7025 with 100k/1.5k bypassed: gain ≈ 55–65, plate at ~200 V.
    #[test]
    fn a_preamp_stage_has_the_textbook_gain() {
        static CURVE: LazyLock<Curve<1>> = LazyLock::new(|| Stage::curve(T12AX7, 320.0, 100e3, 1500.0, 34e3, 10.0));
        let s = Stage::new(&CURVE);
        let g = s.gain();
        assert!((-70.0..-45.0).contains(&g), "gain {g}");
        // Asymmetric: positive grid swing flattens sooner than negative.
        assert!(CURVE.at(4.0)[0].abs() < CURVE.at(-4.0)[0].abs() * 1.5);
    }
}
