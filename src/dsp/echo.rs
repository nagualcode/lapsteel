//! A tape echo with one playback head: a warm, slightly unsteady repeat that
//! loses its top every time round. The steel player's hall when the hall is
//! a kitchen. [DESIGN]

use super::{HighPass, LowPass, Smooth, tanh_fast};

pub struct Echo {
    buf: Vec<f32>,
    w: usize,
    fs: f32,
    time: Smooth,
    lp: [LowPass; 2],
    hp: HighPass,
    wow: f32,
    flutter: f32,
    last: f32,
    pub energy: f32,
}

/// Longest repeat, seconds.
pub const MAX_S: f32 = 0.65;

impl Echo {
    pub fn new(fs: f64) -> Self {
        let n = ((f64::from(MAX_S) + 0.05) * fs) as usize;
        Self {
            buf: vec![0.0; n.next_power_of_two()],
            w: 0,
            fs: fs as f32,
            time: Smooth::new(0.14, (1.0 / (0.09 * fs)) as f32),
            lp: [LowPass::new(3600.0, fs), LowPass::new(5200.0, fs)],
            hp: HighPass::new(110.0, fs),
            wow: 0.0,
            flutter: 0.0,
            last: 0.0,
            energy: 0.0,
        }
    }

    /// `amount` 0..1 sets both the level of the repeats and how many follow.
    #[inline]
    pub fn run(&mut self, x: f32, amount: f32, seconds: f32) -> f32 {
        let mask = self.buf.len() - 1;
        self.time.step(seconds.clamp(0.04, MAX_S));
        self.wow += 0.83 / self.fs;
        self.flutter += 6.9 / self.fs;
        if self.wow >= 1.0 {
            self.wow -= 1.0;
        }
        if self.flutter >= 1.0 {
            self.flutter -= 1.0;
        }
        let tri = |p: f32| 4.0 * (p - 0.5).abs() - 1.0;
        let wob = 1.0 + 7e-4 * tri(self.wow) + 1.2e-4 * tri(self.flutter);
        let d = self.time.v * wob * self.fs;
        let i = d as usize;
        let f = d - i as f32;
        let at = |k: usize| self.buf[self.w.wrapping_sub(i + k) & mask];
        // Catmull–Rom between tape samples.
        let (p0, p1, p2, p3) = (self.buf[self.w.wrapping_sub(i.max(1) - 1) & mask], at(0), at(1), at(2));
        let y = p1 + 0.5 * f * (p2 - p0 + f * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + f * (3.0 * (p1 - p2) + p3 - p0)));
        self.last = y;
        let fb = 0.12 + 0.46 * amount;
        let r = self.hp.run(x + fb * y);
        // The tape rounds what is loud before it loses what is high.
        let r = 0.8 * tanh_fast(r * 1.25);
        let r = self.lp[0].run(r);
        self.buf[self.w & mask] = self.lp[1].run(r);
        self.w = self.w.wrapping_add(1);
        self.energy = 0.9995 * self.energy + 0.0005 * y.abs();
        y
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
        for l in &mut self.lp {
            l.clear();
        }
        self.hp.clear();
        self.last = 0.0;
        self.energy = 0.0;
    }
}
