//! The controls (automatable parameters) and the lock-free channel
//! between the audio thread and the editor.

use crate::dsp::bar::Steel;
use crate::dsp::engine::{AmpMode, Build, Controls};
use crate::dsp::player::{Hands, Overlap};
use crate::dsp::stage_amp::AmpKnobs;
use crate::dsp::strings::TUNINGS;
use crate::dsp::NS;
use std::sync::atomic::{AtomicU32, Ordering};
use truce::prelude::*;

#[derive(ParamEnum)]
pub enum OverlapP {
    Slide,
    Pick,
}

#[derive(ParamEnum)]
pub enum SteelP {
    Chrome,
    Brass,
    Glass,
}

#[derive(ParamEnum)]
pub enum BuildP {
    Pan,
    Plank,
    Koa,
}

#[derive(ParamEnum)]
pub enum TuningP {
    #[name = "C6"]
    C6,
    #[name = "A6"]
    A6,
    #[name = "C#m7"]
    Csm7,
    #[name = "B11"]
    B11,
    #[name = "High Bass A"]
    HighA,
    #[name = "High Bass G"]
    HighG,
    #[name = "Open D"]
    OpenD,
    #[name = "Open E"]
    OpenE,
}

#[derive(ParamEnum)]
pub enum AmpP {
    Combo,
    Stage,
    Line,
    Prewar,
    Lagoon,
}

#[derive(ParamEnum)]
pub enum JackP {
    #[name = "1"]
    First,
    #[name = "2"]
    Second,
}

pub const STEELS: [Steel; 3] = [Steel::Chrome, Steel::Brass, Steel::Glass];
pub const BUILDS: [Build; 3] = [Build::Pan, Build::Plank, Build::Koa];
pub const AMPS: [AmpMode; 5] = [AmpMode::Combo, AmpMode::Stage, AmpMode::Line, AmpMode::Prewar, AmpMode::Lagoon];

#[derive(Params)]
pub struct KauaitarParams {
    // ---- the bar (left hand) -------------------------------------------
    /// What a key does while others are held: slide a ringing string, or
    /// be picked on its own.
    #[param(name = "Overlap", group = "Bar", default = 0)]
    pub overlap: EnumParam<OverlapP>,
    /// Time an octave slide takes; shorter slides take less.
    #[param(name = "Glide", group = "Bar", range = "log(0.05, 2.5)", default = 0.42, format = "fmt_time")]
    pub glide: FloatParam,
    /// How far from the note a picked note starts.
    #[param(name = "Scoop", group = "Bar", range = "linear(0, 5)", default = 0.5, format = "fmt_st")]
    pub approach: FloatParam,
    #[param(name = "Vibrato", group = "Bar", range = "linear(0, 60)", default = 13.0, format = "fmt_cents")]
    pub vibrato: FloatParam,
    #[param(name = "Vibrato Rate", short_name = "Rate", group = "Bar", range = "linear(2.5, 9)", default = 5.2, format = "fmt_hz")]
    pub rate: FloatParam,
    #[param(name = "Vibrato Delay", short_name = "Delay", group = "Bar", range = "linear(0, 1.5)", default = 0.3, format = "fmt_time")]
    pub delay: FloatParam,
    /// Hum of the bar over the windings, 100 % as measured.
    #[param(name = "Bar Noise", short_name = "BarNoise", group = "Bar", range = "linear(0, 3)", default = 1.0, unit = "%")]
    pub bar_noise: FloatParam,
    /// What the bar is made of.
    #[param(name = "Bar Material", short_name = "Material", group = "Bar", default = 0)]
    pub steel: EnumParam<SteelP>,
    /// The length of string behind the bar, left to ring.
    #[param(name = "Ghost", group = "Bar", range = "linear(0, 1)", default = 0.2, unit = "%")]
    pub ghost: FloatParam,
    /// Human looseness: intonation, timing, overshoot.
    #[param(name = "Loose", group = "Bar", range = "linear(0, 1)", default = 0.3, unit = "%")]
    pub loose: FloatParam,
    #[param(name = "Bend Range", short_name = "Bend", group = "Bar", range = "linear(1, 12)", default = 2.0, format = "fmt_st")]
    pub bend_range: FloatParam,

    // ---- the picks (right hand) ----------------------------------------
    /// Pick to bridge.
    #[param(name = "Pick Position", short_name = "Place", group = "Picks", range = "linear(20, 280)", default = 115.0, format = "fmt_mm")]
    pub pick_at: FloatParam,
    /// What touches the string: flesh, nail, plastic, steel.
    #[param(name = "Pick", group = "Picks", range = "linear(0, 1)", default = 0.74, format = "fmt_pick")]
    pub hard: FloatParam,
    #[param(name = "Touch", group = "Picks", range = "linear(0, 1)", default = 0.5, unit = "%")]
    pub touch: FloatParam,
    /// How long a released string takes to die under the palm.
    #[param(name = "Blocking", group = "Picks", range = "log(0.03, 3)", default = 0.11, format = "fmt_time")]
    pub block: FloatParam,
    /// Time between the strings of a chord.
    #[param(name = "Strum", group = "Picks", range = "linear(0, 90)", default = 8.0, format = "fmt_ms")]
    pub strum: FloatParam,
    /// Overlapping keys struck harder than this are picked too.
    #[param(name = "Re-pick", group = "Picks", range = "linear(0, 1)", default = 0.8, format = "fmt_repick")]
    pub repick: FloatParam,
    /// Palm harmonics (also CC 67, the soft pedal).
    #[param(name = "Chime", group = "Picks", default = 0)]
    pub chime: BoolParam,

    // ---- the guitar ----------------------------------------------------
    #[param(name = "Guitar", group = "Guitar", default = 0)]
    pub build: EnumParam<BuildP>,
    #[param(name = "Tuning", group = "Guitar", default = 0)]
    pub tuning: EnumParam<TuningP>,
    /// Fresh strings … strings from last winter.
    #[param(name = "Strings", group = "Guitar", range = "linear(0, 1)", default = 0.15, format = "fmt_age")]
    pub age: FloatParam,
    /// Pickup to bridge.
    #[param(name = "Pickup Position", short_name = "Pickup", group = "Guitar", range = "linear(20, 160)", default = 44.5, format = "fmt_mm")]
    pub pickup_at: FloatParam,
    #[param(name = "Tone", group = "Guitar", range = "linear(0, 1)", default = 1.0, format = "fmt_dial")]
    pub tone: FloatParam,
    #[param(name = "Concert Pitch", short_name = "Pitch", group = "Guitar", range = "linear(415, 466)", default = 440.0, format = "fmt_a4")]
    pub a4: FloatParam,

    // ---- pedal and amplifier -------------------------------------------
    /// The volume pedal, ahead of the amplifier (also CC 11).
    #[param(name = "Pedal", group = "Amp", range = "linear(0, 1)", default = 1.0, unit = "%")]
    pub pedal: FloatParam,
    /// The pedal opens by itself after each fresh note.
    #[param(name = "Swell", group = "Amp", range = "linear(0, 1.5)", default = 0.0, format = "fmt_time")]
    pub swell: FloatParam,
    #[param(name = "Amp", group = "Amp", default = 0)]
    pub amp: EnumParam<AmpP>,
    /// Which of its two jacks. The second is the quieter one on Combo and
    /// Stage, the microphone's on Prewar, both channels at once on Lagoon.
    #[param(name = "Input", group = "Amp", default = 0)]
    pub jack: EnumParam<JackP>,
    #[param(name = "Volume", group = "Amp", range = "linear(0, 1)", default = 0.4, format = "fmt_dial")]
    pub volume: FloatParam,
    #[param(name = "Treble", group = "Amp", range = "linear(0, 1)", default = 0.75, format = "fmt_dial")]
    pub treble: FloatParam,
    #[param(name = "Middle", group = "Amp", range = "linear(0, 1)", default = 0.45, format = "fmt_dial")]
    pub middle: FloatParam,
    #[param(name = "Bass", group = "Amp", range = "linear(0, 1)", default = 0.42, format = "fmt_dial")]
    pub bass: FloatParam,
    #[param(name = "Bright", group = "Amp", default = 0)]
    pub bright: BoolParam,
    #[param(name = "Spring", group = "Amp", range = "linear(0, 1)", default = 0.25, format = "fmt_dial")]
    pub reverb: FloatParam,
    #[param(name = "Tremolo", group = "Amp", range = "linear(0, 1)", default = 0.0, format = "fmt_dial")]
    pub tremolo: FloatParam,
    #[param(name = "Tremolo Speed", short_name = "Speed", group = "Amp", range = "linear(0, 1)", default = 0.4, format = "fmt_dial")]
    pub speed: FloatParam,
    /// Microphone from the dust cap (bright) to the cone edge (dark).
    #[param(name = "Mic", group = "Amp", range = "linear(0, 1)", default = 0.1, format = "fmt_mic")]
    pub mic: FloatParam,
    #[param(name = "Echo", group = "Amp", range = "linear(0, 1)", default = 0.0, unit = "%")]
    pub echo: FloatParam,
    #[param(name = "Echo Time", short_name = "Time", group = "Amp", range = "linear(0.05, 0.6)", default = 0.14, format = "fmt_time")]
    pub echo_time: FloatParam,
    /// A second loudspeaker in the same hall …
    #[param(name = "Second Speaker", short_name = "Speaker 2", group = "Amp", range = "linear(0, 1)", default = 0.3, unit = "%")]
    pub far: FloatParam,
    /// … and how far from the first.
    #[param(name = "Speaker Distance", short_name = "Distance", group = "Amp", range = "linear(2, 20)", default = 10.7, format = "fmt_m")]
    pub far_at: FloatParam,
    #[param(name = "Room", group = "Amp", range = "linear(0, 1)", default = 0.25, unit = "%")]
    pub room: FloatParam,
    /// Hum and hiss, 100 % as built.
    #[param(name = "Hum", group = "Amp", range = "linear(0, 1.5)", default = 0.6, unit = "%")]
    pub noise: FloatParam,
    #[param(name = "Output", group = "Amp", range = "linear(-24, 12)", default = 0.0, unit = "dB")]
    pub output: FloatParam,
    /// One channel per note (MPE controllers).
    #[param(name = "MPE", group = "Bar", default = 0)]
    pub mpe: BoolParam,

    #[skip]
    pub ui: UiShared,
}

impl KauaitarParams {
    pub fn fmt_time(&self, v: f64) -> String {
        if v < 0.0015 {
            "Off".into()
        } else if v < 0.9995 {
            format!("{:.0} ms", v * 1000.0)
        } else {
            format!("{v:.2} s")
        }
    }
    pub fn fmt_ms(&self, v: f64) -> String {
        format!("{v:.0} ms")
    }
    pub fn fmt_st(&self, v: f64) -> String {
        format!("{v:.1} st")
    }
    pub fn fmt_cents(&self, v: f64) -> String {
        format!("±{v:.0} ct")
    }
    pub fn fmt_hz(&self, v: f64) -> String {
        format!("{v:.1} Hz")
    }
    pub fn fmt_a4(&self, v: f64) -> String {
        format!("{v:.0} Hz")
    }
    pub fn fmt_mm(&self, v: f64) -> String {
        format!("{v:.0} mm")
    }
    pub fn fmt_m(&self, v: f64) -> String {
        format!("{v:.1} m")
    }
    pub fn fmt_dial(&self, v: f64) -> String {
        format!("{:.1}", 10.0 * v)
    }
    pub fn fmt_repick(&self, v: f64) -> String {
        if v > 0.995 { "Never".into() } else { format!("> {:.0}", v * 127.0) }
    }
    pub fn fmt_pick(&self, v: f64) -> String {
        match v {
            v if v < 0.2 => "Flesh".into(),
            v if v < 0.45 => "Nail".into(),
            v if v < 0.75 => "Plastic".into(),
            _ => "Steel".into(),
        }
    }
    pub fn fmt_age(&self, v: f64) -> String {
        match v {
            v if v < 0.08 => "New".into(),
            v if v < 0.35 => "Played in".into(),
            v if v < 0.7 => "Dull".into(),
            _ => "Rusty".into(),
        }
    }
    /// Three microphones and what lies between them: two dynamic ones and a
    /// ribbon. The pre-war amplifier has one, and three loudspeakers.
    pub fn fmt_mic(&self, v: f64) -> String {
        let at = (3.0 * v + 0.5) as usize;
        let names = if self.amp.value() == AmpP::Prewar { ["Bright", "Middle", "Warm", "Dark"] } else { ["Cap", "Cone", "Edge", "Ribbon"] };
        names[at.min(3)].into()
    }

    pub fn controls(&self) -> Controls {
        Controls {
            hands: Hands {
                overlap: [Overlap::Slide, Overlap::Pick][self.overlap.value().to_index().min(1)],
                repick: if self.repick.value() > 0.995 { 2.0 } else { self.repick.value() },
                glide: self.glide.value(),
                approach: self.approach.value(),
                vib: self.vibrato.value(),
                vib_hz: self.rate.value(),
                vib_delay: self.delay.value(),
                loose: self.loose.value(),
                bend_range: self.bend_range.value(),
                strum: self.strum.value() * 1e-3,
                chime: self.chime.value(),
                block: self.block.value(),
                pick_at: self.pick_at.value() * 1e-3,
                hard: self.hard.value(),
                touch: self.touch.value(),
                mpe: self.mpe.value(),
            },
            bar_noise: self.bar_noise.value(),
            steel: STEELS[self.steel.value().to_index().min(2)],
            ghost: self.ghost.value(),
            build: BUILDS[self.build.value().to_index().min(2)],
            tuning: TUNINGS[self.tuning.value().to_index().min(7)],
            age: self.age.value(),
            pickup_at: self.pickup_at.value() * 1e-3,
            tone: self.tone.value(),
            a4: self.a4.value(),
            pedal: self.pedal.value(),
            swell: self.swell.value(),
            amp: AMPS[self.amp.value().to_index().min(4)],
            second_jack: self.jack.value().to_index() == 1,
            knobs: AmpKnobs {
                volume: self.volume.value(),
                treble: self.treble.value(),
                middle: self.middle.value(),
                bass: self.bass.value(),
                bright: self.bright.value(),
                reverb: self.reverb.value(),
                speed: self.speed.value(),
                intensity: self.tremolo.value(),
            },
            mic: self.mic.value(),
            echo: self.echo.value(),
            echo_time: self.echo_time.value(),
            far: self.far.value(),
            far_at: self.far_at.value(),
            room: self.room.value(),
            noise: self.noise.value(),
            output_db: self.output.value(),
        }
    }
}

/// Set a control by its preset key (the parameter's field name), in plain
/// units. Used by the offline renderer and the preset tests.
pub fn set_named(c: &mut Controls, key: &str, v: f64) -> bool {
    let f = v as f32;
    let i = v.round().max(0.0) as usize;
    let h = &mut c.hands;
    match key {
        "overlap" => h.overlap = [Overlap::Slide, Overlap::Pick][i.min(1)],
        "glide" => h.glide = f,
        "approach" => h.approach = f,
        "vibrato" => h.vib = f,
        "rate" => h.vib_hz = f,
        "delay" => h.vib_delay = f,
        "bar_noise" => c.bar_noise = f,
        "steel" => c.steel = STEELS[i.min(2)],
        "ghost" => c.ghost = f,
        "loose" => h.loose = f,
        "bend_range" => h.bend_range = f,
        "pick_at" => h.pick_at = f * 1e-3,
        "hard" => h.hard = f,
        "touch" => h.touch = f,
        "block" => h.block = f,
        "strum" => h.strum = f * 1e-3,
        "repick" => h.repick = if f > 0.995 { 2.0 } else { f },
        "chime" => h.chime = v >= 0.5,
        "mpe" => h.mpe = v >= 0.5,
        "build" => c.build = BUILDS[i.min(2)],
        "tuning" => c.tuning = TUNINGS[i.min(7)],
        "age" => c.age = f,
        "pickup_at" => c.pickup_at = f * 1e-3,
        "tone" => c.tone = f,
        "a4" => c.a4 = f,
        "pedal" => c.pedal = f,
        "swell" => c.swell = f,
        "amp" => c.amp = AMPS[i.min(4)],
        "jack" => c.second_jack = v >= 0.5,
        "volume" => c.knobs.volume = f,
        "treble" => c.knobs.treble = f,
        "middle" => c.knobs.middle = f,
        "bass" => c.knobs.bass = f,
        "bright" => c.knobs.bright = v >= 0.5,
        "reverb" => c.knobs.reverb = f,
        "tremolo" => c.knobs.intensity = f,
        "speed" => c.knobs.speed = f,
        "mic" => c.mic = f,
        "echo" => c.echo = f,
        "echo_time" => c.echo_time = f,
        "far" => c.far = f,
        "far_at" => c.far_at = f,
        "room" => c.room = f,
        "noise" => c.noise = f,
        "output" => c.output_db = f,
        _ => return false,
    }
    true
}

/// Controls of a `.preset` file's `[params]` table on top of the defaults.
pub fn controls_from_preset(text: &str) -> Result<Controls, String> {
    let mut c = KauaitarParams::new().controls();
    let mut in_params = false;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            in_params = line == "[params]";
            continue;
        }
        if !in_params || line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once('=').ok_or_else(|| format!("bad line: {line}"))?;
        let v: f64 = v.trim().parse().map_err(|_| format!("bad value: {line}"))?;
        if !set_named(&mut c, k.trim(), v) {
            return Err(format!("unknown parameter: {}", k.trim()));
        }
    }
    Ok(c)
}

/// Editor ⇄ audio thread, lock-free.
pub struct UiShared {
    /// Displacement over the pickup per string, mm.
    pub level: [AtomicU32; NS],
    /// Fret under the bar per string.
    pub fret: [AtomicU32; NS],
    /// Bit per string: key down.
    pub held: AtomicU32,
    /// Bar roll (vibrato), mm.
    pub roll: AtomicU32,
    pub sustain: AtomicU32,
    pub pedal: AtomicU32,
    /// Bumped by the editor when it loads a preset: strings are silenced.
    pub preset_epoch: AtomicU32,
}

impl Default for UiShared {
    fn default() -> Self {
        Self {
            level: std::array::from_fn(|_| AtomicU32::new(0)),
            fret: std::array::from_fn(|_| AtomicU32::new(5f32.to_bits())),
            held: AtomicU32::new(0),
            roll: AtomicU32::new(0),
            sustain: AtomicU32::new(0),
            pedal: AtomicU32::new(1f32.to_bits()),
            preset_epoch: AtomicU32::new(0),
        }
    }
}

#[inline]
pub fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

#[inline]
pub fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}
