//! Small linear circuits solved by modified nodal analysis with
//! trapezoidal companion models (exactly the bilinear transform of the
//! circuit). The admittance matrix is inverted once whenever a part value
//! changes (a knob), and boiled down to what the capacitors and coils
//! remember: each sample is then a small matrix-vector product, whatever the
//! number of nodes.
//!
//! A network has two ports. Most are fed a voltage through a resistor at the
//! first and listened to at the second ([`Net::block`]). One that sits
//! between two valves does not know its currents until the valves have been
//! solved: [`Net::ahead`] gives the volts at both ports with nothing flowing
//! in, [`Net::ohms`] what each ampere adds, and [`Net::step`] moves on once
//! the currents are known.

use super::TICK;

/// Nodes a circuit can have.
pub const MAXN: usize = 8;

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

/// A linear network with `M` memories (capacitors, coils).
pub struct Net<const M: usize = 4> {
    n: usize,
    elems: [Elem; 18],
    ne: usize,
    /// Nodes of the two ports, and the conductance of the source at the
    /// first.
    port: [usize; 2],
    g_in: f64,
    t: f64,
    /// What each capacitor and coil remembers: the current source of its
    /// companion model.
    h: [f64; M],
    /// h' = Σ a[q]·h[q] + b₀·i₀ + b₁·i₁ (`a` by columns), v = c·h + z·i.
    a: [[f64; M]; M],
    b: [[f64; M]; 2],
    c: [[f64; M]; 2],
    z: [[f64; 2]; 2],
}

impl<const M: usize> Net<M> {
    /// `n` internal nodes (1-based in the element list), source resistor
    /// `r_src` into node `inp`, output at node `out`.
    pub fn new(n: usize, inp: usize, r_src: f64, out: usize, fs: f64) -> Self {
        let e = Elem { kind: Kind::R, a: 0, b: 0, value: 1.0 };
        Self { n, elems: [e; 18], ne: 0, port: [inp, out], g_in: 1.0 / r_src, t: 1.0 / fs, h: [0.0; M], a: [[0.0; M]; M], b: [[0.0; M]; 2], c: [[0.0; M]; 2], z: [[0.0; 2]; 2] }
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
        m[self.port[0] - 1][self.port[0] - 1] += self.g_in;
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
        let mem: [Option<(usize, usize, f64, f64)>; M] = std::array::from_fn(|_| mem.next());
        (self.a, self.b, self.c) = ([[0.0; M]; M], [[0.0; M]; 2], [[0.0; M]; 2]);
        for (q, eq) in mem.iter().enumerate() {
            let Some((aq, bq, gq, sq)) = *eq else { continue };
            for (r, er) in mem.iter().enumerate() {
                let Some((ar, br, gr, sr)) = *er else { continue };
                let across = z(ar, aq) - z(ar, bq) - z(br, aq) + z(br, bq);
                self.a[q][r] = 2.0 * gr * sq * across - if q == r { sr } else { 0.0 };
            }
            for (p, port) in self.port.into_iter().enumerate() {
                self.c[p][q] = sq * (z(port, aq) - z(port, bq));
                self.b[p][q] = 2.0 * gq * (z(aq, port) - z(bq, port));
            }
        }
        self.z = self.port.map(|p| self.port.map(|q| z(p, q)));
    }

    pub fn clear(&mut self) {
        self.h = [0.0; M];
    }

    /// Nothing left in the parts worth hearing (volts across the coil's
    /// load would be below a picovolt).
    pub fn is_still(&self) -> bool {
        self.h.iter().zip(&self.c[1]).all(|(h, c)| (h * c).abs() < 1e-12)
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
        let i = self.g_in * u;
        let y = self.ahead()[1] + self.z[1][0] * i;
        self.step([i, 0.0]);
        y
    }

    /// Volts at both ports with nothing flowing in.
    #[inline(always)]
    pub fn ahead(&self) -> [f64; 2] {
        let mut v = [0.0; 2];
        for q in 0..M {
            v[0] += self.c[0][q] * self.h[q];
            v[1] += self.c[1][q] * self.h[q];
        }
        v
    }
    /// Volts at each port per ampere into each.
    pub fn ohms(&self) -> [[f64; 2]; 2] {
        self.z
    }
    /// The condenser at the first port (the first memory) charged to `v`
    /// volts, as after a long rest.
    pub fn charge(&mut self, v: f64) {
        let c = self.elems[..self.ne].iter().find(|e| matches!(e.kind, Kind::C)).map_or(0.0, |e| e.value);
        self.h[0] = 2.0 * c / self.t * v;
    }
    /// Amperes into both ports during this sample.
    #[inline(always)]
    pub fn step(&mut self, i: [f64; 2]) {
        let h = self.h;
        let mut next = [0.0f64; M];
        for r in 0..M {
            next[r] = self.b[0][r] * i[0] + self.b[1][r] * i[1];
        }
        for q in 0..M {
            for r in 0..M {
                next[r] += self.a[q][r] * h[q];
            }
        }
        self.h = next;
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
        let mut net: Net = Net::new(1, 1, r, 1, fs);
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
        let mut net: Net = Net::new(2, 1, r1, 2, fs);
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
