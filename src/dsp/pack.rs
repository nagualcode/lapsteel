//! The loops of two or four strings, side by side.
//!
//! This is the part of the instrument that runs every sample for every
//! string, so it goes through the vector unit: each quantity is a row of
//! lanes, (vertical, lateral) of the first string, then of the second, and
//! so on. A string that sounds alone has a silent one for company. Whoever
//! a string shares its pack with, it sounds the same: to the last bit as
//! long as nobody in the pack is being touched, within the rounding error
//! otherwise (there is a test).
//!
//! Nothing that leaves the bridge is back within a tick, unless the string
//! is very short. So the samples of a tick go through each step of the loop
//! together (read, filter, write, listen) and the processor can work on
//! several of them at once. A pick or a palm sits closer to the bridge than
//! that: while something touches a string, its pack takes the samples one by
//! one. What touches the strings is in `string.rs`, and called from here.

use super::TICK;
use super::pickup::Law;
use super::simd::F4;
use super::string::{AP, Outs, SteelString};

/// Taps of the interpolator in the loop.
const TAPS: usize = 6;

/// Weights of a sixth-order Lagrange interpolator for a delay `f` ∈ [0, 1)
/// past its third tap, newest first.
#[inline(always)]
fn lagrange6(f: F4) -> [F4; TAPS] {
    let k = F4::splat;
    let (a, b, c, d, e, g) = (f + k(2.0), f + k(1.0), f, f - k(1.0), f - k(2.0), f - k(3.0));
    // Each weight is the product of the five factors that are not its own.
    let (ab, cd, eg) = (a * b, c * d, e * g);
    let (abcd, abeg, cdeg) = (ab * cd, ab * eg, cd * eg);
    [
        b * k(-1.0 / 120.0) * cdeg,
        a * k(1.0 / 24.0) * cdeg,
        d * k(-1.0 / 12.0) * abeg,
        c * k(1.0 / 12.0) * abeg,
        g * k(-1.0 / 24.0) * abcd,
        e * k(1.0 / 120.0) * abcd,
    ]
}

/// One row for both polarisations of every string …
#[inline(always)]
fn row<const S: usize, const V: usize>(st: &[&mut SteelString; S], get: impl Fn(&SteelString, usize) -> f32) -> [F4; V] {
    std::array::from_fn(|v| F4::new([get(st[2 * v], 0), get(st[2 * v], 1), get(st[2 * v + 1], 0), get(st[2 * v + 1], 1)]))
}

/// … or one lane for the string as a whole.
#[inline(always)]
fn lane<const S: usize>(st: &[&mut SteelString; S], get: impl Fn(&SteelString) -> f32) -> F4 {
    F4::new(std::array::from_fn(|s| if s < S { get(st[s]) } else { 0.0 }))
}

/// The vertical, or the lateral, lane of every string.
#[inline(always)]
fn vertical<const V: usize>(r: &[F4; V]) -> F4 {
    r[0].firsts(if V == 2 { r[1] } else { F4::splat(0.0) })
}
#[inline(always)]
fn lateral<const V: usize>(r: &[F4; V]) -> F4 {
    r[0].seconds(if V == 2 { r[1] } else { F4::splat(0.0) })
}

/// What does not change during a tick.
struct Fixed<const S: usize, const V: usize> {
    mask: usize,
    fs: F4,
    dt: F4,
    leak: F4,
    law: Law,
    ap_a: [F4; V],
    b0: [[F4; V]; 3],
    b1: [[F4; V]; 3],
    a1: [F4; 3],
    dg: [F4; V],
    /// The palm: how much of the top it takes, and whether there is one.
    mute: [F4; V],
    muted: bool,
    tap: [[F4; V]; 4],
    /// The oldest cell of those the pickup listens to, counted back.
    near: [usize; S],
    ap_c: [F4; V],
    z: F4,
    k_v2: F4,
    /// The two polarisations are a hair apart in length, and beat.
    detune: [F4; V],
    /// Doppler gain of the moving end.
    doppler: [F4; V],
    dd: F4,
    moving: bool,
}

/// What the strings remember, on loan for a tick.
struct Moving<const S: usize, const V: usize> {
    ap: [[F4; V]; AP],
    sh: [[F4; V]; 3],
    mz: [F4; V],
    g: [F4; V],
    u1: [F4; V],
    u2: [F4; V],
    disp: [F4; V],
    /// Delay of the loop, its whole cells (also as floats), and the weights
    /// for the rest.
    d: F4,
    whole: [usize; S],
    floor: F4,
    h: [[F4; TAPS]; V],
    v2: F4,
    flux: F4,
    peak: F4,
    emf: F4,
    force: F4,
}

/// Run one tick of `S` strings, `V` = `S`/2 rows of lanes, and add what the
/// pickup, the bridge and the air get to `o`. Call `SteelString::tick` on
/// the sounding ones first; a string that is not active just keeps the
/// others company.
#[inline(never)]
pub fn run<const S: usize, const V: usize>(mut st: [&mut SteelString; S], o: &mut Outs) {
    const { assert!(S == 2 * V && V <= 2) };
    let zero = F4::splat(0.0);
    let k = Fixed::<S, V> {
        mask: st[0].mask,
        fs: F4::splat(st[0].fs),
        dt: F4::splat(1.0 / st[0].fs),
        leak: F4::splat(st[0].leak),
        law: st[0].sense.law(),
        ap_a: row(&st, |s, _| s.ap_a),
        b0: std::array::from_fn(|k| row(&st, |s, _| s.sh_b0[k])),
        b1: std::array::from_fn(|k| row(&st, |s, _| s.sh_b1[k])),
        a1: std::array::from_fn(|k| F4::splat(st[0].sh_a1[k])),
        dg: row(&st, |s, p| s.dg[p]),
        mute: row(&st, |s, _| s.mute_p),
        muted: st.iter().any(|s| s.mute_p > 0.0),
        tap: std::array::from_fn(|k| row(&st, |s, _| s.tap_h[k])),
        near: std::array::from_fn(|s| st[s].tap_i + 2),
        ap_c: row(&st, |s, _| s.ap_c),
        z: lane(&st, |s| -(s.spec.z as f32)),
        k_v2: lane(&st, |s| (1.2 / s.period).min(0.2)),
        detune: row(&st, |s, p| if p == 0 { 0.0 } else { 0.9e-4 * s.period }),
        doppler: row(&st, |s, _| 1.0 - s.dd),
        dd: lane(&st, |s| s.dd),
        moving: st.iter().any(|s| s.dd != 0.0),
    };
    let mut m = Moving::<S, V> {
        ap: std::array::from_fn(|k| row(&st, |s, p| s.ap[k][p])),
        sh: std::array::from_fn(|k| row(&st, |s, p| s.sh[k][p])),
        mz: row(&st, |s, p| s.mute_z[p]),
        g: row(&st, |s, p| s.g[p]),
        u1: row(&st, |s, p| s.ap_z[0][p]),
        u2: row(&st, |s, p| s.ap_z[1][p]),
        disp: row(&st, |s, p| s.disp[p]),
        d: lane(&st, |s| s.d),
        whole: [0; S],
        floor: zero,
        h: [[zero; TAPS]; V],
        v2: lane(&st, |s| s.v2),
        flux: lane(&st, |s| s.flux0),
        peak: zero,
        emf: zero,
        force: zero,
    };
    m.split();
    m.weigh(m.d - m.floor, &k);

    let alone = st.iter().any(|s| s.active && (s.touched() || s.is_short()));
    if alone {
        for n in 0..TICK {
            stretch::<S, V, 1>(&mut st, &k, &mut m, n, o);
            for s in &mut st {
                s.touch();
            }
        }
    } else {
        stretch::<S, V, TICK>(&mut st, &k, &mut m, 0, o);
    }

    let (d, v2, flux, peak, emf, force) = (m.d.array(), m.v2.array(), m.flux.array(), m.peak.array(), m.emf.array(), m.force.array());
    for (s, q) in st.iter_mut().enumerate().filter(|(_, q)| q.active) {
        let get = |r: &[F4; V]| r[s / 2].into_pairs()[s % 2];
        q.ap = m.ap.map(|r| get(&r));
        q.sh = m.sh.map(|r| get(&r));
        q.mute_z = get(&m.mz);
        q.g = get(&m.g);
        q.ap_z = [get(&m.u1), get(&m.u2)];
        q.disp = get(&m.disp);
        q.d = d[s];
        q.v2 = v2[s];
        q.flux0 = flux[s];
        q.last = [emf[s], force[s]];
        q.settle(peak[s]);
    }
}

impl<const S: usize, const V: usize> Moving<S, V> {
    /// The delay in whole cells.
    #[inline(always)]
    fn split(&mut self) {
        let d = self.d.array();
        self.whole = std::array::from_fn(|s| d[s] as usize);
        self.floor = F4::new(std::array::from_fn(|s| if s < S { self.whole[s] as f32 } else { 0.0 }));
    }

    #[inline(always)]
    fn weigh(&mut self, part: F4, k: &Fixed<S, V>) {
        let (lo, hi) = part.woven(part);
        self.h = std::array::from_fn(|v| lagrange6([lo, hi][v] + k.detune[v]));
    }
}

/// `N` samples, a whole tick or a single one, starting `from` samples into
/// the tick.
#[inline(always)]
fn stretch<const S: usize, const V: usize, const N: usize>(st: &mut [&mut SteelString; S], k: &Fixed<S, V>, m: &mut Moving<S, V>, from: usize, o: &mut Outs) {
    let zero = F4::splat(0.0);
    for s in st.iter_mut().filter(|s| s.active) {
        if N == TICK {
            s.bar_end(o.air);
        } else {
            s.bar_end_one(&mut o.air[from]);
        }
    }

    // Out to the bar and back.
    let mut x = [[zero; V]; N];
    let first = |m: &Moving<S, V>| -> [usize; S] { std::array::from_fn(|s| st[s].w.wrapping_sub(m.whole[s] + 3) & k.mask) };
    let mut at = first(m);
    for (i, x) in x.iter_mut().enumerate() {
        if k.moving {
            m.d = m.d + k.dd;
            let mut part = m.d - m.floor;
            if !part.all_unit() {
                m.split();
                at = first(m);
                part = m.d - m.floor;
            }
            m.weigh(part, k);
        }
        for v in 0..V {
            let run = |s: usize| -> &[[f32; 2]; TAPS] { st[s].buf[at[s] + i..][..TAPS].try_into().expect("run") };
            let (a, b) = (run(2 * v), run(2 * v + 1));
            let h = &m.h[v];
            // In pairs, so that no sum has to wait for all the others.
            let y = |j: usize| h[j] * F4::pairs(&a[TAPS - 1 - j], &b[TAPS - 1 - j]);
            x[v] = ((y(0) + y(1)) + (y(2) + y(3)) + (y(4) + y(5))) * k.doppler[v];
        }
    }

    // What the pick, the palm and the bar have sent to the bridge.
    let mut sent = [[zero; V]; N];
    for v in 0..V {
        let queue = |s: usize| -> &[[f32; 2]; N] { st[s].queue[st[s].qi..][..N].try_into().expect("stretch") };
        let (a, b) = (queue(2 * v), queue(2 * v + 1));
        for i in 0..N {
            sent[i][v] = F4::pairs(&a[i], &b[i]);
        }
    }
    let mut arr = [[zero; V]; N];
    {
        let (mut ap, mut sh, mut mz, mut g) = (m.ap, m.sh, m.mz, m.g);
        for i in 0..N {
            for v in 0..V {
                let mut y = x[i][v];
                // Stiffness.
                for z in &mut ap {
                    let u = y;
                    y = k.ap_a[v] * u + z[v];
                    z[v] = u - k.ap_a[v] * y;
                }
                y = y + sent[i][v];
                arr[i][v] = y;
                // Losses.
                for j in 0..3 {
                    let u = y;
                    y = k.b0[j][v] * u + sh[j][v];
                    sh[j][v] = k.b1[j][v] * u - k.a1[j] * y;
                }
                if k.muted {
                    y = y + k.mute[v] * (mz[v] - y);
                }
                mz[v] = y;
                g[v] = g[v] + k.dg[v];
                x[i][v] = y * g[v];
            }
        }
        (m.ap, m.sh, m.mz, m.g) = (ap, sh, mz, g);
    }

    // Off again, from the bridge.
    for v in 0..V {
        let mut out = [[[0.0f32; 2]; N]; 2];
        for i in 0..N {
            [out[0][i], out[1][i]] = x[i][v].into_pairs();
        }
        st[2 * v].leave(&out[0]);
        st[2 * v + 1].leave(&out[1]);
    }

    // Velocity over the pickup, smoothed by its aperture, then the
    // displacement the flux depends on.
    let mut u = [[zero; V]; N];
    for v in 0..V {
        let run = |s: usize| {
            let at = st[s].w.wrapping_sub(k.near[s]) & k.mask;
            &st[s].buf[at..at + N + 3]
        };
        let (a, b) = (run(2 * v), run(2 * v + 1));
        for (i, (a, b)) in a.windows(4).zip(b.windows(4)).enumerate().take(N) {
            let y = |j: usize| k.tap[j][v] * F4::pairs(&a[3 - j], &b[3 - j]);
            u[i][v] = (y(0) + y(1)) + (y(2) + y(3)) - arr[i][v];
        }
    }
    let one = F4::splat(1.0);
    let c1: [F4; V] = std::array::from_fn(|v| one - k.ap_c[v]);
    let mut emf = [zero; N];
    {
        let (mut u1, mut u2, mut disp, mut last, mut peak) = (m.u1, m.u2, m.disp, m.flux, m.peak);
        for i in 0..N {
            for v in 0..V {
                u1[v] = c1[v] * u[i][v] + k.ap_c[v] * u1[v];
                u2[v] = c1[v] * u1[v] + k.ap_c[v] * u2[v];
                disp[v] = k.leak * disp[v] + k.dt * u2[v];
            }
            let up = vertical(&disp);
            peak = peak.max(up.abs());
            let flux = k.law.flux(up, lateral(&disp));
            emf[i] = (flux - last) * k.fs;
            last = flux;
        }
        (m.u1, m.u2, m.disp, m.flux, m.peak) = (u1, u2, disp, last, peak);
    }
    // Mean square of the wave, for the tension; force on the bridge,
    // −Z (leaving + arriving), vertical.
    let mut force = [zero; N];
    let (fast, slow) = (k.k_v2, one - k.k_v2);
    for i in 0..N {
        let sq: [F4; V] = std::array::from_fn(|v| x[i][v] * x[i][v]);
        m.v2 = slow * m.v2 + fast * (vertical(&sq) + lateral(&sq));
        let sum: [F4; V] = std::array::from_fn(|v| x[i][v] + arr[i][v]);
        force[i] = k.z * vertical(&sum);
    }
    (m.emf, m.force) = (emf[N - 1], force[N - 1]);
    F4::add_up(&emf, &mut o.emf[from..from + N]);
    F4::add_up(&force, &mut o.force[from..from + N]);
    for s in st.iter_mut() {
        s.advance::<N>();
    }
}

#[cfg(test)]
mod tests {
    use super::super::pickup::HORSESHOE;
    use super::super::string::{Stroke, Touch};
    use super::super::strings::StringSpec;
    use super::super::midi_hz;
    use super::*;

    const FS: f64 = 96_000.0;

    fn string(key: f64) -> SteelString {
        let mut s = SteelString::new(StringSpec::new(key, 0.5715, 440.0, 0.0, 0.0, FS), FS, key as u32);
        s.set_pickup(HORSESHOE, 0.0445);
        s
    }

    fn stroke() -> Stroke {
        Stroke { pull: 1.5e-3, at: 0.115, hard: 0.6, dir: [0.82, 0.57], chime: false }
    }

    /// Half a second of strings `S`, all under the same rolling, humming bar.
    /// The first of them is picked at once, the others when `picked` says so.
    fn play<const S: usize, const V: usize>(keys: [f64; S], me: usize, picked: impl Fn(usize) -> Option<usize>) -> Vec<f32> {
        let mut st = keys.map(string);
        st[me].pluck(stroke());
        for k in 0..(0.5 * FS) as usize / TICK {
            for s in 0..S {
                if s != me && picked(s) == Some(k) {
                    st[s].pluck(stroke());
                }
                if st[s].active {
                    let roll = 0.2 * (k as f64 * 0.0055).sin();
                    st[s].tick(&Touch { f0: midi_hz(keys[s] + 5.0 + roll, 440.0), speed: 0.03, mute: 0.0, mute_t60: 0.1, ghost: 0.3, noise: 1.0, bar_loss: 0.0, make: Default::default() });
                }
            }
            let (mut emf, mut force, mut air) = ([0.0; TICK], [0.0; TICK], [0.0; TICK]);
            run::<S, V>(st.each_mut(), &mut Outs { emf: &mut emf, force: &mut force, air: &mut air });
        }
        st[me].buf.iter().flatten().copied().collect()
    }

    /// Whoever shares its pack, and in whichever lane, a string rings the
    /// same.
    #[test]
    fn company_does_not_change_a_string() {
        let alone = play::<2, 1>([57.0, 60.0], 0, |_| None);
        let rms = |x: &mut dyn Iterator<Item = f32>| x.map(|v| f64::from(v) * f64::from(v)).sum::<f64>().sqrt();
        let whole = rms(&mut alone.iter().copied());
        let rest = |other: Vec<f32>| 20.0 * (rms(&mut alone.iter().zip(&other).map(|(a, b)| a - b)) / whole).max(1e-12).log10();
        for (name, limit, other) in [
            ("in the second lane", -200.0, play::<2, 1>([60.0, 57.0], 1, |_| None)),
            ("in a pack of four, the others idle", -200.0, play::<4, 2>([52.0, 55.0, 57.0, 60.0], 2, |_| None)),
            ("next to three that are being picked", -90.0, play::<4, 2>([52.0, 55.0, 57.0, 60.0], 2, |s| Some(400 * (s + 1)))),
        ] {
            let d = rest(other);
            eprintln!("{name}: {d:.0} dB");
            assert!(d < limit, "{name}: {d:.0} dB");
        }
    }
}
