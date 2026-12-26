//! The big stage amplifier (AA270 schematic, vibrato channel: the one with
//! reverb and tremolo), shared with a sibling instrument. Clean
//! headroom for days, which is why steel players bought them.
//!
//! V2A 7025 (100k / 1.5k bypassed, 68k‖68k input) → TMB tone stack
//! (250 pF, 0.1 µF, 0.047 µF, 250k/250k/10k, 100k slope) and the 1M audio
//! Volume with its 120 pF bright cap, solved as one nodal network with the
//! stage's plate resistance as source → V2B 7025 → spring reverb send and
//! dry path → mix → V4B 7025 → optical tremolo (neon + LDR shunt) →
//! 12AT7 long-tail phase inverter → 4×6L6GC push-pull, fixed bias −52 V,
//! global feedback from the 4 Ω tap (820 Ω / 100 Ω), supply sag through
//! the silicon rectifier and ~35 µF, output transformer.

use super::audio_taper as audio;
use super::mna::Net;
use super::reverb::Tank;
use super::triode::{Curve, Stage, T12AX7, root};
use super::{HighPass, LowPass, Phasor, Rng, TICK, larger, smaller, tanh_fast};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq)]
pub struct AmpKnobs {
    /// Panel numbers 1..10 mapped to 0..1 rotation.
    pub volume: f32,
    pub treble: f32,
    pub middle: f32,
    pub bass: f32,
    pub bright: bool,
    pub reverb: f32,
    pub speed: f32,
    pub intensity: f32,
}

/// The tone stack + volume + bright network.
struct ToneStack {
    net: Net,
    e: [usize; 7],
}

impl ToneStack {
    fn new(fs: f64) -> Self {
        // 1 P (plate side), 2 T, 3 O (treble wiper), 4 B, 5 M, 6 X, 7 W (volume wiper).
        let mut net: Net = Net::new(7, 1, 38e3, 7, fs);
        net.c(1, 2, 250e-12);
        let e0 = net.r(2, 3, 125e3);
        let e1 = net.r(3, 4, 125e3);
        let e2 = net.r(4, 5, 125e3);
        let e3 = net.r(5, 0, 5e3);
        net.r(1, 6, 100e3);
        net.c(6, 4, 0.1e-6);
        net.c(6, 5, 0.047e-6);
        let e4 = net.r(3, 7, 500e3);
        let e5 = net.c(3, 7, 120e-12);
        let e6 = net.r(7, 0, 500e3);
        Self { net, e: [e0, e1, e2, e3, e4, e5, e6] }
    }
    fn set(&mut self, k: &AmpKnobs) {
        let t = audio(f64::from(k.treble));
        let l = audio(f64::from(k.bass));
        let m = audio(f64::from(k.middle));
        let v = audio(f64::from(k.volume));
        let e = self.e;
        self.net.set(e[0], (250e3 * (1.0 - t)).max(1.0));
        self.net.set(e[1], (250e3 * t).max(1.0));
        self.net.set(e[2], (250e3 * l).max(1.0));
        self.net.set(e[3], (10e3 * m).max(1.0));
        self.net.set(e[4], (1e6 * (1.0 - v)).max(1.0));
        self.net.set(e[5], if k.bright { 120e-12 } else { 1e-18 });
        self.net.set(e[6], (1e6 * v).max(1.0));
        self.net.build();
    }
}

/// The "vibrato" that is a tremolo: a phase-shift oscillator lighting a neon lamp that
/// faces an LDR shunting the signal. The neon only strikes above a
/// threshold and the CdS cell follows light quickly, darkness slowly:
/// a choppy, asymmetric throb, not a sine. Nothing in it is faster than a
/// few milliseconds, so it is worked out once a tick and drawn straight in
/// between.
struct Tremolo {
    phase: f64,
    ldr: f32,
    /// Seconds per tick.
    dt: f32,
    gain: f32,
}

impl Tremolo {
    fn new(fs: f64) -> Self {
        Self { phase: 0.0, ldr: 0.0, dt: (TICK as f64 / fs) as f32, gain: 1.0 }
    }

    /// Gain at the start and at the end of this tick.
    fn tick(&mut self, speed: f32, intensity: f32) -> [f32; 2] {
        let step = f64::from((1.2 + 8.3 * speed * speed) * self.dt);
        // The lamp as it is half way through the tick.
        let s = (std::f64::consts::TAU * (self.phase + 0.5 * step)).sin() as f32;
        self.phase = (self.phase + step).fract();
        // The oscillator itself is not a clean sine: soft-clipped.
        let s = 1.4 * s / (1.0 + 0.4 * s.abs());
        let light = ((s - 0.25) / 0.75).clamp(0.0, 1.0);
        let slow = if light > self.ldr { 0.006 } else { 0.07 };
        self.ldr += (light - self.ldr) * (1.0 - (-self.dt / slow).exp());
        let was = self.gain;
        self.gain = if intensity <= 0.0 {
            1.0
        } else {
            // LDR from 5 MΩ dark to ~4 kΩ lit (log), in series with the
            // Intensity pot, shunting a ~100 kΩ source.
            let r_ldr = 5e6f32 * (4e3f32 / 5e6).powf(self.ldr);
            let r_int = 50e3 * (1.0 - audio(f64::from(intensity)) as f32);
            let z = r_ldr + r_int;
            z / (100e3 + z)
        };
        [was, self.gain]
    }
}

// The 12AT7 phase inverter and the 6L6GC quartet, with feedback and sag. The
// open-loop curve (drive at the inverter → push-pull plate currents →
// speaker volts) is worked out once into a table.

const BIAS: f32 = -52.0;
const VCO: f32 = -68.0;
const BETA_NFB: f32 = 0.109;
const A_PI: f32 = 22.0;
const U_MAX: f64 = 12.0;

/// Plate current of one side (two tubes), A.
fn side(vg: f32) -> f32 {
    // Grid conduction: the PI cannot push the grid far above 0 V.
    let vg = if vg > 0.0 { 4.0 * (vg / 4.0).tanh() } else { vg };
    let x = (vg - VCO) / 4.0;
    let sp = if x > 20.0 { x } else { x.exp().ln_1p() };
    2.0 * 6.24e-4 * (4.0 * sp).powf(1.5)
}

struct PushPull {
    /// Speaker volts and supply current against volts at the inverter.
    vi: Curve<2>,
    /// Volts at the inverter once the feedback has had its say, for the
    /// supply at its best.
    closed: Curve<1>,
}

static PUSH_PULL: LazyLock<PushPull> = LazyLock::new(|| {
    let vi = Curve::new(U_MAX, |u| {
        let d = A_PI * u as f32;
        let d = 85.0 * (d / 85.0).tanh() + 0.02 * d.abs().min(85.0); // LTP slight imbalance
        let (a, b) = (side(BIAS + d), side(BIAS - d));
        [f64::from(44.7 * (a - b)), f64::from(a + b)]
    });
    let mut last = -U_MAX;
    let closed = Curve::new(U_MAX, |x| {
        last = root(-U_MAX - 1.0, U_MAX + 1.0, last, |u| x - f64::from(BETA_NFB * ceiling(vi.at(u as f32)[0], 1.0).0) - u);
        [last]
    });
    PushPull { vi, closed }
});

/// The plates cannot swing past the supply: volts, and what is left of the
/// slope there.
#[inline(always)]
fn ceiling(v: f32, sag: f32) -> (f32, f32) {
    let vmax = 33.0 * sag;
    let a = v / vmax;
    let a2 = smaller(a * a, 9.0);
    (vmax * tanh_fast(a), larger(1.0 - a2 / 9.0, 0.02))
}

struct Power {
    curve: &'static PushPull,
    sag: f32,
    i_avg: f32,
    k_avg: f32,
    ripple: Phasor,
}

impl Power {
    fn new(fs: f64) -> Self {
        Self { curve: &PUSH_PULL, sag: 1.0, i_avg: 0.16, k_avg: (1.0 / (0.04 * fs)) as f32, ripple: Phasor::new(120.0, fs) }
    }

    /// Volts at the phase inverter in, speaker volts out: u = x − β·V(u),
    /// the feedback going into the inverter's tail. The samples of a tick
    /// are solved side by side, first with the supply held still, then with
    /// it moving (as in the small amplifier).
    fn block(&mut self, x: &mut [f32; TICK], ripple: f32) {
        // 120 Hz on the supply, in proportion to the load.
        let hum = if ripple > 0.0 { self.ripple.block().map(|y| y * ripple) } else { [0.0; TICK] };
        let mut sag = [self.sag; TICK];
        let ([mut u], _) = self.curve.closed.block(x);
        let mut out = [0.0f32; TICK];
        for last in [false, true] {
            let ([mut v, mut i], [dv, di]) = self.curve.vi.block(&u);
            for n in 0..TICK {
                let (y, left) = ceiling(v[n], sag[n]);
                let step = (x[n] - BETA_NFB * y - u[n]) / larger(1.0 + BETA_NFB * left * dv[n], 0.05);
                u[n] += step;
                v[n] += dv[n] * step;
                i[n] += di[n] * step;
            }
            // B+ sags with the average current (rectifier, transformer,
            // ~35 µF).
            let (mut mean, mut s) = (self.i_avg, self.sag);
            for n in 0..TICK {
                sag[n] = s;
                mean += (i[n] - mean) * self.k_avg;
                s = 1.0 - 0.11 * larger(mean - 0.16, 0.0) + hum[n] * mean;
            }
            if last {
                (self.i_avg, self.sag) = (mean, s);
                for n in 0..TICK {
                    out[n] = ceiling(v[n], sag[n]).0;
                }
            }
        }
        *x = out;
    }

    fn clear(&mut self) {
        self.sag = 1.0;
        self.i_avg = 0.16;
    }
}

static V2A: LazyLock<Curve<1>> = LazyLock::new(|| Stage::curve(T12AX7, 320.0, 100e3, 1500.0, 34e3, 12.0));
static V2B: LazyLock<Curve<1>> = LazyLock::new(|| Stage::curve(T12AX7, 320.0, 100e3, 820.0, 47e3, 60.0));
static V4B: LazyLock<Curve<1>> = LazyLock::new(|| Stage::curve(T12AX7, 320.0, 100e3, 1500.0, 100e3, 60.0));

pub struct StageAmp {
    in_hp: HighPass,
    v2a: Stage,
    ts: ToneStack,
    v2b: Stage,
    c_hp: HighPass,
    v4b: Stage,
    c2_hp: HighPass,
    trem: Tremolo,
    power: Power,
    ot_hp: HighPass,
    ot_lp: LowPass,
    noise: Rng,
    knobs: Option<AmpKnobs>,
    /// Share of the springs in the mix, from the knob.
    wet: f32,
}

impl StageAmp {
    pub fn new(fs: f64) -> Self {
        Self {
            in_hp: HighPass::new(8.0, fs),
            v2a: Stage::new(&V2A),
            ts: ToneStack::new(fs),
            v2b: Stage::new(&V2B),
            c_hp: HighPass::new(20.0, fs),
            v4b: Stage::new(&V4B),
            c2_hp: HighPass::new(15.0, fs),
            trem: Tremolo::new(fs),
            power: Power::new(fs),
            ot_hp: HighPass::new(28.0, fs),
            ot_lp: LowPass::new(16_000.0, fs),
            noise: Rng::new(0x7713),
            knobs: None,
            wet: 0.0,
        }
    }

    pub fn set(&mut self, k: &AmpKnobs) {
        if self.knobs.as_ref() != Some(k) {
            self.ts.set(k);
            self.wet = 0.9 * audio(f64::from(k.reverb)) as f32;
            self.knobs = Some(*k);
        }
    }

    /// Volts at the jack in, volts across the 4 Ω speaker tap out. `noise`:
    /// 0 = none, 1 = as built (tube hiss, B+ ripple). Call `set` first.
    pub fn block(&mut self, x: &mut [f32; TICK], tank: &mut Tank, noise: f32) {
        let k = self.knobs.expect("knobs");
        self.in_hp.block(x);
        if noise > 0.0 {
            // Grid noise of the first 7025 plus the 34 kΩ input resistors:
            // ~2.5 µV rms over the audio band.
            for x in x.iter_mut() {
                *x += self.noise.gauss() * 1.2e-5 * noise;
            }
        }
        self.v2a.block(x);
        self.ts.net.block(x);
        self.v2b.block(x);
        self.c_hp.block(x);
        // Reverb send and return, mixed with the dry signal through the
        // channel's resistive network ahead of the third stage.
        let r = tank.block(x);
        for n in 0..TICK {
            x[n] = 0.3 * (x[n] + self.wet * r[n]);
        }
        self.v4b.block(x);
        self.c2_hp.block(x);
        let [from, to] = self.trem.tick(k.speed, k.intensity);
        let slope = (to - from) / TICK as f32;
        for n in 0..TICK {
            x[n] *= 0.04 * (from + slope * (n + 1) as f32);
        }
        self.power.block(x, 0.004 * noise);
        self.ot_hp.block(x);
        self.ot_lp.block(x);
    }

    pub fn clear(&mut self) {
        self.in_hp.clear();
        self.ts.net.clear();
        self.c_hp.clear();
        self.c2_hp.clear();
        self.power.clear();
        self.ot_hp.clear();
        self.ot_lp.clear();
    }

    /// Small-signal gain of the first stage (for tests).
    pub fn first_stage_gain(&self) -> f32 {
        self.v2a.gain()
    }
}
