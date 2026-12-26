//! The plan: what is on the panels, and where everything goes in a window
//! of a given size. Nothing here has a fixed place.

use crate::params::KauaitarParamsParamId as P;
use egui::{Rect, pos2, vec2};

/// How a control looks and what one does with it. Those of several
/// parameters are drawn as one thing with several handles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    // The bar.
    /// Slide or pick: a curve, or two dots.
    Overlap,
    /// The path into a note: how long it takes, how far below it starts.
    Slide,
    /// A bow, bent as far as the wheel bends.
    Bow,
    /// The moon: how much of the string behind the bar is lit.
    Moon,
    /// Vibrato as it goes: wait, width, rate.
    Ripple,
    /// The windings the bar runs over.
    Windings,
    /// The bar itself: chrome, brass or glass.
    Steel,
    /// A shape that is less and less sure of itself.
    Amoeba,
    /// One eye per finger.
    Eye,
    // The picks.
    /// From fingertip to steel.
    Plectrum,
    /// Five strokes, alike or not.
    Strokes,
    /// Above the line it erupts.
    Volcano,
    /// The strings of a chord, one after the other.
    Leaning,
    /// What is left of a note under the palm.
    Comet,
    Star,
    // The guitar.
    Guitars,
    /// The open strings as a constellation.
    Tuning,
    /// Strings, and what the winter did to them.
    Rust,
    Knob,
    Fork,
    // The amplifier.
    Amps,
    /// Two jacks and one plug.
    Jacks,
    Sun,
    /// Bass, middle, treble: three islands.
    Islands,
    Spark,
    /// A cone, and where the microphone looks at it.
    Cone,
    Swarm,
    /// Tremolo: how deep, how fast.
    Wave,
    Foot,
    Hairpin,
    Coil,
    /// Echo: a stone skipping over the water.
    Stone,
    /// A second loudspeaker, on top of a palm: how loud, how far away.
    Palm,
    Rainbow,
    Ladder,
}

pub struct Item {
    pub kind: Kind,
    /// Cells it takes, side by side.
    pub span: usize,
    pub ids: &'static [(P, &'static str)],
}

const fn item(kind: Kind, span: usize, ids: &'static [(P, &'static str)]) -> Item {
    Item { kind, span, ids }
}

pub struct Group {
    pub title: &'static str,
    pub items: &'static [Item],
}

/// Everything but the two places along the string, which have a string to
/// themselves under the picture.
pub const GROUPS: [Group; 5] = [
    Group {
        title: "Bar",
        items: &[
            item(Kind::Overlap, 1, &[(P::Overlap, "Overlap")]),
            item(Kind::Slide, 2, &[(P::Glide, "Glide"), (P::Approach, "Scoop")]),
            item(Kind::Bow, 1, &[(P::BendRange, "Bend")]),
            item(Kind::Moon, 1, &[(P::Ghost, "Ghost")]),
            item(Kind::Ripple, 3, &[(P::Delay, "Wait"), (P::Vibrato, "Vibrato"), (P::Rate, "Rate")]),
            item(Kind::Windings, 1, &[(P::BarNoise, "Noise")]),
            item(Kind::Steel, 1, &[(P::Steel, "Bar")]),
            item(Kind::Amoeba, 1, &[(P::Loose, "Loose")]),
            item(Kind::Eye, 1, &[(P::Mpe, "MPE")]),
        ],
    },
    Group {
        title: "Picks",
        items: &[
            item(Kind::Plectrum, 1, &[(P::Hard, "Pick")]),
            item(Kind::Strokes, 1, &[(P::Touch, "Touch")]),
            item(Kind::Volcano, 1, &[(P::Repick, "Re-pick")]),
            item(Kind::Leaning, 1, &[(P::Strum, "Strum")]),
            item(Kind::Comet, 1, &[(P::Block, "Block")]),
            item(Kind::Star, 1, &[(P::Chime, "Chime")]),
        ],
    },
    Group {
        title: "Guitar",
        items: &[
            item(Kind::Guitars, 3, &[(P::Build, "Guitar")]),
            item(Kind::Rust, 1, &[(P::Age, "Strings")]),
            item(Kind::Knob, 1, &[(P::Tone, "Tone")]),
            item(Kind::Tuning, 3, &[(P::Tuning, "Tuning")]),
            item(Kind::Fork, 1, &[(P::A4, "Pitch")]),
        ],
    },
    Group {
        title: "Amp",
        items: &[
            item(Kind::Amps, 4, &[(P::Amp, "Amp")]),
            item(Kind::Jacks, 1, &[(P::Jack, "Input")]),
            item(Kind::Foot, 1, &[(P::Pedal, "Pedal")]),
            item(Kind::Hairpin, 1, &[(P::Swell, "Swell")]),
            item(Kind::Sun, 1, &[(P::Volume, "Volume")]),
            item(Kind::Islands, 3, &[(P::Bass, "Bass"), (P::Middle, "Middle"), (P::Treble, "Treble")]),
            item(Kind::Spark, 1, &[(P::Bright, "Bright")]),
            item(Kind::Wave, 2, &[(P::Tremolo, "Tremolo"), (P::Speed, "Speed")]),
            item(Kind::Coil, 1, &[(P::Reverb, "Spring")]),
            item(Kind::Cone, 1, &[(P::Mic, "Mic")]),
            item(Kind::Swarm, 1, &[(P::Noise, "Hum")]),
        ],
    },
    Group {
        title: "Hall",
        items: &[
            item(Kind::Palm, 2, &[(P::Far, "Speaker 2"), (P::FarAt, "Distance")]),
            item(Kind::Stone, 2, &[(P::Echo, "Echo"), (P::EchoTime, "Time")]),
            item(Kind::Rainbow, 1, &[(P::Room, "Room")]),
            item(Kind::Ladder, 1, &[(P::Output, "Output")]),
        ],
    },
];

pub const GAP: f32 = 10.0;
/// Free paint at either end of a line of controls.
const MARGIN: f32 = 6.0;
const HEADER: f32 = 46.0;
/// The string with the pick and the pickup on it.
const RULER: f32 = 34.0;
const CELL_W: f32 = 56.0;
pub const CELL_H: f32 = 94.0;
pub const TITLE_H: f32 = 30.0;
/// A cell is never narrower than this: a finger, and the longest name.
pub const MIN_CELL: f32 = 48.0;
const MIN_S: f32 = 0.87;

/// Break a group into `rows` lines, in order, as evenly as it goes. Returns
/// where each line starts, and the widest of them in cells.
pub fn lines(g: usize, rows: usize) -> (Vec<usize>, usize) {
    let span: Vec<usize> = GROUPS[g].items.iter().map(|i| i.span).collect();
    let n = span.len();
    let rows = rows.min(n);
    let sum = |a: usize, b: usize| span[a..b].iter().sum::<usize>();
    // best[r][j]: (widest line, sum of squares) of the first j items in r lines.
    let none = (usize::MAX, usize::MAX);
    let mut best = vec![vec![(none, 0usize); n + 1]; rows + 1];
    best[0][0].0 = (0, 0);
    for r in 1..=rows {
        for j in r..=n {
            for i in r - 1..j {
                let ((w, q), _) = best[r - 1][i];
                if w == usize::MAX {
                    continue;
                }
                let s = sum(i, j);
                let c = (w.max(s), q + s * s);
                if c < best[r][j].0 {
                    best[r][j] = (c, i);
                }
            }
        }
    }
    let mut starts = vec![0; rows];
    let mut j = n;
    for r in (1..=rows).rev() {
        j = best[r][j].1;
        starts[r - 1] = j;
    }
    (starts, best[rows][n].0.0)
}

/// A group with a place, and the places of its controls.
pub struct Placed {
    pub g: usize,
    pub r: Rect,
    pub cells: Vec<(&'static Item, Rect)>,
}

impl Placed {
    /// Group `g` in `r`: under `title_h` for its name, `rows` lines of
    /// `row_h`. Lines with room to spare share it out.
    fn new(g: usize, r: Rect, title_h: f32, rows: usize, row_h: f32) -> Self {
        let items = GROUPS[g].items;
        let (starts, _) = lines(g, rows);
        let mut cells = Vec::with_capacity(items.len());
        for (l, &a) in starts.iter().enumerate() {
            let b = starts.get(l + 1).copied().unwrap_or(items.len());
            let unit = (r.width() - 2.0 * MARGIN) / items[a..b].iter().map(|i| i.span).sum::<usize>() as f32;
            let mut x = r.left() + MARGIN;
            let y = r.top() + title_h + l as f32 * row_h;
            for it in &items[a..b] {
                let w = unit * it.span as f32;
                cells.push((it, Rect::from_min_size(pos2(x, y), vec2(w, row_h - 2.0))));
                x += w;
            }
        }
        Self { g, r, cells }
    }
}

pub struct Plan {
    /// The window this was made for.
    pub win: Rect,
    pub header: Rect,
    /// The picture; may be empty in very small windows.
    pub art: Rect,
    pub ruler: Rect,
    pub tabs: Option<Rect>,
    /// All groups share one place when they are behind tabs.
    pub groups: Vec<Placed>,
    pub s: f32,
    pub title_h: f32,
}

/// Bands of groups, and how many lines of controls each of them gets.
const SHAPES: [&[(&[usize], usize)]; 9] = [
    &[(&[0, 1, 2, 3, 4], 2)],
    &[(&[0, 1, 2, 3, 4], 3)],
    &[(&[0, 1, 2], 2), (&[3, 4], 2)],
    &[(&[0, 1, 2], 2), (&[3, 4], 3)],
    &[(&[0, 1, 2], 3), (&[3, 4], 3)],
    &[(&[0, 1], 2), (&[2, 4], 2), (&[3], 2)],
    &[(&[0, 1], 3), (&[2, 4], 3), (&[3], 3)],
    &[(&[0], 2), (&[1, 2], 2), (&[3], 3), (&[4], 1)],
    &[(&[0, 1], 2), (&[2, 4], 2), (&[3], 3)],
];

/// Of all the arrangements and sizes that fit, the one that balances large
/// controls against a large picture. If none fits, one group at a time.
/// It takes a while to look at them all: keep the result until the window
/// changes.
pub fn plan(win: Rect) -> Plan {
    let head_h = HEADER.min(0.13 * win.height()).max(36.0);
    let header = Rect::from_min_size(win.min, vec2(win.width(), head_h));
    let inner = Rect::from_min_max(pos2(win.left() + GAP, header.bottom()), pos2(win.right() - GAP, win.bottom() - GAP));
    let (w, h) = (inner.width(), inner.height());
    // Width that is not controls, for `n` groups side by side.
    let around = |n: usize| 2.0 * MARGIN * n as f32 + GAP * (n - 1) as f32;
    let band = |rows: usize, s: f32| (TITLE_H + rows as f32 * CELL_H) * s + GAP;
    let mut best: Option<(f32, usize, f32)> = None;
    let mut s = MIN_S;
    while s < 1.8 {
        for (i, shape) in SHAPES.iter().enumerate() {
            let mut tall = 0.0;
            let mut fits = true;
            for (gs, rows) in *shape {
                let cols: usize = gs.iter().map(|&g| lines(g, *rows).1).sum();
                fits &= cols as f32 * CELL_W * s + around(gs.len()) <= w;
                tall += band(*rows, s);
            }
            let art = h - tall - RULER * s;
            if !fits || art < 110.0 || art < 0.25 * h {
                continue;
            }
            let score = s.min(1.5) * (0.62 + art / h);
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, i, s));
            }
        }
        s += 0.02;
    }
    if let Some((_, i, s)) = best {
        let tall: f32 = SHAPES[i].iter().map(|(_, rows)| band(*rows, s)).sum();
        let ruler_h = RULER * s;
        let art = Rect::from_min_max(pos2(win.left(), inner.top()), pos2(win.right(), inner.bottom() - tall - ruler_h));
        let ruler = Rect::from_min_size(pos2(win.left(), art.bottom()), vec2(win.width(), ruler_h));
        let mut y = ruler.bottom() + GAP;
        let mut groups = Vec::new();
        for (gs, rows) in SHAPES[i] {
            let ph = band(*rows, s) - GAP;
            let cols: Vec<usize> = gs.iter().map(|&g| lines(g, *rows).1).collect();
            let unit = (w - around(gs.len())) / cols.iter().sum::<usize>() as f32;
            let mut x = inner.left();
            for (&g, &c) in gs.iter().zip(&cols) {
                let pw = unit * c as f32 + 2.0 * MARGIN;
                groups.push(Placed::new(g, Rect::from_min_size(pos2(x, y), vec2(pw, ph)), TITLE_H * s, *rows, CELL_H * s));
                x += pw + GAP;
            }
            y += ph + GAP;
        }
        return Plan { win, header, art, ruler, tabs: None, groups, s, title_h: TITLE_H * s };
    }
    // Tabs: the tab is the title. As few lines as the width allows; the
    // picture gets what the largest group leaves.
    let tab_h = 34.0;
    let need = |s: f32| (0..GROUPS.len()).map(|g| (1..=6).find(|&r| lines(g, r).1 as f32 * (CELL_W * s).max(MIN_CELL) + 2.0 * MARGIN <= w).unwrap_or(6)).collect::<Vec<_>>();
    let mut pick: Option<(f32, f32)> = None;
    let mut s = MIN_S;
    while s < 1.7 {
        let rows = need(s).into_iter().max().unwrap_or(1);
        let art = h - tab_h - GAP - RULER * s - rows as f32 * CELL_H * s;
        if art >= 72.0 {
            let score = s.min(1.4) * (0.5 + art / h);
            if pick.is_none_or(|p| score > p.0) {
                pick = Some((score, s));
            }
        }
        s += 0.02;
    }
    let s = pick.map_or(MIN_S, |p| p.1);
    let rows = need(s);
    let most = rows.iter().copied().max().unwrap_or(1) as f32;
    let ruler_h = RULER * s;
    // Too small for a picture as well: squeeze the lines.
    let row_h = (CELL_H * s).min((h - tab_h - GAP - ruler_h) / most);
    let tall = tab_h + GAP + ruler_h + most * row_h;
    let art = Rect::from_min_max(pos2(win.left(), inner.top()), pos2(win.right(), (inner.bottom() - tall).max(inner.top())));
    let ruler = Rect::from_min_size(pos2(win.left(), art.bottom()), vec2(win.width(), ruler_h));
    let tabs = Rect::from_min_size(pos2(inner.left(), ruler.bottom() + 2.0), vec2(w, tab_h));
    let body = Rect::from_min_max(pos2(inner.left(), tabs.bottom() + 4.0), inner.max);
    // Fewer controls than on the fullest page: more lines, so that each has
    // more room, as long as the lines stay as high as they were.
    let groups = (0..GROUPS.len())
        .map(|g| {
            let room = |r: usize| (body.width() / lines(g, r).1 as f32).min(body.height() / r as f32 - 0.33 * CELL_H * s);
            let rows = (rows[g]..=6).filter(|&r| body.height() / r as f32 >= 0.99 * row_h).max_by(|a, b| room(*a).total_cmp(&room(*b))).unwrap_or(rows[g]);
            Placed::new(g, body, 0.0, rows, body.height() / rows as f32)
        })
        .collect();
    Plan { win, header, art, ruler, tabs: Some(tabs), groups, s, title_h: 0.0 }
}
