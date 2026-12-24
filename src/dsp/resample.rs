//! Decimation from the oversampled circuit rate to the host rate:
//! cascaded half-band FIRs (Kaiser-windowed sinc, linear phase).

use super::{HOP, TICK};

const _: () = assert!(TICK == 2 * HOP);

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..60 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-14 * sum {
            break;
        }
    }
    sum
}

/// Half-band low-pass taps (odd length `n`), cutoff at a quarter of the
/// input rate.
fn halfband(n: usize, beta: f64) -> Vec<f32> {
    let m = (n - 1) as f64 / 2.0;
    let i0b = bessel_i0(beta);
    let mut h: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 - m;
            let sinc = if t == 0.0 { 0.5 } else { (std::f64::consts::PI * t * 0.5).sin() / (std::f64::consts::PI * t) };
            let r = t / m;
            let w = bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0b;
            sinc * w
        })
        .collect();
    let s: f64 = h.iter().sum();
    for v in &mut h {
        *v /= s;
    }
    h.into_iter().map(|v| v as f32).collect()
}

/// Length of the filter; the middle tap falls on an odd place, so that every
/// other tap is zero and the rest come in equal pairs.
const TAPS: usize = 71;
const MID: usize = (TAPS - 1) / 2;
const PAIRS: usize = MID.div_ceil(2);

/// Decimate by two, `HOP` output samples at a time. Of every two input
/// samples, one only meets the middle tap (a delay) and the other all the
/// rest, folded in two.
pub struct Half {
    side: [f32; PAIRS],
    centre: f32,
    /// The past, then the present: second and first of each pair of inputs.
    late: [f32; MID + HOP],
    early: [f32; MID / 2 + HOP],
}

impl Half {
    pub fn new(beta: f64) -> Self {
        let h = halfband(TAPS, beta);
        Self { side: std::array::from_fn(|j| h[2 * j]), centre: h[MID], late: [0.0; MID + HOP], early: [0.0; MID / 2 + HOP] }
    }

    /// Group delay in output samples.
    pub fn delay_out(&self) -> f64 {
        MID as f64 / 2.0
    }

    /// `2·HOP` samples in, `HOP` out.
    #[inline]
    pub fn block(&mut self, x: &[f32; 2 * HOP]) -> [f32; HOP] {
        for m in 0..HOP {
            self.early[MID / 2 + m] = x[2 * m];
            self.late[MID + m] = x[2 * m + 1];
        }
        let mut y = [0.0f32; HOP];
        for m in 0..HOP {
            y[m] = self.centre * self.early[m];
        }
        for (j, h) in self.side.iter().enumerate() {
            let new: &[f32; HOP] = self.late[MID - j..MID - j + HOP].try_into().expect("hop");
            let old: &[f32; HOP] = self.late[j..j + HOP].try_into().expect("hop");
            for m in 0..HOP {
                y[m] += h * (new[m] + old[m]);
            }
        }
        self.late.copy_within(HOP.., 0);
        self.early.copy_within(HOP.., 0);
        y
    }

    pub fn reset(&mut self) {
        self.late.fill(0.0);
        self.early.fill(0.0);
    }
}

/// Oversampling factor for a host rate: the string/pickup/amp chain runs at
/// 88.2–96 kHz (the pickup and the tubes make harmonics well above 20 kHz).
pub fn factor_for(host: f64) -> usize {
    if host < 60_000.0 { 2 } else { 1 }
}

/// Mono decimator by 1 or 2.
pub struct Decimator {
    factor: usize,
    half: Half,
}

impl Decimator {
    pub fn new(factor: usize) -> Self {
        Self { factor, half: Half::new(8.5) }
    }

    /// Latency in host samples.
    pub fn latency(&self) -> f64 {
        if self.factor == 2 { self.half.delay_out() } else { 0.0 }
    }

    /// One tick at the internal rate; the first `TICK / factor` samples of
    /// the result are at the host's.
    #[inline]
    pub fn block(&mut self, x: &[f32; TICK]) -> [f32; TICK] {
        if self.factor == 1 {
            return *x;
        }
        let mut y = [0.0f32; TICK];
        y[..HOP].copy_from_slice(&self.half.block(x));
        y
    }

    pub fn reset(&mut self) {
        self.half.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain_at(f_rel_out: f64) -> f64 {
        let mut d = Decimator::new(2);
        let mut acc: f64 = 0.0;
        for n in 0..1000 {
            let x = std::array::from_fn(|k| (std::f64::consts::TAU * f_rel_out * (n * TICK + k) as f64 / 2.0).sin() as f32);
            let y = d.block(&x);
            if n >= 500 {
                acc += y[..HOP].iter().map(|y| f64::from(*y).powi(2)).sum::<f64>();
            }
        }
        (acc / 4000.0 * 2.0).sqrt()
    }

    #[test]
    fn passband_flat_stopband_deep() {
        assert!((gain_at(0.1) - 1.0).abs() < 0.01);
        assert!((gain_at(20.0 / 48.0) - 1.0).abs() < 0.03, "{}", gain_at(20.0 / 48.0));
        assert!(gain_at(0.75) < 1e-3, "alias: {}", gain_at(0.75));
    }
}
