# Kauaitar, the manual

*A guitar with no frets and no left-hand fingering, played flat on the knees with a heavy steel bar. It weeps because you move.*

This is for whoever plays it. How it is built is in the [README](../README.md); what was measured and what was made up is in the [engineering record](CIRCUIT.md).

![Kauaitar](screenshot.png)

## What is it, exactly?

The Hawaiian steel guitar, computed while you play it. There are no samples in here. There are eight strings, and each one is a wave running back and forth between a bridge and a steel bar. When the bar moves, the string gets shorter with the wave still in it. That is the slide. It is not a pitch bend; nothing is bent, there is simply less guitar.

Around that: picks of flesh, nail, plastic or steel that pull a string a millimetre or two and let go of it; a palm that stops it, or touches the middle of it and leaves only the chime; the hum of the bar over the windings of the low strings; a magnet and a coil four and a half centimetres from the bridge, or a hollow koa box and a microphone; and four amplifiers, from the five watts that were sold in the same case to a large clean one for when the drummer arrives.

The amplifiers are circuits, solved valve by valve while you play, and compared with real ones until the difference was small. There are no recordings of them in here, and no neural network that has listened to one. So their knobs work, their grids choke, their supplies sag, and the bass blooms when you dig in, because there is iron in the transformer.

Most of the work went into the hand, though. A lap steel is a string and a person, and the person is the difficult part. So we took recordings of real ones and measured the person: how long an octave takes when nobody is in a hurry (0.9 seconds; a semitone takes a third of one), the curve the hand follows on the way, when the vibrato starts, how fast it is and how far it goes. Your keyboard sends the notes. The hand is included, and so is a control for how good an evening it is having.

## Installing

Take the archive for your system from the [releases page](https://github.com/nagualcode/lapsteel/releases).

| System | What to do |
|---|---|
| macOS (Apple Silicon) | Unzip and run `./install.sh`, or copy `Kauaitar.component`, `.vst3` and `.clap` into `~/Library/Audio/Plug-Ins/Components`, `/VST3` and `/CLAP`. The plug-ins are not notarised: if macOS objects, `xattr -cr ~/Library/Audio/Plug-Ins/Components/Kauaitar.component` (and the same for the other two; the script does it for you) |
| Windows (x86_64) | Copy `Kauaitar.vst3` to `C:\Program Files\Common Files\VST3`, or `Kauaitar.clap` to `C:\Program Files\Common Files\CLAP` |
| Linux (x86_64) | Copy `Kauaitar.vst3` to `~/.vst3`, or `Kauaitar.clap` to `~/.clap` |

In Ableton Live it appears under Plug-ins → Jardim Sonoro → Kauaitar. There is also a standalone application, for verandas.

It was called Lapsteel for a day. To a host the two are different instruments: take the old one out, and load Kauaitar where it was.

## First light (in five minutes)

1. Load it. You get **First Light**: cast aluminium, C6 tuning, small amplifier, a second loudspeaker at the other end of the hall, clear night.
2. Press a C and keep it down. After a third of a second the hand starts to rock. That is vibrato, not nerves.
3. Without letting go, press the G above it. Nothing is picked; the string slides there. Let go of the G and it slides back to the C you are still holding.
4. Do it again, harder. Above velocity 102 the string is picked as it lands.
5. Press a chord, hold it, press another chord on top. Every string goes to its nearest new note without crossing its neighbour, the way a straight bar would take them.
6. Let go. A palm comes down. **Block** decides how politely.
7. Push the mod wheel. The hand gets emotional. The pitch wheel leans the whole bar.
8. Hold the soft pedal (CC 67) and play. Those are palm harmonics, which steel players call chimes.
9. Set **Guitar** to **Koa**. The sun comes up.

## The picture

You are looking down at the strings, bass strings nearest, as the player sees them. There is nothing in it to touch. It is a window, not a panel.

- **The canoe is the bar.** Its mast stands across the strings, of chrome, brass or glass, and stops each of them where that string is stopped. Vibrato rocks it, a slide puts wind in the sail. Ask for a chord no straight bar could hold and the mast bends. A real one would not. Do not try it with a real one.
- **A fish is a string that sounds.** It lies between the bar and the bridge and is as fat as the string moves over the pickup. Where two of them overlap, or swim over the island, the colours change places.
- **A red star** is a pick, at the place it picks.
- **The stars in the sky** are the fret markers: 3, 5, 7, 9, 12, 15, 17, 19, 21, 24. The one you are at burns on the sail. People have crossed the Pacific on less.
- **The island** is the guitar, and so is the hour: night and a round island for the aluminium one, dusk and a cliff for the plank, morning and a long one with a lake for the koa.

| | |
|---|---|
| ![Plank](screenshot-plank.png) | ![Koa](screenshot-koa.png) |

**The string under the picture** is a string of its own, to the same scale. The red star on it is where you pick, the red horseshoe is where the pickup listens. Move either of them. No luthier will let you do the second.

## The drawings, explained

Every control is a small drawing of what it does. Two rules hold for all of them:

- **What is red can be moved.** Some drawings have two or three red balls.
- **Every name can be dragged like a knob**: up is more. Hold Shift for small print, double-click for the factory setting.

Drawings that have gone pale do nothing with the guitar or the amplifier you have chosen. The window takes any size; small ones show one group at a time, behind five tabs.

**Bar**: the left hand.

| Control | The drawing | What it does |
|---|---|---|
| Overlap | a curve, or three dots | **Slide**: a key pressed over a held one takes the nearest ringing string along, up to an octave; further than that it is picked on a string of its own, so a bass note held under a melody stays where it is. **Pick**: every key gets a string and a pick of its own. |
| Glide | the way into a note, as long as it takes | Time for an octave. Shorter slides take less, by the law we measured, not in proportion. |
| Scoop | the same way, from as far below | How far from the note a picked note starts. Out of silence it comes from below. |
| Bend | a bow | Range of the pitch wheel, 1 to 12 semitones. |
| Ghost | the moon | The string has another end, behind the bar. Players keep a finger on it. This lifts the finger. |
| Wait, Vibrato, Rate | a line that starts to ripple | How long the hand waits; the width, in cents either side at the twelfth fret; the speed. The bar's travel is what is constant, so the same hand sounds wider up the neck. |
| Noise | the bar on its windings | The bar over the wound strings, and the knock when it is put down. 100% is as recorded. Listen on the low strings: in the scrape there is a line that does not slide along. That is the string ringing lengthwise. |
| Bar | the bar itself; a click takes the next one out of the box | **Chrome**, the usual one. **Brass**, a little louder and rougher over the windings. **Glass**, softer and duller, and shorter of breath on the low strings. |
| Loose | a shape that is less and less sure of itself | Intonation, timing, overshoot. 0 is a machine, 100% a long evening. |
| MPE | an eye, open or shut | One channel per note: bend, pressure (vibrato) and CC 74 (where it is picked) for each. |

**Picks**: the right hand.

| Control | The drawing | What it does |
|---|---|---|
| Pick | round, then pointed | Flesh, nail, plastic, steel. |
| Touch | five strokes | How much velocity matters, for loudness and for brightness. |
| Re-pick | a volcano | Overlapping keys struck harder than this are picked too. All the way up: never. |
| Strum | the strings of a chord, one after the other | Time between them. |
| Block | the tail of a note | How long a released string takes to die under the palm. Up at 3 s the palm has gone for a drink. |
| Chime | a star | Every note a palm harmonic. |

**Guitar**: what lies on the knees.

| Control | The drawing | What it does |
|---|---|---|
| Pan, Plank, Koa | themselves | Cast aluminium with a wide magnet; solid wood with a narrow one; a hollow box with a microphone and no pickup at all. |
| Strings | four strings and the winter | New, played in, dull, rusty. |
| Tone | a knob. It is one. | The guitar's own, with the coil and the cable it is wired to. |
| Tuning | a constellation, low to high | C6, A6, C#m7, B11, high bass A, high bass G, open D, open E. It changes which string plays a note, and so its colour. Any note plays in any tuning. |
| Pitch | a tuning fork | 415 to 466 Hz. The two marks are 440. |

**Amp**: from the jack to the microphone.

| Control | The drawing | What it does |
|---|---|---|
| Combo, Prewar, Lagoon, Stage, Line | the amplifiers, by size, and a plug | See below. |
| Input | two jacks and one plug | The other jack. On Combo and Stage it is the quieter one. |
| Pedal | a footprint | The volume pedal, before the amplifier, as steel players have it (also CC 11). |
| Swell | a hairpin, as in a score | The pedal opens by itself after each fresh note. |
| Volume | the sun | The amplifier's own, with its own idea of where loud begins. |
| Bass, Middle, Treble | three islands | The same. Which of them exist depends on the amplifier; the others go pale. |
| Bright | a glint on the water | A switch, Stage only. |
| Tremolo, Speed | the tide: how high, how often | Up and down. On Lagoon it is called **Warble** and bends the pitch. |
| Spring | a spring | Springs, Stage only. No other one ever had any. |
| Mic | a loudspeaker cone | From bright to dark: in front of the dust cap, beside it, a ribbon. On Prewar it walks along three loudspeakers instead. |
| Hum | sand | Hum and hiss. At 0 the plug-in goes to sleep when you do. |

**The amplifiers.**

- **Combo**: five watts, one valve at the end, an eight-inch loudspeaker, one knob. Treble and Bass are a present from us; in the middle they do nothing. It leans into the octave from 4 or so, and from 7 it no longer discusses the matter.
- **Prewar**: fifteen watts of 1940, the box that stood behind the Hawaiian bands. Clean nearly all the way up, and proud of it. It has one control for the tone, and that one takes the bass away. The second **Input** is the singer's: one valve more. Steel players found it at once.
- **Lagoon**: thirty-five watts of 1957 and two twelves. It breaks up early: 2 is clean, 4 is not. Its **Warble** is a true vibrato, made with a pair of discs of silicon carbide, and has no equal for playing with the hand held still. The second **Input** plugs you into both of its channels, one that bends and one that does not.
- **Stage**: eighty-five clean watts, two twelves, springs, tremolo, and a switch for the drummer.
- **Line**: the jack, and nothing after it.

**Hall**: where it all stands.

| Control | The drawing | What it does |
|---|---|---|
| Speaker 2, Distance | the amplifier on the beach, and a palm with another loudspeaker in it | How loud, and how far away: 2 to 20 metres. The sound takes its time: at 10.7 m, which is what the manuals of the time recommended, the music comes back after a thirtieth of a second. Turned down it is a coconut. |
| Echo, Time | a stone skipping over the water | Tape: how much, and how long until the next one. |
| Room | a rainbow | How much of the hall comes with the amplifier itself. It is the same hall for both. |
| Output | a ladder. The long rung is 0 dB. | Final level. |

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
| Islands | First Light, Thirty-Five Feet, Shellac, Koa Porch, Hotel Terrace, Low Tide, Chimes at Six, Slack Tide |
| Dance Hall | Western Swing, Last Waltz Home, Neon Tremolo, Tic-Tac, Both Channels |
| Juke | Bottleneck Cousin, Hot Combo, Sunday Fire, Rust, The Singer's Jack |
| Far Out | Slow Comet, Behind the Bar, Saw Player, Cargo |
| Studio | Straight In, Ten Fingers, Bare Hands, Glass Bottom |

Another preset is another guitar on the lap: nothing rings on from the last one.

## Observations (recipes)

- **The postcard:** Hotel Terrace, a melody in thirds, every other note overlapped, the wheel only on the long ones.
- **1930:** Shellac, one voice, slide into everything.
- **1938, seen from the dance floor:** Thirty-Five Feet, chords, and then walk the palm up and down the beach.
- **1957:** Low Tide, wheel untouched, long notes. The amplifier does the crying.
- **Western swing:** Western Swing, C6, four-note chords; slide each one up a semitone into the beat.
- **Crying on the and of three:** Last Waltz Home, swell short, hold the third of the chord and slide it from the second.
- **Sunday, second hour:** Sunday Fire, one string, never let go of the last key before the next.
- **String section, reduced budget:** Slack Tide, open voicings, sustain pedal, patience.
- **Something is wrong with the harbour:** Cargo, lowest octave, one key per bar.

## Questions occasionally asked

**Is it a sample library?** No. Turn Noise to zero and slide for a minute; there is nothing to loop.

**Is there AI in it?** No network runs in the plug-in. The body of the koa guitar, the damping of the strings, the travel of the hand and what a drawing does not say about an amplifier were *fitted* to measurements by ordinary arithmetic, and the arithmetic then went home.

**Why no spring on my favourite amplifier?** Because it had none. Springs came to guitar amplifiers around 1960. Before that you had a hall, a second loudspeaker and a long cord, and now you have them again.

**It has got heavier.** The amplifiers are solved and no longer sketched: two to five hundredths of one slow server core, a bit less than twice what it was. Hum at 0 lets it sleep between songs.

**My notes die when I play legato.** They were picked once. So does a real one. Strike some of the keys harder (see Re-pick), or lift a finger now and then.

**Everything slides and I wanted a chord.** Keys within 60 ms of each other, out of silence, are a chord. After that an overlap is a slide. Set Overlap to Pick if your hands learned on a piano.

**Does it sound like a real one?** Its strings decay, slide and shake like the ones we measured, within the errors listed in the engineering record. Whether it *sounds* like one is a question for ears, and we would like to hear from yours.

**Why are the low strings noisier than the high ones?** They are wound with wire, and you are dragging steel across it.

**Is this affiliated with anybody?** No.

Found something that sounds wrong? Open an issue with the preset, the notes and how they overlapped. Recordings of your own lap steel are welcome too, dry, one string at a time.
