//! The whole chain: hands → strings → pickup or body → pedal → amplifier →
//! loudspeaker → echo, room.

use super::body::Body;
use super::cab::{Box as CabBox, Cab};
use super::combo::{Combo, ComboKnobs};
use super::echo::Echo;
use super::pickup::{Circuit, EMF, HORSESHOE, PLANK, Sense};
use super::player::{Hands, Order, Overlap, Player};
use super::resample::{Decimator, factor_for};
use super::reverb::Tank;
use super::room::Room;
use super::stage_amp::{AmpKnobs, StageAmp};
use super::string::{Outs, SteelString, Touch};
use super::strings::{Tuning, set as string_set};
use super::{HOP, HighPass, NS, Smooth, TICK, audio_taper, larger, midi_hz, pack, smaller};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Build {
    /// Cast aluminium, horseshoe magnets.
    Pan,
    /// A slab of wood with a narrow single coil.
    Plank,
    /// Hollow koa body and neck, a microphone, no pickup.
    Koa,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AmpMode {
    Combo,
    Stage,
    Line,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Controls {
    pub hands: Hands,
    pub bar_noise: f32,
    pub ghost: f32,
    // The guitar.
    pub build: Build,
    pub tuning: Tuning,
    pub age: f32,
    /// Pickup to bridge, m.
    pub pickup_at: f32,
    pub tone: f32,
    pub a4: f32,
    // Pedal and amplifier.
    pub pedal: f32,
    pub swell: f32,
    pub amp: AmpMode,
    pub knobs: AmpKnobs,
    pub mic: f32,
    pub echo: f32,
    pub echo_time: f32,
    pub room: f32,
    pub noise: f32,
    pub output_db: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            hands: Hands {
                overlap: Overlap::Slide,
                repick: 0.8,
                glide: 0.42,
                approach: 0.5,
                vib: 13.0,
                vib_hz: 5.2,
                vib_delay: 0.30,
                loose: 0.3,
                bend_range: 2.0,
                strum: 0.008,
                chime: false,
                block: 0.11,
                pick_at: 0.115,
                hard: 0.74,
                touch: 0.5,
                mpe: false,
            },
            bar_noise: 1.0,
            ghost: 0.2,
            build: Build::Pan,
            tuning: Tuning::C6,
            age: 0.15,
            pickup_at: 0.0445,
            tone: 1.0,
            a4: 440.0,
            pedal: 1.0,
            swell: 0.0,
            amp: AmpMode::Combo,
            knobs: AmpKnobs { volume: 0.4, treble: 0.75, middle: 0.45, bass: 0.42, bright: false, reverb: 0.25, speed: 0.4, intensity: 0.0 },
            mic: 0.1,
            echo: 0.0,
            echo_time: 0.14,
            room: 0.25,
            noise: 0.6,
            output_db: 0.0,
        }
    }
}

/// Loudest sample that leaves the plug-in.
const CEILING: f32 = 0.89;

/// On the recorded hollow guitar the scrape sits 30–40 dB under the notes,
/// 15–20 dB at its loudest: about 10 dB less than the electric's ridge model
/// would send through the body.
const KOA_NOISE: f32 = 0.32;
/// Airborne part of the scrape, against the part that goes through the
/// bridge.
const SCRAPE: f32 = 0.5;

/// A note that falls on one of the body's two strong modes is louder and
/// shorter: the top takes its energy. Extra loss, nepers per period
/// [INFER: a guitar's note there dies in two or three seconds].
fn wolf(f0: f64) -> f32 {
    let near = |f: f64, w: f64| (-((f0 - f) / w).powi(2)).exp();
    (0.012 * near(215.8, 14.0) + 0.008 * near(116.0, 8.0)) as f32
}

/// Scale length, m.
fn scale_of(b: Build) -> f64 {
    match b {
        Build::Pan | Build::Plank => 0.5715, // 22.5 in
        Build::Koa => 0.635,                 // 25 in
    }
}

pub struct Engine {
    host: f64,
    factor: usize,
    fs: f64,
    pub player: Player,
    strings: Vec<SteelString>,
    n: usize,
    strung: Option<(Build, Tuning, f32, f32)>,
    sensed: Option<(Build, f32)>,
    /// Where the pickup is on its way to `pickup_at`, m.
    pickup_at: f32,
    circuit: Circuit,
    body: Body,
    air_hp: HighPass,
    air_ring: super::Biquad,
    combo: Combo,
    stage: StageAmp,
    /// The springs, in whichever amplifier is switched on.
    tank: Tank,
    amp: AmpMode,
    dec: Decimator,
    cab: Cab,
    echo: Echo,
    room: Room,
    dc: [HighPass; 2],
    pedal: Smooth,
    swell: f32,
    gain: Smooth,
    /// Output knob as last seen (dB), and the gain it asks for.
    level: (f32, f32),
    /// Recent peak of the output, and how it forgets.
    crest: f32,
    k_crest: f32,
    /// Tremolo for the amplifiers that do not bring their own: where it is
    /// in its cycle, and its gain there.
    trem_ph: f64,
    trem: f32,
    /// Share of the springs in the mix, and the knob it came from.
    wet: (f32, f32),
    out: [[f32; TICK]; 2],
    /// Host samples of `out` already handed over, and available.
    given: usize,
    avail: usize,
    quiet: usize,
    asleep: bool,
    /// Displacement over the pickup per string, mm (for the editor).
    pub levels: [f32; NS],
    /// Peak volts at the jack and at the speaker since last read (analysis).
    pub probe: [f32; 2],
    pub orders: [Order; NS],
}

impl Engine {
    pub fn new(host: f64, serial: u32) -> Self {
        let factor = factor_for(host);
        let fs = host * factor as f64;
        let c = Controls::default();
        let (specs, n) = string_set(c.tuning, scale_of(c.build), f64::from(c.a4), f64::from(c.age), 0.0, fs);
        let strings = specs.iter().enumerate().map(|(i, s)| SteelString::new(*s, fs, serial.wrapping_add(i as u32 * 7919))).collect();
        let k = (1.0 / (0.012 * fs)) as f32;
        let mut e = Self {
            host,
            factor,
            fs,
            player: Player::new(serial),
            strings,
            n,
            strung: None,
            sensed: None,
            pickup_at: c.pickup_at,
            circuit: Circuit::new(fs),
            body: Body::new(fs),
            air_hp: HighPass::new(1400.0, fs),
            air_ring: super::Biquad::new(super::Bq::Peak(9.0), 2900.0, 2.0, fs),
            combo: Combo::new(fs),
            stage: StageAmp::new(fs),
            tank: Tank::new(fs),
            amp: c.amp,
            dec: Decimator::new(factor),
            cab: Cab::new(host),
            echo: Echo::new(host),
            room: Room::new(host),
            dc: [HighPass::new(12.0, host); 2],
            pedal: Smooth::new(1.0, k),
            swell: 1.0,
            gain: Smooth::new(1.0, (1.0 / (0.01 * host)) as f32),
            level: (0.0, 1.0),
            crest: 0.0,
            k_crest: (-1.0 / (0.4 * host)).exp() as f32,
            trem_ph: 0.0,
            trem: 1.0,
            wet: (-1.0, 0.0),
            out: [[0.0; TICK]; 2],
            given: 0,
            avail: 0,
            quiet: 0,
            asleep: false,
            levels: [0.0; NS],
            probe: [0.0; 2],
            orders: [Order::default(); NS],
        };
        e.fit_out(&c);
        e
    }

    pub fn host_rate(&self) -> f64 {
        self.host
    }
    pub fn latency(&self) -> f64 {
        self.dec.latency()
    }
    pub fn is_asleep(&self) -> bool {
        self.asleep
    }
    pub fn strings_in_use(&self) -> usize {
        self.n
    }

    /// Tuning, build, string age, concert pitch: new strings on the pegs.
    fn fit_out(&mut self, c: &Controls) {
        let want = (c.build, c.tuning, c.age, c.a4);
        if self.strung != Some(want) {
            let keep = self.strung.is_some_and(|(b, t, ..)| b == c.build && t == c.tuning);
            // A live soundboard drinks from every string (measured on an
            // acoustic Hawaiian guitar: about 0.02 dB more per period).
            let live = if c.build == Build::Koa { 0.018 / 8.686 } else { 0.0 };
            let (specs, n) = string_set(c.tuning, scale_of(c.build), f64::from(c.a4), f64::from(c.age), live, self.fs);
            for (s, spec) in self.strings.iter_mut().zip(&specs) {
                if !keep {
                    s.clear();
                }
                s.restring(*spec);
            }
            self.n = n;
            if !keep {
                self.player.restring(&std::array::from_fn(|i| specs[i].open as f32), &std::array::from_fn(|i| specs[i].tension as f32), n, scale_of(c.build) as f32);
            }
            self.strung = Some(want);
            self.sensed = None;
        }
        let sense = Self::sense(c.build);
        // The pickup slides along its rail rather than jumping.
        let gap = c.pickup_at - self.pickup_at;
        self.pickup_at = if gap.abs() < 1e-5 || self.sensed.is_none() || self.asleep { c.pickup_at } else { self.pickup_at + 0.01 * gap };
        if self.sensed != Some((c.build, self.pickup_at)) {
            for s in &mut self.strings {
                s.set_pickup(sense, self.pickup_at);
            }
            self.sensed = Some((c.build, self.pickup_at));
        }
        self.circuit.set(&sense, c.tone);
    }

    fn sense(b: Build) -> Sense {
        match b {
            Build::Pan | Build::Koa => HORSESHOE,
            Build::Plank => PLANK,
        }
    }

    pub fn note_on(&mut self, key: u8, vel: f32, chan: u8, c: &Controls) {
        if vel <= 0.0 {
            self.note_off(key, chan, c);
            return;
        }
        self.fit_out(c);
        // An automatic volume pedal: shut before the pick, opened after.
        if c.swell > 0.002 && self.player.at_rest() {
            self.swell = 0.0;
        }
        self.player.note_on(key, vel, chan, &c.hands);
        self.wake();
    }

    pub fn note_off(&mut self, key: u8, chan: u8, c: &Controls) {
        self.player.note_off(key, chan, &c.hands);
    }

    /// Put the bar somewhere before playing (offline analysis).
    pub fn rest_bar(&mut self, fret: f32, c: &Controls) {
        self.fit_out(c);
        self.player.rest(fret);
    }

    fn wake(&mut self) {
        self.asleep = false;
        self.quiet = 0;
    }

    /// Everything to silence at once (panic, preset change).
    pub fn panic(&mut self) {
        self.player.panic();
        for s in &mut self.strings {
            s.clear();
        }
        self.circuit.clear();
        self.body.clear();
        self.air_hp.clear();
        self.air_ring.clear();
        self.combo.clear();
        self.stage.clear();
        self.tank.clear();
        self.dec.reset();
        self.cab.clear();
        self.echo.clear();
        self.room.clear();
        for d in &mut self.dc {
            d.clear();
        }
        self.levels = [0.0; NS];
        self.out = [[0.0; TICK]; 2];
        self.swell = 1.0;
        self.crest = 0.0;
    }

    /// Host-rate stereo output, any length.
    pub fn process(&mut self, c: &Controls, left: &mut [f32], right: &mut [f32]) {
        let mut done = 0;
        while done < left.len() {
            if self.given >= self.avail {
                self.block(c);
                self.given = 0;
                self.avail = TICK / self.factor;
            }
            let len = (left.len() - done).min(self.avail - self.given);
            let (a, b) = (self.given, self.given + len);
            left[done..done + len].copy_from_slice(&self.out[0][a..b]);
            right[done..done + len].copy_from_slice(&self.out[1][a..b]);
            self.given += len;
            done += len;
        }
    }

    /// One control tick: `TICK` internal samples through every stage in turn.
    fn block(&mut self, c: &Controls) {
        let dt = (TICK as f64 / self.fs) as f32;
        if self.asleep && c.noise <= 0.0 && self.player.at_rest() {
            self.out = [[0.0; TICK]; 2];
            // The hand's clock keeps running.
            self.player.tick(dt, &c.hands, &[false; NS]);
            return;
        }
        self.fit_out(c);
        let mut x = [0.0f32; TICK];
        let any = self.guitar(c, dt, &mut x);
        self.volume_pedal(c, dt, &mut x);
        self.amplifier(c, any, &mut x);
        let loud = self.microphone(c, &x);
        // Sleep: strings still, nothing held, no hiss wanted, tails drained.
        if !any && c.noise <= 0.0 && loud < 3e-6 && self.player.at_rest() {
            self.quiet += TICK / self.factor;
            if self.quiet as f64 > 0.5 * self.host {
                self.asleep = true;
                self.out = [[0.0; TICK]; 2];
            }
        } else {
            self.quiet = 0;
            self.asleep = false;
        }
    }

    /// Hands, strings, and the pickup or the body: volts at the jack in `x`.
    /// Returns whether any string moves.
    fn guitar(&mut self, c: &Controls, dt: f32, x: &mut [f32; TICK]) -> bool {
        let alive: [bool; NS] = std::array::from_fn(|i| self.strings[i].active);
        let orders = self.player.tick(dt, &c.hands, &alive);
        self.orders = orders;
        let koa = c.build == Build::Koa;
        let mut live = [0usize; NS];
        let mut n_live = 0;
        for s in 0..self.n {
            let st = &mut self.strings[s];
            if self.player.lift[s] {
                st.stop();
            }
            if let Some(stroke) = self.player.due[s] {
                st.pluck(stroke);
            }
            if !st.active {
                self.levels[s] = 0.0;
                continue;
            }
            live[n_live] = s;
            n_live += 1;
            let o = &orders[s];
            let f0 = midi_hz(f64::from(o.pitch), f64::from(c.a4));
            st.tick(&Touch {
                f0,
                speed: o.speed,
                mute: o.mute,
                mute_t60: c.hands.block,
                ghost: c.ghost,
                noise: c.bar_noise * if koa { KOA_NOISE } else { 1.0 },
                bar_loss: if koa { wolf(f0) } else { 0.0 },
            });
        }
        let mut any = n_live > 0;
        // Four strings at a time, then two; an odd one takes an idle string
        // along.
        if n_live % 2 == 1 {
            live[n_live] = (0..NS).find(|&s| !self.strings[s].active).expect("eight pegs, an odd number in use");
            n_live += 1;
        }
        let (mut emf, mut force, mut air) = ([0.0f32; TICK], [0.0f32; TICK], [0.0f32; TICK]);
        let mut o = Outs { emf: &mut emf, force: &mut force, air: &mut air };
        let mut left = &live[..n_live];
        while let Some((i, rest)) = left.split_first_chunk::<4>() {
            pack::run::<4, 2>(self.strings.get_disjoint_mut(*i).expect("strings"), &mut o);
            left = rest;
        }
        if let Some((i, _)) = left.split_first_chunk::<2>() {
            pack::run::<2, 1>(self.strings.get_disjoint_mut(*i).expect("strings"), &mut o);
        }
        for &s in &live[..n_live] {
            self.levels[s] = self.strings[s].level * 1000.0;
        }
        for st in &mut self.strings {
            any |= st.fade(&mut emf, &mut force);
        }
        if koa {
            let sound = self.body.block(&force);
            self.air_hp.block(&mut air);
            for i in 0..TICK {
                x[i] = 0.018 * sound[i] + c.bar_noise * SCRAPE * self.air_ring.run(f64::from(air[i])) as f32;
            }
        } else if any || !self.circuit.is_still() {
            *x = emf.map(|e| e * EMF);
            self.circuit.block(x);
        }
        any
    }

    /// The pedal under the foot, and the automatic one.
    fn volume_pedal(&mut self, c: &Controls, dt: f32, x: &mut [f32; TICK]) {
        let k_swell = if c.swell > 0.002 { dt / TICK as f32 / c.swell } else { 1.0 };
        for x in x.iter_mut() {
            self.swell = smaller(self.swell + k_swell, 1.0);
            self.pedal.step(c.pedal);
            let sw = self.swell;
            *x = *x * self.pedal.v * self.pedal.v * sw * sw * (3.0 - 2.0 * sw);
        }
        self.probe[0] = x.iter().fold(self.probe[0], |m, x| larger(x.abs(), m));
    }

    /// Jack in, loudspeaker terminals out.
    fn amplifier(&mut self, c: &Controls, any: bool, x: &mut [f32; TICK]) {
        if self.amp != c.amp {
            // Another amplifier has springs of its own, and they are still.
            self.amp = c.amp;
            self.tank.clear();
        }
        if c.amp == AmpMode::Stage {
            self.stage.set(&c.knobs);
            self.stage.block(x, &mut self.tank, c.noise);
            for x in x {
                *x *= 1.0 / 20.0;
            }
            return;
        }
        // A spring unit in front of the amplifier, as they were sold; it is
        // played through the same valves. It rests when nothing has moved it
        // for a while.
        if self.wet.0 != c.knobs.reverb {
            self.wet = (c.knobs.reverb, audio_taper(f64::from(c.knobs.reverb)) as f32);
        }
        let wet = self.wet.1 * if c.amp == AmpMode::Combo { 0.8 } else { 0.9 };
        if wet > 0.0 && (any || self.tank.energy > 1e-8) {
            let r = self.tank.block(&x.map(|x| x * 60.0));
            for i in 0..TICK {
                x[i] += wet * (r[i] * (1.0 / 60.0));
            }
        }
        // Slow enough to be worked out once a tick and drawn straight in
        // between.
        if c.knobs.intensity > 0.0 {
            let hz = 1.2 + 8.3 * c.knobs.speed * c.knobs.speed;
            self.trem_ph = (self.trem_ph + f64::from(hz) * TICK as f64 / self.fs).fract();
            let to = 1.0 - 0.62 * c.knobs.intensity * (0.5 - 0.5 * (std::f64::consts::TAU * self.trem_ph).cos() as f32);
            let slope = (to - self.trem) / TICK as f32;
            for i in 0..TICK {
                x[i] *= self.trem + slope * (i + 1) as f32;
            }
            self.trem = to;
        } else {
            self.trem = 1.0;
        }
        if c.amp == AmpMode::Combo {
            let knobs = ComboKnobs { volume: c.knobs.volume, treble: c.knobs.treble, bass: c.knobs.bass };
            self.combo.block(x, &knobs, c.noise);
            self.probe[1] = x.iter().fold(self.probe[1], |m, x| larger(x.abs(), m));
            for x in x {
                *x *= 1.0 / 9.3;
            }
        } else {
            for x in x {
                *x *= 2.0;
            }
        }
    }

    /// From the loudspeaker to the host: down to its rate, then cone,
    /// microphone, echo, room and level. Returns the peak.
    fn microphone(&mut self, c: &Controls, x: &[f32; TICK]) -> f32 {
        let y = self.dec.block(x);
        self.cab.set(if c.amp == AmpMode::Stage { CabBox::TwoTwelve } else { CabBox::Eight }, c.mic);
        let gain = if self.level.0 == c.output_db { self.level.1 } else { 10f32.powf(c.output_db / 20.0) };
        self.level = (c.output_db, gain);
        let mut loud = 0.0f32;
        for h in 0..TICK / self.factor / HOP {
            let mut y: [f32; HOP] = y[h * HOP..(h + 1) * HOP].try_into().expect("hop");
            if c.amp != AmpMode::Line {
                self.cab.block(&mut y);
            }
            if c.echo > 0.0 || self.echo.energy > 1e-7 {
                let r = self.echo.block(&if c.echo > 0.0 { y } else { [0.0; HOP] }, c.echo, c.echo_time);
                for i in 0..HOP {
                    y[i] += c.echo * r[i];
                }
            }
            let mut out = [y, y];
            if c.room > 0.0 || self.room.energy > 1e-7 {
                let r = self.room.block(if c.room > 0.0 { y } else { [0.0; HOP] });
                let g = 0.55 * c.room;
                for (out, r) in out.iter_mut().zip(r) {
                    for i in 0..HOP {
                        out[i] += g * r[i];
                    }
                }
            }
            for (dc, out) in self.dc.iter_mut().zip(&mut out) {
                dc.block(out);
            }
            let [l, r] = &mut out;
            for i in 0..HOP {
                self.gain.step(gain);
                l[i] *= self.gain.v;
                r[i] *= self.gain.v;
                // A ceiling at −1 dBFS that turns the level down instead of
                // squaring the wave off: caught at once, let go in 400 ms.
                // Below it, nothing is touched.
                let peak = larger(l[i].abs(), r[i].abs());
                self.crest = larger(peak, self.crest * self.k_crest);
                if self.crest > CEILING {
                    let hold = CEILING / self.crest;
                    l[i] *= hold;
                    r[i] *= hold;
                }
                loud = larger(peak, loud);
            }
            self.out[0][h * HOP..(h + 1) * HOP].copy_from_slice(l);
            self.out[1][h * HOP..(h + 1) * HOP].copy_from_slice(r);
        }
        loud
    }
}
