//! Small linear circuits solved by modified nodal analysis with
//! trapezoidal companion models (exactly the bilinear transform of the
//! circuit). The admittance matrix is inverted once whenever a part value
//! changes (a knob), and boiled down to what the capacitors and coils
//! remember: each sample is then a 4×4 matrix-vector product, whatever the
//! number of nodes.

use super::TICK;

/// Nodes and memories (capacitors, coils) a circuit can have.
pub const MAXN: usize = 8;
const MEM: usize = 4;

#[derive(Clone, Copy)]
enum Kind {
    R,
    C,
    L,
}

#[derive(Clone, Copy)]
struct Elem {
    kind: Kind,
    a: usize, // node index + 1 (0 = ground)
    b: usize,
    value: f64,
}

/// A linear network driven by one voltage source through a series
/// resistor into node `inp` (Norton equivalent).
pub struct Net {
    n: usize,
    elems: [Elem; 16],
    ne: usize,
    inp: usize,
    g_in: f64,
    out: usize,
    t: f64,
    /// What each capacitor and coil remembers: the current source of its
    /// companion model.
    h: [f64; MEM],
    /// h' = Σ a[q]·h[q] + b·u, out = c·h + d·u (`a` by columns).
    a: [[f64; MEM]; MEM],
    b: [f64; MEM],
    c: [f64; MEM],
    d: f64,
}

impl Net {
    /// `n` internal nodes (1-based in the element list), source resistor
    /// `r_src` into node `inp`, output at node `out`.
    pub fn new(n: usize, inp: usize, r_src: f64, out: usize, fs: f64) -> Self {
        let e = Elem { kind: Kind::R, a: 0, b: 0, value: 1.0 };
        Self { n, elems: [e; 16], ne: 0, inp, g_in: 1.0 / r_src, out, t: 1.0 / fs, h: [0.0; MEM], a: [[0.0; MEM]; MEM], b: [0.0; MEM], c: [0.0; MEM], d: 0.0 }
    }

    fn push(&mut self, kind: Kind, a: usize, b: usize, value: f64) -> usize {
        let i = self.ne;
        self.elems[i] = Elem { kind, a, b, value };
        self.ne += 1;
        i
    }
    pub fn r(&mut self, a: usize, b: usize, ohms: f64) -> usize {
        self.push(Kind::R, a, b, ohms)
    }
    pub fn c(&mut self, a: usize, b: usize, farads: f64) -> usize {
        self.push(Kind::C, a, b, farads)
    }
    pub fn l(&mut self, a: usize, b: usize, henries: f64) -> usize {
        self.push(Kind::L, a, b, henries)
    }

    /// Change a part value (call `build` afterwards).
    pub fn set(&mut self, idx: usize, value: f64) {
        self.elems[idx].value = value;
    }
    pub fn set_source(&mut self, r_src: f64) {
        self.g_in = 1.0 / r_src;
    }

    /// Work out the per-sample form again. What the parts remember is kept
    /// (a turned knob does not click).
    pub fn build(&mut self) {
        let n = self.n;
        let mut m = [[0.0f64; MAXN]; MAXN];
        m[self.inp - 1][self.inp - 1] += self.g_in;
        let g = |e: &Elem| match e.kind {
            Kind::R => 1.0 / e.value.max(1e-3),
            Kind::C => 2.0 * e.value / self.t,
            Kind::L => self.t / (2.0 * e.value),
        };
        for e in &self.elems[..self.ne] {
            let (a, b, g) = (e.a, e.b, g(e));
            if a > 0 {
                m[a - 1][a - 1] += g;
            }
            if b > 0 {
                m[b - 1][b - 1] += g;
            }
            if a > 0 && b > 0 {
                m[a - 1][b - 1] -= g;
                m[b - 1][a - 1] -= g;
            }
        }
        // Gauss–Jordan inverse with partial pivoting.
        let mut inv = [[0.0f64; MAXN]; MAXN];
        for i in 0..n {
            inv[i][i] = 1.0;
        }
        for col in 0..n {
            let mut p = col;
            for r in col + 1..n {
                if m[r][col].abs() > m[p][col].abs() {
                    p = r;
                }
            }
            m.swap(col, p);
            inv.swap(col, p);
            let d = m[col][col];
            let d = if d.abs() < 1e-300 { 1e-300 } else { d };
            for k in 0..n {
                m[col][k] /= d;
                inv[col][k] /= d;
            }
            for r in 0..n {
                if r != col {
                    let f = m[r][col];
                    if f != 0.0 {
                        for k in 0..n {
                            m[r][k] -= f * m[col][k];
                            inv[r][k] -= f * inv[col][k];
                        }
                    }
                }
            }
        }
        // Volts at node i for one ampere into node j (ground is node 0).
        let z = |i: usize, j: usize| if i == 0 || j == 0 { 0.0 } else { inv[i - 1][j - 1] };
        // A capacitor pushes its memory out of `a`, a coil pulls it; both
        // see twice the current of their conductance come back.
        let mut mem = self.elems[..self.ne].iter().filter(|e| !matches!(e.kind, Kind::R)).map(|e| {
            let s = if matches!(e.kind, Kind::C) { 1.0 } else { -1.0 };
            (e.a, e.b, g(e), s)
        });
        let mem: [Option<(usize, usize, f64, f64)>; MEM] = std::array::from_fn(|_| mem.next());
        (self.a, self.b, self.c) = ([[0.0; MEM]; MEM], [0.0; MEM], [0.0; MEM]);
        for (q, eq) in mem.iter().enumerate() {
            let Some((aq, bq, _, sq)) = *eq else { continue };
            for (r, er) in mem.iter().enumerate() {
                let Some((ar, br, gr, sr)) = *er else { continue };
                let across = z(ar, aq) - z(ar, bq) - z(br, aq) + z(br, bq);
                self.a[q][r] = 2.0 * gr * sq * across - if q == r { sr } else { 0.0 };
            }
            self.c[q] = sq * (z(self.out, aq) - z(self.out, bq));
        }
        for (r, er) in mem.iter().enumerate() {
            let Some((ar, br, gr, _)) = *er else { continue };
            self.b[r] = 2.0 * gr * self.g_in * (z(ar, self.inp) - z(br, self.inp));
        }
        self.d = self.g_in * z(self.out, self.inp);
    }

    pub fn clear(&mut self) {
        self.h = [0.0; MEM];
    }

    /// Nothing left in the parts worth hearing (volts across the coil's
    /// load would be below a picovolt).
    pub fn is_still(&self) -> bool {
        self.h.iter().zip(&self.c).all(|(h, c)| (h * c).abs() < 1e-12)
    }

    /// Source volts in, volts at the output node out.
    #[inline]
    pub fn block(&mut self, x: &mut [f32; TICK]) {
        for x in x {
            *x = self.run(f64::from(*x)) as f32;
        }
    }

    #[inline(always)]
    fn run(&mut self, u: f64) -> f64 {
        let h = self.h;
        let mut y = self.d * u;
        let mut next = [0.0f64; MEM];
        for r in 0..MEM {
            next[r] = self.b[r] * u;
        }
        for q in 0..MEM {
            y += self.c[q] * h[q];
            for r in 0..MEM {
                next[r] += self.a[q][r] * h[q];
            }
        }
        self.h = next;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RC low-pass: −3 dB at 1/(2πRC).
    #[test]
    fn rc_lowpass_corner() {
        let fs = 96_000.0;
        let (r, c) = (10_000.0, 10e-9);
        let fc = 1.0 / (2.0 * std::f64::consts::PI * r * c);
        let mut net = Net::new(1, 1, r, 1, fs);
        net.c(1, 0, c);
        net.build();
        let mut acc = 0.0;
        let n = 96_000;
        for k in 0..n {
            let x = (2.0 * std::f64::consts::PI * fc * k as f64 / fs).sin();
            let y = net.run(x);
            if k > n / 2 {
                acc += y * y;
            }
        }
        let g = (acc / (n / 2) as f64 * 2.0).sqrt();
        assert!((20.0 * g.log10() + 3.01).abs() < 0.1, "{}", 20.0 * g.log10());
    }

    /// Series RL into a resistor: −3 dB at (R1+R2)/(2πL).
    #[test]
    fn rl_lowpass_corner() {
        let fs = 96_000.0;
        let (r1, l, r2) = (1_000.0, 0.5, 9_000.0);
        let fc = (r1 + r2) / (2.0 * std::f64::consts::PI * l);
        let mut net = Net::new(2, 1, r1, 2, fs);
        net.l(1, 2, l);
        net.r(2, 0, r2);
        net.build();
        let mut acc = 0.0;
        let n = 96_000;
        for k in 0..n {
            let x = (2.0 * std::f64::consts::PI * fc * k as f64 / fs).sin();
            let y = net.run(x);
            if k > n / 2 {
                acc += y * y;
            }
        }
        let g = (acc / (n / 2) as f64 * 2.0).sqrt() / 0.9;
        assert!((20.0 * g.log10() + 3.01).abs() < 0.15, "{}", 20.0 * g.log10());
    }
}
