//! The small amplifier that was sold in the same box as the steel: one
//! 12AX7, one 6V6 in single-ended class A, a valve rectifier, a little
//! feedback, and an eight-inch loudspeaker. The whole circuit [SCH], one
//! sample at a time:
//!
//! 68k input → V1A (100k plate, 1.5k ‖ 25 µF cathode) → 22 nF → 1 MΩ audio
//! Volume → V1B (100k, 1.5k unbypassed, 22k feedback from the loudspeaker) →
//! 22 nF → 6V6 (220k grid leak, 470 Ω ‖ 25 µF cathode) → transformer →
//! loudspeaker; supply 16 µF – 10k – 8 µF (screen) – 22k – 8 µF (V1).
//!
//! What a chain of blocks cannot do happens here by itself. A grid driven
//! positive draws current and charges the condenser in front of it, and the
//! valve stays cold for a few milliseconds after a hard stroke. The cathode
//! climbs with the signal and the supply sinks. The feedback comes from a
//! loudspeaker that is not a resistor, by way of iron that is not linear.
//!
//! One half of the wave runs into the 6V6's grid, the other runs out of
//! current: it leans before it breaks, and what it adds is mostly octave.
//!
//! The parts are the schematic's; valves, transformer, loudspeaker and
//! supply were fitted to eleven measured responses of one such amplifier
//! (docs/CIRCUIT.md §13).

use super::output::{Iron, Load, LoadSpec};
use super::valve::{Pentode, PentodeSpec, Screen, T12AX7, Triode, TriodeSpec};
use super::{LowPass, Rng, TICK, audio_taper};
use std::sync::LazyLock;

// Plate, cathode and grid resistors, coupling condensers.
const RA: f64 = 100e3;
const RK1: f64 = 1.5e3;
const RK2: f64 = 1.5e3;
const RG3: f64 = 220e3;
const RK3: f64 = 470.0;
const C1: f64 = 22e-9;
const C2: f64 = 22e-9;
const CK: f64 = 25e-6;
const POT: f64 = 1e6;
/// Capacitance at V1B's grid, F: with the pot in the middle it takes a
/// little off the top.
const CG: f64 = 40e-12;
/// Feedback resistor. [MEASURED; the schematic says 22k]
const RF: f64 = 25.2e3;

const V1A: TriodeSpec = T12AX7;
const V1B: TriodeSpec = TriodeSpec { g: 1.10 * T12AX7.g, mu: 0.907 * T12AX7.mu, gg: 1.16 * T12AX7.gg, ..T12AX7 };
const V2: PentodeSpec = PentodeSpec { mu: 10.7, ex: 1.31, kg1: 1.014 * 1672.0, kg2: 4500.0, kp: 1.365 * 41.16, knee: 10.0, gg: 1.26e-3, cg: 8.96, xi: 1.5 };

const LOAD: LoadSpec = LoadSpec {
    n: -49.1,
    rp: 350.0,
    iron: Iron { l: 12.0, sat: 0.365, stop: [(0.025, 14.6), (0.089, 39.8)] },
    rc: 80e3,
    leak: 0.087,
    rs: 0.3,
    re: 2.86,
    le: 0.18e-3,
    rle: 6.0,
    f0: 116.5,
    qms: 5.0,
    qes: 0.98,
};
/// Supply: volts of the rectifier without load, its resistance, the three
/// condensers and the resistors between them.
const VOC: f64 = 438.0;
const RECT: f64 = 1.5e3;
const CB: [f64; 3] = [16e-6, 8e-6, 8e-6];
const RB: [f64; 2] = [10e3, 22e3];

struct Tubes {
    v1a: Triode,
    v1b: Triode,
    v2: Pentode,
}

static TUBES: LazyLock<Tubes> = LazyLock::new(|| Tubes { v1a: Triode::new(V1A), v1b: Triode::new(V1B), v2: Pentode::new(V2) });

/// Charges, and the last solution as a guess for the next one.
#[derive(Clone, Copy)]
struct State {
    /// Coupling condensers, and the two bypassed cathodes, V.
    c1: f64,
    c2: f64,
    k1: f64,
    k3: f64,
    b: [f64; 3],
    /// Grid of V1B, with the step it took; current in its capacitance.
    w: f64,
    dw: f64,
    iw: f64,
    /// Cathode of V1B and its step.
    k2: f64,
    dk2: f64,
    /// Grid of the 6V6 and its step; plate current.
    g3: f64,
    dg3: f64,
    i3: f64,
}

static REST: LazyLock<State> = LazyLock::new(|| {
    let mut c = Combo::cold(96_000.0);
    c.load.rest(0.04);
    // A minute in a few thousand long steps.
    for k in 0..6000 {
        let t = if k < 4000 { 2e-4 } else { 5e-3 };
        c.one::<true>(0.0, 0.5, t, 0.0);
    }
    c.s
});

pub struct Combo {
    tubes: &'static Tubes,
    load: Load,
    s: State,
    scr: Screen,
    t: f64,
    /// Volume knob as last seen, and the pot's share at that rotation.
    pot: (f32, f64),
    /// One tone knob, as on the bigger sister: treble bleed against a
    /// bypass capacitor. Out of the way at its middle.
    tilt_lp: LowPass,
    noise: Rng,
    /// Where the mains is in its half cycle.
    mains: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ComboKnobs {
    /// 0..1 rotation.
    pub volume: f32,
    pub treble: f32,
    pub bass: f32,
    /// The second jack: half the signal.
    pub low: bool,
}

impl Combo {
    fn cold(fs: f64) -> Self {
        let s = State { c1: 170.0, c2: 170.0, k1: 1.2, k3: 19.0, b: [360.0, 300.0, 260.0], w: 0.0, dw: 0.0, iw: 0.0, k2: 1.2, dk2: 0.0, g3: 0.0, dg3: 0.0, i3: 0.04 };
        Self {
            tubes: &TUBES,
            load: Load::new(&LOAD, fs),
            scr: TUBES.v2.screen(280.0),
            s,
            t: 1.0 / fs,
            pot: (-1.0, 0.0),
            tilt_lp: LowPass::new(720.0, fs),
            noise: Rng::new(0x5F1),
            mains: 0.0,
        }
    }

    pub fn new(fs: f64) -> Self {
        let mut c = Self::cold(fs);
        c.clear();
        c
    }

    /// One sample: volts at the jack in, volts at the voice coil out. `DC`:
    /// steps of `t` seconds on the way to the resting point, in which the
    /// transformer is a piece of wire.
    #[inline(always)]
    fn one<const DC: bool>(&mut self, vin: f64, pot: f64, t: f64, ripple: f64) -> f64 {
        let tu = self.tubes;
        let s = &mut self.s;

        // V1A and the pot, up to V1B's grid. That grid is the unknown; the
        // plate before it follows.
        let (up, down) = (POT * (1.0 - pot) + 50.0, 1.0 / (POT * pot + 1.0));
        let gm = if DC { 0.0 } else { 2.0 * CG / t };
        let past = gm * s.w + s.iw;
        let k2 = s.k2 + s.dk2;
        let mut w = s.w + s.dw;
        let (mut vp, mut i1, mut ic, mut ig) = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..12 {
            let (g, dg) = tu.v1b.ig.at(w - k2);
            ig = g;
            ic = w * (down + gm) - past + g;
            let di = down + gm + dg;
            vp = s.c1 + w + ic * up;
            let (i, d) = tu.v1a.ik.at((vp - s.k1) * tu.v1a.per_mu + vin - s.k1);
            i1 = i;
            let x = ((s.b[2] - vp) * (1.0 / RA) - i - ic) / ((1.0 / RA + d * tu.v1a.per_mu) * (1.0 + di * up) + di);
            w += x;
            if x.abs() < 3e-3 {
                // (what the last step still changes, to first order)
                ic += di * x;
                vp += (1.0 + di * up) * x;
                ig += dg * x;
                break;
            }
        }
        s.dw = if DC { 0.0 } else { w - s.w };
        s.w = w;
        s.iw = if DC { 0.0 } else { gm * w - past };
        s.c1 += t / C1 * ic;
        s.k1 += t / CK * (i1 - s.k1 * (1.0 / RK1));

        // V1B, 6V6 and loudspeaker, in one loop. Unknown: the volts on the
        // 6V6's grid.
        const RK: f64 = RK2 * RF / (RK2 + RF);
        const BETA: f64 = RK2 / (RK2 + RF);
        let [z, z0, zs, vs] = if DC { [LOAD.rp, 0.0, 0.0, 0.0] } else { self.load.ahead() };
        let mu = tu.v1b.per_mu;
        let e3 = s.b[0] - s.k3 - z0;
        let mut g3 = s.g3 + s.dg3;
        let (mut vp2, mut i3, mut k, mut ig3) = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..12 {
            let (g, dg) = tu.v2.ig.at(g3 - s.k3);
            ig3 = g;
            vp2 = s.c2 + g3;
            // What V1B passes: from its plate resistor, less what goes on.
            let i2 = (s.b[2] - vp2) * (1.0 / RA) - g3 * (1.0 / RG3) - g + ig;
            let di2 = -1.0 / RA - 1.0 / RG3 - dg;
            let (a, da) = tu.v2.grid(g3 - s.k3, &self.scr);
            let (i, dia, _) = tu.v2.plate(a, e3, z);
            i3 = i;
            let di3 = dia * da;
            k = RK * i2 + BETA * (zs * i + vs);
            let dk = RK * di2 + BETA * zs * di3;
            let (iw, dw) = tu.v1b.ik.at((vp2 - k) * mu + w - k);
            let x = (i2 - iw) / (dw * (mu - (1.0 + mu) * dk) - di2);
            let x = x.clamp(-30.0, 30.0);
            g3 += x;
            if x.abs() < 0.03 {
                i3 += di3 * x;
                k += dk * x;
                vp2 += x;
                ig3 += dg * x;
                break;
            }
        }
        s.dg3 = if DC { 0.0 } else { g3 - s.g3 };
        s.g3 = g3;
        s.c2 += t / C2 * (g3 * (1.0 / RG3) + ig3);
        s.dk2 = if DC { 0.0 } else { k - s.k2 };
        s.k2 = k;
        s.i3 = i3;
        let is = tu.v2.screen_current(g3 - s.k3, &self.scr);
        s.k3 += t / CK * (i3 + is + ig3 - s.k3 * (1.0 / RK3));
        let out = zs * i3 + vs;
        if !DC {
            self.load.step(i3);
        }

        // Supply. The rectifier charges in gulps, twice in every cycle.
        let [b1, b2, b3] = s.b;
        let (i12, i23) = ((b1 - b2) * (1.0 / RB[0]), (b2 - b3) * (1.0 / RB[1]));
        let rect = ((VOC - b1) * (1.0 / RECT)).max(0.0) * (1.0 + ripple);
        s.b[0] = b1 + t / CB[0] * (rect - i3 - i12);
        s.b[1] = b2 + t / CB[1] * (i12 - is - i23);
        s.b[2] = b3 + t / CB[2] * (i23 - (2.0 * b3 - vp - vp2) * (1.0 / RA));
        if DC {
            self.scr = tu.v2.screen(s.b[1] - s.k3);
        }
        out
    }

    /// Volts at the jack in, volts at the voice coil out.
    pub fn block(&mut self, x: &mut [f32; TICK], k: &ComboKnobs, noise: f32) {
        if self.pot.0 != k.volume {
            self.pot = (k.volume, audio_taper(f64::from(k.volume)).clamp(1e-5, 1.0));
        }
        if k.low {
            for x in x.iter_mut() {
                *x *= 0.5;
            }
        }
        if noise > 0.0 {
            // Uniform, with the variance of the hiss: one draw per sample.
            for x in x.iter_mut() {
                *x += self.noise.bi() * 1.9e-5 * noise;
            }
        }
        if k.treble != 0.5 || k.bass != 0.5 {
            let (low, high) = (0.45 + 1.1 * k.bass, 0.30 + 1.4 * k.treble);
            let mut dark = *x;
            self.tilt_lp.block(&mut dark);
            for n in 0..TICK {
                x[n] = dark[n] * low + (x[n] - dark[n]) * high;
            }
        }
        // The screen's volts and the mains change little within a tick.
        self.scr = self.tubes.v2.screen(self.s.b[1] - self.s.k3);
        self.mains = (self.mains + 120.0 * TICK as f64 * self.t).fract();
        let ripple = f64::from(noise) * HUM * super::gulp(self.mains);
        let (pot, t) = (self.pot.1, self.t);
        for x in x {
            *x = self.one::<false>(f64::from(*x), pot, t, ripple) as f32;
        }
    }

    /// At rest, warmed up.
    pub fn clear(&mut self) {
        self.s = *REST;
        self.load.rest(self.s.i3);
        self.tilt_lp.clear();
    }

    /// Volts at rest, for tests: both plates of the 12AX7, the cathode of
    /// the 6V6, the three supplies.
    #[cfg(test)]
    fn rest(&self) -> [f64; 6] {
        let s = &self.s;
        [s.c1, s.c2, s.k3, s.b[0], s.b[1], s.b[2]]
    }
}

/// How much of the rectifier's gulps gets into the supply at 100 % of the
/// Hum knob [DESIGN: 6 mV of hum at the loudspeaker].
const HUM: f64 = 0.35;

#[cfg(test)]
mod tests {
    use super::*;

    /// A 6V6 at home: some 40 mA, and no more than the 14 W it is made for.
    #[test]
    fn the_valve_idles_where_it_should() {
        let [p1, p2, k, b, s, first] = Combo::new(96_000.0).rest();
        let ma = 1e3 * k / RK3;
        println!("plates {p1:.0} and {p2:.0} V; output valve {ma:.1} mA, cathode at {k:.1} V; supplies {b:.0}, {s:.0}, {first:.0} V");
        assert!((32.0..50.0).contains(&ma), "{ma} mA");
        assert!((b - k) * ma * 1e-3 < 15.5, "{} W", (b - k) * ma * 1e-3);
        assert!((120.0..200.0).contains(&p1) && (120.0..200.0).contains(&p2));
    }

    /// Quiet playing is clean; louder leans into the octave first; five
    /// watts are five watts.
    #[test]
    fn it_leans_before_it_breaks() {
        let (f1, h2, h3) = drive(0.35, 0.02);
        assert!(h2 / f1 < 0.03, "clean: {f1:.3} {h2:.4} {h3:.4}");
        let (g1, g2, g3) = drive(0.55, 0.05);
        assert!(g2 > 1.5 * g3, "the octave leads: {g1:.2} {g2:.3} {g3:.3}");
        assert!(g2 / g1 > 1.5 * h2 / f1, "no lean: {} {}", g2 / g1, h2 / f1);
        let (p1, ..) = drive(1.0, 0.3);
        // Peak volts across 3.2 Ω: 5 W is 5.7 V.
        assert!((4.0..8.0).contains(&p1), "{p1} V");
    }

    /// First three harmonics, V, of 440 Hz with `amp` volts at the jack.
    fn drive(volume: f32, amp: f64) -> (f64, f64, f64) {
        let fs = 96_000.0;
        let mut a = Combo::new(fs);
        let k = ComboKnobs { volume, treble: 0.5, bass: 0.5, low: false };
        let mut h = [(0.0f64, 0.0f64); 3];
        for i in 0..96_000 / TICK {
            let at = |j: usize| std::f64::consts::TAU * 440.0 * (i * TICK + j) as f64 / fs;
            let mut y = std::array::from_fn(|j| (amp * at(j).sin()) as f32);
            a.block(&mut y, &k, 0.0);
            if i >= 48_000 / TICK {
                for (j, y) in y.into_iter().enumerate() {
                    for (m, h) in h.iter_mut().enumerate() {
                        let (s, c) = ((m + 1) as f64 * at(j)).sin_cos();
                        *h = (h.0 + f64::from(y) * c, h.1 + f64::from(y) * s);
                    }
                }
            }
        }
        let [a, b, c] = h.map(|(x, y)| x.hypot(y) / 24_000.0);
        (a, b, c)
    }
}
