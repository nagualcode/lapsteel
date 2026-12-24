//! One string between the bar and the bridge.
//!
//! A single-loop digital waveguide of velocity waves, in two polarisations
//! (towards the body, and along it). `buf` holds the wave leaving the
//! bridge; after one trip to the bar and back (both ends invert it, so the
//! loop is positive) it goes through the string's stiffness (four equal
//! all-passes) and losses (three shelves) and leaves again.
//!
//! The bar is a moving end. The loop is read with a delay D that shrinks or
//! grows as the bar travels, and the wave that comes back from a moving end
//! is Doppler-shifted *and* scaled by the same factor, (1 − dD/dt). That
//! keeps the displacement of every partial as the string gets shorter, so
//! its energy goes as 1/L: the adiabatic invariant E/f of a real string.
//! No other energy correction is needed (or wanted).
//!
//! Everything that touches the string (pick, palm, bar) does it at a point:
//! it sees the velocity there, answers with a force, and the force F sends
//! F/2Z both ways. What goes outwards is written into the loop where that
//! point is; what goes to the bridge waits in a small queue for its travel
//! time.
//!
//! This file holds the state of a string and what happens to it at control
//! rate, plus the things that touch it one at a time (pick, palm, bar noise,
//! the length behind the bar). The loop itself, which runs every sample, is
//! in `pack.rs`, where several strings go through it side by side.

use super::pickup::Sense;
use super::strings::{SHELF_HZ, StringSpec};
use super::{Rng, TICK, exp_neg};

/// All-pass sections for the string's stiffness.
pub(super) const AP: usize = 4;
/// Cells of the loop repeated past its end: the longest run read in one piece.
pub(super) const PAD: usize = 6;
/// The all-pass match is exact at low frequency and falls short above; a
/// little excess centres the error over the range that is heard.
const STIFF_TRIM: f64 = 1.12;

/// Scale of the ridge noise against pure geometry: set so that a slide over
/// ringing strings sits as far under them as in the recording (−30 dB).
const BAR_NOISE: f32 = 0.8;

/// What the player and the bar ask of the string during one control tick.
#[derive(Clone, Copy)]
pub struct Touch {
    /// Pitch of the sounding length, Hz.
    pub f0: f64,
    /// Bar speed along the string, m/s.
    pub speed: f32,
    /// Palm on the strings: 0 off … 1 down.
    pub mute: f32,
    /// Seconds for the muted string to fall 60 dB.
    pub mute_t60: f32,
    /// How much sound gets past the bar, and rings behind it: 0..1.
    pub ghost: f32,
    /// Bar noise, 1 = as measured.
    pub noise: f32,
    /// Extra damping by a light or loose bar: nepers per round trip.
    pub bar_loss: f32,
}

/// A pick stroke.
#[derive(Clone, Copy)]
pub struct Stroke {
    /// How far the string is pulled, m.
    pub pull: f32,
    /// Pick to bridge, m.
    pub at: f32,
    /// 0 fingertip … 1 steel fingerpick.
    pub hard: f32,
    /// Direction: cos and sin of the angle from the vertical.
    pub dir: [f32; 2],
    /// The heel of the hand rests on the middle of the string.
    pub chime: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Pick {
    left: u32,
    age: u32,
    pull: u32,
    release: u32,
    s: Stroke,
    k: usize,
    /// Where the string is under the pick, m.
    y: [f32; 2],
    /// Contact stiffness and damping over the string's own 2Z (per sample).
    kappa: f32,
    rho: f32,
    scrape: f32,
    /// The pick's own roughness, smoothed (it is not white).
    rough: f32,
}

pub struct SteelString {
    pub spec: StringSpec,
    pub(super) fs: f32,
    /// The loop: a ring of `mask + 1` cells (vertical, lateral velocity),
    /// the first `PAD` of them repeated at the end.
    pub(super) buf: Box<[[f32; 2]]>,
    pub(super) mask: usize,
    pub(super) w: usize,
    /// On its way to the bridge: a ring half as long.
    pub(super) queue: Box<[[f32; 2]]>,
    pub(super) qi: usize,
    /// Round trip in the buffer (samples) and its ramp per sample.
    pub(super) d: f32,
    pub(super) dd: f32,
    d_to: f32,
    /// Whole period, samples.
    pub(super) period: f32,
    f0: f64,
    /// The string changed: work the loop out again.
    stale: bool,
    /// Spread of the all-passes (root of D³ − D = q), kept as the next guess.
    spread: f64,
    pub(super) ap_a: f32,
    pub(super) ap: [[f32; 2]; AP],
    pub(super) sh_b0: [f32; 3],
    pub(super) sh_b1: [f32; 3],
    pub(super) sh_a1: [f32; 3],
    pub(super) sh: [[f32; 2]; 3],
    sh_k: [f64; 3],
    pub(super) g: [f32; 2],
    pub(super) dg: [f32; 2],
    // Palm: a one-pole low-pass faded in, on top of the loss.
    pub(super) mute_p: f32,
    pub(super) mute_z: [f32; 2],
    // Pickup: a fixed comb (twice the way to the bridge) and the aperture.
    pub(super) tap_i: usize,
    pub(super) tap_h: [f32; 4],
    pub(super) ap_c: f32,
    pub(super) ap_z: [[f32; 2]; 2],
    /// Displacement over the pickup, m.
    pub(super) disp: [f32; 2],
    pub(super) leak: f32,
    pub(super) flux0: f32,
    pub(super) sense: Sense,
    pub(super) pick: Option<Pick>,
    // Chime: a damper in the middle of the string.
    pub(super) palm_left: u32,
    palm_len: u32,
    palm_k: usize,
    // Tension rise from the stretch of a hard pluck: mean v² of the wave.
    pub(super) v2: f32,
    // Behind the bar.
    back: Box<[f32]>,
    bw: usize,
    back_lp: f32,
    ghost: f32,
    /// Samples from bar to bridge, and round the length behind the bar
    /// (0: too short to matter).
    pub(super) half: usize,
    back_len: usize,
    // The bar over the windings.
    ridge_ph: f32,
    ridge_a: f32,
    ridge_b: f32,
    ride_inc: f32,
    ride_amp: f32,
    ride_y: f32,
    rng: Rng,
    /// The pick has a chance of its own, so that turning the bar noise does
    /// not change the plucks.
    rng_pick: Rng,
    /// What was sounding when the string was stopped dead (flux rate, force):
    /// it fades instead of being cut.
    pub(super) last: [f32; 2],
    tail: [f32; 2],
    fade: f32,
    /// Peak displacement seen by the pickup during the last tick, m.
    pub level: f32,
    pub active: bool,
    quiet: u32,
    /// Nothing has been written to the rings since they were emptied.
    clean: bool,
}

/// Where the sound comes out: one tick of it.
pub struct Outs<'a> {
    /// Sum of the strings' relative flux changes (derivative taken: V before
    /// scaling).
    pub emf: &'a mut [f32; TICK],
    /// Force on the bridge, N.
    pub force: &'a mut [f32; TICK],
    /// Bar noise for the air (acoustic body only).
    pub air: &'a mut [f32; TICK],
}

#[inline]
fn lagrange4(f: f32) -> [f32; 4] {
    let (a, b, c, d) = (f + 1.0, f, f - 1.0, f - 2.0);
    [-b * c * d / 6.0, a * c * d / 2.0, -a * b * d / 2.0, a * b * c / 6.0]
}

/// Share of a wave that gets past the bar. Fingers trail behind a player's
/// bar and keep this to nothing; lift them and the rest of the string joins in.
fn leak(ghost: f32) -> f32 {
    0.10 * ghost * ghost
}

/// Real root ≥ 1 of D³ − D = q, from a guess near it (Newton; the bar moves
/// little from one tick to the next, and two or three steps are enough).
fn cubic(q: f64, guess: f64) -> f64 {
    // From above the root the steps never overshoot.
    let mut d = guess.max(1.0);
    for _ in 0..40 {
        let e = (d * (d * d - 1.0) - q) / (3.0 * d * d - 1.0);
        d -= e;
        if e.abs() < 1e-13 * d {
            break;
        }
    }
    d.max(1.0)
}

/// A short run out of a ring.
#[inline(always)]
fn fetch<T, const N: usize>(ring: &[T], from: usize, get: impl Fn(&T) -> f32) -> [f32; N] {
    let mask = ring.len() - 1;
    let k = from & mask;
    match ring.get(k..k + N) {
        Some(run) => std::array::from_fn(|i| get(&run[i])),
        None => std::array::from_fn(|i| get(&ring[(k + i) & mask])),
    }
}

/// Cells of the loop at a sample rate: a power of two that holds the lowest
/// note anybody will ask for (24 Hz).
fn cells(fs: f64) -> usize {
    if fs > 100_000.0 { 8192 } else { 4096 }
}

impl SteelString {
    pub fn new(spec: StringSpec, fs: f64, seed: u32) -> Self {
        let n = cells(fs);
        let mut s = Self {
            spec,
            fs: fs as f32,
            buf: vec![[0.0; 2]; n + PAD].into_boxed_slice(),
            mask: n - 1,
            w: 0,
            queue: vec![[0.0; 2]; n / 2].into_boxed_slice(),
            qi: 0,
            d: 200.0,
            dd: 0.0,
            d_to: 200.0,
            period: 218.0,
            f0: 0.0,
            stale: true,
            spread: 1.0,
            ap_a: 0.0,
            ap: [[0.0; 2]; AP],
            sh_b0: [1.0; 3],
            sh_b1: [0.0; 3],
            sh_a1: [0.0; 3],
            sh: [[0.0; 2]; 3],
            sh_k: std::array::from_fn(|k| (std::f64::consts::PI * SHELF_HZ[k] / fs).tan()),
            g: [0.99; 2],
            dg: [0.0; 2],
            mute_p: 0.0,
            mute_z: [0.0; 2],
            tap_i: 8,
            tap_h: [0.0, 1.0, 0.0, 0.0],
            ap_c: 0.0,
            ap_z: [[0.0; 2]; 2],
            disp: [0.0; 2],
            leak: (1.0 - std::f64::consts::TAU * 6.0 / fs) as f32,
            flux0: 0.0,
            sense: super::pickup::HORSESHOE,
            pick: None,
            palm_left: 0,
            palm_len: 1,
            palm_k: 100,
            v2: 0.0,
            back: vec![0.0; n / 2].into_boxed_slice(),
            bw: 0,
            back_lp: 0.0,
            ghost: 0.0,
            half: 100,
            back_len: 0,
            ridge_ph: 0.0,
            ridge_a: 0.0,
            ridge_b: 0.0,
            ride_inc: 0.0,
            ride_amp: 0.0,
            ride_y: 0.0,
            rng: Rng::new(seed.wrapping_mul(0x9E37_79B1) ^ 0x51EE_7000),
            rng_pick: Rng::new(seed.wrapping_mul(0x85EB_CA77) ^ 0x7E57),
            last: [0.0; 2],
            tail: [0.0; 2],
            fade: (-1.0 / (0.0012 * fs)).exp() as f32,
            level: 0.0,
            active: false,
            quiet: 0,
            clean: true,
        };
        for k in 0..3 {
            s.sh_a1[k] = ((s.sh_k[k] - 1.0) / (s.sh_k[k] + 1.0)) as f32;
        }
        s
    }

    /// Another string on the same peg (its age or the concert pitch changed);
    /// what is ringing goes on.
    pub fn restring(&mut self, spec: StringSpec) {
        self.spec = spec;
        self.stale = true;
    }

    pub fn set_pickup(&mut self, sense: Sense, at: f32) {
        self.sense = sense;
        let two_way = (2.0 * at / self.spec.c as f32 * self.fs).max(2.0);
        let i = two_way as usize;
        self.tap_i = i;
        self.tap_h = lagrange4(two_way - i as f32);
        // Two equal poles with the variance of the rectangular aperture.
        let n = sense.aperture / self.spec.c as f32 * self.fs;
        let v = n * n / 12.0;
        // Two poles p: variance 2p/(1−p)² = v  →  p = 1 + 1/v − √(2/v + 1/v²).
        self.ap_c = if v < 1e-3 { 0.0 } else { 1.0 + 1.0 / v - (2.0 / v + 1.0 / (v * v)).sqrt() };
    }

    /// The hand stops the string to play it somewhere else.
    pub fn stop(&mut self) {
        let tail = [self.tail[0] + self.last[0], self.tail[1] + self.last[1]];
        self.clear();
        self.tail = tail;
    }

    pub fn clear(&mut self) {
        self.last = [0.0; 2];
        self.tail = [0.0; 2];
        if !self.clean {
            self.buf.fill([0.0; 2]);
            self.queue.fill([0.0; 2]);
            self.back.fill(0.0);
            self.clean = true;
        }
        self.ap = [[0.0; 2]; AP];
        self.sh = [[0.0; 2]; 3];
        self.mute_z = [0.0; 2];
        self.ap_z = [[0.0; 2]; 2];
        self.disp = [0.0; 2];
        self.flux0 = 0.0;
        self.pick = None;
        self.palm_left = 0;
        self.v2 = 0.0;
        self.back_lp = 0.0;
        self.level = 0.0;
        self.active = false;
        self.quiet = 0;
        self.f0 = 0.0;
    }

    /// Start a stroke. The string keeps ringing until the pick lands on it.
    pub fn pluck(&mut self, s: Stroke) {
        let fs = self.fs;
        let hard = s.hard.clamp(0.0, 1.0);
        // The pick leans into the string for a few milliseconds (longer on
        // a slow string, which needs the time to take its shape), then lets
        // go over a fraction of one: a fingertip slowly, steel at once.
        let period = if self.f0 > 0.0 { (1.0 / self.f0) as f32 } else { 0.0025 };
        let pull = ((0.95 * period).clamp(2.4e-3, 5.0e-3) * (1.15 - 0.25 * hard) * fs) as u32;
        let release = (0.60e-3 * (0.03f32 / 0.60).powf(hard) * fs).max(2.0) as u32;
        let stiff = 0.45e-3 * (0.10f32 / 0.45).powf(hard);
        self.pick = Some(Pick {
            left: pull + release,
            age: 0,
            pull: pull.max(4),
            release,
            s,
            k: 0,
            y: [0.0; 2],
            kappa: 1.0 / (stiff * fs),
            rho: 0.5 + 1.2 * hard,
            scrape: if self.spec.wound { 0.016 } else { 0.006 } * (0.3 + hard),
            rough: 0.0,
        });
        if s.chime {
            self.palm_len = (0.046 * fs) as u32;
            self.palm_left = self.palm_len;
        } else {
            self.palm_left = 0;
        }
        self.active = true;
        self.clean = false;
        self.quiet = 0;
    }

    /// Control-rate update, once per `TICK` samples.
    pub fn tick(&mut self, t: &Touch) {
        let n = TICK as f32;
        let fs = f64::from(self.fs);
        let s = &self.spec;
        // Stretching a string raises its tension: Δf/f = ½ (EA/T) ε, with ε
        // half the mean squared slope, i.e. that of one of the two waves.
        // The tension evens out over the whole string: the length behind
        // the bar and some 10 cm between bridge and tuners give way too.
        let slope = f64::from(self.v2) / (s.c * s.c);
        let share = s.scale / (s.scale + 0.10) * (s.f_open / t.f0).min(1.0);
        let stretch = (0.5 * share * s.ea_over_t * slope).min(0.035);
        let lowest = (fs / (self.mask + 1 - 96) as f64).max(20.0);
        let f0 = (t.f0 * (1.0 + stretch)).clamp(lowest, 0.12 * fs);
        self.ghost = t.ghost;
        if self.stale || self.f0 == 0.0 || (f0 / self.f0 - 1.0).abs() > 1e-7 {
            let first = self.f0 == 0.0;
            self.stale = false;
            self.f0 = f0;
            self.retune(first);
        }
        // No bar moves faster than half the speed of the wave.
        let way = self.d_to - self.d;
        self.dd = if way.abs() < 1e-4 { 0.0 } else { (way / n).clamp(-0.5, 0.5) };
        // Loss common to all partials.
        let base = self.spec.loss[0] / self.f0 + self.spec.end_loss + f64::from(t.bar_loss) + 0.5 * f64::from(leak(self.ghost)).powi(2);
        let palm = if t.mute > 0.0 { f64::from(t.mute) * 6.9 / (f64::from(t.mute_t60) * self.f0) } else { 0.0 };
        let g = [exp_neg(base + palm) as f32, exp_neg(1.9 * base + palm) as f32];
        self.dg = [(g[0] - self.g[0]) / n, (g[1] - self.g[1]) / n];
        // Skin on the string also eats the top.
        self.mute_p = 0.45 * t.mute;
        // The bar's ride over the windings.
        self.ride(t);
        if self.palm_left > 0 {
            self.palm_k = ((0.25 * self.period) as usize).clamp(3, self.queue.len() - 8);
        }
        if let Some(pk) = &mut self.pick {
            let s = &self.spec;
            let reach = 0.46 * s.scale * s.f_open / self.f0;
            let at = f64::from(pk.s.at).min(reach);
            pk.k = ((at / s.c * fs) as usize).clamp(2, self.queue.len() - 8);
        }
    }

    /// Everything that follows from the pitch: how much of the round trip is
    /// left to the ring once stiffness and losses have taken their share.
    fn retune(&mut self, first: bool) {
        let fs = f64::from(self.fs);
        let s = &self.spec;
        let f0 = self.f0;
        let p = fs / f0;
        let w0 = std::f64::consts::TAU / p;
        let b = s.b_open * (f0 / s.f_open).powi(2);
        let q = STIFF_TRIM * 12.0 * b * p.powi(3) / (8.0 * std::f64::consts::PI.powi(2) * AP as f64);
        self.spread = cubic(q, self.spread);
        let dc = self.spread;
        self.ap_a = ((1.0 - dc) / (1.0 + dc)) as f32;
        let half = (0.5 * w0).tan();
        // Phase of the shelves at the fundamental: the angles add up as the
        // arms of one complex number, and one arctangent reads them all.
        let (mut re, mut im) = (1.0, 0.0);
        for k in 0..3 {
            let hf = exp_neg(s.loss[k + 1] / f0);
            let kk = self.sh_k[k];
            self.sh_b0[k] = ((kk + hf) / (kk + 1.0)) as f32;
            self.sh_b1[k] = ((kk - hf) / (kk + 1.0)) as f32;
            // atan(r) − atan(hf·r)
            let r = half / kk;
            let (x, y) = (1.0 + hf * r * r, (1.0 - hf) * r);
            (re, im) = (re * x - im * y, re * y + im * x);
        }
        let lag = (AP as f64 * 2.0 * (dc * half).atan() + im.atan2(re)) / w0;
        self.period = p as f32;
        self.d_to = ((p - lag) as f32).clamp(4.0, (self.mask + 1 - 8) as f32);
        if first {
            self.d = self.d_to;
        }
        self.half = ((0.5 * self.period) as usize).clamp(3, self.queue.len() - 2);
        let behind = 2.0 * s.scale * (1.0 - s.f_open / f0) / s.c * fs;
        self.back_len = if behind > 6.0 { (behind as usize).min(self.back.len() - 8) } else { 0 };
    }

    /// Prepare the bar-noise generator for this tick.
    fn ride(&mut self, t: &Touch) {
        let v = t.speed.abs();
        self.ride_inc = (self.spec.grain as f32 * v / self.fs).min(0.45);
        // Riding faster than the string can follow, the bar skips from ridge
        // to ridge and the noise stops growing.
        // A hand goes lighter over a string that has nearly died.
        let ring = self.v2.sqrt();
        let press = (ring / (ring + 0.06)).sqrt();
        self.ride_amp = t.noise * press * self.spec.ridge as f32 * BAR_NOISE * (v / (v + 0.12));
    }

    /// How many samples can be worked out together before anything that
    /// leaves the bridge would be back, or reach the bar (a power of two).
    pub(super) fn stride(&self) -> usize {
        let shortest = self.d.min(self.d + TICK as f32 * self.dd) as usize;
        let free = self.half.min(shortest.saturating_sub(3)).clamp(1, TICK);
        1 << free.ilog2()
    }

    /// What the bar's end sends to the bridge during the next stretch of
    /// samples: its ride over the windings, and what comes back from the
    /// length of string behind it. `air` takes what the bar noise radiates
    /// directly.
    pub(super) fn bar_end(&mut self, air: &mut [f32]) {
        match air.len() {
            16 => self.bar_end_of::<16>(air.try_into().expect("16")),
            8 => self.bar_end_of::<8>(air.try_into().expect("8")),
            4 => self.bar_end_of::<4>(air.try_into().expect("4")),
            2 => self.bar_end_of::<2>(air.try_into().expect("2")),
            _ => self.bar_end_of::<1>(air.try_into().expect("1")),
        }
    }

    fn bar_end_of<const N: usize>(&mut self, air: &mut [f32; N]) {
        let riding = self.ride_amp > 0.0 && self.ride_inc > 0.0;
        let tc = leak(self.ghost);
        let ringing = tc > 0.0 && self.back_len > 0;
        if !riding && !ringing {
            return;
        }
        // The bar hums over the windings and lifts the string's end.
        let hum = if riding { self.ridges::<N>() } else { [0.0; N] };
        for i in 0..N {
            air[i] += hum[i];
        }
        // The length behind the bar. Opposite signs: what crosses is lost on
        // the other side, so the pair can trade energy but never make any.
        let mut past = [0.0f32; N];
        if ringing {
            let back_g = 0.90 + 0.085 * self.ghost;
            let k = self.bw & (self.back.len() - 1);
            let bar: [f32; N] = fetch(&self.buf[..self.mask + 1], self.w.wrapping_sub(self.half), |c| c[0]);
            if self.back_len >= N {
                let mut r: [f32; N] = fetch(&self.back, k.wrapping_sub(self.back_len), |c| *c);
                for r in &mut r {
                    self.back_lp += 0.55 * (*r - self.back_lp);
                    *r = self.back_lp;
                }
                let out: &mut [f32; N] = (&mut self.back[k..k + N]).try_into().expect("stretch");
                for i in 0..N {
                    out[i] = hum[i] * self.ghost + (back_g * r[i] + tc * bar[i]);
                    past[i] = tc * r[i];
                }
            } else {
                // Close to the nut that length is shorter than the stretch,
                // and what is written now comes back within it.
                for i in 0..N {
                    let r = self.back[(k + i).wrapping_sub(self.back_len) & (self.back.len() - 1)];
                    self.back_lp += 0.55 * (r - self.back_lp);
                    self.back[k + i] = hum[i] * self.ghost + (back_g * self.back_lp + tc * bar[i]);
                    past[i] = tc * self.back_lp;
                }
            }
            self.bw = k + N;
        }
        // Both leave for the bridge.
        let qmask = self.queue.len() - 1;
        let k = (self.qi + self.half) & qmask;
        let send = |q: &mut [f32; 2], i: usize| {
            q[0] = q[0] - hum[i] - past[i];
            q[1] -= 0.5 * hum[i];
        };
        if let Some(run) = self.queue.get_mut(k..k + N) {
            let run: &mut [[f32; 2]; N] = run.try_into().expect("stretch");
            for i in 0..N {
                send(&mut run[i], i);
            }
        } else {
            for i in 0..N {
                send(&mut self.queue[(k + i) & qmask], i);
            }
        }
    }

    /// Velocity of the string's end as the bar rides over the windings.
    fn ridges<const N: usize>(&mut self) -> [f32; N] {
        let (mut t, mut a, mut b) = ([0.0f32; N], [0.0f32; N], [0.0f32; N]);
        for i in 0..N {
            self.ridge_ph += self.ride_inc;
            if self.ridge_ph >= 1.0 {
                self.ridge_ph -= 1.0;
                self.ridge_a = self.ridge_b;
                self.ridge_b = self.rng.bi();
            }
            t[i] = self.ridge_ph;
            a[i] = self.ridge_a;
            b[i] = self.ridge_b;
        }
        // From crown to crown the bar drops into the groove: a cusp per
        // winding, no two quite alike. Plain steel only has its grain.
        let (cusp, grain, rest) = if self.spec.wound { (4.0, 0.7, 0.667) } else { (0.0, 1.0, 0.0) };
        let mut y = [0.0f32; N];
        for i in 0..N {
            let t = t[i];
            let r = a[i] + (b[i] - a[i]) * t * t * (3.0 - 2.0 * t);
            y[i] = self.ride_amp * (cusp * t * (1.0 - t) - rest + grain * r);
        }
        let mut v = [0.0f32; N];
        for i in 0..N {
            v[i] = (y[i] - if i == 0 { self.ride_y } else { y[i - 1] }) * self.fs;
        }
        self.ride_y = y[N - 1];
        v
    }

    /// After the loop has run a tick: what is left of a string stopped dead,
    /// and whether this one has died.
    pub(super) fn settle(&mut self, peak: f32, emf: &mut [f32], force: &mut [f32]) {
        let n = emf.len();
        if self.tail != [0.0; 2] {
            for i in 0..n {
                emf[i] += self.tail[0];
                force[i] += self.tail[1];
                self.tail[0] *= self.fade;
                self.tail[1] *= self.fade;
            }
            if self.tail[0].abs() < 1e-5 && self.tail[1].abs() < 1e-8 {
                self.tail = [0.0; 2];
            }
        }
        self.level = peak;
        if self.pick.is_none() && peak < 3e-9 {
            self.quiet += n as u32;
            if self.quiet as f32 > 0.08 * self.fs {
                self.clear();
            }
        } else {
            self.quiet = 0;
        }
    }

    /// Write a cell of the loop, and its copy past the end if it has one.
    #[inline(always)]
    pub(super) fn put(&mut self, at: usize, v: [f32; 2]) {
        let k = at & self.mask;
        self.buf[k] = v;
        if k < PAD {
            self.buf[k + self.mask + 1] = v;
        }
    }

    /// Velocity under a point `k` samples from the bridge.
    #[inline]
    fn at(&self, k: usize) -> [f32; 2] {
        let r = self.buf[self.w.wrapping_sub(k) & self.mask];
        let far = (self.period as usize).saturating_sub(k).max(1);
        let l = self.buf[self.w.wrapping_sub(far) & self.mask];
        [r[0] - l[0], r[1] - l[1]]
    }

    /// Send the same wave both ways from a point `k` samples from the bridge.
    #[inline]
    fn push(&mut self, k: usize, s: [f32; 2]) {
        let at = self.w.wrapping_sub(k);
        let c = self.buf[at & self.mask];
        self.put(at, [c[0] + s[0], c[1] + s[1]]);
        let qmask = self.queue.len() - 1;
        let q = &mut self.queue[(self.qi + k - 1) & qmask];
        q[0] -= s[0];
        q[1] -= s[1];
    }

    /// Something is touching the string between bar and bridge.
    #[inline(always)]
    pub(super) fn touched(&self) -> bool {
        self.pick.is_some() || self.palm_left > 0
    }

    /// One sample of whatever touches the string. `w` is the cell the loop
    /// has just written, `qi` the next one due at the bridge.
    pub(super) fn touch(&mut self, w: usize, qi: usize) {
        if !self.touched() {
            return;
        }
        (self.w, self.qi) = (w, qi);
        if self.pick.is_some() {
            self.pick_step();
        }
        if self.palm_left > 0 {
            self.palm_step();
        }
    }

    #[inline]
    fn pick_step(&mut self) {
        let Some(mut p) = self.pick else { return };
        let free = self.at(p.k);
        let dt = 1.0 / self.fs;
        let t = (p.age as f32 / p.pull as f32).min(1.0);
        // The hand accelerates into the string.
        let ease = t * t * (3.0 - 2.0 * t);
        let speed = 6.0 * t * (1.0 - t) / p.pull as f32;
        let hold = if p.age < p.pull { 1.0 } else { 1.0 - (p.age - p.pull) as f32 / p.release as f32 };
        p.rough += 0.22 * (p.scrape * p.s.pull * self.rng_pick.bi() - p.rough);
        let mut s = [0.0f32; 2];
        for a in 0..2 {
            let want = p.s.dir[a] * (p.s.pull * ease + p.rough);
            let want_v = p.s.dir[a] * p.s.pull * speed * self.fs;
            // Spring and damper between pick and string, solved together
            // with the string's own impedance.
            let f = p.kappa * self.fs * (want - p.y[a] - dt * free[a]) + p.rho * (want_v - free[a]);
            let u = f / (1.0 + p.rho + p.kappa) * hold;
            s[a] = u;
            p.y[a] += dt * (free[a] + u);
        }
        self.push(p.k, s);
        p.age += 1;
        p.left -= 1;
        self.pick = if p.left == 0 { None } else { Some(p) };
    }

    /// The heel of the hand on the middle of the string: a soft damper that
    /// lifts off at the end.
    #[inline]
    fn palm_step(&mut self) {
        let k = self.palm_k.max(3);
        let free = self.at(k);
        let t = self.palm_left as f32 / self.palm_len as f32;
        let beta = 0.88 * (3.0 * t).min(1.0);
        self.push(k, [-beta * free[0], -beta * free[1]]);
        self.palm_left -= 1;
    }

    /// Current pitch including the stretch, Hz (analysis).
    pub fn pitch(&self) -> f64 {
        self.f0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::strings::StringSpec;
    use crate::dsp::TICK;

    const FS: f64 = 96_000.0;

    pub(super) struct Rig {
        pub s: SteelString,
        idle: SteelString,
        pub t: Touch,
        pub emf: Vec<f32>,
        pub force: Vec<f32>,
        pub mid: Vec<f32>,
    }

    impl Rig {
        pub fn new(open: f64, f0: f64) -> Self {
            let mut s = SteelString::new(StringSpec::new(open, 0.5715, 440.0, 0.0, 0.0, FS), FS, 3);
            s.set_pickup(crate::dsp::pickup::HORSESHOE, 0.0445);
            let idle = SteelString::new(s.spec, FS, 4);
            Self { s, idle, t: Touch { f0, speed: 0.0, mute: 0.0, mute_t60: 0.1, ghost: 0.0, noise: 0.0, bar_loss: 0.0 }, emf: vec![], force: vec![], mid: vec![] }
        }
        pub fn run(&mut self, seconds: f64, mut each: impl FnMut(f64, &mut Touch)) {
            let ticks = (seconds * FS / TICK as f64) as usize;
            for k in 0..ticks {
                each(k as f64 * TICK as f64 / FS, &mut self.t);
                self.s.tick(&self.t);
                let (mut a, mut b, mut c) = ([0.0f32; TICK], [0.0f32; TICK], [0.0f32; TICK]);
                crate::dsp::pack::run::<2, 1>([&mut self.s, &mut self.idle], &mut Outs { emf: &mut a, force: &mut b, air: &mut c });
                self.emf.extend_from_slice(&a);
                self.force.extend_from_slice(&b);
                let k = (0.25 * self.s.period) as usize;
                self.mid.push(self.s.at(k)[0]);
            }
        }
    }

    pub(super) fn stroke(pull: f32) -> Stroke {
        Stroke { pull, at: 0.115, hard: 0.6, dir: [0.82, 0.57], chime: false }
    }

    #[test]
    #[ignore]
    fn probe_levels() {
        let mut r = Rig::new(64.0, 440.0);
        r.s.pluck(stroke(1.5e-3));
        r.run(0.05, |_, _| {});
        let m = |v: &[f32]| v.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        for (i, w) in r.emf.chunks(192).enumerate().take(12) {
            println!("{:5.1} ms emf {:9.1}/s force {:7.3} N mid {:7.3} m/s", i as f64 * 2.0, m(w), m(&r.force[i * 192..(i + 1) * 192]), m(&r.mid[i * 12..(i + 1) * 12]));
        }
        println!("period {} ap_a {} d {} tap {} apc {}", r.s.period, r.s.ap_a, r.s.d, r.s.tap_i, r.s.ap_c);
        let mut r = Rig::new(64.0, 440.0);
        r.s.pluck(stroke(1.5e-3));
        r.run(0.0055, |_, _| {});
        let w = r.s.w;
        println!("leaving wave, m/s:");
        for k in (1..440).rev().step_by(4) {
            print!("{:.2} ", r.s.buf[(w - k) & r.s.mask][0]);
        }
        println!();
    }

    /// Level of a partial in a stretch of signal, dB (Hann-windowed DFT bin,
    /// searched around `f`).
    fn level(x: &[f32], f: f64) -> f64 {
        let n = x.len() as f64;
        let mut best = 0.0f64;
        for i in -12..=12 {
            let w = std::f64::consts::TAU * f * (1.0 + f64::from(i) * 0.0008) / FS;
            let (mut c, mut s) = (0.0, 0.0);
            for (k, v) in x.iter().enumerate() {
                let h = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
                c += h * f64::from(*v) * (w * k as f64).cos();
                s += h * f64::from(*v) * (w * k as f64).sin();
            }
            best = best.max((c * c + s * s).sqrt() / n);
        }
        20.0 * best.log10()
    }

    /// The loop must lose what the damping formula says, nothing more.
    #[test]
    #[ignore]
    fn probe_decay() {
        for (open, f0) in [(61.0, 277.2), (61.0, 554.4), (61.0, 1035.0), (52.0, 329.6), (64.0, 1231.0)] {
            let mut r = Rig::new(open, f0);
            r.s.pluck(stroke(0.6e-3));
            r.run(1.6, |_, _| {});
            let sp = r.s.spec;
            for n in [1.0f64, 2.0, 3.0, 5.0] {
                let f = f0 * n;
                let l = |t: f64| level(&r.force[(t * FS) as usize..((t + 0.1) * FS) as usize], f);
                let got = (l(0.1) - l(1.1)) / 1.0;
                let mut want = sp.loss[0] + sp.end_loss * f0;
                for k in 0..3 {
                    let pi = std::f64::consts::PI;
                    let q = (pi * f / FS).tan() / (pi * SHELF_HZ[k] / FS).tan();
                    want += sp.loss[k + 1] * q * q / (1.0 + q * q);
                }
                println!("open {open} f0 {f0} partial {n}: loop {got:.1} dB/s, formula {:.1}", 8.686 * want);
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_stop() {
        let show = |v: &[f32]| v.chunks(24).map(|c| format!("{:.0}", c.iter().fold(0.0f32, |a, b| if b.abs() > a.abs() { *b } else { a }))).collect::<Vec<_>>().join(" ");
        let mut r = Rig::new(67.0, 466.16);
        r.s.pluck(stroke(1.5e-3));
        r.run(0.05, |_, _| {});
        r.t.f0 = 698.46;
        r.s.stop();
        r.s.pluck(stroke(1.5e-3));
        r.emf.clear();
        r.run(0.007, |_, _| {});
        println!("reused: {}", show(&r.emf));
        let mut r = Rig::new(67.0, 698.46);
        r.s.pluck(stroke(1.5e-3));
        r.run(0.007, |_, _| {});
        println!("fresh:  {}", show(&r.emf));
    }
}
