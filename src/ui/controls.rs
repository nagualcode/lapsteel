//! The controls: one small drawing for each, that shows what it does and
//! what it is set to.
//!
//! Two rules hold for all of them. What is red can be moved. And every name
//! can be dragged like a knob, up for more, whatever is drawn above it:
//! Shift for fine steps, a double click for the factory setting.

use super::Ctx;
use super::paint::*;
use super::plan::{CELL_H, Item, Kind};
use crate::dsp::bar::Steel;
use crate::dsp::engine::AmpMode;
use crate::dsp::strings::TUNINGS;
use crate::params::KauaitarParamsParamId as P;
use crate::params::{self, load_f32};
use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

// ---------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------

pub fn enum_index(ctx: &Ctx, id: P, count: usize) -> usize {
    ((ctx.get_param(id) * (count - 1) as f32).round() as usize).min(count - 1)
}

fn set_enum(ctx: &Ctx, id: P, idx: usize, count: usize) {
    ctx.automate(id, idx as f64 / (count - 1) as f64);
}

fn default_norm(ctx: &Ctx, id: P) -> f64 {
    let raw: u32 = id.into();
    ctx.params().param_infos().into_iter().find(|i| i.id == raw).map_or(0.0, |i| i.range.normalize(i.default_plain))
}

fn same(a: P, b: P) -> bool {
    u32::from(a) == u32::from(b)
}

/// The amplifiers from the smallest to the largest, with the value each has
/// in the parameter (where new ones were added at the end).
pub const AMPS: [(AmpMode, &str); 5] = [(AmpMode::Combo, "Combo"), (AmpMode::Prewar, "Prewar"), (AmpMode::Lagoon, "Lagoon"), (AmpMode::Stage, "Stage"), (AmpMode::Line, "Line")];
const GUITARS: [&str; 3] = ["Pan", "Plank", "Koa"];

fn amp_index(a: AmpMode) -> usize {
    params::AMPS.iter().position(|b| *b == a).unwrap_or(0)
}

/// Controls that do nothing on the chosen amplifier or guitar.
pub fn asleep(ctx: &Ctx, id: P) -> bool {
    let any = |ps: &[P]| ps.iter().any(|p| same(*p, id));
    let without = |p: P| ctx.get_param(p) < 0.002;
    let amp = match params::AMPS[enum_index(ctx, P::Amp, params::AMPS.len())] {
        AmpMode::Combo | AmpMode::Lagoon => any(&[P::Middle, P::Bright, P::Reverb]),
        // One knob for the tone: the one for the bass.
        AmpMode::Prewar => any(&[P::Middle, P::Treble, P::Bright, P::Reverb]),
        AmpMode::Stage => false,
        AmpMode::Line => any(&[P::Jack, P::Volume, P::Treble, P::Middle, P::Bass, P::Bright, P::Mic, P::Noise, P::Reverb]),
    };
    let koa = enum_index(ctx, P::Build, 3) == 2;
    amp || koa && any(&[P::PickupAt, P::Tone]) || any(&[P::EchoTime]) && without(P::Echo) || any(&[P::Speed]) && without(P::Tremolo) || any(&[P::FarAt]) && without(P::Far)
}

/// What a knob is called on the chosen amplifier. One of them has a single
/// control for the tone, and on another what goes up and down is the pitch.
fn called(ctx: &Ctx, id: P, name: &'static str) -> &'static str {
    match params::AMPS[enum_index(ctx, P::Amp, params::AMPS.len())] {
        AmpMode::Prewar if same(id, P::Bass) => "Tone",
        AmpMode::Lagoon if same(id, P::Tremolo) => "Warble",
        _ => name,
    }
}

/// How much of a drag counts, across and up: up is more everywhere, and to
/// the right as well where the drawing grows that way.
const UP: Vec2 = vec2(0.35, 1.0);
const ACROSS: Vec2 = vec2(1.0, 1.0);

/// How far the pointer has moved. Taking hold needs a few points of travel
/// before it counts as a drag: they are not lost.
fn moved(ui: &Ui, resp: &Response) -> Vec2 {
    if resp.drag_started() {
        ui.input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos())).map_or(Vec2::ZERO, |(a, b)| b - a)
    } else {
        resp.drag_delta()
    }
}

/// A drag edits `id`: 200 points from one end to the other.
fn drag_param(ui: &Ui, ctx: &Ctx, resp: &Response, id: P, along: Vec2) {
    let raw_id = resp.id.with("raw");
    if resp.drag_started() {
        ctx.begin_edit(id);
        ui.ctx().data_mut(|d| d.insert_temp(raw_id, ctx.get_param(id)));
    }
    if resp.dragged() {
        let full = if ui.input(|i| i.modifiers.shift) { 1200.0 } else { 200.0 };
        let raw: f32 = ui.ctx().data(|d| d.get_temp(raw_id)).unwrap_or_else(|| ctx.get_param(id));
        let d = moved(ui, resp);
        let raw = (raw + (d.x * along.x - d.y * along.y) / full).clamp(0.0, 1.0);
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

/// Notches of a selector the pointer has been dragged over, one per 24
/// points.
fn notches(ui: &Ui, resp: &Response) -> i32 {
    let acc_id = resp.id.with("acc");
    let mut n = 0;
    if resp.dragged() {
        let mut acc: f32 = ui.ctx().data(|d| d.get_temp(acc_id)).unwrap_or(0.0);
        let d = moved(ui, resp);
        acc += d.x + d.y;
        if acc.abs() > 24.0 {
            n = acc.signum() as i32;
            acc = 0.0;
        }
        ui.ctx().data_mut(|d| d.insert_temp(acc_id, acc));
    }
    if resp.drag_stopped() {
        ui.ctx().data_mut(|d| d.insert_temp(acc_id, 0.0f32));
    }
    n
}

fn drag_notches(ui: &Ui, ctx: &Ctx, resp: &Response, id: P, count: usize) {
    let by = notches(ui, resp);
    if by != 0 {
        let cur = enum_index(ctx, id, count) as i32;
        set_enum(ctx, id, (cur + by).clamp(0, count as i32 - 1) as usize, count);
    }
}

/// Something red inside a drawing: what it sets across and what it sets up
/// or down, with the coordinate of either end of the range.
pub struct Handle {
    pub x: Option<(P, f32, f32)>,
    pub y: Option<(P, f32, f32)>,
    /// Where it stays in a direction it does not move in.
    pub rest: Pos2,
}

impl Handle {
    pub fn pos(&self, ctx: &Ctx) -> Pos2 {
        let on = |v: Option<(P, f32, f32)>, rest: f32| v.map_or(rest, |(p, a, b)| lerp(a, b, ctx.get_param(p)));
        pos2(on(self.x, self.rest.x), on(self.y, self.rest.y))
    }
    pub fn ids(&self) -> impl Iterator<Item = P> + use<> {
        [self.x, self.y].into_iter().flatten().map(|(p, ..)| p)
    }
}

/// Handles share the ground they move on: the nearest one answers. Returns
/// the one under the pointer.
pub fn handles(ui: &Ui, ctx: &Ctx, area: Rect, key: egui::Id, hs: &[Handle]) -> Option<usize> {
    let resp = ui.interact(area, key, Sense::click_and_drag());
    let near = |p: Pos2| (0..hs.len()).min_by(|&a, &b| hs[a].pos(ctx).distance(p).total_cmp(&hs[b].pos(ctx).distance(p)));
    let held = key.with("held");
    let pointer = ui.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos()));
    if resp.drag_started()
        && let Some(i) = pointer.and_then(near)
    {
        let h = &hs[i];
        let get = |v: Option<(P, f32, f32)>| v.map_or(0.0, |(p, ..)| ctx.get_param(p));
        h.ids().for_each(|p| ctx.begin_edit(p));
        ui.ctx().data_mut(|d| d.insert_temp(held, Some((i, get(h.x), get(h.y)))));
    }
    let now: Option<(usize, f32, f32)> = ui.ctx().data(|d| d.get_temp(held)).unwrap_or(None);
    if resp.dragged()
        && let Some((i, mut x, mut y)) = now
        && let Some(h) = hs.get(i)
    {
        let fine = if ui.input(|i| i.modifiers.shift) { 6.0 } else { 1.0 };
        let d = moved(ui, &resp) / fine;
        for (v, raw, d) in [(h.x, &mut x, d.x), (h.y, &mut y, d.y)] {
            if let Some((p, a, b)) = v {
                *raw = (*raw + d / (b - a)).clamp(0.0, 1.0);
                ctx.set_param(p, f64::from(*raw));
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(held, Some((i, x, y))));
    }
    if resp.drag_stopped() {
        if let Some(h) = now.and_then(|(i, ..)| hs.get(i)) {
            h.ids().for_each(|p| ctx.end_edit(p));
        }
        ui.ctx().data_mut(|d| d.insert_temp::<Option<(usize, f32, f32)>>(held, None));
    }
    if resp.double_clicked()
        && let Some(i) = pointer.and_then(near)
    {
        hs[i].ids().for_each(|p| ctx.automate(p, default_norm(ctx, p)));
    }
    if resp.dragged() {
        now.map(|n| n.0)
    } else if resp.hovered() {
        resp.hover_pos().and_then(near)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Cells
// ---------------------------------------------------------------------------

/// The paints of one drawing, faded if it has no say at the moment.
#[derive(Clone, Copy)]
struct Tint {
    ink: Color32,
    fill: Color32,
    solid: Color32,
    track: Color32,
    hot: bool,
    off: bool,
}

fn tint(k: Look, accent: Color32, hot: bool, off: bool) -> Tint {
    let g = k.g;
    if off {
        Tint { ink: mix(g.wash, g.faint, 0.8), fill: mix(g.wash, g.faint, 0.4), solid: mix(g.wash, g.faint, 0.6), track: g.deep, hot: false, off }
    } else {
        Tint { ink: g.ink, fill: accent, solid: g.solid, track: g.faint, hot, off }
    }
}

const CAPTION: f32 = 31.0;

/// Name over value, centred.
fn caption(pt: &Painter, k: Look, r: Rect, name: &str, value: &str, t: Tint) {
    let g = k.g;
    let (a, b) = if t.off { (g.faint, g.faint) } else { (if t.hot { g.ink } else { g.dim }, g.ink) };
    let room = r.width() - 2.0;
    let v = text(pt, k, pos2(r.center().x, r.bottom() - 1.0), Align2::CENTER_BOTTOM, value, fit(pt, value, k.strong(14.0), room), b, room);
    text(pt, k, pos2(r.center().x, v.top() + 2.0), Align2::CENTER_BOTTOM, name, fit(pt, name, k.name(14.0), room), a, room);
}

/// Drawing and caption of a cell. In a cell much taller than it needs they
/// stay together in the middle.
pub fn split(k: Look, cell: Rect) -> (Rect, Rect) {
    let cell = around(cell.center(), cell.width(), cell.height().min(1.3 * CELL_H * k.s));
    let h = (CAPTION * k.s).max(28.0).min(0.5 * cell.height());
    let y = cell.bottom() - h;
    (Rect::from_min_max(cell.min + vec2(4.0, 2.0), pos2(cell.right() - 4.0, y - 2.0)), Rect::from_min_max(pos2(cell.left(), y), cell.max))
}

pub fn control(ui: &mut Ui, ctx: &Ctx, k: Look, it: &Item, cell: Rect, accent: Color32) {
    let key = ui.id().with(("control", u32::from(it.ids[0].0)));
    let (d, cap) = split(k, cell);
    match it.kind {
        Kind::Slide | Kind::Ripple | Kind::Islands | Kind::Wave | Kind::Stone | Kind::Palm => several(ui, ctx, k, it, d, cap, accent, key),
        Kind::Guitars | Kind::Amps => choice(ui, ctx, k, it, cell, accent, key),
        Kind::Tuning => tuning(ui, ctx, k, it, cell, accent, key),
        Kind::Overlap | Kind::Eye | Kind::Star | Kind::Spark | Kind::Jacks => switch(ui, ctx, k, it, cell, accent, key),
        Kind::Steel => steel(ui, ctx, k, it, cell, accent, key),
        _ => {
            let (id, name) = it.ids[0];
            let resp = ui.interact(cell, key, Sense::click_and_drag());
            let along = if matches!(it.kind, Kind::Comet | Kind::Hairpin | Kind::Rust | Kind::Leaning) { ACROSS } else { UP };
            drag_param(ui, ctx, &resp, id, along);
            let t = tint(k, accent, resp.hovered() || resp.dragged(), asleep(ctx, id));
            let v = ctx.get_param(id);
            let live = if it.kind == Kind::Foot { load_f32(&ctx.params().ui.pedal) } else { v };
            draw(ui.painter(), k, it.kind, d, v, live, t);
            caption(ui.painter(), k, cap, name, &ctx.format_param(id), t);
        }
    }
}

/// Radius of what can be taken hold of.
fn grip(k: Look) -> f32 {
    (5.4 * k.s).clamp(4.6, 9.0)
}

/// The drawings with a single value.
fn draw(pt: &Painter, k: Look, kind: Kind, d: Rect, v: f32, live: f32, t: Tint) {
    let g = k.g;
    let (c, w, h) = (d.center(), d.width(), d.height());
    let m = w.min(h);
    let lw = k.line();
    let b = grip(k);
    match kind {
        Kind::Bow => {
            let half = 0.5 * w.min(1.5 * h) - 4.0;
            let base = d.bottom() - 5.0;
            let up = v * (h - 14.0);
            seg(pt, pos2(c.x - half, base), pos2(c.x + half, base), 0.6 * lw, t.track);
            line(pt, curve(24, |u| pos2(c.x + (2.0 * u - 1.0) * half, base - up * 4.0 * u * (1.0 - u))), 1.5 * lw, t.fill);
            for x in [-half, half] {
                pt.circle_filled(pos2(c.x + x, base), 0.55 * b, t.ink);
            }
            ball(pt, k, pos2(c.x, base - up), b, t.hot, t.off);
        }
        Kind::Moon => {
            let r = 0.46 * m;
            pt.circle_filled(c, r, if t.off { t.track } else { g.solid });
            let limb = |x: f32| curve(24, |u| {
                let a = PI * (u - 0.5);
                c + r * vec2(x * a.cos(), a.sin())
            });
            if v > 0.01 {
                ribbon(pt, &limb(1.0), &limb(1.0 - 2.0 * v), if t.off { t.fill } else { g.yellow });
            }
            ball(pt, k, c + vec2(r * (1.0 - 2.0 * v), 0.0), b, t.hot, t.off);
        }
        Kind::Windings => {
            let n = 5;
            let step = (w - 8.0).min(1.6 * h) / n as f32;
            let r = 1.5 + v * (0.5 * step - 1.0);
            let y = d.bottom() - 6.0 - 0.5 * step;
            for i in 0..n {
                pt.circle_filled(pos2(c.x + (i as f32 - 2.0) * step, y), r, if i % 2 == 0 { t.fill } else { t.ink });
            }
            // The bar, riding over them.
            let r2 = 0.17 * m;
            let bar = pos2(c.x, y - r - r2);
            pt.circle_filled(bar, r2, t.solid);
            ball(pt, k, bar, b, t.hot, t.off);
        }
        Kind::Amoeba => {
            let r = 0.38 * m;
            let shape = rim(c, 48, |a| r * (1.0 + v * (0.24 * (2.0 * a + 0.8).sin() + 0.20 * (3.0 * a + 2.1).sin() + 0.13 * (5.0 * a + 0.4).sin())));
            blob(pt, c, shape, t.fill);
            pt.circle_filled(c + v * r * vec2(-0.20, 0.12), 0.46 * r, t.solid);
            ball(pt, k, c + v * r * vec2(-0.20, 0.12), b, t.hot, t.off);
        }
        Kind::Plectrum => {
            let r = 0.42 * m;
            // A triangle standing on its point, sharper the harder it is.
            let tri = |a: f32| {
                let phi = (a + PI / 2.0 + PI / 3.0).rem_euclid(TAU / 3.0) - PI / 3.0;
                (0.62 / phi.cos()).min(1.24)
            };
            let c = c - vec2(0.0, 0.12 * r * v);
            blob(pt, c, rim(c, 72, |a| r * lerp(0.88, tri(a), v * v * (3.0 - 2.0 * v))), t.fill);
            let tip = r * lerp(0.88, 1.24, v * v * (3.0 - 2.0 * v));
            ball(pt, k, c + vec2(0.0, tip), b, t.hot, t.off);
        }
        Kind::Strokes => {
            let n = 5;
            let step = (w - 10.0).min(1.3 * h) / n as f32;
            for i in 0..n {
                let x = c.x + (i as f32 - 2.0) * step;
                let tall = (h - 14.0) * lerp(0.72, 0.16 + 0.84 * i as f32 / (n - 1) as f32, v);
                let top = pos2(x, d.bottom() - 4.0 - tall);
                seg(pt, pos2(x, d.bottom() - 4.0), top, 1.5 * lw, if i == 0 { t.ink } else { t.fill });
                if i == 0 {
                    ball(pt, k, top, b, t.hot, t.off);
                }
            }
        }
        Kind::Volcano => {
            let base = d.bottom() - 3.0;
            let tall = h - 12.0;
            let half = 0.46 * w.min(1.3 * h);
            let slope = |u: f32| half * (0.14 + 0.86 * (1.0 - u).powf(1.5));
            let side = |s: f32, a: f32, b: f32| curve(16, |u| {
                let u = lerp(a, b, u);
                pos2(c.x + s * slope(u), base - tall * u)
            });
            ribbon(pt, &side(-1.0, 0.0, 1.0), &side(1.0, 0.0, 1.0), t.solid);
            if v < 0.995 {
                ribbon(pt, &side(-1.0, v, 1.0), &side(1.0, v, 1.0), t.fill);
            }
            let y = base - tall * v;
            seg(pt, pos2(c.x - half - 2.0, y), pos2(c.x + half + 2.0, y), 0.6 * lw, t.ink);
            ball(pt, k, pos2(c.x + slope(v), y), b, t.hot, t.off);
        }
        Kind::Leaning => {
            let n = 5;
            let lean = 0.5 * v * (w - 16.0).min(1.5 * h);
            let p = |i: usize| {
                let u = i as f32 / (n - 1) as f32;
                pos2(c.x + (2.0 * u - 1.0) * lean, lerp(d.bottom() - 7.0, d.top() + 7.0, u))
            };
            seg(pt, p(0), p(n - 1), 0.6 * lw, t.track);
            for i in 0..n - 1 {
                pt.circle_filled(p(i), 0.075 * m + 1.0, if i % 2 == 0 { t.fill } else { t.ink });
            }
            ball(pt, k, p(n - 1), b, t.hot, t.off);
        }
        Kind::Comet => {
            let wide = (w - 12.0).min(2.0 * h);
            let head = pos2(c.x - 0.5 * wide + 7.0, c.y);
            let long = 6.0 + v * (wide - 18.0);
            let edge = |s: f32| curve(20, |u| head + vec2(long * u, s * 0.26 * h * (1.0 - u).powf(1.2)));
            seg(pt, head, head + vec2(wide - 12.0, 0.0), 0.6 * lw, t.track);
            ribbon(pt, &edge(-1.0), &edge(1.0), t.fill);
            pt.circle_filled(head, 0.26 * h, t.fill);
            pt.circle_filled(head, 0.13 * h, t.solid);
            ball(pt, k, head + vec2(long, 0.0), b, t.hot, t.off);
        }
        Kind::Rust => {
            let wide = w - 10.0;
            let front = v * wide;
            for i in 0..4 {
                let y = d.top() + (i as f32 + 0.6) * h / 4.2;
                let x0 = c.x - 0.5 * wide;
                seg(pt, pos2(x0 + front, y), pos2(x0 + wide, y), (0.7 + 0.35 * i as f32) * lw, t.ink);
                // Behind the front the string comes apart.
                let bits = (wide / 7.0) as u32;
                for j in 0..bits {
                    let x = (j as f32 + 0.5) * wide / bits as f32;
                    if x < front - 2.0 {
                        let q = hash(j * 7 + i * 131);
                        pt.circle_filled(pos2(x0 + x, y + (q - 0.5) * 5.0), (0.8 + 1.7 * hash(j * 13 + i * 17)) * k.s, if q > 0.45 { t.fill } else { t.track });
                    }
                }
            }
            ball(pt, k, pos2(c.x - 0.5 * wide + front, d.top() + 2.6 * h / 4.2), b, t.hot, t.off);
        }
        Kind::Knob => {
            let r = 0.36 * m;
            let a = |v: f32| PI * (0.75 + 1.5 * v);
            let dir = |v: f32| vec2(a(v).cos(), a(v).sin());
            for i in 0..=10 {
                let u = i as f32 / 10.0;
                pt.circle_filled(c + dir(u) * (r + 0.12 * m), if i % 5 == 0 { 0.9 * lw } else { 0.55 * lw }, if u <= v + 0.01 { t.fill } else { t.track });
            }
            pt.circle_filled(c, r, t.solid);
            seg(pt, c - dir(v) * 0.35 * r, c + dir(v) * 0.8 * r, 1.6 * lw, if t.off { g.faint } else { g.paper });
            ball(pt, k, c + dir(v) * r, b, t.hot, t.off);
        }
        Kind::Fork => {
            let half = 0.20 * m;
            let (top, bottom) = (d.top() + 3.0, d.bottom() - 3.0);
            let bend = lerp(top, bottom, 0.66);
            let mut u = vec![pos2(c.x - half, top)];
            u.extend(curve(16, |s| pos2(c.x, bend) + half * vec2(-(PI * s).cos(), (PI * s).sin())));
            u.push(pos2(c.x + half, top));
            line(pt, u, 1.7 * lw, t.fill);
            seg(pt, pos2(c.x, bend + half), pos2(c.x, bottom), 1.7 * lw, t.fill);
            // 440 has a mark of its own.
            let y = |v: f32| lerp(bend + 0.2 * half, top + 2.0, v);
            let concert = (440.0 - 415.0) / (466.0 - 415.0);
            for s in [-1.0, 1.0] {
                seg(pt, pos2(c.x + s * (half + 5.0), y(concert)), pos2(c.x + s * (half + 9.0), y(concert)), 0.7 * lw, t.ink);
            }
            ball(pt, k, pos2(c.x, y(v)), b, t.hot, t.off);
        }
        Kind::Sun => {
            let r = 0.24 * m;
            let a = |v: f32| PI * (0.75 + 1.5 * v);
            let dir = |v: f32| vec2(a(v).cos(), a(v).sin());
            for i in 0..=12 {
                let u = i as f32 / 12.0;
                let lit = u <= v + 0.01;
                seg(pt, c + dir(u) * (r + 3.0), c + dir(u) * (if lit { 0.46 } else { 0.35 } * m), if lit { 1.2 * lw } else { 0.7 * lw }, if lit { t.ink } else { t.track });
            }
            pt.circle_filled(c, r, if t.off { t.fill } else { g.yellow });
            ball(pt, k, c + dir(v) * 0.42 * m, b, t.hot, t.off);
        }
        Kind::Cone => {
            let r = 0.45 * m;
            pt.circle_filled(c, r, t.solid);
            pt.circle_stroke(c, 0.70 * r, Stroke::new(0.6 * lw, t.track));
            pt.circle_filled(c, 0.32 * r, t.fill);
            let dir = vec2(0.766, -0.643);
            seg(pt, c, c + dir * r, 0.6 * lw, if t.off { t.track } else { g.paper });
            ball(pt, k, c + dir * r * v, b, t.hot, t.off);
        }
        Kind::Swarm => {
            let n = 22;
            let on = (v * n as f32).round() as u32;
            for i in 0..n {
                let (a, r) = (TAU * hash(i * 5 + 3), (0.16 + 0.32 * hash(i * 5 + 4).sqrt()) * m);
                let p = c + r * vec2(1.15 * a.cos(), a.sin());
                pt.circle_filled(p, if i < on { (1.3 + 1.3 * hash(i)) * k.s } else { 0.7 * k.s }, if i >= on { t.track } else if i % 3 == 0 { t.fill } else { t.ink });
            }
            ball(pt, k, c, b * (0.7 + 0.5 * v), t.hot, t.off);
        }
        Kind::Foot => {
            // A footprint, as deep as the pedal is down.
            let (top, bottom) = (d.top() + 2.0, d.bottom() - 2.0);
            let tall = bottom - top;
            let y = |v: f32| lerp(bottom, top, v);
            let bump = |u: f32, c: f32, w: f32| (-((u - c) / w).powi(2)).exp();
            // The sole, from the heel up, a little hollow on the inside.
            let sole = |s: f32, a: f32, b: f32| curve(24, |q| {
                let u = lerp(a, b, q);
                let end = (1.0 - (2.0 * u / 0.74 - 1.0).powi(6)).max(0.0).sqrt();
                let half = 0.085 + 0.055 * bump(u, 0.10, 0.16) + 0.105 * bump(u, 0.60, 0.17);
                pos2(c.x + tall * (s * half * end - 0.035 * bump(u, 0.34, 0.16)), y(u))
            });
            let paint = |a: f32, b: f32, col: Color32| if b > a + 0.01 { ribbon(pt, &sole(-1.0, a, b), &sole(1.0, a, b), col) };
            paint(v.min(0.74), 0.74, t.track);
            paint(0.0, v.min(0.74), t.fill);
            for i in 0..5 {
                let q = i as f32;
                let toe = pos2(c.x + tall * (-0.165 + 0.088 * q), y([0.885, 0.915, 0.895, 0.86, 0.80][i]));
                pt.circle_filled(toe, tall * [0.070, 0.047, 0.043, 0.039, 0.035][i], if v > 0.74 + 0.04 * q { t.fill } else { t.track });
            }
            // Where a pedal of flesh and steel is, if there is one.
            if (live - v).abs() > 0.01 {
                seg(pt, pos2(c.x - 0.26 * tall, y(live)), pos2(c.x + 0.26 * tall, y(live)), 0.8 * lw, t.ink);
            }
            ball(pt, k, pos2(c.x, y(v.clamp(0.04, 0.96))), b, t.hot, t.off);
        }
        Kind::Hairpin => {
            let wide = (w - 14.0).min(2.0 * h);
            let from = pos2(c.x - 0.5 * wide, c.y);
            let long = 7.0 + v * (wide - 9.0);
            let open = 0.36 * h * (0.25 + 0.75 * v);
            for s in [-1.0, 1.0] {
                seg(pt, from, from + vec2(wide - 2.0, s * 0.36 * h), 0.6 * lw, t.track);
            }
            ribbon(pt, &[from, from + vec2(long, -open)], &[from, from + vec2(long, open)], t.fill);
            for s in [-1.0, 1.0] {
                seg(pt, from, from + vec2(long, s * open), lw, t.ink);
            }
            ball(pt, k, from + vec2(long, 0.0), b, t.hot, t.off);
        }
        Kind::Coil => {
            let top = d.top() + 3.0;
            let long = lerp(0.24, 0.80, v) * h;
            seg(pt, pos2(c.x - 0.26 * m, top), pos2(c.x + 0.26 * m, top), 1.6 * lw, t.ink);
            let turns = 6.0;
            let coil = curve(96, |u| pos2(c.x + 0.20 * m * (TAU * turns * u).sin() * (6.0 * u.min(1.0 - u)).min(1.0), top + long * u - 0.045 * m * (TAU * turns * u).cos() + 0.045 * m));
            line(pt, coil, 1.1 * lw, t.fill);
            ball(pt, k, pos2(c.x, top + long + 0.6 * b), b, t.hot, t.off);
        }
        Kind::Rainbow => {
            let foot = pos2(c.x, d.bottom() - 4.0);
            let r1 = (0.48 * w).min(h - 9.0);
            let r0 = 0.24 * r1;
            let paints = [g.paper, g.blue, g.green, g.yellow, g.solid];
            let n = paints.len();
            let step = (r1 - r0) / n as f32;
            for (i, p) in paints.iter().enumerate() {
                let r = r0 + (i as f32 + 0.5) * step;
                let lit = (v * n as f32 - i as f32).clamp(0.0, 1.0);
                let arc = curve(28, |u| foot + r * vec2(-(PI * u).cos(), -(PI * u).sin()));
                pt.add(Shape::line(arc.clone(), Stroke::new(0.5 * lw, t.track)));
                if lit > 0.02 {
                    pt.add(Shape::line(arc, Stroke::new((0.86 * step * lit).max(0.5 * lw), if t.off { t.fill } else { *p })));
                }
            }
            ball(pt, k, foot - vec2(0.0, lerp(r0, r1, v)), b, t.hot, t.off);
        }
        Kind::Ladder => {
            let (top, bottom) = (d.top() + 3.0, d.bottom() - 3.0);
            let half = |y: f32| 0.17 * m * lerp(1.18, 0.86, (bottom - y) / (bottom - top));
            for s in [-1.0, 1.0] {
                seg(pt, pos2(c.x + s * half(bottom), bottom), pos2(c.x + s * half(top), top), lw, t.ink);
            }
            for i in 0..7 {
                // From −24 to +12 dB; nothing added, nothing taken is the
                // long one.
                let y = lerp(bottom - 4.0, top + 4.0, i as f32 / 6.0);
                let zero = i == 4;
                let x = if zero { half(y) + 0.13 * m } else { half(y) };
                seg(pt, pos2(c.x - x, y), pos2(c.x + x, y), if zero { 1.5 * lw } else { 0.8 * lw }, if zero { t.fill } else { t.ink });
            }
            ball(pt, k, pos2(c.x, lerp(bottom - 4.0, top + 4.0, v)), 1.15 * b, t.hot, t.off);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Several values in one drawing
// ---------------------------------------------------------------------------

fn several(ui: &mut Ui, ctx: &Ctx, k: Look, it: &Item, d: Rect, cap: Rect, accent: Color32, key: egui::Id) {
    // The names first: each has a column of its own.
    let n = it.ids.len();
    let cw = cap.width() / n as f32;
    let mut hot_name = [false; 3];
    for (i, &(id, name)) in it.ids.iter().enumerate() {
        let r = Rect::from_min_size(pos2(cap.left() + i as f32 * cw, cap.top()), vec2(cw, cap.height()));
        let resp = ui.interact(r, key.with(("name", i)), Sense::click_and_drag());
        drag_param(ui, ctx, &resp, id, UP);
        hot_name[i] = resp.hovered() || resp.dragged();
        caption(ui.painter(), k, r, called(ctx, id, name), &ctx.format_param(id), tint(k, accent, hot_name[i], asleep(ctx, id)));
    }
    let g = k.g;
    let b = grip(k);
    let lw = k.line();
    let (w, h) = (d.width(), d.height());
    let v = |i: usize| ctx.get_param(it.ids[i].0);
    let hs = grounds(it.kind, k, d);
    let hot = handles(ui, ctx, d, key, &hs);
    let pt = ui.painter();
    let t = tint(k, accent, false, false);
    let held = |i: usize| hot == Some(i);
    match it.kind {
        // The way into a note: from below it, in the time an octave takes.
        Kind::Slide => {
            let (from, to) = (hs[0].pos(ctx), hs[1].pos(ctx));
            let note = to.y;
            seg(pt, pos2(d.left(), note), pos2(d.right(), note), 0.6 * lw, t.track);
            let ease = |u: f32| u * u * u * (10.0 - 15.0 * u + 6.0 * u * u);
            line(pt, curve(28, |u| pos2(lerp(from.x, to.x, u), lerp(from.y, to.y, ease(u)))), 1.7 * lw, t.fill);
            seg(pt, to, pos2(d.right(), note), 1.7 * lw, t.ink);
            ball(pt, k, from, b, held(0) || hot_name[1], false);
            ball(pt, k, to, b, held(1) || hot_name[0], false);
        }
        // A held note: it waits, then it rolls.
        Kind::Ripple => {
            let (wait, end) = (hs[0].pos(ctx), hs[1].pos(ctx));
            let mid = wait.y;
            let amp = mid - end.y;
            let cycles = lerp(1.6, 5.6, v(2));
            seg(pt, pos2(d.left(), mid), wait, 1.4 * lw, t.ink);
            let ramp = |u: f32| (3.0 * u).min(1.0);
            line(pt, curve(110, |u| pos2(lerp(wait.x, end.x, u), mid - amp * ramp(u) * (TAU * (cycles * (u - 1.0) + 0.25)).sin())), 1.7 * lw, t.fill);
            ball(pt, k, wait, b, held(0) || hot_name[0], false);
            star(pt, end, 2.0 * b, 4, 0.8 * lw, t.ink, 0.39);
            ball(pt, k, end, b, held(1) || hot_name[1] || hot_name[2], false);
        }
        // Three islands. Where two overlap there is shade.
        Kind::Islands => {
            let sea = d.bottom() - 5.0;
            let paints = [g.blue, g.green, g.yellow];
            const N: usize = 72;
            let sigma = 0.34 * w;
            let peak: [Pos2; 3] = std::array::from_fn(|i| hs[i].pos(ctx));
            let tall = |i: usize, x: f32| {
                let z = ((x - peak[i].x) / sigma).abs().min(1.0);
                (sea - peak[i].y) * (0.5 + 0.5 * (PI * z).cos()).powf(1.25)
            };
            let xs: Vec<f32> = (0..=N).map(|j| lerp(d.left(), d.right(), j as f32 / N as f32)).collect();
            let ground: Vec<Pos2> = xs.iter().map(|x| pos2(*x, sea)).collect();
            let edge = |f: &dyn Fn(f32) -> f32| -> Vec<Pos2> { xs.iter().map(|x| pos2(*x, sea - f(*x))).collect() };
            let sleeps: [bool; 3] = std::array::from_fn(|i| asleep(ctx, it.ids[i].0));
            for i in 0..3 {
                ribbon(pt, &edge(&|x| tall(i, x)), &ground, if sleeps[i] { mix(g.wash, g.faint, 0.35) } else { paints[i] });
            }
            for i in 0..2 {
                if !sleeps[i] && !sleeps[i + 1] {
                    ribbon(pt, &edge(&|x| tall(i, x).min(tall(i + 1, x))), &ground, g.solid);
                }
            }
            line(pt, curve(60, |u| pos2(lerp(d.left(), d.right(), u), sea + 1.0 + 1.4 * (TAU * 7.0 * u).sin())), lw, t.ink);
            for i in 0..3 {
                ball(pt, k, peak[i], b, held(i) || hot_name[i], sleeps[i]);
            }
        }
        // The tide: how high, how often.
        Kind::Wave => {
            let crest = hs[0].pos(ctx);
            let mid = d.top() + 0.56 * h;
            let amp = mid - crest.y;
            let long = lerp(1.1, 0.24, v(1)) * w;
            let sea = |lag: f32| curve(80, |u| {
                let x = lerp(d.left(), d.right(), u);
                pos2(x, mid - amp * (TAU * (x - crest.x) / long + lag).cos())
            });
            let floor = curve(80, |u| pos2(lerp(d.left(), d.right(), u), d.bottom() - 2.0));
            ribbon(pt, &sea(0.0), &floor, if amp < 1.0 { g.deep } else { t.fill });
            line(pt, sea(0.0), lw, t.ink);
            ball(pt, k, crest, b, held(0) || hot_name[0] || hot_name[1], false);
        }
        // A stone thrown over the water: every hop is a repeat.
        Kind::Stone => {
            let first = hs[0].pos(ctx);
            let water = d.bottom() - 6.0;
            let hop = first.x - (d.left() + 8.0);
            let amount = v(0);
            let back = 0.12 + 0.46 * amount;
            line(pt, curve(60, |u| pos2(lerp(d.left(), d.right(), u), water + 1.4 * (TAU * 8.0 * u).sin())), lw, t.ink);
            let thrown = pos2(d.left() + 8.0, lerp(water, d.top(), 0.86));
            let high = |i: i32| if i == 0 { water - thrown.y } else { (water - first.y) * back.powi(i - 1).max(0.03) };
            let mut i = 0;
            let mut x = thrown.x;
            while x + hop <= d.right() - 3.0 && i < 9 && (i == 0 || amount > 0.002) {
                let (a, z) = (high(i), high(i + 1));
                // Down to the water and up again.
                line(pt, curve(20, |u| pos2(lerp(x, x + hop, u), water - if u < 0.5 { a * (1.0 - (2.0 * u).powi(2)) } else { z * (1.0 - (2.0 * u - 2.0).powi(2)) })), 0.7 * lw, t.track);
                x += hop;
                i += 1;
                if i > 1 {
                    pt.circle_filled(pos2(x, water - high(i)), (1.05 * b * back.powf(0.35 * (i - 1) as f32)).max(1.6), t.fill);
                }
            }
            pt.circle_filled(thrown, 1.25 * b, t.solid);
            ball(pt, k, first, b, held(0) || hot_name[0] || hot_name[1], false);
        }
        // The amplifier on the beach, and somewhere along it a palm with the
        // other loudspeaker in its crown. Turned down, it is a coconut in
        // the sand.
        Kind::Palm => {
            let top = hs[0].pos(ctx);
            let sand = d.bottom() - 5.0;
            seg(pt, pos2(d.left(), sand), pos2(d.right(), sand), lw, t.ink);
            // A mark every five metres.
            let Some((_, near, far)) = hs[0].x else { return };
            for m in [5.0f32, 10.0, 15.0, 20.0] {
                let x = lerp(near, far, (m - 2.0) / 18.0);
                seg(pt, pos2(x, sand), pos2(x, sand + 4.0), 0.6 * lw, t.ink);
            }
            let side = 0.30 * h;
            let amp = around(pos2(d.left() + 0.55 * side, sand - 0.5 * side), side, side);
            pt.rect_filled(amp, CornerRadius::same(2), t.solid);
            pt.circle_filled(amp.center(), 0.30 * side, t.fill);
            let up = v(0);
            if up > 0.002 {
                let foot = pos2(top.x + 0.10 * h, sand);
                let bend = |u: f32| pos2(lerp(foot.x, top.x, u) - 0.10 * h * (PI * u).sin(), lerp(foot.y, top.y, u));
                line(pt, curve(20, bend), 1.5 * lw, t.ink);
                let long = (0.20 + 0.16 * up) * h;
                for (i, a) in [-2.95f32, -2.45, -1.85, -1.25, -0.70, -0.15].into_iter().enumerate() {
                    let leaf = |s: f32| curve(12, |u| {
                        let droop = 0.42 * long * u * u;
                        let fat = 0.11 * long * (PI * u.powf(0.7)).sin();
                        top + long * u * vec2(a.cos(), 0.75 * a.sin()) + vec2(-s * fat * a.sin(), droop + s * fat * a.cos())
                    });
                    ribbon(pt, &leaf(-1.0), &leaf(1.0), if i % 2 == 0 { g.green } else { mix(g.green, g.solid, 0.25) });
                }
            }
            ball(pt, k, top, b, held(0) || hot_name[0] || hot_name[1], false);
        }
        _ => {}
    }
}

/// Where the handles of a drawing move.
pub fn grounds(kind: Kind, k: Look, d: Rect) -> Vec<Handle> {
    let b = grip(k) + 1.0;
    let (l, r, t, w, h) = (d.left(), d.right(), d.top(), d.width(), d.height());
    match kind {
        Kind::Slide => {
            let note = t + 0.22 * h;
            vec![
                Handle { x: None, y: Some((P::Approach, note, d.bottom() - b)), rest: pos2(l + b, note) },
                Handle { x: Some((P::Glide, l + 3.0 * b, r - 1.5 * b)), y: None, rest: pos2(r, note) },
            ]
        }
        Kind::Ripple => {
            let mid = t + 0.56 * h;
            vec![
                Handle { x: Some((P::Delay, l + b, l + 0.36 * w)), y: None, rest: pos2(l, mid) },
                Handle { x: Some((P::Rate, l + 0.58 * w, r - 1.6 * b)), y: Some((P::Vibrato, mid, t + b)), rest: d.center() },
            ]
        }
        Kind::Islands => [P::Bass, P::Middle, P::Treble]
            .into_iter()
            .enumerate()
            .map(|(i, id)| Handle { x: None, y: Some((id, d.bottom() - 12.0, t + b)), rest: pos2(l + (0.21 + 0.29 * i as f32) * w, t) })
            .collect(),
        Kind::Wave => vec![Handle { x: Some((P::Speed, l + 0.24 * w, r - 1.4 * b)), y: Some((P::Tremolo, t + 0.56 * h, t + b)), rest: d.center() }],
        Kind::Stone => vec![Handle { x: Some((P::EchoTime, l + 8.0 + 0.16 * w, l + 0.70 * w)), y: Some((P::Echo, d.bottom() - 6.0 - b, t + b)), rest: d.center() }],
        Kind::Palm => vec![Handle { x: Some((P::FarAt, l + 0.30 * h + 2.6 * b, r - 2.0 * b)), y: Some((P::Far, d.bottom() - 5.0 - b, t + 0.20 * h)), rest: d.center() }],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Switches and choices
// ---------------------------------------------------------------------------

fn switch(ui: &mut Ui, ctx: &Ctx, k: Look, it: &Item, cell: Rect, accent: Color32, key: egui::Id) {
    let (id, name) = it.ids[0];
    let resp = ui.interact(cell, key, Sense::click());
    let on = ctx.get_param(id) > 0.5;
    if resp.clicked() {
        ctx.automate(id, if on { 0.0 } else { 1.0 });
    }
    let (d, cap) = split(k, cell);
    let t = tint(k, accent, resp.hovered(), asleep(ctx, id));
    let g = k.g;
    let pt = ui.painter();
    let (c, m) = (d.center(), d.width().min(d.height()));
    let lw = k.line();
    let lit = on && !t.off;
    let swell = if t.hot { 1.10 } else { 1.0 };
    match it.kind {
        Kind::Overlap => {
            // One finger down and the other slides; or each note on its own.
            let paint = |sel: bool| if sel { (t.fill, 1.9 * lw) } else { (t.track, 0.9 * lw) };
            let half = 0.40 * d.width().min(1.3 * d.height()) * swell;
            let (col, thick) = paint(!on);
            let y = d.top() + 0.30 * d.height();
            let s = |u: f32| u * u * (3.0 - 2.0 * u);
            line(pt, curve(20, |u| pos2(c.x + (2.0 * u - 1.0) * half, y + 0.16 * m * (1.0 - 2.0 * s(u)))), thick, col);
            let (col, _) = paint(on);
            let y = d.top() + 0.80 * d.height();
            for (i, x) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
                pt.circle_filled(pos2(c.x + 0.8 * x * half, y - [0.0, 0.09, 0.02][i] * m), if on { 0.085 * m } else { 0.05 * m }, col);
            }
        }
        Kind::Eye => {
            let (w, h) = (0.44 * m * swell, 0.24 * m * swell);
            if lit {
                eye(pt, k, c, w, h, g.paper, vec2(0.2, 0.0));
                pt.circle_filled(c + vec2(0.07 * w, 0.0), 0.28 * h, g.red);
            } else {
                line(pt, curve(16, |u| c + vec2((2.0 * u - 1.0) * w, 0.7 * h * (PI * u).sin())), 1.2 * lw, t.ink);
                for u in [0.2, 0.5, 0.8] {
                    let p = c + vec2((2.0 * u - 1.0) * w, 0.7 * h * (PI * u).sin());
                    seg(pt, p, p + vec2((2.0 * u - 1.0) * 0.12 * m, 0.13 * m), 0.8 * lw, t.ink);
                }
            }
        }
        Kind::Star => {
            let r = 0.42 * m * swell;
            star(pt, c, r, 4, if lit { 1.7 * lw } else { 0.8 * lw }, if lit { g.yellow } else { t.track }, 0.2);
            for i in 0..8 {
                let a = 0.2 + PI * i as f32 / 4.0;
                pt.circle_filled(c + r * vec2(a.cos(), a.sin()), if lit { 0.05 * m } else { 0.025 * m }, if lit { t.ink } else { t.track });
            }
            if lit {
                pt.circle_filled(c, 0.10 * m, g.red);
            }
        }
        Kind::Jacks => {
            // The plug is in one of them.
            for (x, sel) in [(-0.24f32, !on), (0.24, on)] {
                let p = c + vec2(x * m, 0.12 * m);
                let r = 0.17 * m * if sel { swell } else { 1.0 };
                pt.circle_filled(p, r, if sel { t.solid } else { t.track });
                pt.circle_filled(p, 0.42 * r, if sel { t.fill } else { k.g.wash });
                if sel {
                    let up = curve(14, |u| p + vec2(0.16 * m * -(0.5 * PI * u).sin() * x.signum() * u, -0.56 * m * u));
                    line(pt, up, 1.5 * lw, if t.off { t.fill } else { g.red });
                    pt.circle_filled(p, 0.42 * r, if t.off { t.fill } else { g.red });
                }
            }
        }
        _ => {
            // Four long points: the glint on a wave.
            let r = 0.48 * m * swell;
            let col = if lit { g.yellow } else { t.track };
            let side = |s: f32, tall: bool| curve(24, |u| {
                let v = 2.0 * u - 1.0;
                let half = s * 0.24 * r * (1.0 - v.abs()).powf(2.4);
                c + if tall { vec2(half, v * r) } else { vec2(0.82 * v * r, half) }
            });
            ribbon(pt, &side(-1.0, true), &side(1.0, true), col);
            ribbon(pt, &side(-1.0, false), &side(1.0, false), col);
            if lit {
                pt.circle_filled(c, 0.08 * m, g.red);
            }
        }
    }
    caption(pt, k, cap, name, &ctx.format_param(id), t);
}

/// The bar: a click takes the next one out of the box.
fn steel(ui: &mut Ui, ctx: &Ctx, k: Look, it: &Item, cell: Rect, accent: Color32, key: egui::Id) {
    let (id, name) = it.ids[0];
    let n = params::STEELS.len();
    let cur = enum_index(ctx, id, n);
    let resp = ui.interact(cell, key, Sense::click_and_drag());
    drag_notches(ui, ctx, &resp, id, n);
    if resp.clicked() {
        set_enum(ctx, id, (cur + 1) % n, n);
    }
    let (d, cap) = split(k, cell);
    let t = tint(k, accent, resp.hovered() || resp.dragged(), false);
    let pt = ui.painter();
    let (c, m) = (d.center(), d.width().min(d.height()));
    let (skin, glint) = metal(k, params::STEELS[cur]);
    let half = 0.34 * m * if t.hot { 1.08 } else { 1.0 };
    let w = 0.36 * m;
    // Lying across, one end round, the other flat.
    let (a, z) = (c + vec2(-half, 0.45 * half), c + vec2(half, -0.45 * half));
    pt.circle_filled(z, 0.5 * w + 0.6 * k.line(), t.ink);
    pt.add(Shape::line(vec![a, z], Stroke::new(w + 1.2 * k.line(), t.ink)));
    pt.circle_filled(z, 0.5 * w, skin);
    pt.add(Shape::line(vec![a + (z - a) * 0.02, z], Stroke::new(w, skin)));
    let up = vec2(-0.13 * w, -0.24 * w);
    line(pt, vec![a + up + (z - a) * 0.12, z + up], 0.13 * w, glint);
    // The other two, waiting.
    for i in 0..n {
        let p = pos2(c.x + (i as f32 - 1.0) * 0.20 * m, d.bottom() - 3.0);
        pt.circle_filled(p, if i == cur { 0.055 * m } else { 0.035 * m }, if i == cur { k.g.red } else { t.track });
    }
    caption(pt, k, cap, name, &ctx.format_param(id), t);
}

/// What a bar looks like: its skin, and the light on it.
pub fn metal(k: Look, s: Steel) -> (Color32, Color32) {
    let g = k.g;
    match s {
        Steel::Chrome => (g.solid, g.paper),
        Steel::Brass => (mix(g.yellow, g.solid, 0.18), mix(g.yellow, g.paper, 0.6)),
        Steel::Glass => (mix(g.blue, g.paper, 0.55), g.paper),
    }
}

/// A few shapes to choose from, each with its name.
fn choice(ui: &mut Ui, ctx: &Ctx, k: Look, it: &Item, cell: Rect, accent: Color32, key: egui::Id) {
    let id = it.ids[0].0;
    let guitars = it.kind == Kind::Guitars;
    // Names in the order they stand in, and the value behind each.
    let shelf: Vec<(usize, &str)> = if guitars { GUITARS.into_iter().enumerate().collect() } else { AMPS.iter().map(|(a, name)| (amp_index(*a), *name)).collect() };
    let n = shelf.len();
    let value = enum_index(ctx, id, n);
    let cur = shelf.iter().position(|(v, _)| *v == value).unwrap_or(0);
    let all = ui.interact(cell, key, Sense::drag());
    let by = notches(ui, &all);
    if by != 0 {
        set_enum(ctx, id, shelf[(cur as i32 + by).clamp(0, n as i32 - 1) as usize].0, n);
    }
    let w = cell.width() / n as f32;
    let name_h = (17.0 * k.s).max(16.0);
    // One size for all the names: the one that fits the widest.
    let size = shelf.iter().map(|(_, name)| fit(ui.painter(), name, k.strong(15.0), w - 2.0).size).fold(f32::MAX, f32::min);
    for (i, &(v, name)) in shelf.iter().enumerate() {
        let r = Rect::from_min_size(pos2(cell.left() + i as f32 * w, cell.top()), vec2(w, cell.height()));
        let resp = ui.interact(r, key.with(i), Sense::click());
        if resp.clicked() {
            set_enum(ctx, id, v, n);
        }
        let on = i == cur;
        let pt = ui.painter();
        let g = k.g;
        let d = Rect::from_min_max(r.min + vec2(3.0, 3.0), pos2(r.right() - 3.0, r.bottom() - name_h - 3.0));
        let (body, trim) = if on { (accent, g.solid) } else { (if resp.hovered() { g.faint } else { mix(g.wash, g.faint, 0.55) }, g.wash) };
        if guitars { guitar(pt, d, i, body, trim, k.line()) } else { amplifier(pt, d, AMPS[i].0, body, trim, k.line()) }
        let font = egui::FontId { size, ..if on { k.strong(15.0) } else { k.name(15.0) } };
        text(pt, k, pos2(r.center().x, r.bottom() - 1.0), Align2::CENTER_BOTTOM, name, font, if on || resp.hovered() { g.ink } else { g.dim }, w - 2.0);
    }
}

/// The three guitars, standing up.
fn guitar(pt: &Painter, d: Rect, i: usize, body: Color32, trim: Color32, lw: f32) {
    let c = d.center();
    let h = d.height().min(1.9 * d.width());
    let (top, bottom) = (c.y - 0.5 * h, c.y + 0.5 * h);
    let y = |v: f32| lerp(top, bottom, v);
    match i {
        0 => {
            seg(pt, pos2(c.x, y(0.04)), pos2(c.x, y(0.6)), 3.2 * lw, body);
            pt.circle_filled(pos2(c.x, y(0.73)), 0.255 * h, body);
            pt.circle_filled(pos2(c.x, y(0.73)), 0.06 * h, trim);
        }
        1 => {
            let half = |v: f32| h * if v < 0.42 { 0.075 } else { lerp(0.17, 0.22, (v - 0.42) / 0.58) };
            let side = |s: f32| vec![pos2(c.x + s * half(0.0), y(0.02)), pos2(c.x + s * half(0.2), y(0.42)), pos2(c.x + s * half(0.421), y(0.47)), pos2(c.x + s * half(1.0), y(0.98))];
            ribbon(pt, &side(-1.0), &side(1.0), body);
            seg(pt, pos2(c.x - 0.10 * h, y(0.76)), pos2(c.x + 0.10 * h, y(0.72)), 1.6 * lw, trim);
        }
        _ => {
            let side = |s: f32| curve(40, |u| pos2(c.x + s * h * koa(u), y(0.02 + 0.96 * u)));
            ribbon(pt, &side(-1.0), &side(1.0), body);
            pt.circle_filled(pos2(c.x, y(0.55)), 0.065 * h, trim);
        }
    }
}

/// Half-width of a hollow-necked guitar, from the head (0) to the tail (1),
/// for a height of one.
pub fn koa(u: f32) -> f32 {
    let bump = |c: f32, w: f32| (-((u - c) / w).powi(2)).exp();
    // The last seventh closes like an ellipse.
    let end = (1.0 - ((u - 0.86) / 0.14).max(0.0).powi(2)).max(0.0).sqrt();
    (0.055 + 0.120 * bump(0.55, 0.13) + 0.195 * bump(0.84, 0.15)) * end
}

/// The amplifiers, none of them like any that was ever sold.
fn amplifier(pt: &Painter, d: Rect, a: AmpMode, body: Color32, trim: Color32, lw: f32) {
    let c = d.center();
    let m = d.width().min(d.height());
    let cabinet = |w: f32, h: f32| pt.rect_filled(around(c, w * m, h * m), CornerRadius::same(3), body);
    match a {
        AmpMode::Combo => {
            cabinet(0.66, 0.70);
            pt.circle_filled(c + vec2(0.0, 0.07 * m), 0.19 * m, trim);
        }
        // A suitcase, and in the middle of the cone the coil that is its
        // magnet.
        AmpMode::Prewar => {
            seg(pt, c + vec2(-0.13 * m, -0.47 * m), c + vec2(0.13 * m, -0.47 * m), 1.3 * lw, body);
            cabinet(0.84, 0.84);
            pt.circle_filled(c, 0.31 * m, trim);
            pt.circle_filled(c, 0.19 * m, body);
            pt.circle_filled(c, 0.09 * m, trim);
        }
        // Two cones, and a wave that runs through both.
        AmpMode::Lagoon => {
            cabinet(1.0, 0.78);
            for s in [-1.0, 1.0] {
                pt.circle_filled(c + vec2(0.24 * s * m, 0.10 * m), 0.17 * m, trim);
            }
            line(pt, curve(30, |u| c + vec2((0.84 * u - 0.42) * m, (-0.23 + 0.055 * (TAU * 2.5 * u).sin()) * m)), 0.8 * lw, trim);
        }
        // Two cones under a row of knobs.
        AmpMode::Stage => {
            cabinet(1.06, 0.94);
            for s in [-1.0, 1.0] {
                pt.circle_filled(c + vec2(0.25 * s * m, 0.13 * m), 0.21 * m, trim);
            }
            for i in 0..5 {
                pt.circle_filled(c + vec2((i as f32 - 2.0) * 0.19 * m, -0.32 * m), 0.035 * m + 0.4, trim);
            }
        }
        AmpMode::Line => {
            // A plug, and nothing after it.
            seg(pt, c + vec2(-0.42 * m, 0.0), c + vec2(0.0, 0.0), 1.6 * lw, body);
            pt.rect_filled(around(c + vec2(0.12 * m, 0.0), 0.30 * m, 0.26 * m), CornerRadius::same(2), body);
            seg(pt, c + vec2(0.27 * m, 0.0), c + vec2(0.45 * m, 0.0), 2.6 * lw, body);
        }
    }
}

const NOTES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];

pub fn note_name(m: u8) -> &'static str {
    NOTES[usize::from(m % 12)]
}

/// The open strings as a constellation, low to high, and a step either way.
fn tuning(ui: &mut Ui, ctx: &Ctx, k: Look, it: &Item, cell: Rect, accent: Color32, key: egui::Id) {
    let (id, name) = it.ids[0];
    let n = TUNINGS.len();
    let cur = enum_index(ctx, id, n);
    let all = ui.interact(cell, key, Sense::click_and_drag());
    drag_notches(ui, ctx, &all, id, n);
    if all.clicked() {
        set_enum(ctx, id, (cur + 1) % n, n);
    }
    let (d, cap) = split(k, cell);
    let step = (0.13 * cell.width()).clamp(20.0, 34.0);
    for (key2, x, by, dir) in [("back", cell.left(), n - 1, -1.0), ("on", cell.right() - step, 1, 1.0)] {
        let r = Rect::from_min_size(pos2(x, cell.top()), vec2(step, cell.height()));
        let resp = ui.interact(r, key.with(key2), Sense::click());
        if resp.clicked() {
            set_enum(ctx, id, (cur + by) % n, n);
        }
        chevron(ui.painter(), pos2(r.center().x, d.center().y), dir, 6.0 * k.s, k.line(), if resp.hovered() { k.g.red } else { k.g.ink });
    }
    let t = tint(k, accent, all.hovered(), false);
    let pt = ui.painter();
    let notes = TUNINGS[cur].notes();
    let letters = (14.0 * k.s).max(14.0);
    let sky = Rect::from_min_max(pos2(d.left() + step, d.top() + 5.0), pos2(d.right() - step, d.bottom() - letters - 3.0));
    let p: Vec<Pos2> = notes.iter().enumerate().map(|(i, m)| at(sky, (i as f32 + 0.5) / notes.len() as f32, 1.0 - (f32::from(*m) - 38.0) / (67.0 - 38.0))).collect();
    pt.add(Shape::line(p.clone(), Stroke::new(0.6 * k.line(), t.track)));
    for (i, (p, m)) in p.iter().zip(notes).enumerate() {
        star(pt, *p, (5.6 * k.s).max(5.0), 3, 0.7 * k.line(), t.ink, 0.5 * i as f32);
        pt.circle_filled(*p, (2.6 * k.s).max(2.4), t.fill);
        text(pt, k, pos2(p.x, d.bottom()), Align2::CENTER_BOTTOM, note_name(*m), k.name(13.0), k.g.ink, sky.width() / notes.len() as f32 + 6.0);
    }
    caption(pt, k, cap.shrink2(vec2(step, 0.0)), name, &ctx.format_param(id), t);
}
