//! The stage amp's spring tank (two springs, long decay):
//! driver 12AT7 through a 500 pF coupling (thin, bright send) and a
//! transformer that saturates when hit hard, two dispersive spring lines
//! (cascades of stretched all-passes in a feedback delay: the "drip" is
//! low frequencies arriving before high ones, again at every echo), and
//! the recovery stage. After Välimäki, Parker & Abel (2010); transit times,
//! decay and the 4 kHz dispersion corner are those of such tanks in general,
//! not of a particular one [DESIGN].

use super::simd::F4;
use super::{HighPass, LowPass, TICK};

const N_AP: usize = 40;
/// Samples of the slow clock worked out together. The all-passes are
/// stretched over at least five samples and the line is a thousand long, so
/// nothing that goes in comes back within four.
const STEP: usize = 4;

/// One spring: `N_AP` stretched all-passes (a + z^-K)/(1 + a z^-K) sharing
/// one stride K, inside a lossy feedback delay.
struct Spring {
    a: f32,
    delay: Vec<f32>,
    dpos: usize,
    fb: f32,
    damp: LowPass,
    last: f32,
}

impl Spring {
    fn new(fs: f64, k: usize, transit_s: f64, t60: f64, a: f32) -> Self {
        let len = ((transit_s * fs) as usize).max(STEP);
        let ap_delay = N_AP as f64 * k as f64 * (1.0 - f64::from(a)) / (1.0 + f64::from(a));
        let loop_s = (len as f64 + ap_delay) / fs;
        Self { a, delay: vec![0.0; len], dpos: 0, fb: 10f64.powf(-3.0 * loop_s / t60) as f32, damp: LowPass::new(4200.0, fs), last: 0.0 }
    }

    /// What comes out at the far end during the next step, and what the
    /// near end gets: the drive and the echo of a moment ago.
    #[inline(always)]
    fn ends(&mut self, x: [f32; STEP]) -> ([f32; STEP], [f32; STEP]) {
        let len = self.delay.len();
        let out: [f32; STEP] = std::array::from_fn(|i| self.delay[if self.dpos + i < len { self.dpos + i } else { self.dpos + i - len }]);
        let mut back = [self.last, out[0], out[1], out[2]];
        self.last = out[3];
        self.damp.block(&mut back);
        (out, std::array::from_fn(|i| x[i] + self.fb * back[i]))
    }

    #[inline(always)]
    fn send(&mut self, s: [f32; STEP]) {
        let len = self.delay.len();
        for s in s {
            self.delay[self.dpos] = s;
            self.dpos = if self.dpos + 1 == len { 0 } else { self.dpos + 1 };
        }
    }

    fn clear(&mut self) {
        self.delay.fill(0.0);
        self.damp.clear();
        self.last = 0.0;
    }
}

/// Springs pass nothing above 5 kHz, so they run at half the internal rate.
pub struct Tank {
    send_hp: HighPass,
    xfmr_hp: HighPass,
    springs: [Spring; 2],
    /// Stretch of the all-passes, samples of the slow clock.
    k: usize,
    /// Their memories, `N_AP` for each spring in turn: rings of `ring`
    /// samples, the first `STEP` of each repeated past its end.
    ap: Vec<f32>,
    ring: usize,
    pos: usize,
    ret_hp: HighPass,
    ret_lp: LowPass,
    y: [f32; 2],
    pub energy: f32,
    clean: bool,
}

impl Tank {
    pub fn new(fs: f64) -> Self {
        let slow = 0.5 * fs;
        let k = (slow / (2.0 * 4300.0)).round().max(STEP as f64) as usize;
        let ring = (k + STEP).next_power_of_two();
        Self {
            // 500 pF into the driver's 1 MΩ grid leak.
            send_hp: HighPass::new(318.0, fs),
            xfmr_hp: HighPass::new(90.0, fs),
            springs: [Spring::new(slow, k, 0.0335, 2.8, 0.62), Spring::new(slow, k, 0.0411, 2.5, 0.58)],
            k,
            ap: vec![0.0; 2 * N_AP * (ring + STEP)],
            ring,
            pos: 0,
            ret_hp: HighPass::new(120.0, slow),
            ret_lp: LowPass::new(5200.0, slow),
            y: [0.0; 2],
            energy: 0.0,
            clean: true,
        }
    }

    /// One step down both springs: the all-passes of the two take turns, so
    /// that neither waits for its own last sum.
    #[inline(always)]
    fn springs(&mut self, x: [f32; STEP]) -> [[f32; STEP]; 2] {
        let (out_a, near_a) = self.springs[0].ends(x);
        let (out_b, near_b) = self.springs[1].ends(x.map(|x| -x));
        let mut s = [F4::new(near_a), F4::new(near_b)];
        let a = [F4::splat(self.springs[0].a), F4::splat(self.springs[1].a)];
        let b = [0, 1].map(|i| F4::splat(1.0 - self.springs[i].a * self.springs[i].a));
        let (pos, ring) = (self.pos, self.ring);
        let from = pos.wrapping_sub(self.k) & (ring - 1);
        for pair in self.ap.chunks_exact_mut(2 * (ring + STEP)) {
            let (p, q) = pair.split_at_mut(ring + STEP);
            for (i, row) in [p, q].into_iter().enumerate() {
                let old = F4::new(row[from..from + STEP].try_into().expect("step"));
                let new = (s[i] - a[i] * old).array();
                row[pos..pos + STEP].copy_from_slice(&new);
                if pos == 0 {
                    row[ring..].copy_from_slice(&new);
                }
                s[i] = a[i] * s[i] + b[i] * old;
            }
        }
        self.pos = (pos + STEP) & (ring - 1);
        self.springs[0].send(s[0].array());
        self.springs[1].send(s[1].array());
        [out_a, out_b]
    }

    /// `x`: the signal at the driver's grid (volts). Returns the recovered
    /// reverb, scaled to the same order of level.
    pub fn block(&mut self, x: &[f32; TICK]) -> [f32; TICK] {
        self.clean = false;
        // Driver: 12AT7 paralleled into the tank transformer; the iron and
        // the tube flatten loud sends (the famous splash).
        let mut s = *x;
        self.send_hp.block(&mut s);
        for s in &mut s {
            let v = *s * (1.0 / 30.0);
            *s = v / (1.0 + v.abs()).sqrt();
        }
        self.xfmr_hp.block(&mut s);
        let mut y = [0.0f32; TICK / 2];
        for (s, y) in s.chunks_exact(2 * STEP).zip(y.chunks_exact_mut(STEP)) {
            let [a, b] = self.springs(std::array::from_fn(|i| 0.5 * (s[2 * i] + s[2 * i + 1])));
            for i in 0..STEP {
                y[i] = 0.55 * a[i] + 0.45 * b[i];
            }
        }
        self.ret_hp.block(&mut y);
        self.ret_lp.block(&mut y);
        self.energy = 0.984 * self.energy + 0.002 * y.iter().map(|y| y.abs()).sum::<f32>();
        // One output between two samples of the slow clock, one on it.
        let mut out = [0.0f32; TICK];
        for (out, y) in out.chunks_exact_mut(2).zip(y) {
            out[0] = 15.0 * (self.y[0] + self.y[1]);
            out[1] = 30.0 * self.y[1];
            self.y = [self.y[1], y];
        }
        out
    }

    pub fn clear(&mut self) {
        if self.clean {
            return;
        }
        self.clean = true;
        self.send_hp.clear();
        self.xfmr_hp.clear();
        for s in &mut self.springs {
            s.clear();
        }
        self.ap.fill(0.0);
        self.ret_hp.clear();
        self.ret_lp.clear();
        self.y = [0.0; 2];
        self.energy = 0.0;
    }
}
