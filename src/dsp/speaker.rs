//! Loudspeakers and the microphone in front of them.
//!
//! A cone in its box is a set of resonances, and they are the same wherever
//! one listens; what changes with the place, and with the microphone, is how
//! much of each one hears. So a loudspeaker here is a bank of modes side by
//! side, each a complex number that turns and shrinks, and a microphone is a
//! list of weights. Moving the microphone moves the weights: no comb between
//! two places, and nothing to work out again [the poles in common: Haneda,
//! Makino & Kaneda, IEEE Trans. Speech Audio Proc. 2(2), 1994].
//!
//! The numbers were fitted (vector fitting, Gustavsen & Semlyen 1999) to
//! what is left of measured amplifiers once their circuit, as modelled here,
//! is taken out (`docs/CIRCUIT.md` §13) [MEASURED].

use super::simd::F4;
use super::speaker_data::{EIGHT, FIELD, TWO_TWELVES};
use super::{HOP, Smooth};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cone {
    /// One eight-inch.
    Eight,
    /// One twelve with a coil for a magnet, 1940.
    Field,
    /// Two twelves.
    TwoTwelves,
}

/// A mode: frequency, Hz, and how fast it dies, 1/s; and for each of three
/// microphones its weight per 1/48000 s, a complex number.
pub struct Mode(pub f32, pub f32, pub [[f32; 2]; 3]);

pub struct Table {
    /// Three microphones, from bright to dark: what goes straight through.
    pub straight: [f32; 3],
    pub modes: &'static [Mode],
}

/// Modes at most, in fours.
const L: usize = 10;

/// Weights as one microphone, or one between two, hears them.
#[derive(Clone, Copy)]
struct Ear {
    re: [F4; L],
    im: [F4; L],
    straight: f32,
}

pub struct Speaker {
    fs: f64,
    cone: Cone,
    /// Fours in use.
    n: usize,
    turn: [[F4; 2]; L],
    x: [F4; L],
    y: [F4; L],
    ears: [Ear; 3],
    /// Between which two microphones, 0 to 2.
    at: Smooth,
    ear: Ear,
    placed: f32,
}

impl Speaker {
    pub fn new(fs: f64) -> Self {
        let zero = [F4::splat(0.0); L];
        let ear = Ear { re: zero, im: zero, straight: 0.0 };
        let mut s = Self {
            fs,
            cone: Cone::Eight,
            n: 0,
            turn: [[F4::splat(0.0); 2]; L],
            x: zero,
            y: zero,
            ears: [ear; 3],
            at: Smooth::new(0.0, (1.0 - (-(HOP as f64) / (0.015 * fs)).exp()) as f32),
            ear,
            placed: -1.0,
        };
        s.load(Cone::Eight);
        s
    }

    /// The modes for this rate. Between samples a mode goes on turning, so
    /// any rate will do; what the samples miss of the jump at the start goes
    /// into the part that passes straight through.
    fn load(&mut self, cone: Cone) {
        let t = match cone {
            Cone::Eight => &EIGHT,
            Cone::Field => &FIELD,
            Cone::TwoTwelves => &TWO_TWELVES,
        };
        self.cone = cone;
        self.n = t.modes.len().div_ceil(4);
        let k = 48e3 / self.fs;
        for i in 0..L {
            let of = |f: &dyn Fn(&Mode) -> f64| F4::new(std::array::from_fn(|j| t.modes.get(4 * i + j).map_or(0.0, |m| f(m) as f32)));
            let turn = |m: &Mode| ((-f64::from(m.1) / self.fs).exp(), std::f64::consts::TAU * f64::from(m.0) / self.fs);
            self.turn[i] = [of(&|m| turn(m).0 * turn(m).1.cos()), of(&|m| turn(m).0 * turn(m).1.sin())];
            for (e, ear) in self.ears.iter_mut().enumerate() {
                ear.re[i] = of(&|m| k * f64::from(m.2[e][0]));
                ear.im[i] = of(&|m| k * f64::from(m.2[e][1]));
            }
        }
        for (e, ear) in self.ears.iter_mut().enumerate() {
            let jump: f64 = t.modes.iter().map(|m| f64::from(m.2[e][0])).sum();
            ear.straight = (f64::from(t.straight[e]) - 0.5 * jump * (1.0 - k) - k * jump) as f32;
        }
        self.placed = -1.0;
    }

    /// Which loudspeaker, and where the microphone is: from the brightest
    /// place, 0, to the darkest, 1.
    pub fn set(&mut self, cone: Cone, mic: f32) {
        if cone != self.cone {
            self.clear();
            self.load(cone);
            self.at.v = 2.0 * mic;
        }
        self.at.step(2.0 * mic);
        if self.at.v == self.placed {
            return;
        }
        self.placed = self.at.v;
        let i = if self.at.v < 1.0 { 0 } else { 1 };
        let (a, b, u) = (&self.ears[i], &self.ears[i + 1], self.at.v - i as f32);
        let mix = |a: F4, b: F4| a + F4::splat(u) * (b - a);
        self.ear = Ear {
            re: std::array::from_fn(|j| mix(a.re[j], b.re[j])),
            im: std::array::from_fn(|j| mix(a.im[j], b.im[j])),
            straight: a.straight + u * (b.straight - a.straight),
        };
    }

    /// A hop of the voltage at its terminals, into what the microphone gives.
    pub fn block(&mut self, v: &mut [f32; HOP]) {
        for v in v {
            let u = F4::splat(*v);
            let mut sum = F4::splat(0.0);
            for i in 0..self.n {
                let [c, s] = self.turn[i];
                let (x, y) = (self.x[i], self.y[i]);
                let (x, y) = (x * c - y * s + u, x * s + y * c);
                (self.x[i], self.y[i]) = (x, y);
                sum = sum + (x * self.ear.re[i] - y * self.ear.im[i]);
            }
            let [a, b, c, d] = sum.array();
            *v = self.ear.straight * *v + ((a + b) + (c + d));
        }
    }

    pub fn clear(&mut self) {
        self.x = [F4::splat(0.0); L];
        self.y = [F4::splat(0.0); L];
    }
}
