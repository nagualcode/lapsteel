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

use super::bar::Make;
use super::pickup::Sense;
use super::simd::F4;
use super::strings::{SHELF_HZ, StringSpec};
use super::{Recur, Rng, TICK, exp_neg};

/// All-pass sections for the string's stiffness.
pub(super) const AP: usize = 4;
/// Cells of the loop repeated past its end: a tick's worth of samples can be
/// read in one piece from anywhere, interpolator included.
const PAD: usize = 2 * TICK;
/// The all-pass match is exact at low frequency and falls short above; a
/// little excess centres the error over the range that is heard.
const STIFF_TRIM: f64 = 1.12;

/// Scale of the ridge noise against pure geometry: set so that a slide over
/// ringing strings sits as far under them as in the recording (−30 dB).
const BAR_NOISE: f32 = 0.8;

/// The string also rings lengthwise. Those waves pass under the bar, which
/// only rests on it, so their pitch belongs to the whole string and stays
/// where it is while the note slides. Q of the first three resonances, and
/// what each adds at its own pitch to the noise that drives it [MEASURED with
/// a microphone over scraped wound strings: lines 50–90 Hz wide near 1.6 and
/// 1.9 kHz, 4–9 dB above what surrounds them; that the pickup gets them in
/// the same measure is INFER].
const LONG_Q: f64 = 25.0;
const LONG: [f32; 3] = [1.5, 0.8, 0.5];

/// The bar coming down: speed (m/s) at full strength, and the seconds it
/// takes to touch and to come to rest [INFER].
const LAND_MPS: f32 = 0.11;
const LAND_S: [f64; 2] = [0.10e-3, 1.5e-3];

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
    /// What the bar is made of.
    pub make: Make,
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
    /// Where the string is under the pick, m: along the stroke, and across.
    y: [f32; 2],
    /// The pick comes from outside the string's swing: how far away it
    /// starts, m. Until it has caught the string it can only push it.
    gap: f32,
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
    per: Per,
    /// Lowest pitch the loop can hold, Hz.
    lowest: f64,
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
    /// It loses its top at every round.
    dull: Recur,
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
    make: Make,
    /// The contact of a soft bar: a one-pole low-pass, and its memory.
    soft: f32,
    soft_z: f32,
    /// Lengthwise resonances: y = b·x + a₁·y₁ − a₂·y₂.
    long_b: F4,
    long_a: [F4; 2],
    long_y: [F4; 2],
    /// The bar coming down: what is left of its speed, and of the moment it
    /// touches; and how both fade.
    land: [f32; 2],
    land_k: [f32; 2],
    rng: Rng,
    /// The pick has a chance of its own, so that turning the bar noise does
    /// not change the plucks.
    rng_pick: Rng,
    /// What was sounding when the string was stopped dead (flux rate, force):
    /// it fades instead of being cut.
    pub(super) last: [f32; 2],
    tail: [f32; 2],
    /// What is left of it after a sample.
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
    // From above the root the steps never overshoot, and each doubles the
    // number of right digits.
    let mut d = guess.max(1.0);
    for _ in 0..40 {
        let e = (d * (d * d - 1.0) - q) / (3.0 * d * d - 1.0);
        d -= e;
        if e.abs() < 1e-7 * d {
            break;
        }
    }
    d.max(1.0)
}

/// What the control rate needs of a string, with the divisions done.
#[derive(Clone, Copy, Default)]
struct Per {
    /// Share of the stretch that the sounding length itself takes up, and
    /// what turns mean v² into a rise of pitch.
    stretch: f64,
    /// q of the all-pass match, times f0.
    q: f64,
    /// Round trip behind the bar, samples, for an endless neck.
    behind: f64,
}

/// tan x for 0 ≤ x < 0.4 (a continued fraction, good to 1e-11).
fn tan_small(x: f64) -> f64 {
    let t = x * x;
    x * (945.0 - t * (105.0 - t)) / (945.0 - t * (420.0 - 15.0 * t))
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
            per: Per::default(),
            lowest: (fs / (n - 96) as f64).max(20.0),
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
            dull: Recur::new(0.45),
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
            make: Make::default(),
            soft: 0.0,
            soft_z: 0.0,
            long_b: F4::splat(0.0),
            long_a: [F4::splat(0.0); 2],
            long_y: [F4::splat(0.0); 2],
            land: [0.0; 2],
            land_k: LAND_S.map(|t| (-1.0 / (t * fs)).exp() as f32),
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
        s.restring(spec);
        s
    }

    /// Another string on the same peg (its age or the concert pitch changed);
    /// what is ringing goes on.
    pub fn restring(&mut self, spec: StringSpec) {
        let fs = f64::from(self.fs);
        let pi = std::f64::consts::PI;
        self.per = Per {
            // The tension evens out over the whole string: the length behind
            // the bar and some 10 cm between bridge and tuners give way too.
            stretch: 0.5 * spec.scale / (spec.scale + 0.10) * spec.ea_over_t / (spec.c * spec.c),
            q: STIFF_TRIM * 12.0 * spec.b_open / (spec.f_open * spec.f_open) * fs.powi(3) / (8.0 * pi * pi * AP as f64),
            behind: 2.0 * spec.scale / spec.c * fs,
        };
        // Lengthwise waves travel at √(EA/µ), ten times as fast.
        let f = spec.c * spec.ea_over_t.sqrt() / (2.0 * spec.scale);
        let (mut b, mut a1, mut a2) = ([0.0f32; 4], [0.0f32; 4], [0.0f32; 4]);
        for k in 0..LONG.len() {
            let w = 2.0 * pi * f * (k + 1) as f64 / fs;
            if w < 0.8 * pi {
                let r = (-0.5 * w / LONG_Q).exp();
                a1[k] = (2.0 * r * w.cos()) as f32;
                a2[k] = (r * r) as f32;
                // As loud at its own pitch as what drives it.
                b[k] = ((1.0 - r) * (1.0 - 2.0 * r * (2.0 * w).cos() + r * r).sqrt()) as f32 * LONG[k];
            }
        }
        self.long_b = F4::new(b);
        self.long_a = [F4::new(a1), F4::new(a2)];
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
        self.soft_z = 0.0;
        self.long_y = [F4::splat(0.0); 2];
        self.land = [0.0; 2];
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
            gap: -1.0,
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
        // Stretching a string raises its tension: Δf/f = ½ (EA/T) ε, with ε
        // half the mean squared slope, i.e. that of one of the two waves.
        let share = (self.spec.f_open / t.f0).min(1.0);
        let stretch = (self.per.stretch * share * f64::from(self.v2)).min(0.035);
        let f0 = (t.f0 * (1.0 + stretch)).clamp(self.lowest, 0.12 * f64::from(self.fs));
        self.ghost = t.ghost;
        if self.stale || (f0 - self.f0).abs() > 1e-7 * self.f0 {
            let first = self.f0 == 0.0;
            self.stale = false;
            self.f0 = f0;
            self.retune(first);
        }
        // No bar moves faster than half the speed of the wave.
        let way = self.d_to - self.d;
        self.dd = if way.abs() < 1e-4 { 0.0 } else { (way / n).clamp(-0.5, 0.5) };
        // Loss common to all partials.
        let leak = f64::from(leak(self.ghost));
        let trip = 1.0 / self.f0;
        let base = self.spec.loss[0] * trip + self.spec.end_loss + f64::from(t.bar_loss) + 0.5 * leak * leak;
        let palm = if t.mute > 0.0 { f64::from(t.mute) * 6.9 / f64::from(t.mute_t60) * trip } else { 0.0 };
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
            let reach = 0.46 * s.scale * s.f_open * trip;
            let at = f64::from(pk.s.at).min(reach);
            pk.k = ((at / s.c * f64::from(self.fs)) as usize).clamp(2, self.queue.len() - 8);
        }
    }

    /// Everything that follows from the pitch: how much of the round trip is
    /// left to the ring once stiffness and losses have taken their share.
    fn retune(&mut self, first: bool) {
        let trip = 1.0 / self.f0;
        let p = f64::from(self.fs) * trip;
        self.spread = cubic(self.per.q * trip, self.spread);
        let dc = self.spread;
        self.ap_a = ((1.0 - dc) / (1.0 + dc)) as f32;
        let half = tan_small(std::f64::consts::PI / p);
        // Phase of the filters at the fundamental. Angles add up when complex
        // numbers multiply, so one arctangent reads them all: twice
        // atan(D·half) for each of the all-passes …
        let (mut re, mut im) = (1.0, dc * half);
        for _ in 0..(2 * AP).ilog2() {
            (re, im) = (re * re - im * im, 2.0 * re * im);
        }
        // … and atan(r) − atan(h·r) for each of the shelves.
        for k in 0..3 {
            let hf = exp_neg(self.spec.loss[k + 1] * trip);
            let kk = self.sh_k[k];
            let per = 1.0 / (kk + 1.0);
            self.sh_b0[k] = ((kk + hf) * per) as f32;
            self.sh_b1[k] = ((kk - hf) * per) as f32;
            let r = half / kk;
            let (x, y) = (1.0 + hf * r * r, (1.0 - hf) * r);
            (re, im) = (re * x - im * y, re * y + im * x);
        }
        let angle = im.atan2(re);
        let angle = if angle < 0.0 { angle + std::f64::consts::TAU } else { angle };
        let lag = angle * p / std::f64::consts::TAU;
        self.period = p as f32;
        self.d_to = ((p - lag) as f32).clamp(4.0, (self.mask + 1 - 8) as f32);
        if first {
            self.d = self.d_to;
        }
        self.half = ((0.5 * self.period) as usize).clamp(3, self.queue.len() - 2);
        let behind = self.per.behind * (1.0 - self.spec.f_open * trip);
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
        if self.make != t.make {
            self.make = t.make;
            let hz = t.make.soft_hz;
            self.soft = if hz > 0.0 { (-std::f32::consts::TAU * hz / self.fs).exp() } else { 0.0 };
        }
        self.ride_amp = t.noise * press * self.spec.ridge as f32 * BAR_NOISE * (v / (v + 0.12));
    }

    /// The bar comes down on the string, `strength` 0..1.
    pub fn land(&mut self, strength: f32) {
        let v = LAND_MPS * strength * self.make.land;
        self.land = [v, v];
        self.active = true;
        self.clean = false;
        self.quiet = 0;
    }

    /// So short that what leaves the bridge would be back, or at the bar,
    /// before a tick is over.
    pub(super) fn is_short(&self) -> bool {
        self.half < TICK || self.d.min(self.d + TICK as f32 * self.dd) < (TICK + 4) as f32
    }

    /// Anything going on at the bar's end: the bar riding over the windings,
    /// coming down, or the string still ringing lengthwise from it; and the
    /// length of string behind it.
    #[inline(always)]
    fn at_bar(&self) -> (bool, f32) {
        let riding = self.ride_amp > 0.0 && self.ride_inc > 0.0;
        (riding || self.land[0] != 0.0 || self.rings_on(), if self.back_len > 0 { leak(self.ghost) } else { 0.0 })
    }

    /// The lengthwise resonances have something left (m/s).
    #[inline(always)]
    fn rings_on(&self) -> bool {
        self.long_y[0].array().iter().any(|y| y.abs() > 1e-7)
    }

    /// What the bar does to the string's end, one sample of it, passed
    /// through the contact and joined by what it sets off lengthwise.
    #[inline(always)]
    fn contact(&mut self, ride: f32) -> f32 {
        let mut x = ride;
        if self.land[0] != 0.0 {
            // It touches in a tenth of a millisecond and has stopped after a
            // few.
            x += self.land[0] - self.land[1];
            self.land = [self.land[0] * self.land_k[1], self.land[1] * self.land_k[0]];
            if self.land[0] < 1e-7 {
                self.land = [0.0; 2];
            }
        }
        self.soft_z = x + self.soft * (self.soft_z - x);
        let x = self.soft_z;
        let y = self.long_b * F4::splat(x) + self.long_a[0] * self.long_y[0] - self.long_a[1] * self.long_y[1];
        self.long_y = [y, self.long_y[0]];
        let y = y.array();
        x + y[0] + y[1] + y[2]
    }

    /// Height of the ridge under the bar at `t` ∈ [0, 1) of the way from one
    /// crown to the next. Over windings the bar drops into the groove, a
    /// cusp for each, no two quite alike; plain steel only has its grain.
    #[inline(always)]
    fn ridge(&self, t: F4) -> F4 {
        let k = F4::splat;
        let m = &self.make;
        let (cusp, grain, rest) = if self.spec.wound { (4.0 * m.ride, 0.7 * m.grain, 0.667 * m.ride) } else { (0.0, m.grain, 0.0) };
        let r = k(self.ridge_a) + k(self.ridge_b - self.ridge_a) * t * t * (k(3.0) - k(2.0) * t);
        k(self.ride_amp) * (k(cusp) * t * (k(1.0) - t) - k(rest) + k(grain) * r)
    }

    fn next_ridge(&mut self) {
        self.ridge_ph -= 1.0;
        self.ridge_a = self.ridge_b;
        self.ridge_b = self.rng.bi();
    }

    /// What the bar's end sends to the bridge during the next tick: its ride
    /// over the windings, and what comes back from the length of string
    /// behind it. `air` takes what the bar noise radiates directly.
    pub(super) fn bar_end(&mut self, air: &mut [f32; TICK]) {
        let (riding, tc) = self.at_bar();
        if !riding && tc == 0.0 {
            return;
        }
        if tc > 0.0 && self.back_len < TICK || self.ridge_ph + TICK as f32 * self.ride_inc >= 1.0 {
            // Close to the nut what is sent behind the bar comes back within
            // the tick; and the bar may be about to cross a crown.
            let (w, qi) = (self.w, self.qi);
            for a in air {
                self.bar_end_one(a);
                self.w = (self.w + 1) & self.mask;
                self.qi = (self.qi + 1) & (self.queue.len() - 1);
            }
            (self.w, self.qi) = (w, qi);
            return;
        }
        let k = F4::splat;
        let mut hum = [k(0.0); TICK / 4];
        if riding {
            // The bar hums over the windings and lifts the string's end.
            let step = F4::new([1.0, 2.0, 3.0, 4.0]) * k(self.ride_inc);
            let mut before = k(self.ride_y);
            for (j, hum) in hum.iter_mut().enumerate() {
                let y = self.ridge(k(self.ridge_ph + 4.0 * j as f32 * self.ride_inc) + step);
                *hum = (y - y.after(before)) * k(self.fs);
                before = y;
                *hum = F4::new(hum.array().map(|x| self.contact(x)));
            }
            self.ride_y = before.array()[3];
            self.ridge_ph += TICK as f32 * self.ride_inc;
            for (air, hum) in air.chunks_exact_mut(4).zip(hum) {
                air.copy_from_slice(&(F4::of(air) + hum).array());
            }
        }
        // The length behind the bar. Opposite signs: what crosses is lost on
        // the other side, so the pair can trade energy but never make any.
        let mut past = [k(0.0); TICK / 4];
        if tc > 0.0 {
            let back_g = k(0.90 + 0.085 * self.ghost);
            let mask = self.back.len() - 1;
            let at = self.bw & mask;
            let from = self.w.wrapping_sub(self.half) & self.mask;
            let far = self.bw.wrapping_sub(self.back_len) & mask;
            for j in 0..TICK / 4 {
                let r = F4::new([0, 1, 2, 3].map(|i| self.back[(far + 4 * j + i) & mask]));
                let r = self.dull.four(&mut self.back_lp, k(0.55) * r);
                let c = &self.buf[from + 4 * j..from + 4 * j + 4];
                let bar = F4::pairs(&c[0], &c[1]).firsts(F4::pairs(&c[2], &c[3]));
                let new = hum[j] * k(self.ghost) + (back_g * r + k(tc) * bar);
                self.back[at + 4 * j..at + 4 * j + 4].copy_from_slice(&new.array());
                past[j] = k(tc) * r;
            }
            self.bw = at + TICK;
        }
        // Both leave for the bridge.
        let mut out = [[0.0f32; 2]; TICK];
        for (out, (hum, past)) in out.chunks_exact_mut(4).zip(hum.into_iter().zip(past)) {
            let (lo, hi) = (hum + past).woven(k(0.5) * hum);
            let ([a, b], [c, d]) = (lo.into_pairs(), hi.into_pairs());
            out.copy_from_slice(&[a, b, c, d]);
        }
        let qmask = self.queue.len() - 1;
        let at = (self.qi + self.half) & qmask;
        let first = TICK.min(self.queue.len() - at);
        let (one, two) = out.split_at(first);
        for (q, v) in self.queue[at..].iter_mut().zip(one) {
            *q = [q[0] - v[0], q[1] - v[1]];
        }
        for (q, v) in self.queue.iter_mut().zip(two) {
            *q = [q[0] - v[0], q[1] - v[1]];
        }
    }

    /// The same for a single sample.
    pub(super) fn bar_end_one(&mut self, air: &mut f32) {
        let (riding, tc) = self.at_bar();
        let mut hum = 0.0;
        if riding {
            self.ridge_ph += self.ride_inc;
            if self.ridge_ph >= 1.0 {
                self.next_ridge();
            }
            let y = self.ridge(F4::splat(self.ridge_ph)).array()[0];
            hum = self.contact((y - self.ride_y) * self.fs);
            self.ride_y = y;
            *air += hum;
        }
        let mut past = 0.0;
        if tc > 0.0 {
            let mask = self.back.len() - 1;
            let bar = self.buf[self.w.wrapping_sub(self.half) & self.mask][0];
            self.back_lp = 0.45 * self.back_lp + 0.55 * self.back[self.bw.wrapping_sub(self.back_len) & mask];
            self.back[self.bw & mask] = hum * self.ghost + ((0.90 + 0.085 * self.ghost) * self.back_lp + tc * bar);
            past = tc * self.back_lp;
            self.bw = (self.bw + 1) & mask;
        }
        let qmask = self.queue.len() - 1;
        let q = &mut self.queue[(self.qi + self.half) & qmask];
        q[0] -= hum + past;
        q[1] -= 0.5 * hum;
    }

    /// Write the next `N` cells of the loop, and their copies past the end.
    #[inline(always)]
    pub(super) fn leave<const N: usize>(&mut self, v: &[[f32; 2]; N]) {
        let k = self.w & self.mask;
        self.buf[k..k + N].copy_from_slice(v);
        if k < PAD {
            let k = k + self.mask + 1;
            self.buf[k..k + N].copy_from_slice(v);
        }
    }

    /// `N` samples have gone by.
    #[inline(always)]
    pub(super) fn advance<const N: usize>(&mut self) {
        self.queue[self.qi..self.qi + N].fill([0.0; 2]);
        self.qi = (self.qi + N) & (self.queue.len() - 1);
        self.w = (self.w + N) & self.mask;
    }

    /// After the loop has run a tick: has this string died?
    pub(super) fn settle(&mut self, peak: f32) {
        self.level = peak;
        if self.pick.is_none() && peak < 3e-9 {
            self.quiet += TICK as u32;
            if self.quiet as f32 > 0.08 * self.fs {
                self.clear();
            }
        } else {
            self.quiet = 0;
        }
    }

    /// What is left of a string that was stopped dead, whether it has been
    /// picked again or not. Returns whether there was anything.
    pub fn fade(&mut self, emf: &mut [f32; TICK], force: &mut [f32; TICK]) -> bool {
        if self.tail == [0.0; 2] {
            return false;
        }
        for (emf, force) in emf.iter_mut().zip(force) {
            *emf += self.tail[0];
            *force += self.tail[1];
            self.tail[0] *= self.fade;
            self.tail[1] *= self.fade;
        }
        if self.tail[0].abs() < 1e-5 && self.tail[1].abs() < 1e-8 {
            self.tail = [0.0; 2];
        }
        true
    }

    /// Velocity under a point `k` samples from the bridge (`w` is the cell
    /// to be written next).
    #[inline]
    fn at(&self, k: usize) -> [f32; 2] {
        let r = self.buf[self.w.wrapping_sub(k + 1) & self.mask];
        let far = (self.period as usize).saturating_sub(k).max(1);
        let l = self.buf[self.w.wrapping_sub(far + 1) & self.mask];
        [r[0] - l[0], r[1] - l[1]]
    }

    /// Send the same wave both ways from a point `k` samples from the bridge.
    #[inline]
    fn push(&mut self, k: usize, s: [f32; 2]) {
        let at = self.w.wrapping_sub(k + 1) & self.mask;
        let c = self.buf[at];
        let c = [c[0] + s[0], c[1] + s[1]];
        self.buf[at] = c;
        if at < PAD {
            self.buf[at + self.mask + 1] = c;
        }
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

    /// One sample of whatever touches the string, once the loop has moved
    /// on by one.
    pub(super) fn touch(&mut self) {
        if self.pick.is_some() {
            self.pick_step();
        }
        if self.palm_left > 0 {
            self.palm_step();
        }
    }

    /// Where the string is, `k` samples from the bridge, m: the slopes of
    /// both waves, added up from there.
    fn bent(&self, k: usize) -> [f32; 2] {
        let whole = (self.period as usize).max(2);
        let mut y = [0.0f32; 2];
        for j in 0..k.min(whole / 2) {
            let r = self.buf[self.w.wrapping_sub(j + 1) & self.mask];
            let l = self.buf[self.w.wrapping_sub(whole - j + 1) & self.mask];
            y = [y[0] - r[0] - l[0], y[1] - r[1] - l[1]];
        }
        y.map(|y| y / self.fs)
    }

    #[inline]
    fn pick_step(&mut self) {
        let Some(mut p) = self.pick else { return };
        let [c, s] = p.s.dir;
        // Along the stroke, and across it.
        let turn = |v: [f32; 2]| [c * v[0] + s * v[1], c * v[1] - s * v[0]];
        if p.gap < 0.0 {
            // The pick comes from outside the swing of the string: a string
            // that still rings is met on its way, knocks against the pick
            // and is thrown back, until it is caught.
            p.y = turn(self.bent(p.k));
            let omega = std::f32::consts::TAU * self.fs / self.period;
            let bow = (std::f32::consts::TAU * p.k as f32 / self.period).min(std::f32::consts::FRAC_PI_2).sin();
            p.gap = (2.0 * (2.0 * self.v2).sqrt() * bow / omega).min(2.0 * p.s.pull);
        }
        let free = turn(self.at(p.k));
        let dt = 1.0 / self.fs;
        let t = (p.age as f32 / p.pull as f32).min(1.0);
        // The hand accelerates into the string.
        let way = p.s.pull + p.gap;
        let ease = t * t * (3.0 - 2.0 * t);
        let speed = 6.0 * t * (1.0 - t) / p.pull as f32;
        let hold = if p.age < p.pull { 1.0 } else { 1.0 - (p.age - p.pull) as f32 / p.release as f32 };
        p.rough += 0.22 * (p.scrape * p.s.pull * self.rng_pick.bi() - p.rough);
        let (want, want_v) = (way * ease - p.gap + p.rough, way * speed * self.fs);
        // Spring and damper between pick and string, solved together with
        // the string's own impedance. The pick pushes, it does not pull.
        let f = p.kappa * self.fs * (want - p.y[0] - dt * free[0]) + p.rho * (want_v - free[0]);
        let on = f > 0.0 && want > p.y[0];
        let across = p.kappa * self.fs * (-p.y[1] - dt * free[1]) - p.rho * free[1];
        let per = hold / (1.0 + p.rho + p.kappa);
        let u = if on { [f * per, across * per] } else { [0.0; 2] };
        for a in 0..2 {
            p.y[a] += dt * (free[a] + u[a]);
        }
        self.push(p.k, [c * u[0] - s * u[1], s * u[0] + c * u[1]]);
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
    use crate::dsp::TICK;
    use crate::dsp::bar::Steel;
    use crate::dsp::strings::StringSpec;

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
            Self { s, idle, t: Touch { f0, speed: 0.0, mute: 0.0, mute_t60: 0.1, ghost: 0.0, noise: 0.0, bar_loss: 0.0, make: Make::default() }, emf: vec![], force: vec![], mid: vec![] }
        }
        pub fn run(&mut self, seconds: f64, mut each: impl FnMut(f64, &mut Touch)) {
            let ticks = (seconds * FS / TICK as f64) as usize;
            for k in 0..ticks {
                each(k as f64 * TICK as f64 / FS, &mut self.t);
                self.s.tick(&self.t);
                let (mut a, mut b, mut c) = ([0.0f32; TICK], [0.0f32; TICK], [0.0f32; TICK]);
                crate::dsp::pack::run::<2, 1>([&mut self.s, &mut self.idle], &mut Outs { emf: &mut a, force: &mut b, air: &mut c });
                self.s.fade(&mut a, &mut b);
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

    /// Mean power per hertz between two frequencies.
    fn band(x: &[f32], from: f64, to: f64) -> f64 {
        const N: usize = 8192;
        let bin = FS / N as f64;
        let (lo, hi) = ((from / bin).ceil() as usize, (to / bin) as usize);
        let window: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos()).collect();
        // A long band needs only some of its lines.
        let step = ((hi - lo) / 60).max(1);
        let (mut sum, mut n) = (0.0, 0.0);
        for x in x.chunks_exact(N.min(x.len())) {
            for k in (lo..=hi).step_by(step) {
                let turn = std::f64::consts::TAU * k as f64 / N as f64;
                let (mut re, mut im) = (0.0, 0.0);
                for (i, x) in x.iter().enumerate() {
                    let (s, c) = (turn * i as f64).sin_cos();
                    let v = f64::from(*x) * window[i];
                    re += v * c;
                    im += v * s;
                }
                sum += re * re + im * im;
                n += 1.0;
            }
        }
        sum / n
    }
    fn db(a: f64, b: f64) -> f64 {
        10.0 * (a / b).log10()
    }

    /// What the bar's ride over the windings adds to a string that rings:
    /// the same pluck with and without, one taken from the other. The bar
    /// speeds up on the way, so that the windings sing no note of their own.
    fn scraped(make: Make, f0: f64) -> Vec<f32> {
        let [with, without] = [1.0, 0.0].map(|noise| {
            let mut r = Rig::new(48.0, f0);
            r.t.make = make;
            r.t.noise = noise;
            r.s.pluck(stroke(1.0e-3));
            r.run(1.5, |t, touch| {
                touch.f0 = f0 * (1.0 + 0.02 * t);
                touch.speed = 0.15 * (0.35 + 1.3 * t) as f32;
            });
            r.emf.split_off(24_000)
        });
        with.iter().zip(without).map(|(a, b)| a - b).collect()
    }

    /// Wherever the bar is, the scrape has a line whose pitch belongs to the
    /// whole string.
    #[test]
    fn one_line_in_the_scrape_does_not_slide() {
        let sp = Rig::new(48.0, 150.0).s.spec;
        let f = sp.c * sp.ea_over_t.sqrt() / (2.0 * sp.scale);
        assert!((1500.0..2600.0).contains(&f), "{f}");
        // Bars here and there, so that the notes' own partials even out.
        let (mut on, mut near) = (0.0, 0.0);
        for f0 in [150.0, 163.0, 177.0, 194.0, 211.0, 230.0] {
            let x = scraped(Make::default(), f0);
            on += band(&x, f - 30.0, f + 30.0);
            near += 0.5 * (band(&x, f - 260.0, f - 80.0) + band(&x, f + 80.0, f + 260.0));
        }
        println!("line at {f:.0} Hz, {:.1} dB above what is beside it", db(on, near));
        assert!((4.0..14.0).contains(&db(on, near)));
    }

    /// Glass against chrome: 3 dB less, and more than that above 2 kHz.
    #[test]
    fn glass_is_softer_than_steel() {
        let level = |m: Steel| {
            let x = scraped(m.make(), 200.0);
            (band(&x, 400.0, 1500.0), band(&x, 2000.0, 7000.0))
        };
        let (chrome, glass, brass) = (level(Steel::Chrome), level(Steel::Glass), level(Steel::Brass));
        let (low, high) = (db(glass.0, chrome.0), db(glass.1, chrome.1));
        println!("glass {low:.1} dB around 800 Hz, {high:.1} dB above 2 kHz; brass {:+.1}, {:+.1} dB", db(brass.0, chrome.0), db(brass.1, chrome.1));
        assert!((-5.5..-2.0).contains(&low) && (-8.0..-4.5).contains(&high) && high < low);
        assert!((0.3..3.0).contains(&db(brass.0, chrome.0)));
    }

    /// A pick that comes back to a string still ringing knocks against it
    /// before it has caught it; the first note is as it always was.
    #[test]
    fn a_ringing_string_rattles_on_the_pick() {
        let mut r = Rig::new(48.0, 180.0);
        r.s.pluck(stroke(1.5e-3));
        let pull = r.s.pick.as_ref().map_or(0, |p| p.pull as usize);
        r.run(0.4, |_, _| {});
        let from = r.emf.len();
        r.s.pluck(stroke(1.5e-3));
        r.run(0.1, |_, _| {});
        // Above 2.5 kHz, worked out over the whole of it so that nothing
        // starts with a step.
        let mut f = [crate::dsp::Biquad::new(crate::dsp::Bq::Hp, 2500.0, 0.54, FS), crate::dsp::Biquad::new(crate::dsp::Bq::Hp, 2500.0, 1.31, FS)];
        let y: Vec<f64> = r.emf.iter().map(|x| f.iter_mut().fold(f64::from(*x), |x, f| f.run(x)).powi(2)).collect();
        let mean = |a: usize| y[a..a + pull].iter().sum::<f64>() / pull as f64;
        let (first, before, again) = (mean(0), mean(from - pull), mean(from));
        println!("above 2.5 kHz while the pick takes hold: {:.1} dB more on a ringing string", db(again, first));
        assert!(db(again, first) > 6.0 && again > before);
    }

    /// The bar coming down is a small knock under the notes.
    #[test]
    fn the_bar_lands_softly() {
        let peak = |r: &Rig| r.emf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let mut a = Rig::new(48.0, 180.0);
        a.s.land(0.8);
        a.run(0.5, |_, _| {});
        let mut b = Rig::new(48.0, 180.0);
        b.s.pluck(stroke(1.5e-3));
        b.run(0.5, |_, _| {});
        let under = 20.0 * (peak(&a) / peak(&b)).log10();
        println!("landing {under:.1} dB against a pluck");
        assert!((-45.0..-15.0).contains(&under));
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
