//! The big amplifier of a firm that had started out with Hawaiian guitars
//! for the home: 1957, 35 W, two twelves, and a vibrato that is one. Where
//! everybody else turned the volume up and down and called it vibrato, this
//! one bends the pitch [SCH: factory drawing, taped into the cabinet].
//!
//! 12AX7 (270k plate; bare 470 Ω cathode held up by 220k from the supply) –
//! 20 nF – Volume, Bass and Treble in one bridge, 1 MΩ each, the Volume pot
//! wired backwards: it shorts the valve to ground instead of tapping it.
//! From there the channel **with** vibrato goes on through another 12AX7
//! (270k, bare 2.7k) and two **phase shifters**, 1 nF and 10 MΩ; the channel
//! **without** through 270k. They meet at the driver, 12AX7 (470k; bare
//! 470 Ω, 220k from the supply, 47k from the loudspeaker) → split-load
//! 12AX7 (100k, 100k) – 10 nF → 2 × 5881 (470k; 250 Ω ‖ 20 µF). Supply 5U4GB,
//! 20 µF – 4k – 20 µF (screens) – 1k – 20 µF – 10k – 20 µF.
//!
//! A phase shifter is a valve with equal loads at plate and cathode, 820 pF
//! from the one and a resistor from the other: all-pass, turning by 2·atan
//! ωRC. The resistor is a pair of silicon-carbide discs whose resistance
//! falls with the volts across them, and an oscillator drives those up and
//! down by a factor of five either way. A phase that moves is a pitch that
//! moves.
//!
//! Who wants the vibrato plugs into the channel that has it; here the plug
//! moves by itself as soon as the vibrato is turned up. The second jack is
//! both channels at once, a short cable between them: what is shifted beats
//! against what is not.
//!
//! Fitted to three measured settings of one amplifier (docs/CIRCUIT.md §13).

use super::mna::Net;
use super::output::{Iron, Load, LoadSpec, PushPull};
use super::valve::{Line, Pentode, PentodeSpec, T12AX7, Triode, TriodeSpec};
use super::{Rng, TICK, audio_taper, gulp};
use std::f64::consts::TAU;
use std::sync::LazyLock;

/// Cathode resistors of the first stage and of the driver, all that hangs on
/// them in parallel.
const R1: f64 = 1.0 / (1.0 / 470.0 + 1.0 / 220e3);
const R3: f64 = 1.0 / (1.0 / 470.0 + 1.0 / 220e3 + 1.0 / 47e3);
const R2: f64 = 2.7e3;
const RKO: f64 = 250.0;
const M: f64 = 1e6;

const AX7: TriodeSpec = TriodeSpec { g: 1.09 * T12AX7.g, mu: 1.02 * T12AX7.mu, gg: 6.5 * T12AX7.gg, ..T12AX7 };
const CG7: TriodeSpec = TriodeSpec { g: 1.7e-3, c: 2.5, gamma: 1.4, mu: 20.0, gg: 6e-4, cg: 8.0, xi: 1.3 };
const V5881: PentodeSpec = PentodeSpec { mu: 8.0, ex: 1.35, kg1: 1.66 * 1460.0, kg2: 4500.0, kp: 44.3, knee: 9.8, gg: 1.5e-3, cg: 8.0, xi: 1.5 };

const LOAD: LoadSpec = LoadSpec {
    n: 24.6,
    rp: 90.0,
    iron: Iron { l: 35.0, sat: 5.0, stop: [(0.136, 35.7), (0.367, 171.0)] },
    rc: 60e3,
    leak: 0.03,
    rs: 0.2,
    re: 5.88,
    le: 1.2e-3,
    rle: 10.0,
    f0: 76.7,
    qms: 4.0,
    qes: 1.14,
};
const VOC: f64 = 500.0;
const RECT: f64 = 350.0;
const CB: f64 = 20e-6;
/// Current of the valves that are only background here, A.
const OTHERS: f64 = 4.5e-3;

/// The two discs in parallel, at rest, and their condenser. [MEASURED: the
/// phase of both channels against each other]
const DISC: f64 = 74e3;
const CP: f64 = 820e-12;
/// ln 5: how far the oscillator drives them at full intensity [ART].
const SWING: f64 = 1.61;

struct Tubes {
    ax: Triode,
    v6: Pentode,
    /// The 12AX7 over each of its cathode resistors.
    k1: Line,
    k2: Line,
    k3: Line,
    /// Signal at the cathode of a phase shifter for a signal at its grid.
    split: Line,
}

static TUBES: LazyLock<Tubes> = LazyLock::new(|| {
    let ax = Triode::new(AX7);
    let cg = Triode::new(CG7);
    // 18k at the plate; at the cathode 82k for what does not move, and 18k
    // with all that hangs on it for what does.
    let (b, vg) = (340.0, 170.0);
    let solve = |vg: f64, rest: Option<f64>| {
        let (mut lo, mut hi) = (0.0, 0.02);
        for _ in 0..50 {
            let i = 0.5 * (lo + hi);
            let k = rest.map_or(82e3 * i, |i0| 82e3 * i0 + 18e3 * (i - i0));
            if cg.ik.at((b - 18e3 * i - k) * cg.per_mu + vg - k).0 > i { lo = i } else { hi = i }
        }
        lo
    };
    let i0 = solve(vg, None);
    Tubes { k1: ax.over(R1), k2: ax.over(R2), k3: ax.over(R3), split: Line::new(-150.0, 150.0, 2000, |v| 18e3 * (solve(vg + v, Some(i0)) - i0)), v6: Pentode::new(V5881), ax }
});

/// First stage of a channel and the bridge behind it, up to the next grid.
struct Channel {
    net: Net<6>,
    e: [usize; 6],
    knobs: [f32; 3],
    /// Plate, next grid, and their steps.
    v: [f64; 2],
    dv: [f64; 2],
}

impl Channel {
    /// `mixes`: through 270k to the driver, instead of straight to a grid.
    fn new(fs: f64, mixes: bool) -> Self {
        // 1 plate, 2 wiper of the Volume pot, 3 out, 4 and 5 ends of the
        // Bass pot, 6 and 7 of the Treble pot, 8 the driver's grid.
        let mut net = Net::new(if mixes { 8 } else { 7 }, 1, 270e3, if mixes { 8 } else { 3 }, fs);
        net.c(1, 2, 20e-9);
        let e0 = net.r(2, 3, 0.5 * M);
        let e1 = net.r(2, 0, 0.5 * M);
        net.r(2, 4, 470e3);
        let e2 = net.r(4, 3, 0.5 * M);
        let e3 = net.r(3, 5, 0.5 * M);
        net.c(4, 3, 470e-12);
        net.c(3, 5, 3.3e-9);
        net.r(5, 0, 68e3);
        net.c(2, 6, 470e-12);
        let e4 = net.r(6, 3, 0.5 * M);
        let e5 = net.r(3, 7, 0.5 * M);
        net.c(7, 0, 3.3e-9);
        if mixes {
            net.r(3, 8, 270e3);
            net.r(8, 0, 10e6);
            net.c(8, 0, 71e-12);
        } else {
            net.c(3, 0, 100e-12);
        }
        Self { net, e: [e0, e1, e2, e3, e4, e5], knobs: [-1.0; 3], v: [120.0, 0.0], dv: [0.0; 2] }
    }

    fn set(&mut self, k: [f32; 3]) {
        if self.knobs == k {
            return;
        }
        self.knobs = k;
        let share = |v: f64| [M * (1.0 - v).max(1e-5), M * v.max(1e-5)];
        let [v, b, t] = [share(audio_taper(f64::from(k[0]))), share(f64::from(k[1])), share(f64::from(k[2]))];
        for (e, r) in self.e.into_iter().zip([v[0], v[1], b[0], b[1], t[0], t[1]]) {
            self.net.set(e, r);
        }
        self.net.build();
    }

    /// `vg` on the first grid, supply `b`, cathode of the next valve at `k`,
    /// and `push` amperes into its grid from elsewhere. Returns that grid's
    /// volts and the current it takes.
    #[inline(always)]
    fn one<const DC: bool>(&mut self, tu: &Tubes, vg: f64, b: f64, k: f64, push: f64) -> (f64, f64) {
        let mu = tu.ax.per_mu;
        let at = vg - (1.0 + mu) * R1 * b * (1.0 / 220e3);
        let z = self.net.ohms();
        let e = self.net.ahead();
        let feed = b * (1.0 / 270e3);
        let mut v = [self.v[0] + self.dv[0], self.v[1] + self.dv[1]];
        let (mut i, mut g) = (0.0, 0.0);
        for _ in 0..12 {
            let (ik, d) = tu.k1.at(v[0] * mu + at);
            let (ig, dg) = tu.ax.ig.at(v[1] - k);
            let d = d * mu;
            let (p, q) = (feed - ik, push - ig);
            let f1 = v[0] - z[0][0] * p - z[0][1] * q - e[0];
            let f2 = v[1] - z[1][0] * p - z[1][1] * q - e[1];
            let (a, b, c, h) = (1.0 + z[0][0] * d, z[0][1] * dg, z[1][0] * d, 1.0 + z[1][1] * dg);
            let det = 1.0 / (a * h - b * c);
            let (x, y) = ((b * f2 - h * f1) * det, (c * f1 - a * f2) * det);
            v = [v[0] + x, v[1] + y];
            (i, g) = (ik + d * x, ig + dg * y);
            if x.abs() < 0.03 && y.abs() < 3e-3 {
                break;
            }
        }
        self.dv = if DC { [0.0; 2] } else { [v[0] - self.v[0], v[1] - self.v[1]] };
        self.v = v;
        self.net.step([feed - i, push - g]);
        (v[1], g)
    }
}

#[derive(Clone, Copy, Default)]
struct Shifter {
    /// Volts across its condenser, and half a sample's worth of its current.
    c: f64,
    m: f64,
}

/// Everything else that remembers.
#[derive(Clone, Copy)]
struct State {
    // Second stage of the channel with vibrato: plate, its rest, cathode.
    p2: f64,
    dp2: f64,
    p20: f64,
    k2: f64,
    shift: [Shifter; 2],
    cm: f64,
    /// Driver: its cathode. Its plate, the splitter's cathode and plate, and
    /// their steps; coupling condensers to the output valves.
    k3: f64,
    x: [f64; 3],
    dx: [f64; 3],
    c: [f64; 2],
    ko: f64,
    b: [f64; 4],
}

/// Everything at rest, and the plates of the first stages.
static REST: LazyLock<(State, f64)> = LazyLock::new(|| {
    let mut a = Lagoon::cold(96_000.0);
    a.out.rest();
    let k = [0.5; 3];
    a.with.set(k);
    a.without.set(k);
    for n in 0..14_000 {
        a.one::<true>([0.0; 2], true, if n < 8000 { 2e-5 } else { 4e-4 }, 0.0, 0.5);
    }
    a.s.p20 = a.s.p2;
    a.settle(a.s, a.without.v[0]);
    for _ in 0..12_000 {
        a.one::<false>([0.0; 2], true, a.t, 0.0, 0.5);
    }
    (State { p20: a.s.p2, ..a.s }, a.without.v[0])
});

pub struct Lagoon {
    tubes: &'static Tubes,
    with: Channel,
    without: Channel,
    out: PushPull,
    s: State,
    t: f64,
    /// How far the plug is in each channel, without and with vibrato.
    plug: [f64; 2],
    lfo: f64,
    /// 1/(1 + k/R) of the phase shifters at the end of the last tick.
    turn: f64,
    noise: Rng,
    mains: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub struct LagoonKnobs {
    pub volume: f32,
    pub bass: f32,
    pub treble: f32,
    pub intensity: f32,
    pub speed: f32,
    /// Both channels at once.
    pub both: bool,
}

impl Lagoon {
    fn cold(fs: f64) -> Self {
        let s = State {
            p2: 170.0,
            dp2: 0.0,
            p20: 170.0,
            k2: 1.4,
            shift: [Shifter::default(); 2],
            cm: 0.0,
            k3: 1.2,
            x: [105.0, 106.0, 230.0],
            dx: [0.0; 3],
            c: [230.0, 106.0],
            ko: 25.0,
            b: [425.0, 350.0, 340.0, 320.0],
        };
        Self {
            tubes: &TUBES,
            with: Channel::new(fs, false),
            without: Channel::new(fs, true),
            out: PushPull::new(Load::new(&LOAD, fs)),
            s,
            t: 1.0 / fs,
            plug: [1.0, 0.0],
            lfo: 0.0,
            turn: 0.5,
            noise: Rng::new(0x260),
            mains: 0.0,
        }
    }

    pub fn new(fs: f64) -> Self {
        let mut a = Self::cold(fs);
        a.clear();
        a
    }

    pub fn clear(&mut self) {
        let (s, v) = *REST;
        self.settle(s, v);
        self.plug = [1.0, 0.0];
    }

    /// All that remembers as in `s`, the first plates at `v`, and nothing
    /// moving.
    fn settle(&mut self, s: State, v: f64) {
        self.s = State { dp2: 0.0, shift: [Shifter::default(); 2], cm: 0.0, dx: [0.0; 3], ..s };
        self.out.rest();
        for c in [&mut self.with, &mut self.without] {
            c.net.clear();
            c.net.charge(v);
            c.v = [v, 0.0];
            c.dv = [0.0; 2];
        }
    }

    /// One sample: volts at the jack of the channel without vibrato and of
    /// the one with it. That one is only worked out if it is `in_use`.
    /// `turn`: where the phase shifters are.
    #[inline(always)]
    fn one<const DC: bool>(&mut self, vin: [f64; 2], in_use: bool, t: f64, ripple: f64, turn: f64) -> f64 {
        let tu = self.tubes;
        let mu = tu.ax.per_mu;
        let s = &mut self.s;
        let [b0, b1, b2, b3] = s.b;

        // The channel with the vibrato: another stage and two phase
        // shifters.
        let mut push = 0.0;
        if in_use {
            let (vg, ig) = self.with.one::<DC>(tu, vin[1], b3, s.k2, 0.0);
            let mut p2 = s.p2 + s.dp2;
            let mut i2 = 0.0;
            for _ in 0..8 {
                let (i, d) = tu.k2.at(p2 * mu + vg);
                let x = ((b2 - p2) * (1.0 / 270e3) - i + ig) / (1.0 / 270e3 + d * mu);
                p2 += x;
                i2 = i + d * mu * x;
                if x.abs() < 0.03 {
                    break;
                }
            }
            s.dp2 = if DC { 0.0 } else { p2 - s.p2 };
            s.p2 = p2;
            s.k2 = R2 * i2;
            let mut y = p2 - s.p20;
            for f in &mut s.shift {
                let u = tu.split.at(y).0;
                let c = turn * (f.c + f.m) - 2.0 * (1.0 - turn) * u;
                f.m = c - f.c - f.m;
                f.c = c;
                y = -u - c;
            }
            if !DC {
                push = (y - s.cm) * (1.0 / 10.3e6);
                s.cm += t / 1e-9 * push;
            }
        }
        // The other one, and where they meet: the driver's grid.
        let (vg3, ig3) = self.without.one::<DC>(tu, vin[0], b3, s.k3, push);

        // Driver, splitter and output valves in one loop, with what comes
        // back from the loudspeaker to the driver's cathode. Unknowns: the
        // driver's plate, the splitter's cathode and plate, the volts across
        // half the primary.
        const RA: f64 = 1.0 / 470e3;
        const RS: f64 = 1.0 / 100e3;
        const RG: f64 = 1.0 / 470e3;
        let [z, z0, zs, vs] = if DC { [0.0; 4] } else { self.out.ahead() };
        let q = (1.0 + mu) * R3;
        let s3 = vg3 - q * (b2 * (1.0 / 220e3) + vs * (1.0 / 47e3));
        let back = q * (1.0 / 47e3) * zs;
        let mut x = [s.x[0] + s.dx[0], s.x[1] + s.dx[1], s.x[2] + s.dx[2]];
        let mut e = if DC { 0.0 } else { self.out.guess() };
        let scr = tu.v6.screen(b1 - s.ko);
        let (mut ic, mut i, mut i3) = ([0.0; 2], [0.0; 2], 0.0);
        let mut g = [0.0; 2];
        for _ in 0..12 {
            let [p, k, a] = x;
            g = [a - s.c[0] - s.ko, k - s.c[1] - s.ko];
            let [u, w] = self.out.pull(&tu.v6, &scr, g, b0 - s.ko, e);
            let (kd, dd) = tu.k3.at(p * mu + s3 - back * (u.i - w.i));
            let (g4, dg4) = tu.ax.ig.at(p - k);
            let (k4, d4) = tu.ax.ik.at((a - k) * mu + p - k);
            let ((g0, dg0), (g1, dg1)) = (tu.v6.ig.at(g[0]), tu.v6.ig.at(g[1]));
            let f = [
                (b2 - p) * RA - kd + ig3 - g4,
                k4 - k * RS - (g[1] + s.ko) * RG - g1,
                (b2 - a) * RS - (g[0] + s.ko) * RG - g0 - k4 + g4,
                e - z * (u.i - w.i) - z0,
            ];
            // e first …
            let h = dd * back;
            let y3 = 1.0 / (1.0 - z * (u.de - w.de));
            let ce = h * (u.de - w.de) * y3;
            let (j01, j02) = (dg4 - h * w.dg - ce * z * w.dg, h * u.dg + ce * z * u.dg);
            let y0 = 1.0 / (-RA - dd * mu - dg4);
            let r0 = f[0] - ce * f[3];
            // … then the driver's plate, then two by two.
            let (l1, l2) = (d4 * y0, (dg4 - d4) * y0);
            let (a11, a12) = (-d4 * (1.0 + mu) - RS - RG - dg1 - l1 * j01, d4 * mu - l1 * j02);
            let (a21, a22) = (d4 * (1.0 + mu) - dg4 - l2 * j01, -RS - RG - dg0 - d4 * mu - l2 * j02);
            let (r1, r2) = (f[1] - l1 * r0, f[2] - l2 * r0);
            let det = 1.0 / (a11 * a22 - a12 * a21);
            let (yk, ya) = ((a22 * r1 - a12 * r2) * det, (a11 * r2 - a21 * r1) * det);
            let yp = (r0 - j01 * yk - j02 * ya) * y0;
            let ye = (f[3] - z * w.dg * yk + z * u.dg * ya) * y3;
            let most = yp.abs().max(yk.abs()).max(ya.abs());
            let lim = if most > 40.0 { 40.0 / most } else { 1.0 };
            x = [p - yp * lim, k - yk * lim, a - ya * lim];
            e -= (ye * lim).clamp(-150.0, 150.0);
            i = [u.i - u.dg * ya - u.de * ye, w.i - w.dg * yk - w.de * ye];
            ic = [(x[2] - s.c[0]) * RG + g0 - dg0 * ya, (x[1] - s.c[1]) * RG + g1 - dg1 * yk];
            i3 = kd;
            if most < 0.05 && ye.abs() < 0.2 {
                break;
            }
        }
        s.dx = if DC { [0.0; 3] } else { [x[0] - s.x[0], x[1] - s.x[1], x[2] - s.x[2]] };
        s.x = x;
        s.c = [s.c[0] + t / 10e-9 * ic[0], s.c[1] + t / 10e-9 * ic[1]];
        let v = zs * (i[0] - i[1]) + vs;
        s.k3 = R3 * (i3 + b2 * (1.0 / 220e3) + v * (1.0 / 47e3));
        if !DC {
            self.out.step(i, e);
        }
        let is = tu.v6.screen_current(g[0], &scr) + tu.v6.screen_current(g[1], &scr);
        s.ko += t / CB * (i[0] + i[1] + is - s.ko * (1.0 / RKO));

        // Supply.
        let rect = ((VOC - b0) * (1.0 / RECT)).max(0.0) * (1.0 + ripple);
        let (i01, i12, i23) = ((b0 - b1) * (1.0 / 4e3), (b1 - b2) * (1.0 / 1e3), (b2 - b3) * (1.0 / 10e3));
        s.b[0] = b0 + t / CB * (rect - i01 - i[0] - i[1]);
        s.b[1] = b1 + t / CB * (i01 - i12 - is);
        s.b[2] = b2 + t / CB * (i12 - i23 - (b2 - x[0]) * RA - (b2 - x[2]) * RS - OTHERS);
        s.b[3] = b3 + t / CB * (i23 - 2.0 * (b3 - self.without.v[0]) * (1.0 / 270e3) - 2.0 * b3 * (1.0 / 220e3));
        v
    }

    /// Volts at the jack in, volts at the voice coils out.
    pub fn block(&mut self, x: &mut [f32; TICK], k: &LagoonKnobs, noise: f32) {
        let knobs = [k.volume, k.bass, k.treble];
        self.with.set(knobs);
        self.without.set(knobs);
        // The plug takes a few milliseconds.
        let to = if k.both { [1.0, 1.0] } else if k.intensity > 0.0 { [0.0, 1.0] } else { [1.0, 0.0] };
        let step = (TICK as f64 * self.t / 0.02).min(1.0);
        let mut slope = [0.0; 2];
        for i in 0..2 {
            slope[i] = (to[i] - self.plug[i]).clamp(-step, step) / TICK as f64;
        }
        let in_use = self.plug[1] > 0.0 || to[1] > 0.0;
        if noise > 0.0 {
            for x in x.iter_mut() {
                *x += self.noise.bi() * 1.9e-5 * noise;
            }
        }
        // The discs move with the oscillator: worked out once a tick, drawn
        // straight in between.
        let hz = f64::from(1.2 + 8.3 * k.speed * k.speed);
        self.lfo = if k.intensity > 0.0 { (self.lfo + hz * TICK as f64 * self.t).fract() } else { 0.0 };
        let r = DISC * (SWING * f64::from(k.intensity) * (TAU * self.lfo).sin()).exp();
        let turn = 1.0 / (1.0 + self.t / (2.0 * CP * r));
        let drift = (turn - self.turn) / TICK as f64;
        self.mains = (self.mains + 120.0 * TICK as f64 * self.t).fract();
        let ripple = f64::from(noise) * gulp(self.mains);
        let t = self.t;
        for x in x {
            self.turn += drift;
            self.plug = [self.plug[0] + slope[0], self.plug[1] + slope[1]];
            let v = f64::from(*x);
            *x = self.one::<false>([v * self.plug[0], v * self.plug[1]], in_use, t, ripple, self.turn) as f32;
        }
        self.turn = turn;
        for (p, to) in self.plug.iter_mut().zip(to) {
            if (*p - to).abs() < 1e-9 {
                *p = to;
            }
        }
    }

    /// Volts at rest, for tests: first plate, second plate, driver,
    /// splitter's cathode and plate, output cathodes, supplies of the output
    /// valves' plates and screens.
    #[cfg(test)]
    fn rest(&self) -> [f64; 8] {
        let s = &self.s;
        [self.without.v[0], s.p2, s.x[0], s.x[1], s.x[2], s.ko, s.b[0], s.b[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The volts written into the drawing.
    #[test]
    fn it_rests_where_the_drawing_says() {
        let is = Lagoon::new(96_000.0).rest();
        println!("{is:.0?}");
        for ((is, want), within) in is.into_iter().zip([120.0, 170.0, 150.0, 105.0, 225.0, 26.0, 425.0, 350.0]).zip([0.1, 0.1, 0.30, 0.1, 0.1, 0.1, 0.1, 0.05]) {
            assert!((is / want - 1.0).abs() < within, "{is:.1} V instead of {want}");
        }
    }

    /// Neither the plug that changes channels nor the vibrato coming on
    /// makes a noise of its own.
    #[test]
    fn changing_channels_is_quiet() {
        let mut a = Lagoon::new(96_000.0);
        let mut worst = 0.0f32;
        for i in 0..6000 {
            let k = LagoonKnobs { volume: 0.4, bass: 0.5, treble: 0.5, intensity: if (i / 1500) % 2 == 0 { 0.0 } else { 0.6 }, speed: 0.5, both: i >= 4500 };
            let mut y = [0.0f32; TICK];
            a.block(&mut y, &k, 0.0);
            if i > 200 {
                worst = y.iter().fold(worst, |m, v| m.max(v.abs()));
            }
        }
        println!("{worst:.4} V with nothing plugged in");
        assert!(worst < 0.02);
    }
}
