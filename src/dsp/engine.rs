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
use super::{HighPass, NS, Smooth, TICK, midi_hz};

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
    tank: Tank,
    stage: StageAmp,
    dec: Decimator,
    cab: Cab,
    echo: Echo,
    room: Room,
    dc: [HighPass; 2],
    pedal: Smooth,
    swell: f32,
    gain: Smooth,
    /// Recent peak of the output, and how it forgets.
    crest: f32,
    k_crest: f32,
    trem_ph: f32,
    emf: [f32; TICK],
    force: [f32; TICK],
    air: [f32; TICK],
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
            tank: Tank::new(fs),
            stage: StageAmp::new(fs),
            dec: Decimator::new(factor),
            cab: Cab::new(host),
            echo: Echo::new(host),
            room: Room::new(host),
            dc: [HighPass::new(12.0, host); 2],
            pedal: Smooth::new(1.0, k),
            swell: 1.0,
            gain: Smooth::new(1.0, (1.0 / (0.01 * host)) as f32),
            crest: 0.0,
            k_crest: (-1.0 / (0.4 * host)).exp() as f32,
            trem_ph: 0.0,
            emf: [0.0; TICK],
            force: [0.0; TICK],
            air: [0.0; TICK],
            out: [[0.0; TICK]; 2],
            given: 0,
            avail: 0,
            quiet: 0,
            asleep: false,
            levels: [0.0; NS],
            probe: [0.0; 2],
            orders: [Order::default(); NS],
        };
        e.stage.set(&c.knobs);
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
        self.tank.clear();
        self.stage.clear();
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

    /// One control tick: `TICK` internal samples.
    fn block(&mut self, c: &Controls) {
        let hosts = TICK / self.factor;
        if self.asleep && c.noise <= 0.0 && self.player.at_rest() {
            self.out = [[0.0; TICK]; 2];
            // The hand's clock keeps running.
            self.player.tick((TICK as f64 / self.fs) as f32, &c.hands, &[false; NS]);
            return;
        }
        self.fit_out(c);
        let dt = (TICK as f64 / self.fs) as f32;
        let alive: [bool; NS] = std::array::from_fn(|i| self.strings[i].active);
        let orders = self.player.tick(dt, &c.hands, &alive);
        self.orders = orders;
        self.emf = [0.0; TICK];
        self.force = [0.0; TICK];
        self.air = [0.0; TICK];
        for s in 0..self.n {
            if self.player.lift[s] {
                self.strings[s].stop();
            }
            if let Some(stroke) = self.player.due[s] {
                self.strings[s].pluck(stroke);
            }
        }
        let mut any = false;
        for s in 0..self.n {
            let st = &mut self.strings[s];
            if !st.active {
                self.levels[s] = 0.0;
                continue;
            }
            any = true;
            let o = &orders[s];
            let t = Touch {
                f0: midi_hz(f64::from(o.pitch), f64::from(c.a4)),
                speed: o.speed,
                mute: o.mute,
                mute_t60: c.hands.block,
                ghost: c.ghost,
                noise: c.bar_noise * if c.build == Build::Koa { KOA_NOISE } else { 1.0 },
                bar_loss: if c.build == Build::Koa { wolf(midi_hz(f64::from(o.pitch), f64::from(c.a4))) } else { 0.0 },
            };
            st.tick(&t, TICK);
            st.run(TICK, &mut Outs { emf: &mut self.emf, force: &mut self.force, air: &mut self.air });
            self.levels[s] = st.level * 1000.0;
        }
        self.stage.set(&c.knobs);
        self.cab.set(if c.amp == AmpMode::Stage { CabBox::TwoTwelve } else { CabBox::Eight }, c.mic);
        let combo = ComboKnobs { volume: c.knobs.volume, treble: c.knobs.treble, bass: c.knobs.bass };
        let koa = c.build == Build::Koa;
        let k_swell = if c.swell > 0.002 { dt / TICK as f32 / c.swell } else { 1.0 };
        let wet = super::audio_taper(f64::from(c.knobs.reverb)) as f32;
        // The springs rest when nothing has moved them for a while.
        let springs = wet > 0.0 && (any || self.tank.energy > 1e-8);
        // Tremolo for the amplifiers that do not bring their own.
        let trem_hz = 1.2 + 8.3 * c.knobs.speed * c.knobs.speed;
        let mut line = [0.0f32; TICK];
        for i in 0..TICK {
            let src = if koa {
                let scrape = self.air_ring.run(self.air_hp.run(self.air[i]));
                0.018 * self.body.run(self.force[i]) + c.bar_noise * SCRAPE * scrape
            } else {
                self.circuit.run(self.emf[i] * EMF)
            };
            self.swell = (self.swell + k_swell).min(1.0);
            self.pedal.step(c.pedal);
            let sw = self.swell;
            let jack = src * self.pedal.v * self.pedal.v * sw * sw * (3.0 - 2.0 * sw);
            self.probe[0] = self.probe[0].max(jack.abs());
            let mut trem = 1.0;
            if c.knobs.intensity > 0.0 && c.amp != AmpMode::Stage {
                self.trem_ph += trem_hz / self.fs as f32;
                if self.trem_ph >= 1.0 {
                    self.trem_ph -= 1.0;
                }
                trem = 1.0 - 0.62 * c.knobs.intensity * (0.5 - 0.5 * (std::f32::consts::TAU * self.trem_ph).cos());
            }
            line[i] = match c.amp {
                AmpMode::Stage => self.stage.run(jack, c.noise) * (1.0 / 20.0),
                AmpMode::Combo => {
                    // A spring unit in front of the little amp, as they were
                    // sold; it is played through the same valves.
                    let r = if springs { self.tank.run(jack * 60.0) * (1.0 / 60.0) } else { 0.0 };
                    let v = self.combo.run((jack + 0.8 * wet * r) * trem, &combo, c.noise);
                    self.probe[1] = self.probe[1].max(v.abs());
                    v * (1.0 / 9.3)
                }
                AmpMode::Line => {
                    let r = if springs { self.tank.run(jack * 60.0) * (1.0 / 60.0) } else { 0.0 };
                    (jack + 0.9 * wet * r) * trem * 2.0
                }
            };
        }
        let gain = 10f32.powf(c.output_db / 20.0);
        let mut loud = 0.0f32;
        for j in 0..hosts {
            let mut x = self.dec.process(&line[j * self.factor..(j + 1) * self.factor]);
            if c.amp != AmpMode::Line {
                x = self.cab.run(x);
            }
            if c.echo > 0.0 || self.echo.energy > 1e-7 {
                x += c.echo * self.echo.run(if c.echo > 0.0 { x } else { 0.0 }, c.echo, c.echo_time);
            }
            let (mut l, mut r) = (x, x);
            if c.room > 0.0 || self.room.energy > 1e-7 {
                let (a, b) = self.room.run(if c.room > 0.0 { x } else { 0.0 });
                let g = 0.55 * c.room;
                l += g * a;
                r += g * b;
            }
            self.gain.step(gain);
            let l = self.dc[0].run(l) * self.gain.v;
            let r = self.dc[1].run(r) * self.gain.v;
            // A ceiling at −1 dBFS that turns the level down instead of
            // squaring the wave off: caught at once, let go in 400 ms.
            // Below it, nothing is touched.
            self.crest = l.abs().max(r.abs()).max(self.crest * self.k_crest);
            let hold = if self.crest > CEILING { CEILING / self.crest } else { 1.0 };
            let (l, r) = (l * hold, r * hold);
            loud = loud.max(l.abs()).max(r.abs());
            self.out[0][j] = l;
            self.out[1][j] = r;
        }
        // Sleep: strings still, nothing held, no hiss wanted, tails drained.
        if !any && c.noise <= 0.0 && loud < 3e-6 && self.player.at_rest() {
            self.quiet += hosts;
            if self.quiet as f64 > 0.5 * self.host {
                self.asleep = true;
                self.out = [[0.0; TICK]; 2];
            }
        } else {
            self.quiet = 0;
            self.asleep = false;
        }
    }
}
