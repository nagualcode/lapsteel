//! The same trials for every amplifier: at rest it is at rest, nothing it is
//! given makes it blow up, and what it adds is distortion and not the
//! arithmetic's.

use super::TICK;
use super::combo::{Combo, ComboKnobs};
use super::lagoon::{Lagoon, LagoonKnobs};
use super::prewar::{Prewar, PrewarKnobs};
use super::reverb::Tank;
use super::stage_amp::{AmpKnobs, StageAmp};
use std::f64::consts::TAU;

/// An amplifier with its knobs: volume, bass, treble, and the other jack.
type Amp = Box<dyn FnMut(&mut [f32; TICK], [f32; 3], bool)>;

fn all(fs: f64) -> [(&'static str, Amp); 4] {
    let (mut c, mut p, mut l, mut s, mut t) = (Combo::new(fs), Prewar::new(fs), Lagoon::new(fs), StageAmp::new(fs), Tank::new(fs));
    [
        ("combo", Box::new(move |x, [volume, bass, treble], low| c.block(x, &ComboKnobs { volume, treble, bass, low }, 0.0))),
        ("prewar", Box::new(move |x, [volume, bass, _], mic| p.block(x, &PrewarKnobs { volume, tone: bass, mic }, 0.0))),
        ("lagoon", Box::new(move |x, [volume, bass, treble], both| l.block(x, &LagoonKnobs { volume, bass, treble, intensity: 0.0, speed: 0.5, both }, 0.0))),
        (
            "stage",
            Box::new(move |x, [volume, bass, treble], bright| {
                s.set(&AmpKnobs { volume, treble, middle: 0.5, bass, bright, reverb: 0.0, speed: 0.4, intensity: 0.0 });
                s.block(x, &mut t, 0.0);
            }),
        ),
    ]
}

/// `n` samples of `f(t)` through it.
fn play(amp: &mut Amp, fs: f64, n: usize, k: [f32; 3], other: bool, f: impl Fn(f64) -> f64) -> Vec<f64> {
    (0..n / TICK)
        .flat_map(|i| {
            let mut y = std::array::from_fn(|j| f((i * TICK + j) as f64 / fs) as f32);
            amp(&mut y, k, other);
            y
        })
        .map(f64::from)
        .collect()
}

/// Amplitude of the sine at `f`.
fn line(x: &[f64], f: f64, fs: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let (s, c) = (TAU * f * i as f64 / fs).sin_cos();
        re += v * c;
        im += v * s;
    }
    2.0 * re.hypot(im) / x.len() as f64
}

/// It has been switched on for an hour: no thump when the plug-in opens.
#[test]
fn it_wakes_up_at_rest() {
    for fs in [88_200.0, 96_000.0, 192_000.0] {
        for (name, mut amp) in all(fs) {
            for other in [false, true] {
                let y = play(&mut amp, fs, fs as usize, [0.6, 0.5, 0.5], other, |_| 0.0);
                let peak = y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                assert!(peak < 0.05, "{name} at {fs}: {peak:.4} V out of nothing");
                let end = y[y.len() * 3 / 4..].iter().fold(0.0f64, |m, v| m.max(v.abs()));
                assert!(end < 1e-3, "{name} at {fs}: {end:.5} V do not go away");
            }
        }
    }
}

/// Every knob at either end, and far more than any pickup gives.
#[test]
fn nothing_blows_it_up() {
    let mut rng = super::Rng::new(5);
    let noise: Vec<f64> = (0..4096).map(|_| f64::from(rng.bi())).collect();
    for fs in [88_200.0, 96_000.0, 192_000.0] {
        let third = (fs / 30.0) as usize;
        for (name, mut amp) in all(fs) {
            for corner in 0..16u32 {
                let k = std::array::from_fn(|i| ((corner >> i) & 1) as f32);
                // A burst of noise, a square wave, and quiet again.
                let y = play(&mut amp, fs, 3 * third, k, corner & 8 != 0, |t| {
                    let n = (t * fs).round() as usize;
                    match n / third {
                        0 => 3.0 * noise[n % 4096],
                        1 => 2.0 * (TAU * 110.0 * t).sin().signum(),
                        _ => 0.0,
                    }
                });
                let peak = y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                assert!(y.iter().all(|v| v.is_finite()) && peak < 250.0, "{name} at {fs}, corner {corner}: {peak} V");
            }
            // And it comes to rest again.
            let y = play(&mut amp, fs, 2 * fs as usize, [0.5; 3], false, |_| 0.0);
            let end = y[y.len() - 9600..].iter().fold(0.0f64, |m, v| m.max(v.abs()));
            assert!(end < 2e-3, "{name} at {fs}: still {end:.4} V two seconds later");
        }
    }
}

/// Two tones 110 Hz apart: whatever the amplifier adds falls on multiples of
/// 110 Hz. Anything between them would be aliasing or a solver that does not
/// settle.
#[test]
fn distortion_stays_on_the_grid() {
    let fs = 96_000.0;
    for (name, mut amp) in all(fs) {
        for (volume, a) in [(0.4f32, 0.1f64), (0.8, 0.2)] {
            let n = 96_000usize;
            let y = play(&mut amp, fs, 2 * n, [volume, 0.5, 0.5], false, |t| a * ((TAU * 440.0 * t).sin() + (TAU * 550.0 * t).sin()));
            let y = &y[n..];
            let on = line(y, 440.0, fs).max(line(y, 550.0, fs));
            let off = (1..60).flat_map(|i| [110.0 * f64::from(i) + 37.0, 110.0 * f64::from(i) + 64.0]).map(|f| line(y, f, fs)).fold(0.0, f64::max);
            let rel = 20.0 * (off / on).log10();
            println!("{name}, volume {volume}: {on:.2} V, {rel:.1} dB between the lines");
            assert!(rel < -70.0, "{name}, volume {volume}: {rel:.1} dB off the grid");
        }
    }
}

/// The iron: the small amplifier's bass grows more than its middle does when
/// the string is played harder, and brings an octave with it.
#[test]
fn bass_grows_with_the_level() {
    let fs = 96_000.0;
    let gain = |f: f64, a: f64| {
        let (_, mut amp) = all(fs).into_iter().next().expect("the first one");
        let y = play(&mut amp, fs, 96_000, [0.45, 0.5, 0.5], false, |t| a * (TAU * f * t).sin());
        let y = &y[48_000..];
        (line(y, f, fs) / a, line(y, 2.0 * f, fs) / line(y, f, fs))
    };
    let db = |a: f64, b: f64| 20.0 * (a / b).log10();
    let (soft, loud) = (gain(100.0, 0.002), gain(100.0, 0.05));
    let middle = db(gain(800.0, 0.05).0, gain(800.0, 0.002).0);
    let bass = db(loud.0, soft.0);
    println!("from 2 to 50 mV: {bass:+.2} dB at 100 Hz, {middle:+.2} dB at 800 Hz; octave {:.1} dB", 20.0 * loud.1.log10());
    assert!(bass - middle > 0.7, "{bass:.2} dB at 100 Hz, {middle:.2} at 800");
}

/// Its vibrato bends the pitch, down and up by the same, and hardly touches
/// the loudness.
#[test]
fn the_lagoon_really_bends_the_pitch() {
    let fs = 96_000.0;
    let mut l = Lagoon::new(fs);
    let k = LagoonKnobs { volume: 0.25, bass: 0.5, treble: 0.5, intensity: 1.0, speed: 0.7, both: false };
    let f = 660.0;
    let mut y = Vec::new();
    for i in 0..3 * 96_000 / TICK {
        let mut x = std::array::from_fn(|j| (0.01 * (TAU * f * (i * TICK + j) as f64 / fs).sin()) as f32);
        l.block(&mut x, &k, 0.0);
        y.extend(x.map(f64::from));
    }
    // Phase and level, 4 ms at a time.
    let n = 384;
    let at: Vec<(f64, f64)> = (300..700)
        .map(|w| {
            let (mut re, mut im) = (0.0, 0.0);
            for i in w * n..(w + 1) * n {
                let (s, c) = (TAU * f * i as f64 / fs).sin_cos();
                re += y[i] * s;
                im += y[i] * c;
            }
            (re.hypot(im), im.atan2(re))
        })
        .collect();
    let mut cents = Vec::new();
    for w in at.windows(2) {
        let mut d = w[1].1 - w[0].1;
        d -= TAU * (d / TAU).round();
        cents.push(1200.0 * (1.0 + d / TAU / (n as f64 / fs) / f).log2());
    }
    let (lo, hi) = cents.iter().fold((0.0f64, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    let level = at.iter().map(|a| 20.0 * a.0.log10());
    let swing = level.clone().fold(f64::MIN, f64::max) - level.fold(f64::MAX, f64::min);
    println!("vibrato {lo:.1} to {hi:+.1} cents, level moves {swing:.1} dB");
    assert!(lo < -8.0 && hi > 8.0 && (lo + hi).abs() < 0.5 * (hi - lo), "{lo:.1} to {hi:.1} cents");
    assert!(swing < 6.0, "{swing:.1} dB of tremolo");
}
