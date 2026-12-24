//! The loops of two or four strings, side by side.
//!
//! This is the part of the instrument that runs every sample for every
//! string, so it goes through the vector unit: each quantity is a row of
//! lanes, (vertical, lateral) of the first string, then of the second, and
//! so on. A string that sounds alone has a silent one for company. The
//! arithmetic is the same in every lane and in either size of pack, so a
//! string sounds the same to the last bit whoever it shares one with (there
//! is a test).
//!
//! What touches one string at a time (a pick, a palm, the bar) stays in
//! `string.rs` and is called from here.

use super::TICK;
use super::simd::F4;
use super::string::{AP, Outs, PAD, SteelString};

/// Taps of the interpolator in the loop.
const TAPS: usize = 6;
const _: () = assert!(TAPS <= PAD);

/// Weights of a sixth-order Lagrange interpolator for a delay `f` ∈ [0, 1)
/// past its third tap, newest first.
#[inline(always)]
fn lagrange6(f: F4) -> [F4; TAPS] {
    let k = F4::splat;
    let (a, b, c, d, e, g) = (f + k(2.0), f + k(1.0), f, f - k(1.0), f - k(2.0), f - k(3.0));
    let ab = a * b;
    let cd = c * d;
    let eg = e * g;
    let abcd = ab * cd;
    [
        b * cd * eg * k(-1.0 / 120.0),
        a * cd * eg * k(1.0 / 24.0),
        ab * d * eg * k(-1.0 / 12.0),
        ab * c * eg * k(1.0 / 12.0),
        abcd * g * k(-1.0 / 24.0),
        abcd * e * k(1.0 / 120.0),
    ]
}

/// Run one tick of `S` strings, `V` = `S`/2 rows of lanes, and add what the
/// pickup, the bridge and the air get to `o`. Call `SteelString::tick` on
/// the sounding ones first; a string that is not active just keeps the
/// others company.
#[inline(never)]
pub fn run<const S: usize, const V: usize>(mut st: [&mut SteelString; S], o: &mut Outs) {
    const { assert!(S == 2 * V && V <= 2) };
    // The same thing from each string: one row for both polarisations …
    let row = |get: &dyn Fn(&SteelString, usize) -> f32| -> [F4; V] {
        std::array::from_fn(|v| F4::new([get(st[2 * v], 0), get(st[2 * v], 1), get(st[2 * v + 1], 0), get(st[2 * v + 1], 1)]))
    };
    // … or one lane for the string as a whole.
    let one = |get: &dyn Fn(&SteelString) -> f32| -> F4 { F4::new(std::array::from_fn(|s| if s < S { get(st[s]) } else { 0.0 })) };

    let (mask, qmask) = (st[0].mask, st[0].queue.len() - 1);
    let fs = F4::splat(st[0].fs);
    let dt = F4::splat(1.0 / st[0].fs);
    let leak = F4::splat(st[0].leak);
    let law = st[0].sense.law();

    // Constant during the tick.
    let ap_a = row(&|s, _| s.ap_a);
    let b0: [[F4; V]; 3] = std::array::from_fn(|k| row(&|s, _| s.sh_b0[k]));
    let b1: [[F4; V]; 3] = std::array::from_fn(|k| row(&|s, _| s.sh_b1[k]));
    let a1: [F4; 3] = std::array::from_fn(|k| F4::splat(st[0].sh_a1[k]));
    let dg = row(&|s, p| s.dg[p]);
    let mute = row(&|s, _| s.mute_p);
    let tap: [[F4; V]; 4] = std::array::from_fn(|k| row(&|s, _| s.tap_h[k]));
    let ap_c = row(&|s, _| s.ap_c);
    let z = one(&|s| -(s.spec.z as f32));
    let k_v2 = one(&|s| (1.2 / s.period).min(0.2));
    // The two polarisations are a hair apart in length, and beat.
    let detune = row(&|s, p| if p == 0 { 0.0 } else { 0.9e-4 * s.period });
    // Doppler gain of the moving end.
    let doppler = row(&|s, _| 1.0 - s.dd);
    let dd = one(&|s| s.dd);
    let moving = st.iter().any(|s| s.dd != 0.0);

    // State, on loan from the strings.
    let mut ap: [[F4; V]; AP] = std::array::from_fn(|k| row(&|s, p| s.ap[k][p]));
    let mut sh: [[F4; V]; 3] = std::array::from_fn(|k| row(&|s, p| s.sh[k][p]));
    let mut mz = row(&|s, p| s.mute_z[p]);
    let mut g = row(&|s, p| s.g[p]);
    let mut u1 = row(&|s, p| s.ap_z[0][p]);
    let mut u2 = row(&|s, p| s.ap_z[1][p]);
    let mut disp = row(&|s, p| s.disp[p]);
    let mut d = one(&|s| s.d);
    let mut v2 = one(&|s| s.v2);
    let mut flux0 = one(&|s| s.flux0);
    let mut peak = F4::splat(0.0);
    let mut emf = F4::splat(0.0);
    let mut force = F4::splat(0.0);

    // The delay of each string, in whole cells and what is left over.
    let split = |d: F4| -> ([usize; S], F4) {
        let d = d.array();
        let whole: [usize; S] = std::array::from_fn(|s| d[s] as usize);
        (whole, F4::new(std::array::from_fn(|s| if s < S { whole[s] as f32 } else { 0.0 })))
    };
    let weights = |part: F4| -> [[F4; TAPS]; V] {
        let (lo, hi) = part.doubled();
        std::array::from_fn(|v| lagrange6([lo, hi][v] + detune[v]))
    };
    let (mut whole, mut floor) = split(d);
    let mut h = weights(d - floor);
    let near: [usize; S] = std::array::from_fn(|s| st[s].tap_i + 2);

    // Nothing that leaves the bridge is back within a stride, so its samples
    // go through each step together: the processor can then work on several
    // of them at once. A pick or a palm sits closer to the bridge than that,
    // and takes the samples one by one.
    let touched = st.iter().any(|s| s.touched());
    let stride = if touched { 1 } else { st.iter().filter(|s| s.active).map(|s| s.stride()).min().unwrap_or(TICK) };
    for from in (0..TICK).step_by(stride) {
        for s in st.iter_mut().filter(|s| s.active) {
            s.bar_end(&mut o.air[from..from + stride]);
        }
        let w0: [usize; S] = std::array::from_fn(|s| st[s].w);
        let q0: [usize; S] = std::array::from_fn(|s| st[s].qi & qmask);
        let mut x = [[F4::splat(0.0); V]; TICK];
        // Out to the bar and back.
        for (i, x) in x[..stride].iter_mut().enumerate() {
            if moving {
                d = d + dd;
                let mut part = d - floor;
                if !part.all_unit() {
                    (whole, floor) = split(d);
                    part = d - floor;
                }
                h = weights(part);
            }
            for v in 0..V {
                let [a, b] = [2 * v, 2 * v + 1].map(|s| {
                    let at = (w0[s] + i).wrapping_sub(whole[s] + 3) & mask;
                    let run: &[[f32; 2]; TAPS] = st[s].buf[at..at + TAPS].try_into().expect("run");
                    run
                });
                let mut y = h[v][0] * F4::pairs(&a[5], &b[5]);
                for k in 1..TAPS {
                    y = y + h[v][k] * F4::pairs(&a[5 - k], &b[5 - k]);
                }
                x[v] = y * doppler[v];
            }
        }
        let mut arr = [[F4::splat(0.0); V]; TICK];
        for (i, (x, arr)) in x[..stride].iter_mut().zip(&mut arr).enumerate() {
            // Stiffness.
            for z in &mut ap {
                for v in 0..V {
                    let y = ap_a[v] * x[v] + z[v];
                    z[v] = x[v] - ap_a[v] * y;
                    x[v] = y;
                }
            }
            // Waves sent to the bridge by the pick, the palm and the bar.
            for v in 0..V {
                x[v] = x[v] + F4::pairs(&st[2 * v].queue[q0[2 * v] + i], &st[2 * v + 1].queue[q0[2 * v + 1] + i]);
            }
            *arr = *x;
            // Losses.
            for k in 0..3 {
                for v in 0..V {
                    let y = b0[k][v] * x[v] + sh[k][v];
                    sh[k][v] = b1[k][v] * x[v] - a1[k] * y;
                    x[v] = y;
                }
            }
            for v in 0..V {
                mz[v] = x[v] + mute[v] * (mz[v] - x[v]);
                g[v] = g[v] + dg[v];
                x[v] = mz[v] * g[v];
            }
        }
        for (i, (x, arr)) in x[..stride].iter().zip(&arr).enumerate() {
            for v in 0..V {
                let [a, b] = x[v].into_pairs();
                st[2 * v].put(w0[2 * v] + i, a);
                st[2 * v + 1].put(w0[2 * v + 1] + i, b);
            }
            // Mean square of the wave, for the tension; force on the bridge,
            // −Z (leaving + arriving), vertical.
            let sq: [F4; V] = std::array::from_fn(|v| x[v] * x[v]);
            v2 = v2 + k_v2 * (sq[0].firsts(sq[V - 1]) + sq[0].seconds(sq[V - 1]) - v2);
            let sum: [F4; V] = std::array::from_fn(|v| x[v] + arr[v]);
            force = z * sum[0].firsts(sum[V - 1]);
            // Velocity over the pickup, smoothed by its aperture, then the
            // displacement the flux depends on.
            for v in 0..V {
                let [a, b] = [2 * v, 2 * v + 1].map(|s| {
                    let at = (w0[s] + i).wrapping_sub(near[s]) & mask;
                    let run: &[[f32; 2]; 4] = st[s].buf[at..at + 4].try_into().expect("run");
                    run
                });
                let mut y = tap[0][v] * F4::pairs(&a[3], &b[3]);
                for k in 1..4 {
                    y = y + tap[k][v] * F4::pairs(&a[3 - k], &b[3 - k]);
                }
                let u = y - arr[v];
                u1[v] = u + ap_c[v] * (u1[v] - u);
                u2[v] = u1[v] + ap_c[v] * (u2[v] - u1[v]);
                disp[v] = leak * disp[v] + dt * u2[v];
            }
            let up = disp[0].firsts(disp[V - 1]);
            let across = disp[0].seconds(disp[V - 1]);
            peak = peak.max(up.abs());
            let flux = law.flux(up, across);
            emf = (flux - flux0) * fs;
            flux0 = flux;
            let (e, f) = (emf.array(), force.array());
            for s in 0..S {
                o.emf[from + i] += e[s];
                o.force[from + i] += f[s];
            }
        }
        for s in 0..S {
            // Fingers and picks (one sample at a time).
            if touched {
                st[s].touch(w0[s], q0[s] + 1);
            }
            // Delivered.
            st[s].queue[q0[s]..q0[s] + stride].fill([0.0; 2]);
            st[s].w = w0[s].wrapping_add(stride);
            st[s].qi = q0[s] + stride;
        }
    }

    let (d, v2, flux0, peak, emf, force) = (d.array(), v2.array(), flux0.array(), peak.array(), emf.array(), force.array());
    for (s, q) in st.iter_mut().enumerate().filter(|(_, q)| q.active) {
        let get = |r: &[F4; V]| -> [f32; 2] {
            let r = r[s / 2].array();
            [r[2 * (s % 2)], r[2 * (s % 2) + 1]]
        };
        for k in 0..AP {
            q.ap[k] = get(&ap[k]);
        }
        for k in 0..3 {
            q.sh[k] = get(&sh[k]);
        }
        q.mute_z = get(&mz);
        q.g = get(&g);
        q.ap_z = [get(&u1), get(&u2)];
        q.disp = get(&disp);
        q.d = d[s];
        q.v2 = v2[s];
        q.flux0 = flux0[s];
        q.last = [emf[s], force[s]];
        q.settle(peak[s], o.emf, o.force);
    }
}
