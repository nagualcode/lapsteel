//! Loudspeakers and the microphone in front of them. Parametric, from
//! published responses of guitar speakers of the period [DESIGN]: the big
//! amp's open-backed 2×12, and the student amp's single 8" that has no real
//! bass, a nasal shoulder, and a bright hump before it gives up at 5 kHz.
//! MIC moves from the dust cap (brighter) to the cone edge (darker).

use super::{Biquad, Bq};

#[derive(Clone, Copy, PartialEq)]
pub enum Box {
    Eight,
    TwoTwelve,
}

pub struct Cab {
    bq: [Biquad; 8],
    fs: f64,
    set: Option<(Box, f32)>,
}

impl Cab {
    pub fn new(fs: f64) -> Self {
        let mut c = Self { bq: [Biquad::default(); 8], fs, set: None };
        c.set(Box::Eight, 0.35);
        c
    }

    pub fn set(&mut self, kind: Box, mic: f32) {
        if self.set.is_some_and(|(k, m)| k == kind && (m - mic).abs() < 1e-4) {
            return;
        }
        self.set = Some((kind, mic));
        let fs = self.fs;
        let m = f64::from(mic);
        let b = &mut self.bq;
        match kind {
            Box::TwoTwelve => {
                let lp = 6800.0 * (1.0 - 0.5 * m);
                b[0].set(Bq::Hp, 72.0, 0.85, fs);
                b[1].set(Bq::Peak(3.0), 105.0, 1.3, fs);
                b[2].set(Bq::Peak(-2.5), 420.0, 1.0, fs);
                b[3].set(Bq::Peak(3.5 - 2.5 * m), 2400.0, 1.3, fs);
                b[4].set(Bq::Peak(2.5 - 3.0 * m), 4200.0, 2.2, fs);
                b[5].set(Bq::Lp, lp, 0.8, fs);
                b[6].set(Bq::Lp, lp * 1.25, 0.6, fs);
                b[7].set(Bq::Peak(1.5 + 1.5 * m), 180.0, 0.8, fs);
            }
            Box::Eight => {
                let lp = 6200.0 * (1.0 - 0.45 * m);
                b[0].set(Bq::Hp, 105.0, 1.0, fs);
                b[1].set(Bq::Peak(3.5), 165.0, 1.4, fs);
                b[2].set(Bq::Peak(-2.0), 520.0, 0.9, fs);
                b[3].set(Bq::Peak(4.0 - 2.5 * m), 2300.0, 1.4, fs);
                b[4].set(Bq::Peak(3.0 - 3.0 * m), 3600.0, 2.4, fs);
                b[5].set(Bq::Lp, lp, 0.9, fs);
                b[6].set(Bq::Lp, lp * 1.2, 0.6, fs);
                b[7].set(Bq::Peak(1.5 + 1.5 * m), 230.0, 0.8, fs);
            }
        }
    }

    /// A stretch of signal, in place.
    pub fn block(&mut self, x: &mut [f32]) {
        for x in x {
            *x = self.bq.iter_mut().fold(f64::from(*x), |x, b| b.run(x)) as f32;
        }
    }

    pub fn clear(&mut self) {
        for b in &mut self.bq {
            b.clear();
        }
    }
}
