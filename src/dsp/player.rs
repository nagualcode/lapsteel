//! The player: turns keys into the things two hands do on a lap steel.
//!
//! A key picked on its own chooses a string near where the bar already is,
//! and the bar slides the last little way into the note. A key pressed while
//! others are held does what the instrument does best: the nearest ringing
//! string slides there, without being picked again. Keys pressed together
//! are a chord, picked together. Letting go lays the palm on the string.

use super::bar::{M_PER_CENT, Path, shift, slide_time};
use super::string::Stroke;
use super::{NS, Rng, Smooth};

/// Keys that land within this time of the first are one gesture (a chord).
/// Out of silence there is no doubt about it and sloppy hands are forgiven;
/// over a string that is already held, a second key so soon after the first
/// may just as well be a quick run, and the window is shorter.
const CHORD_S: f32 = 0.060;
const CHORD_HELD_S: f32 = 0.030;
/// After this long at rest the hand has left the strings; the next note is
/// approached from below.
const PHRASE_S: f32 = 2.5;
const KEYS_PER_STRING: usize = 6;
/// Nobody slides further than an octave: a key beyond that is another
/// string's business (a melody over a held bass note).
const REACH: f32 = 12.5;
/// Further than this (semitones) between two picked notes, the hand lifts the
/// bar and puts it down again.
const HOP_ST: f32 = 2.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Overlap {
    /// A new key slides the nearest held string.
    Slide,
    /// Every key is picked on its own string.
    Pick,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Hands {
    pub overlap: Overlap,
    /// Overlapping keys struck harder than this are picked as well (1 = never).
    pub repick: f32,
    /// Seconds for an octave slide.
    pub glide: f32,
    /// How far from the note a picked note starts, semitones.
    pub approach: f32,
    /// Vibrato width at the twelfth fret, cents either side.
    pub vib: f32,
    pub vib_hz: f32,
    pub vib_delay: f32,
    /// 0 a machine … 1 a long evening.
    pub loose: f32,
    pub bend_range: f32,
    /// Seconds between the strings of a chord.
    pub strum: f32,
    pub chime: bool,
    /// Seconds for a palm-damped string to fall 60 dB.
    pub block: f32,
    /// Pick to bridge, m.
    pub pick_at: f32,
    pub hard: f32,
    /// How much key velocity matters.
    pub touch: f32,
    pub mpe: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Idle,
    /// Key down, or held by the pedal.
    Ringing,
    /// The palm is on it.
    Blocked,
}

#[derive(Clone, Copy)]
struct Finger {
    path: Path,
    keys: [u8; KEYS_PER_STRING],
    chans: [u8; KEYS_PER_STRING],
    n: usize,
    state: State,
    /// Key released while the pedal was down.
    pedal: bool,
    /// Seconds since the note settled (negative while the bar is on its way).
    since: f32,
    /// The top key arrived with the gesture in progress and slid this string.
    rider: bool,
    mute: f32,
    chime: bool,
    /// Bend (semitones) and pressure sent for this key alone, and as the
    /// hand follows them.
    lean: [f32; 2],
    lean_s: [f32; 2],
}

/// The state of one string for this tick, as the engine needs it.
#[derive(Clone, Copy, Default)]
pub struct Order {
    /// Pitch of the string's sounding length (MIDI, before concert pitch).
    pub pitch: f32,
    /// Bar speed, m/s.
    pub speed: f32,
    pub mute: f32,
    pub live: bool,
}

#[derive(Clone, Copy)]
struct Pending {
    at: f32,
    stroke: Stroke,
}

/// Share of the way covered in one tick, for each thing a hand follows.
#[derive(Clone, Copy, Default, PartialEq)]
struct Reflex {
    dt: f32,
    palm: f32,
    lean: f32,
    bend: f32,
    press: f32,
    wander: f32,
}

impl Reflex {
    fn new(dt: f32) -> Self {
        let k = |seconds: f32| (dt / seconds).min(1.0);
        Self { dt, palm: k(0.004), lean: k(0.006), bend: k(0.007), press: k(0.03), wander: k(0.35) }
    }
}

pub struct Player {
    fingers: [Finger; NS],
    pending: [Option<Pending>; NS],
    open: [f32; NS],
    tension: [f32; NS],
    n: usize,
    scale: f32,
    /// Fret the bar last went to, and how long ago.
    pub bar: f32,
    bar_age: f32,
    gesture_age: f32,
    in_gesture: u32,
    /// Keys of the gesture in progress that slide strings, lowest first:
    /// key, channel, velocity.
    riders: [(u8, u8, f32); NS],
    n_riders: usize,
    /// Where each held string stood when the gesture began.
    stood: [Option<f32>; NS],
    /// Some string was held when the gesture began.
    over_held: bool,
    sustain: bool,
    chime_pedal: bool,
    wheel: f32,
    pressure: f32,
    /// Wheel and pressure as the hand follows them.
    press_s: [f32; 17],
    bend: f32,
    chan_bend: [f32; 16],
    chan_press: [f32; 16],
    chan_slide: [f32; 16],
    bend_s: Smooth,
    bend_v: f32,
    chan_s: [f32; 16],
    /// How far a hand gets in one tick towards where it is wanted, by how
    /// quick it is (see `Reflex`), and the tick they were worked out for.
    reflex: Reflex,
    vib_ph: f32,
    wander: [f32; 2],
    wander_t: [f32; 2],
    wander_age: f32,
    rng: Rng,
    /// Vibrato bar travel right now, m (for the editor).
    pub roll: f32,
    /// Strokes due now, per string.
    pub due: [Option<Stroke>; NS],
    /// Strings the bar leaves to come down somewhere else: what was ringing
    /// stops now.
    pub lift: [bool; NS],
    lifted: [bool; NS],
    /// Strings the bar comes down on now, and how hard (0: none).
    pub land: [f32; NS],
    landing: [f32; NS],
    /// This gesture puts the bar down, rather than sliding it over.
    put_down: bool,
}

impl Player {
    pub fn new(seed: u32) -> Self {
        let f = Finger {
            path: Path::at(60.0),
            keys: [0; KEYS_PER_STRING],
            chans: [0; KEYS_PER_STRING],
            n: 0,
            state: State::Idle,
            pedal: false,
            since: 0.0,
            rider: false,
            mute: 0.0,
            chime: false,
            lean: [0.0; 2],
            lean_s: [0.0; 2],
        };
        Self {
            fingers: [f; NS],
            pending: [None; NS],
            open: [60.0; NS],
            tension: [110.0; NS],
            n: NS,
            scale: 0.5715,
            bar: 5.0,
            bar_age: 1e3,
            gesture_age: 1e3,
            in_gesture: 0,
            riders: [(0, 0, 0.0); NS],
            n_riders: 0,
            stood: [None; NS],
            over_held: false,
            sustain: false,
            chime_pedal: false,
            wheel: 0.0,
            pressure: 0.0,
            press_s: [0.0; 17],
            bend: 0.0,
            chan_bend: [0.0; 16],
            chan_press: [0.0; 16],
            chan_slide: [0.5; 16],
            bend_s: Smooth::new(0.0, 0.02),
            bend_v: 0.0,
            chan_s: [0.0; 16],
            reflex: Reflex::default(),
            vib_ph: 0.0,
            wander: [0.0; 2],
            wander_t: [0.0; 2],
            wander_age: 0.0,
            rng: Rng::new(seed ^ 0xA10A),
            roll: 0.0,
            due: [None; NS],
            lift: [false; NS],
            lifted: [false; NS],
            land: [0.0; NS],
            landing: [0.0; NS],
            put_down: false,
        }
    }

    /// Strings changed under the hands: everything is let go.
    pub fn restring(&mut self, open: &[f32; NS], tension: &[f32; NS], n: usize, scale: f32) {
        self.open = *open;
        self.tension = *tension;
        self.n = n;
        self.scale = scale;
        self.panic();
    }

    pub fn panic(&mut self) {
        for f in &mut self.fingers {
            f.n = 0;
            f.state = State::Idle;
            f.mute = 0.0;
            f.pedal = false;
        }
        self.pending = [None; NS];
        self.due = [None; NS];
        self.lift = [false; NS];
        self.lifted = [false; NS];
        self.land = [0.0; NS];
        self.landing = [0.0; NS];
        self.sustain = false;
        self.bar_age = 1e3;
        self.gesture_age = 1e3;
    }

    /// The bar waits at `fret`, as in the middle of a phrase.
    pub fn rest(&mut self, fret: f32) {
        self.bar = fret;
        self.bar_age = 0.0;
    }

    pub fn all_off(&mut self) {
        self.sustain = false;
        for f in &mut self.fingers {
            f.n = 0;
            f.pedal = false;
            if f.state == State::Ringing {
                f.state = State::Blocked;
            }
        }
        self.pending = [None; NS];
    }

    pub fn set_wheel(&mut self, v: f32) {
        self.wheel = v;
    }
    pub fn set_chime_pedal(&mut self, on: bool) {
        self.chime_pedal = on;
    }
    pub fn set_pressure(&mut self, chan: u8, v: f32, mpe: bool) {
        if mpe && chan > 0 {
            self.chan_press[usize::from(chan & 15)] = v;
        } else {
            self.pressure = v;
        }
    }
    /// `v` in −1..1.
    pub fn set_bend(&mut self, chan: u8, v: f32, mpe: bool) {
        if mpe && chan > 0 {
            self.chan_bend[usize::from(chan & 15)] = v * 48.0;
        } else {
            self.bend = v;
        }
    }
    /// Bend of one key alone, semitones.
    pub fn set_key_bend(&mut self, key: u8, st: f32) {
        if let Some(s) = self.string_of(key) {
            self.fingers[s].lean[0] = st;
        }
    }
    /// Pressure on one key alone, 0..1.
    pub fn set_key_pressure(&mut self, key: u8, v: f32) {
        if let Some(s) = self.string_of(key) {
            self.fingers[s].lean[1] = v;
        }
    }
    /// Wheel, bend and pressure back to rest.
    pub fn reset_controllers(&mut self) {
        self.wheel = 0.0;
        self.pressure = 0.0;
        self.bend = 0.0;
        self.chan_bend = [0.0; 16];
        self.chan_press = [0.0; 16];
        self.chan_slide = [0.5; 16];
        self.chime_pedal = false;
        self.pedal(false);
    }
    pub fn set_slide(&mut self, chan: u8, v: f32) {
        self.chan_slide[usize::from(chan & 15)] = v;
    }

    pub fn pedal(&mut self, on: bool) {
        self.sustain = on;
        if !on {
            for f in &mut self.fingers {
                if f.pedal {
                    f.pedal = false;
                    if f.n == 0 && f.state == State::Ringing {
                        f.state = State::Blocked;
                    }
                }
            }
        }
    }
    pub fn pedal_down(&self) -> bool {
        self.sustain
    }

    /// Fret of a pitch on a string.
    fn fret(&self, s: usize, pitch: f32) -> f32 {
        pitch - self.open[s]
    }

    /// The string a careful player would take: close to the bar, not too far
    /// up the neck, not one that is still wanted.
    fn choose(&self, pitch: f32) -> usize {
        let mut best = (f32::MAX, 0);
        for s in 0..self.n {
            let f = &self.fingers[s];
            let fret = self.fret(s, pitch);
            let mut cost = if fret < -0.01 {
                // Below the nut: only if nothing else can play it.
                60.0 - 3.0 * fret
            } else {
                let reach = if self.bar_age > PHRASE_S { 0.35 } else { 1.0 };
                reach * (fret - self.bar).abs().min(14.0) + 0.7 * (fret - 15.0).max(0.0) + if fret < 0.9 { 2.5 } else { 0.0 }
            };
            cost += match f.state {
                State::Ringing if f.n > 0 => 1000.0,
                State::Ringing => 400.0,
                State::Blocked => 5.0,
                State::Idle => 0.0,
            };
            // The same note again belongs on the same string.
            if f.state != State::Idle && f.n == 0 && (f.path.target() - pitch).abs() < 0.2 {
                cost = -10.0;
            }
            if cost < best.0 {
                best = (cost, s);
            }
        }
        best.1
    }

    /// A new key while others are held: a string slides there. The keys of
    /// one gesture are matched to the held strings all over again as each of
    /// them arrives, never crossing (one straight bar cannot send the low
    /// string above the high one) and with the least travel. A chord thus
    /// moves in parallel, in whatever order its keys come in; the first
    /// milliseconds of a slide are too slow for the change of mind to be
    /// heard. Returns false when no held string is left to take.
    fn ride(&mut self, key: u8, chan: u8, vel: f32, k: &Hands) -> bool {
        // Strings to match, by the pitch they stood at.
        let mut held = [(0.0f32, 0usize); NS];
        let mut m = 0;
        for s in 0..self.n {
            let f = &self.fingers[s];
            if let Some(at) = self.stood[s]
                && f.state == State::Ringing
                && f.n > 0
                && f.n < KEYS_PER_STRING
            {
                held[m] = (at + if f.chime { 12.0 } else { 0.0 }, s);
                m += 1;
            }
        }
        if self.n_riders >= m {
            return false;
        }
        held[..m].sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let was = (self.riders, self.n_riders);
        let mut i = self.n_riders;
        while i > 0 && self.riders[i - 1].0 > key {
            self.riders[i] = self.riders[i - 1];
            i -= 1;
        }
        self.riders[i] = (key, chan, vel);
        self.n_riders += 1;
        let n = self.n_riders;
        // Least total travel without crossings: cost[j] is the best for the
        // riders so far on the strings up to j.
        let mut best = [[f32::MAX; NS + 1]; NS + 1];
        best[0] = [0.0; NS + 1];
        for r in 0..n {
            for j in r..m {
                let (at, s) = held[j];
                let to = f32::from(self.riders[r].0);
                let nut = to - if self.fingers[s].chime { 12.0 } else { 0.0 } < self.open[s] - 0.01;
                let far = (to - at).abs();
                let here = best[r][j] + far + if nut { 24.0 } else { 0.0 } + if far > REACH { 1000.0 } else { 0.0 };
                best[r + 1][j + 1] = here.min(if j > r { best[r + 1][j] } else { f32::MAX });
            }
        }
        if best[n][m] >= 1000.0 {
            (self.riders, self.n_riders) = was;
            return false;
        }
        let mut of = [None; NS];
        let mut j = m;
        for r in (0..n).rev() {
            while j > r + 1 && best[r + 1][j] == best[r + 1][j - 1] {
                j -= 1;
            }
            j -= 1;
            of[j] = Some(r);
        }
        // One bar, one movement: everything takes the time of the longest
        // slide.
        let mut far = 0.0f32;
        let mut mean = 0.0;
        for (j, r) in of.iter().enumerate().take(m) {
            if let Some(r) = r {
                far = far.max((f32::from(self.riders[*r].0) - held[j].0).abs());
                mean += self.riders[*r].2 / n as f32;
            }
        }
        let dur = slide_time(far, k.glide) * (1.3 - 0.6 * mean);
        let (over, miss) = (0.6 + 0.8 * self.rng.uni(), self.rng.gauss());
        for (j, r) in of.iter().enumerate().take(m) {
            let s = held[j].1;
            if self.fingers[s].rider {
                let f = &mut self.fingers[s];
                f.rider = false;
                f.n -= 1;
                self.pending[s] = None;
            }
            let down = if self.fingers[s].chime { 12.0 } else { 0.0 };
            if let Some(r) = *r {
                let (key, chan, vel) = self.riders[r];
                let to = f32::from(key) - down;
                let f = &mut self.fingers[s];
                f.keys[f.n] = key;
                f.chans[f.n] = chan;
                f.n += 1;
                f.rider = true;
                self.travel(s, to, dur, (over, miss), k);
                self.bar = to - self.open[s];
                if vel > k.repick {
                    let chime = self.fingers[s].chime;
                    let stroke = self.stroke(s, to, vel, chime, k, 0.5);
                    self.pending[s] = Some(Pending { at: k.strum * r as f32, stroke });
                }
            } else if self.fingers[s].n == 0 {
                self.fingers[s].state = State::Blocked;
            } else if (self.fingers[s].path.target() + down - held[j].0).abs() > 0.01 {
                self.travel(s, held[j].0 - down, 0.05, (0.0, 0.0), k);
            }
        }
        self.bar_age = 0.0;
        true
    }

    fn stroke(&mut self, s: usize, pitch: f32, vel: f32, chime: bool, k: &Hands, slide: f32) -> Stroke {
        let v = vel.clamp(0.02, 1.0).powf(0.45 + 1.5 * k.touch);
        // Force of the pick on the string, N, with an accent at the top; the
        // pull it makes depends on how far the bar and the bridge are.
        let force = 0.2 + 1.6 * v + 2.4 * v * v * v;
        let len = self.scale * 2f32.powf(-self.fret(s, pitch) / 12.0);
        let wide = 1.0 + 0.10 * k.loose * self.rng.gauss();
        let at = ((k.pick_at + (0.5 - slide) * 0.08) * wide).max(0.012).min(0.46 * len);
        let at = if chime { at.min(0.16 * len) } else { at };
        let pull = (force * at * (len - at) / (self.tension[s] * len)).min(5.0e-3);
        // Finger picks pull up and across; the angle is never the same.
        let ang = 0.62 + 0.16 * k.loose * self.rng.gauss();
        Stroke { pull, at, hard: (k.hard + 1.4 * k.touch * (vel - 0.75)).clamp(0.0, 1.0), dir: [ang.cos(), ang.sin()], chime }
    }

    pub fn note_on(&mut self, key: u8, vel: f32, chan: u8, k: &Hands) {
        if self.gesture_age > if self.over_held { CHORD_HELD_S } else { CHORD_S } {
            self.gesture_age = 0.0;
            self.in_gesture = 0;
            self.n_riders = 0;
            for s in 0..NS {
                let f = &mut self.fingers[s];
                f.rider = false;
                self.stood[s] = (s < self.n && f.state == State::Ringing && f.n > 0).then(|| f.path.target());
            }
            self.over_held = self.stood.iter().any(Option::is_some);
        }
        let pitch = f32::from(key);
        if k.overlap == Overlap::Slide && self.ride(key, chan, vel, k) {
            return;
        }
        let chime = k.chime || self.chime_pedal;
        let want = if chime { pitch - 12.0 } else { pitch };
        let s = self.choose(want);
        let fret = self.fret(s, want);
        let mut slide = self.chan_slide[usize::from(chan & 15)];
        if !k.mpe {
            slide = 0.5;
        }
        let stroke = self.stroke(s, want, vel, chime, k, slide);
        // Where the bar comes from.
        let away = self.bar - fret;
        let from = if self.bar_age > PHRASE_S { -k.approach } else { away.clamp(-k.approach, k.approach) };
        let from = if fret + from < 0.0 { 0.0 } else { from };
        let human = 1.0 + 0.35 * k.loose * self.rng.gauss().clamp(-1.5, 1.5);
        let from = from * human;
        let miss = 0.045 * k.loose * self.rng.gauss();
        let old = self.fingers[s];
        let same = old.state != State::Idle && (old.path.target() - want).abs() < 0.2;
        let f = &mut self.fingers[s];
        if !same {
            f.path.jump(want + from + miss);
        }
        let dur = slide_time(from, k.glide) * (1.25 - 0.45 * vel);
        if from.abs() + miss.abs() > 1e-3 || same {
            if k.loose > 0.02 {
                f.path.go_via(want + miss * 0.4, dur.max(0.02), want, 0.12);
            } else {
                f.path.go(want, dur.max(0.02));
            }
        }
        f.keys[0] = key;
        f.chans[0] = chan;
        f.n = 1;
        f.pedal = false;
        f.state = State::Ringing;
        f.rider = false;
        f.mute = 0.0;
        f.chime = chime;
        f.lean = [0.0; 2];
        f.lean_s = [0.0; 2];
        f.since = -dur;
        // The chord rolls under the thumb, unless the keys are already
        // rolled slower than that.
        let at = k.strum * self.in_gesture as f32 * (1.0 + 0.25 * k.loose * self.rng.bi());
        let at = (at - self.gesture_age).max(0.0);
        self.in_gesture += 1;
        self.lifted[s] |= old.state != State::Idle && !same;
        // Nearby the bar slides over; from afar, or after a rest, it is put
        // down, on every string of a chord.
        if self.in_gesture == 1 || away.abs() > HOP_ST {
            self.put_down = self.bar_age > PHRASE_S || away.abs() > HOP_ST;
        }
        if self.put_down && !same {
            self.landing[s] = (0.35 + 0.65 * vel) * (1.0 + 0.3 * k.loose * self.rng.gauss()).clamp(0.5, 1.6);
        }
        self.bar = fret;
        self.bar_age = 0.0;
        self.pending[s] = Some(Pending { at, stroke });
    }

    /// Send the bar on string `s` to `to`. `human`: how much this movement
    /// overshoots, and by how much it misses.
    fn travel(&mut self, s: usize, to: f32, dur: f32, human: (f32, f32), k: &Hands) {
        let f = &mut self.fingers[s];
        let st = to - f.path.pos();
        let over = if st.abs() > 1.2 { (0.045 * k.loose * st * human.0).clamp(-0.4, 0.4) } else { 0.0 };
        let miss = 0.05 * k.loose * human.1;
        if k.loose > 0.02 && human.0 > 0.0 {
            f.path.go_via(to + over + miss, dur, to, 0.09 + 0.25 * dur);
        } else {
            f.path.go(to, dur);
        }
        f.since = -dur;
    }

    pub fn note_off(&mut self, key: u8, chan: u8, k: &Hands) {
        // The same key can be down twice (a loop that overlaps itself): the
        // one buried under a newer key is the one that is over.
        let mut hit = None;
        for s in 0..self.n {
            let f = &self.fingers[s];
            if let Some(i) = (0..f.n).find(|&i| f.keys[i] == key && (!k.mpe || f.chans[i] == chan)) {
                let buried = i + 1 < f.n;
                if hit.is_none() || buried {
                    hit = Some((s, i));
                }
                if buried {
                    break;
                }
            }
        }
        let Some((s, i)) = hit else { return };
        let f = &mut self.fingers[s];
        let top = i + 1 == f.n;
        for j in i..f.n - 1 {
            f.keys[j] = f.keys[j + 1];
            f.chans[j] = f.chans[j + 1];
        }
        f.n -= 1;
        if top {
            f.rider = false;
        }
        if f.n == 0 {
            if self.sustain {
                f.pedal = true;
            } else if f.state == State::Ringing {
                f.state = State::Blocked;
            }
        } else if top {
            // Back to the key that is still down: a trill with the bar.
            let to = f32::from(f.keys[f.n - 1]) - if f.chime { 12.0 } else { 0.0 };
            let from = f.path.pos();
            let human = (0.6 + 0.8 * self.rng.uni(), self.rng.gauss());
            self.travel(s, to, slide_time(to - from, k.glide) * 0.94, human, k);
            self.bar = to - self.open[s];
            self.bar_age = 0.0;
        }
    }

    /// One control tick of `dt` seconds. `alive[s]` tells whether the string
    /// still moves.
    pub fn tick(&mut self, dt: f32, k: &Hands, alive: &[bool; NS]) -> [Order; NS] {
        self.gesture_age += dt;
        self.bar_age += dt;
        if self.reflex.dt != dt {
            self.reflex = Reflex::new(dt);
        }
        let quick = self.reflex;
        // Pitch wheel: the whole bar leans.
        let before = self.bend_s.v;
        self.bend_s.k = quick.bend;
        self.bend_s.step(self.bend * k.bend_range);
        self.bend_v = (self.bend_s.v - before) / dt;
        if k.mpe {
            for c in 0..16 {
                self.chan_s[c] += (self.chan_bend[c] - self.chan_s[c]) * quick.lean;
                self.press_s[c] += (self.chan_press[c] - self.press_s[c]) * quick.press;
            }
        }
        self.press_s[16] += (self.wheel + self.pressure - self.press_s[16]) * quick.press;
        // The hand is not a clock.
        self.wander_age += dt;
        if self.wander_age > 0.21 {
            self.wander_age = 0.0;
            self.wander_t = [self.rng.gauss().clamp(-2.0, 2.0), self.rng.gauss().clamp(-2.0, 2.0)];
        }
        for i in 0..2 {
            self.wander[i] += (self.wander_t[i] - self.wander[i]) * quick.wander;
        }
        let rolling = self.fingers[..self.n].iter().any(|f| f.state == State::Ringing && f.since > k.vib_delay);
        let press = self.press_s[16] > 0.01 || k.mpe || self.fingers[..self.n].iter().any(|f| f.lean_s[1] > 0.01);
        let mut lfo = 0.0;
        if rolling || press {
            let hz = k.vib_hz * (1.0 + 0.06 * k.loose.max(0.15) * self.wander[0]);
            self.vib_ph += hz * dt;
            if self.vib_ph >= 1.0 {
                self.vib_ph -= 1.0;
            }
            lfo = (std::f32::consts::TAU * self.vib_ph).sin();
        } else {
            self.vib_ph = 0.0;
        }
        let wide = 1.0 + 0.16 * k.loose.max(0.15) * self.wander[1];
        let mut out = [Order::default(); NS];
        self.roll = 0.0;
        for s in 0..self.n {
            let f = &mut self.fingers[s];
            // Nobody is there: the next key starts from scratch.
            if f.state == State::Idle {
                f.mute = 0.0;
                f.lean_s = [0.0; 2];
                continue;
            }
            f.path.step(dt);
            f.since += dt;
            if !f.path.moving() && f.since < 0.0 {
                f.since = 0.0;
            }
            let blocked = f.state == State::Blocked;
            // The palm comes down in a few milliseconds.
            let goal = if blocked { 1.0 } else { 0.0 };
            f.mute += (goal - f.mute) * quick.palm;
            if blocked && !alive[s] && self.pending[s].is_none() {
                f.state = State::Idle;
                f.mute = 0.0;
            }
            let chan = if f.n > 0 { usize::from(f.chans[f.n - 1] & 15) } else { 0 };
            // Vibrato: grows over a third of a second, rests while sliding.
            let env = ((f.since - k.vib_delay) / 0.32).clamp(0.0, 1.0);
            let env = env * env * (3.0 - 2.0 * env);
            f.lean_s[0] += (f.lean[0] - f.lean_s[0]) * quick.lean;
            f.lean_s[1] += (f.lean[1] - f.lean_s[1]) * quick.press;
            let extra = self.press_s[16] + f.lean_s[1] + if k.mpe { self.press_s[chan] } else { 0.0 };
            let width = (k.vib * env + 34.0 * extra.min(1.5)) * wide;
            let fret = f.path.pos() - self.open[s];
            let len = self.scale * 2f32.powf(-fret / 12.0);
            // The same roll of the bar bends a short string more; players
            // make up for some of it low on the neck.
            let low = len / 0.2857;
            let x = width * M_PER_CENT * if low > 1.0 { low.powf(0.35) } else { 1.0 } * lfo;
            if f.state == State::Ringing {
                self.roll = x;
            }
            let bend = self.bend_s.v + f.lean_s[0] + if k.mpe { self.chan_s[chan] } else { 0.0 };
            let st = f.path.pos() + bend + shift(x, len);
            // Semitones per second → metres per second along the string.
            let mps = len * (std::f32::consts::LN_2 / 12.0);
            let v = mps * (f.path.speed() + self.bend_v);
            let roll_v = width * M_PER_CENT * std::f32::consts::TAU * k.vib_hz;
            out[s] = Order { pitch: st, speed: v.abs() + 0.10 * roll_v.min(0.4), mute: f.mute, live: f.state != State::Idle };
        }
        self.lift = std::mem::take(&mut self.lifted);
        self.land = std::mem::take(&mut self.landing);
        // Strokes whose time has come.
        for i in 0..NS {
            self.due[i] = None;
            if let Some(p) = &mut self.pending[i] {
                p.at -= dt;
                if p.at <= 0.0 {
                    self.due[i] = Some(p.stroke);
                    self.pending[i] = None;
                }
            }
        }
        out
    }

    /// Nothing held, nothing coming.
    pub fn at_rest(&self) -> bool {
        self.pending.iter().all(Option::is_none) && self.fingers[..self.n].iter().all(|f| f.state == State::Idle)
    }

    /// For the editor: fret under the bar on each string, and whether the
    /// string is played.
    pub fn frets(&self) -> [(f32, bool); NS] {
        std::array::from_fn(|s| {
            let f = &self.fingers[s];
            (f.path.pos() - self.open[s] + self.bend_s.v, f.state == State::Ringing)
        })
    }

    /// String sounding `key` (tests and analysis).
    pub fn string_of(&self, key: u8) -> Option<usize> {
        (0..self.n).find(|&s| {
            let f = &self.fingers[s];
            f.n > 0 && f.keys[f.n - 1] == key
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn hands() -> Hands {
        Hands {
            overlap: Overlap::Slide,
            repick: 1.0,
            glide: 0.4,
            approach: 0.0,
            vib: 0.0,
            vib_hz: 5.2,
            vib_delay: 0.3,
            loose: 0.0,
            bend_range: 2.0,
            strum: 0.0,
            chime: false,
            block: 0.1,
            pick_at: 0.115,
            hard: 0.6,
            touch: 0.5,
            mpe: false,
        }
    }

    fn player() -> Player {
        let mut p = Player::new(1);
        let open = [45.0, 48.0, 52.0, 55.0, 57.0, 60.0, 64.0, 67.0];
        p.restring(&open, &[110.0; NS], 8, 0.5715);
        p
    }

    fn run(p: &mut Player, k: &Hands, s: f32) -> ([Order; NS], usize) {
        let dt = 1.0 / 6000.0;
        let mut o = [Order::default(); NS];
        let mut strokes = 0;
        for _ in 0..(s / dt) as usize {
            o = p.tick(dt, k, &[true; NS]);
            strokes += p.due.iter().flatten().count();
        }
        (o, strokes)
    }

    /// Overlapped keys slide one string; separate keys are picked.
    #[test]
    fn overlap_slides_and_gaps_pick() {
        let k = hands();
        let mut p = player();
        p.note_on(64, 0.7, 0, &k);
        let (_, n) = run(&mut p, &k, 0.3);
        assert_eq!(n, 1);
        let s = p.string_of(64).unwrap();
        p.note_on(69, 0.7, 0, &k);
        p.note_off(64, 0, &k);
        let (o, n) = run(&mut p, &k, 1.0);
        assert_eq!((n, p.string_of(69)), (0, Some(s)));
        assert!((o[s].pitch - 69.0).abs() < 1e-3);
        p.note_off(69, 0, &k);
        run(&mut p, &k, 0.2);
        p.note_on(67, 0.7, 0, &k);
        let (_, n) = run(&mut p, &k, 0.1);
        assert_eq!(n, 1);
    }

    /// The bar is put down for a first note and for one far away, and slides
    /// over to one nearby.
    #[test]
    fn the_bar_comes_down_where_it_was_lifted() {
        let k = hands();
        let mut p = player();
        let lands = |p: &mut Player, keys: &[u8]| {
            for &key in keys {
                p.note_on(key, 0.7, 0, &k);
            }
            let n: usize = (0..1200).map(|_| (p.tick(1.0 / 6000.0, &k, &[true; NS]), p.land.iter().filter(|l| **l > 0.0).count()).1).sum();
            for &key in keys {
                p.note_off(key, 0, &k);
            }
            run(p, &k, 0.15);
            n
        };
        assert_eq!(lands(&mut p, &[69]), 1, "after a rest");
        assert_eq!(lands(&mut p, &[70]), 0, "next door");
        assert!(lands(&mut p, &[72, 76, 79]) > 1, "far away, a chord");
    }

    /// A chord slides to a chord without crossing strings, whatever the
    /// interval and whatever order the keys come in.
    #[test]
    fn chords_slide_in_parallel() {
        let k = hands();
        for (order, up) in [([0usize, 1, 2], 5u8), ([2, 0, 1], 5), ([1, 2, 0], 12), ([0, 1, 2], 12)] {
            let mut p = player();
            let low = [60u8, 64, 67];
            for n in low {
                p.note_on(n, 0.7, 0, &k);
            }
            let (_, n) = run(&mut p, &k, 0.3);
            assert_eq!(n, 3);
            let was: Vec<_> = low.iter().map(|&n| p.string_of(n).unwrap()).collect();
            for i in order {
                p.note_on(low[i] + up, 0.7, 0, &k);
                run(&mut p, &k, 0.012);
            }
            for n in low {
                p.note_off(n, 0, &k);
            }
            let (o, n) = run(&mut p, &k, 1.2);
            assert_eq!(n, 0, "slid chords are not picked");
            let is: Vec<_> = low.iter().map(|&n| p.string_of(n + up).unwrap()).collect();
            assert_eq!(was, is, "{order:?} +{up}");
            for (i, s) in is.iter().enumerate() {
                assert!((o[*s].pitch - f32::from(low[i] + up)).abs() < 1e-3);
            }
        }
    }

    /// A melody far above a held bass note is played on another string, and
    /// slides there; the bass stays.
    #[test]
    fn a_held_bass_note_is_left_alone() {
        let k = hands();
        let mut p = player();
        p.note_on(45, 0.7, 0, &k);
        run(&mut p, &k, 0.3);
        let bass = p.string_of(45);
        p.note_on(64, 0.7, 0, &k);
        assert_eq!(run(&mut p, &k, 0.2).1, 1, "the melody is picked");
        let mel = p.string_of(64);
        p.note_on(67, 0.7, 0, &k);
        assert_eq!(run(&mut p, &k, 0.4).1, 0, "and then slides");
        assert_eq!((p.string_of(45), p.string_of(67)), (bass, mel));
        // An octave is still a slide.
        p.note_on(79, 0.7, 0, &k);
        assert_eq!(run(&mut p, &k, 0.4).1, 0);
        assert_eq!(p.string_of(79), mel);
    }

    /// A chord out of silence may be rolled by up to 60 ms; a quick run over
    /// a held key is a run, not a chord.
    #[test]
    fn sloppy_chords_and_quick_runs() {
        let k = hands();
        let mut p = player();
        let mut strokes = 0;
        for n in [60, 64, 67] {
            p.note_on(n, 0.7, 0, &k);
            strokes += run(&mut p, &k, 0.025).1;
        }
        assert_eq!(strokes, 3, "a rolled chord is three picks");
        let mut p = player();
        p.note_on(60, 0.7, 0, &k);
        run(&mut p, &k, 0.3);
        let s = p.string_of(60);
        for n in [62, 64, 65, 67] {
            p.note_on(n, 0.7, 0, &k);
            assert_eq!(run(&mut p, &k, 0.04).1, 0, "a run is not picked");
        }
        assert_eq!(p.string_of(67), s);
    }

    /// Two keys over a held four-note chord take the two strings that have
    /// the least way to go; the others stay.
    #[test]
    fn part_of_a_chord_can_move() {
        let k = hands();
        let mut p = player();
        for n in [52, 57, 60, 64] {
            p.note_on(n, 0.7, 0, &k);
        }
        run(&mut p, &k, 0.3);
        let (a, b, c, d) = (p.string_of(52), p.string_of(57), p.string_of(60), p.string_of(64));
        p.note_on(65, 0.7, 0, &k);
        p.note_on(62, 0.7, 0, &k);
        run(&mut p, &k, 0.8);
        assert_eq!((p.string_of(62), p.string_of(65)), (c, d));
        assert_eq!((p.string_of(52), p.string_of(57)), (a, b));
        // A key too many is picked on a string of its own.
        for n in [54, 59, 63, 66, 70] {
            p.note_on(n, 0.7, 0, &k);
        }
        let mut all: Vec<_> = [54, 59, 63, 66, 70].iter().map(|&n| p.string_of(n).unwrap()).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 5);
    }

    /// Letting go of the upper key while the lower is down slides back.
    #[test]
    fn releasing_slides_back() {
        let k = hands();
        let mut p = player();
        p.note_on(64, 0.7, 0, &k);
        run(&mut p, &k, 0.2);
        p.note_on(66, 0.7, 0, &k);
        run(&mut p, &k, 0.4);
        p.note_off(66, 0, &k);
        let (o, _) = run(&mut p, &k, 0.5);
        let s = p.string_of(64).unwrap();
        assert!((o[s].pitch - 64.0).abs() < 1e-3);
    }

    /// Any note a keyboard can send finds a string, and eight at once find
    /// eight different ones.
    #[test]
    fn every_key_finds_a_string() {
        let mut k = hands();
        k.overlap = Overlap::Pick;
        for base in [24u8, 40, 60, 90] {
            let mut p = player();
            for i in 0..8 {
                p.note_on(base + 3 * i, 0.7, 0, &k);
            }
            let mut got: Vec<_> = (0..8).filter_map(|i| p.string_of(base + 3 * i)).collect();
            got.sort_unstable();
            got.dedup();
            assert_eq!(got.len(), 8, "base {base}");
        }
    }

    #[test]
    fn the_pedal_holds_what_the_fingers_let_go() {
        let k = hands();
        let mut p = player();
        p.pedal(true);
        p.note_on(60, 0.7, 0, &k);
        run(&mut p, &k, 0.1);
        p.note_off(60, 0, &k);
        let (o, _) = run(&mut p, &k, 0.2);
        assert!(o.iter().all(|x| x.mute < 1e-3));
        p.pedal(false);
        let (o, _) = run(&mut p, &k, 0.05);
        assert!(o.iter().any(|x| x.mute > 0.9));
    }
}
