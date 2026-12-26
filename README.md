# Kauaitar

A Hawaiian lap steel guitar as a plug-in: eight strings, a steel bar that slides along them, a pickup or a koa body, four valve amplifiers solved as circuits, and a second loudspeaker at the other end of the hall, all computed while you play. No samples, no captures. AU, VST3, CLAP and standalone, for macOS (Apple Silicon), Windows and Linux (x86_64).

<a class="bmc" href="https://buymeacoffee.com/jardimsonoro" rel="noopener">
    <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me a Coffee" width="217" height="60" loading="lazy">
</a>

![Kauaitar](docs/screenshot.png)

**This file is for whoever maintains the code.** Elsewhere:

| | |
|---|---|
| Installing it, playing it, every control | [docs/MANUAL.md](docs/MANUAL.md) |
| Where each number comes from, what was measured, what was not | [docs/CIRCUIT.md](docs/CIRCUIT.md) |
| What is missing | [ROADMAP.md](ROADMAP.md) |
| Binaries | [Releases](https://github.com/nagualcode/lapsteel/releases) |

## Contents

1. [Build, test, run](#1-build-test-run)
2. [What is where](#2-what-is-where)
3. [Threads](#3-threads)
4. [From MIDI to sound](#4-from-midi-to-sound)
5. [The stages](#5-the-stages)
6. [Speed and memory](#6-speed-and-memory)
7. [The editor](#7-the-editor)
8. [Parameters, presets, saved sessions](#8-parameters-presets-saved-sessions)
9. [How to …](#9-how-to-)
10. [Tests and gates](#10-tests-and-gates)
11. [Releases](#11-releases)
12. [Sharp edges](#12-sharp-edges)

## 1. Build, test, run

Rust stable (edition 2024; built with 1.97) and [truce](https://crates.io/crates/truce) 6.3, which wraps the plug-in formats, the parameters and the window. On Linux also:

```sh
sudo apt-get install pkg-config libasound2-dev libjack-jackd2-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libxcb1-dev libxcb-icccm4-dev libxcb-dri2-0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libgl1-mesa-dev libglu1-mesa-dev \
  libfontconfig1-dev libfreetype6-dev libwayland-dev
```

```sh
# Tests, with the checker that fails on any allocation in the audio thread
cargo test --release --lib --no-default-features --features rt-paranoid

# The plug-in, into target/bundles or straight into the user's plug-in folders
cargo install cargo-truce --version 6.3.0
cargo truce build --vst3 --clap            # macOS: --au2 as well
cargo truce install --vst3 --user

# Standalone; --qwerty-keys plays it from the computer keyboard
# (on Linux only while the pointer is outside the window)
cargo run --release --no-default-features --features standalone --bin kauaitar-standalone -- --qwerty-keys

# No host at all: a preset and a phrase into a WAV file (usage in src/bin/render.rs)
cargo run --release --no-default-features --bin kauaitar-render -- \
  out.wav "factory/Islands/Koa Porch.preset" phrase 9
```

Always test in release mode: the engine is some fifty times slower without optimisation. `--no-default-features` leaves the plug-in formats out, which the tests do not need.

## 2. What is where

```
src/
  lib.rs            the plug-in: MIDI in, host blocks, what the editor gets to see
  params.rs         the 45 parameters; Controls ⇄ parameters ⇄ preset keys; UiShared
  presets.rs        parses the factory presets, which are compiled in (preset_files.rs: generated)
  denormals.rs      flush-to-zero while the audio thread is ours
  dsp/
    engine.rs       the whole chain, one tick at a time. Start reading here
    player.rs       keys → which string, where the bar goes, when it is picked
    bar.rs          how a hand moves: slides, vibrato
    strings.rs      tunings, gauges, tension, stiffness, damping
    string.rs       one string: its state, what happens to it per tick, what touches it
    pack.rs         the loops of 2 or 4 strings, per sample. The hot spot
    simd.rs         four floats at once: SSE2, NEON, or plain arrays
    pickup.rs       flux of a moving string; coil, pots and cable
    body.rs         the koa guitar's body: 48 modes
    mna.rs          small linear circuits by nodal analysis
    valve.rs        triodes and pentodes, as curves of one variable
    output.rs       output transformer with its iron, loudspeaker as a load, push-pull pair
    combo.rs prewar.rs lagoon.rs   three amplifiers, each a whole circuit solved per sample
    stage_amp.rs    the fourth, stage by stage; triode.rs: its preamp tables
    reverb.rs       its springs
    resample.rs     internal rate → host rate
    speaker.rs      cones and microphones, as modes (speaker_data.rs: fitted numbers)
    echo.rs         tape
    space.rs        the hall, and the second loudspeaker in it
    bench.rs        how long each stage takes
    trials.rs       the same trials for every amplifier
  ui/
    mod.rs          the window: one frame
    plan.rs         what goes where in a window of any size
    controls.rs     the drawings one can take hold of
    picture.rs      the strings, the canoe, the island; pick and pickup below
    library.rs      preset line and preset list
    paint.rs        colours, lettering, shapes
    clock.rs        when to paint, and when not to
  bin/render.rs     offline renderer
  tests.rs          the instrument as a host sees it
factory/            the presets, one file each
assets/             lettering (a renamed subset of an open typeface) and its licence
tools/              gen_presets.py, analyze.py, host_check.py
truce.toml          names and codes the hosts know the plug-in by
.github/workflows/release.yml
```

`reference/` is ignored by git on purpose: the papers, patents and recordings that were studied belong to other people and stay out of the repository.

## 3. Threads

```
   host's audio thread            atomics                 GUI thread
 ┌──────────────────────┐   ┌──────────────────┐   ┌──────────────────────┐
 │ Kauaitar::process    │◄──┤ KauaitarParams   │◄──┤ ui::Window::ui       │
 │   Engine::process    │   │   45 parameters  │   │   one frame          │
 │   publish            ├──►│ UiShared         ├──►│                      │
 └──────────────────────┘   │   level, fret,   │   └──────────▲───────────┘
                            │   held, roll …   │              │ "paint"
   host's main thread       └────────┬─────────┘   ┌──────────┴───────────┐
   reset(): Engine::new()            └────────────►│ clock.rs, 30 / s     │
   allocates everything                            └──────────────────────┘
```

- **Audio thread** (`Kauaitar::process`): no allocation, no lock, no I/O, no log. Everything it needs is allocated in `reset()`, tables shared between instances included (they are `LazyLock`s, and the constructors touch them). The `rt-paranoid` feature turns an allocation in there into a failed test.
- **Editor**: never touches the engine. It sets parameters through the host and reads `UiShared`, a handful of relaxed atomics written once per host block. A frame may mix two blocks; nobody can see it.
- **`preset_epoch`** is the one message the other way: the editor adds one when it loads a preset or when Panic is pressed, the audio thread notices and silences the strings.
- **The clock** is a thread of the editor's own. It ends with the window (§7).

## 4. From MIDI to sound

One call of `Kauaitar::process`, in `src/lib.rs`:

1. `params.controls()` copies all parameters into a plain `Controls` struct. The engine knows nothing of the framework; the offline renderer and most tests fill the same struct by hand.
2. Events are taken in order, and the block is rendered up to each of them. Keys on the same sample are one chord and are sorted from the low strings up, whatever order the host lists them in. Both kinds of MIDI arrive: 1.0, and 2.0 with its per-note bend and pressure (also what CLAP note expressions become); MPE is a parameter.
3. `Engine::process(&controls, left, right)` fills any number of samples. Inside, time moves in **ticks**.
4. `publish` stores what the picture shows.

| Constant | Value | What it is |
|---|---|---|
| internal rate | host × 2 below 60 kHz, host × 1 above | strings, circuits, valves |
| `TICK` | 16 internal samples | everything before the decimator is computed a tick at a time; pitch, damping and the bar's position change once per tick, and are drawn straight in between |
| `HOP` | 8 host samples | everything after it |

The result does not depend on the host's block size (tested). A key takes effect at the next tick, at most 8 samples late at 44.1 and 48 kHz (16 above 60 kHz); the decimator's 17.5 samples are reported as latency (18, and none above 60 kHz).

`Engine::block` is one tick, and reads like the signal path:

```
  keys ─► Player::tick ──► per string: pitch, bar speed, palm; strokes that are due
                 │
                 ▼
         SteelString::tick ── what a loop needs for this pitch: delay, all-pass, shelves, gain
                 ▼
         pack::run ────────── 16 samples of up to 4 strings
           │ flux change          │ force on the bridge       │ scrape, through the air
           ▼                      ▼                           ▼
         pickup::Circuit        body::Body ───────────────── + ───── (koa only)
           └──────────┬───────────┘
                      ▼
         volume_pedal ─► amplifier: Combo, Prewar, Lagoon, StageAmp (with its Tank of springs) or none
                      ▼
         ═══════════ Decimator ═══════════  from here on at the host's rate
                      ▼
         Speaker ─► Echo ─► Space ─► DC blocker ─► output level, ceiling ─► left, right
```

**Silence.** With no string moving, no key down and Hum at 0, the engine goes to sleep after half a second and returns zeros. With Hum up, the amplifier idles.

## 5. The stages

What each one models, and why with these values, is in [docs/CIRCUIT.md](docs/CIRCUIT.md); every file starts with the short version. What a maintainer has to know:

**Player** (`player.rs`, `bar.rs`). It decides three things for every key: is it part of a chord (within 60 ms of the first key), does it slide a string that is ringing or pick another one, and which string. One `Finger` per string holds the keys on it, the path of the bar and the state (idle, ringing, blocked). `Player::tick` turns that into one `Order` per string. All chance (timing, intonation, overshoot) comes from a seeded generator: the same notes give the same take. This is the part with the most rules and the fewest formulas. Before changing one, read the tests at the end of the file; each is named after what a player expects.

**Strings** (`strings.rs`, `string.rs`, `pack.rs`). `StringSpec` is the string as sold: gauge by tension, stiffness, losses fitted by three shelves. `SteelString` is one that rings: a digital waveguide of velocity waves in two polarisations. `tick()` does everything that follows from the pitch, once per tick. `pack.rs` does what is left, per sample, for two or four strings side by side; if anything touches a string (a pick, a palm) or it is very short, the pack goes through that tick one sample at a time instead of all sixteen together. The bar is a moving end: the wave that comes back is scaled by the Doppler factor, and no other level correction is needed. `stop()` empties a string, and what was sounding fades in 1.2 ms (`fade()`).

**Circuits, solved** (`valve.rs`, `output.rs`, `combo.rs`, `prewar.rs`, `lagoon.rs`). One function, `one()`, takes a sample from the jack to the loudspeaker's terminals. It goes from stage to stage; in each, the volts that depend on each other within the sample are found together by Newton's method, starting from where they were heading. That start is so good that one round is nearly always enough: if a change makes it two, something is wrong with the change. What to know before touching them:

- A valve is a curve of *one* variable (`Line`, a table), whatever the number of its electrodes. That is what keeps the systems small.
- `State` is everything that remembers. `REST` holds it warmed up, worked out once per process with long steps (`one::<true>`) and then a moment of silence. A new condenser needs its place in `State`, and in `settle()` if what it remembers depends on the sample rate; forget it and the plug-in opens with a thump (`trials.rs` listens for that).
- `Load` in `output.rs` is a linear system of four states with the iron added outside, one sample ahead. `PushPull` puts two valves on it.
- The constants were fitted to measurements ([docs/CIRCUIT.md §13](docs/CIRCUIT.md#13-the-amplifiers-against-measured-ones)). They belong together; do not turn one of them by ear and keep the rest.

**Circuits, sketched** (`mna.rs`, `triode.rs`, `stage_amp.rs`). A linear network is described by its parts and nodes; `Net::build` inverts it when a knob has moved, and a sample is then a small matrix product. A preamp stage is solved on its load line once per process and becomes a table. The output stage has feedback around it: all 16 samples of a tick start from a table of the closed loop and are corrected by two Newton steps, side by side.

**Loudspeakers** (`speaker.rs`). A cone is a list of modes, each a complex number that turns and shrinks; a microphone is a list of weights for them. The numbers in `speaker_data.rs` came out of a fit and mean nothing one by one. They hold at any sample rate: `load()` converts them.

**Afterwards** (`reverb.rs`, `resample.rs`, `echo.rs`, `space.rs`). Delay lines and filters. The springs belong to one amplifier and run at the internal rate. In the hall, `Source` turns a distance into delays and gains, for the amplifier and for the second loudspeaker alike, and `Space` has one late field for both. The last step of the engine is a ceiling at −1 dBFS that turns the level down and does not clip.

**Numbers.** Signals are `f32`. Filters far below the sample rate, slow clocks (tremolo, tape) and all pitch arithmetic are `f64`, because in `f32` they audibly or measurably drift. Subnormals are flushed. `larger` and `smaller` replace `f32::max` and `min` in the loops: one instruction instead of six.

## 6. Speed and memory

Measured on one core of a cloud server (Xeon, 2.1 GHz), 48 kHz, four-note chords unless it says otherwise:

| | Real time | Share of the core |
|---|---|---|
| First Light (Combo) | 33 × | 3.0 % |
| Thirty-Five Feet (Prewar) | 25 × | 4.0 % |
| Low Tide (Lagoon and its vibrato) | 22 × | 4.5 % |
| Western Swing (Stage and springs) | 42 × | 2.4 % |
| Koa Porch (no amplifier) | 55 × | 1.8 % |
| First Light, all eight strings | 24 × | 4.1 % |
| First Light, nothing played, Hum on | 57 × | 1.8 % |
| Nothing played, Hum off | asleep | – |

The amplifiers are most of it: 1.2 % (Combo), 2.0 % (Prewar), 2.0 to 3.5 % (Lagoon) and 0.6 % (Stage) of that core by themselves. 730 KB of memory per instance (about 110 KB more with the echo on), and 1.1 MB more for the first one, for the tables they share. The editor lays out a frame in 0.4–0.5 ms, thirty times a second while something sounds and less than once a second when nothing does.

Why it is fast, so that it stays fast:

- **Ticks.** Every stage gets 16 samples at a time, so its state stays in registers and the compiler can vectorise. A new stage should have a `block(&mut [f32; TICK])`, not a `process(x) -> y`.
- **`pack.rs` spells its vectors out** (`simd::F4`). The compiler does not find them there by itself; elsewhere it does. No fused multiply-add, so Intel and ARM round alike.
- **What does not change is not computed again.** Strings are retuned only when their pitch has moved, circuits rebuilt only when a knob has, and a stage that is `is_still()` is skipped.
- **Tables are shared** by all instances of a process.

Measuring:

```sh
cargo test --release --lib --no-default-features speed         -- --ignored --nocapture   # each stage by itself
cargo test --release --lib --no-default-features engine_memory -- --ignored --nocapture   # Linux
cargo test --release --lib --no-default-features editor_cost   -- --ignored --nocapture
```

and `kauaitar-render` prints how many times faster than real time each render was.

**An optimisation must not change the sound.** Keep the renderer from before the change, render the same phrases with both, and subtract. With the same `f32` arithmetic in another order the rest sits some 80 to 100 dB under the music. If it is louder, something has changed; find out what before deciding that nobody will hear it. This has been done once for the whole engine, and the numbers are in [docs/CIRCUIT.md §12](docs/CIRCUIT.md#12-arithmetic).

## 7. The editor

egui, drawn by wgpu, in immediate mode: `kauaitar_ui` lays the whole window out in every frame. No images; everything is lines and flat shapes.

- **`plan.rs`** is the layout, as a pure function from a window to rectangles. `GROUPS` lists what there is; `plan()` tries every arrangement at every size, and keeps the one that best balances large controls against a large picture. Nothing has a fixed position. If the five groups do not fit, they go behind tabs. The search takes longer than a frame should, so `planned()` keeps the result until the window changes.
- **`controls.rs`**: each control is a `Kind`, and each `Kind` a drawing of what the control does. Whatever the drawing, its name can be dragged up and down; drawings of several parameters have `Handle`s, one red ball per movement. Red means movable, everywhere. `asleep()` knows which controls do nothing with the chosen guitar or amplifier, and those are drawn pale.
- **`picture.rs`** shows the hands and takes no input. It keeps a little memory between frames (`Memory`) for what moves by itself.
- **`paint.rs`** has one `Ground` of colours per guitar. All lettering goes through `text()`, which measures it, cuts it if it must, and keeps it inside the window.
- **`clock.rs`** decides when to paint. The framework paints at every tick of the screen as soon as anybody asks for a repaint *in a while*, so nothing in here may call `request_repaint_after`. A small thread watches `UiShared` instead, and wakes the window when something in it moves. It is joined when the editor is dropped, before a host can unload the library.

You do not need a host to look at it. This renders the window at fourteen sizes, with all three guitars, to `docs/` and `target/sizes/`; look at all of them after a change:

```sh
cargo test --release --lib --no-default-features screenshot -- --ignored --test-threads=1
```

(On Linux without a screen, `xvfb-run -a` in front of it.)

## 8. Parameters, presets, saved sessions

A parameter is a field of `KauaitarParams`. **Its id is a hash of the field's name**, and ids are what hosts save in sessions and automation:

- fields may be reordered, and new ones added, freely;
- **renaming a field breaks every saved session.** The name on the screen is `name = "…"`, and that one may change;
- changing a range changes what saved automation means.

`truce.toml` holds the other names hosts remember: `bundle_id`, `fourcc`, `au_manufacturer`. Never change them after a release either.

Factory presets are `factory/<Category>/<Name>.preset`: a name, a comment, and all 45 values in plain units under the parameters' field names. `tools/gen_presets.py` writes the list that compiles them in. A new instance *is* the first preset, First Light: the defaults in `params.rs` and that file must agree (tested).

## 9. How to …

**… add a parameter.** The compiler and the tests lead you from one step to the next:

1. a field in `KauaitarParams`, with its range, default and format;
2. a field in `Controls` (`engine.rs`) or `Hands` (`player.rs`), filled in `KauaitarParams::controls`, and a line in `set_named` for presets and renderer;
3. a line in `key_id` (`ui/library.rs`);
4. an item in `GROUPS` (`ui/plan.rs`), with an existing `Kind` or a new one;
5. a value in every preset (the count in `presets.rs` has to follow);
6. use it in the engine. If a jump would click, smooth it there (`Smooth`), not in the framework.

**… add a drawing.** A variant of `Kind` in `plan.rs`; an arm in `draw()` in `controls.rs` if it has one value, or in `several()` and `grounds()` if it has more.

**… add a preset.** Copy a file in `factory/`, give it a name, a comment and a `uuid` of its own, run `python3 tools/gen_presets.py`. A test plays all of them, and fails if one is silent or too loud.

**… add a tuning.** `Tuning` in `strings.rs` (open notes, low to high, six to eight of them) and `TuningP` in `params.rs`, in the same order, at the end. Gauges follow from the pitch.

**… add an amplifier.** A file with a `block(&mut [f32; TICK], …)`, volts in and volts out; a variant of `AmpMode`, and of `AmpP`, again at the end; an arm in `Engine::amplifier` with the volts that count as full, and one in `Engine::microphone` for its loudspeaker; its line in `trials.rs`. In the editor: its place in `AMPS`, its drawing, and in `asleep()` the knobs it does not have (all in `ui/controls.rs`). The compiler asks for most of these.

**… find out what a change did to the sound.** `kauaitar-render` before and after; `tools/analyze.py` measures pitch, decay and spectrum of a file.

## 10. Tests and gates

| Gate | What it guards |
|---|---|
| `src/tests.rs` | the plug-in as a host sees it: tuning, slides, chimes, controllers, panic, sleep, state, no clicks when strings are used again, the same result for every block size, nothing above the ceiling, every preset |
| `--features rt-paranoid` | no allocation in the audio thread, and a test that the checker would notice one |
| `--profile checked` | the same tests with overflow checks and debug assertions, which release mode leaves out |
| tests in `dsp/*` | each stage against theory or a measurement: filter corners, valve operating points, volts in the drawings, body modes, string gauges, damping, what the bar is made of, the hall's decay |
| `dsp/trials.rs` | every amplifier: at rest when the plug-in opens, finite whatever it is given, distortion on the harmonic grid |
| tests in `player.rs` | what a key does |
| `src/ui/tests.rs` | the plan fits fifteen windows from 320 × 320 to 2800 × 1900; every parameter has exactly one control; every control and every handle answers the mouse |
| `src/ui/clock.rs` | a window in which nothing moves is not painted |
| `cargo clippy --all-targets --no-default-features` | no warnings |
| `pluginval`, strictness 10 | the VST3, on all three systems in CI (there without its window tests: no screen) |
| `auval -strict` | the Audio Unit, in CI |
| `clap-validator` | the CLAP, by hand |
| `tools/host_check.py` | the built VST3 in a Python host: rates, block sizes, clicks. By hand |

Tests marked `#[ignore]` are measurements and pictures; their comments say how to run them.

## 11. Releases

`.github/workflows/release.yml` tests, builds, validates and packs on macOS, Windows and Linux.

1. Set the version in `Cargo.toml`, build once so that `Cargo.lock` follows, commit, push.
2. Optional rehearsal, which publishes nothing: `gh workflow run release.yml`. The archives are attached to the run.
3. Either `git tag v1.2.3 && git push origin v1.2.3` (the tag has to match `Cargo.toml`), or `gh workflow run release.yml -f publish=true`, which makes the tag itself. When all three systems are done, the release is published with one archive for each.

Do not move a published tag; make a new patch version. The macOS files are signed ad hoc and not notarised, which is why the installer clears the quarantine flag.

## 12. Sharp edges

- **Presets are in `factory/`, not `presets/`.** The build tool copies a folder called `presets` into the host's own preset browser, next to the plug-in's list.
- **`request_repaint_after` paints all the time**, see §7. So does anything in egui that calls it, such as tooltips.
- **After installing a new Audio Unit**, macOS may keep the old one, since the build tool writes the same version into every bundle: `killall -9 AudioComponentRegistrar`, and restart the host.
- **A pack always has two or four strings.** An odd one takes a silent string along. Code in `pack.rs` must not write back the state of a string that is not `active`.
- **`stop()` is not the end of the sound.** Call `fade()` for every string in every tick, sounding or not, or there is a click when a chord takes a ringing string somewhere else.
- **New enum values go last**, in the parameter enums too: sessions save the index. (Automation saves a position between the first and the last value, and does move when one is added: Amp got two in 0.3.0.) The editor shows the amplifiers in an order of its own.
- **A thump on opening** means that something in an amplifier's `State` is not at rest at this sample rate.
- **It was called Lapsteel** until version 0.2.0, and the repository still is. The codes have changed as well: hosts see two different instruments.

## Licence

MIT, Jardim Sonoro. The koa body's resonances were measured on "Ed Noodles 1" by Michael Denyer ([Internet Archive](https://archive.org/details/MichaelDenyerEdNoodles1), CC BY 2.5); no part of the recording is in the plug-in. The lettering is a renamed subset of an open typeface, under the [SIL Open Font License](assets/kauaitar-hand-OFL.txt).
