//! Valves as currents, for the amplifiers that are solved sample by sample.
//!
//! A triode after Dempwolf & Zölzer (DAFx 2011): what the cathode sends out
//! depends on a single number, s = v_ak/µ + v_gk, and what the grid keeps of
//! it on v_gk alone. A power pentode after Koren: plate current is a
//! product, A(grid, screen)·h(plate), and A of a grid in proportion to the
//! screen is a curve of one variable too. Every curve is worked out once per
//! process and kept as a table with straight lines between the points.
//!
//! Koren's knee is an arctangent. Here it is a hyperbola, v/(v + k), as near
//! to the measured amplifiers as the other and much handier: a load line
//! cuts a hyperbola where a square root says it does, so the plate never has
//! to be searched for.

/// A curve of one variable, as value and step to the next point.
pub struct Line {
    lo: f64,
    per: f64,
    y: Box<[[f32; 2]]>,
}

impl Line {
    pub fn new(lo: f64, hi: f64, n: usize, f: impl Fn(f64) -> f64) -> Self {
        let h = (hi - lo) / n as f64;
        let v: Vec<f64> = (0..=n + 1).map(|i| f(lo + h * i as f64)).collect();
        Self { lo, per: 1.0 / h, y: v.windows(2).map(|w| [w[0] as f32, (w[1] - w[0]) as f32]).collect() }
    }

    /// Value and slope at `x`; past either end the last line goes on.
    #[inline(always)]
    pub fn at(&self, x: f64) -> (f64, f64) {
        let t = (x - self.lo) * self.per;
        let t = if t > 0.0 { t } else { 0.0 };
        let i = (t as i32 as usize).min(self.y.len() - 1);
        let [a, d] = self.y[i];
        let d = f64::from(d);
        (f64::from(a) + (t - i as f64) * d, d * self.per)
    }
}

fn softplus(x: f64) -> f64 {
    if x > 35.0 { x } else { x.exp().ln_1p() }
}

/// Cathode: I = g·(ln(1 + e^{c·s})/c)^γ. Grid: the same with its own three.
#[derive(Clone, Copy)]
pub struct TriodeSpec {
    pub g: f64,
    pub c: f64,
    pub gamma: f64,
    pub mu: f64,
    pub gg: f64,
    pub cg: f64,
    pub xi: f64,
}

/// 12AX7 [ART: Dempwolf & Zölzer, table 1].
pub const T12AX7: TriodeSpec = TriodeSpec { g: 2.242e-3, c: 3.40, gamma: 1.26, mu: 103.2, gg: 6.177e-4, cg: 9.901, xi: 1.314 };

pub struct Triode {
    /// Cathode current against s, grid current against v_gk.
    pub ik: Line,
    pub ig: Line,
    pub per_mu: f64,
}

impl Triode {
    pub fn new(p: TriodeSpec) -> Self {
        Self {
            ik: Line::new(-14.0 / p.c, 700.0 / p.mu + 4.0, 3000, move |s| p.g * (softplus(p.c * s) / p.c).powf(p.gamma)),
            ig: Line::new(-14.0 / p.cg, 12.0, 3000, move |v| p.gg * (softplus(p.cg * v) / p.cg).powf(p.xi)),
            per_mu: 1.0 / p.mu,
        }
    }

    /// The same valve over a bare cathode resistor: still a curve of one
    /// variable, now v_a/µ + v_g with both against ground (less
    /// (1 + 1/µ)·r·i for any other current i pushed into the resistor).
    pub fn over(&self, r: f64) -> Line {
        let q = r * (1.0 + self.per_mu);
        Line::new(-6.0, 14.0, 4000, |s| {
            let (mut lo, mut hi) = (0.0, 0.02);
            for _ in 0..50 {
                let m = 0.5 * (lo + hi);
                if self.ik.at(s - q * m).0 > m { lo = m } else { hi = m }
            }
            0.5 * (lo + hi)
        })
    }
}

/// Koren's constants, the grid's three as for the triode, and the volts at
/// which half of the saturated plate current flows.
#[derive(Clone, Copy)]
pub struct PentodeSpec {
    pub mu: f64,
    pub ex: f64,
    pub kg1: f64,
    pub kg2: f64,
    pub kp: f64,
    pub knee: f64,
    pub gg: f64,
    pub cg: f64,
    pub xi: f64,
}

pub struct Pentode {
    /// Saturated plate current over v_g2k^ex, and screen current over
    /// v_g2k^1.5, both against v_gk/v_g2k; grid current against v_gk.
    a: Line,
    s: Line,
    pub ig: Line,
    ex: f64,
    knee: f64,
}

/// What the screen's volts do to the curves.
#[derive(Clone, Copy)]
pub struct Screen {
    per: f64,
    a: f64,
    s: f64,
    ex: f64,
}

impl Screen {
    /// The same for a screen `dv` volts higher (a few).
    #[inline(always)]
    pub fn moved(&self, dv: f64) -> Self {
        let x = dv * self.per;
        Self { per: self.per * (1.0 - x), a: self.a * (1.0 + self.ex * x), s: self.s * (1.0 + 1.5 * x), ex: self.ex }
    }
}

impl Pentode {
    pub fn new(p: PentodeSpec) -> Self {
        Self {
            a: Line::new(-0.30, 0.12, 4000, move |r| std::f64::consts::PI / p.kg1 * (softplus(p.kp * (1.0 / p.mu + r)) / p.kp).powf(p.ex)),
            s: Line::new(-0.30, 0.12, 2000, move |r| (1.0 / p.mu + r).max(0.0).powf(1.5) / p.kg2),
            ig: Line::new(-14.0 / p.cg, 40.0, 4000, move |v| p.gg * (softplus(p.cg * v) / p.cg).powf(p.xi)),
            ex: p.ex,
            knee: p.knee,
        }
    }

    pub fn screen(&self, vg2k: f64) -> Screen {
        let v = vg2k.max(20.0);
        Screen { per: 1.0 / v, a: v.powf(self.ex), s: v * v.sqrt(), ex: self.ex }
    }

    /// Saturated plate current for a grid, and its slope.
    #[inline(always)]
    pub fn grid(&self, vgk: f64, s: &Screen) -> (f64, f64) {
        let (a, d) = self.a.at(vgk * s.per);
        (a * s.a, d * s.a * s.per)
    }

    #[inline(always)]
    pub fn screen_current(&self, vgk: f64, s: &Screen) -> f64 {
        self.s.at(vgk * s.per).0 * s.s
    }

    /// Plate current of a valve that would pass `a` saturated, fed from `e`
    /// volts through `z` ohms: the current, dI/da and dI/de.
    #[inline(always)]
    pub fn plate(&self, a: f64, e: f64, z: f64) -> (f64, f64, f64) {
        let e = if e > 0.0 { e } else { 0.0 };
        let k = self.knee;
        let b = k + a * z - e;
        let v = 0.5 * ((b * b + 4.0 * e * k).sqrt() - b);
        let q = 1.0 / (v + k);
        let (h, dh) = (v * q, k * q * q);
        let y = 1.0 / (1.0 + a * dh * z);
        (a * h, h * y, a * dh * y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The book's working point: 250 V, −2 V, 1.2 mA, 1.6 mA/V.
    #[test]
    fn a_12ax7_is_a_12ax7() {
        let t = Triode::new(T12AX7);
        let (i, d) = t.ik.at(250.0 * t.per_mu - 2.0);
        assert!((0.8e-3..1.6e-3).contains(&i), "{} mA", i * 1e3);
        assert!((1.2e-3..2.2e-3).contains(&d), "{} mA/V", d * 1e3);
    }

    /// The plate really is where the load line says.
    #[test]
    fn the_square_root_is_right() {
        let p = Pentode::new(PentodeSpec { mu: 10.7, ex: 1.31, kg1: 1672.0, kg2: 4500.0, kp: 41.0, knee: 10.0, gg: 1e-3, cg: 9.0, xi: 1.5 });
        for (a, e, z) in [(0.05, 330.0, 8000.0), (0.12, 330.0, 8000.0), (0.09, 40.0, 100.0), (0.0, 300.0, 5000.0)] {
            let (i, da, de) = p.plate(a, e, z);
            let v = e - z * i;
            assert!((i - a * v / (v + 10.0)).abs() < 1e-9, "{a} {e} {z}");
            let (x, y) = (p.plate(a + 1e-7, e, z).0, p.plate(a, e + 1e-4, z).0);
            assert!(((x - i) / 1e-7 - da).abs() < 1e-3 && ((y - i) / 1e-4 - de).abs() < 1e-6);
        }
    }
}
