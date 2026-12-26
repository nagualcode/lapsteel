//! The hall: the loudspeaker, a second one some way off, and what the walls
//! send back.
//!
//! In 1938 nobody had a reverberation unit. The manual of the best known
//! Hawaiian amplifier told its owner to plug in a second loudspeaker and put
//! it about 35 feet away, on a long cord: the audience hears the music again
//! a thirtieth of a second later, from somewhere else. That is what this
//! does. Both loudspeakers stand in the same hall, and everything else
//! follows from where they stand:
//!
//! - the **way through the air**: d/343 seconds for d metres, some treble
//!   lost on the way, a hair earlier at one ear than at the other;
//! - the **first reflections**, off floor, ceiling, walls and whatever is
//!   behind the loudspeaker: mirror images, whose distances come from the
//!   same geometry. A loudspeaker throws its treble forward, so what comes
//!   round the sides is darker;
//! - the **late field**, a feedback network of sixteen lines, 1.2 s of them
//!   in all. A room above a few hundred hertz has so many resonances that
//!   at any pitch at least three overlap (Schroeder 1954), and only then does
//!   it sound like a room and not like a tube: with a decay of 0.9 s that
//!   takes 1.2 s of delay, four times what there was before.
//!
//! The farther a loudspeaker, the less of it arrives directly; the hall
//! hears it just as well from anywhere. Past three metres and a half or so
//! it is mostly the hall that is heard [physics; the hall is DESIGN].

use super::simd::F4;
use super::{HOP, HighPass, LowPass};

/// Speed of sound at a warm night's 25 °C, m/s.
const SOUND: f32 = 346.0;
/// From here on a loudspeaker is heard more by way of the hall, m.
const CRITICAL: f32 = 3.5;
/// The microphones of the hall stand this far from the amplifier, m.
const NEAR: f32 = 4.5;
/// How fast the second loudspeaker can be carried about, m/s.
const CARRY: f32 = 3.0;
/// Levels: the hall at its fullest stands 6 dB under the amplifier; the
/// second loudspeaker at its loudest is as loud as the first.
const MAIN: f32 = 0.62;
const FAR: f32 = 1.36;
/// The farthest it goes, m.
pub const FARTHEST: f32 = 20.0;

/// Mirror images: how far off the straight line each one is (m, for the
/// left and the right microphone), what the wall leaves of it, and whether
/// it left the loudspeaker sideways (dark).
const IMAGES: [([f32; 2], f32, bool); 6] = [
    ([1.55, 1.62], 0.55, false),  // floor
    ([7.05, 7.12], 0.62, true),   // ceiling
    ([9.10, 10.35], 0.74, true),  // left wall
    ([14.2, 12.75], -0.74, true), // right wall
    ([16.9, 17.6], 0.45, true),   // a wall by way of the ceiling
    ([18.8, 18.1], -0.42, true),
];
/// The wall behind the loudspeaker, m further on, and what it leaves.
const BEHIND: ([f32; 2], f32) = ([3.7, 4.2], 0.40);
const TAPS: usize = IMAGES.len() + 2;

const LINES: usize = 16;
/// Lengths of the lines, seconds: no two in a simple ratio.
const LEN_S: [f64; LINES] = [
    0.02911, 0.03527, 0.04111, 0.04673, 0.05297, 0.05869, 0.06529, 0.07187, 0.07873, 0.08531, 0.09187, 0.09829, 0.10513, 0.11171, 0.11867, 0.12589,
];
/// Seconds for 60 dB: low down, and at the top [DESIGN: a dance hall with
/// people in it].
const T60: [f64; 2] = [0.95, 0.34];

/// Where a tap reads: whole samples back, how far on to the next one, gain.
#[derive(Clone, Copy, Default)]
struct Tap {
    back: usize,
    part: f32,
    gain: f32,
    dark: bool,
}

/// One loudspeaker in the hall.
struct Source {
    taps: [[Tap; TAPS]; 2],
    /// Distance it is worked out for, m.
    at: f32,
    /// Share that goes to the late field, and its delay in samples.
    hall: f32,
    late: usize,
}

impl Source {
    fn new(fs: f32, at: f32) -> Self {
        let mut s = Self { taps: [[Tap::default(); TAPS]; 2], at: -1.0, hall: 0.0, late: 0 };
        s.place(fs, at);
        s
    }

    fn place(&mut self, fs: f32, d: f32) {
        if self.at == d {
            return;
        }
        self.at = d;
        let far = d / CRITICAL;
        // Straight and by way of the hall: together always the same energy.
        let straight = 1.0 / (1.0 + far * far).sqrt();
        self.hall = far * straight;
        self.late = ((d / SOUND + 0.004) * fs) as usize;
        for (ear, taps) in self.taps.iter_mut().enumerate() {
            let side = if ear == 0 { -0.11 } else { 0.11 };
            let mut tap = |k: usize, way: f32, gain: f32, dark: bool| {
                let t = way / SOUND * fs;
                taps[k] = Tap { back: t as usize, part: t.fract(), gain, dark };
            };
            tap(0, d + side, straight, false);
            for (k, (off, left, dark)) in IMAGES.iter().enumerate() {
                let way = (d * d + off[ear] * off[ear]).sqrt() + 0.3 * side;
                tap(k + 1, way, straight * left * d.max(1.0) / way, *dark);
            }
            let way = d + BEHIND.0[ear];
            tap(TAPS - 1, way, straight * BEHIND.1 * d.max(1.0) / way, true);
        }
    }
}

/// The last 200 ms of a signal, a ring with its first hop repeated.
struct Past {
    x: Vec<f32>,
}

impl Past {
    fn new(fs: f64) -> Self {
        Self { x: vec![0.0; ((0.2 * fs) as usize).next_power_of_two() + HOP + 1] }
    }
    fn len(&self) -> usize {
        self.x.len() - HOP - 1
    }
    fn write(&mut self, at: usize, x: &[f32; HOP]) {
        self.x[at..at + HOP].copy_from_slice(x);
        if at == 0 {
            let n = self.len();
            self.x[n..n + HOP].copy_from_slice(x);
            self.x[n + HOP] = self.x[HOP];
        }
    }
    /// A hop, `back` samples ago, moved on by a fraction of one.
    #[inline(always)]
    fn add(&self, at: usize, tap: &Tap, g: f32, out: &mut [f32; HOP]) {
        let k = at.wrapping_sub(tap.back + 1) & (self.len() - 1);
        let run: &[f32; HOP + 1] = self.x[k..k + HOP + 1].try_into().expect("a hop");
        let (new, old) = (g * tap.gain * (1.0 - tap.part), g * tap.gain * tap.part);
        for i in 0..HOP {
            out[i] += new * run[i + 1] + old * run[i];
        }
    }
    fn read(&self, at: usize, back: usize) -> [f32; HOP] {
        let k = at.wrapping_sub(back) & (self.len() - 1);
        self.x[k..k + HOP].try_into().expect("a hop")
    }
}

/// Every line is much longer than a hop, so a whole hop of each can be read
/// before any of it is written.
pub struct Space {
    fs: f32,
    bright: Past,
    dark: Past,
    at: usize,
    hp: HighPass,
    air: LowPass,
    round: LowPass,
    main: Source,
    far: Source,
    /// Where the second loudspeaker is on its way to.
    d: f32,
    /// Smoothed amounts: the hall for the first one, and the second one.
    g: [f32; 2],
    k_g: f32,
    lines: [Vec<f32>; LINES],
    pos: [usize; LINES],
    /// One low-pass per line: y = b·x + a·y₁.
    b: [F4; LINES / 4],
    a: [F4; LINES / 4],
    y1: [F4; LINES / 4],
    /// Two short all-passes that thicken what goes into the lines.
    thick: [(Vec<f32>, usize); 3],
    /// Loudness of the late field against what goes in.
    level: f32,
    pub energy: f32,
    clean: bool,
}

/// ± one half: a 4 × 4 Hadamard matrix over the lanes of a vector …
#[inline(always)]
fn mix4(v: F4) -> F4 {
    let [a, b, c, d] = v.array();
    let (p, q, r, s) = (a + b, a - b, c + d, c - d);
    F4::new([0.5 * (p + r), 0.5 * (q + s), 0.5 * (p - r), 0.5 * (q - s)])
}

impl Space {
    pub fn new(fs: f64) -> Self {
        let gain = LEN_S.map(|t| T60.map(|t60| 10f64.powf(-3.0 * t / t60)));
        // Unit gain through a one-pole at both ends: b/(1 − a) = low,
        // b/(1 + a) = high.
        let pole = gain.map(|[lo, hi]| (lo - hi) / (lo + hi));
        let lane = |f: &dyn Fn(usize) -> f64| -> [F4; LINES / 4] { std::array::from_fn(|k| F4::new(std::array::from_fn(|i| f(4 * k + i) as f32))) };
        // The top is meant for half the usual sample rate; at others the
        // pole moves so that the corner stays.
        let bend = 48_000.0 / fs;
        let a = |i: usize| pole[i].powf(bend.min(2.0));
        Self {
            fs: fs as f32,
            bright: Past::new(fs),
            dark: Past::new(fs),
            at: 0,
            hp: HighPass::new(140.0, fs),
            air: LowPass::new(6500.0, fs),
            round: LowPass::new(1900.0, fs),
            main: Source::new(fs as f32, NEAR),
            far: Source::new(fs as f32, 10.7),
            d: 10.7,
            g: [0.0; 2],
            k_g: (HOP as f64 / (0.02 * fs)).min(1.0) as f32,
            lines: LEN_S.map(|t| vec![0.0; (t * fs) as usize + 1]),
            pos: [0; LINES],
            b: lane(&|i| gain[i][0] * (1.0 - a(i))),
            a: lane(&a),
            y1: [F4::splat(0.0); LINES / 4],
            thick: [0.00321, 0.00733, 0.01277].map(|t: f64| (vec![0.0; (t * fs) as usize + 1], 0)),
            level: 0.30,
            energy: 0.0,
            clean: true,
        }
    }

    /// What the hall adds to each ear. `room`: how much of the hall comes
    /// with the amplifier itself; `far`: loudness of a second loudspeaker at
    /// `d` metres.
    pub fn block(&mut self, x: &[f32; HOP], room: f32, far: f32, d: f32) -> [[f32; HOP]; 2] {
        self.clean = false;
        // Carried, not beamed: the way through the air changes as it moves.
        let step = CARRY * HOP as f32 / self.fs;
        self.d = if self.g[1] < 1e-4 { d } else { self.d + (d - self.d).clamp(-step, step) };
        self.far.place(self.fs, self.d);
        for (g, to) in self.g.iter_mut().zip([room, far]) {
            *g += (to - *g) * self.k_g;
            if to == 0.0 && *g < 1e-5 {
                *g = 0.0;
            }
        }
        let at = self.at;
        let mut x = *x;
        self.hp.block(&mut x);
        self.air.block(&mut x);
        self.bright.write(at, &x);
        self.round.block(&mut x);
        self.dark.write(at, &x);

        let mut out = [[0.0f32; HOP]; 2];
        let mut feed = [0.0f32; HOP];
        for (s, g) in [(&self.main, MAIN * self.g[0]), (&self.far, FAR * self.g[1])] {
            if g == 0.0 {
                continue;
            }
            for (out, taps) in out.iter_mut().zip(&s.taps) {
                for t in taps {
                    let past = if t.dark { &self.dark } else { &self.bright };
                    past.add(at + HOP, t, g, out);
                }
            }
            let late = self.bright.read(at, s.late);
            for i in 0..HOP {
                feed[i] += g * s.hall * late[i];
            }
        }
        self.at = (at + HOP) & (self.bright.len() - 1);
        for (line, p) in &mut self.thick {
            let mut old = [0.0f32; HOP];
            let n = HOP.min(line.len() - *p);
            old[..n].copy_from_slice(&line[*p..*p + n]);
            old[n..].copy_from_slice(&line[..HOP - n]);
            for i in 0..HOP {
                let y = old[i] - 0.62 * feed[i];
                old[i] = feed[i] + 0.62 * y;
                feed[i] = y;
            }
            line[*p..*p + n].copy_from_slice(&old[..n]);
            line[..HOP - n].copy_from_slice(&old[n..]);
            *p = if *p + HOP < line.len() { *p + HOP } else { *p + HOP - line.len() };
        }

        let mut rows = [[0.0f32; HOP]; LINES];
        for (row, (line, p)) in rows.iter_mut().zip(self.lines.iter().zip(self.pos)) {
            let n = HOP.min(line.len() - p);
            row[..n].copy_from_slice(&line[p..p + n]);
            row[n..].copy_from_slice(&line[..HOP - n]);
        }
        for i in 0..HOP {
            let mut y: [F4; LINES / 4] = std::array::from_fn(|k| F4::new(std::array::from_fn(|l| rows[4 * k + l][i])));
            for k in 0..LINES / 4 {
                y[k] = self.b[k] * y[k] + self.a[k] * self.y1[k];
                self.y1[k] = y[k];
            }
            // Every line feeds every other: a Hadamard matrix of sixteen,
            // four by four.
            let q = y.map(mix4);
            let (p, r) = ([q[0] + q[1], q[2] + q[3]], [q[0] - q[1], q[2] - q[3]]);
            let half = F4::splat(0.5);
            let z = [half * (p[0] + p[1]), half * (r[0] + r[1]), half * (p[0] - p[1]), half * (r[0] - r[1])];
            let f = F4::splat(feed[i]);
            for k in 0..LINES / 4 {
                for (l, v) in (z[k] + f).array().into_iter().enumerate() {
                    rows[4 * k + l][i] = v;
                }
            }
            let (l, r) = ((y[0] - y[2]).array(), (y[1] - y[3]).array());
            out[0][i] += self.level * ((l[0] - l[1]) + (l[2] - l[3]));
            out[1][i] += self.level * ((r[0] - r[1]) + (r[2] - r[3]));
        }
        for (row, (line, p)) in rows.iter().zip(self.lines.iter_mut().zip(&mut self.pos)) {
            let n = HOP.min(line.len() - *p);
            line[*p..*p + n].copy_from_slice(&row[..n]);
            line[..HOP - n].copy_from_slice(&row[n..]);
            *p = if *p + HOP < line.len() { *p + HOP } else { *p + HOP - line.len() };
        }
        let loud: f32 = out[0].iter().zip(&out[1]).map(|(l, r)| l.abs() + r.abs()).sum();
        self.energy = 0.996 * self.energy + 0.0005 * loud;
        out
    }

    pub fn clear(&mut self) {
        if self.clean {
            return;
        }
        self.clean = true;
        self.bright.x.fill(0.0);
        self.dark.x.fill(0.0);
        for l in &mut self.lines {
            l.fill(0.0);
        }
        for (l, _) in &mut self.thick {
            l.fill(0.0);
        }
        self.y1 = [F4::splat(0.0); LINES / 4];
        self.hp.clear();
        self.air.clear();
        self.round.clear();
        self.energy = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 48_000.0;

    /// Both ears, `seconds` of it, for the signal `x(t)`.
    fn hall(seconds: f64, room: f32, far: f32, d: impl Fn(f64) -> f32, x: impl Fn(usize) -> f32) -> [Vec<f32>; 2] {
        let _ftz = crate::denormals::NoDenormals::new();
        let mut s = Space::new(FS);
        let mut out = [Vec::new(), Vec::new()];
        // The knobs have been where they are for a while.
        for _ in 0..2000 {
            s.block(&[0.0; HOP], room, far, d(0.0));
        }
        for k in 0..(seconds * FS) as usize / HOP {
            let y = s.block(&std::array::from_fn(|i| x(k * HOP + i)), room, far, d((k * HOP) as f64 / FS));
            for (out, y) in out.iter_mut().zip(y) {
                out.extend(y);
            }
        }
        out
    }
    fn click(n: usize) -> f32 {
        if n == 0 { 1.0 } else { 0.0 }
    }

    /// The second loudspeaker is heard after the time the sound needs, and
    /// nothing of it before.
    #[test]
    fn the_echo_comes_from_as_far_as_it_says() {
        for d in [2.0f32, 10.7, 20.0] {
            let [l, _] = hall(0.2, 0.0, 1.0, |_| d, click);
            let due = (d / SOUND * FS as f32) as usize;
            let before = l[..due - 40].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let first = l[due - 40..due + 60].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            println!("{d} m: {:.1} ms, {:.0} dB before it", 1e3 * due as f32 / FS as f32, 20.0 * (before / first).max(1e-9).log10());
            assert!(before < 1e-4 * first && first > 0.02, "{d} m: {before} then {first}");
        }
    }

    /// A dance hall with people in it: about a second, less at the top.
    #[test]
    fn the_hall_dies_away() {
        let [l, r] = hall(2.5, 1.0, 0.0, |_| 10.7, click);
        let t60 = |x: &[f32], hz: f64| {
            use crate::dsp::{Biquad, Bq};
            let mut f = [Biquad::new(Bq::Hp, hz / 1.4, 0.7, FS), Biquad::new(Bq::Lp, hz * 1.4, 0.7, FS)];
            let y: Vec<f64> = x.iter().map(|x| f.iter_mut().fold(f64::from(*x), |x, f| f.run(x)).powi(2)).collect();
            // Energy still to come (Schroeder 1965), between −5 and −35 dB.
            let mut left: Vec<f64> = y.iter().rev().scan(0.0, |s, v| { *s += v; Some(*s) }).collect();
            left.reverse();
            let at = |db: f64| left.iter().position(|e| 10.0 * (e / left[0]).log10() < db).expect("it dies") as f64 / FS;
            2.0 * (at(-35.0) - at(-5.0))
        };
        let (low, high) = (t60(&l, 500.0), t60(&l, 5000.0));
        println!("{low:.2} s at 500 Hz, {high:.2} s at 5 kHz");
        assert!((0.7..1.3).contains(&low) && high < 0.9 * low && high > 0.4);
        let both: f32 = l[4800..].iter().zip(&r[4800..]).map(|(a, b)| a * b).sum();
        let each = |x: &[f32]| x[4800..].iter().map(|v| v * v).sum::<f32>();
        assert!((both / (each(&l) * each(&r)).sqrt()).abs() < 0.35, "two ears");
    }

    /// Carried across the hall while a note sounds: the pitch leans a
    /// little, and nothing clicks.
    #[test]
    fn carrying_the_loudspeaker_makes_no_noise() {
        let tone = |n: usize| (std::f64::consts::TAU * 440.0 * n as f64 / FS).sin() as f32 * 0.3;
        let above = |d: fn(f64) -> f32| {
            use crate::dsp::{Biquad, Bq};
            let [l, _] = hall(4.0, 0.0, 1.0, d, tone);
            let mut f = [0.54, 1.31, 0.54, 1.31].map(|q| Biquad::new(Bq::Hp, 5000.0, q, FS));
            let y: Vec<f64> = l.iter().map(|x| f.iter_mut().fold(f64::from(*x), |x, f| f.run(x)).powi(2)).collect();
            10.0 * (y[24_000..].iter().sum::<f64>() / (y.len() - 24_000) as f64 / 0.045).log10()
        };
        let (still, moved) = (above(|_| 10.7), above(|t| if t < 1.0 { 3.0 } else { 18.0 }));
        println!("above 5 kHz: {still:.0} dB standing, {moved:.0} dB carried");
        assert!(still < -110.0 && moved < -50.0);
    }
}
