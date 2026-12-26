//! How long each stage takes, one at a time.
//!
//! `cargo test --release --lib --no-default-features speed -- --ignored --nocapture`

use super::body::Body;
use super::combo::{Combo, ComboKnobs};
use super::echo::Echo;
use super::engine::{AmpMode, Controls, Engine};
use super::pickup::{Circuit, HORSESHOE};
use super::player::Player;
use super::resample::Decimator;
use super::reverb::Tank;
use super::lagoon::{Lagoon, LagoonKnobs};
use super::prewar::{Prewar, PrewarKnobs};
use super::space::Space;
use super::speaker::{Cone, Speaker};
use super::stage_amp::StageAmp;
use super::string::{Outs, SteelString, Stroke, Touch};
use super::strings::StringSpec;
use super::{HOP, NS, TICK, pack};
use std::hint::black_box;
use std::time::Instant;

const FS: f64 = 96_000.0;
/// Ticks in a second of music.
const SECOND: usize = FS as usize / TICK;

/// Percent of one core a stage takes, best of a few runs of a second each.
fn cost(name: &str, mut tick: impl FnMut(usize)) {
    let mut best = f64::MAX;
    for _ in 0..12 {
        let t = Instant::now();
        for k in 0..SECOND {
            tick(k);
        }
        best = best.min(t.elapsed().as_secs_f64());
    }
    println!("{name:34} {:6.3} % of a core  {:7.0} ns per tick", 100.0 * best, 1e9 * best / SECOND as f64);
}

fn string(key: f64) -> SteelString {
    let mut s = SteelString::new(StringSpec::new(key, 0.5715, 440.0, 0.0, 0.0, FS), FS, key as u32);
    s.set_pickup(HORSESHOE, 0.0445);
    s.pluck(Stroke { pull: 1.5e-3, at: 0.115, hard: 0.6, dir: [0.82, 0.57], chime: false });
    s
}

/// A bar at the fifth fret, rolling.
fn touch(key: f64, k: usize, speed: f32) -> Touch {
    let roll = 0.15 * (k as f64 * TICK as f64 / FS * 5.2 * std::f64::consts::TAU).sin();
    Touch { f0: super::midi_hz(key + 5.0 + roll, 440.0), speed, mute: 0.0, mute_t60: 0.1, ghost: 0.2, noise: 1.0, bar_loss: 0.0, make: Default::default() }
}

#[test]
#[ignore]
fn speed() {
    let _ftz = crate::denormals::NoDenormals::new();
    let keys = [52.0, 55.0, 60.0, 64.0];
    let mut st: Vec<SteelString> = keys.iter().map(|k| string(*k)).collect();
    let mut o = [[0.0f32; TICK]; 3];
    let roll: Vec<[Touch; 4]> = (0..SECOND).map(|k| keys.map(|key| touch(key, k, 0.02))).collect();
    cost("four strings: control", |k| {
        for (s, t) in st.iter_mut().zip(&roll[k]) {
            s.tick(t);
        }
    });
    cost("four strings: control and loop", |k| {
        if k % 3000 == 0 {
            for s in &mut st {
                s.pluck(Stroke { pull: 1.5e-3, at: 0.115, hard: 0.6, dir: [0.82, 0.57], chime: false });
            }
        }
        for (s, t) in st.iter_mut().zip(&roll[k]) {
            s.tick(t);
        }
        let [emf, force, air] = &mut o;
        pack::run::<4, 2>(st.get_disjoint_mut([0, 1, 2, 3]).unwrap(), &mut Outs { emf, force, air });
    });
    cost("two strings: control and loop", |k| {
        for (s, t) in st.iter_mut().zip(&roll[k]).take(2) {
            s.tick(t);
        }
        let [emf, force, air] = &mut o;
        pack::run::<2, 1>(st.get_disjoint_mut([0, 1]).unwrap(), &mut Outs { emf, force, air });
    });
    let c = Controls::default();
    let mut p = Player::new(1);
    p.note_on(60, 0.8, 0, &c.hands);
    cost("player", |_| {
        black_box(p.tick(TICK as f32 / FS as f32, &c.hands, &[true; NS]));
    });
    // Something to work on, prepared beforehand.
    let tape: Vec<[f32; TICK]> = (0..64).map(|k| std::array::from_fn(|i| 0.1 * ((k * TICK + i) as f32 * 0.03).sin())).collect();
    let wave = |k: usize| tape[k % 64];
    let mut circuit = Circuit::new(FS);
    cost("pickup circuit", |k| {
        let mut x = wave(k);
        circuit.block(&mut x);
        black_box(x);
    });
    let mut body = Body::new(FS);
    cost("koa body", |k| {
        black_box(body.block(&wave(k)));
    });
    let mut combo = Combo::new(FS);
    cost("small amplifier", |k| {
        let mut x = wave(k);
        combo.block(&mut x, &ComboKnobs { volume: 0.5, treble: 0.5, bass: 0.5, low: false }, 0.6);
        black_box(x);
    });
    let mut prewar = Prewar::new(FS);
    cost("pre-war amplifier", |k| {
        let mut x = wave(k);
        prewar.block(&mut x, &PrewarKnobs { volume: 0.5, tone: 0.7, mic: false }, 0.6);
        black_box(x);
    });
    let mut lagoon = Lagoon::new(FS);
    for (name, both) in [("two twelves, its vibrato on", false), ("both of its channels", true)] {
        cost(name, |k| {
            let mut x = wave(k);
            lagoon.block(&mut x, &LagoonKnobs { volume: 0.5, bass: 0.5, treble: 0.5, intensity: 0.5, speed: 0.5, both }, 0.6);
            black_box(x);
        });
    }
    let (mut stage, mut tank) = (StageAmp::new(FS), Tank::new(FS));
    stage.set(&c.knobs);
    cost("big amplifier, with its springs", |k| {
        let mut x = wave(k);
        stage.block(&mut x, &mut tank, 0.6);
        black_box(x);
    });
    cost("springs", |k| {
        black_box(tank.block(&wave(k)));
    });
    let mut dec = Decimator::new(2);
    cost("decimator", |k| {
        black_box(dec.block(&wave(k)));
    });
    let mut speaker = Speaker::new(FS / 2.0);
    for (name, cone) in [("loudspeaker, eight inches", Cone::Eight), ("loudspeaker, two twelves", Cone::TwoTwelves)] {
        cost(name, |k| {
            speaker.set(cone, 0.3);
            let mut x: [f32; HOP] = wave(k)[..HOP].try_into().unwrap();
            speaker.block(&mut x);
            black_box(x);
        });
    }
    let mut echo = Echo::new(FS / 2.0);
    cost("echo", |k| {
        black_box(echo.block(wave(k)[..HOP].try_into().unwrap(), 0.5, 0.2));
    });
    let mut space = Space::new(FS / 2.0);
    cost("hall and second loudspeaker", |k| {
        black_box(space.block(wave(k)[..HOP].try_into().unwrap(), 0.5, 0.5, 10.7));
    });
    for (name, amp) in [("everything at rest, combo", AmpMode::Combo), ("everything at rest, prewar", AmpMode::Prewar), ("everything at rest, lagoon", AmpMode::Lagoon), ("everything at rest, stage", AmpMode::Stage)] {
        let mut c = c;
        c.amp = amp;
        let mut e = Engine::new(FS / 2.0, 1);
        let mut out = [[0.0f32; HOP]; 2];
        cost(name, |_| {
            let [l, r] = &mut out;
            e.process(&c, l, r);
        });
    }
    cost("strings changed (age, pitch)", |k| {
        if k % 64 == 0 {
            black_box(super::strings::set(super::strings::Tuning::C6, 0.5715, 440.0, k as f64 / SECOND as f64, 0.0, FS));
        }
    });
    let t = Instant::now();
    black_box(Engine::new(FS / 2.0, 1));
    println!("another instance opens in {:.2} ms", 1e3 * t.elapsed().as_secs_f64());
}
