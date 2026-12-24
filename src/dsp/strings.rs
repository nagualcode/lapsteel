//! What is strung on the instrument: tunings, gauges, and the physics each
//! string brings with it (tension, impedance, stiffness, damping).
//!
//! Damping follows Valette & Cuesta as used by Paté, Le Carrou & Fabre
//! (JASA 135, 2014) for steel guitar strings: air friction, a
//! frequency-independent internal loss (Q ≈ 5500) and a visco/thermoelastic
//! term, plus what the bar and the bridge take at every reflection. The last
//! part, and the extra loss of wound strings, are set from the decay of the
//! partials of a recorded electric lap steel (docs/CIRCUIT.md §3).

use super::NS;

const RHO_STEEL: f64 = 7850.0;
const E_STEEL: f64 = 2.0e11;
const ETA_AIR: f64 = 1.8e-5;
const RHO_AIR: f64 = 1.2;

/// Corner frequencies of the three loss shelves (Hz).
pub const SHELF_HZ: [f64; 3] = [600.0, 2500.0, 9000.0];

/// One string as sold. `wrap_mm` is zero for plain steel.
#[derive(Clone, Copy)]
pub struct Gauge {
    pub mil: f64,
    pub core_mm: f64,
    pub wrap_mm: f64,
    /// Mass per length, kg/m.
    pub mu: f64,
}

const fn plain(mil: f64) -> Gauge {
    let d = mil * 0.0254e-3;
    Gauge { mil, core_mm: mil * 0.0254, wrap_mm: 0.0, mu: RHO_STEEL * std::f64::consts::PI * d * d / 4.0 }
}

const fn wound(mil: f64, core_mil: f64, mu_g: f64) -> Gauge {
    Gauge { mil, core_mm: core_mil * 0.0254, wrap_mm: (mil - core_mil) * 0.5 * 0.0254, mu: mu_g * 1e-3 }
}

/// Nickel round-wound steel strings, thinnest first [MAN: string makers'
/// unit weights; core diameters are typical].
const GAUGES: [Gauge; 18] = [
    plain(11.0),
    plain(12.0),
    plain(13.0),
    plain(14.0),
    plain(15.0),
    plain(17.0),
    plain(18.0),
    plain(20.0),
    wound(22.0, 12.0, 1.63),
    wound(24.0, 13.0, 1.939),
    wound(26.0, 13.5, 2.263),
    wound(30.0, 14.5, 3.078),
    wound(32.0, 15.0, 3.455),
    wound(36.0, 16.0, 4.279),
    wound(42.0, 16.5, 5.764),
    wound(46.0, 16.5, 6.825),
    wound(52.0, 17.0, 8.591),
    wound(56.0, 17.5, 10.0),
];

/// Steel strings are pulled to roughly this on a lap steel (25 lb): it picks
/// the gauges that lap steel sets really use (E4 .014–.015, C4 .017–.018,
/// A3 .022w, G3 .026w, E3 .030w, C3 .036w–.040w).
const TARGET_TENSION: f64 = 110.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tuning {
    C6,
    A6,
    CSharpMinor7,
    B11,
    HighBassA,
    HighBassG,
    OpenD,
    OpenE,
}

pub const TUNINGS: [Tuning; 8] =
    [Tuning::C6, Tuning::A6, Tuning::CSharpMinor7, Tuning::B11, Tuning::HighBassA, Tuning::HighBassG, Tuning::OpenD, Tuning::OpenE];

impl Tuning {
    /// Open strings as MIDI notes, lowest first.
    pub fn notes(self) -> &'static [u8] {
        match self {
            // A2 C3 E3 G3 A3 C4 E4 G4
            Self::C6 => &[45, 48, 52, 55, 57, 60, 64, 67],
            // F#2 A2 C#3 E3 F#3 A3 C#4 E4
            Self::A6 => &[42, 45, 49, 52, 54, 57, 61, 64],
            // B2 D3 E3 G#3 C#4 E4
            Self::CSharpMinor7 => &[47, 50, 52, 56, 61, 64],
            // B2 D#3 F#3 A3 C#4 E4
            Self::B11 => &[47, 51, 54, 57, 61, 64],
            // A2 C#3 E3 A3 C#4 E4
            Self::HighBassA => &[45, 49, 52, 57, 61, 64],
            // G2 B2 D3 G3 B3 D4
            Self::HighBassG => &[43, 47, 50, 55, 59, 62],
            // D2 A2 D3 F#3 A3 D4
            Self::OpenD => &[38, 45, 50, 54, 57, 62],
            // E2 B2 E3 G#3 B3 E4
            Self::OpenE => &[40, 47, 52, 56, 59, 64],
        }
    }
}

/// A string as mounted: constants the waveguide needs.
#[derive(Clone, Copy)]
pub struct StringSpec {
    /// Open pitch (MIDI, before the concert-pitch correction).
    pub open: f64,
    pub f_open: f64,
    /// Nut to bridge, m.
    pub scale: f64,
    /// Wave speed, m/s.
    pub c: f64,
    pub tension: f64,
    /// Wave impedance, kg/s.
    pub z: f64,
    pub mu: f64,
    /// Inharmonicity of the open string (scales with (f0/f_open)²).
    pub b_open: f64,
    /// EA/T: how much the tension rises per unit of stretch.
    pub ea_over_t: f64,
    /// Loss per second common to all partials, and the three shelves, in
    /// nepers per second (divide by f0 for one round trip).
    pub loss: [f64; 4],
    /// Extra loss per reflection pair at the bar and bridge, nepers.
    pub end_loss: f64,
    pub wound: bool,
    /// Windings per metre (grain density of the steel for plain strings).
    pub grain: f64,
    /// Depth of the ridge the bar rides over, m.
    pub ridge: f64,
    pub gauge_mil: f64,
}

/// Decay rate of a partial at `f` from the string alone, nepers/s.
pub fn sigma(g: &Gauge, tension: f64, f: f64, q_int: f64, delta_ve: f64) -> f64 {
    let d = g.mil * 0.0254e-3;
    let core = g.core_mm * 1e-3;
    let pi = std::f64::consts::PI;
    let r_air = 2.0 * pi * ETA_AIR + 2.0 * pi * d * (pi * ETA_AIR * RHO_AIR * f).sqrt();
    let ei = E_STEEL * pi * core.powi(4) / 64.0;
    r_air / (2.0 * g.mu) + pi * f / q_int + pi * 4.0 * pi * pi * g.mu * ei * delta_ve / (tension * tension) * f.powi(3)
}

/// Non-negative least squares by coordinate descent, relative error.
fn fit_shelves(target: impl Fn(f64) -> f64, fs: f64) -> [f64; 4] {
    const N: usize = 28;
    let mut a = [[0.0f64; 4]; N];
    let mut b = [0.0f64; N];
    let pi = std::f64::consts::PI;
    let corner = SHELF_HZ.map(|f| (pi * f / fs).tan());
    for (i, row) in a.iter_mut().enumerate() {
        let f = 90.0 * (13_000.0f64 / 90.0).powf(i as f64 / (N - 1) as f64);
        let t = target(f);
        let w = 1.0 / t;
        row[0] = w;
        let at = (pi * f / fs).tan();
        for k in 0..3 {
            let r = at / corner[k];
            row[k + 1] = w * r * r / (1.0 + r * r);
        }
        b[i] = t * w;
    }
    // The descent only ever needs the products of the columns: with those at
    // hand a round costs 16 multiplications instead of 1300, and a knob that
    // changes the strings can be turned while they are played.
    let dot = |j: usize, k: usize| a.iter().map(|row| row[j] * row[k]).sum::<f64>();
    let ata: [[f64; 4]; 4] = std::array::from_fn(|j| std::array::from_fn(|k| dot(j, k)));
    let atb: [f64; 4] = std::array::from_fn(|k| a.iter().zip(&b).map(|(row, b)| row[k] * b).sum());
    let mut c = [0.0f64; 4];
    for _ in 0..400 {
        let mut moved = 0.0f64;
        for k in 0..4 {
            let rest: f64 = (0..4).filter(|&j| j != k).map(|j| ata[k][j] * c[j]).sum();
            let new = ((atb[k] - rest) / ata[k][k]).max(0.0);
            moved = moved.max((new - c[k]).abs());
            c[k] = new;
        }
        if moved < 1e-12 {
            break;
        }
    }
    c
}

impl StringSpec {
    /// `age`: 0 new … 1 strings that should have been changed last winter.
    /// `body_loss`: extra nepers per round trip taken by a live soundboard.
    pub fn new(open: f64, scale: f64, a4: f64, age: f64, body_loss: f64, fs: f64) -> Self {
        let f_open = super::midi_hz(open, a4);
        let c = 2.0 * scale * f_open;
        let mut g = GAUGES[0];
        let mut best = f64::MAX;
        for k in &GAUGES {
            let t = c * c * k.mu;
            let e = (t / TARGET_TENSION).ln().abs();
            if e < best {
                best = e;
                g = *k;
            }
        }
        let tension = c * c * g.mu;
        let core = g.core_mm * 1e-3;
        let pi = std::f64::consts::PI;
        let ei = E_STEEL * pi * core.powi(4) / 64.0;
        let wound = g.wrap_mm > 0.0;
        // Q ≈ 5500 for a fresh string (Paté et al.); old strings carry dirt
        // and corrosion and lose their top first.
        let age = age.clamp(0.0, 1.0);
        let q_int = 5500.0 * (1.0 - age) + 900.0 * age;
        let dve = 1.0e-3 * (1.0 + 9.0 * age * age);
        let mut loss = fit_shelves(|f| sigma(&g, tension, f, q_int, dve), fs);
        // Friction between the windings: a loss that does not depend on
        // frequency and grows with the gauge (from the wound strings of the
        // recording, .022–.030; held back above that, where nothing was
        // measured).
        if wound {
            let x = (g.mil - 22.0) / 10.0;
            loss[0] += 0.12 + 0.30 * x / (1.0 + 0.35 * x);
        }
        let area = pi * core * core / 4.0;
        let (grain, ridge) = if wound {
            let w = g.wrap_mm * 1e-3;
            // The bar (radius ~10 mm) sinks w²/8R between two windings.
            (1.0 / w, w * w / (8.0 * 0.010))
        } else {
            (9000.0, 0.10e-6)
        };
        Self {
            open,
            f_open,
            scale,
            c,
            tension,
            z: tension / c,
            mu: g.mu,
            b_open: pi * pi * ei / (tension * scale * scale),
            ea_over_t: E_STEEL * area / tension,
            loss,
            // What bar and bridge take, dB per period: median of the
            // recorded partials after the formula is taken away.
            end_loss: (if wound { 0.0058 } else { 0.0020 }) / 8.686 + body_loss,
            wound,
            grain,
            ridge,
            gauge_mil: g.mil,
        }
    }
}

/// All strings of a tuning; unused slots repeat the lowest string and stay
/// silent.
pub fn set(tuning: Tuning, scale: f64, a4: f64, age: f64, body_loss: f64, fs: f64) -> ([StringSpec; NS], usize) {
    let notes = tuning.notes();
    let n = notes.len();
    let s = std::array::from_fn(|i| StringSpec::new(f64::from(notes[i.min(n - 1)]), scale, a4, age, body_loss, fs));
    (s, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tension rule must land on the gauges a C6 set is sold with.
    #[test]
    fn gauges_match_a_real_c6_set() {
        let (s, n) = set(Tuning::C6, 0.5715, 440.0, 0.0, 0.0, 96_000.0);
        assert_eq!(n, 8);
        let got: Vec<f64> = s.iter().map(|x| x.gauge_mil).collect();
        // C3 E3 G3 A3 C4 E4
        for (g, lo, hi) in [(got[1], 36.0, 42.0), (got[2], 30.0, 30.0), (got[3], 24.0, 26.0), (got[4], 20.0, 22.0), (got[5], 17.0, 18.0), (got[6], 14.0, 15.0)] {
            assert!((lo..=hi).contains(&g), "{got:?}");
        }
        for x in &s {
            assert!((80.0..145.0).contains(&x.tension), "{} N", x.tension);
        }
    }

    /// Decay of the partials of a bar-stopped plain string against the
    /// recording: about 5–8 dB/s at 450–710 Hz and 17–22 dB/s near 2.3 kHz.
    #[test]
    fn damping_is_in_the_measured_range() {
        let s = StringSpec::new(61.0, 0.5715, 440.0, 0.0, 0.0, 96_000.0);
        let g = GAUGES.iter().find(|g| (g.mil - s.gauge_mil).abs() < 0.1).unwrap();
        let f0 = 558.6;
        let rate = |f: f64| 8.686 * (sigma(g, s.tension, f, 5500.0, 1e-3) + s.end_loss * f0);
        assert!((4.0..8.5).contains(&rate(558.6)), "{}", rate(558.6));
        assert!((14.0..24.0).contains(&rate(2245.0)), "{}", rate(2245.0));
        // The shelves stay close to the formula.
        for f in [200.0, 700.0, 2000.0, 5000.0] {
            let pi = std::f64::consts::PI;
            let mut y = s.loss[0];
            for k in 0..3 {
                let r = (pi * f / 96_000.0).tan() / (pi * SHELF_HZ[k] / 96_000.0).tan();
                y += s.loss[k + 1] * r * r / (1.0 + r * r);
            }
            let t = sigma(g, s.tension, f, 5500.0, 1e-3);
            assert!((y / t - 1.0).abs() < 0.25, "{f} Hz: {y} vs {t}");
        }
    }
}
