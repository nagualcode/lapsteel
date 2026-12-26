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
     volume pedal → amplifier → loudspeaker, microphone → echo → hall, with
                    (§8, §13)                              a second loudspeaker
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
- **The line that does not slide**: scraping the string also sets it ringing lengthwise. Those waves pass under the bar, which only rests on it, so their pitch, k·√(EA/µ)/2L, belongs to the whole string and stays where it is while the note moves. In the scraped wound strings of Smith's recordings such lines stand near 1.4–1.6 kHz (E, A) and 1.9 kHz (D), 50–90 Hz wide, 4–9 dB above what surrounds them [MEASURED]; the formula gives 1553 Hz for a .046. Three of them are in the scrape here, 8 dB above their neighbourhood [checked]. That the pickup gets them in the same measure as a microphone is [INFER].
- **Coming down** [INFER]: after a rest, and for a note more than 2½ semitones away, the bar is put down and not slid over: it arrives at 0.11 m/s at most, touches in 0.1 ms and has stopped after 1.5 ms. That is a knock some 23 dB under the pluck.
- **What it is made of**: chrome, brass, glass. The same recordings have three slides of one shape on the same strings. Glass gives the string 3.3 dB less than chrome (2.2–5.7 on four strings) and another 3 dB less between 2 and 7 kHz [MEASURED]; here 3.6 dB and 6.0 dB [checked]. Brass cannot be told from chrome in them, because the hand varies more (−4.3…+3.3 dB); Smith heard it give more than chrome and chrome more than glass [ART], and so it gets one decibel more. Glass is a third as heavy, so it holds the end of the string less firmly: about 3 dB/s on the lowest string, next to nothing on the high ones [INFER].
- **Behind the bar**: up to 10 % of the wave gets past into the rest of the string and back, with opposite signs so that the pair can trade energy but never make any. Players damp it (Bhanuprakash et al. [ART]); Ghost undoes that.

## 5. The right hand

- **Pick**: a spring and damper pull the string for 2.4–5 ms and let go in 0.6 ms (flesh) to 0.03 ms (steel) [DESIGN], solved together with the string's 2Z. 0.2–4.2 N. The recordings show a 12–15 ms quiet prelude of contact before the release [MEASURED]; ours is shorter, because a keyboard player hears the difference as lateness.
- **A string that is still moving** meets the pick on its way. The pick comes from outside its swing and can only push until it has caught it: the string knocks against it and is thrown back, which puts 14 dB more above 2.5 kHz into those milliseconds than a string at rest does [checked; the mechanism is physics, the strength INFER].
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

Four amplifiers, or none. Three are circuits solved sample by sample and compared with measured ones; that is a section of its own, §13.

- **Combo** [SCH, MEASURED]: 5 W, one 6V6, an eight-inch loudspeaker; a 5F1. Treble and Bass are ours: they tilt the signal before the first valve, and do nothing in the middle [DESIGN].
- **Prewar** [SCH, MEASURED]: 15 W, two 6L6 without feedback, a twelve-inch loudspeaker with a field coil; an EH-185 of about 1940. Its second jack is the microphone's, with one valve more. Its only tone control takes the bass away.
- **Lagoon** [SCH, MEASURED]: 35 W, two 5881, two twelves; a Magnatone 260 of 1957, with its vibrato, which bends the pitch. The second jack is both channels at once.
- **Stage** [SCH]: a clean high-power amplifier shared with a sibling instrument: passive tone stack, spring reverb, optical tremolo, push-pull output. Nobody has measured one for us; it plays through the Lagoon's loudspeakers [INFER].
- **Springs** [ART, DESIGN]: only on Stage, because only that one ever had any. Two springs, each forty stretched all-passes inside a feedback delay (33.5 and 41.1 ms, 2.8 and 2.5 s to die), after Välimäki, Parker & Abel.
- **Tremolo**: Lagoon and Stage bring their own; before the others the level goes up and down.
- **Echo** [DESIGN]: tape, with its flutter.
- **The hall** [DESIGN, physics]: one room for everybody, and in it a **second loudspeaker** 2 to 20 m from the first. The manual of the best known Hawaiian amplifier told its owner to put one 35 feet away (10.7 m, the default): that is 31 ms. Both loudspeakers stand in the same geometry. Six mirror images and the wall behind the loudspeaker give the first reflections (Allen & Berkley); their distances, and so their times and levels, follow from where the loudspeaker is. What leaves it sideways is dark. The late field is a feedback network of sixteen lines and a Hadamard matrix (Jot): 1.2 s of delay in all, because a room has at least three resonances at any pitch (Schroeder) and with a decay of 0.9 s that is what it takes. The room this replaces had eight lines, 0.3 s in all, and 1.2 resonances: its colouration was 8.8 dB, now 5.9, and ideal noise has 5.6. 0.94 s at 500 Hz, 0.79 s at 5 kHz [checked]. Nearer than 3.5 m a loudspeaker is mostly heard directly, further away mostly by way of the hall. It is carried, at 3 m/s, not beamed.
- **Ceiling** [DESIGN]: nothing leaves above −1 dBFS; the level is turned down, the wave is not squared off.
- **Default balance** [MEASURED against]: on the recorded gesture (an A6 chord slid an octave) the default lies 3.3 dB (rms over third-octave bands, 400 Hz–4 kHz) from the median of five takes of that recording, and 2.4 to 3.9 dB from four of them; version 0.2.0 lay at 2.8 and 2.3 to 3.3. What amplifier was used in the recording is not known.

## 9. The player

All of this is [DESIGN], on the evidence of §4.

- A key out of silence picks the string whose fret is nearest to where the bar already is, and the bar slides the last bit into the note.
- Keys within 60 ms of the first are a chord. Over a string already held, the window is 30 ms, because there it may be a quick run.
- A key over held ones slides a string. The keys of one gesture are matched to the held strings again as each arrives: no crossings, least total travel, nothing further than an octave (a key beyond that is picked on another string). The first milliseconds of a minimum-jerk slide are too slow for the change of mind to be heard.
- Releasing the last key of a string drops the palm on it; releasing the newer of two slides back.
- A string needed elsewhere is stopped when the bar lifts, with a 1.2 ms fade, and then picked: at once, or when its turn in the strum comes.

## 10. What is not in it

- Rattle of a bar held too lightly; slants; the nose of the bar; pull-offs.
- Sympathetic strings: silent strings stay silent, and strings do not meet at the bridge.
- Frequency-dependent coupling to the body: only two notes know that the body is there.
- Tolerances: every instance is the same guitar, and the same amplifier.
- What a loudspeaker does when it is pushed: the cones are linear, the amplifiers behind them are not.
- Neural anything. It was considered (differentiable synthesis after Engel et al.) and not needed: the unknowns were few and physical, so they were fitted offline by least squares, and nothing learned runs in the plug-in. The amplifiers were *measured* by way of other people's neural captures (§13); no capture, and nothing cut out of one, is in the plug-in or in this repository.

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
- N. Koren's equations for triodes and pentodes; K. Dempwolf, U. Zölzer, "A physically-motivated triode model for circuit simulations", DAFx 2011.
- Y. Haneda, S. Makino, Y. Kaneda, "Common acoustical pole and zero modeling of room transfer functions", *IEEE Trans. Speech and Audio Processing* 2(2), 1994; B. Gustavsen, A. Semlyen, on vector fitting, *IEEE Trans. Power Delivery* 14(3), 1999.
- M. R. Schroeder on the resonances of large rooms, *Acustica* 4, 1954, and on measuring reverberation, *JASA* 37, 1965; J. B. Allen, D. A. Berkley, "Image method for efficiently simulating small-room acoustics", *JASA* 65(4), 1979; J.-M. Jot, A. Chaigne, on delay networks, AES 90th Convention, 1991.
- J. Engel et al., "DDSP: Differentiable Digital Signal Processing", ICLR 2020 (considered, not used).

**Patent**: US 2,089,171, "Electrical stringed musical instrument", 1937.

**Makers' data**: C6 string sets and unit weights; a replica of the wide-magnet pickup.

**Schematics**: factory drawings of the EH-185 and the 260, with their voltages; the published circuit of the 5F1.

**Measured amplifiers**: neural captures of a 5F1 (eleven), a 260 (eighteen), and an EH-185, an EH-150 and an EH-125 (seven between them), made by others, lent for study, not redistributed. Scraped strings: the sound examples of Smith's thesis.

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

**Cost** of 0.2.0 (for the present one see §13), one core of a cloud server (Xeon, 2.3 GHz), 48 kHz, times faster than real time, best of five:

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

## 13. The amplifiers against measured ones

Version 0.3.0. The question was whether a circuit, solved, can be as near to one particular amplifier as a neural capture of it, and still have all its knobs.

### How it was done

A capture is a small network that somebody trained on one amplifier, at one setting of its knobs, through one microphone. It takes any signal, so it can be measured like the amplifier itself. We played it 7.7 s of steel guitar for fitting, a different phrase for judging, and quiet white noise for the treble, of which music has too little.

The model is the circuit up to the loudspeaker's terminals, and then a linear filter for cone, box and microphone. The unknowns are the few things a drawing does not say: how strong the valves are, the transformer, the loudspeaker's impedance, how the knobs stood, and the size of the signal. They were found by least squares (Levenberg–Marquardt, with the best filter worked out anew at every step), one circuit and one filter per microphone for *all* settings of an amplifier at once.

**ESR** is the energy of the difference over the energy of the captured signal. 1 % is a rest 20 dB under the music. It is a severe number: a tenth of a millisecond, or 1 dB, already costs per cents.

### Result

What the plug-in computes, circuit and loudspeaker, on the phrase that was not used for fitting:

| | Captures | ESR, mean | from – to |
|---|---|---|---|
| Combo: both jacks, Volume 6 and 10, three microphones | 11 | 1.0 % | 0.6–2.1 % |
| Lagoon: clean and breaking up, three microphones | 6 | 1.7 % | 1.1–2.2 % |
| Prewar: three instrument channels, all of them nearly clean | 3 | 0.6 % | 0.4–0.9 % |
| Prewar, microphone jack, driven hard; the capture is of an EH-150, the circuit that of an EH-185 | 1 | 4.3 %, with a filter of its own | |
| Combo of version 0.2.0, best volume, best level *and* the best possible filter for each capture | 11 | 4.1 % | 0.6–10 % |

What it takes, on the hardest settings (each with the best filter for that capture alone):

| ESR | Combo, jack 1, Volume 10 | jack 2, Volume 10 | jack 2, Volume 6 |
|---|---|---|---|
| no circuit, only the filter | 31–34 % | 24–26 % | 1 % |
| the circuit as drawn, a transformer without iron | 4.9 % | 3.1 % | 0.6 % |
| the same with iron | 2.1 % | 1.0 % | 0.3 % |

So a static response will do for a quiet amplifier and for no other. And the largest single thing missing in the circuit was not a valve.

### The iron

At 110 Hz the measured amplifier gets 3 dB *louder* before it gets compressed, and its octave falls with the square of the frequency. That is the output transformer. Its inductance is not a number: a small signal finds the domains of the iron stuck and gets little of it, a larger one shakes them loose, the direct current of a single valve runs them half out. The model is a saturating core, i = λ/L·(1 + (λ/λs)⁴), and two stops that slip (Prandtl–Ishlinskii). With it the bass blooms with the stroke, turns in phase while it does, and brings its octave along.

### The circuits

Every part is the drawing's. All currents and voltages of a stage are solved together in every sample (Newton, with the last step as a first guess: 1.0 to 1.6 rounds on average), so what a chain of blocks has to imitate happens by itself: a grid driven positive charges the condenser before it and the valve stays cold for a while, cathodes climb, the supply sinks, the loudspeaker's resonance comes back through the feedback.

- **Triodes** after Dempwolf & Zölzer, as tables. **Pentodes** after Koren, with a hyperbola for his arctangent: as near to the measured amplifiers, and a load line cuts it where a square root says it does.
- **Load**: winding, iron, losses, leakage; voice coil with its eddies; the cone's resonance.
- **Pitch vibrato** of the Lagoon: two all-pass stages whose resistor is a pair of silicon-carbide discs, driven up and down by an oscillator. ±40 cents at most, and less than 1 dB of tremolo [checked].

Volts at rest, computed and as printed:

| Prewar | model | drawing, or measured in working ones |
|---|---|---|
| supply before / after the field coil | 453 / 340 | 446–450 / 340 |
| output cathodes | 25.8 | 25 |
| inverter's plates | 149 | about 140 |
| microphone stage's plate | 135 | 86–118 |

| Lagoon | model | drawing |
|---|---|---|
| first and second plate | 121, 179 | 120, 170 |
| driver's plate | 110 | 150 |
| splitter, cathode and plate | 110, 220 | 105, 225 |
| output cathodes | 27 | 26 |
| supplies | 459, 340 | 425, 350 |

What the fit moved away from drawing and data sheet, Combo: feedback resistor 25 k for 22 k; second triode 10 % stronger with 9 % less µ; 6V6 otherwise within 2 % of Koren's. Lagoon: feedback and valves within 25 %, except the output valves' constant, 1.7 times the book's, and grid current, 6.5 times. Prewar had to be fitted almost without distortion to look at, so its behaviour when driven rests on the one hard-driven capture and on the drawing.

### Loudspeakers and microphones

What is left of a capture once the circuit is taken out is cone, box and microphone. It is kept as a bank of modes side by side: the frequencies and decays belong to the loudspeaker and are common to its three microphones, the weights are the microphone's (Haneda et al.; fitted by vector fitting). Moving **Mic** moves the weights, so there is no comb between two places. 32 modes for the Combo and 40 for the others lie within 0.3 dB (rms) of the response up to 1.3 kHz, within 1 dB up to 3.6 kHz and about 2 dB up to 5 kHz; above that the captures themselves are thin.

| Mic at | 0 | 5 | 10 |
|---|---|---|---|
| Combo | dynamic, on the axis | the same, off it | ribbon |
| Lagoon, Stage | dynamic, bright | dynamic, darker | ribbon |
| Prewar | loudspeaker of the EH-185 | of an EH-150 | of an EH-125 |

The three positions are as loud as each other (within 1 dB on three phrases, 2.4 at the ribbon of the Combo).

### Cost

One core of a cloud server (Xeon, 2.1 GHz), 48 kHz, times faster than real time, best of seven, both versions on the same afternoon:

| | 0.2.0 | 0.3.0 |
|---|---|---|
| First Light, chords (Combo) | 56 | 33 |
| First Light, nothing played, Hum on | 175 | 57 |
| Western Swing, chords (Stage) | 50 | 42 |
| Koa Porch, chords (no amplifier) | 66 | 55 |
| All eight strings (Combo) | 36 | 24 |
| Thirty-Five Feet, chords (Prewar) | – | 25 |
| Low Tide, chords (Lagoon, with its vibrato) | – | 22 |

## 14. What was tested, and what was not

| | |
|---|---|
| Unit and plug-in tests | 78, with the allocation checker on (and a test that it can fail); once more with overflow checks |
| The amplifiers | start at rest at every rate (under 50 mV of a thump); every knob at either end with 3 V of noise and square waves; distortion products off the harmonic grid under −99 dB; volts against the drawing |
| macOS (Apple Silicon), Windows, Linux in continuous integration | built; the same tests; `pluginval` at strictness 10, editor tests skipped: pass on all three; `auval -strict` on the Audio Unit: pass |
| `clap-validator` | not run again since 0.2.0 |
| Speed on ARM, or on any desktop computer | **not measured** |
| Any DAW | **not tested** |
| MPE and MIDI 2.0 with a real controller | **not tested** |
| Ears | **not tested** |
