//! Offline renderer for listening tests and analysis.
//!
//! lapsteel-render <out.wav> <preset file | default> [script] [seconds] [rate] [key=value …]
//!
//! Scripts: n64 (one key, held), d64 (the key at five velocities), s60-67
//! (one key, slide to another), octave (the recorded gesture: an A6 chord
//! picked near the nut and slid up an octave), aloha (a melody in legato),
//! chords, chimes, phrase, scale, low, idle; or @file, a list of events:
//!   <seconds> <key> <duration> <velocity 0..1>
//!   <seconds> wheel|bend|sustain|chime <value>
//! LAPSTEEL_PROBE=1 prints levels every 100 ms.

use lapsteel::dsp::engine::Engine;
use lapsteel::params::{LapsteelParams, controls_from_preset, set_named};

#[derive(Clone, Copy)]
enum E {
    On(u8, f32),
    Off(u8),
    Pedal(bool),
    Wheel(f32),
    Bend(f32),
    Chime(bool),
}

/// Events written down in a file (see the top of this one).
fn read_events(path: &str) -> Vec<(f64, E)> {
    let mut e = Vec::new();
    for line in std::fs::read_to_string(path).expect("event file").lines() {
        let w: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        if w.len() < 3 {
            continue;
        }
        let num = |i: usize| w[i].parse::<f64>().unwrap_or_else(|_| panic!("number expected: {line}"));
        let t = num(0);
        match w[1] {
            "wheel" => e.push((t, E::Wheel(num(2) as f32))),
            "bend" => e.push((t, E::Bend(num(2) as f32))),
            "sustain" => e.push((t, E::Pedal(num(2) >= 0.5))),
            "chime" => e.push((t, E::Chime(num(2) >= 0.5))),
            _ => {
                let key = num(1) as u8;
                e.push((t, E::On(key, num(3) as f32)));
                e.push((t + num(2), E::Off(key)));
            }
        }
    }
    e.sort_by(|a, b| a.0.total_cmp(&b.0));
    e
}

fn script(name: &str, secs: f64) -> Vec<(f64, E)> {
    let mut e = Vec::new();
    let mut note = |t: f64, d: f64, n: u8, v: f32| {
        e.push((t, E::On(n, v)));
        e.push((t + d, E::Off(n)));
    };
    match name {
        "idle" => {}
        "octave" => {
            for n in [52u8, 54, 57, 61] {
                note(0.35, 0.40, n, 0.85);
            }
            for n in [64u8, 66, 69, 73] {
                note(0.66, secs - 1.6, n, 0.5);
            }
        }
        // "x52,54,57,61": the chord picked, then slid up an octave as in the
        // recordings (still 0.32 s, about 0.95 s on the way).
        s if s.starts_with('x') => {
            let ns: Vec<u8> = s[1..].split(',').map(|n| n.parse().expect("note")).collect();
            for &n in &ns {
                note(0.35, 0.40, n, 0.85);
            }
            for &n in &ns {
                note(0.67, secs - 1.6, n + 12, 0.5);
            }
        }
        "chords" => {
            let p: [&[u8]; 4] = [&[60, 64, 67, 69], &[65, 69, 72], &[62, 65, 69], &[55, 59, 62, 67]];
            let bar = secs / 4.3;
            for (k, ch) in p.iter().enumerate() {
                for &n in *ch {
                    note(0.1 + k as f64 * bar, bar * 1.04, n, 0.72);
                }
            }
        }
        // A bit of everything a pair of hands does: two picked notes, a
        // slide up and back, a chord that slides, a last note left to ring.
        "phrase" => {
            let b = secs / 14.0;
            for (t, d, n, v) in [
                (0.0, 0.9, 60u8, 0.7),
                (1.0, 1.1, 64, 0.65),
                (2.0, 1.1, 67, 0.75),
                (3.0, 1.5, 69, 0.55),
                (3.9, 0.9, 72, 0.6),
                (5.5, 1.6, 57, 0.8),
                (5.5, 1.6, 60, 0.75),
                (5.5, 1.6, 64, 0.75),
                (7.0, 1.8, 62, 0.6),
                (7.0, 1.8, 65, 0.6),
                (7.0, 1.8, 69, 0.6),
                (9.5, 3.0, 67, 0.95),
            ] {
                note(0.1 + t * b, d * b, n, v);
            }
        }
        "chimes" => {
            for (k, n) in [64u8, 67, 72, 76, 74, 72].iter().enumerate() {
                note(0.1 + k as f64 * secs / 6.5, secs / 6.5 * 0.9, *n, 0.75);
            }
        }
        // Aloha ʻOe (Liliʻuokalani, 1878), the chorus: length in eighths, key,
        // and whether the bar slides there from the note before.
        "aloha" => {
            const TUNE: [(f64, u8, bool); 42] = [
                (1.0, 67, false), (1.0, 67, false), (1.0, 66, true),
                (2.0, 64, true), (2.0, 67, true), (1.0, 72, true), (1.0, 64, false), (1.0, 64, false), (1.0, 64, false),
                (2.0, 62, true), (2.0, 67, true), (2.0, 71, true), (1.0, 67, false), (1.0, 67, false),
                (1.0, 66, false), (1.0, 66, false), (1.0, 66, false), (1.0, 67, true), (1.0, 69, true), (1.0, 68, true), (1.0, 69, true), (1.0, 72, true),
                (4.0, 71, true), (3.0, 67, true), (1.0, 66, false),
                (2.0, 64, true), (2.0, 67, true), (3.0, 72, true), (1.0, 64, false),
                (1.0, 62, false), (1.0, 62, false), (1.0, 67, true), (1.0, 67, false), (3.0, 71, true), (1.0, 67, false),
                (3.0, 66, false), (1.0, 67, true), (1.0, 71, true), (2.0, 69, true), (1.0, 66, true),
                (6.0, 67, true), (1.0, 67, false),
            ];
            let b = (secs - 1.0) / TUNE.iter().map(|x| x.0).sum::<f64>();
            let mut t = 0.1;
            for (i, (d, n, slid)) in TUNE.iter().enumerate() {
                // Held into the next note if that one is slid to.
                let over = TUNE.get(i + 1).is_some_and(|x| x.2);
                note(t, d * b * if over { 1.12 } else { 0.92 }, *n, if *slid { 0.6 } else { 0.72 });
                t += d * b;
            }
        }
        "scale" => {
            for (k, n) in [45u8, 52, 57, 60, 64, 67, 72, 76, 81, 86, 91].iter().enumerate() {
                note(0.1 + k as f64 * secs / 11.5, secs / 11.5 * 0.9, *n, 0.7);
            }
        }
        "low" => {
            for (k, n) in [33u8, 38, 40, 45].iter().enumerate() {
                note(0.1 + k as f64 * secs / 4.2, secs / 4.2 * 0.85, *n, 0.8);
            }
        }
        s if s.starts_with('n') && s[1..].parse::<u8>().is_ok() => note(0.1, secs * 0.85, s[1..].parse().unwrap(), 0.75),
        s if s.starts_with('d') && s[1..].parse::<u8>().is_ok() => {
            for (k, v) in [0.15f32, 0.35, 0.55, 0.8, 1.0].iter().enumerate() {
                note(0.1 + k as f64 * secs / 5.2, secs / 5.2 * 0.8, s[1..].parse().unwrap(), *v);
            }
        }
        s if s.starts_with('s') && s.contains('-') => {
            let (a, b) = s[1..].split_once('-').unwrap();
            note(0.1, secs * 0.4, a.parse().unwrap(), 0.8);
            note(secs * 0.35, secs * 0.55, b.parse().unwrap(), 0.6);
        }
        "wheel" => {
            note(0.1, secs * 0.85, 69, 0.8);
            e.push((secs * 0.4, E::Wheel(1.0)));
            e.push((secs * 0.6, E::Wheel(0.0)));
            e.push((secs * 0.7, E::Bend(1.0)));
            e.push((secs * 0.75, E::Bend(0.0)));
        }
        "pedal" => {
            e.push((0.05, E::Pedal(true)));
            for (k, n) in [48u8, 55, 60, 64, 67].iter().enumerate() {
                e.push((0.1 + 0.2 * k as f64, E::On(*n, 0.7)));
                e.push((0.2 + 0.2 * k as f64, E::Off(*n)));
            }
            e.push((secs * 0.8, E::Pedal(false)));
        }
        other => panic!("unknown script {other}"),
    }
    e.sort_by(|a, b| a.0.total_cmp(&b.0));
    e
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (opts, pos): (Vec<String>, Vec<String>) = a.into_iter().partition(|s| s.contains('=') && !s.contains('/'));
    let out = pos.first().cloned().unwrap_or_else(|| "lapsteel.wav".into());
    let preset = pos.get(1).cloned().unwrap_or_else(|| "default".into());
    let name = pos.get(2).cloned().unwrap_or_else(|| "aloha".into());
    let secs: f64 = pos.get(3).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let fs: f64 = pos.get(4).and_then(|s| s.parse().ok()).unwrap_or(48_000.0);
    let mut c = if preset == "default" {
        LapsteelParams::new().controls()
    } else {
        controls_from_preset(&std::fs::read_to_string(&preset).expect("preset file")).expect("preset")
    };
    let mut bar = None;
    for o in &opts {
        let (k, v) = o.split_once('=').unwrap();
        if k == "bar" {
            // Where the hand rests before the first note (fret).
            bar = v.parse::<f32>().ok();
            continue;
        }
        assert!(set_named(&mut c, k, v.parse().expect("number")), "unknown control {k}");
    }
    let ev = name.strip_prefix('@').map_or_else(|| script(&name, secs), read_events);
    let probe = std::env::var("LAPSTEEL_PROBE").is_ok();
    let mut e = Engine::new(fs, lapsteel::SERIAL);
    if let Some(b) = bar {
        e.rest_bar(b, &c);
    }
    let n = (secs * fs) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    let start = std::time::Instant::now();
    let (mut t, mut k, mut next) = (0usize, 0usize, 0.0);
    let _ftz = lapsteel::denormals::NoDenormals::new();
    while t < n {
        while k < ev.len() && (ev[k].0 * fs) as usize <= t {
            match ev[k].1 {
                E::On(n, v) => e.note_on(n, v, 0, &c),
                E::Off(n) => e.note_off(n, 0, &c),
                E::Pedal(p) => e.player.pedal(p),
                E::Wheel(w) => e.player.set_wheel(w),
                E::Bend(b) => e.player.set_bend(0, b, false),
                E::Chime(on) => e.player.set_chime_pedal(on),
            }
            k += 1;
        }
        let end = ev.get(k).map_or(n, |x| ((x.0 * fs) as usize).min(n)).max(t + 1).min(t + 64);
        e.process(&c, &mut l[t..end], &mut r[t..end]);
        t = end;
        if probe && t as f64 / fs >= next {
            eprintln!(
                "t={:5.2} strings {} jack {:.3} V speaker {:.2} V",
                t as f64 / fs,
                (0..8).map(|s| format!("{:6.2}/{:.2}", e.orders[s].pitch, e.levels[s])).collect::<Vec<_>>().join(" "),
                e.probe[0],
                e.probe[1]
            );
            e.probe = [0.0; 2];
            next += 0.1;
        }
    }
    let el = start.elapsed().as_secs_f64();
    let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
    let rms = (l.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / n as f64).sqrt();
    eprintln!("{preset} [{name}]: {secs:.1}s in {el:.2}s ({:.1}x rt) peak {:.1} dBFS rms {:.1} dBFS", secs / el, 20.0 * f64::from(peak).log10(), 20.0 * rms.log10());
    let spec = hound::WavSpec { channels: 2, sample_rate: fs as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(&out, spec).expect("wav");
    for (a, b) in l.iter().zip(&r) {
        w.write_sample(*a).unwrap();
        w.write_sample(*b).unwrap();
    }
    w.finalize().unwrap();
}
