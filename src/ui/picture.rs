//! The picture: the strings, and what the hands do to them.
//!
//! The steel bar is the mast of a canoe. It sails along the strings, under a
//! row of stars that are the fret markers, towards an island that is the
//! body of the guitar: a round one for the pan, a cliff for the plank, a
//! long one with a lake for the koa. A string that sounds is a fish between
//! the bar and the bridge, as fat as the string moves; where two of them
//! overlap, or swim over the island, the colours change places. A pick is a
//! star that flares up.
//!
//! Nothing in it can be touched. Pick and pickup have a string of their own
//! below it, at the same scale: that is the [`ruler`].

use super::Ctx;
use super::controls::{Handle, asleep, enum_index, handles, metal, note_name};
use super::paint::*;
use crate::dsp::NS;
use crate::dsp::strings::TUNINGS;
use crate::params::KauaitarParamsParamId as P;
use crate::params::{STEELS, load_f32};
use egui::{Align2, Color32, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering;
use truce_core::editor::PluginContextReadF32;

/// Nut to bridge, mm.
const SCALE_MM: f32 = 571.0;
/// A string that moves less than this over the pickup (mm) is still.
pub const AUDIBLE: f32 = 0.004;

/// Share of the string's length left of a fret.
fn along(fret: f32) -> f32 {
    1.0 - 2f32.powf(-fret / 12.0)
}

/// Nut and bridge, for the picture and the ruler alike.
fn ends(r: Rect) -> (f32, f32) {
    (r.left() + (0.03 * r.width()).max(46.0), r.right() - (0.11 * r.width()).clamp(72.0, 150.0))
}

struct Scene {
    a: Rect,
    n: usize,
    nut: f32,
    bridge: f32,
    /// The highest and the lowest string.
    top: f32,
    bottom: f32,
    unit: f32,
}

impl Scene {
    fn new(a: Rect, n: usize) -> Self {
        let (nut, bridge) = ends(a);
        let h = a.height();
        Self { a, n, nut, bridge, top: a.top() + 0.30 * h, bottom: a.bottom() - 0.17 * h, unit: (h / 300.0).clamp(0.4, 2.2) }
    }
    fn x(&self, fret: f32) -> f32 {
        lerp(self.nut, self.bridge, along(fret))
    }
    /// String 0 is the lowest, and the nearest to the player.
    fn y(&self, s: f32) -> f32 {
        lerp(self.bottom, self.top, s / (self.n - 1) as f32)
    }
    fn mid(&self) -> f32 {
        0.5 * (self.top + self.bottom)
    }
    fn wide(&self) -> f32 {
        self.bottom - self.top
    }

    /// Half the height of the island at `x`.
    fn island(&self, build: usize, x: f32) -> f32 {
        let z = self.wide();
        match build {
            0 => {
                let r = 0.74 * z;
                let d = x - (self.bridge - 0.52 * r);
                (r * r - d * d).max(0.0).sqrt()
            }
            1 => {
                let (l, r) = (self.bridge - 1.15 * z, self.bridge + 0.34 * z);
                if x < l || x > r { 0.0 } else { z * lerp(0.60, 0.70, (x - l) / (r - l)) * ((x - l) / (0.10 * z)).min(1.0) }
            }
            _ => {
                let r = self.bridge + 0.42 * z;
                let bump = |c: f32, w: f32| (-((x - c) / w).powi(2)).exp();
                let half = 0.565 + 0.10 * bump(self.bridge - 2.0 * z, 0.42 * z) + 0.17 * bump(self.bridge - 0.42 * z, 0.66 * z);
                let end = (1.0 - ((x - (r - 0.55 * z)) / (0.55 * z)).max(0.0).powi(2)).max(0.0).sqrt();
                if x < self.nut || x > r { 0.0 } else { z * half * end }
            }
        }
    }

    fn shore(&self, build: usize) -> (f32, f32) {
        let z = self.wide();
        match build {
            0 => (self.bridge - 1.52 * 0.74 * z, self.bridge + 0.48 * 0.74 * z),
            1 => (self.bridge - 1.15 * z, self.bridge + 0.34 * z),
            _ => (self.nut, self.bridge + 0.42 * z),
        }
    }
}

/// What the picture remembers between frames.
#[derive(Clone, Copy)]
struct Memory {
    bar: f32,
    /// How the sail leans.
    lean: f32,
    level: [f32; NS],
    /// Seconds since each string was picked.
    pick: [f32; NS],
    /// Where the bar stops each string (fret).
    fret: [f32; NS],
}

/// The paints of eight fish, in open water and over the island.
fn schools(k: Look, build: usize) -> ([Color32; 4], [Color32; 4]) {
    let g = k.g;
    match build {
        0 => ([g.red, g.paper, g.green, g.blue], [g.solid, g.red, g.paper, g.solid]),
        1 => ([g.red, g.paper, g.green, g.blue], [g.yellow, g.red, g.paper, g.ground]),
        _ => ([g.red, g.blue, g.green, g.paper], [g.blue, g.paper, g.red, g.green]),
    }
}

/// Draws the picture; returns whether anything in it moves.
pub fn picture(ui: &mut Ui, ctx: &Ctx, k: Look, a: Rect) -> bool {
    let sh = &ctx.params().ui;
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1);
    let now = ui.input(|i| i.time) as f32;
    let build = enum_index(ctx, P::Build, 3);
    let tun = TUNINGS[enum_index(ctx, P::Tuning, TUNINGS.len())];
    let n = tun.notes().len();
    let g = k.g;

    // The state of the strings.
    let held = sh.held.load(Ordering::Relaxed);
    let level: [f32; NS] = std::array::from_fn(|s| load_f32(&sh.level[s]));
    let mem_id = ui.id().with("picture");
    let old = ui.ctx().data(|d| d.get_temp::<Memory>(mem_id));
    let first = old.is_none();
    let mut mem = old.unwrap_or(Memory {
        bar: 5.0,
        lean: 0.0,
        level,
        // An editor opened in the middle of a chord shows its last picks.
        pick: std::array::from_fn(|s| if level[s] > 0.02 { 0.07 + 0.012 * s as f32 } else { 9.0 }),
        fret: [5.0; NS],
    });
    let sounding = |s: usize| held >> s & 1 == 1 || level[s] > AUDIBLE;
    let (mut sum, mut weight) = (0.0, 0.0);
    for s in 0..n {
        // A string nobody plays follows its nearest neighbour that is.
        let src = (0..n).filter(|&q| sounding(q)).min_by_key(|&q| q.abs_diff(s) * 2 + usize::from(q > s));
        let want = src.map_or(mem.fret[s], |q| load_f32(&sh.fret[q]).clamp(0.0, 40.0));
        let jump = (want - mem.fret[s]).abs() > 1.5 && src == Some(s) && mem.level[s] < AUDIBLE;
        mem.fret[s] = if first || jump { want } else { mem.fret[s] + (want - mem.fret[s]) * (dt * 26.0).min(1.0) };
        if level[s] > 1.5 * mem.level[s] + 0.01 {
            mem.pick[s] = 0.0;
        }
        mem.pick[s] += dt;
        mem.level[s] = level[s];
        let w = if sounding(s) { 1.0 } else { 0.05 };
        sum += w * mem.fret[s];
        weight += w;
    }
    let mean = sum / f32::max(weight, 1e-3);
    let before = mem.bar;
    mem.bar = if first { mean } else { mem.bar + (mean - mem.bar) * (dt * 14.0).min(1.0) };
    let speed = (mem.bar - before) / dt;
    mem.lean += ((0.012 * speed).clamp(-0.32, 0.32) - mem.lean) * (dt * 8.0).min(1.0);
    ui.ctx().data_mut(|d| d.insert_temp(mem_id, mem));
    let moves = (0..n).any(sounding) || speed.abs() > 0.01 || mem.lean.abs() > 0.004 || mem.pick[..n].iter().any(|t| *t < 0.6);
    if a.height() < 40.0 {
        return moves;
    }

    let z = Scene::new(a, n);
    let pt = ui.painter().with_clip_rect(a);
    let u = z.unit;
    let lw = (2.0 * u).clamp(1.4, 3.4);
    // The bar rolls: a couple of millimetres either way, doubled.
    let roll = load_f32(&sh.roll) * 2.0 / SCALE_MM * (z.bridge - z.nut);
    let stop = |s: usize| z.x(mem.fret[s]) + roll;

    // The neck, a shade off the ground, and the island.
    let (l, r) = z.shore(build);
    let half = 0.565 * z.wide();
    ribbon(&pt, &[pos2(z.nut, z.mid() - half), pos2(l + 0.3 * z.wide(), z.mid() - half)], &[pos2(z.nut, z.mid() + half), pos2(l + 0.3 * z.wide(), z.mid() + half)], g.wash);
    let r = r.min(a.right() + 40.0);
    let coast = |s: f32| curve(90, |t| {
        let x = lerp(l, r, 0.5 - 0.5 * (PI * t).cos());
        pos2(x, z.mid() + s * z.island(build, x))
    });
    ribbon(&pt, &coast(-1.0), &coast(1.0), g.body);
    if build == 2 {
        pt.circle_filled(pos2(z.bridge - 1.42 * z.wide(), z.mid()), 0.24 * z.wide(), g.solid);
    }

    stars(&pt, k, &z, mem.bar, false);

    // Fish.
    let (sea, land) = schools(k, build);
    let room = z.wide() / (n - 1) as f32;
    const N: usize = 64;
    let mut fat: [f32; NS] = std::array::from_fn(|s| if s < n { (level[s].powf(0.55) * 50.0 * u).min(1.9 * room) } else { 0.0 });
    // Neighbours make room for each other: they overlap, but none vanishes.
    for s in 0..n - 1 {
        let tight = 1.75 * room / (fat[s] + fat[s + 1]).max(1.75 * room);
        fat[s] *= tight;
        fat[s + 1] *= tight;
    }
    // Back and belly of fish `s` at `x`: head at the bar, tail at the bridge.
    let body = |s: usize, x: f32| -> (f32, f32) {
        let x0 = stop(s);
        let t = ((x - x0) / (z.bridge - x0)).clamp(0.0, 1.0);
        let half = fat[s] * (PI * t.powf([0.44, 0.62, 0.50, 0.72][s % 4])).sin().max(0.0).powf(1.15);
        let breath = |side: f32| 1.0 + 0.10 * (now * (5.0 + 0.7 * s as f32) + 5.0 * t + side).sin();
        let y = z.y(s as f32);
        (y - half * breath(0.0), y + half * breath(1.7))
    };
    // More slices at the head, where the outlines bend most, and where the
    // shore rises steeply.
    let slices = |x0: f32| (0..=N).map(move |i| lerp(x0, z.bridge, (i as f32 / N as f32).powi(2)));
    let paint = |edges: Vec<(Pos2, Pos2)>, col: Color32| {
        let (top, bottom): (Vec<Pos2>, Vec<Pos2>) = edges.into_iter().unzip();
        ribbon(&pt, &top, &bottom, col);
    };
    for s in (0..n).rev().filter(|&s| fat[s] > 1.0) {
        let edge = |x: f32| {
            let (back, belly) = body(s, x);
            (pos2(x, back), pos2(x, belly))
        };
        paint(slices(stop(s)).map(edge).collect(), sea[s % 4]);
        // Over land the colours change places.
        let ashore = slices(stop(s).max(l)).filter_map(|x| {
            let h = z.island(build, x);
            let (back, belly) = body(s, x);
            let (t, b) = (back.max(z.mid() - h), belly.min(z.mid() + h));
            (h > 0.0 && b >= t).then(|| (pos2(x, t), pos2(x, b)))
        });
        paint(ashore.collect(), land[s % 4]);
    }
    for s in (0..n - 1).filter(|&s| fat[s] > 1.0 && fat[s + 1] > 1.0) {
        // Where two swim into each other.
        let both = slices(stop(s).max(stop(s + 1))).filter_map(|x| {
            let (t, b) = (body(s, x).0, body(s + 1, x).1);
            (b > t).then(|| (pos2(x, t), pos2(x, b)))
        });
        paint(both.collect(), if build == 0 { g.yellow } else { g.solid });
    }

    // The strings, over the fish.
    for s in 0..n {
        let y = z.y(s as f32);
        let w = lerp(1.35, 0.6, s as f32 / (n - 1) as f32) * lw;
        let x = stop(s);
        pt.line_segment([pos2(z.nut, y), pos2(x, y)], Stroke::new(0.75 * w, mix(g.wash, g.ink, 0.45)));
        pt.line_segment([pos2(x, y), pos2(z.bridge + 0.16 * z.wide(), y)], Stroke::new(w, if fat[s] > 1.0 || build != 0 { g.ink } else { g.solid }));
        pt.circle_filled(pos2(z.bridge + 0.16 * z.wide(), y), 1.9 * w, if build == 0 { g.solid } else { g.ink });
        // An eye, if the fish is big enough to have one.
        if fat[s] > 0.42 * room && fat[s] > 7.0 {
            let long = z.bridge - x;
            let r = (0.42 * fat[s]).min(0.36 * room);
            let c = pos2(x + (0.17 * long).max(2.2 * r + 10.0 * u), y);
            let skin = if (c.y - z.mid()).abs() < z.island(build, c.x) { land[s % 4] } else { sea[s % 4] };
            pt.circle_filled(c, r, if skin == g.paper { g.yellow } else { g.paper });
            pt.circle_filled(c - vec2(0.28 * r, 0.0), 0.52 * r, g.solid);
        }
        if a.height() > 120.0 {
            let m = tun.notes()[s];
            let on = held >> s & 1 == 1;
            text(&pt, k, pos2(z.nut - 11.0 * u.clamp(0.8, 1.2), y), Align2::RIGHT_CENTER, &format!("{}{}", note_name(m), m / 12 - 1), if on { k.strong(14.0) } else { k.name(14.0) }, if on { g.ink } else { g.dim }, z.nut - a.left() - 10.0);
        }
    }
    let post = |x: f32, col: Color32| {
        let e = 0.07 * z.wide();
        line(&pt, vec![pos2(x, z.top - e), pos2(x, z.bottom + e)], 3.0 * lw, col);
        for y in [z.top - e, z.bottom + e] {
            pt.circle_filled(pos2(x, y), 2.6 * lw, col);
        }
    };
    post(z.nut, g.ink);
    post(z.bridge, g.solid);

    // Picks.
    let at = z.bridge - (20.0 + 260.0 * ctx.get_param(P::PickAt)) / SCALE_MM * (z.bridge - z.nut);
    for s in 0..n {
        let t = mem.pick[s] / 0.45;
        if t < 1.0 {
            let (c, r, turn) = (pos2(at, z.y(s as f32)), (0.35 + 0.85 * t.sqrt()) * room.min(26.0 * u), 0.3 + 0.4 * s as f32);
            let w = 1.7 * lw * (1.0 - t);
            star(&pt, c, r + w, 4, 2.2 * w, g.paper, turn);
            star(&pt, c, r, 4, w, g.red, turn);
        }
    }

    let skin = metal(k, STEELS[enum_index(ctx, P::Steel, STEELS.len())]);
    canoe(&pt, k, &z, (0..n).map(|s| pos2(stop(s), z.y(s as f32))).collect(), mem.lean, held, skin);
    stars(&pt, k, &z, mem.bar, true);
    moves
}

/// The fret markers. The one the bar is at burns on its sail.
const MARKS: [f32; 10] = [3.0, 5.0, 7.0, 9.0, 12.0, 15.0, 17.0, 19.0, 21.0, 24.0];

fn stars(pt: &Painter, k: Look, z: &Scene, bar: f32, lit: bool) {
    let y = z.a.top() + 0.105 * z.a.height();
    for (i, &f) in MARKS.iter().enumerate() {
        let near = (1.0 - (bar - f).abs() / 0.7).clamp(0.0, 1.0);
        if lit != (near > 0.0) {
            continue;
        }
        // Never into the next one.
        let gap = z.x(MARKS.get(i + 1).copied().unwrap_or(27.0)) - z.x(f);
        let twin = f == 12.0 || f == 24.0;
        let r = (8.5 * z.unit.max(0.7)).min(if twin { 0.24 } else { 0.42 } * gap);
        for d in if twin { &[-1.25f32, 1.25][..] } else { &[0.0][..] } {
            let r = if lit { (r * (1.0 + 0.35 * near)).min(0.055 * z.a.height()) } else { r };
            let c = pos2(z.x(f) + d * r, y + 7.0 * z.unit * (2.1 * i as f32).sin());
            if lit {
                star(pt, c, 1.12 * r, 3, 0.55 * r, k.g.solid, 0.35 * i as f32);
            }
            star(pt, c, r, 3, r * lerp(0.23, 0.26, near), if lit { mix(k.g.paper, k.g.yellow, near) } else { k.g.ink }, 0.35 * i as f32);
        }
    }
}

/// The bar, from the lowest string up, with a hull below it and a sail on
/// top. When the keys ask for what no straight bar can do, the mast bends.
fn canoe(pt: &Painter, k: Look, z: &Scene, stops: Vec<Pos2>, lean: f32, held: u32, (skin, glint): (Color32, Color32)) {
    let g = k.g;
    let u = z.unit;
    let h = z.a.height();
    let (low, high) = (stops[0], stops[stops.len() - 1]);
    let hull = low + vec2(0.0, 0.085 * h);
    let foot = high - vec2(0.0, 0.035 * h);

    // Sail: a crab's claw, two spars and the wind between them.
    let tall = (foot.y - z.a.top() - 3.0).min(0.27 * h);
    let turn = |p: (f32, f32)| {
        let (s, c) = lean.sin_cos();
        foot + vec2(p.0 * c - p.1 * s, p.0 * s + p.1 * c) * tall
    };
    let spar = |s: f32| curve(16, move |t| turn_pt(s, t)).into_iter().map(|p| turn((p.x, p.y))).collect::<Vec<_>>();
    let (left, right) = (spar(-1.0), spar(1.0));
    let mut rim = left.clone();
    let (a, b) = (left[left.len() - 1], right[right.len() - 1]);
    let dip = turn((0.0, -0.66));
    rim.extend(curve(10, |t| {
        let (p, q) = (a + (dip - a) * t, dip + (b - dip) * t);
        p + (q - p) * t
    }));
    rim.extend(right.iter().rev().copied());
    blob(pt, turn((0.0, -0.42)), rim, g.red);
    line(pt, left, 2.2 * u.max(0.7), g.ink);
    line(pt, right, 2.2 * u.max(0.7), g.ink);

    // Hull and outrigger.
    let long = 0.21 * h;
    let up = curve(24, |t| hull + vec2((2.0 * t - 1.0) * long, -0.070 * h * (2.0 * t - 1.0).powi(2)));
    let down = curve(24, |t| hull + vec2((2.0 * t - 1.0) * long, 0.052 * h * (1.0 - (2.0 * t - 1.0).powi(4)) - 0.070 * h * (2.0 * t - 1.0).powi(2)));
    ribbon(pt, &up, &down, g.solid);
    line(pt, vec![hull + vec2(-0.52 * long, 0.070 * h), hull + vec2(0.60 * long, 0.070 * h)], 2.0 * u.max(0.7), g.ink);

    // The mast: steel, brass or glass, with a glint along it.
    let mut mast = vec![hull];
    mast.extend(stops.iter().copied());
    mast.push(foot);
    let w = (11.0 * u).clamp(5.0, 24.0);
    pt.add(egui::Shape::line(mast.clone(), Stroke::new(w + 2.4 * u.max(0.7), g.ink)));
    line(pt, mast.clone(), w, skin);
    pt.add(egui::Shape::line(stops.iter().map(|p| *p - vec2(0.18 * w, 0.0)).collect(), Stroke::new(0.14 * w, glint)));
    for (s, p) in stops.iter().enumerate() {
        if held >> s & 1 == 1 {
            pt.circle_filled(*p, 0.42 * w, if skin == g.solid { g.paper } else { g.red });
        }
    }
}

/// A spar of the sail, from the foot to the tip, for a sail of height one.
fn turn_pt(side: f32, t: f32) -> Pos2 {
    pos2(side * (0.20 * (PI * t).sin() + 0.52 * t.powf(1.5)), -t)
}

/// The pick and the pickup on the string of the [`ruler`].
pub fn beads(r: Rect) -> [Handle; 2] {
    let (nut, bridge) = ends(r);
    let mm = |v: f32| bridge - v / SCALE_MM * (bridge - nut);
    let y = r.top() + 0.46 * r.height();
    [(P::PickAt, 280.0), (P::PickupAt, 160.0)].map(|(id, far)| Handle { x: Some((id, mm(20.0), mm(far))), y: None, rest: pos2(0.0, y) })
}

/// One string by itself with the two places along it that matter: where the
/// pick lands, and where the pickup listens. Same scale as the picture.
pub fn ruler(ui: &mut Ui, ctx: &Ctx, k: Look, r: Rect) {
    let g = k.g;
    let (nut, bridge) = ends(r);
    let mm = |v: f32| bridge - v / SCALE_MM * (bridge - nut);
    let hs = beads(r);
    let y = hs[0].rest.y;
    let end = mm(280.0);
    let area = Rect::from_min_max(pos2((end - 90.0).max(r.left()), r.top()), pos2(r.right(), r.bottom()));
    let hot = handles(ui, ctx, area, ui.id().with("ruler"), &hs);
    let off = asleep(ctx, P::PickupAt);
    let pt = ui.painter();
    let lw = k.line();
    // The rest of the string is under water.
    let calm = |x: f32| ((end - x) / 40.0).clamp(0.0, 1.0);
    line(pt, curve(320, |t| {
        let x = lerp(nut, bridge, t);
        pos2(x, y + 2.6 * k.s * calm(x) * (TAU * x / (26.0 * k.s)).sin())
    }), 0.8 * lw, g.ink);
    pt.circle_filled(pos2(bridge, y), 2.0 * lw, g.ink);
    for i in 1..=5 {
        let x = mm(50.0 * i as f32);
        pt.line_segment([pos2(x, y - 3.0 * k.s), pos2(x, y + 3.0 * k.s)], Stroke::new(0.5 * lw, g.ink));
    }
    let (pick, pickup) = (hs[0].pos(ctx), hs[1].pos(ctx));
    // The pickup: a horseshoe magnet around the string.
    let m = (8.5 * k.s) * if hot == Some(1) && !off { 1.2 } else { 1.0 };
    let col = if off { g.faint } else { g.red };
    let mut shoe = vec![pickup + vec2(-0.8 * m, 1.05 * m)];
    shoe.extend(curve(14, |t| pickup + vec2(-(PI * t).cos() * 0.8 * m, -0.1 * m - (PI * t).sin() * 0.95 * m)));
    shoe.push(pickup + vec2(0.8 * m, 1.05 * m));
    line(pt, shoe, 1.7 * lw, col);
    // The pick.
    let m = (9.5 * k.s) * if hot == Some(0) { 1.2 } else { 1.0 };
    star(pt, pick, m, 4, 1.2 * lw, g.red, 0.39);
    pt.circle_filled(pick, 0.42 * m, g.red);
    // Each name on its own side, so that they never meet.
    let left = pick.x <= pickup.x;
    let label = |id: P, name: &str, p: Pos2, left: bool, dim: bool| {
        let s = format!("{name} {}", ctx.format_param(id));
        let off = 15.0 * k.s;
        let (at, align, room) = if left { (p.x - off, Align2::RIGHT_BOTTOM, p.x - off - r.left()) } else { (p.x + off, Align2::LEFT_BOTTOM, r.right() - p.x - off) };
        let room = room - 4.0;
        text(pt, k, pos2(at, r.bottom() - 1.0), align, &s, fit(pt, &s, k.name(14.0), room), if dim { g.faint } else { g.ink }, room);
    };
    label(P::PickAt, "Pick", pick, left, false);
    label(P::PickupAt, "Pickup", pickup, !left, off);
}
