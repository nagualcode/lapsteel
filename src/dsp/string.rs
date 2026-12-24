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

use super::Rng;
use super::pickup::Sense;
use super::strings::{SHELF_HZ, StringSpec};

const N: usize = 4096;
const MASK: usize = N - 1;
const QN: usize = 2048;
const QMASK: usize = QN - 1;
/// All-pass sections for the string's stiffness.
const AP: usize = 4;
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
struct Pick {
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
    fs: f32,
    buf: Box<[[f32; 2]; N]>,
    w: usize,
    queue: Box<[[f32; 2]; QN]>,
    qi: usize,
    /// Round trip in the buffer (samples) and its ramp per sample.
    d: f32,
    dd: f32,
    d_to: f32,
    /// Whole period, samples.
    period: f32,
    f0: f64,
    /// The string changed: work the loop out again.
    stale: bool,
    ap_a: f32,
    ap: [[f32; 2]; AP],
    sh_b0: [f32; 3],
    sh_b1: [f32; 3],
    sh_a1: [f32; 3],
    sh: [[f32; 2]; 3],
    sh_k: [f64; 3],
    g: [f32; 2],
    dg: [f32; 2],
    // Palm: a one-pole low-pass faded in, on top of the loss.
    mute_p: f32,
    mute_z: [f32; 2],
    // Pickup: a fixed comb (twice the way to the bridge) and the aperture.
    tap_i: usize,
    tap_h: [f32; 4],
    ap_c: f32,
    ap_z: [[f32; 2]; 2],
    /// Displacement over the pickup, m.
    disp: [f32; 2],
    leak: f32,
    flux0: f32,
    sense: Sense,
    pick: Option<Pick>,
    // Chime: a damper in the middle of the string.
    palm_left: u32,
    palm_len: u32,
    palm_k: usize,
    // Tension rise from the stretch of a hard pluck: mean v² of the wave.
    v2: f32,
    // Behind the bar.
    back: Box<[f32; 2048]>,
    bw: usize,
    back_lp: f32,
    ghost: f32,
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
    last: [f32; 2],
    tail: [f32; 2],
    fade: f32,
    /// Peak displacement seen by the pickup during the last tick, m.
    pub level: f32,
    pub active: bool,
    quiet: u32,
}

/// Where the sound comes out.
pub struct Outs<'a> {
    /// Sum of the strings' relative flux changes (derivative taken: V before
    /// scaling).
    pub emf: &'a mut [f32],
    /// Force on the bridge, N.
    pub force: &'a mut [f32],
    /// Bar noise for the air (acoustic body only).
    pub air: &'a mut [f32],
}

/// Sixth-order Lagrange weights for a delay `f` ∈ [0, 1) past the third tap.
#[inline]
fn lagrange6(f: f32) -> [f32; 6] {
    let (a, b, c, d, e, g) = (f + 2.0, f + 1.0, f, f - 1.0, f - 2.0, f - 3.0);
    let ab = a * b;
    let cd = c * d;
    let eg = e * g;
    [
        -b * cd * eg * (1.0 / 120.0),
        a * cd * eg * (1.0 / 24.0),
        -ab * d * eg * (1.0 / 12.0),
        ab * c * eg * (1.0 / 12.0),
        -ab * cd * g * (1.0 / 24.0),
        ab * cd * e * (1.0 / 120.0),
    ]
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

/// Real root ≥ 1 of D³ − D = q.
fn cubic(q: f64) -> f64 {
    let k = 1.5 * 3f64.sqrt() * q;
    let s = 2.0 / 3f64.sqrt();
    if k >= 1.0 { s * (k.acosh() / 3.0).cosh() } else { s * (k.acos() / 3.0).cos() }
}

impl SteelString {
    pub fn new(spec: StringSpec, fs: f64, seed: u32) -> Self {
        let mut s = Self {
            spec,
            fs: fs as f32,
            buf: vec![[0.0; 2]; N].into_boxed_slice().try_into().expect("size"),
            w: 0,
            queue: vec![[0.0; 2]; QN].into_boxed_slice().try_into().expect("size"),
            qi: 0,
            d: 200.0,
            dd: 0.0,
            d_to: 200.0,
            period: 218.0,
            f0: 0.0,
            stale: true,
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
            back: vec![0.0; 2048].into_boxed_slice().try_into().expect("size"),
            bw: 0,
            back_lp: 0.0,
            ghost: 0.0,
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
        self.buf.fill([0.0; 2]);
        self.queue.fill([0.0; 2]);
        self.back.fill(0.0);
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
        self.quiet = 0;
    }

    /// Control-rate update; `n` samples until the next one.
    pub fn tick(&mut self, t: &Touch, n: usize) {
        let fs = f64::from(self.fs);
        let s = self.spec;
        // Stretching a string raises its tension: Δf/f = ½ (EA/T) ε, with ε
        // half the mean squared slope, i.e. that of one of the two waves.
        // The tension evens out over the whole string: the length behind
        // the bar and some 10 cm between bridge and tuners give way too.
        let slope = f64::from(self.v2) / (s.c * s.c);
        let share = s.scale / (s.scale + 0.10) * (s.f_open / t.f0).min(1.0);
        let stretch = (0.5 * share * s.ea_over_t * slope).min(0.035);
        let f0 = (t.f0 * (1.0 + stretch)).clamp((fs / 4000.0).max(20.0), 0.12 * fs);
        self.ghost = t.ghost;
        if self.stale || self.f0 == 0.0 || (f0 / self.f0 - 1.0).abs() > 1e-7 {
            let first = self.f0 == 0.0;
            self.stale = false;
            self.f0 = f0;
            let p = fs / f0;
            let w0 = std::f64::consts::TAU / p;
            let b = s.b_open * (f0 / s.f_open).powi(2);
            let q = STIFF_TRIM * 12.0 * b * p.powi(3) / (8.0 * std::f64::consts::PI.powi(2) * AP as f64);
            let dc = cubic(q).max(1.0);
            self.ap_a = ((1.0 - dc) / (1.0 + dc)) as f32;
            let half = (0.5 * w0).tan();
            let mut lag = AP as f64 * 2.0 * (dc * half).atan() / w0;
            for k in 0..3 {
                let hf = (-s.loss[k + 1] / f0).exp();
                let kk = self.sh_k[k];
                self.sh_b0[k] = ((kk + hf) / (kk + 1.0)) as f32;
                self.sh_b1[k] = ((kk - hf) / (kk + 1.0)) as f32;
                let r = half / kk;
                lag += (r.atan() - (hf * r).atan()) / w0;
            }
            self.period = p as f32;
            self.d_to = ((p - lag) as f32).clamp(4.0, (N - 8) as f32);
            if first {
                self.d = self.d_to;
            }
        }
        // No bar moves faster than half the speed of the wave.
        let way = self.d_to - self.d;
        self.dd = if way.abs() < 1e-4 { 0.0 } else { (way / n as f32).clamp(-0.5, 0.5) };
        // Loss common to all partials.
        let base = s.loss[0] / self.f0 + s.end_loss + f64::from(t.bar_loss) + 0.5 * f64::from(leak(self.ghost)).powi(2);
        let palm = if t.mute > 0.0 { f64::from(t.mute) * 6.9 / (f64::from(t.mute_t60) * self.f0) } else { 0.0 };
        let g = [(-(base + palm)).exp() as f32, (-(1.9 * base + palm)).exp() as f32];
        self.dg = [(g[0] - self.g[0]) / n as f32, (g[1] - self.g[1]) / n as f32];
        // Skin on the string also eats the top.
        self.mute_p = 0.45 * t.mute;
        // The bar's ride over the windings.
        self.ride(t);
        if self.palm_left > 0 {
            self.palm_k = ((0.25 * self.period) as usize).clamp(3, QN - 8);
        }
        if let Some(pk) = &mut self.pick {
            let reach = 0.46 * s.scale * s.f_open / self.f0;
            let at = f64::from(pk.s.at).min(reach);
            pk.k = ((at / s.c * fs) as usize).clamp(2, QN - 8);
        }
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

    /// Run `n` samples, adding into `o`.
    pub fn run(&mut self, n: usize, o: &mut Outs) {
        let detune = 0.9e-4 * self.period;
        let ghost = self.ghost;
        let tc = leak(ghost);
        let half = ((0.5 * self.period) as usize).clamp(3, QN - 2);
        let back_len = {
            let l = self.spec.scale * (1.0 - self.spec.f_open / self.f0);
            let p = 2.0 * l / self.spec.c * f64::from(self.fs);
            if p > 6.0 { (p as usize).min(2040) } else { 0 }
        };
        let back_g = 0.90 + 0.085 * ghost;
        let k_v2 = (1.2 / self.period).min(0.2);
        // Doppler gain of the moving end.
        let doppler = 1.0 - self.dd;
        let moving = self.dd != 0.0;
        let mut ip = self.d as usize;
        let mut hv = lagrange6(self.d - ip as f32);
        let mut hh = lagrange6(self.d - ip as f32 + detune);
        let z0 = self.spec.z as f32;
        let dt = 1.0 / self.fs;
        let mut peak = 0.0f32;
        let a = self.ap_a;
        let muted = self.mute_p > 0.0;
        for i in 0..n {
            if moving {
                self.d += self.dd;
                ip = self.d as usize;
                let f = self.d - ip as f32;
                hv = lagrange6(f);
                hh = lagrange6(f + detune);
            }
            // Out to the bar and back.
            let base = self.w.wrapping_sub(ip).wrapping_add(2);
            let mut x = [0.0f32; 2];
            for k in 0..6 {
                let c = &self.buf[base.wrapping_sub(k) & MASK];
                x[0] += hv[k] * c[0];
                x[1] += hh[k] * c[1];
            }
            x[0] *= doppler;
            x[1] *= doppler;
            // Stiffness.
            for z in &mut self.ap {
                for p in 0..2 {
                    let y = a * x[p] + z[p];
                    z[p] = x[p] - a * y;
                    x[p] = y;
                }
            }
            // The bar hums over the windings and lifts the string's end.
            if self.ride_amp > 0.0 && self.ride_inc > 0.0 {
                let y = self.ridge();
                let b = (y - self.ride_y) * self.fs;
                self.ride_y = y;
                let q = &mut self.queue[(self.qi + half) & QMASK];
                q[0] -= b;
                q[1] -= 0.5 * b;
                o.air[i] += b;
                if back_len > 0 {
                    self.back[self.bw & 2047] += b * ghost;
                }
            }
            // The length behind the bar.
            if tc > 0.0 && back_len > 0 {
                let r = self.back[self.bw.wrapping_sub(back_len) & 2047];
                self.back_lp += 0.55 * (r - self.back_lp);
                let at_bar = self.buf[self.w.wrapping_sub(half) & MASK][0];
                self.back[(self.bw + 1) & 2047] = 0.0;
                // Opposite signs: what crosses is lost on the other side, so
                // the pair can trade energy but never make any.
                self.back[self.bw & 2047] += back_g * self.back_lp + tc * at_bar;
                self.queue[(self.qi + half) & QMASK][0] -= tc * self.back_lp;
                self.bw = self.bw.wrapping_add(1);
            }
            // Waves sent to the bridge by the pick, the palm and the bar.
            let q = std::mem::replace(&mut self.queue[self.qi & QMASK], [0.0; 2]);
            x[0] += q[0];
            x[1] += q[1];
            self.qi = self.qi.wrapping_add(1);
            let arr = x;
            // Losses.
            for k in 0..3 {
                let (b0, b1, a1) = (self.sh_b0[k], self.sh_b1[k], self.sh_a1[k]);
                let z = &mut self.sh[k];
                for p in 0..2 {
                    let y = b0 * x[p] + z[p];
                    z[p] = b1 * x[p] - a1 * y;
                    x[p] = y;
                }
            }
            if muted {
                for p in 0..2 {
                    self.mute_z[p] = x[p] + self.mute_p * (self.mute_z[p] - x[p]);
                    x[p] = self.mute_z[p];
                }
            } else {
                self.mute_z = x;
            }
            self.g[0] += self.dg[0];
            self.g[1] += self.dg[1];
            x[0] *= self.g[0];
            x[1] *= self.g[1];
            self.buf[self.w & MASK] = x;
            self.v2 += k_v2 * (x[0] * x[0] + x[1] * x[1] - self.v2);
            // Bridge force: −Z (leaving + arriving), vertical.
            let force = -z0 * (x[0] + arr[0]);
            o.force[i] += force;
            // Velocity over the pickup, smoothed by its aperture, then the
            // displacement the flux depends on.
            let mut y = [0.0f32; 2];
            let tb = self.w.wrapping_sub(self.tap_i).wrapping_add(1);
            for k in 0..4 {
                let c = &self.buf[tb.wrapping_sub(k) & MASK];
                y[0] += self.tap_h[k] * c[0];
                y[1] += self.tap_h[k] * c[1];
            }
            let c = self.ap_c;
            for p in 0..2 {
                let u = y[p] - arr[p];
                self.ap_z[0][p] = u + c * (self.ap_z[0][p] - u);
                self.ap_z[1][p] = self.ap_z[0][p] + c * (self.ap_z[1][p] - self.ap_z[0][p]);
                self.disp[p] = self.leak * self.disp[p] + dt * self.ap_z[1][p];
            }
            peak = peak.max(self.disp[0].abs());
            let phi = self.sense.flux(self.disp[0], self.disp[1]);
            let emf = (phi - self.flux0) * self.fs;
            o.emf[i] += emf;
            self.flux0 = phi;
            self.last = [emf, force];
            // Fingers and picks.
            if self.pick.is_some() {
                self.pick_step();
            }
            if self.palm_left > 0 {
                self.palm_step();
            }
            self.w = self.w.wrapping_add(1);
        }
        if self.tail != [0.0; 2] {
            for i in 0..n {
                o.emf[i] += self.tail[0];
                o.force[i] += self.tail[1];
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

    /// Velocity under a point `k` samples from the bridge.
    #[inline]
    fn at(&self, k: usize) -> [f32; 2] {
        let r = self.buf[self.w.wrapping_sub(k) & MASK];
        let far = (self.period as usize).saturating_sub(k).max(1);
        let l = self.buf[self.w.wrapping_sub(far) & MASK];
        [r[0] - l[0], r[1] - l[1]]
    }

    /// Send the same wave both ways from a point `k` samples from the bridge.
    #[inline]
    fn push(&mut self, k: usize, s: [f32; 2]) {
        let c = &mut self.buf[self.w.wrapping_sub(k) & MASK];
        c[0] += s[0];
        c[1] += s[1];
        let q = &mut self.queue[(self.qi + k - 1) & QMASK];
        q[0] -= s[0];
        q[1] -= s[1];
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

    #[inline]
    fn ridge(&mut self) -> f32 {
        self.ridge_ph += self.ride_inc;
        if self.ridge_ph >= 1.0 {
            self.ridge_ph -= 1.0;
            self.ridge_a = self.ridge_b;
            self.ridge_b = self.rng.bi();
        }
        let t = self.ridge_ph;
        let r = self.ridge_a + (self.ridge_b - self.ridge_a) * t * t * (3.0 - 2.0 * t);
        let v = if self.spec.wound {
            // From crown to crown the bar drops into the groove: a cusp per
            // winding, no two quite alike.
            4.0 * t * (1.0 - t) - 0.667 + 0.7 * r
        } else {
            r
        };
        self.ride_amp * v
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
        pub t: Touch,
        pub emf: Vec<f32>,
        pub force: Vec<f32>,
        pub mid: Vec<f32>,
    }

    impl Rig {
        pub fn new(open: f64, f0: f64) -> Self {
            let mut s = SteelString::new(StringSpec::new(open, 0.5715, 440.0, 0.0, 0.0, FS), FS, 3);
            s.set_pickup(crate::dsp::pickup::HORSESHOE, 0.0445);
            Self { s, t: Touch { f0, speed: 0.0, mute: 0.0, mute_t60: 0.1, ghost: 0.0, noise: 0.0, bar_loss: 0.0 }, emf: vec![], force: vec![], mid: vec![] }
        }
        pub fn run(&mut self, seconds: f64, mut each: impl FnMut(f64, &mut Touch)) {
            let ticks = (seconds * FS / TICK as f64) as usize;
            for k in 0..ticks {
                each(k as f64 * TICK as f64 / FS, &mut self.t);
                self.s.tick(&self.t, TICK);
                let (mut a, mut b, mut c) = ([0.0f32; TICK], [0.0f32; TICK], [0.0f32; TICK]);
                self.s.run(TICK, &mut Outs { emf: &mut a, force: &mut b, air: &mut c });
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
            print!("{:.2} ", r.s.buf[(w - k) & MASK][0]);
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
