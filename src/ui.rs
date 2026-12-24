//! The editor: a bay at night, seen from the lap the guitar lies on.
//!
//! The eight strings are eight lines on the water, bass nearest, as the
//! player sees them. The bar is the moon: it stands over the fret, and its
//! light falls on every string where that string is stopped (when the keys
//! ask for what no straight bar can do, the path of light bends). A string
//! that sounds is a wave between the light and the shore, where the bridge
//! is; a pick is a drop falling into the water at the pick position. The
//! lanterns along the horizon are the fret markers. The guitar chosen sets
//! the hour of the day.
//!
//! Below, four groups of controls. Nothing here has a fixed place: the
//! arrangement and the size of the knobs are worked out from the window
//! (see [`plan`]), and small windows show one group at a time behind tabs.
//! No virtual keyboard: play it from yours.

use crate::dsp::NS;
use crate::dsp::strings::TUNINGS;
use crate::params::LapsteelParams;
use crate::params::LapsteelParamsParamId as P;
use crate::params::load_f32;
use crate::presets::{self, Preset};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use truce::prelude::*;
use truce_core::editor::{PluginContext, PluginContextReadF32};

pub const WINDOW_W: u32 = 1180;
pub const WINDOW_H: u32 = 620;
pub const MIN_W: u32 = if cfg!(target_os = "ios") { 320 } else { 480 };
pub const MIN_H: u32 = if cfg!(target_os = "ios") { 320 } else { 380 };
pub const MAX_W: u32 = 2800;
pub const MAX_H: u32 = 1900;

type Ctx = PluginContext<LapsteelParams>;

/// Display face for titles and labels: a static, renamed subset of an open
/// geometric sans of the period (assets/lapsteel-caps-OFL.txt).
const CAPS: &[u8] = include_bytes!("../assets/lapsteel-caps.ttf");
const CAPS_NAME: &str = "lapsteel-caps";

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const BG: Color32 = Color32::from_rgb(11, 17, 30);
const PANEL: Color32 = Color32::from_rgb(17, 25, 42);
const FIELD: Color32 = Color32::from_rgb(12, 19, 34);
const HOVER: Color32 = Color32::from_rgb(28, 39, 62);
const LINE: Color32 = Color32::from_rgb(38, 52, 80);
const TRACK: Color32 = Color32::from_rgb(47, 62, 92);
const TEXT: Color32 = Color32::from_rgb(238, 231, 216);
const DIM: Color32 = Color32::from_rgb(158, 170, 190);
const FAINT: Color32 = Color32::from_rgb(98, 112, 138);
const MOON: Color32 = Color32::from_rgb(244, 219, 142);
const HIBISCUS: Color32 = Color32::from_rgb(244, 118, 96);
const PALM: Color32 = Color32::from_rgb(142, 202, 132);
const LAGOON: Color32 = Color32::from_rgb(88, 200, 206);

pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v
}

/// The hour of the day, one per guitar.
struct Hour {
    sky: [Color32; 3],
    sea: [Color32; 2],
    land: Color32,
    light: Color32,
    stars: bool,
}

const HOURS: [Hour; 3] = [
    // Cast aluminium: a clear night.
    Hour {
        sky: [Color32::from_rgb(9, 14, 36), Color32::from_rgb(25, 37, 78), Color32::from_rgb(74, 96, 146)],
        sea: [Color32::from_rgb(40, 58, 104), Color32::from_rgb(9, 15, 30)],
        land: Color32::from_rgb(7, 11, 26),
        light: Color32::from_rgb(255, 243, 206),
        stars: true,
    },
    // The plank: dusk, neon already on.
    Hour {
        sky: [Color32::from_rgb(24, 16, 52), Color32::from_rgb(108, 46, 98), Color32::from_rgb(246, 142, 102)],
        sea: [Color32::from_rgb(140, 66, 92), Color32::from_rgb(13, 14, 32)],
        land: Color32::from_rgb(19, 11, 32),
        light: Color32::from_rgb(255, 230, 204),
        stars: true,
    },
    // Koa: the sun about to go.
    Hour {
        sky: [Color32::from_rgb(34, 66, 96), Color32::from_rgb(196, 124, 92), Color32::from_rgb(255, 211, 128)],
        sea: [Color32::from_rgb(208, 126, 80), Color32::from_rgb(16, 24, 42)],
        land: Color32::from_rgb(40, 24, 30),
        light: Color32::from_rgb(255, 240, 184),
        stars: false,
    },
];

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA77);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

fn quad(m: &mut Mesh, r: Rect, top: Color32, bottom: Color32) {
    let i = m.vertices.len() as u32;
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(i, i + 1, i + 2);
    m.add_triangle(i + 1, i + 3, i + 2);
}

/// A soft round glow.
fn glow(pt: &egui::Painter, c: Pos2, r: f32, col: Color32, a: f32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, alpha(col, a));
    const N: u32 = 40;
    for ring in 1..=3u32 {
        let t = ring as f32 / 3.0;
        for k in 0..N {
            let th = std::f32::consts::TAU * k as f32 / N as f32;
            m.colored_vertex(c + vec2(th.cos(), th.sin()) * r * t, alpha(col, a * (1.0 - t) * (1.0 - t)));
        }
    }
    for k in 0..N {
        let n = (k + 1) % N;
        m.add_triangle(0, 1 + k, 1 + n);
        for ring in 0..2 {
            let (a, b) = (1 + ring * N, 1 + (ring + 1) * N);
            m.add_triangle(a + k, b + k, b + n);
            m.add_triangle(a + k, b + n, a + n);
        }
    }
    pt.add(Shape::mesh(m));
}

// ---------------------------------------------------------------------------
// Text: always measured, always inside the window.
// ---------------------------------------------------------------------------

/// Sizes and edges every widget needs.
#[derive(Clone, Copy)]
struct Look {
    /// The whole window: text is kept inside it.
    safe: Rect,
    /// Size of the controls relative to a 60 × 84 cell.
    s: f32,
    /// The display face is loaded.
    caps: bool,
}

impl Look {
    /// Label in the display face. Never below 11 points.
    fn cap(&self, size: f32) -> FontId {
        let size = (size * self.s).max(11.0);
        if self.caps { FontId::new(size, FontFamily::Name(CAPS_NAME.into())) } else { FontId::proportional(size) }
    }
    fn num(&self, size: f32) -> FontId {
        FontId::proportional((size * self.s).max(11.0))
    }
}

/// Text no wider than `room` (cut with an ellipsis), pushed inside the
/// window. Returns its rectangle.
fn text(pt: &egui::Painter, k: Look, at: Pos2, align: Align2, s: &str, font: FontId, col: Color32, room: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), font, col);
    job.wrap.max_width = room.max(8.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let g = pt.layout_job(job);
    let mut r = align.anchor_size(at, g.size());
    let safe = k.safe.shrink(2.0);
    r = r.translate(vec2((safe.left() - r.left()).max(0.0) + (safe.right() - r.right()).min(0.0), (safe.top() - r.top()).max(0.0) + (safe.bottom() - r.bottom()).min(0.0)));
    pt.galley(r.min, g, col);
    r
}

fn width_of(pt: &egui::Painter, s: &str, font: FontId) -> f32 {
    pt.layout_no_wrap(s.to_owned(), font, TEXT).size().x
}

// ---------------------------------------------------------------------------
// What is on the panels
// ---------------------------------------------------------------------------

enum Cell {
    Knob(P, &'static str),
    /// A selector stacked in one cell.
    Stack(P, &'static str, &'static [&'static str]),
    /// The tuning, two cells wide.
    Tuning,
}

impl Cell {
    fn span(&self) -> usize {
        if matches!(self, Self::Tuning) { 2 } else { 1 }
    }
}

enum Extra {
    Toggle(P, &'static str),
    Choice(P, &'static [&'static str]),
}

struct Group {
    title: &'static str,
    accent: Color32,
    extra: Extra,
    cells: &'static [Cell],
}

const GROUPS: [Group; 4] = [
    Group {
        title: "Bar",
        accent: MOON,
        extra: Extra::Toggle(P::Mpe, "MPE"),
        cells: &[
            Cell::Stack(P::Overlap, "Overlap", &["Slide", "Pick"]),
            Cell::Knob(P::Glide, "Glide"),
            Cell::Knob(P::Vibrato, "Vibrato"),
            Cell::Knob(P::Rate, "Rate"),
            Cell::Knob(P::Delay, "Delay"),
            Cell::Knob(P::Approach, "Scoop"),
            Cell::Knob(P::BendRange, "Bend"),
            Cell::Knob(P::BarNoise, "Noise"),
            Cell::Knob(P::Ghost, "Ghost"),
            Cell::Knob(P::Loose, "Loose"),
        ],
    },
    Group {
        title: "Picks",
        accent: HIBISCUS,
        extra: Extra::Toggle(P::Chime, "Chime"),
        cells: &[
            Cell::Knob(P::PickAt, "Place"),
            Cell::Knob(P::Hard, "Pick"),
            Cell::Knob(P::Touch, "Touch"),
            Cell::Knob(P::Block, "Block"),
            Cell::Knob(P::Strum, "Strum"),
            Cell::Knob(P::Repick, "Re-pick"),
        ],
    },
    Group {
        title: "Guitar",
        accent: PALM,
        extra: Extra::Choice(P::Build, &["Pan", "Plank", "Koa"]),
        cells: &[Cell::Tuning, Cell::Knob(P::Age, "Strings"), Cell::Knob(P::PickupAt, "Pickup"), Cell::Knob(P::Tone, "Tone"), Cell::Knob(P::A4, "Pitch")],
    },
    Group {
        title: "Amp",
        accent: LAGOON,
        extra: Extra::Toggle(P::Bright, "Bright"),
        cells: &[
            Cell::Stack(P::Amp, "Amp", &["Combo", "Stage", "Line"]),
            Cell::Knob(P::Volume, "Volume"),
            Cell::Knob(P::Treble, "Treble"),
            Cell::Knob(P::Middle, "Middle"),
            Cell::Knob(P::Bass, "Bass"),
            Cell::Knob(P::Tremolo, "Trem"),
            Cell::Knob(P::Speed, "Speed"),
            Cell::Knob(P::Mic, "Mic"),
            Cell::Knob(P::Pedal, "Pedal"),
            Cell::Knob(P::Swell, "Swell"),
            Cell::Knob(P::Reverb, "Spring"),
            Cell::Knob(P::Echo, "Echo"),
            Cell::Knob(P::EchoTime, "Time"),
            Cell::Knob(P::Room, "Room"),
            Cell::Knob(P::Noise, "Hum"),
            Cell::Knob(P::Output, "Output"),
        ],
    },
];

fn units(g: usize) -> usize {
    GROUPS[g].cells.iter().map(Cell::span).sum()
}

/// Controls that do nothing on the chosen amplifier or guitar.
fn asleep(ctx: &Ctx, id: P) -> bool {
    let amp = enum_index(ctx, P::Amp, 3);
    let koa = enum_index(ctx, P::Build, 3) == 2;
    let is = |p: P| u32::from(p) == u32::from(id);
    match amp {
        0 if is(P::Middle) || is(P::Bright) => true,
        2 if [P::Volume, P::Treble, P::Middle, P::Bass, P::Bright, P::Mic, P::Noise].into_iter().any(is) => true,
        _ => koa && (is(P::PickupAt) || is(P::Tone)) || is(P::EchoTime) && ctx.get_param(P::Echo) < 0.002 || is(P::Speed) && ctx.get_param(P::Tremolo) < 0.002,
    }
}

// ---------------------------------------------------------------------------
// The plan: where everything goes in a window of this size.
// ---------------------------------------------------------------------------

const GAP: f32 = 10.0;
const HEADER: f32 = 44.0;
const CELL_W: f32 = 60.0;
const CELL_H: f32 = 84.0;
const TITLE_H: f32 = 30.0;

/// Rows of groups, and how many rows of knobs each of them gets.
const SHAPES: [&[(&[usize], usize)]; 6] = [
    &[(&[0, 1, 2, 3], 2)],
    &[(&[0, 1, 2, 3], 3)],
    &[(&[0, 1, 2], 2), (&[3], 2)],
    &[(&[0, 1], 2), (&[2, 3], 2)],
    &[(&[0, 1], 3), (&[2, 3], 3)],
    &[(&[0], 2), (&[1, 2], 2), (&[3], 3)],
];

pub(crate) struct Plan {
    header: Rect,
    /// The picture; may be empty in very small windows.
    pub art: Rect,
    tabs: Option<Rect>,
    /// Group, its rectangle, columns. All groups share one when in tabs.
    pub groups: Vec<(usize, Rect, usize)>,
    s: f32,
    row_h: f32,
}

/// Work out the arrangement: of all shapes and knob sizes that fit, the one
/// that balances large controls against a large picture. If none fits with
/// readable labels, one group at a time.
pub(crate) fn plan(win: Rect) -> Plan {
    let head_h = HEADER.min(0.14 * win.height()).max(36.0);
    let header = Rect::from_min_size(win.min, vec2(win.width(), head_h));
    let inner = Rect::from_min_max(pos2(win.left() + GAP, header.bottom()), pos2(win.right() - GAP, win.bottom() - GAP));
    let (w, h) = (inner.width(), inner.height());
    let mut best: Option<(f32, usize, f32)> = None;
    let mut s = 0.92;
    while s < 1.75 {
        for (i, shape) in SHAPES.iter().enumerate() {
            let mut tall = 0.0;
            let mut fits = true;
            for (gs, rows) in *shape {
                let cols: usize = gs.iter().map(|&g| units(g).div_ceil(*rows)).sum();
                fits &= cols as f32 * CELL_W * s + GAP * (gs.len() - 1) as f32 <= w;
                tall += (TITLE_H + *rows as f32 * CELL_H) * s + GAP;
            }
            let art = h - tall;
            if !fits || art < 96.0 || art < 0.24 * h {
                continue;
            }
            let score = s.min(1.45) * (0.55 + art / h);
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, i, s));
            }
        }
        s += 0.02;
    }
    if let Some((_, i, s)) = best {
        let tall: f32 = SHAPES[i].iter().map(|(_, rows)| (TITLE_H + *rows as f32 * CELL_H) * s + GAP).sum();
        let art = Rect::from_min_max(pos2(win.left(), inner.top()), pos2(win.right(), inner.bottom() - tall));
        let mut y = art.bottom() + GAP;
        let mut groups = Vec::new();
        for (gs, rows) in SHAPES[i] {
            let ph = (TITLE_H + *rows as f32 * CELL_H) * s;
            let cols: Vec<usize> = gs.iter().map(|&g| units(g).div_ceil(*rows)).collect();
            let unit = (w - GAP * (gs.len() - 1) as f32) / cols.iter().sum::<usize>() as f32;
            let mut x = inner.left();
            for (&g, &c) in gs.iter().zip(&cols) {
                let pw = unit * c as f32;
                groups.push((g, Rect::from_min_size(pos2(x, y), vec2(pw, ph)), c));
                x += pw + GAP;
            }
            y += ph + GAP;
        }
        return Plan { header, art, tabs: None, groups, s, row_h: CELL_H * s };
    }
    // Tabs. The largest group sets the size; the picture gets what is left.
    let big = (0..4).map(units).max().unwrap_or(1);
    let tab_h = 32.0;
    let mut pick: Option<(f32, f32, usize, usize, f32)> = None;
    let mut s = 0.92;
    while s < 1.6 {
        let cols = ((w / (CELL_W * s)) as usize).clamp(2, big);
        let rows = big.div_ceil(cols);
        let tall = tab_h + GAP + (TITLE_H + rows as f32 * CELL_H) * s;
        let art = h - tall;
        if art >= 72.0 {
            let score = s.min(1.35) * (0.5 + art / h);
            if pick.is_none_or(|p| score > p.0) {
                pick = Some((score, s, cols, rows, CELL_H * s));
            }
        }
        s += 0.02;
    }
    let (s, cols, rows, row_h) = pick.map_or_else(
        || {
            // Too small for a picture as well: squeeze the rows.
            let s = 0.92;
            let cols = ((w / 54.0) as usize).clamp(2, big);
            let rows = big.div_ceil(cols);
            let row_h = ((h - tab_h - GAP - TITLE_H * s) / rows as f32).min(CELL_H * s);
            (s, cols, rows, row_h)
        },
        |p| (p.1, p.2, p.3, p.4),
    );
    let tall = tab_h + GAP + TITLE_H * s + rows as f32 * row_h;
    let art = Rect::from_min_max(pos2(win.left(), inner.top()), pos2(win.right(), (inner.bottom() - tall).max(inner.top())));
    let tabs = Rect::from_min_size(pos2(inner.left(), art.bottom() + 4.0), vec2(w, tab_h));
    let body = Rect::from_min_max(pos2(inner.left(), tabs.bottom() + 4.0), inner.max);
    // Smaller groups use the same rows with fewer, wider columns.
    let groups = (0..4).map(|g| (g, body, units(g).div_ceil(rows).clamp(1, cols))).collect();
    Plan { header, art, tabs: Some(tabs), groups, s, row_h }
}

// ---------------------------------------------------------------------------
// Parameter helpers
// ---------------------------------------------------------------------------

fn enum_index(ctx: &Ctx, id: P, count: usize) -> usize {
    (ctx.get_param(id) * (count - 1) as f32).round() as usize
}

fn set_enum(ctx: &Ctx, id: P, idx: usize, count: usize) {
    ctx.automate(id, idx as f64 / (count - 1) as f64);
}

fn default_norm(ctx: &Ctx, id: P) -> f64 {
    let raw: u32 = id.into();
    ctx.params().param_infos().into_iter().find(|i| i.id == raw).map_or(0.0, |i| i.range.normalize(i.default_plain))
}

/// Vertical drag edits `id` (Shift = fine, double-click = default).
fn drag_param(ui: &egui::Ui, ctx: &Ctx, resp: &egui::Response, id: P) {
    let raw_id = resp.id.with("raw");
    if resp.drag_started() {
        ctx.begin_edit(id);
        ui.ctx().data_mut(|d| d.insert_temp(raw_id, ctx.get_param(id)));
    }
    if resp.dragged() {
        let full = if ui.input(|i| i.modifiers.shift) { 1200.0 } else { 200.0 };
        let raw: f32 = ui.ctx().data(|d| d.get_temp(raw_id)).unwrap_or_else(|| ctx.get_param(id));
        let raw = (raw + (resp.drag_delta().x * 0.35 - resp.drag_delta().y) / full).clamp(0.0, 1.0);
        ui.ctx().data_mut(|d| d.insert_temp(raw_id, raw));
        ctx.set_param(id, f64::from(raw));
    }
    if resp.drag_stopped() {
        ctx.end_edit(id);
    }
    if resp.double_clicked() {
        ctx.automate(id, default_norm(ctx, id));
    }
}

/// One notch of a selector per 22 points of drag.
fn drag_notches(ui: &egui::Ui, ctx: &Ctx, resp: &egui::Response, id: P, count: usize) {
    let acc_id = resp.id.with("acc");
    if resp.dragged() {
        let mut acc: f32 = ui.ctx().data(|d| d.get_temp(acc_id)).unwrap_or(0.0);
        acc += resp.drag_delta().y + resp.drag_delta().x;
        if acc.abs() > 22.0 {
            let cur = enum_index(ctx, id, count) as i32;
            set_enum(ctx, id, (cur + acc.signum() as i32).clamp(0, count as i32 - 1) as usize, count);
            acc = 0.0;
        }
        ui.ctx().data_mut(|d| d.insert_temp(acc_id, acc));
    }
    if resp.drag_stopped() {
        ui.ctx().data_mut(|d| d.insert_temp(acc_id, 0.0f32));
    }
}

// ---------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------

/// A knob fills its cell: name, dial, value. All of it can be dragged.
fn knob(ui: &mut egui::Ui, ctx: &Ctx, k: Look, id: P, name: &str, cell: Rect, accent: Color32) {
    let resp = ui.interact(cell, ui.id().with(("knob", u32::from(id))), Sense::click_and_drag());
    drag_param(ui, ctx, &resp, id);
    let v = ctx.get_param(id);
    let hot = resp.hovered() || resp.dragged();
    let off = asleep(ctx, id);
    let pt = ui.painter();
    if hot {
        pt.rect_filled(cell.shrink(1.0), CornerRadius::same(6), HOVER);
    }
    let room = cell.width() - 4.0;
    let label = text(pt, k, pos2(cell.center().x, cell.top() + 5.0 * k.s), Align2::CENTER_TOP, &name.to_uppercase(), k.cap(11.0), if off { FAINT } else { DIM }, room);
    let value = text(pt, k, pos2(cell.center().x, cell.bottom() - 4.0 * k.s), Align2::CENTER_BOTTOM, &ctx.format_param(id), k.num(11.5), if off { FAINT } else { TEXT }, room);
    let free = Rect::from_min_max(pos2(cell.left(), label.bottom()), pos2(cell.right(), value.top()));
    let r = (0.5 * free.height() - 2.0).min(0.5 * cell.width() - 6.0).clamp(7.0, 40.0);
    let c = free.center() + vec2(0.0, 0.06 * r);
    let (start, sweep) = (std::f32::consts::FRAC_PI_4 * 3.0, std::f32::consts::FRAC_PI_2 * 3.0);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=40)
            .map(|i| {
                let a = start + sweep * (from + (to - from) * i as f32 / 40.0);
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect()
    };
    let ink = if off { mix(accent, PANEL, 0.72) } else { accent };
    let thick = (0.17 * r).clamp(2.4, 6.0);
    pt.circle_filled(c, r - thick, if hot { mix(FIELD, accent, 0.10) } else { FIELD });
    pt.add(Shape::line(arc(0.0, 1.0), Stroke::new(thick, TRACK)));
    if v > 0.002 {
        pt.add(Shape::line(arc(0.0, v), Stroke::new(thick, ink)));
    }
    let a = start + sweep * v;
    let d = vec2(a.cos(), a.sin());
    pt.line_segment([c + d * r * 0.30, c + d * (r - 0.5 * thick)], Stroke::new((0.12 * r).clamp(2.0, 4.0), if off { FAINT } else { TEXT }));
}

/// One segment of a selector.
fn segment(ui: &mut egui::Ui, k: Look, key: impl std::hash::Hash, r: Rect, label: &str, on: bool, off: bool, accent: Color32) -> bool {
    let resp = ui.interact(r, ui.id().with(key), Sense::click());
    let pt = ui.painter();
    let fill = if on {
        mix(FIELD, accent, if off { 0.16 } else { 0.34 })
    } else if resp.hovered() {
        HOVER
    } else {
        FIELD
    };
    pt.rect_filled(r.shrink(0.5), CornerRadius::same(4), fill);
    let col = if off { FAINT } else if on { mix(accent, TEXT, 0.55) } else { DIM };
    text(pt, k, r.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, &label.to_uppercase(), k.cap(11.0), col, r.width() - 4.0);
    resp.clicked()
}

fn stack(ui: &mut egui::Ui, ctx: &Ctx, k: Look, id: P, name: &str, names: &[&str], cell: Rect, accent: Color32) {
    let drag = ui.interact(cell, ui.id().with(("stack", u32::from(id))), Sense::drag());
    drag_notches(ui, ctx, &drag, id, names.len());
    let label = text(ui.painter(), k, pos2(cell.center().x, cell.top() + 5.0 * k.s), Align2::CENTER_TOP, &name.to_uppercase(), k.cap(11.0), DIM, cell.width() - 4.0);
    let area = Rect::from_min_max(pos2(cell.left() + 3.0, label.bottom() + 2.0), pos2(cell.right() - 3.0, cell.bottom() - 4.0 * k.s));
    let cur = enum_index(ctx, id, names.len());
    let h = area.height() / names.len() as f32;
    for (i, n) in names.iter().enumerate() {
        let r = Rect::from_min_size(pos2(area.left(), area.top() + i as f32 * h), vec2(area.width(), h));
        if segment(ui, k, ("stack", u32::from(id), i), r, n, i == cur, false, accent) {
            set_enum(ctx, id, i, names.len());
        }
    }
}

const NOTES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
const TUNING_NAMES: [&str; 8] = ["C6", "A6", "C#m7", "B11", "Hi Bass A", "Hi Bass G", "Open D", "Open E"];

/// The tuning: name, its open strings, and a step either way.
fn tuning(ui: &mut egui::Ui, ctx: &Ctx, k: Look, cell: Rect, accent: Color32) {
    let id = P::Tuning;
    let n = TUNING_NAMES.len();
    let cur = enum_index(ctx, id, n).min(n - 1);
    let all = ui.interact(cell, ui.id().with("tuning"), Sense::click_and_drag());
    drag_notches(ui, ctx, &all, id, n);
    if all.clicked() {
        set_enum(ctx, id, (cur + 1) % n, n);
    }
    let label = text(ui.painter(), k, pos2(cell.center().x, cell.top() + 5.0 * k.s), Align2::CENTER_TOP, "TUNING", k.cap(11.0), DIM, cell.width() - 4.0);
    let area = Rect::from_min_max(pos2(cell.left() + 3.0, label.bottom() + 2.0), pos2(cell.right() - 3.0, cell.bottom() - 4.0 * k.s));
    ui.painter().rect_filled(area, CornerRadius::same(4), if all.hovered() { HOVER } else { FIELD });
    let step = (0.17 * area.width()).clamp(17.0, 34.0);
    for (key, x, dir) in [("t-", area.left(), n - 1), ("t+", area.right() - step, 1)] {
        let r = Rect::from_min_size(pos2(x, area.top()), vec2(step, area.height()));
        let resp = ui.interact(r, ui.id().with(key), Sense::click());
        if resp.clicked() {
            set_enum(ctx, id, (cur + dir) % n, n);
        }
        chevron(ui.painter(), r.center(), if dir == 1 { 1.0 } else { -1.0 }, 4.0 * k.s, if resp.hovered() { accent } else { FAINT });
    }
    let notes: String = TUNINGS[cur].notes().iter().map(|m| NOTES[usize::from(m % 12)]).collect::<Vec<_>>().join(" ");
    let mid = area.width() - 2.0 * step;
    let pt = ui.painter();
    let c = area.center();
    text(pt, k, c - vec2(0.0, 0.18 * area.height()), Align2::CENTER_CENTER, TUNING_NAMES[cur], k.cap(15.0), mix(accent, TEXT, 0.45), mid + 4.0);
    text(pt, k, c + vec2(0.0, 0.26 * area.height()), Align2::CENTER_CENTER, &notes, k.num(11.0), DIM, area.width() - 8.0);
}

fn chevron(pt: &egui::Painter, c: Pos2, dir: f32, r: f32, col: Color32) {
    pt.add(Shape::line(vec![c + vec2(-0.5 * dir * r, -r), c + vec2(0.5 * dir * r, 0.0), c + vec2(-0.5 * dir * r, r)], Stroke::new(1.8_f32, col)));
}

/// On/off, right-aligned at `right`, no wider than `room`: the lamp goes
/// first when space is short, the fill says enough.
fn toggle(ui: &mut egui::Ui, ctx: &Ctx, k: Look, id: P, name: &str, right: Pos2, h: f32, room: f32, accent: Color32) {
    let up = name.to_uppercase();
    let bare = width_of(ui.painter(), &up, k.cap(11.0));
    let full = bare + 34.0 * k.s.max(1.0);
    let lamp_fits = full <= room;
    let w = if lamp_fits { full } else { bare + 14.0 };
    let r = Rect::from_min_size(pos2(right.x - w, right.y - 0.5 * h), vec2(w, h));
    let resp = ui.interact(r.expand(3.0), ui.id().with(("toggle", u32::from(id))), Sense::click());
    let on = ctx.get_param(id) > 0.5;
    if resp.clicked() {
        ctx.automate(id, if on { 0.0 } else { 1.0 });
    }
    let off = asleep(ctx, id);
    let pt = ui.painter();
    let lit = on && !off;
    pt.rect_filled(r, CornerRadius::same(4), if lit { mix(FIELD, accent, 0.34) } else if resp.hovered() { HOVER } else { FIELD });
    let col = if off { FAINT } else if on { TEXT } else { DIM };
    if lamp_fits {
        let lamp = pos2(r.left() + 0.5 * h + 1.0, r.center().y);
        if lit {
            glow(pt, lamp, 9.0 * k.s, accent, 0.5);
        }
        pt.circle_filled(lamp, 3.4 * k.s, if lit { mix(accent, Color32::WHITE, 0.4) } else { TRACK });
        text(pt, k, pos2(r.left() + h + 3.0, r.center().y + 1.0), Align2::LEFT_CENTER, &up, k.cap(11.0), col, r.width() - h);
    } else {
        text(pt, k, r.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, &up, k.cap(11.0), col, w);
    }
}

fn group(ui: &mut egui::Ui, ctx: &Ctx, k: Look, g: usize, r: Rect, cols: usize, row_h: f32) {
    let grp = &GROUPS[g];
    let th = TITLE_H * k.s;
    ui.painter().rect_filled(r, CornerRadius::same(8), PANEL);
    let y = r.top() + 0.5 * th + 1.0;
    let h = (20.0 * k.s).max(18.0);
    let title = grp.title.to_uppercase();
    let title_w = width_of(ui.painter(), &title, k.cap(13.5));
    let mut named = true;
    match grp.extra {
        Extra::Toggle(id, name) => toggle(ui, ctx, k, id, name, pos2(r.right() - 8.0, y), h, r.width() - 26.0 - title_w, grp.accent),
        Extra::Choice(id, names) => {
            // Each choice as wide as its name asks, padded with what is left.
            let wide: Vec<f32> = names.iter().map(|n| width_of(ui.painter(), &n.to_uppercase(), k.cap(11.0)) + 5.0).collect();
            // In a narrow column the choices speak for the title.
            named = r.width() - 26.0 - title_w >= wide.iter().sum::<f32>();
            let free = r.width() - if named { 26.0 + title_w } else { 12.0 };
            let pad = ((free - wide.iter().sum::<f32>()) / names.len() as f32).clamp(0.0, 14.0 * k.s);
            let total: f32 = wide.iter().map(|w| w + pad).sum();
            let mut x = r.right() - 6.0 - total;
            let all = ui.interact(Rect::from_min_size(pos2(x, y - 0.5 * h), vec2(total, h)), ui.id().with(("choice", u32::from(id))), Sense::drag());
            drag_notches(ui, ctx, &all, id, names.len());
            let cur = enum_index(ctx, id, names.len());
            for (i, n) in names.iter().enumerate() {
                let c = Rect::from_min_size(pos2(x, y - 0.5 * h), vec2(wide[i] + pad, h));
                if segment(ui, k, ("choice", u32::from(id), i), c, n, i == cur, false, grp.accent) {
                    set_enum(ctx, id, i, names.len());
                }
                x += wide[i] + pad;
            }
        }
    }
    if named {
        text(ui.painter(), k, pos2(r.left() + 12.0, y + 1.0), Align2::LEFT_CENTER, &title, k.cap(13.5), grp.accent, r.width() * 0.5);
    }
    let cw = (r.width() - 8.0) / cols as f32;
    let (mut col, mut row) = (0usize, 0usize);
    for cell in grp.cells {
        let span = cell.span().min(cols);
        if col + span > cols {
            col = 0;
            row += 1;
        }
        let c = Rect::from_min_size(pos2(r.left() + 4.0 + col as f32 * cw, r.top() + th + row as f32 * row_h), vec2(cw * span as f32, row_h - 2.0));
        match cell {
            Cell::Knob(id, name) => knob(ui, ctx, k, *id, name, c, grp.accent),
            Cell::Stack(id, name, names) => stack(ui, ctx, k, *id, name, names, c, grp.accent),
            Cell::Tuning => tuning(ui, ctx, k, c, grp.accent),
        }
        col += span;
    }
}

// ---------------------------------------------------------------------------
// The picture
// ---------------------------------------------------------------------------

/// What the picture remembers between frames.
#[derive(Clone, Copy)]
struct Memory {
    moon: f32,
    level: [f32; NS],
    /// Seconds since the drop fell on each string.
    drop: [f32; NS],
    /// Where the light falls on each string (fret), following the bar.
    fret: [f32; NS],
}

/// Share of the string's length left of a fret.
fn along(fret: f32) -> f32 {
    1.0 - 2f32.powf(-fret / 12.0)
}

fn picture(ui: &mut egui::Ui, ctx: &Ctx, k: Look, a: Rect) {
    if a.height() < 24.0 {
        return;
    }
    let sh = &ctx.params().ui;
    let now = ui.input(|i| i.time) as f32;
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1);
    let hour = &HOURS[enum_index(ctx, P::Build, 3).min(2)];
    let tun = TUNINGS[enum_index(ctx, P::Tuning, 8).min(7)];
    let n = tun.notes().len();
    let pt = ui.painter().with_clip_rect(a);
    let horizon = a.top() + a.height() * 0.40;
    let unit = (a.height() / 340.0).clamp(0.35, 2.2);

    // Sky and sea.
    let mut m = Mesh::default();
    let mid = a.top() + 0.62 * (horizon - a.top());
    quad(&mut m, Rect::from_min_max(a.min, pos2(a.right(), mid)), hour.sky[0], hour.sky[1]);
    quad(&mut m, Rect::from_min_max(pos2(a.left(), mid), pos2(a.right(), horizon)), hour.sky[1], hour.sky[2]);
    let deep = horizon + 0.35 * (a.bottom() - horizon);
    let half = mix(hour.sea[0], hour.sea[1], 0.62);
    quad(&mut m, Rect::from_min_max(pos2(a.left(), horizon), pos2(a.right(), deep)), hour.sea[0], half);
    quad(&mut m, Rect::from_min_max(pos2(a.left(), deep), a.max), half, hour.sea[1]);
    pt.add(Shape::mesh(m));
    if hour.stars {
        for i in 0..(a.width() / 16.0) as u32 {
            let (u, v) = (hash(i * 3 + 1), hash(i * 3 + 2));
            let tw = 0.65 + 0.35 * (now * (0.4 + hash(i)) + 40.0 * u).sin();
            pt.circle_filled(pos2(a.left() + u * a.width(), a.top() + v * v * (horizon - a.top()) * 0.8), (0.5 + 0.8 * hash(i * 3)) * unit.max(0.7), alpha(Color32::WHITE, 0.55 * tw * (1.0 - v)));
        }
    }

    // Nut on the left, bridge on the right.
    // Perspective: the far strings lie closer together, as long as there is
    // height enough to tell them apart.
    let bow = 1.0 + 0.22 * ((a.height() - 190.0) / 160.0).clamp(0.0, 1.0);
    let far_gap = 0.60 * a.height() * 0.78 * (1.0 / (n - 1) as f32).powf(bow);
    let names = far_gap > 11.0;
    let nut = a.left() + if names { 40.0 * k.s.max(1.0) } else { 14.0 };
    let bridge = a.right() - (0.075 * a.width()).clamp(26.0, 120.0);
    let x_of = |fret: f32| nut + (bridge - nut) * along(fret);
    // Strings: 0 is the lowest and the nearest.
    let sea = a.bottom() - horizon;
    let y_of = |s: f32| {
        let u = 1.0 - s / (n - 1) as f32;
        horizon + sea * (0.13 + 0.78 * u.powf(bow))
    };

    // The state of the strings.
    let held = sh.held.load(Ordering::Relaxed);
    let level: [f32; NS] = std::array::from_fn(|s| load_f32(&sh.level[s]));
    let mem_id = ui.id().with("bay");
    let first = ui.ctx().data(|d| d.get_temp::<Memory>(mem_id)).is_none();
    let mut mem = ui.ctx().data(|d| d.get_temp::<Memory>(mem_id)).unwrap_or(Memory {
        moon: 5.0,
        level,
        // An editor opened in the middle of a chord shows its last drops.
        drop: std::array::from_fn(|s| if level[s] > 0.02 { 0.10 + 0.05 * s as f32 } else { 9.0 }),
        fret: [5.0; NS],
    });
    let sounding = |s: usize| held >> s & 1 == 1 || level[s] > 0.004;
    let (mut sum, mut weight) = (0.0, 0.0);
    for s in 0..n {
        // A string nobody plays follows its nearest neighbour that is.
        let src = (0..n).filter(|&q| sounding(q)).min_by_key(|&q| q.abs_diff(s) * 2 + usize::from(q > s));
        let want = src.map_or(mem.fret[s], |q| load_f32(&sh.fret[q]).clamp(0.0, 40.0));
        let jump = (want - mem.fret[s]).abs() > 1.5 && src == Some(s) && mem.level[s] < 0.004;
        mem.fret[s] = if first || jump { want } else { mem.fret[s] + (want - mem.fret[s]) * (dt * 26.0).min(1.0) };
        if level[s] > 1.5 * mem.level[s] + 0.01 {
            mem.drop[s] = 0.0;
        }
        mem.drop[s] += dt;
        mem.level[s] = level[s];
        let w = if sounding(s) { 1.0 } else { 0.05 };
        sum += w * mem.fret[s];
        weight += w;
    }
    let mean = sum / f32::max(weight, 1e-3);
    mem.moon = if first { mean } else { mem.moon + (mean - mem.moon) * (dt * 14.0).min(1.0) };
    ui.ctx().data_mut(|d| d.insert_temp(mem_id, mem));
    // The bar rolls: a couple of millimetres on a scale of 57 cm, doubled.
    let roll = load_f32(&sh.roll) * 2.0 / 571.0 * (bridge - nut);

    // The moon and its halo.
    let moon = pos2(x_of(mem.moon) + roll, a.top() + 0.44 * (horizon - a.top()));
    let mr = 21.0 * unit;
    glow(&pt, moon, 6.5 * mr, hour.light, 0.34);
    pt.circle_filled(moon, mr, hour.light);

    land(&pt, a, horizon, bridge, unit, hour, now, level.iter().fold(0.0, |m, v| f32::max(m, *v)));

    // Lanterns on the horizon: the fret markers.
    for f in [3.0f32, 5.0, 7.0, 9.0, 12.0, 15.0, 17.0, 19.0, 21.0, 24.0] {
        let near = (1.0 - (mem.moon - f).abs() / 0.6).clamp(0.0, 1.0);
        let off = if f == 12.0 || f == 24.0 { &[-7.5f32, 7.5][..] } else { &[0.0][..] };
        for d in off {
            let c = pos2(x_of(f) + d * unit.max(0.8), horizon - 3.4 * unit.max(0.8));
            let warm = Color32::from_rgb(255, 196, 112);
            glow(&pt, c, (5.0 + 9.0 * near) * unit.max(0.8), warm, 0.35 + 0.5 * near);
            // A boat under each light, so that it shows against any sky.
            let z = unit.max(0.8);
            pt.add(Shape::convex_polygon(vec![c + vec2(-6.0, 1.4) * z, c + vec2(6.0, 1.4) * z, c + vec2(3.6, 4.0) * z, c + vec2(-3.6, 4.0) * z], hour.land, Stroke::NONE));
            pt.circle_filled(c, 1.7 * z, mix(warm, Color32::WHITE, 0.3 + 0.7 * near));
            pt.line_segment([c + vec2(0.0, 6.5 * unit), c + vec2(0.0, 15.0 * unit)], Stroke::new(1.4 * unit, alpha(warm, 0.22 + 0.4 * near)));
        }
    }

    // The path of light: glints between the strings, following each one's
    // stop. Interpolated down the water.
    let stop = |u: f32| {
        // u: 0 at the far string, 1 at the near one.
        let q = (u * (n - 1) as f32).clamp(0.0, (n - 1) as f32);
        let i = (q as usize).min(n - 2);
        let t = q - i as f32;
        let (far, near) = (n - 1 - i, n - 2 - i);
        mem.fret[far] * (1.0 - t) + mem.fret[near] * t
    };
    let rows = (sea / (4.2 * unit.max(0.8))) as u32;
    for i in 0..rows {
        let v = (i as f32 + 0.5) / rows as f32;
        let y = horizon + sea * v;
        let u = ((v - 0.13) / 0.78).max(0.0).powf(1.0 / bow).min(1.0);
        let x = x_of(stop(u)) + roll;
        for j in 0..3u32 {
            let seed = i * 7 + j;
            let ph = now * (0.7 + 0.9 * hash(seed)) + 6.3 * hash(seed + 991);
            let w = (5.0 + 26.0 * v) * unit * (0.35 + 0.65 * hash(seed + 17));
            let dx = (hash(seed + 53) - 0.5) * (10.0 + 46.0 * v) * unit * (1.0 + 0.25 * ph.sin());
            let al = (0.50 - 0.16 * j as f32) * (0.55 + 0.45 * (1.3 * ph).cos()) * (1.0 - 0.35 * v);
            pt.line_segment([pos2(x + dx - w, y), pos2(x + dx + w, y)], Stroke::new((1.0 + 1.5 * v) * unit.max(0.7), alpha(hour.light, al)));
        }
    }

    // The strings.
    let room = if n > 1 { sea * 0.78 / (n - 1) as f32 } else { sea };
    for s in (0..n).rev() {
        let y = y_of(s as f32);
        let depth = ((y - horizon) / sea).clamp(0.0, 1.0);
        let x = x_of(mem.fret[s]) + roll;
        let on = held >> s & 1 == 1;
        let amp = (level[s].powf(0.6) * 30.0 * unit * (0.45 + 0.8 * depth)).min(0.85 * room + 4.0);
        let thick = (0.8 + 1.5 * depth) * unit.clamp(0.8, 1.6);
        let still = mix(hour.sea[0], hour.light, 0.42);
        // Behind the bar nothing moves, nor beyond the bridge.
        pt.line_segment([pos2(nut, y), pos2(x, y)], Stroke::new(thick, alpha(still, 0.42)));
        pt.line_segment([pos2(bridge, y), pos2(shore(a, horizon, bridge, y), y)], Stroke::new(thick, alpha(still, 0.42)));
        if amp < 0.35 {
            pt.line_segment([pos2(x, y), pos2(bridge, y)], Stroke::new(thick, alpha(mix(still, hour.light, 0.3), 0.72)));
        } else {
            let span = bridge - x;
            const SEG: usize = 56;
            let mut m = Mesh::default();
            for i in 0..=SEG {
                let u = i as f32 / SEG as f32;
                let e = amp * (std::f32::consts::PI * u).sin().max(0.0).powf(0.9);
                let px = x + span * u;
                let c = alpha(hour.light, 0.30);
                m.colored_vertex(pos2(px, y - e), alpha(hour.light, 0.05));
                m.colored_vertex(pos2(px, y), c);
                m.colored_vertex(pos2(px, y + e), alpha(hour.light, 0.05));
                if i > 0 {
                    let b = 3 * i as u32;
                    for q in 0..2 {
                        m.add_triangle(b - 3 + q, b + q, b + 1 + q);
                        m.add_triangle(b - 3 + q, b + 1 + q, b - 2 + q);
                    }
                }
            }
            pt.add(Shape::mesh(m));
            // The wave itself, slowed down until it can be seen.
            let w = 7.0 + 1.1 * s as f32;
            let now = now + 0.35 * s as f32;
            let line: Vec<Pos2> = (0..=SEG)
                .map(|i| {
                    let u = i as f32 / SEG as f32;
                    let p = std::f32::consts::PI * u;
                    let z = 0.68 * p.sin() * (w * now).cos() + 0.26 * (2.0 * p).sin() * (2.03 * w * now + 1.0).cos() + 0.12 * (3.0 * p).sin() * (3.1 * w * now).cos();
                    pos2(x + span * u, y + amp * z)
                })
                .collect();
            pt.add(Shape::line(line, Stroke::new(thick + 0.6, hour.light)));
        }
        // Where the string is stopped.
        if on || amp >= 0.35 {
            let w = (9.0 + 13.0 * depth) * unit;
            let h = (2.0 + 2.6 * depth) * unit;
            glow(&pt, pos2(x, y), 2.1 * w, hour.light, 0.55);
            pt.rect_filled(Rect::from_center_size(pos2(x, y), vec2(2.0 * w, 2.0 * h)), CornerRadius::same(h.min(120.0) as u8), Color32::WHITE);
        }
        // A drop where the pick lets go.
        let t = mem.drop[s] / 0.55;
        if t < 1.0 {
            let at = pos2(bridge - (bridge - nut) * (f32::from(20u8) + 260.0 * ctx.get_param(P::PickAt)) / 571.0, y);
            for ring in 0..3 {
                let q = t - 0.16 * ring as f32;
                if q > 0.0 {
                    let rx = (4.0 + 52.0 * q) * unit * (0.5 + 0.7 * depth);
                    let pts: Vec<Pos2> = (0..28).map(|i| at + vec2((i as f32 * std::f32::consts::TAU / 28.0).cos() * rx, (i as f32 * std::f32::consts::TAU / 28.0).sin() * rx * 0.26)).collect();
                    pt.add(Shape::closed_line(pts, Stroke::new(1.6 * unit.max(0.8), alpha(HIBISCUS, 0.95 * (1.0 - t).powf(1.4)))));
                }
            }
        }
        if names {
            let m = tun.notes()[s];
            let label = format!("{}{}", NOTES[usize::from(m % 12)], m / 12 - 1);
            text(&pt, k, pos2(nut - 8.0, y), Align2::RIGHT_CENTER, &label, k.num(11.0), alpha(if on { Color32::WHITE } else { TEXT }, if on { 1.0 } else { 0.72 }), nut - a.left() - 6.0);
        }
    }
}

/// Where the water ends at height `y`.
fn shore(a: Rect, horizon: f32, bridge: f32, y: f32) -> f32 {
    let v = ((y - horizon) / (a.bottom() - horizon)).clamp(0.0, 1.0);
    let wide = a.right() - bridge;
    // Comes in fast near the horizon, then runs almost straight down.
    bridge + wide * (0.92 * (-7.0 * v).exp() + 0.10 * (4.0 * v).sin().max(0.0) + 0.03)
}

/// The shore where the strings end: a crater far off, sand, one palm.
fn land(pt: &egui::Painter, a: Rect, horizon: f32, bridge: f32, unit: f32, hour: &Hour, now: f32, loud: f32) {
    let sky = horizon - a.top();
    let w = a.width();
    // Two ridges on the horizon, the far one paler.
    let ridge = |pts: &[(f32, f32)], col: Color32| {
        let mut m = Mesh::default();
        for (i, (x, h)) in pts.iter().enumerate() {
            m.colored_vertex(pos2(a.left() + x * w, horizon - h * sky), col);
            m.colored_vertex(pos2(a.left() + x * w, horizon + 1.0), col);
            if i > 0 {
                let b = 2 * i as u32;
                m.add_triangle(b - 2, b, b + 1);
                m.add_triangle(b - 2, b + 1, b - 1);
            }
        }
        pt.add(Shape::mesh(m));
    };
    ridge(&[(-0.02, 0.10), (0.04, 0.17), (0.09, 0.13), (0.15, 0.20), (0.21, 0.10), (0.29, 0.05), (0.36, 0.0)], mix(hour.sky[2], hour.land, 0.45));
    ridge(
        &[(0.58, 0.0), (0.64, 0.04), (0.69, 0.10), (0.735, 0.20), (0.765, 0.235), (0.80, 0.225), (0.835, 0.25), (0.868, 0.33), (0.888, 0.45), (0.905, 0.47), (0.925, 0.36), (0.96, 0.22), (1.02, 0.12)],
        mix(hour.sky[2], hour.land, 0.82),
    );
    // Sand: a beach that comes round from the horizon towards the viewer,
    // with a line of foam.
    let mut m = Mesh::default();
    const N: usize = 32;
    let mut foam = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let v = i as f32 / N as f32;
        let y = horizon + v * (a.bottom() - horizon);
        let edge = shore(a, horizon, bridge, y) + 1.3 * unit * (0.6 * now + 14.0 * v).sin();
        m.colored_vertex(pos2(edge, y), hour.land);
        m.colored_vertex(pos2(a.right(), y), hour.land);
        foam.push(pos2(edge, y));
        if i > 0 {
            let b = 2 * i as u32;
            m.add_triangle(b - 2, b, b + 1);
            m.add_triangle(b - 2, b + 1, b - 1);
        }
    }
    pt.add(Shape::mesh(m));
    pt.add(Shape::line(foam, Stroke::new(1.5 * unit.max(0.7), alpha(hour.light, 0.30))));
    // The palm leans over the water and sways a little with the music.
    let sway = (0.5 * now).sin() * 1.6 + (1.7 * now).sin() * (0.5 + 6.0 * loud.min(0.5));
    let foot = pos2(bridge + 0.70 * (a.right() - bridge), horizon + 0.42 * (a.bottom() - horizon));
    let top = pos2(bridge - 0.10 * (a.right() - bridge) + sway * unit, a.top() + 0.40 * sky);
    let bend = pos2(foot.x - 0.05 * (foot.x - top.x), top.y + 0.45 * (foot.y - top.y));
    let curve = |t: f32| {
        let u = 1.0 - t;
        pos2(u * u * foot.x + 2.0 * u * t * bend.x + t * t * top.x, u * u * foot.y + 2.0 * u * t * bend.y + t * t * top.y)
    };
    let mut m = Mesh::default();
    for i in 0..=16u32 {
        let t = i as f32 / 16.0;
        let c = curve(t);
        let d = (4.6 - 2.6 * t) * unit;
        m.colored_vertex(c - vec2(d, 0.0), hour.land);
        m.colored_vertex(c + vec2(d, 0.0), hour.land);
        if i > 0 {
            let b = 2 * i;
            m.add_triangle(b - 2, b, b + 1);
            m.add_triangle(b - 2, b + 1, b - 1);
        }
    }
    for (i, th) in [-3.02f32, -2.62, -2.2, -1.72, -1.2, -0.72, -0.28, 0.12, 3.42].into_iter().enumerate() {
        let len = (52.0 + 13.0 * hash(i as u32 + 5)) * unit;
        let dir = vec2(th.cos(), th.sin()) * len;
        let droop = (0.62 + 0.25 * hash(i as u32 + 71)) * len;
        let p = |t: f32| top + dir * t + vec2(sway * 0.8 * t * unit, droop * t * t);
        const K: u32 = 14;
        for j in 0..=K {
            let t = j as f32 / K as f32;
            let c = p(t);
            // Leaflets hang from the rib: a saw-toothed lower edge.
            let hang = (15.0 * (std::f32::consts::PI * t.powf(0.8)).sin() * if j % 2 == 0 { 1.0 } else { 0.45 }) * unit;
            let b = m.vertices.len() as u32;
            m.colored_vertex(c - vec2(0.0, 1.0 * unit), hour.land);
            m.colored_vertex(c + vec2(0.0, hang), hour.land);
            if j > 0 {
                m.add_triangle(b - 2, b, b + 1);
                m.add_triangle(b - 2, b + 1, b - 1);
            }
        }
    }
    pt.add(Shape::mesh(m));
}

// ---------------------------------------------------------------------------
// Presets
// ---------------------------------------------------------------------------

/// Preset key (parameter field name) → parameter.
pub(crate) fn key_id(key: &str) -> Option<P> {
    Some(match key {
        "overlap" => P::Overlap,
        "glide" => P::Glide,
        "approach" => P::Approach,
        "vibrato" => P::Vibrato,
        "rate" => P::Rate,
        "delay" => P::Delay,
        "bar_noise" => P::BarNoise,
        "ghost" => P::Ghost,
        "loose" => P::Loose,
        "bend_range" => P::BendRange,
        "pick_at" => P::PickAt,
        "hard" => P::Hard,
        "touch" => P::Touch,
        "block" => P::Block,
        "strum" => P::Strum,
        "repick" => P::Repick,
        "chime" => P::Chime,
        "build" => P::Build,
        "tuning" => P::Tuning,
        "age" => P::Age,
        "pickup_at" => P::PickupAt,
        "tone" => P::Tone,
        "a4" => P::A4,
        "pedal" => P::Pedal,
        "swell" => P::Swell,
        "amp" => P::Amp,
        "volume" => P::Volume,
        "treble" => P::Treble,
        "middle" => P::Middle,
        "bass" => P::Bass,
        "bright" => P::Bright,
        "reverb" => P::Reverb,
        "tremolo" => P::Tremolo,
        "speed" => P::Speed,
        "mic" => P::Mic,
        "echo" => P::Echo,
        "echo_time" => P::EchoTime,
        "room" => P::Room,
        "noise" => P::Noise,
        "output" => P::Output,
        "mpe" => P::Mpe,
        _ => return None,
    })
}

fn preset_norm(infos: &[ParamInfo], key: &str, plain: f64) -> Option<(P, f64)> {
    let id = key_id(key)?;
    let raw: u32 = id.into();
    let info = infos.iter().find(|i| i.id == raw)?;
    Some((id, info.range.normalize(plain)))
}

fn apply_preset(ctx: &Ctx, infos: &[ParamInfo], p: &Preset) {
    for (k, v) in &p.values {
        if let Some((id, n)) = preset_norm(infos, k, *v) {
            ctx.automate(id, n);
        }
    }
    // Another guitar on the lap: nothing rings on from the last one.
    ctx.params().ui.preset_epoch.fetch_add(1, Ordering::Relaxed);
}

/// The preset whose values the controls still have.
fn current_preset(ctx: &Ctx, infos: &[ParamInfo]) -> Option<usize> {
    presets::library().iter().position(|p| p.values.iter().all(|(k, v)| preset_norm(infos, k, *v).is_none_or(|(id, n)| (f64::from(ctx.get_param(id)) - n).abs() < 2e-3)))
}

fn open_id() -> egui::Id {
    egui::Id::new("lapsteel-presets-open")
}

fn last_id() -> egui::Id {
    egui::Id::new("lapsteel-preset-last")
}

fn header(ui: &mut egui::Ui, ctx: &Ctx, k: Look, r: Rect, infos: &[ParamInfo]) {
    let sh = &ctx.params().ui;
    let cy = r.center().y;
    let h = (r.height() - 14.0).clamp(24.0, 34.0);
    ui.painter().rect_filled(r, CornerRadius::ZERO, BG);
    // Right side first: what is left goes to the name and the presets.
    let mut right = r.right() - GAP;
    {
        let lw = width_of(ui.painter(), "PANIC", k.cap(11.0)) + 18.0;
        let b = Rect::from_min_size(pos2(right - lw, cy - 0.5 * h), vec2(lw, h));
        let resp = ui.interact(b, ui.id().with("panic"), Sense::click());
        if resp.clicked() {
            sh.preset_epoch.fetch_add(1, Ordering::Relaxed);
        }
        let pt = ui.painter();
        pt.rect_filled(b, CornerRadius::same(5), if resp.is_pointer_button_down_on() { mix(FIELD, HIBISCUS, 0.6) } else if resp.hovered() { HOVER } else { PANEL });
        text(pt, k, b.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, "PANIC", k.cap(11.0), if resp.hovered() { HIBISCUS } else { DIM }, lw);
        right = b.left() - 12.0;
    }
    if r.width() > 700.0 {
        let on = sh.sustain.load(Ordering::Relaxed) != 0;
        let pt = ui.painter();
        let t = text(pt, k, pos2(right, cy + 1.0), Align2::RIGHT_CENTER, "SUSTAIN", k.cap(11.0), if on { TEXT } else { FAINT }, 120.0);
        let lamp = pos2(t.left() - 9.0, cy);
        if on {
            glow(pt, lamp, 12.0, MOON, 0.6);
        }
        pt.circle_filled(lamp, 3.6, if on { MOON } else { TRACK });
        right = lamp.x - 16.0;
    }
    // The name, letter by letter with air between them, if there is room.
    let mut left = r.left() + GAP + 2.0;
    let name = "LAPSTEEL";
    let font = k.cap(20.0);
    let air = 0.24 * font.size;
    let wide: f32 = name.chars().map(|c| width_of(ui.painter(), &c.to_string(), font.clone()) + air).sum();
    if right - left - wide > 250.0 {
        let pt = ui.painter();
        for c in name.chars() {
            let g = pt.layout_no_wrap(c.to_string(), font.clone(), TEXT);
            let w = g.size().x;
            pt.galley(pos2(left, cy - 0.5 * g.size().y + 1.5), g, TEXT);
            left += w + air;
        }
        left += 14.0;
    }
    // Presets.
    let lib = presets::library();
    let cur = current_preset(ctx, infos);
    if let Some(i) = cur {
        ui.ctx().data_mut(|d| d.insert_temp(last_id(), i));
    }
    let last: Option<usize> = cur.or_else(|| ui.ctx().data(|d| d.get_temp(last_id())));
    let side = h.max(28.0);
    let w = (right - left).min(440.0 + 2.0 * side);
    // Centred in the window when the neighbours allow it.
    let x0 = (r.center().x - 0.5 * w).clamp(left, (right - w).max(left));
    for (key, x, d, dir) in [("prev", x0, lib.len().max(1) - 1, -1.0), ("next", x0 + w - side, 1, 1.0)] {
        let b = Rect::from_min_size(pos2(x, cy - 0.5 * h), vec2(side, h));
        let resp = ui.interact(b, ui.id().with(key), Sense::click());
        if resp.clicked() && !lib.is_empty() {
            apply_preset(ctx, infos, &lib[last.map_or(0, |c| (c + d) % lib.len())]);
        }
        let pt = ui.painter();
        pt.rect_filled(b, CornerRadius::same(5), if resp.hovered() { HOVER } else { PANEL });
        chevron(pt, b.center(), dir, 5.0, if resp.hovered() { TEXT } else { DIM });
    }
    let field = Rect::from_min_max(pos2(x0 + side + 3.0, cy - 0.5 * h), pos2(x0 + w - side - 3.0, cy + 0.5 * h));
    let resp = ui.interact(field, ui.id().with("presets"), Sense::click());
    let open: bool = ui.ctx().data(|d| d.get_temp(open_id())).unwrap_or(false);
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), !open));
    }
    let pt = ui.painter();
    pt.rect_filled(field, CornerRadius::same(5), if resp.hovered() || open { HOVER } else { PANEL });
    let (cat, title, touched) = last.map_or(("", "—", false), |i| (lib[i].category.as_str(), lib[i].name.as_str(), cur.is_none()));
    let mut x = field.left() + 12.0;
    if field.width() > 250.0 {
        let t = text(pt, k, pos2(x, cy + 1.0), Align2::LEFT_CENTER, &cat.to_uppercase(), k.cap(11.0), MOON, 0.4 * field.width());
        x = t.right() + 12.0;
    }
    let title = if touched { format!("{title} *") } else { title.to_owned() };
    text(pt, k, pos2(0.5 * (x + field.right() - 24.0), cy + 1.0), Align2::CENTER_CENTER, &title, k.cap(15.0), TEXT, field.right() - 26.0 - x);
    let c = pos2(field.right() - 14.0, cy);
    pt.add(Shape::line(vec![c + vec2(-4.5, -2.2), c + vec2(0.0, 2.4), c + vec2(4.5, -2.2)], Stroke::new(1.8_f32, DIM)));
}

/// The preset list over everything below the header while it is open.
fn browser(ui: &mut egui::Ui, ctx: &Ctx, k: Look, below: Rect, infos: &[ParamInfo]) {
    #[cfg(test)]
    if tests::OPEN.load(Ordering::Relaxed) {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), true));
    }
    if !ui.ctx().data(|d| d.get_temp(open_id())).unwrap_or(false) {
        return;
    }
    let lib = presets::library();
    let cur = current_preset(ctx, infos);
    // Register the veil first: widgets added later win the click.
    let veil = ui.interact(below, ui.id().with("veil"), Sense::click_and_drag());
    let mut close = veil.clicked();
    ui.painter().rect_filled(below, CornerRadius::ZERO, alpha(BG, 0.72));
    let mut cats: Vec<&str> = Vec::new();
    for p in lib {
        if !cats.contains(&p.category.as_str()) {
            cats.push(&p.category);
        }
    }
    let row = (26.0 * k.s).max(26.0);
    let head = (30.0 * k.s).max(28.0);
    let cols = ((below.width() - 40.0) / 176.0).floor().clamp(1.0, cats.len() as f32) as usize;
    // Each category goes to the shortest column so far.
    let mut tall = vec![0.0f32; cols];
    let mut place = Vec::new();
    for c in &cats {
        let i = (0..cols).min_by(|a, b| tall[*a].total_cmp(&tall[*b])).unwrap_or(0);
        place.push((i, tall[i]));
        tall[i] += head + row * lib.iter().filter(|p| p.category == *c).count() as f32 + 8.0;
    }
    let content = tall.iter().copied().fold(0.0, f32::max);
    // The comment of the preset under the pointer; two lines if it must.
    let tip_h = if below.width() < 820.0 { 50.0 } else { 34.0 };
    let cw = ((below.width() - 40.0) / cols as f32).min(250.0);
    let size = vec2(cw * cols as f32 + 24.0, (content + 20.0 + tip_h).min(below.height() - 12.0));
    let card = Rect::from_min_size(pos2(below.center().x - 0.5 * size.x, below.top() + 4.0), size);
    ui.interact(card, ui.id().with("card"), Sense::click_and_drag());
    ui.painter().rect_filled(card, CornerRadius::same(10), PANEL);
    ui.painter().rect_stroke(card, CornerRadius::same(10), Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
    let area = Rect::from_min_max(card.min + vec2(12.0, 10.0), pos2(card.right() - 12.0, card.bottom() - tip_h));
    let tints = [MOON, LAGOON, HIBISCUS, PALM, DIM];
    let mut tip = cur.map_or("", |i| lib[i].comment.as_str());
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_clip_rect(area);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(area.width(), content), Sense::hover());
            for (ci, (cat, (col, y))) in cats.iter().zip(&place).enumerate() {
                let tint = tints[ci % tints.len()];
                let o = space.min + vec2(*col as f32 * cw, *y);
                let kk = Look { safe: area.expand(400.0), ..k };
                text(ui.painter(), kk, o + vec2(8.0, 0.5 * head), Align2::LEFT_CENTER, &cat.to_uppercase(), k.cap(12.0), tint, cw - 16.0);
                for (r, (i, p)) in lib.iter().enumerate().filter(|(_, p)| p.category == *cat).enumerate() {
                    let b = Rect::from_min_size(o + vec2(0.0, head + r as f32 * row), vec2(cw - 8.0, row - 2.0));
                    let resp = ui.interact(b, ui.id().with(("preset", i)), Sense::click());
                    let on = cur == Some(i);
                    if on || resp.hovered() {
                        ui.painter().rect_filled(b, CornerRadius::same(4), if on { mix(PANEL, tint, 0.28) } else { HOVER });
                    }
                    text(ui.painter(), kk, pos2(b.left() + 8.0, b.center().y + 1.0), Align2::LEFT_CENTER, &p.name, k.cap(13.0), TEXT, b.width() - 14.0);
                    if resp.hovered() {
                        tip = &p.comment;
                    }
                    if resp.clicked() {
                        apply_preset(ctx, infos, p);
                        close = true;
                    }
                }
            }
        });
    });
    let mut job = egui::text::LayoutJob::simple(tip.to_owned(), k.num(11.5), DIM, card.width() - 40.0);
    job.wrap.max_rows = if tip_h > 40.0 { 2 } else { 1 };
    job.wrap.overflow_character = Some('…');
    let pt = ui.painter();
    let g = pt.layout_job(job);
    pt.galley(pos2(card.left() + 20.0, card.bottom() - 0.5 * (tip_h + g.size().y) - 2.0), g, DIM);
    if close {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), false));
    }
}

// ---------------------------------------------------------------------------
// The editor
// ---------------------------------------------------------------------------

/// Load the display face once; it is there from the next pass on.
fn load_caps(ctx: &egui::Context) -> bool {
    let family = FontFamily::Name(CAPS_NAME.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return true;
    }
    let id = egui::Id::new("lapsteel-font");
    if !ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        let mut defs = ctx.fonts(|f| f.definitions().clone());
        defs.font_data.insert(CAPS_NAME.into(), Arc::new(egui::FontData::from_static(CAPS)));
        // Whatever the subset lacks comes from the standard faces.
        let mut chain = vec![CAPS_NAME.to_owned()];
        chain.extend(defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
        defs.families.insert(family, chain);
        ctx.set_fonts(defs);
        ctx.data_mut(|d| d.insert_temp(id, true));
        // Lay this very frame out again with the face in place.
        ctx.request_discard("display face");
    }
    false
}

pub fn lapsteel_ui(ui: &mut egui::Ui, ctx: &Ctx) {
    let win = ui.max_rect();
    ui.painter().rect_filled(win, CornerRadius::ZERO, BG);
    let p = plan(win);
    let k = Look { safe: win, s: p.s, caps: load_caps(ui.ctx()) };
    let infos = ctx.params().param_infos();
    picture(ui, ctx, k, p.art);
    if let Some(tabs) = p.tabs {
        let id = egui::Id::new("lapsteel-tab");
        let mut cur: usize = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0);
        let w = tabs.width() / 4.0;
        for (g, grp) in GROUPS.iter().enumerate() {
            let r = Rect::from_min_size(pos2(tabs.left() + g as f32 * w, tabs.top()), vec2(w, tabs.height()));
            let resp = ui.interact(r, ui.id().with(("tab", g)), Sense::click());
            if resp.clicked() {
                cur = g;
                ui.ctx().data_mut(|d| d.insert_temp(id, g));
            }
            let on = g == cur;
            let pt = ui.painter();
            pt.rect_filled(r.shrink2(vec2(2.0, 1.0)), CornerRadius::same(6), if on { mix(PANEL, grp.accent, 0.24) } else if resp.hovered() { HOVER } else { PANEL });
            text(pt, k, r.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, &grp.title.to_uppercase(), k.cap(12.5), if on { grp.accent } else { DIM }, w - 8.0);
        }
        let (g, r, cols) = p.groups[cur.min(3)];
        group(ui, ctx, k, g, r, cols, p.row_h);
    } else {
        for &(g, r, cols) in &p.groups {
            group(ui, ctx, k, g, r, cols, p.row_h);
        }
    }
    header(ui, ctx, k, p.header, &infos);
    browser(ui, ctx, k, Rect::from_min_max(pos2(win.left(), p.header.bottom()), win.max), &infos);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Opens the preset list in the pictures.
    pub(crate) static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Whatever the window, the plan stays inside it, nothing overlaps, and
    /// controls keep a size a finger can use.
    #[test]
    fn the_plan_fits_every_window() {
        for (w, h) in [(1180.0, 620.0), (480.0, 380.0), (600.0, 1000.0), (900.0, 900.0), (1400.0, 420.0), (820.0, 1180.0), (1180.0, 820.0), (375.0, 812.0), (812.0, 375.0), (375.0, 667.0), (667.0, 375.0), (320.0, 1180.0), (320.0, 320.0), (1920.0, 1080.0), (2800.0, 1900.0)] {
            let win = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h));
            let p = plan(win);
            assert!(win.expand(0.5).contains_rect(p.header), "{w}x{h} header");
            for (g, r, cols) in &p.groups {
                assert!(win.expand(0.5).contains_rect(*r), "{w}x{h} group {g}: {r:?}");
                let rows = units(*g).div_ceil(*cols) as f32;
                assert!(TITLE_H * p.s + rows * p.row_h <= r.height() + 1.0, "{w}x{h} group {g} overflows");
                assert!(r.width() / *cols as f32 >= 52.0, "{w}x{h} group {g} cells {:.0} wide", r.width() / *cols as f32);
                assert!(p.row_h >= 48.0, "{w}x{h} rows {:.0} high", p.row_h);
                assert!(p.art.bottom() <= r.top() + 0.5, "{w}x{h} picture over group {g}");
            }
            if p.tabs.is_none() {
                for i in 0..4 {
                    for j in 0..i {
                        assert!(!p.groups[i].1.shrink(1.0).intersects(p.groups[j].1), "{w}x{h}");
                    }
                }
            }
            if w >= 480.0 && h >= 380.0 {
                assert!(p.art.height() >= 72.0, "{w}x{h} picture {:.0} high", p.art.height());
            }
        }
    }

    /// An editor context that writes into `params`, as a host would.
    fn live(params: &Arc<LapsteelParams>) -> Ctx {
        let (a, b, c, d) = (params.clone(), params.clone(), params.clone(), params.clone());
        PluginContext::from_closures(
            truce_core::editor::ClosureBridge {
                begin_edit: Box::new(|_| {}),
                set_param: Box::new(move |id, v| a.set_normalized(id, v)),
                end_edit: Box::new(|_| {}),
                request_resize: Box::new(|_, _| false),
                get_param: Box::new(move |id| b.get_normalized(id).unwrap_or(0.5)),
                get_param_plain: Box::new(move |id| c.get_plain(id).unwrap_or(0.0)),
                format_param: Box::new(move |id| d.format_value(id, d.get_plain(id).unwrap_or(0.0)).unwrap_or_default()),
                get_meter: Box::new(|_| 0.0),
                get_state: Box::new(Vec::new),
                set_state: Box::new(|_| {}),
                transport: Box::new(|| None),
            },
            params.clone() as Arc<dyn Params>,
        )
        .with_params(params.clone())
    }

    /// One frame of the editor with these events.
    fn frame(egui: &egui::Context, ctx: &Ctx, size: (f32, f32), events: Vec<egui::Event>) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1))), events, focused: true, ..Default::default() };
        let _ = egui.run_ui(input, |ui| lapsteel_ui(ui, ctx));
    }

    fn click(egui: &egui::Context, ctx: &Ctx, size: (f32, f32), at: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() };
        frame(egui, ctx, size, vec![egui::Event::PointerMoved(at)]);
        frame(egui, ctx, size, vec![button(true)]);
        frame(egui, ctx, size, vec![button(false)]);
        frame(egui, ctx, size, vec![]);
    }

    /// The preset list opens, loads what is touched, silences the strings
    /// and closes; the veil closes it without loading anything.
    #[test]
    fn the_preset_list_answers() {
        let params = Arc::new(LapsteelParams::new());
        let ctx = live(&params);
        let egui = egui::Context::default();
        let size = (1180.0, 620.0);
        let open = |e: &egui::Context| e.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false);
        let infos = params.param_infos();
        frame(&egui, &ctx, size, vec![]);
        frame(&egui, &ctx, size, vec![]);
        // The field in the middle of the header.
        click(&egui, &ctx, size, pos2(590.0, 22.0));
        assert!(open(&egui), "the list did not open");
        // Second category, first preset: the row under the category's name.
        let epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
        click(&egui, &ctx, size, pos2(300.0, 101.0));
        assert!(!open(&egui), "the list stayed open");
        assert_eq!(params.ui.preset_epoch.load(Ordering::Relaxed), epoch + 1, "strings not silenced");
        let cur = current_preset(&ctx, &infos).expect("a preset is loaded");
        assert_eq!(presets::library()[cur].category, "Dance Hall", "{}", presets::library()[cur].name);
        // Next, with the arrow.
        click(&egui, &ctx, size, pos2(825.0, 22.0));
        assert_eq!(current_preset(&ctx, &infos), Some(cur + 1));
        // Open again and touch the veil at the bottom.
        click(&egui, &ctx, size, pos2(590.0, 22.0));
        assert!(open(&egui));
        click(&egui, &ctx, size, pos2(590.0, 600.0));
        assert!(!open(&egui));
        assert_eq!(current_preset(&ctx, &infos), Some(cur + 1), "the veil changed the preset");
    }

    /// Dragging a knob up raises its parameter, double-clicking restores it;
    /// the tabs of a small window change the group.
    #[test]
    fn knobs_and_tabs_answer() {
        let params = Arc::new(LapsteelParams::new());
        let ctx = live(&params);
        let egui = egui::Context::default();
        let size = (480.0, 380.0);
        frame(&egui, &ctx, size, vec![]);
        let p = plan(Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1)));
        let tabs = p.tabs.expect("tabs in a small window");
        click(&egui, &ctx, size, pos2(tabs.left() + 0.875 * tabs.width(), tabs.center().y));
        // Amp is up: its second cell is Volume.
        let (_, r, cols) = p.groups[3];
        let cw = (r.width() - 8.0) / cols as f32;
        let at = pos2(r.left() + 4.0 + 1.5 * cw, r.top() + TITLE_H * p.s + 0.5 * p.row_h);
        let before = ctx.get_param(P::Volume);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() };
        frame(&egui, &ctx, size, vec![egui::Event::PointerMoved(at)]);
        frame(&egui, &ctx, size, vec![button(at, true)]);
        for i in 1..=5 {
            frame(&egui, &ctx, size, vec![egui::Event::PointerMoved(at - vec2(0.0, 8.0 * i as f32))]);
        }
        frame(&egui, &ctx, size, vec![button(at - vec2(0.0, 40.0), false)]);
        let after = ctx.get_param(P::Volume);
        assert!(after > before + 0.1, "volume {before} -> {after}");
    }

    /// Every parameter except those shown elsewhere has a control, once.
    #[test]
    fn every_parameter_has_a_control() {
        let mut ids: Vec<u32> = Vec::new();
        for g in &GROUPS {
            for c in g.cells {
                ids.push(match c {
                    Cell::Knob(p, _) | Cell::Stack(p, ..) => (*p).into(),
                    Cell::Tuning => P::Tuning.into(),
                });
            }
            ids.push(match g.extra {
                Extra::Toggle(p, _) | Extra::Choice(p, _) => p.into(),
            });
        }
        ids.sort_unstable();
        ids.dedup();
        let mut all: Vec<u32> = LapsteelParams::new().param_infos().iter().map(|i| i.id).collect();
        all.sort_unstable();
        assert_eq!(ids, all);
    }
}
