//! Four floats that go through the processor together.
//!
//! Plain arrays and short loops are usually enough for the compiler to find
//! the vector instructions by itself, and most of the instrument relies on
//! that. The loops of the strings do not: too many values are alive at once,
//! and it loses its way among shuffles. This type spells the vectors out,
//! with the instructions every 64-bit PC (SSE2) and every ARM (NEON) has,
//! and plain arrays anywhere else. Same operations, same order, same
//! rounding on all of them; no fused multiply-add.

use std::ops::{Add, Mul, Sub};

#[cfg(target_arch = "aarch64")]
use std::arch::aarch64::*;
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;

#[cfg(target_arch = "x86_64")]
type Raw = __m128;
#[cfg(target_arch = "aarch64")]
type Raw = float32x4_t;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
type Raw = [f32; 4];

#[derive(Clone, Copy)]
pub struct F4(Raw);

/// One implementation per kind of processor, chosen when compiling.
/// SAFETY of all of them: the instructions are part of the base set of the
/// architecture, and every pointer comes from a reference to as many floats
/// as are read or written.
macro_rules! per_cpu {
    (x86: $x:expr, arm: $a:expr, plain: $p:expr) => {{
        #[cfg(target_arch = "x86_64")]
        #[allow(unused_unsafe)]
        let r = unsafe { $x };
        #[cfg(target_arch = "aarch64")]
        #[allow(unused_unsafe)]
        let r = unsafe { $a };
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let r = $p;
        r
    }};
}

impl F4 {
    #[inline(always)]
    pub fn splat(v: f32) -> Self {
        Self(per_cpu!(x86: _mm_set1_ps(v), arm: vdupq_n_f32(v), plain: [v; 4]))
    }

    #[inline(always)]
    pub fn new(v: [f32; 4]) -> Self {
        Self(per_cpu!(x86: _mm_loadu_ps(v.as_ptr()), arm: vld1q_f32(v.as_ptr()), plain: v))
    }

    /// The first four of a slice.
    #[inline(always)]
    pub fn of(v: &[f32]) -> Self {
        Self::new([v[0], v[1], v[2], v[3]])
    }

    #[inline(always)]
    pub fn array(self) -> [f32; 4] {
        let mut v = [0.0f32; 4];
        per_cpu!(x86: _mm_storeu_ps(v.as_mut_ptr(), self.0), arm: vst1q_f32(v.as_mut_ptr(), self.0), plain: v = self.0);
        v
    }

    /// Two pairs, straight from memory.
    #[inline(always)]
    pub fn pairs(a: &[f32; 2], b: &[f32; 2]) -> Self {
        // SAFETY: four floats either way.
        Self(unsafe { std::mem::transmute::<[[f32; 2]; 2], Raw>([*a, *b]) })
    }

    /// And back.
    #[inline(always)]
    pub fn into_pairs(self) -> [[f32; 2]; 2] {
        // SAFETY: four floats either way.
        unsafe { std::mem::transmute::<Raw, [[f32; 2]; 2]>(self.0) }
    }

    /// Add the four lanes of each of `v` to a sum of its own.
    #[inline(always)]
    pub fn add_up(v: &[Self], out: &mut [f32]) {
        let (mut v, mut out) = (v.chunks_exact(4), out.chunks_exact_mut(4));
        for (v, out) in (&mut v).zip(&mut out) {
            // Four rows of four, turned on their side.
            let (a, b) = (v[0].firsts(v[1]), v[2].firsts(v[3]));
            let (c, d) = (v[0].seconds(v[1]), v[2].seconds(v[3]));
            let sum = (a.firsts(b) + c.firsts(d)) + (a.seconds(b) + c.seconds(d));
            let sum = sum + Self::of(out);
            out.copy_from_slice(&sum.array());
        }
        for (v, out) in v.remainder().iter().zip(out.into_remainder()) {
            let v = v.array();
            *out += (v[0] + v[1]) + (v[2] + v[3]);
        }
    }

    /// (a₀, a₂, b₀, b₂): the first of every pair.
    #[inline(always)]
    pub fn firsts(self, b: Self) -> Self {
        Self(per_cpu!(
            x86: _mm_shuffle_ps::<0b10_00_10_00>(self.0, b.0),
            arm: vuzp1q_f32(self.0, b.0),
            plain: [self.0[0], self.0[2], b.0[0], b.0[2]]
        ))
    }

    /// (a₁, a₃, b₁, b₃): the second of every pair.
    #[inline(always)]
    pub fn seconds(self, b: Self) -> Self {
        Self(per_cpu!(
            x86: _mm_shuffle_ps::<0b11_01_11_01>(self.0, b.0),
            arm: vuzp2q_f32(self.0, b.0),
            plain: [self.0[1], self.0[3], b.0[1], b.0[3]]
        ))
    }

    /// (a₀, b₀, a₁, b₁) and (a₂, b₂, a₃, b₃).
    #[inline(always)]
    pub fn woven(self, b: Self) -> (Self, Self) {
        per_cpu!(
            x86: (Self(_mm_unpacklo_ps(self.0, b.0)), Self(_mm_unpackhi_ps(self.0, b.0))),
            arm: (Self(vzip1q_f32(self.0, b.0)), Self(vzip2q_f32(self.0, b.0))),
            plain: (Self([self.0[0], b.0[0], self.0[1], b.0[1]]), Self([self.0[2], b.0[2], self.0[3], b.0[3]]))
        )
    }

    /// (b₃, a₀, a₁, a₂): one place later, what fell off `b` coming in.
    #[inline(always)]
    pub fn after(self, b: Self) -> Self {
        Self(per_cpu!(
            x86: { let t = _mm_shuffle_ps::<0b00_00_11_11>(b.0, self.0); _mm_shuffle_ps::<0b10_01_10_00>(t, self.0) },
            arm: vextq_f32::<3>(b.0, self.0),
            plain: [b.0[3], self.0[0], self.0[1], self.0[2]]
        ))
    }

    #[inline(always)]
    pub fn max(self, b: Self) -> Self {
        Self(per_cpu!(
            x86: _mm_max_ps(self.0, b.0),
            arm: vmaxq_f32(self.0, b.0),
            plain: std::array::from_fn(|i| if self.0[i] > b.0[i] { self.0[i] } else { b.0[i] })
        ))
    }

    #[inline(always)]
    pub fn min(self, b: Self) -> Self {
        Self(per_cpu!(
            x86: _mm_min_ps(self.0, b.0),
            arm: vminq_f32(self.0, b.0),
            plain: std::array::from_fn(|i| if self.0[i] < b.0[i] { self.0[i] } else { b.0[i] })
        ))
    }

    #[inline(always)]
    pub fn abs(self) -> Self {
        Self(per_cpu!(
            x86: _mm_andnot_ps(_mm_set1_ps(-0.0), self.0),
            arm: vabsq_f32(self.0),
            plain: self.0.map(f32::abs)
        ))
    }

    /// Every lane in [0, 1).
    #[inline(always)]
    pub fn all_unit(self) -> bool {
        per_cpu!(
            x86: _mm_movemask_ps(_mm_and_ps(_mm_cmpge_ps(self.0, _mm_setzero_ps()), _mm_cmplt_ps(self.0, _mm_set1_ps(1.0)))) == 15,
            arm: vminvq_u32(vandq_u32(vcgeq_f32(self.0, vdupq_n_f32(0.0)), vcltq_f32(self.0, vdupq_n_f32(1.0)))) != 0,
            plain: self.0.iter().all(|v| (0.0..1.0).contains(v))
        )
    }
}

impl Add for F4 {
    type Output = Self;
    #[inline(always)]
    fn add(self, b: Self) -> Self {
        Self(per_cpu!(x86: _mm_add_ps(self.0, b.0), arm: vaddq_f32(self.0, b.0), plain: std::array::from_fn(|i| self.0[i] + b.0[i])))
    }
}

impl Sub for F4 {
    type Output = Self;
    #[inline(always)]
    fn sub(self, b: Self) -> Self {
        Self(per_cpu!(x86: _mm_sub_ps(self.0, b.0), arm: vsubq_f32(self.0, b.0), plain: std::array::from_fn(|i| self.0[i] - b.0[i])))
    }
}

impl Mul for F4 {
    type Output = Self;
    #[inline(always)]
    fn mul(self, b: Self) -> Self {
        Self(per_cpu!(x86: _mm_mul_ps(self.0, b.0), arm: vmulq_f32(self.0, b.0), plain: std::array::from_fn(|i| self.0[i] * b.0[i])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_does_what_the_arrays_say() {
        let (a, b) = ([1.5f32, -2.25, 0.0, 7.0e-3], [-4.0f32, 0.3, 1.0e8, 0.5]);
        let (x, y) = (F4::new(a), F4::new(b));
        let each = |f: fn(f32, f32) -> f32| -> [f32; 4] { std::array::from_fn(|i| f(a[i], b[i])) };
        assert_eq!((x + y).array(), each(|p, q| p + q));
        assert_eq!((x - y).array(), each(|p, q| p - q));
        assert_eq!((x * y).array(), each(|p, q| p * q));
        assert_eq!(x.max(y).array(), each(f32::max));
        assert_eq!(x.min(y).array(), each(f32::min));
        assert_eq!(x.abs().array(), a.map(f32::abs));
        assert_eq!(x.firsts(y).array(), [a[0], a[2], b[0], b[2]]);
        assert_eq!(x.seconds(y).array(), [a[1], a[3], b[1], b[3]]);
        assert_eq!(x.woven(y).0.array(), [a[0], b[0], a[1], b[1]]);
        assert_eq!(x.woven(y).1.array(), [a[2], b[2], a[3], b[3]]);
        assert_eq!(x.after(y).array(), [b[3], a[0], a[1], a[2]]);
        assert_eq!(F4::pairs(&[1.0, 2.0], &[3.0, 4.0]).array(), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(x.into_pairs(), [[a[0], a[1]], [a[2], a[3]]]);
        let rows: Vec<F4> = (0..6).map(|i| F4::new([i as f32, 10.0, 100.0 * i as f32, 0.5])).collect();
        let mut sum = [1.0f32; 6];
        F4::add_up(&rows, &mut sum);
        assert_eq!(sum, std::array::from_fn(|i| 1.0 + 101.0 * i as f32 + 10.5));
        assert!(F4::new([0.0, 0.5, 0.999, 0.1]).all_unit());
        for bad in [-1.0e-6, 1.0, 2.0, f32::NAN] {
            assert!(!F4::new([0.0, 0.5, bad, 0.1]).all_unit(), "{bad}");
        }
    }
}
