//! The room around the amplifier, or around the lap: two microphones a
//! step apart, the first reflections of floor and walls, and a short dense
//! tail (an eight-line feedback network). It exists so that a mono
//! instrument does not sound as if it were kept in a drawer. [DESIGN]

use super::simd::F4;
use super::{HOP, HighPass};

const LINES: usize = 8;
/// Line lengths, seconds: mutually incommensurate, 23–61 ms.
const LEN_S: [f64; LINES] = [0.0231, 0.0277, 0.0319, 0.0373, 0.0419, 0.0487, 0.0547, 0.0613];
/// Early reflections (seconds, gain) for the left and right microphone.
const EARLY: [[(f64, f32); 5]; 2] = [
    [(0.0043, 0.62), (0.0091, 0.41), (0.0137, -0.36), (0.0196, 0.28), (0.0268, -0.21)],
    [(0.0057, 0.58), (0.0083, 0.44), (0.0159, -0.33), (0.0211, 0.27), (0.0289, 0.20)],
];
/// Corner of the loss in every line, Hz.
const DARK_HZ: f64 = 4600.0;

/// Every delay is much longer than a hop, so a whole hop of each can be read
/// before any of it is written.
pub struct Room {
    /// The last 40 ms: a ring, its first `HOP` samples repeated at the end.
    pre: Vec<f32>,
    pw: usize,
    early: [[(usize, f32); 5]; 2],
    lines: [Vec<f32>; LINES],
    pos: [usize; LINES],
    /// One low-pass per line, all alike: y = b·(x + x₁) + a·y₁.
    b: F4,
    a: F4,
    x1: [F4; 2],
    y1: [F4; 2],
    fb: [F4; 2],
    hp: HighPass,
    pub energy: f32,
    clean: bool,
}

/// Rows and columns change places.
#[inline(always)]
fn turn(m: [[f32; 8]; 8]) -> [[f32; 8]; 8] {
    std::array::from_fn(|i| std::array::from_fn(|j| m[j][i]))
}

impl Room {
    pub fn new(fs: f64) -> Self {
        let t60 = 0.62;
        let fb = LEN_S.map(|t| 10f64.powf(-3.0 * t / t60) as f32);
        let k = (std::f64::consts::PI * DARK_HZ / fs).tan();
        Self {
            pre: vec![0.0; ((0.04 * fs) as usize).next_power_of_two() + HOP],
            pw: 0,
            early: EARLY.map(|e| e.map(|(t, g)| ((t * fs) as usize, g))),
            lines: LEN_S.map(|t| vec![0.0; (t * fs) as usize + 1]),
            pos: [0; LINES],
            b: F4::splat((k / (1.0 + k)) as f32),
            a: F4::splat(((1.0 - k) / (1.0 + k)) as f32),
            x1: [F4::splat(0.0); 2],
            y1: [F4::splat(0.0); 2],
            fb: [0, 4].map(|i| F4::new(std::array::from_fn(|k| fb[i + k]))),
            hp: HighPass::new(170.0, fs),
            energy: 0.0,
            clean: true,
        }
    }

    /// Returns what the room adds to each microphone.
    pub fn block(&mut self, mut x: [f32; HOP]) -> [[f32; HOP]; 2] {
        self.clean = false;
        let ring = self.pre.len() - HOP;
        self.hp.block(&mut x);
        self.pre[self.pw..self.pw + HOP].copy_from_slice(&x);
        if self.pw == 0 {
            self.pre[ring..].copy_from_slice(&x);
        }
        let mut e = [[0.0f32; HOP]; 2];
        for (o, taps) in e.iter_mut().zip(&self.early) {
            for &(d, g) in taps {
                let k = self.pw.wrapping_sub(d) & (ring - 1);
                let past: &[f32; HOP] = self.pre[k..k + HOP].try_into().expect("hop");
                for i in 0..HOP {
                    o[i] += g * past[i];
                }
            }
        }
        self.pw = (self.pw + HOP) & (ring - 1);

        let mut m = [[0.0f32; HOP]; LINES];
        for (m, (l, p)) in m.iter_mut().zip(self.lines.iter().zip(self.pos)) {
            let n = HOP.min(l.len() - p);
            m[..n].copy_from_slice(&l[p..p + n]);
            m[n..].copy_from_slice(&l[..HOP - n]);
        }
        let mut m = turn(m);
        let two = F4::splat(2.0 / LINES as f32);
        for i in 0..HOP {
            let row: [F4; 2] = [0, 4].map(|k| F4::new(m[i][k..k + 4].try_into().expect("four lines")));
            let mut y = row;
            for k in 0..2 {
                let v = self.b * (row[k] + self.x1[k]) + self.a * self.y1[k];
                self.x1[k] = row[k];
                self.y1[k] = v;
                y[k] = v * self.fb[k];
            }
            // Householder mixing: every line feeds every other.
            let four = (y[0] + y[1]).array();
            let s = F4::splat(four[0] + four[1] + four[2] + four[3]) * two;
            let feed = F4::splat(0.5 * (e[0][i] + e[1][i]));
            for k in 0..2 {
                m[i][4 * k..4 * k + 4].copy_from_slice(&(y[k] - s + feed).array());
            }
            e[0][i] += 0.42 * (four[0] - four[2]);
            e[1][i] += 0.42 * (four[1] - four[3]);
        }
        for (m, (l, p)) in turn(m).iter().zip(self.lines.iter_mut().zip(&mut self.pos)) {
            let n = HOP.min(l.len() - *p);
            l[*p..*p + n].copy_from_slice(&m[..n]);
            l[..HOP - n].copy_from_slice(&m[n..]);
            *p = if *p + HOP < l.len() { *p + HOP } else { *p + HOP - l.len() };
        }
        let loud: f32 = e[0].iter().zip(&e[1]).map(|(l, r)| l.abs() + r.abs()).sum();
        self.energy = 0.996 * self.energy + 0.0005 * loud;
        e
    }

    pub fn clear(&mut self) {
        if self.clean {
            return;
        }
        self.clean = true;
        self.pre.fill(0.0);
        for l in &mut self.lines {
            l.fill(0.0);
        }
        (self.x1, self.y1) = ([F4::splat(0.0); 2], [F4::splat(0.0); 2]);
        self.hp.clear();
        self.energy = 0.0;
    }
}
