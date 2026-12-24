# Kauaitar: the engineering record

What is modelled, where every number comes from, and what is missing. How the code is laid out is in the [README](../README.md).

Evidence tags:

| Tag | Meaning |
|---|---|
| [MEASURED] | read off a recording by us (§11) |
| [ART] | from a paper or thesis (§11) |
| [PAT] | from a patent (§11) |
| [MAN] | manufacturers' data: string sets, tubes, pickups |
| [SCH] | circuit values of a published schematic |
| [INFER] | deduced, not observed |
| [DESIGN] | a decision of ours |

Nobody has listened to this document. Where it says *checked*, a program compared numbers.

## 1. Signal path

```
MIDI → player (§9) ─ bar positions, strokes, palm ─┐
                                                   ▼
        8 strings (§2–5): two polarisations each, bar as a moving end
             │ flux change over the pickup          │ force on the bridge
             ▼                                      ▼
        coil, tone, volume, cable (§6)         koa body, microphone (§7)
             └───────────────┬──────────────────────┘
                             ▼
     volume pedal → springs → amplifier → loudspeaker, mic → echo → room (§8)
```

Internal rate: twice the host's at 44.1 and 48 kHz, the host's own above. Controls move in ticks of 16 samples.

## 2. The strings

A single-loop digital waveguide per polarisation, holding **velocity** waves. The loop: delay (6-point Lagrange), four equal first-order all-passes (stiffness), three first-order shelves and a gain (damping).

- **Gauges** [MAN]: for each open note, the gauge whose tension at the 22.5" scale is nearest to 110 N. On C6 that lands on the sets sold for lap steel (E4 .014–.015, C4 .017–.018, G3 .024–.026w, E3 .030w, C3 .036–.042w); there is a test for it.
- **Stiffness**: B = π²EI/(TL²) of the core, closed form for the all-pass coefficient (D³ − D = q), 12 % excess to centre the error. Within 10–25 % of the ideal stretch up to 5–6 kHz [checked offline].
- **Stretch** (tension modulation): Δf/f = ½ (EA/T) ε, ε from the running mean of the wave's v²/c², shared with the string behind the bar and 10 cm beyond the bridge. The hardest pluck starts 5–6 cents sharp. The hard plucks on the 78 rpm record start 15–20 cents sharp [MEASURED], so this is on the timid side.
- **Tuning** [checked]: keys 33–97, 0–1.8 cents sharp at 0.35–0.75 s (that is the stretch), 0–0.8 cents at 1.2–1.6 s.

## 3. Damping

σ(f) = air + internal (πf/Q, Q = 5500 for new strings) + thermo/viscoelastic (∝ f³), after Valette and as measured on steel guitar strings by Paté et al. [ART]. The three shelves are fitted to it by non-negative least squares (within 15–25 %).

On top, from the partials of a recorded electric lap steel after taking the formula away [MEASURED]:

| | plain | wound |
|---|---|---|
| bar + bridge, dB per period | 0.0020 | 0.0058 |
| friction between windings, dB/s | – | 1.0 (.022) to 5 (.056); measured only to .030, held back above |

Some rows of the comparison, dB/s (recording / model):

| Partial | Recorded | Model |
|---|---|---|
| 331 Hz (wound) | 8.1 | 8.0 |
| 992 Hz (its third) | 12.3 | 12.4 |
| 443 Hz (wound) | 6.3 | 8.7 |
| 559 Hz (plain) | 4.6 | 7.5 |
| 1035 Hz (plain) | 11.2 | 11.1 |
| 1231 Hz (plain) | 13.6 | 13.5 |
| 1676 Hz (plain, third) | 17.1 | 14.6 |
| 1885 Hz (wound, fourth) | 15.7 | 18.9 |

43 partials in all: model over recording 0.96 (geometric mean), ×/÷ 1.35 (one standard deviation). Part of the scatter is the recording's: neighbouring partials of a chord beat with each other.

The hollow guitar takes a further 0.018 dB per period, from the 78 rpm record (704 Hz: 20.5 dB/s recorded, 21.9 modelled; 1051 Hz: 25 / 21; 1578 Hz: 35 / 24). Two strong body modes shorten the notes that fall on them [INFER].

## 4. The bar

The bar is a moving end of the string, not a pitch parameter.

- **What moving does to the wave.** The loop is read with a delay D that changes, and the wave that returns is scaled by (1 − dD/dt), the Doppler factor. For velocity waves that keeps the displacement of every partial while the string shortens, so energy goes as 1/L: the adiabatic invariant E/f of a real string. No level is corrected by hand.
- **How a hand moves it** [MEASURED]: a slide is a minimum-jerk movement *in pitch* (7 cents rms off the ideal curve over eleven semitones). Duration ∝ interval^0.41: 0.33 s for a semitone, 0.88–1.02 s for an octave. Blues playing on another recording is far quicker (3.7 semitones in 0.08 s, overshooting by 1.7); Glide and Loose cover that. All strings of one gesture take the time of the longest slide, because there is one bar.
- **Vibrato** [MEASURED]: 4.3–5.9 Hz, ±9–13 cents at fret 12 and ±17–21 at fret 22.7, i.e. constant bar travel (±2 mm); it starts about 0.3 s after the note arrives. On the 78 rpm record ±13–20 cents. Teaching material asks for it to be centred on the note [ART], and it is.
- **Bar noise**: the bar drops w²/8R between two windings (w: winding pitch, R = 10 mm); that ridge, read at bar speed, moves the end of the string. Winding densities 2000–3800 per metre are those Smith measured, who also found a pulse per winding the most realistic noise [ART]. Level [MEASURED]: −25…−36 dB under a chord during a slide. The model, heard through the same response as the recording, gives −28 dB with one constant of 0.8 against pure geometry. On the recorded hollow guitar it is 30–40 dB down; the model's is reduced by 10 dB there. A hand goes lighter over a dying string [DESIGN].
- **Behind the bar**: up to 10 % of the wave gets past into the rest of the string and back, with opposite signs so that the pair can trade energy but never make any. Players damp it (Bhanuprakash et al. [ART]); Ghost undoes that.

## 5. The right hand

- **Pick**: a spring and damper pull the string for 2.4–5 ms and let go in 0.6 ms (flesh) to 0.03 ms (steel) [DESIGN], solved together with the string's 2Z. 0.2–4.2 N. The recordings show a 12–15 ms quiet prelude of contact before the release [MEASURED]; ours is shorter, because a keyboard player hears the difference as lateness.
- **Direction**: 35° off the vertical, with some scatter. Both polarisations are simulated; the second decays about twice as fast.
- **Place**: 115 mm from the bridge by default. Two strings of the recording point there; the others do not decide [INFER].
- **Palm**: extra damping plus a one-pole low-pass, on in 4 ms.
- **Chime**: a near-rigid damper on the middle of the string for 46 ms. The odd partials end 50 dB or more under the even ones [checked].

## 6. The pickup

Φ ∝ [((h + z)² + y²)/h²]^(−q). Vertical motion changes the distance and the voltage follows the motion; sideways motion passes the pole twice per cycle and gives the octave. US 2,089,171 describes exactly this for the first lap steel pickup [PAT], and there is a test for it.

- **Position** 44.5 mm from the bridge [MEASURED]: from the ratio of each partial after and before a slide, in which the pluck cancels. Median error 2 dB. The minimum is flat towards the bridge and steep away from it: beyond 55 mm the error grows by a fifth and keeps growing.
- **Wide magnet**: gap 6.5 mm, exponent 0.95, aperture 24 mm [INFER]; coil 6.7 kΩ [MAN], 2.9 H [INFER]. **Narrow one**: 4.2 mm, 1.15, 9 mm; 7.6 kΩ, 2.3 H [INFER].
- **Circuit**: coil, eddy losses, 250 k tone pot with 22 nF, 250 k volume, cable, 1 MΩ, solved by nodal analysis [SCH, typical].

What stands between string and jack on the recording is not known, so tone was compared through one smooth curve: after the slide, the model's partials scatter 2.2 dB (median) around it; before it, 4.4 dB (each finger picks in its own place). This test is weak on its own: it barely tells a pickup at 45 mm from one at 90. The position rests on the ratio above.

## 7. The hollow body

From a solo recording that has the saddle pickup on one channel and a microphone on the other ("Ed Noodles 1", Michael Denyer, CC BY 2.5): the ratio of the two is the body [MEASURED].

- 88 Hz–1.18 kHz: twelve modes, 0.69 dB median error. Air at 116 Hz, top at 216 Hz, a pair near 1.04 kHz.
- 1.2–7 kHz: only levels per band; 36 modes trimmed to them. 1.5–2.3 kHz is 3–4 dB too full.

One guitar, one microphone, one position. No part of the recording is in the plug-in.

## 8. Amplifiers and after

- **Combo** [SCH, ART for the tube curves]: 12AX7, volume, 12AX7, 6V6 single-ended with a little feedback, cathode bias that drifts, a rectifier that sags. Leans into the octave before it breaks. Distortion products off the harmonic grid are under −70 dB [checked].
- **Stage** [SCH]: a clean high-power amplifier shared with a sibling instrument: passive tone stack, spring reverb, optical tremolo, push-pull output.
- **Ceiling** [DESIGN]: nothing leaves above −1 dBFS; the level is turned down, the wave is not squared off.
- **Loudspeakers, springs, echo, room** [DESIGN], from published curves of the kind, not of a unit.
- **Default balance** [MEASURED against]: on the recorded gesture (an A6 chord slid an octave) the default, small amplifier included, lies within 3 dB of the recording in each two-thirds-octave band from 400 Hz to 4 kHz; spectral centroid 786 Hz against 815. Eleven steel recordings run from 750 to 1620 Hz (median 940); the default does 780 on a melody and 1070 on chords.

## 9. The player

All of this is [DESIGN], on the evidence of §4.

- A key out of silence picks the string whose fret is nearest to where the bar already is, and the bar slides the last bit into the note.
- Keys within 60 ms of the first are a chord. Over a string already held, the window is 30 ms, because there it may be a quick run.
- A key over held ones slides a string. The keys of one gesture are matched to the held strings again as each arrives: no crossings, least total travel, nothing further than an octave (a key beyond that is picked on another string). The first milliseconds of a minimum-jerk slide are too slow for the change of mind to be heard.
- Releasing the last key of a string drops the palm on it; releasing the newer of two slides back.
- A string needed elsewhere is stopped when the bar lifts, with a 1.2 ms fade, and then picked: at once, or when its turn in the strum comes.

## 10. What is not in it

- Rattle of a light bar; slants; the nose of the bar; pull-offs.
- Sympathetic strings: silent strings stay silent, and strings do not meet at the bridge.
- A pick landing on a string that is moving is a soft contact, not a collision.
- Frequency-dependent coupling to the body: only two notes know that the body is there.
- Tolerances: every instance is the same guitar.
- Neural anything. It was considered (differentiable synthesis after Engel et al.) and not needed: the unknowns were few and physical, so they were fitted offline by least squares, and nothing learned runs in the plug-in.

## 11. Sources

**Recordings** (studied, not redistributed): "lap-steel" by Nicolas Carr, Internet Archive (chords slid an octave, electric); "How to Play the Hawaiian Steel Guitar / Aloha", Ray Meany, 78 rpm, Internet Archive; "Ed Noodles 1", Michael Denyer, CC BY 2.5, Internet Archive; other solo steel recordings on the Internet Archive for spectra.

**Papers and theses**

- J. Pakarinen, T. Puputti, V. Välimäki, "Virtual Slide Guitar", *Computer Music Journal* 32(3), 2008; and "Real-time implementation of the virtual air slide guitar", master's thesis, Helsinki, 2010.
- D. G. Smith, "Measurement and Design of a Digital Waveguide Slide Guitar Synthesizer", master's thesis, McGill University, 2023.
- A. Bhanuprakash, M. van Walstijn, P. Stapleton, "A Finite Difference Model for Articulated Slide-String Simulation", DAFx 2020.
- G. Evangelista, on a physical model of the slide guitar, AES 132nd Convention, 2012.
- A. Paté, J.-L. Le Carrou, B. Fabre, on the decay times of solid-body electric guitars, *JASA* 135, 2014 (after C. Valette's damping model).
- M. Rau, J. O. Smith, "Measurement and Modeling of a Resonator Guitar", ISMA 2019.
- V. Välimäki, J. Parker, J. S. Abel, "Parametric Spring Reverberation Effect", *JAES* 58, 2010.
- N. Koren's equations for triodes and pentodes.
- J. Engel et al., "DDSP: Differentiable Digital Signal Processing", ICLR 2020 (considered, not used).

**Patent**: US 2,089,171, "Electrical stringed musical instrument", 1937.

**Makers' data**: C6 string sets and unit weights; a replica of the wide-magnet pickup.

## 12. Arithmetic

Version 0.2.0 computes the same model in another order: sixteen samples at a time, two to four strings side by side in the vector unit, tables shared between instances. It was to cost less and to sound the same. "The same" was checked by subtraction.

**The reference.** Rendering a phrase with the first version and with the new one and subtracting showed more than rounding in places, and each time the first version was the one that was off (table below). So the reference is the first version's own formulas with those errors taken out: double precision where rounding mattered, and a solver that is allowed sixty steps. As a control, moving the guitar's tone knob from 10.0 to 9.99 leaves a rest of −69.5 dB.

| Rest after subtraction, relative to the music | |
|---|---|
| all 21 presets, a phrase each | −78.5 dB (Koa Porch, Bottleneck Cousin) to −102 dB (Shellac) |
| 35 more cases: other phrases, wheel, sustain, chimes, tremolo, echo, swell; 44.1 to 192 kHz | −70.7 dB (koa body at 192 kHz) to −100 dB |

**Against the first version as it was**: in third-octave bands within 60 dB of the loudest, the largest difference in any of the 56 cases is 0.16 dB (Slow Comet, whose echo now has the right length), in the median case 0.006 dB. Overall level within 0.03 dB.

What was wrong in the first version, and no longer is:

| | How much |
|---|---|
| The solver of the big amplifier's output stage stopped two steps short on hard attacks | up to −43 dBFS for a few samples (Sunday Fire). Now within −95 dB of the solution |
| Rounding in the loudspeaker's lowest filters | a rumble 85 dB under the music at 48 kHz, 62 dB at 192 kHz |
| The echo's clock crept, and its time landed up to three samples short | 65 µs |
| The tremolo ran off speed | 0.05 % |
| At 192 kHz, no string could go below 48 Hz | now 24 Hz, as at other rates |
| A chord that takes a string which is still ringing, and strums, cut it off instead of letting it fade | a click at −59 dBFS above 9 kHz; now −73 dBFS, which is the string |

**Cost**, one core of a cloud server (Xeon, 2.3 GHz), 48 kHz, times faster than real time, best of five:

| | First version | Now | |
|---|---|---|---|
| First Light, chords | 35 | 83 | × 2.3 |
| First Light, a phrase | 48 | 116 | × 2.4 |
| First Light, nothing played, Hum on | 97 | 259 | × 2.7 |
| Western Swing, chords (big amplifier) | 28 | 76 | × 2.8 |
| Last Waltz Home, chords (big amplifier) | 27 | 76 | × 2.8 |
| Koa Porch, chords | 51 | 109 | × 2.1 |
| Straight In, chords (no amplifier) | 61 | 133 | × 2.2 |
| All eight strings | 27 | 64 | × 2.4 |

| Memory per engine, 48 kHz | First version | Now |
|---|---|---|
| as it opens | 701 KB | 451 KB |
| with the echo on | 883 KB | 565 KB |

The editor used to paint 67 times a second whatever happened. It paints 30 times a second while something sounds, and less than once a second when nothing does.

## 13. What was tested, and what was not

| | |
|---|---|
| Unit and plug-in tests | 58, with the allocation checker on (and a test that it can fail); once more with overflow checks |
| `pluginval` 1.0.4, strictness 10, Linux, with its editor tests | pass (VST3) |
| `clap-validator` 0.3.2, Linux | 20 passed, 1 skipped, 0 failed |
| VST3 in a Python host, 44.1/48/96 kHz, blocks 32–2048 | identical output for every block size, no clicks outside the picks |
| macOS (Apple Silicon), Windows, Linux in continuous integration | built; the same tests; `pluginval` at strictness 10, editor tests skipped; `auval -strict` on the Audio Unit |
| Speed on ARM, or on any desktop computer | **not measured** |
| Any DAW | **not tested** |
| MPE and MIDI 2.0 with a real controller | **not tested** |
| Ears | **not tested** |
