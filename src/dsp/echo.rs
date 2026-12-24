//! A tape echo with one playback head: a warm, slightly unsteady repeat that
//! loses its top every time round. The steel player's hall when the hall is
//! a kitchen. [DESIGN]

use super::{HOP, HighPass, LowPass, tanh_fast};

pub struct Echo {
    /// The tape, a ring just long enough for the longest repeat.
    buf: Vec<f32>,
    w: usize,
    // Slow things and long delays are in double precision: in single, a
    // clock this slow drifts and a delay this long moves in steps.
    fs: f64,
    /// Seconds between the heads as the motor follows the knob, and how much
    /// closer it gets every hop.
    time: f64,
    k_time: f64,
    /// Tape length between the heads at the end of the last hop, samples.
    d: f64,
    lp: [LowPass; 2],
    hp: HighPass,
    wow: f64,
    flutter: f64,
    pub energy: f32,
    clean: bool,
}

/// Repeats, seconds. The shortest is still much longer than a hop, so what
/// is written during one is never read in it.
pub const MIN_S: f32 = 0.04;
pub const MAX_S: f32 = 0.65;

impl Echo {
    pub fn new(fs: f64) -> Self {
        let n = (f64::from(MAX_S) * 1.001 * fs) as usize + 2 * HOP;
        Self {
            buf: vec![0.0; n],
            w: 0,
            fs,
            time: 0.14,
            k_time: 1.0 - (-(HOP as f64) / (0.09 * fs)).exp(),
            d: 0.14 * fs,
            lp: [LowPass::new(3600.0, fs), LowPass::new(5200.0, fs)],
            hp: HighPass::new(110.0, fs),
            wow: 0.0,
            flutter: 0.0,
            energy: 0.0,
            clean: true,
        }
    }

    /// `amount` 0..1 sets both the level of the repeats and how many follow.
    pub fn block(&mut self, x: &[f32; HOP], amount: f32, seconds: f32) -> [f32; HOP] {
        self.clean = false;
        // The motor settles on the knob, it does not creep towards it for ever.
        let goal = f64::from(seconds.clamp(MIN_S, MAX_S));
        self.time = if (goal - self.time).abs() < 1e-5 { goal } else { self.time + (goal - self.time) * self.k_time };
        self.wow = (self.wow + 0.83 * HOP as f64 / self.fs).fract();
        self.flutter = (self.flutter + 6.9 * HOP as f64 / self.fs).fract();
        let tri = |p: f64| 4.0 * (p - 0.5).abs() - 1.0;
        let d = self.time * (1.0 + 7e-4 * tri(self.wow) + 1.2e-4 * tri(self.flutter)) * self.fs;
        let slope = (d - self.d) / HOP as f64;
        let n = self.buf.len();
        let y: [f32; HOP] = std::array::from_fn(|k| {
            let d = self.d + slope * (k + 1) as f64;
            let i = d as usize;
            let f = (d - i as f64) as f32;
            let at = |back: usize| self.buf[if self.w + k >= back { self.w + k - back } else { self.w + k + n - back }];
            // Catmull–Rom between tape samples.
            let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            p1 + 0.5 * f * (p2 - p0 + f * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + f * (3.0 * (p1 - p2) + p3 - p0)))
        });
        self.d = d;
        let fb = 0.12 + 0.46 * amount;
        let mut r: [f32; HOP] = std::array::from_fn(|k| x[k] + fb * y[k]);
        self.hp.block(&mut r);
        // The tape rounds what is loud before it loses what is high.
        for r in &mut r {
            *r = 0.8 * tanh_fast(*r * 1.25);
        }
        self.lp[0].block(&mut r);
        self.lp[1].block(&mut r);
        for r in r {
            self.buf[self.w] = r;
            self.w = if self.w + 1 == n { 0 } else { self.w + 1 };
        }
        self.energy = 0.996 * self.energy + 0.0005 * y.iter().map(|y| y.abs()).sum::<f32>();
        y
    }

    pub fn clear(&mut self) {
        if self.clean {
            return;
        }
        self.clean = true;
        self.buf.fill(0.0);
        for l in &mut self.lp {
            l.clear();
        }
        self.hp.clear();
        self.energy = 0.0;
    }
}
