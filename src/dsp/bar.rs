//! How a hand moves a steel bar.
//!
//! Measured on recordings (docs/CIRCUIT.md §4): a slide is a minimum-jerk
//! movement *in pitch* (7 cents rms from the ideal curve over eleven
//! semitones), and its duration grows with about the 0.4 power of the
//! interval: 0.33 s for a semitone, 0.92 s for an octave, unhurried. The
//! vibrato is the bar rolling a couple of millimetres either side of the
//! note, about five times a second, so its width in cents grows as the
//! string gets shorter.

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
