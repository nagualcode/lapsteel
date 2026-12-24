# Lapsteel

*A guitar with no frets and no left-hand fingering, played flat on the knees with a heavy steel bar. It weeps because you move.*

<a class="bmc" href="https://buymeacoffee.com/jardimsonoro" rel="noopener">
    <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me a Coffee" width="217" height="60" loading="lazy">
</a>

AU · VST3 · CLAP · standalone. macOS (Apple Silicon), Windows and Linux (x86_64).

![Lapsteel](docs/screenshot.png)

## What is it, exactly?

The Hawaiian steel guitar, computed while you play it. There are no samples in here. There are eight strings, and each one is a wave running back and forth between a bridge and a steel bar. When the bar moves, the string gets shorter with the wave still in it. That is the slide. It is not a pitch bend; nothing is bent, there is simply less guitar.

Around that: picks of flesh, nail, plastic or steel that pull a string a millimetre or two and let go of it; a palm that stops it, or touches the middle of it and leaves only the chime; the hum of the bar over the windings of the low strings; a magnet and a coil four and a half centimetres from the bridge, or a hollow koa box and a microphone; a five-watt amplifier of the sort that was sold in the same case, or a large clean one for when the drummer arrives.

Most of the work went into the hand, though. A lap steel is a string and a person, and the person is the difficult part. So we took recordings of real ones and measured the person: how long an octave takes when nobody is in a hurry (0.9 seconds; a semitone takes a third of one), the curve the hand follows on the way, when the vibrato starts, how fast it is and how far it goes. Your keyboard sends the notes. The hand is included, and so is a control for how good an evening it is having.

What was measured, what was taken from books and patents, and what we made up is written down, line by line, in [docs/CIRCUIT.md](docs/CIRCUIT.md).

## Installing

Archives are on the [releases page](https://github.com/nagualcode/lapsteel/releases). If the page is empty, the varnish is still drying: see *Building from source*.

| System | What to do |
|---|---|
| macOS | Unzip, run `./install.sh` (or copy `Lapsteel.component` / `.vst3` / `.clap` into `~/Library/Audio/Plug-Ins/…`). If macOS objects to an unsigned stranger: `xattr -cr ~/Library/Audio/Plug-Ins/Components/Lapsteel.component` |
| Windows | Copy `Lapsteel.vst3` to `C:\Program Files\Common Files\VST3` and/or `Lapsteel.clap` to `C:\Program Files\Common Files\CLAP` |
| Linux | Copy `Lapsteel.vst3` to `~/.vst3` and/or `Lapsteel.clap` to `~/.clap` |

In Ableton Live it appears under Plug-ins → Jardim Sonoro → Lapsteel. There is also a standalone application, for verandas.

## First light (in five minutes)

1. Load it. You get **First Light**: cast aluminium, C6 tuning, small amplifier, small room, clear night.
2. Press a C and keep it down. After a third of a second the hand starts to rock. That is vibrato, not nerves.
3. Without letting go, press the G above it. Nothing is picked; the string slides there. Let go of the G and it slides back to the C you are still holding.
4. Do it again, harder. Above velocity 102 the string is picked as it lands.
5. Press a chord, hold it, press another chord on top. Every string goes to its nearest new note without crossing its neighbour, the way a straight bar would take them.
6. Let go. A palm comes down. **Block** decides how politely.
7. Push the mod wheel. The hand gets emotional. The pitch wheel leans the whole bar.
8. Hold the soft pedal (CC 67) and play. Those are palm harmonics, which steel players call chimes.
9. Set **Guitar** to **Koa**. It gets late in the afternoon.

## The picture

You are looking across the strings at the bay, bass strings nearest, as the player sees them.

- **The moon is the bar.** It stands over the fret, and its light falls on each string where that string is stopped. Ask for a chord no straight bar could hold and the path of light bends. A real one would not. Do not try it with a real one.
- **A string that sounds is a wave** between the light and the shore. Its size is the motion over the pickup.
- **A drop in the water** is a pick, at the pick position.
- **The boats** are the fret markers: 3, 5, 7, 9, 12, 15, 17, 19, 21, 24.
- **The hour** is the guitar: night for the aluminium one, dusk for the plank, late sun for koa.

![Koa](docs/screenshot-koa.png)

## The panel, explained

Drag a knob up or down, hold Shift for small print, double-click for the default. The window takes any size; small ones show one group at a time.

**Bar** (moonlight): the left hand.

| Control | What it does |
|---|---|
| Overlap | **Slide**: a key pressed over a held one takes the nearest ringing string along, up to an octave; further than that it is picked on a string of its own, so a bass note held under a melody stays where it is. **Pick**: every key gets a string and a pick of its own. |
| Glide | Time for an octave. Shorter slides take less, by the law we measured, not in proportion. |
| Vibrato, Rate, Delay | Width in cents either side at the twelfth fret, speed, and how long the hand waits. The bar's travel is what is constant, so the same hand sounds wider up the neck. |
| Scoop | How far from the note a picked note starts. Out of silence it comes from below. |
| Bend | Range of the pitch wheel, 1 to 12 semitones. |
| Noise | The bar over the windings. 100% is as recorded. |
| Ghost | The string has another end, behind the bar. Players keep a finger on it. This lifts the finger. |
| Loose | Intonation, timing, overshoot. 0 is a machine, 100% a long evening. |
| MPE | One channel per note: bend, pressure (vibrato) and CC 74 (pick position) for each. |

**Picks** (hibiscus): the right hand.

| Control | What it does |
|---|---|
| Place | Pick to bridge, in millimetres. Close is thin and bright, far is round. |
| Pick | Flesh, nail, plastic, steel. |
| Touch | How much velocity matters, for loudness and for brightness. |
| Block | How long a released string takes to die under the palm. Up at 3 s the palm has gone for a drink. |
| Strum | Time between the strings of a chord. |
| Re-pick | Overlapping keys struck harder than this are picked too. All the way up: never. |
| Chime | Every note a palm harmonic. |

**Guitar** (palm): what lies on the knees.

| Control | What it does |
|---|---|
| Pan / Plank / Koa | Cast aluminium with a wide magnet; solid wood with a narrow one; a hollow box with a microphone and no pickup at all. |
| Tuning | C6, A6, C#m7, B11, high bass A, high bass G, open D, open E. It changes which string plays a note, and so its colour. Any note plays in any tuning. |
| Strings | New, played in, dull, rusty. |
| Pickup | Pickup to bridge, in millimetres. No luthier will let you do this. |
| Tone | The guitar's own knob, with the coil and the cable it is wired to. |
| Pitch | 415 to 466 Hz. |

**Amp** (lagoon): from the jack to the room.

| Control | What it does |
|---|---|
| Combo / Stage / Line | One small valve and an eight-inch speaker; a big clean amplifier with two twelves; no amplifier. |
| Volume, Treble, Middle, Bass, Bright | The amplifier's own. Middle and Bright exist only on the big one. |
| Trem, Speed | Tremolo. |
| Mic | From the dust cap (bright) to the edge of the cone (dark). |
| Pedal | The volume pedal, before the amplifier, as steel players have it (also CC 11). |
| Swell | The pedal opens by itself after each fresh note. |
| Spring, Echo, Time, Room | Springs, tape, and four walls. |
| Hum | Hum and hiss. At 0 the plug-in goes to sleep when you do. |
| Output | Final level. |

**Panic**, or MIDI CC 120, stops everything at once.

## From the keyboard

| MIDI | Hand |
|---|---|
| Overlapping notes | slide |
| Velocity | how hard the pick pulls, and how bright |
| Mod wheel (CC 1), aftertouch | more vibrato |
| Pitch wheel | the bar leans |
| CC 11, CC 2 | volume pedal |
| CC 64 | sustain: released keys ring on, new ones are picked on other strings |
| CC 67 | chimes |
| Per-note bend and pressure (MIDI 2.0, CLAP), MPE | one string at a time |

## The presets

They live inside the plug-in, behind the name at the top.

| Category | Presets |
|---|---|
| Islands | First Light, Shellac, Koa Porch, Hotel Terrace, Chimes at Six, Slack Tide |
| Dance Hall | Western Swing, Last Waltz Home, Neon Tremolo, Tic-Tac |
| Juke | Bottleneck Cousin, Hot Combo, Sunday Fire, Rust |
| Far Out | Slow Comet, Behind the Bar, Saw Player, Cargo |
| Studio | Straight In, Ten Fingers, Bare Hands |

Another preset is another guitar on the lap: nothing rings on from the last one.

## Observations (recipes)

- **The postcard:** Hotel Terrace, a melody in thirds, every other note overlapped, the wheel only on the long ones.
- **1930:** Shellac, one voice, slide into everything.
- **Western swing:** Western Swing, C6, four-note chords; slide each one up a semitone into the beat.
- **Crying on the and of three:** Last Waltz Home, swell short, hold the third of the chord and slide it from the second.
- **Sunday, second hour:** Sunday Fire, one string, never let go of the last key before the next.
- **String section, reduced budget:** Slack Tide, open voicings, sustain pedal, patience.
- **Something is wrong with the harbour:** Cargo, lowest octave, one key per bar.

## Questions occasionally asked

**Is it a sample library?** No. Turn Noise to zero and slide for a minute; there is nothing to loop.

**Is there AI in it?** No network runs in the plug-in. The body of the koa guitar, the damping of the strings and the travel of the hand were *fitted* to recordings by ordinary arithmetic, and the arithmetic then went home.

**My notes die when I play legato.** They were picked once. So does a real one. Strike some of the keys harder (see Re-pick), or lift a finger now and then.

**Everything slides and I wanted a chord.** Keys within 60 ms of each other, out of silence, are a chord. After that an overlap is a slide. Set Overlap to Pick if your hands learned on a piano.

**Does it sound like a real one?** Its strings decay, slide and shake like the ones we measured, within the errors listed in the engineering record. Whether it *sounds* like one is a question for ears, and we would like to hear from yours.

**Why are the low strings noisier than the high ones?** They are wound with wire, and you are dragging steel across it.

**Is this affiliated with anybody?** No.

Found something that sounds wrong? Open an issue with the preset, the notes and how they overlapped. Pull requests are welcome, and so are recordings of your own lap steel, dry, one string at a time.

## Building from source

```
cargo test --release --lib --no-default-features --features rt-paranoid
cargo install cargo-truce --version 6.3.0
cargo truce install --au2 --user     # or --vst3 / --clap
```

Rust, [truce](https://crates.io/crates/truce) and egui. `lapsteel-render` plays phrases and presets into a WAV file without a host, `tools/analyze.py` measures them, `tools/host_check.py` loads the built VST3 the way a DAW does. What is left to do is in [ROADMAP.md](ROADMAP.md).

## Licence

MIT, Jardim Sonoro. The koa body's resonances were measured on "Ed Noodles 1" by Michael Denyer ([Internet Archive](https://archive.org/details/MichaelDenyerEdNoodles1), CC BY 2.5); no part of the recording is in the plug-in. The display typeface is a renamed subset of an open font, under the [SIL Open Font License](assets/lapsteel-caps-OFL.txt).
