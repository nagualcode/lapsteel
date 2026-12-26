//! How a hand moves a steel bar.
//!
//! Measured on recordings (docs/CIRCUIT.md §4): a slide is a minimum-jerk
//! movement *in pitch* (7 cents rms from the ideal curve over eleven
//! semitones), and its duration grows with about the 0.4 power of the
//! interval: 0.33 s for a semitone, 0.92 s for an octave, unhurried. The
//! vibrato is the bar rolling a couple of millimetres either side of the
//! note, about five times a second, so its width in cents grows as the
//! string gets shorter.

/// What the bar is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Steel {
    /// Chrome plate over steel: what nearly everybody plays with.
    Chrome,
    Brass,
    Glass,
}

/// What the material does, against chrome.
///
/// A microphone over wound strings, scraped with three slides of one shape
/// (recordings that come with D. Smith's thesis, McGill 2023): glass gives
/// the string 3 dB less and everything above 2 kHz another 3–4 dB less
/// [MEASURED, four strings]. Brass and chrome cannot be told apart there,
/// the hand varies more (±3 dB); that brass gives a little more, being the
/// heavier and the rougher, is what the author heard [ART].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Make {
    /// Level over the windings, and of the grain of the surface.
    pub ride: f32,
    pub grain: f32,
    /// Corner above which the contact is soft, Hz.
    pub soft_hz: f32,
    /// How hard it lands.
    pub land: f32,
    /// Mass for the same shape.
    pub mass: f32,
}

impl Default for Make {
    fn default() -> Self {
        Steel::Chrome.make()
    }
}

impl Steel {
    pub fn make(self) -> Make {
        match self {
            Self::Chrome => Make { ride: 1.0, grain: 1.0, soft_hz: 0.0, land: 1.0, mass: 1.0 },
            Self::Brass => Make { ride: 1.15, grain: 1.45, soft_hz: 9000.0, land: 1.08, mass: 8.5 / 7.85 },
            Self::Glass => Make { ride: 0.71, grain: 0.45, soft_hz: 2600.0, land: 0.8, mass: 2.5 / 7.85 },
        }
    }
}

impl Make {
    /// What the string loses to the hand behind the bar, nepers per round
    /// trip, beyond what it loses with chrome (which is part of the measured
    /// loss at the ends). A mass M on a hand of resistance R lets
    /// 2ZR/(ωM)² of a wave of impedance Z through: a light bar holds the
    /// string's end less firmly, the more so the lower the note. [INFER:
    /// 0.1 kg of the bar for each string it lies on, R of 5 kg/s, about
    /// 3 dB per second for glass on the lowest string; at the second
    /// partial, for all of them]
    pub fn loss(&self, z: f64, f0: f64) -> f32 {
        let wm = std::f64::consts::TAU * 2.0 * f0 * 0.1;
        let m = f64::from(self.mass);
        (2.0 * z * 5.0 / (wm * wm) * (1.0 / (m * m) - 1.0)) as f32
    }
}

/// Duration of a slide relative to that of an octave.
pub const SLIDE_EXP: f32 = 0.41;

/// Bar travel (m) that makes 1 cent at the twelfth fret of a 22.5" scale.
pub const M_PER_CENT: f32 = 0.165e-3;

/// A minimum-jerk path that can be redirected in flight: position, speed and
/// acceleration carry over.
#[derive(Clone, Copy)]
pub struct Path {
    c: [f32; 6],
    t: f32,
    dur: f32,
    /// A second, small movement after the first (settling after an
    /// overshoot, correcting the intonation).
    next: Option<(f32, f32)>,
}

impl Path {
    pub fn at(x: f32) -> Self {
        Self { c: [x, 0.0, 0.0, 0.0, 0.0, 0.0], t: 1.0, dur: 1.0, next: None }
    }

    pub fn jump(&mut self, x: f32) {
        *self = Self::at(x);
    }

    pub fn pos(&self) -> f32 {
        if self.t >= 1.0 && self.c[1] == 0.0 {
            return self.c[0];
        }
        let t = self.t;
        let c = &self.c;
        c[0] + t * (c[1] + t * (c[2] + t * (c[3] + t * (c[4] + t * c[5]))))
    }

    /// Semitones per second.
    pub fn speed(&self) -> f32 {
        if self.t >= 1.0 {
            return 0.0;
        }
        let t = self.t;
        let c = &self.c;
        (c[1] + t * (2.0 * c[2] + t * (3.0 * c[3] + t * (4.0 * c[4] + t * 5.0 * c[5])))) / self.dur
    }

    fn accel(&self) -> f32 {
        if self.t >= 1.0 {
            return 0.0;
        }
        let t = self.t;
        let c = &self.c;
        (2.0 * c[2] + t * (6.0 * c[3] + t * (12.0 * c[4] + t * 20.0 * c[5]))) / (self.dur * self.dur)
    }

    pub fn moving(&self) -> bool {
        self.t < 1.0 || self.next.is_some()
    }

    /// Where the hand is going in the end.
    pub fn target(&self) -> f32 {
        match self.next {
            Some((x, _)) => x,
            None => self.c.iter().sum(),
        }
    }

    pub fn go(&mut self, to: f32, dur: f32) {
        let dur = dur.max(0.004);
        let x0 = self.pos();
        let c1 = self.speed() * dur;
        let c2 = 0.5 * self.accel() * dur * dur;
        // End at rest: position `to`, zero speed and acceleration.
        let a = to - x0 - c1 - c2;
        let b = -(c1 + 2.0 * c2);
        let c = -2.0 * c2;
        let c3 = 10.0 * a - 4.0 * b + 0.5 * c;
        let c4 = -15.0 * a + 7.0 * b - c;
        let c5 = 6.0 * a - 3.0 * b + 0.5 * c;
        *self = Self { c: [x0, c1, c2, c3, c4, c5], t: 0.0, dur, next: None };
    }

    /// Go to `via`, then settle on `to`.
    pub fn go_via(&mut self, via: f32, dur: f32, to: f32, settle: f32) {
        self.go(via, dur);
        self.next = Some((to, settle));
    }

    pub fn step(&mut self, dt: f32) {
        if self.t < 1.0 {
            self.t = (self.t + dt / self.dur).min(1.0);
            // Start settling while still arriving: hands do not stop first.
            if self.t > 0.82
                && let Some((to, s)) = self.next
            {
                self.go(to, s);
            }
            if self.t >= 1.0 {
                let x = self.c.iter().sum();
                self.c = [x, 0.0, 0.0, 0.0, 0.0, 0.0];
            }
        }
    }
}

/// Time a slide of `st` semitones takes when an octave takes `octave` s.
pub fn slide_time(st: f32, octave: f32) -> f32 {
    octave * (st.abs().max(0.05) / 12.0).powf(SLIDE_EXP)
}

/// Pitch change (semitones) when the bar moves `x` metres towards the bridge
/// on a string sounding over `len` metres.
#[inline]
pub fn shift(x: f32, len: f32) -> f32 {
    let r = (x / len).clamp(-0.5, 0.5);
    // −12 log2(1 − r), third order.
    17.312_34 * r * (1.0 + r * (0.5 + r * 0.333))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Glass sustains less, the more so the lower the note; brass a little
    /// longer; never as much as the string loses anyway.
    #[test]
    fn a_light_bar_holds_the_string_less_well() {
        // The lowest string of C6: impedance about 0.65 kg/s.
        let per_s = |m: Steel, f0: f64| 8.686 * f64::from(m.make().loss(0.65, f0)) * f0;
        assert_eq!(per_s(Steel::Chrome, 131.0), 0.0);
        let (low, high) = (per_s(Steel::Glass, 131.0), per_s(Steel::Glass, 524.0));
        assert!((1.0..4.5).contains(&low) && high < 0.4 * low, "{low:.2} and {high:.2} dB/s");
        assert!((-0.2..0.0).contains(&per_s(Steel::Brass, 131.0)));
    }

    #[test]
    fn a_slide_is_smooth_and_lands() {
        let mut p = Path::at(48.0);
        p.go(60.0, 0.9);
        let dt = 1.0 / 6000.0;
        let mut last = p.pos();
        let mut fastest = 0.0f32;
        for k in 0..5400 {
            p.step(dt);
            let x = p.pos();
            assert!((x - last).abs() < 0.02, "jump at {k}");
            fastest = fastest.max(p.speed());
            last = x;
            // Redirected half way, without a corner.
            if k == 2700 {
                assert!((x - 54.0).abs() < 0.05);
            }
        }
        assert!((p.pos() - 60.0).abs() < 1e-3 && !p.moving());
        // Peak speed of a minimum-jerk move: 1.875 × the mean.
        assert!((fastest / (12.0 / 0.9) - 1.875).abs() < 0.02, "{fastest}");
    }

    #[test]
    fn a_redirected_slide_keeps_its_speed() {
        let mut p = Path::at(0.0);
        p.go(7.0, 0.5);
        for _ in 0..1500 {
            p.step(1.0 / 6000.0);
        }
        let (x, v) = (p.pos(), p.speed());
        p.go(3.0, 0.4);
        assert!((p.pos() - x).abs() < 1e-4 && (p.speed() - v).abs() < 0.05);
        for _ in 0..3000 {
            p.step(1.0 / 6000.0);
        }
        assert!((p.pos() - 3.0).abs() < 1e-3);
    }

    #[test]
    fn vibrato_matches_the_recording() {
        // ±10 cents at the twelfth fret; about twice that near the 23rd.
        let x = 10.0 * M_PER_CENT;
        let a = 100.0 * shift(x, 0.5715 / 2.0);
        let b = 100.0 * shift(x, 0.5715 / 2f32.powf(22.75 / 12.0));
        assert!((a - 10.0).abs() < 0.4, "{a}");
        assert!((17.0..21.0).contains(&b), "{b}");
    }
}
