//! The amplifier of the great Hawaiian years: a square box of about 1940
//! with a twelve-inch loudspeaker whose magnet is a coil in the power
//! supply. Two 6L6 in push-pull, no feedback whatever [SCH: factory
//! drawing]:
//!
//! instrument jack – 100k – 500k Volume → 6SQ7; microphone jack → 6SQ7
//! (100k, 3k ‖ 20 µF) – 10 nF – 500k Volume → the other 6SQ7. Those two share
//! one 100k plate resistor and one 1k ‖ 20 µF cathode, so the idle one loads
//! the busy one. Then the Tone control, 750 pF past 0.1 µF in series with a
//! 1 MΩ pot, which takes the bass away → 6N7, both halves on one bare 1k
//! cathode: the second is fed from a tap on the first one's load (250k +
//! 12.5k) and turns the phase → 2 × 6L6 on one bare 200 Ω, screens at the
//! plates' supply. Rectifier 5U4, 10 µF, the loudspeaker's field (750 Ω, some
//! henries), 10 µF ‖ 20k – 10k – 10 µF – 100k – 10 µF.
//!
//! Steel players found out that the microphone jack has one stage more. The
//! second jack here is that one.
//!
//! Valves, transformer and loudspeaker were fitted to measured responses
//! (docs/CIRCUIT.md §13).

use super::output::{Iron, Load, LoadSpec, Pull, PushPull};
use super::valve::{Pentode, PentodeSpec, Triode, TriodeSpec};
use super::{Rng, TICK, audio_taper, gulp};
use std::sync::LazyLock;

const RA: f64 = 100e3;
/// Loads of the two halves of the inverter, and the tap on the first.
const RL: [f64; 2] = [262.5e3, 250e3];
const TAP: f64 = 12.5 / 262.5;
const RKO: f64 = 200.0;
const CK: f64 = 20e-6;

/// 6SQ7: 0.9 mA and 1.1 mA/V at 250 V, −2 V [MAN]. 6N7, one half.
const SQ7: TriodeSpec = TriodeSpec { g: 1.23 * 1.65e-3, c: 3.0, gamma: 1.30, mu: 100.0, gg: 5e-4, cg: 9.0, xi: 1.3 };
const N7: TriodeSpec = TriodeSpec { g: 0.78 * 8.0e-4, c: 3.0, gamma: 1.35, mu: 30.0, gg: 6e-4, cg: 6.0, xi: 1.3 };
const L6: PentodeSpec = PentodeSpec { mu: 8.7, ex: 1.35, kg1: 1460.0, kg2: 4500.0, kp: 48.0, knee: 9.6, gg: 1.4e-3, cg: 8.0, xi: 1.5 };

const LOAD: LoadSpec = LoadSpec {
    n: 28.0,
    rp: 110.0,
    iron: Iron { l: 60.0, sat: 5.0, stop: [(0.077, 60.0), (0.40, 200.0)] },
    rc: 60e3,
    leak: 0.03,
    rs: 0.3,
    re: 5.5,
    le: 0.6e-3,
    rle: 10.0,
    f0: 70.0,
    qms: 4.0,
    qes: 1.4,
};
const VOC: f64 = 520.0;
const RECT: f64 = 450.0;
const CB: f64 = 10e-6;
/// The field coil.
const FIELD_R: f64 = 750.0;
const FIELD_L: f64 = 10.0;

/// Tone network: a small condenser, and a large one behind the control.
const CA: f64 = 750e-12;
const CT: f64 = 0.1e-6;

struct Tubes {
    sq7: Triode,
    n7: Triode,
    l6: Pentode,
}

static TUBES: LazyLock<Tubes> = LazyLock::new(|| Tubes { sq7: Triode::new(SQ7), n7: Triode::new(N7), l6: Pentode::new(L6) });

#[derive(Clone, Copy)]
struct State {
    // Microphone stage: cathode, coupling condenser, plate.
    km: f64,
    cm: f64,
    pm: f64,
    // Second stage: cathode; the tone network's two condensers.
    k0: f64,
    ha: f64,
    cb: f64,
    ib: f64,
    /// Grid of the inverter and its step.
    g: f64,
    dg: f64,
    // Inverter: cathode, plates, their steps, coupling condensers.
    k: f64,
    dk: f64,
    p: [f64; 2],
    dp: [f64; 2],
    c: [f64; 2],
    /// Cathodes of the output valves and their step.
    ko: f64,
    dko: f64,
    /// Supply: reservoir, output stage, inverter, first stages; current in
    /// the field.
    b: [f64; 4],
    il: f64,
}

static REST: LazyLock<State> = LazyLock::new(|| {
    let mut a = Prewar::cold(96_000.0);
    a.out.rest();
    for k in 0..9000 {
        let t = if k < 5000 { 2e-4 } else { 2e-3 };
        a.one::<true>(0.0, 0.5, 250e3, true, t, 0.0);
    }
    a.settle(a.s);
    for _ in 0..24_000 {
        a.one::<false>(0.0, 0.5, 250e3, true, a.t, 0.0);
    }
    a.s
});

pub struct Prewar {
    tubes: &'static Tubes,
    out: PushPull,
    s: State,
    t: f64,
    pot: (f32, f64),
    tone: (f32, f64),
    noise: Rng,
    mains: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub struct PrewarKnobs {
    pub volume: f32,
    /// 1: all of the bass.
    pub tone: f32,
    /// The microphone jack.
    pub mic: bool,
}

impl Prewar {
    fn cold(fs: f64) -> Self {
        let s = State {
            km: 1.5,
            cm: 100.0,
            pm: 100.0,
            k0: 1.2,
            ha: 0.0,
            cb: 90.0,
            ib: 0.0,
            g: 0.0,
            dg: 0.0,
            k: 4.0,
            dk: 0.0,
            p: [140.0; 2],
            dp: [0.0; 2],
            c: [140.0; 2],
            ko: 25.0,
            dko: 0.0,
            b: [450.0, 340.0, 300.0, 220.0],
            il: 0.14,
        };
        Self { tubes: &TUBES, out: PushPull::new(Load::new(&LOAD, fs)), s, t: 1.0 / fs, pot: (-1.0, 0.0), tone: (-1.0, 0.0), noise: Rng::new(0x185), mains: 0.0 }
    }

    pub fn new(fs: f64) -> Self {
        let mut a = Self::cold(fs);
        a.clear();
        a
    }

    pub fn clear(&mut self) {
        self.settle(*REST);
    }

    /// All that remembers as in `s`, and nothing moving.
    fn settle(&mut self, s: State) {
        self.s = State { ib: 0.0, dg: 0.0, dk: 0.0, dp: [0.0; 2], dko: 0.0, ..s };
        // The small condenser of the tone network, charged like the large
        // one.
        self.s.ha = 2.0 * CA / self.t * self.s.cb;
        self.out.rest();
    }

    /// One sample. `pot`: the Volume control; `rt`: ohms of the tone control;
    /// `mic`: through the stage before.
    #[inline(always)]
    fn one<const DC: bool>(&mut self, vin: f64, pot: f64, rt: f64, mic: bool, t: f64, ripple: f64) -> f64 {
        let tu = self.tubes;
        let s = &mut self.s;
        let step = |to: f64, from: f64| if DC { 0.0 } else { to - from };
        let mu = tu.sq7.per_mu;

        // The microphone's own stage, or the instrument's resistor and pot.
        // Nobody in that jack: the stage still takes its current.
        let mut from_mic = s.km * (1.0 / 3e3);
        let vg = if mic {
            const POT: f64 = 500e3;
            let mut p = s.pm;
            let mut ik = 0.0;
            for _ in 0..8 {
                let (i, d) = tu.sq7.ik.at((p - s.km) * mu + vin - s.km);
                let x = ((s.b[3] - p) * (1.0 / RA) - i - (p - s.cm) * (1.0 / POT)) / (1.0 / RA + d * mu + 1.0 / POT);
                p += x;
                ik = i + d * mu * x;
                if x.abs() < 0.02 {
                    break;
                }
            }
            s.pm = p;
            let v = p - s.cm;
            s.cm += t / 10e-9 * v * (1.0 / POT);
            s.km += t / CK * (ik - s.km * (1.0 / 3e3));
            from_mic = ik;
            v * pot
        } else {
            vin * pot * (5.0 / 6.0)
        };

        // Two triodes on one plate resistor, one of them idle, into the tone
        // network. Unknown: the inverter's grid behind it.
        let ga = if DC { 0.0 } else { 2.0 * CA / t };
        let hb = 0.5 * t / CT;
        let gb = 1.0 / (rt + hb);
        let past = if DC { 0.0 } else { s.ha } + gb * (s.cb + hb * s.ib);
        let r = 1.0 / (ga + gb);
        let kp = s.k + s.dk;
        let mut g = s.g + s.dg;
        let (mut p0, mut i0, mut ig) = (0.0, 0.0, 0.0);
        for _ in 0..12 {
            let (gi, dgi) = tu.n7.ig.at(g - kp);
            let ic = g * (1.0 / RA) + gi;
            let dic = 1.0 / RA + dgi;
            p0 = g + (ic + past) * r;
            let dp = 1.0 + dic * r;
            let at = (p0 - s.k0) * mu - s.k0;
            let ((i1, d1), (i2, d2)) = (tu.sq7.ik.at(at + vg), tu.sq7.ik.at(at));
            let x = ((s.b[3] - p0) * (1.0 / RA) - i1 - i2 - ic) / ((1.0 / RA + (d1 + d2) * mu) * dp + dic);
            g += x;
            p0 += dp * x;
            i0 = i1 + i2 + (d1 + d2) * mu * dp * x;
            ig = gi + dgi * x;
            if x.abs() < 3e-3 {
                break;
            }
        }
        s.dg = step(g, s.g);
        s.g = g;
        let v = p0 - g;
        if !DC {
            s.ha = 2.0 * ga * v - s.ha;
        }
        let ib = gb * (v - s.cb - hb * s.ib);
        s.cb += hb * (ib + s.ib);
        s.ib = ib;
        s.k0 += t / CK * (i0 - s.k0 * (1.0 / 1e3));

        // Inverter: three unknowns, cathode and both plates.
        let mu2 = tu.n7.per_mu;
        let ko = s.ko + s.dko;
        let mut k = s.k + s.dk;
        let mut p = [s.p[0] + s.dp[0], s.p[1] + s.dp[1]];
        let mut ic = [0.0; 2];
        for _ in 0..12 {
            let (mut a, mut i) = ([0.0; 2], [0.0; 2]);
            let mut di = [0.0; 2];
            for h in 0..2 {
                let v = p[h] - s.c[h];
                let (gi, dgi) = tu.l6.ig.at(v - ko);
                ic[h] = v / RL[h] + gi;
                di[h] = 1.0 / RL[h] + dgi;
                i[h] = (s.b[2] - p[h]) * (1.0 / RA) - ic[h];
                a[h] = 1.0 / RA + di[h];
            }
            let (k1, d1) = tu.n7.ik.at((p[0] - k) * mu2 + g - k);
            let (k2, d2) = tu.n7.ik.at((p[1] - k) * mu2 + TAP * (p[0] - s.c[0]) - k);
            let (f1, f2, f3) = (i[0] + ig - k1, i[1] - k2, k * 1e-3 - k1 - k2);
            let (q1, q2, c) = (d1 * (1.0 + mu2), d2 * (1.0 + mu2), d2 * TAP);
            let (y1, y2) = (1.0 / (a[0] + d1 * mu2), 1.0 / (a[1] + d2 * mu2));
            let (a1, b1) = (f1 * y1, q1 * y1);
            let (a2, b2) = ((f2 - c * a1) * y2, (q2 - c * b1) * y2);
            let (m1, m2) = (d1 * mu2 + c, d2 * mu2);
            let x = ((m1 * a1 + m2 * a2 - f3) / (1e-3 + q1 + q2 - m1 * b1 - m2 * b2)).clamp(-4.0, 4.0);
            let (x1, x2) = ((a1 + b1 * x).clamp(-60.0, 60.0), (a2 + b2 * x).clamp(-60.0, 60.0));
            k += x;
            p = [p[0] + x1, p[1] + x2];
            ic = [ic[0] + di[0] * x1, ic[1] + di[1] * x2];
            if x1.abs() < 0.05 && x2.abs() < 0.05 {
                break;
            }
        }
        s.dk = step(k, s.k);
        s.k = k;
        s.dp = [step(p[0], s.p[0]), step(p[1], s.p[1])];
        s.p = p;
        let grid = [p[0] - s.c[0], p[1] - s.c[1]];
        s.c = [s.c[0] + t / 0.1e-6 * ic[0], s.c[1] + t / 0.1e-6 * ic[1]];

        // Output valves, on one bare resistor: volts across half the primary
        // and at the cathodes.
        let [z, z0, zs, vs] = if DC { [0.0; 4] } else { self.out.ahead() };
        let scr = tu.l6.screen(s.b[1] - ko);
        let (mut e, mut kk) = (if DC { 0.0 } else { self.out.guess() }, ko);
        let mut i = [Pull::default(); 2];
        let mut is = 0.0;
        for _ in 0..12 {
            let sc = scr.moved(ko - kk);
            let v = [grid[0] - kk, grid[1] - kk];
            i = self.out.pull(&tu.l6, &sc, v, s.b[1] - kk, e);
            is = tu.l6.screen_current(v[0], &sc) + tu.l6.screen_current(v[1], &sc);
            // A cathode that rises takes from the grid, and from the plate
            // what the plate's own slope makes of it.
            let [dk0, dk1] = [-i[0].dg - i[0].de.abs(), -i[1].dg - i[1].de.abs()];
            let r1 = e - z * (i[0].i - i[1].i) - z0;
            let r2 = kk - RKO * (i[0].i + i[1].i + is);
            let (a, b) = (1.0 - z * (i[0].de - i[1].de), -z * (dk0 - dk1));
            let (c, d) = (-RKO * (i[0].de + i[1].de), 1.0 - 1.08 * RKO * (dk0 + dk1));
            let det = 1.0 / (a * d - b * c);
            let (x, y) = ((b * r2 - d * r1) * det, (c * r1 - a * r2) * det);
            let (x, y) = (x.clamp(-120.0, 120.0), y.clamp(-10.0, 10.0));
            e += x;
            kk += y;
            for (i, dk) in i.iter_mut().zip([dk0, dk1]) {
                i.i += i.de * x + dk * y;
            }
            if x.abs() < 0.2 && y.abs() < 0.02 {
                break;
            }
        }
        s.dko = step(kk, s.ko);
        s.ko = kk;
        let i = [i[0].i, i[1].i];
        let v = zs * (i[0] - i[1]) + vs;
        if !DC {
            self.out.step(i, e);
        }

        // Supply, with the loudspeaker's field for a choke.
        let [b0, b1, b2, b3] = s.b;
        let (i12, i23) = ((b1 - b2) * (1.0 / 10e3), (b2 - b3) * (1.0 / 100e3));
        let rect = ((VOC - b0) * (1.0 / RECT)).max(0.0) * (1.0 + ripple);
        if DC {
            s.il += ((b0 - b1) / FIELD_R - s.il) * 0.2;
        } else {
            s.il += t / FIELD_L * (b0 - b1 - FIELD_R * s.il);
        }
        s.b[0] = b0 + t / CB * (rect - s.il);
        s.b[1] = b1 + t / CB * (s.il - b1 * (1.0 / 20e3) - i12 - i[0] - i[1] - is);
        s.b[2] = b2 + t / CB * (i12 - i23 - (2.0 * b2 - p[0] - p[1]) * (1.0 / RA));
        s.b[3] = b3 + t / CB * (i23 - (b3 - p0) * (1.0 / RA) - from_mic);
        v
    }

    /// Volts at the jack in, volts at the voice coil out.
    pub fn block(&mut self, x: &mut [f32; TICK], k: &PrewarKnobs, noise: f32) {
        if self.pot.0 != k.volume {
            self.pot = (k.volume, audio_taper(f64::from(k.volume)).clamp(1e-5, 1.0));
        }
        if self.tone.0 != k.tone {
            // The more resistance in series with the large condenser, the
            // less bass gets past the small one.
            self.tone = (k.tone, 50.0 + 1e6 * audio_taper(f64::from(1.0 - k.tone)));
        }
        if noise > 0.0 {
            for x in x.iter_mut() {
                *x += self.noise.bi() * 1.9e-5 * noise;
            }
        }
        self.mains = (self.mains + 120.0 * TICK as f64 * self.t).fract();
        let ripple = f64::from(noise) * HUM * gulp(self.mains);
        let (pot, rt, t) = (self.pot.1, self.tone.1, self.t);
        for x in x {
            *x = self.one::<false>(f64::from(*x), pot, rt, k.mic, t, ripple) as f32;
        }
    }

    /// Volts at rest, for tests: plate of the microphone stage, of the
    /// inverter, cathodes of the output valves, supplies before and after
    /// the field.
    #[cfg(test)]
    fn rest(&self) -> [f64; 5] {
        let s = &self.s;
        [s.pm, s.p[0], s.ko, s.b[0], s.b[1]]
    }
}

/// How much of the rectifier's gulps gets through at 100 % of the Hum knob:
/// all of them, the field coil and the balance of the two valves see to it.
const HUM: f64 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// The volts written into the drawing, and measured in amplifiers that
    /// still work.
    #[test]
    fn it_rests_where_the_drawing_says() {
        let is = Prewar::new(96_000.0).rest();
        println!("plates {:.0} and {:.0} V, output cathodes {:.1} V, supplies {:.0} and {:.0} V", is[0], is[1], is[2], is[3], is[4]);
        for ((is, want), within) in is.into_iter().zip([98.0, 140.0, 25.0, 448.0, 340.0]).zip([0.40, 0.12, 0.06, 0.03, 0.03]) {
            assert!((is / want - 1.0).abs() < within, "{is:.1} V instead of {want}");
        }
    }

    fn gain(k: PrewarKnobs, hz: f64, volts: f64) -> f64 {
        let mut a = Prewar::new(96_000.0);
        let mut e = 0.0;
        for i in 0..48_000 / TICK {
            let mut y = std::array::from_fn(|j| (volts * (std::f64::consts::TAU * hz * (i * TICK + j) as f64 / 96e3).sin()) as f32);
            a.block(&mut y, &k, 0.0);
            if i >= 24_000 / TICK {
                e += y.iter().map(|y| f64::from(*y).powi(2)).sum::<f64>();
            }
        }
        20.0 * ((2.0 * e / 24_000.0).sqrt() / volts).log10()
    }

    /// The other jack has one stage more, and the Tone control takes the
    /// bass away.
    #[test]
    fn both_jacks_and_the_tone_control() {
        let k = PrewarKnobs { volume: 0.4, tone: 1.0, mic: false };
        let more = gain(PrewarKnobs { mic: true, ..k }, 440.0, 1e-3) - gain(k, 440.0, 1e-3);
        let cut = |hz: f64| gain(PrewarKnobs { tone: 0.0, ..k }, hz, 1e-3) - gain(k, hz, 1e-3);
        let (bass, treble) = (cut(110.0), cut(3000.0));
        println!("{more:.0} dB more by the microphone jack; Tone down: {bass:.1} dB at 110 Hz, {treble:.1} dB at 3 kHz");
        assert!((28.0..42.0).contains(&more) && bass < -6.0 && treble > -2.0);
    }
}
