//! The room around the amplifier, or around the lap: two microphones a
//! step apart, the first reflections of floor and walls, and a short dense
//! tail (an eight-line feedback network). It exists so that a mono
//! instrument does not sound as if it were kept in a drawer. [DESIGN]

use super::{HighPass, LowPass};

const LINES: usize = 8;
/// Line lengths, seconds: mutually incommensurate, 23–61 ms.
const LEN_S: [f64; LINES] = [0.0231, 0.0277, 0.0319, 0.0373, 0.0419, 0.0487, 0.0547, 0.0613];
/// Early reflections (seconds, gain) for the left and right microphone.
const EARLY: [[(f64, f32); 5]; 2] = [
    [(0.0043, 0.62), (0.0091, 0.41), (0.0137, -0.36), (0.0196, 0.28), (0.0268, -0.21)],
    [(0.0057, 0.58), (0.0083, 0.44), (0.0159, -0.33), (0.0211, 0.27), (0.0289, 0.20)],
];

pub struct Room {
    pre: Vec<f32>,
    pw: usize,
    early: [[(usize, f32); 5]; 2],
    lines: [Vec<f32>; LINES],
    pos: [usize; LINES],
    lp: [LowPass; LINES],
    hp: HighPass,
    fb: [f32; LINES],
    pub energy: f32,
}

impl Room {
    pub fn new(fs: f64) -> Self {
        let t60 = 0.62;
        Self {
            pre: vec![0.0; ((0.04 * fs) as usize).next_power_of_two()],
            pw: 0,
            early: EARLY.map(|e| e.map(|(t, g)| ((t * fs) as usize, g))),
            lines: LEN_S.map(|t| vec![0.0; (t * fs) as usize + 1]),
            pos: [0; LINES],
            lp: [LowPass::new(4600.0, fs); LINES],
            hp: HighPass::new(170.0, fs),
            fb: LEN_S.map(|t| 10f64.powf(-3.0 * t / t60) as f32),
            energy: 0.0,
        }
    }

    /// Returns what the room adds to each microphone.
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let mask = self.pre.len() - 1;
        let x = self.hp.run(x);
        self.pre[self.pw & mask] = x;
        let mut e = [0.0f32; 2];
        for (o, taps) in e.iter_mut().zip(&self.early) {
            for &(d, g) in taps {
                *o += g * self.pre[self.pw.wrapping_sub(d) & mask];
            }
        }
        self.pw = self.pw.wrapping_add(1);
        let mut y = [0.0f32; LINES];
        for k in 0..LINES {
            y[k] = self.lp[k].run(self.lines[k][self.pos[k]]) * self.fb[k];
        }
        // Householder mixing: every line feeds every other.
        let s: f32 = y.iter().sum::<f32>() * (2.0 / LINES as f32);
        let feed = 0.5 * (e[0] + e[1]);
        for k in 0..LINES {
            self.lines[k][self.pos[k]] = y[k] - s + feed;
            self.pos[k] = if self.pos[k] + 1 == self.lines[k].len() { 0 } else { self.pos[k] + 1 };
        }
        let l = e[0] + 0.42 * (y[0] - y[2] + y[4] - y[6]);
        let r = e[1] + 0.42 * (y[1] - y[3] + y[5] - y[7]);
        self.energy = 0.9995 * self.energy + 0.0005 * (l.abs() + r.abs());
        (l, r)
    }

    pub fn clear(&mut self) {
        self.pre.fill(0.0);
        for l in &mut self.lines {
            l.fill(0.0);
        }
        for l in &mut self.lp {
            l.clear();
        }
        self.hp.clear();
        self.energy = 0.0;
    }
}
