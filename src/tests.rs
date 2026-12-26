use super::*;
use crate::dsp::engine::{AmpMode, Engine};
use crate::dsp::player::Overlap;
use crate::params::KauaitarParamsParamId as P;
use crate::params::controls_from_preset;
use std::time::Duration;
use truce_test::{InputSource, assert_no_audio_alloc, assertions, driver};

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// A guitar with no human in it: straight out of the jack, no vibrato.
fn plain() -> Controls {
    let mut c = KauaitarParams::new().controls();
    c.amp = AmpMode::Line;
    c.knobs.reverb = 0.0;
    c.room = 0.0;
    c.noise = 0.0;
    c.hands.vib = 0.0;
    c.hands.loose = 0.0;
    c.hands.approach = 0.0;
    c
}

fn render(e: &mut Engine, c: &Controls, seconds: f64) -> Vec<f32> {
    let n = (e.host_rate() * seconds) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    e.process(c, &mut l, &mut r);
    l
}

/// Frequency near `guess` from the phase advance between two windows.
fn pitch(x: &[f32], fs: f64, guess: f64) -> f64 {
    let n = 16_384.min(x.len() - 1024);
    let at = |o: usize, f: f64| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for k in 0..n {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
            let p = std::f64::consts::TAU * f * k as f64 / fs;
            re += w * f64::from(x[o + k]) * p.cos();
            im -= w * f64::from(x[o + k]) * p.sin();
        }
        (re, im)
    };
    let mut f = (0..81).map(|i| guess * (0.98 + 0.0005 * f64::from(i))).max_by(|a, b| {
        let m = |f: f64| {
            let (r, i) = at(0, f);
            r * r + i * i
        };
        m(*a).total_cmp(&m(*b))
    }).unwrap();
    for _ in 0..2 {
        const H: usize = 480;
        let (a, b) = (at(0, f), at(H, f));
        let d = (b.1.atan2(b.0) - a.1.atan2(a.0)) - std::f64::consts::TAU * f * H as f64 / fs;
        let d = d - std::f64::consts::TAU * (d / std::f64::consts::TAU).round();
        f += d * fs / (std::f64::consts::TAU * H as f64);
    }
    f
}

fn cents(f: f64, key: f64) -> f64 {
    1200.0 * (f / (440.0 * 2f64.powf((key - 69.0) / 12.0))).log2()
}

#[test]
fn info_and_buses_are_valid() {
    truce_test::assert_valid_info::<Plugin>();
    truce_test::assert_bus_config_instrument::<Plugin>();
    truce_test::assert_no_duplicate_param_ids::<Plugin>();
    truce_test::assert_param_defaults_match::<Plugin>();
    truce_test::assert_param_normalized_clamped::<Plugin>();
    truce_test::assert_param_normalized_roundtrip::<Plugin>();
    truce_test::assert_au_type_codes_ascii::<Plugin>();
    truce_test::assert_fourcc_roundtrip::<Plugin>();
}

#[test]
fn state_round_trips_and_survives_garbage() {
    truce_test::assert_state_round_trip::<Plugin>();
    truce_test::assert_corrupt_state_no_crash::<Plugin>();
    truce_test::assert_empty_state_no_crash::<Plugin>();
}

/// Every preset key is a parameter, and every parameter a preset key.
#[test]
fn preset_keys_match_the_parameters() {
    let p = KauaitarParams::new();
    let infos = p.param_infos();
    let lib = crate::presets::library();
    assert_eq!(infos.len(), 45);
    for q in lib {
        for (k, _) in &q.values {
            assert!(crate::ui::library::key_id(k).is_some(), "{}: {k}", q.name);
        }
    }
}

/// A plug-in just loaded shows the name of its first preset, because it is
/// that preset.
#[test]
fn a_fresh_instance_is_the_first_preset() {
    let p = KauaitarParams::new();
    let first = &crate::presets::library()[0];
    assert_eq!(first.name, "First Light");
    for (k, v) in &first.values {
        let id: u32 = crate::ui::library::key_id(k).unwrap().into();
        let have = p.get_plain(id).unwrap();
        assert!((have - v).abs() < 1e-3 * v.abs().max(1.0), "{k}: {have} in the plug-in, {v} in the preset");
    }
}

/// Untouched, only the amplifier's own hum and hiss.
#[test]
fn untouched_it_is_quiet() {
    let r = driver!(Plugin).sample_rate(48_000.0).channels(2).block_size(256).duration(Duration::from_millis(1500)).input(InputSource::Silence).run();
    assertions::assert_no_nans(&r);
    let floor = db(rms(&r.output[0][24_000..]));
    assert!(floor < -70.0, "idle floor {floor:.1} dBFS");
}

#[test]
fn a_key_sounds_and_fades() {
    let r = driver!(Plugin)
        .sample_rate(44_100.0)
        .channels(2)
        .block_size(128)
        .duration(Duration::from_millis(4000))
        .script(|s| {
            s.set_param(P::Noise, 0.0);
            s.wait_ms(100);
            s.note_on(64, 0.8);
            s.wait_ms(1500);
            s.note_off(64);
        })
        .run();
    assertions::assert_no_nans(&r);
    let sr = 44_100;
    let on = db(rms(&r.output[0][sr / 4..sr]));
    let late = db(rms(&r.output[0][sr * 7 / 2..sr * 4]));
    assert!(on > -36.0, "too quiet: {on:.1} dBFS");
    assert!(late < on - 45.0, "does not fade under the palm: {on:.1} -> {late:.1}");
}

/// Held keys, across the neck and at three sample rates.
#[test]
fn keys_are_in_tune() {
    let c = plain();
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for key in [38u8, 45, 52, 57, 64, 69, 76, 84, 93] {
            let mut e = Engine::new(fs, SERIAL);
            e.note_on(key, 0.6, 0, &c);
            let x = render(&mut e, &c, 1.6);
            let f = pitch(&x[(fs * 0.7) as usize..], fs, 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0));
            let off = cents(f, f64::from(key));
            assert!(off.abs() < 2.0, "key {key} at {fs}: {off:+.2} cents");
        }
    }
}

/// The point of the instrument: an overlapping key slides the ringing
/// string there, in tune, without a second attack.
#[test]
fn an_overlapping_key_slides() {
    let fs = 48_000.0;
    let mut c = plain();
    c.hands.glide = 0.6;
    let mut e = Engine::new(fs, SERIAL);
    e.note_on(60, 0.8, 0, &c);
    render(&mut e, &c, 0.5);
    let s = e.player.string_of(60);
    e.note_on(67, 0.6, 0, &c);
    e.note_off(60, 0, &c);
    let way = render(&mut e, &c, 0.25);
    assert_eq!(e.player.string_of(67), s, "another string took the key");
    let x = render(&mut e, &c, 1.2);
    let f = pitch(&x[(0.6 * fs) as usize..], fs, 392.0);
    assert!(cents(f, 67.0).abs() < 2.0, "arrived {:+.1} cents off", cents(f, 67.0));
    // No pluck on the way: nothing much louder than the note was.
    let peak = way.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let body = rms(&way);
    assert!(peak < 6.0 * body, "a second attack: peak {peak}, rms {body}");
}

/// Sliding up an octave halves the string: the same displacement on half
/// the length, half the energy (E/f stays), so the level hardly moves.
#[test]
fn a_slide_keeps_the_note_alive() {
    let fs = 48_000.0;
    let mut c = plain();
    c.hands.glide = 0.4;
    c.age = 0.0;
    let mut e = Engine::new(fs, SERIAL);
    e.note_on(57, 0.8, 0, &c);
    render(&mut e, &c, 0.4);
    let before = db(rms(&render(&mut e, &c, 0.1)));
    e.note_on(69, 0.6, 0, &c);
    render(&mut e, &c, 0.5);
    let after = db(rms(&render(&mut e, &c, 0.1)));
    assert!((after - before).abs() < 9.0, "{before:.1} -> {after:.1} dB");
}

/// Palm harmonics: the key sounds where it is written, from a string
/// stopped an octave lower, and only the even partials survive.
#[test]
fn chimes_ring_an_octave_above_the_bar() {
    let fs = 48_000.0;
    let mut c = plain();
    c.hands.chime = true;
    let mut e = Engine::new(fs, SERIAL);
    e.note_on(76, 0.8, 0, &c);
    let x = render(&mut e, &c, 1.0);
    let x = &x[(0.3 * fs) as usize..];
    let level = |f: f64| {
        let n = 24_000;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (k, v) in x[..n].iter().enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
            let p = std::f64::consts::TAU * f * k as f64 / fs;
            re += w * f64::from(*v) * p.cos();
            im += w * f64::from(*v) * p.sin();
        }
        20.0 * (re * re + im * im).sqrt().max(1e-12).log10()
    };
    let f0 = 659.255;
    assert!(level(f0) > level(0.5 * f0) + 30.0, "written {:.0} dB, octave below {:.0} dB", level(f0), level(0.5 * f0));
}

#[test]
fn wheel_bends_and_pedals_do_their_jobs() {
    let fs = 48_000.0;
    let c = plain();
    // Pitch bend: the whole bar, two semitones by default.
    let mut e = Engine::new(fs, SERIAL);
    e.note_on(64, 0.7, 0, &c);
    render(&mut e, &c, 0.3);
    e.player.set_bend(0, 1.0, false);
    let x = render(&mut e, &c, 1.0);
    let f = pitch(&x[24_000..], fs, 370.0);
    assert!(cents(f, 66.0).abs() < 2.0, "{:+.1}", cents(f, 66.0));
    // One key alone (per-note bend).
    let mut e = Engine::new(fs, SERIAL);
    e.note_on(64, 0.7, 0, &c);
    e.player.set_key_bend(64, -1.0);
    let x = render(&mut e, &c, 1.2);
    let f = pitch(&x[28_000..], fs, 311.0);
    assert!(cents(f, 63.0).abs() < 2.0, "{:+.1}", cents(f, 63.0));
    // Sustain keeps a released key ringing; letting go stops it.
    let mut e = Engine::new(fs, SERIAL);
    e.player.pedal(true);
    e.note_on(64, 0.7, 0, &c);
    render(&mut e, &c, 0.3);
    e.note_off(64, 0, &c);
    let held = rms(&render(&mut e, &c, 0.3));
    e.player.pedal(false);
    render(&mut e, &c, 0.4);
    let gone = rms(&render(&mut e, &c, 0.1));
    assert!(gone < 0.02 * held, "{held} -> {gone}");
}

/// Over MIDI: expression is the volume pedal, CC 67 plays chimes, CC 1
/// shakes the bar.
#[test]
fn controllers_reach_the_guitar() {
    let run = |pedal: &'static [f32]| {
        let r = driver!(Plugin)
            .sample_rate(48_000.0)
            .channels(2)
            .block_size(64)
            .duration(Duration::from_millis(900))
            .script(move |s| {
                s.set_param(P::Amp, 2.0);
                s.set_param(P::Room, 0.0);
                s.set_param(P::Far, 0.0);
                for v in pedal {
                    s.cc(11, *v);
                }
                s.note_on(64, 0.8);
            })
            .run();
        assertions::assert_no_nans(&r);
        db(rms(&r.output[0][12_000..40_000]))
    };
    let (open, half) = (run(&[1.0]), run(&[0.5]));
    assert!((open - half - 12.0).abs() < 1.5, "pedal half way: {:.1} dB", half - open);
    // Hosts that begin by sending zeros do not mute the guitar; a player
    // who closes the pedal does.
    assert!((run(&[0.0]) - open).abs() < 0.5);
    assert!(run(&[1.0, 0.0]) < open - 40.0);
}

#[test]
fn panic_silences_everything_at_once() {
    let r = driver!(Plugin)
        .sample_rate(48_000.0)
        .channels(2)
        .block_size(64)
        .duration(Duration::from_millis(1600))
        .script(|s| {
            s.set_param(P::Echo, 0.8);
            s.set_param(P::Room, 1.0);
            s.set_param(P::Noise, 0.0);
            s.cc(64, 1.0);
            for n in [48, 55, 60, 64, 67] {
                s.note_on(n, 1.0);
            }
            s.wait_ms(1000);
            s.cc(120, 0.0);
            s.wait_ms(580);
        })
        .run();
    assertions::assert_no_nans(&r);
    let sr = 48_000;
    let before = rms(&r.output[0][sr * 8 / 10..sr]);
    let after = r.output[0][sr + sr / 50..sr + sr / 4].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(before > 0.005, "nothing sounding before the panic");
    assert!(after < 1e-4, "still sounding after it: {after}");
}

#[test]
fn process_is_allocation_free() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    truce_core::rt::set_check_dealloc(true);
    assert_no_audio_alloc(|| {
        driver!(Plugin)
            .duration(Duration::from_millis(520))
            .script(|s| {
                s.cc(64, 1.0);
                for n in [48, 55, 60, 64] {
                    s.note_on(n, 0.9);
                }
                s.set_param(P::Glide, 0.1);
                s.set_param(P::Echo, 0.7);
                s.set_param(P::EchoTime, 0.5);
                s.set_param(P::PickupAt, 120.0);
                s.set_param(P::Age, 0.9);
                s.wait_ms(60);
                for n in [53, 60, 65, 69] {
                    s.note_on(n, 0.7);
                }
                s.cc(1, 1.0);
                s.pitch_bend(0.7);
                s.set_param(P::Amp, 1.0);
                s.set_param(P::Reverb, 0.9);
                s.wait_ms(60);
                s.cc(64, 0.0);
                s.set_param(P::Tuning, 6.0);
                s.note_on(70, 1.0);
                s.set_param(P::Build, 2.0);
                s.set_param(P::Chime, 1.0);
                s.set_param(P::Steel, 2.0);
                s.note_on(72, 0.8);
                s.wait_ms(60);
                // The other two amplifiers, both jacks, a vibrato that comes
                // on, and somebody walking off with the second loudspeaker.
                for (amp, jack) in [(3.0, 0.0), (3.0, 1.0), (4.0, 0.0), (4.0, 1.0)] {
                    s.set_param(P::Amp, amp);
                    s.set_param(P::Jack, jack);
                    s.set_param(P::Tremolo, amp - 3.0);
                    s.set_param(P::Mic, 0.5 * jack);
                    s.set_param(P::Far, 1.0 - 0.5 * jack);
                    s.set_param(P::FarAt, 5.0 * amp);
                    s.wait_ms(30);
                }
                s.set_param(P::Amp, 2.0);
                s.set_param(P::A4, 452.0);
                s.set_param(P::Overlap, 1.0);
                for n in 40..60 {
                    s.note_on(n, 0.5);
                }
                s.cc(120, 0.0);
                s.wait_ms(40);
            })
            .run()
    });
    truce_core::rt::set_check_dealloc(false);
}

/// The gate above is only worth something if it can fail.
#[test]
fn the_rt_checker_catches_an_allocation() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    truce_test::assert_audio_alloc(|| {
        let _rt = truce_core::rt::RtSection::enter();
        std::hint::black_box(vec![0u8; 64]);
    });
}

#[test]
fn extreme_settings_stay_finite_and_bounded() {
    for (hi, amp, build) in [(true, 0.0, 0.0), (true, 1.0, 1.0), (true, 2.0, 2.0), (false, 0.0, 2.0), (false, 1.0, 0.0)] {
        let r = driver!(Plugin)
            .sample_rate(48_000.0)
            .channels(2)
            .duration(Duration::from_millis(3000))
            .script(move |s| {
                let infos = KauaitarParams::new().param_infos();
                for i in &infos {
                    if [P::Amp, P::Build, P::Tuning, P::Overlap, P::Chime, P::Mpe].iter().all(|q| u32::from(*q) != i.id) {
                        s.set_param(i.id, i.range.denormalize(if hi { 1.0 } else { 0.0 }));
                    }
                }
                s.set_param(P::Amp, amp);
                s.set_param(P::Build, build);
                s.cc(64, 1.0);
                s.cc(1, 1.0);
                for n in (0..128u8).step_by(3) {
                    s.note_on(n, 1.0);
                    s.wait_ms(8);
                }
                s.pitch_bend(1.0);
                s.set_param(P::Overlap, 1.0);
                for n in (1..128u8).step_by(3) {
                    s.note_on(n, 1.0);
                }
                s.wait_ms(900);
            })
            .run();
        assertions::assert_no_nans(&r);
        assertions::assert_peak_below(&r, 1.0);
    }
}

#[test]
fn every_preset_parses_sounds_and_stays_bounded() {
    let mut count = 0;
    for cat in std::fs::read_dir("factory").unwrap() {
        for file in std::fs::read_dir(cat.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            let c = controls_from_preset(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let mut e = Engine::new(48_000.0, SERIAL);
            for n in [52u8, 57, 60, 64] {
                e.note_on(n, 0.8, 0, &c);
            }
            let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
            let mut peak = 0.0f32;
            for k in 0..220 {
                if k == 90 {
                    for n in [57u8, 62, 65, 69] {
                        e.note_on(n, 0.7, 0, &c);
                    }
                }
                e.process(&c, &mut l, &mut r);
                for s in l.iter().chain(&r) {
                    assert!(s.is_finite() && s.abs() <= 1.0, "{}", path.display());
                    peak = peak.max(s.abs());
                }
            }
            assert!(peak > 0.03, "{} is silent ({peak})", path.display());
            count += 1;
        }
    }
    assert!(count >= 20);
}

/// The output does not depend on how the host slices time.
#[test]
fn block_size_does_not_matter() {
    let c = KauaitarParams::new().controls();
    let fs = 48_000.0;
    let run = |sizes: &[usize]| {
        let mut e = Engine::new(fs, SERIAL);
        e.note_on(60, 0.8, 0, &c);
        e.note_on(64, 0.8, 0, &c);
        let mut out = Vec::new();
        let mut k = 0;
        while out.len() < 48_000 {
            let n = sizes[k % sizes.len()].min(48_000 - out.len());
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            e.process(&c, &mut l, &mut r);
            out.extend_from_slice(&l);
            k += 1;
        }
        out
    };
    let a = run(&[512]);
    for sizes in [&[32usize][..], &[2048], &[1, 7, 64, 333, 1024, 3]] {
        assert!(a == run(sizes), "blocks of {sizes:?} differ");
    }
}

/// With nothing ringing and no hum, the engine stops and gives exact
/// zeros; a key wakes it at once.
#[test]
fn a_silent_guitar_sleeps_and_wakes_on_a_key() {
    let fs = 48_000.0;
    let mut c = KauaitarParams::new().controls();
    c.noise = 0.0;
    let mut e = Engine::new(fs, SERIAL);
    e.note_on(64, 0.7, 0, &c);
    render(&mut e, &c, 0.5);
    assert!(!e.is_asleep(), "asleep under a held key");
    e.note_off(64, 0, &c);
    render(&mut e, &c, 9.0);
    assert!(e.is_asleep(), "still simulating nine seconds after the release");
    assert!(render(&mut e, &c, 0.01).iter().all(|v| *v == 0.0));
    e.note_on(67, 0.7, 0, &c);
    let peak = render(&mut e, &c, 0.2).iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.02, "no sound after waking: {peak}");
}

/// Played harder, a string is brighter and starts sharper.
#[test]
fn harder_picking_is_brighter_and_sharper() {
    let fs = 48_000.0;
    let c = plain();
    let run = |v: f32| {
        let mut e = Engine::new(fs, SERIAL);
        e.note_on(57, v, 0, &c);
        let x = render(&mut e, &c, 0.8);
        let x = &x[2_400..];
        let mut hp = crate::dsp::HighPass::new(2500.0, fs);
        let mut top = x[..12_000].to_vec();
        for t in top.chunks_exact_mut(8) {
            hp.block::<8>(t.try_into().unwrap());
        }
        (db(rms(&top)) - db(rms(&x[..12_000])), cents(pitch(x, fs, 220.0), 57.0))
    };
    let (soft, hard) = (run(0.3), run(1.0));
    assert!(hard.0 > soft.0 + 1.0, "brightness {:.1} -> {:.1} dB", soft.0, hard.0);
    assert!(hard.1 > soft.1 + 1.0, "pitch {:+.1} -> {:+.1} cents", soft.1, hard.1);
}

/// Too much level is turned down, not squared off: a chord far over the
/// ceiling keeps its waveform.
#[test]
fn the_ceiling_does_not_distort() {
    let fs = 48_000.0;
    let c = plain();
    let run = |output: f32| {
        let mut c = c;
        c.output_db = output;
        let mut e = Engine::new(fs, SERIAL);
        for n in [57u8, 60, 64, 69] {
            e.note_on(n, 1.0, 0, &c);
        }
        render(&mut e, &c, 0.6);
        render(&mut e, &c, 0.5)
    };
    let (quiet, loud) = (run(-24.0), run(12.0));
    let peak = loud.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((0.7..0.9).contains(&peak), "not at the ceiling: {peak}");
    // The same waveform, up to a slowly moving gain.
    let mut worst = 0.0f32;
    for (a, b) in quiet.chunks(960).zip(loud.chunks(960)) {
        let ab: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let aa: f32 = a.iter().map(|x| x * x).sum();
        let bb: f32 = b.iter().map(|x| x * x).sum();
        worst = worst.max(1.0 - ab * ab / (aa * bb));
    }
    assert!(worst < 0.005, "distortion {:.1} dB", 10.0 * worst.log10());
}

/// Every string can be reused at any moment without a click: no sample
/// jumps further than the pick itself makes it.
#[test]
fn reusing_a_string_does_not_click() {
    let fs = 48_000.0;
    let mut c = plain();
    c.hands.overlap = Overlap::Pick;
    c.hands.block = 3.0;
    let mut e = Engine::new(fs, SERIAL);
    let mut out = Vec::new();
    for key in (0..40u32).map(|k| 48 + (k * 7 % 30) as u8) {
        e.note_on(key, 0.7, 0, &c);
        out.extend(render(&mut e, &c, 0.031));
        e.note_off(key, 0, &c);
        out.extend(render(&mut e, &c, 0.013));
    }
    let step = out.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let mut e = Engine::new(fs, SERIAL);
    let mut fresh = 0.0f32;
    for k in 0..30u8 {
        e.panic();
        e.note_on(48 + k, 0.7, 0, &c);
        fresh = render(&mut e, &c, 0.05).windows(2).fold(fresh, |m, w| m.max((w[1] - w[0]).abs()));
    }
    assert!(step < 3.0 * fresh, "largest step {step}, a pick makes {fresh}");
}

/// A strummed chord takes ringing strings somewhere else: each is let go of
/// at once and picked a moment later. In between it fades, it is not cut.
#[test]
fn strings_waiting_for_the_strum_do_not_click() {
    let fs = 48_000.0;
    let mut c = plain();
    c.hands.overlap = Overlap::Pick;
    c.hands.block = 3.0;
    c.hands.strum = 0.06;
    // Third differences: the notes hardly show in them, a corner does.
    let click = |x: &[f32]| x.windows(4).fold(0.0f32, |m, w| m.max((w[3] - w[0] - 3.0 * (w[2] - w[1])).abs()));
    let (mut worst, mut lifted) = (0.0f32, 0);
    for shift in 0..8u8 {
        let mut e = Engine::new(fs, SERIAL);
        // Every string rings …
        let all = [50, 53, 57, 60, 62, 65, 69, 72];
        for k in all {
            e.note_on(k, 0.8, 0, &c);
        }
        let before = render(&mut e, &c, 1.2 + 0.0007 * f64::from(shift));
        for k in all {
            e.note_off(k, 0, &c);
        }
        // … and four of them are wanted elsewhere.
        for k in [55, 59, 62, 67] {
            e.note_on(k + shift % 3, 0.8, 0, &c);
        }
        // The first stroke needs two milliseconds to pull its string.
        let mut after = before[before.len() - 3..].to_vec();
        for _ in 0..96 / 8 {
            after.extend(render(&mut e, &c, 8.0 / fs));
            lifted += e.player.lift.iter().filter(|l| **l).count();
        }
        worst = worst.max(click(&after) / click(&before[before.len() - 4800..]));
        eprintln!("{shift}: {:.5} against {:.5}, {lifted} lifted", click(&after), click(&before[before.len() - 4800..]));
    }
    assert!(lifted > 16, "only {lifted} strings were let go of");
    assert!(worst < 1.5, "letting go makes a corner {worst:.1} times what the strings do by themselves");
}

/// What a player sees after a chord: used by the pictures below.
fn pose(params: &KauaitarParams, frets: &[(usize, f32, f32)], sustain: bool) {
    let ui = &params.ui;
    let mut held = 0u32;
    for s in 0..NS {
        store_f32(&ui.level[s], 0.0);
        store_f32(&ui.fret[s], 5.0);
    }
    for &(s, fret, mm) in frets {
        store_f32(&ui.level[s], mm);
        store_f32(&ui.fret[s], fret);
        held |= 1 << s;
    }
    ui.held.store(held, Ordering::Relaxed);
    ui.sustain.store(u32::from(sustain), Ordering::Relaxed);
}

fn load(params: &KauaitarParams, name: &str) {
    let preset = crate::presets::library().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no preset {name}"));
    for (k, v) in &preset.values {
        params.set_plain(crate::ui::library::key_id(k).unwrap().into(), *v);
    }
}

fn shoot(path: &str, params: &Arc<KauaitarParams>, w: u32, h: u32) {
    let mut editor = Kauaitar::editor(params.clone());
    editor.set_scale_factor(2.0);
    assert!(editor.set_size(w, h) || (w, h) == (ui::WINDOW_W, ui::WINDOW_H), "{w}x{h} refused");
    let (px, pw, ph) = editor.screenshot(params.clone()).expect("the editor renders headless");
    truce_test::save_png(std::path::Path::new(path), &px, pw, ph);
}

/// Renders the editor for the README.
/// `cargo test --release --lib screenshots -- --ignored`
#[test]
#[ignore = "writes PNGs for a visual check"]
fn screenshots() {
    std::fs::create_dir_all("docs").unwrap();
    let params = Arc::new(KauaitarParams::new());
    load(&params, "Thirty-Five Feet");
    pose(&params, &[(3, 9.0, 0.30), (4, 9.0, 0.22), (5, 9.0, 0.34), (6, 9.0, 0.16)], false);
    shoot("docs/screenshot.png", &params, ui::WINDOW_W, ui::WINDOW_H);
    load(&params, "Koa Porch");
    pose(&params, &[(2, 5.0, 0.25), (3, 5.0, 0.2), (4, 5.0, 0.3)], true);
    shoot("docs/screenshot-koa.png", &params, ui::WINDOW_W, ui::WINDOW_H);
    load(&params, "Western Swing");
    pose(&params, &[(4, 12.0, 0.30), (5, 12.0, 0.35), (6, 11.0, 0.25)], false);
    shoot("docs/screenshot-plank.png", &params, ui::WINDOW_W, ui::WINDOW_H);
}

/// `cargo test --release --lib screenshot_sizes -- --ignored`, then look at
/// every picture in target/sizes.
#[test]
#[ignore = "writes PNGs for a visual check"]
fn screenshot_sizes() {
    std::fs::create_dir_all("target/sizes").unwrap();
    let params = Arc::new(KauaitarParams::new());
    let guitars = ["Low Tide", "Western Swing", "Koa Porch"];
    for (i, (name, w, h)) in [
        ("default", ui::WINDOW_W, ui::WINDOW_H),
        ("small", 480, 380),
        ("laptop", 960, 560),
        ("narrow-tall", 600, 1000),
        ("square", 900, 900),
        ("panel", 1400, 420),
        ("hd", 1920, 1080),
        ("ipad-landscape", 1180, 820),
        ("ipad-portrait", 820, 1180),
        ("phone-portrait", 480, 900),
        ("phone-landscape", 852, 393),
    ]
    .into_iter()
    .enumerate()
    {
        load(&params, guitars[i % 3]);
        match i % 3 {
            0 => pose(&params, &[(3, 9.0, 0.30), (4, 9.0, 0.22), (5, 8.0, 0.34)], false),
            1 => pose(&params, &[(5, 12.0, 0.40), (3, 12.0, 0.1)], false),
            _ => pose(&params, &[(0, 7.0, 0.3), (3, 7.0, 0.2), (4, 7.0, 0.3)], true),
        }
        shoot(&format!("target/sizes/{name}.png"), &params, w, h);
    }
    crate::ui::tests::OPEN.store(true, Ordering::Relaxed);
    for (name, w, h) in [("list", ui::WINDOW_W, ui::WINDOW_H), ("list-small", 480, 380), ("list-tall", 600, 1000)] {
        shoot(&format!("target/sizes/{name}.png"), &params, w, h);
    }
    crate::ui::tests::OPEN.store(false, Ordering::Relaxed);
}

/// Private memory of an engine that has played a chord, KB (Linux only).
/// One case per run, since freed memory would be used again:
/// `RATE=48000 ECHO=0 cargo test --release --lib --no-default-features engine_memory -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn engine_memory() {
    let private = || -> usize {
        let s = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
        s.lines().find_map(|l| l.strip_prefix("Private_Dirty:")).and_then(|l| l.trim().trim_end_matches(" kB").trim().parse().ok()).unwrap_or(0)
    };
    let var = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let rate = var("RATE", 48_000.0);
    let mut c = KauaitarParams::new().controls();
    c.echo = var("ECHO", 0.0) as f32;
    let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    let mut play = || {
        let mut e = Engine::new(rate, SERIAL);
        for k in [60, 64, 67, 69] {
            e.note_on(k, 0.8, 0, &c);
        }
        for _ in 0..(rate / 512.0) as usize {
            e.process(&c, &mut l, &mut r);
        }
        e
    };
    let mut all: Vec<Engine> = Vec::with_capacity(64);
    let zero = private();
    all.push(play());
    let one = private();
    all.extend((0..40).map(|_| play()));
    println!("{rate} Hz, echo {}: the first {} KB, each further one {} KB", c.echo, one - zero, (private() - one) / 40);
}
