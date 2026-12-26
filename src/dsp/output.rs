//! What the output valves work into: the transformer and the loudspeaker,
//! and the push-pull pair that shares one.
//!
//! A loudspeaker is not a resistor. Its voice coil has inductance, its cone
//! a resonance that shows up at the terminals as a coil and a condenser in
//! parallel, and a valve that is nearly a current source follows both. The
//! transformer's leakage and losses are part of the same linear system: four
//! states, trapezoidal rule.
//!
//! And the transformer has iron in it. Its inductance is not a number: a
//! small signal finds the domains of the iron stuck and gets little of it, a
//! larger one shakes them loose and gets more, a very large one, or the
//! direct current of a single valve, runs them out. So the bass of these
//! amplifiers grows by a few decibels with the level, turns round in phase
//! while it does, and picks up an octave and a twelfth on the way. The
//! measured amplifiers do exactly that; leaving it out more than doubles the
//! distance to them (docs/CIRCUIT.md §13).

use super::valve::{Pentode, Screen};

const N: usize = 4;
type M = [[f64; N]; N];

/// The iron: i(λ) = λ/L·(1 + (λ/λs)⁴) + Σ clamp(λ)/Lⱼ. The clamps are stops
/// that slip (Prandtl–Ishlinskii): each holds on to the flux like a spring
/// until it lets go.
#[derive(Clone, Copy)]
pub struct Iron {
    /// Inductance with all domains moving, H, and the flux linkage (V·s) at
    /// which it has fallen to a sixth.
    pub l: f64,
    pub sat: f64,
    /// For each stop: how far it gives, V·s, and its inductance, H.
    pub stop: [(f64, f64); 2],
}

impl Iron {
    #[inline(always)]
    fn still(&self, x: f64) -> f64 {
        let q = x / self.sat;
        let q = q * q;
        x / self.l * (1.0 + q * q)
    }
    /// Flux linkage that a direct current keeps up.
    fn flux(&self, i: f64) -> f64 {
        let (mut lo, mut hi) = (0.0, 4.0 * self.sat);
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            if self.still(m) < i { lo = m } else { hi = m }
        }
        lo
    }
}

#[derive(Clone, Copy)]
pub struct LoadSpec {
    /// Turns, whole primary over secondary. Negative: the secondary the
    /// other way round, as the feedback wants it.
    pub n: f64,
    /// Primary: winding resistance, iron, losses in it, leakage.
    pub rp: f64,
    pub iron: Iron,
    pub rc: f64,
    pub leak: f64,
    /// Secondary: winding; voice coil: resistance, inductance, and the
    /// resistance of the eddies across that.
    pub rs: f64,
    pub re: f64,
    pub le: f64,
    pub rle: f64,
    /// The cone in its box: resonance, Hz, mechanical and electrical Q.
    pub f0: f64,
    pub qms: f64,
    pub qes: f64,
}

pub struct Load {
    iron: Iron,
    per_stop: [f64; 2],
    flux: f64,
    slip: [f64; 2],
    /// Magnetising current.
    im: f64,
    half: f64,
    v: f64,
    a: M,
    b: [f64; N],
    /// Rows: volts across the primary (without its winding), volts at the
    /// loudspeaker.
    c: [[f64; N]; 2],
    /// Volts per ampere within the same sample.
    d: [f64; 2],
    cb: [f64; 2],
    x: [f64; N],
    /// What the past adds to both.
    past: [f64; 2],
    u: f64,
    rp: f64,
}

fn inverse(mut m: M) -> M {
    let mut r: M = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
    for c in 0..N {
        let p = (c..N).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs())).expect("rows");
        m.swap(c, p);
        r.swap(c, p);
        let d = 1.0 / m[c][c];
        for k in 0..N {
            m[c][k] *= d;
            r[c][k] *= d;
        }
        for i in (0..N).filter(|&i| i != c) {
            let f = m[i][c];
            for k in 0..N {
                m[i][k] -= f * m[c][k];
                r[i][k] -= f * r[c][k];
            }
        }
    }
    r
}

impl Load {
    pub fn new(p: &LoadSpec, fs: f64) -> Self {
        let w0 = std::f64::consts::TAU * p.f0;
        // The cone as the terminals see it.
        let (res, cm, lm) = (p.re * p.qms / p.qes, p.qes / (w0 * p.re), p.re / (w0 * p.qes));
        let leak = p.leak / (p.n * p.n);
        // States: current in the secondary, current in the voice coil's
        // inductance, volts and current of the moving cone.
        let across = [-p.rc / p.n, 0.0, 0.0, 0.0];
        let speaker = [p.re + p.rle, -p.rle, 1.0, 0.0];
        let cone = [1.0, 0.0, -1.0 / res, -1.0];
        let mut a = [[0.0; N]; N];
        for k in 0..N {
            a[0][k] = (across[k] / p.n - speaker[k] - if k == 0 { p.rs } else { 0.0 }) / leak;
            a[2][k] = cone[k] / cm;
        }
        a[1] = [p.rle / p.le, -p.rle / p.le, 0.0, 0.0];
        a[3][2] = 1.0 / lm;
        let b = [p.rc / p.n / leak, 0.0, 0.0, 0.0];
        let (c, d) = ([across, speaker], [p.rc, 0.0]);
        // x' = (I − hA)⁻¹((I + hA)x + hB(u + u')), and the outputs of the
        // next sample written with x and u of this one.
        let h = 0.5 / fs;
        let eye = |s: f64| -> M { std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j)) + s * h * a[i][j])) };
        let q = inverse(eye(-1.0));
        let plus = eye(1.0);
        let ad: M = std::array::from_fn(|i| std::array::from_fn(|j| (0..N).map(|k| q[i][k] * plus[k][j]).sum()));
        let bd: [f64; N] = std::array::from_fn(|i| (0..N).map(|k| q[i][k] * h * b[k]).sum());
        let cc: [[f64; N]; 2] = std::array::from_fn(|r| std::array::from_fn(|j| (0..N).map(|k| c[r][k] * ad[k][j]).sum()));
        let cb: [f64; 2] = std::array::from_fn(|r| (0..N).map(|k| c[r][k] * bd[k]).sum());
        Self {
            iron: p.iron,
            per_stop: p.iron.stop.map(|s| 1.0 / s.1),
            flux: 0.0,
            slip: [0.0; 2],
            im: 0.0,
            half: h,
            v: 0.0,
            a: ad,
            b: bd,
            c: cc,
            d: std::array::from_fn(|r| cb[r] + d[r]),
            cb,
            x: [0.0; N],
            past: [0.0; 2],
            u: 0.0,
            rp: p.rp,
        }
    }

    /// For a primary current i that is still to be found: ohms and volts
    /// lost between supply and plate, ohms and volts at the loudspeaker.
    #[inline(always)]
    pub fn ahead(&self) -> [f64; 4] {
        let ([z, s], [p, q]) = (self.d, self.past);
        [z + self.rp, p - z * self.im, s, q - s * self.im]
    }

    /// It has been found: move on.
    #[inline(always)]
    pub fn step(&mut self, i: f64) {
        let u = i - self.im;
        let du = self.u + u;
        let x = self.x;
        let mut n = [0.0; N];
        for r in 0..N {
            n[r] = self.b[r] * du + self.a[r][0] * x[0] + self.a[r][1] * x[1] + self.a[r][2] * x[2] + self.a[r][3] * x[3];
        }
        // The iron a step ahead: its volts change little in a sample, and
        // the current it draws hardly at all.
        let v = self.past[0] + self.d[0] * u;
        let dl = self.half * (3.0 * v - self.v);
        self.v = v;
        self.flux += dl;
        let mut im = self.iron.still(self.flux);
        for (s, ((r, _), per)) in self.slip.iter_mut().zip(self.iron.stop.iter().zip(self.per_stop)) {
            *s = (*s + dl).clamp(-r, *r);
            im += *s * per;
        }
        self.im = im;
        self.x = n;
        self.u = u;
        for r in 0..2 {
            let c = &self.c[r];
            self.past[r] = self.cb[r] * u + c[0] * n[0] + c[1] * n[1] + c[2] * n[2] + c[3] * n[3];
        }
    }

    /// At rest under a direct current.
    pub fn rest(&mut self, i: f64) {
        (self.x, self.past, self.u, self.v) = ([0.0; N], [0.0; 2], 0.0, 0.0);
        (self.flux, self.slip, self.im) = (self.iron.flux(i), [0.0; 2], i);
    }
}

/// Two pentodes on either end of a centre-tapped primary. The load sees half
/// the difference of their currents, referred to the whole winding.
pub struct PushPull {
    pub load: Load,
    /// Volts across half the primary at the last sample, and how it moves.
    e: f64,
    de: f64,
    pub i: [f64; 2],
}

/// Current of a valve, and how it goes with its grid and with the volts
/// across half the primary.
#[derive(Clone, Copy, Default)]
pub struct Pull {
    pub i: f64,
    pub dg: f64,
    pub de: f64,
}

impl PushPull {
    pub fn new(load: Load) -> Self {
        Self { load, e: 0.0, de: 0.0, i: [0.0; 2] }
    }
    pub fn rest(&mut self) {
        self.load.rest(0.0);
        (self.e, self.de) = (0.0, 0.0);
    }
    /// A first guess for the half-primary volts.
    #[inline(always)]
    pub fn guess(&self) -> f64 {
        self.e + self.de
    }
    /// Ohms and volts of the half primary for a difference of currents,
    /// ohms and volts of the loudspeaker for the same.
    #[inline(always)]
    pub fn ahead(&self) -> [f64; 4] {
        let [z, s, r, q] = self.load.ahead();
        [0.25 * (z - self.load.rp), 0.5 * s, 0.5 * r, q]
    }
    /// Both valves with grids `g` against the cathode, `b` volts from the
    /// centre tap to the cathode, `e` across each half.
    #[inline(always)]
    pub fn pull(&self, v: &Pentode, scr: &Screen, g: [f64; 2], b: f64, e: f64) -> [Pull; 2] {
        let one = |g: f64, side: f64| {
            let (a, da) = v.grid(g, scr);
            let (i, dia, die) = v.plate(a, b - side * e, self.load.rp);
            Pull { i, dg: dia * da, de: -side * die }
        };
        [one(g[0], 1.0), one(g[1], -1.0)]
    }
    #[inline(always)]
    pub fn step(&mut self, i: [f64; 2], e: f64) {
        self.i = i;
        self.de = e - self.e;
        self.e = e;
        self.load.step(0.5 * (i[0] - i[1]));
    }
}
