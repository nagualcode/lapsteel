# Roadmap

What exists, how sure we are of it, and what is missing. The evidence is in [docs/CIRCUIT.md](docs/CIRCUIT.md).

## How exact is it?

| Part | State | Checked against |
|---|---|---|
| Decay of the partials, electric | within ×1.35 (one standard deviation), 4 % fast on average | 43 partials of a recorded lap steel |
| Decay, hollow guitar | within a third at five frequencies, usually nearer | a 78 rpm instruction record |
| Tuning | under 2 cents sharp just after the pick, under 1 cent after a second | equal temperament, keys 33–97 |
| Slides: duration and curve | the measured law | the same recordings |
| Vibrato: rate, width, onset | the measured range | the same recordings |
| Bar noise | level within the measured range | recordings, electric and acoustic |
| Hollow body, 88 Hz–1.2 kHz | modes fitted, 0.7 dB median | one instrument |
| Hollow body above 1.2 kHz | levels per band only, 1.5–2.3 kHz too full by 3–4 dB | the same |
| Pick position and force | plausible, not proven | two strings of one recording |
| Pickup | position fitted; coil and field from literature | one recording, patents, makers' data |
| Amplifiers, springs, loudspeakers | circuits and textbook curves, no unit measured | – |
| The player (which string, when to slide) | designed | – |

## Next

- Listen with players. Everything above is measurement; none of it is an ear.
- Slants: two strings at two frets with one tilted bar, on purpose and with its limits.
- Bar pressure: a light bar rattles and damps, a heavy one does not.
- Strings that answer each other through the bridge, and the open ones behind the hand.
- Pedals and levers (it would then be another instrument).
- Pull-offs and hammer-ons with the bar's nose.
- Double strikes: a pick landing on a string that is still moving should buzz more than it does.
- Mac and iPad app (AUv3), once the desktop has been lived with.
- Intel Macs: a universal binary, if anybody asks.
- The framework's gate for repaints asked for later ([README, §7](README.md#7-the-editor)): once it is mended upstream, `ui/clock.rs` can go.
