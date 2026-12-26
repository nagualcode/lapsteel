//! The preset line in the header, and the list behind it.

use super::Ctx;
use super::paint::*;
use super::plan::GAP;
use crate::params::KauaitarParamsParamId as P;
use crate::presets::{self, Preset};
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Ui, pos2, vec2};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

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
        "steel" => P::Steel,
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
        "jack" => P::Jack,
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
        "far" => P::Far,
        "far_at" => P::FarAt,
        "room" => P::Room,
        "noise" => P::Noise,
        "output" => P::Output,
        "mpe" => P::Mpe,
        _ => return None,
    })
}

/// The factory presets as the host sees them (0..1), and which of them the
/// controls are set to. Comparing takes a while, so it is only done again
/// when a control has moved.
pub(crate) struct Shelf {
    values: Vec<Vec<(P, f32)>>,
    all: Vec<P>,
    seen: u64,
    pub cur: Option<usize>,
    /// The last one that was current.
    pub last: Option<usize>,
}

impl Shelf {
    pub fn new(infos: &[ParamInfo]) -> Self {
        let norm = |key: &str, plain: f64| {
            let id = key_id(key)?;
            let raw: u32 = id.into();
            infos.iter().find(|i| i.id == raw).map(|i| (id, i.range.normalize(plain) as f32))
        };
        let values: Vec<Vec<(P, f32)>> = presets::library().iter().map(|p| p.values.iter().filter_map(|(k, v)| norm(k, *v)).collect()).collect();
        let all = values.first().map(|v| v.iter().map(|(id, _)| *id).collect()).unwrap_or_default();
        Self { values, all, seen: 0, cur: None, last: None }
    }

    pub fn look(&mut self, ctx: &Ctx) {
        let sum = self.all.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, id| (h ^ u64::from(ctx.get_param(*id).to_bits())).wrapping_mul(0x0100_0000_01b3));
        if sum == self.seen {
            return;
        }
        self.seen = sum;
        self.cur = self.values.iter().position(|p| p.iter().all(|(id, v)| (ctx.get_param(*id) - v).abs() < 2e-3));
        self.last = self.cur.or(self.last);
    }

    fn load(&self, ctx: &Ctx, i: usize) {
        for (id, v) in &self.values[i] {
            ctx.automate(*id, f64::from(*v));
        }
        silence(ctx);
    }
}

/// Another guitar on the lap, or none: nothing rings on.
fn silence(ctx: &Ctx) {
    ctx.params().ui.preset_epoch.fetch_add(1, Ordering::Relaxed);
}

/// The shelf of this editor, up to date.
pub(crate) fn shelf(ui: &Ui, ctx: &Ctx) -> Arc<Mutex<Shelf>> {
    let id = egui::Id::new("kauaitar-shelf");
    let kept = ui.ctx().data(|d| d.get_temp::<Arc<Mutex<Shelf>>>(id));
    let shelf = kept.unwrap_or_else(|| {
        let s = Arc::new(Mutex::new(Shelf::new(&ctx.params().param_infos())));
        ui.ctx().data_mut(|d| d.insert_temp(id, s.clone()));
        s
    });
    if let Ok(mut s) = shelf.lock() {
        s.look(ctx);
    }
    shelf
}

pub(crate) fn open_id() -> egui::Id {
    egui::Id::new("kauaitar-presets-open")
}

pub(crate) fn header(ui: &mut Ui, ctx: &Ctx, k: Look, r: Rect, shelf: &mut Shelf) {
    let sh = &ctx.params().ui;
    let g = k.g;
    let cy = r.center().y;
    let h = r.height();
    // Right side first: what is left goes to the name and the presets.
    let mut right = r.right() - GAP - 4.0;
    {
        let font = k.strong(16.0);
        let lw = width_of(ui.painter(), "Panic", font.clone()) + 24.0;
        let b = Rect::from_center_size(pos2(right - 0.5 * lw, cy), vec2(lw, (h - 14.0).clamp(24.0, 32.0)));
        let resp = ui.interact(b.expand(4.0), ui.id().with("panic"), Sense::click());
        if resp.clicked() {
            silence(ctx);
        }
        let hot = resp.hovered() || resp.is_pointer_button_down_on();
        field(ui.painter(), b, 77, if hot { g.red } else { g.solid });
        text(ui.painter(), k, b.center(), Align2::CENTER_CENTER, "Panic", font, g.paper, lw);
        right = b.left() - 14.0;
    }
    if r.width() > 760.0 {
        let on = sh.sustain.load(Ordering::Relaxed) != 0;
        let t = text(ui.painter(), k, pos2(right, cy), Align2::RIGHT_CENTER, "Sustain", k.name(16.0), if on { g.ink } else { g.dim }, 120.0);
        let lamp = pos2(t.left() - 11.0, cy);
        ui.painter().circle_filled(lamp, 5.0, if on { g.red } else { g.deep });
        right = lamp.x - 18.0;
    }
    let mut left = r.left() + GAP + 4.0;
    let font = k.strong(28.0f32.min(0.62 * h / k.s));
    if right - left - width_of(ui.painter(), "Kauaitar", font.clone()) > 260.0 {
        let t = text(ui.painter(), k, pos2(left, cy), Align2::LEFT_CENTER, "Kauaitar", font, g.ink, 400.0);
        left = t.right() + 16.0;
    }

    // Presets: back, name, on.
    let lib = presets::library();
    let side = 34.0;
    let w = (right - left).min(420.0 + 2.0 * side);
    // Centred in the window when the neighbours allow it.
    let x0 = (r.center().x - 0.5 * w).clamp(left, (right - w).max(left));
    for (key, x, by, dir) in [("prev", x0, lib.len().max(1) - 1, -1.0), ("next", x0 + w - side, 1, 1.0)] {
        let b = Rect::from_min_size(pos2(x, r.top()), vec2(side, h));
        let resp = ui.interact(b, ui.id().with(key), Sense::click());
        if resp.clicked() && !lib.is_empty() {
            shelf.load(ctx, shelf.last.map_or(0, |c| (c + by) % lib.len()));
            shelf.look(ctx);
        }
        chevron(ui.painter(), b.center(), dir, 7.0, 2.6, if resp.hovered() { g.red } else { g.ink });
    }
    let line_box = Rect::from_min_max(pos2(x0 + side + 4.0, r.top()), pos2(x0 + w - side - 4.0, r.bottom()));
    let resp = ui.interact(line_box, ui.id().with("presets"), Sense::click());
    let open: bool = ui.ctx().data(|d| d.get_temp(open_id())).unwrap_or(false);
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), !open));
    }
    let pt = ui.painter();
    let (cat, title) = shelf.last.map_or(("", "—"), |i| (lib[i].category.as_str(), lib[i].name.as_str()));
    let title = if shelf.cur.is_none() && shelf.last.is_some() { format!("{title}, changed") } else { title.to_owned() };
    let mut x = line_box.left() + 2.0;
    if line_box.width() > 240.0 {
        x = text(pt, k, pos2(x, cy + 1.0), Align2::LEFT_CENTER, cat, k.name(16.0), g.dim, 0.35 * line_box.width()).right() + 12.0;
    }
    let col = if resp.hovered() || open { g.red } else { g.ink };
    text(pt, k, pos2(0.5 * (x + line_box.right() - 22.0), cy), Align2::CENTER_CENTER, &title, k.strong(20.0), if open { g.dim } else { g.ink }, line_box.right() - 24.0 - x);
    let c = pos2(line_box.right() - 9.0, cy);
    line(pt, vec![c + vec2(-6.0, -3.0), c + vec2(0.0, 3.4), c + vec2(6.0, -3.0)], 2.6, col);
    let y = r.bottom() - 6.0;
    line(pt, curve(50, |u| pos2(lerp(line_box.left(), line_box.right(), u), y + 1.2 * (31.0 * u).sin())), 1.4, col);
}

/// The preset list over everything below the header while it is open.
pub(crate) fn browser(ui: &mut Ui, ctx: &Ctx, k: Look, below: Rect, shelf: &mut Shelf) {
    #[cfg(test)]
    if super::tests::OPEN.load(Ordering::Relaxed) {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), true));
    }
    if !ui.ctx().data(|d| d.get_temp(open_id())).unwrap_or(false) {
        return;
    }
    let g = k.g;
    let lib: &[Preset] = presets::library();
    // Register the veil first: widgets added later win the click.
    let veil = ui.interact(below, ui.id().with("veil"), Sense::click_and_drag());
    let mut close = veil.clicked();
    ui.painter().rect_filled(below, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(g.ground.r(), g.ground.g(), g.ground.b(), 205));
    let mut cats: Vec<&str> = Vec::new();
    for p in lib {
        if !cats.contains(&p.category.as_str()) {
            cats.push(&p.category);
        }
    }
    let row = (27.0 * k.s).max(26.0);
    let head = (34.0 * k.s).max(30.0);
    let cols = ((below.width() - 48.0) / 170.0).floor().clamp(1.0, cats.len() as f32) as usize;
    // Each category goes to the shortest column so far.
    let mut tall = vec![0.0f32; cols];
    let mut place = Vec::new();
    for c in &cats {
        let i = (0..cols).min_by(|a, b| tall[*a].total_cmp(&tall[*b])).unwrap_or(0);
        place.push((i, tall[i]));
        tall[i] += head + row * lib.iter().filter(|p| p.category == *c).count() as f32 + 10.0;
    }
    let content = tall.iter().copied().fold(0.0, f32::max);
    // The comment of the preset under the pointer; two lines if it must.
    let tip_h = if below.width() < 900.0 { 52.0 } else { 38.0 };
    let cw = ((below.width() - 48.0) / cols as f32).min(230.0);
    let size = vec2(cw * cols as f32 + 36.0, (content + 26.0 + tip_h).min(below.height() - 14.0));
    let card = Rect::from_min_size(pos2(below.center().x - 0.5 * size.x, below.top() + 6.0), size);
    ui.interact(card, ui.id().with("card"), Sense::click_and_drag());
    field(ui.painter(), card, 5, g.wash);
    let area = Rect::from_min_max(card.min + vec2(18.0, 14.0), pos2(card.right() - 18.0, card.bottom() - tip_h));
    let tints = [g.yellow, g.red, g.blue, g.green, g.paper];
    let mut tip = shelf.cur.map_or("", |i| lib[i].comment.as_str());
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_clip_rect(area);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(area.width(), content), Sense::hover());
            for (ci, (cat, (col, y))) in cats.iter().zip(&place).enumerate() {
                let o = space.min + vec2(*col as f32 * cw, *y);
                let kk = Look { safe: area.expand(400.0), ..k };
                let c: Pos2 = o + vec2(11.0, 0.5 * head);
                star(ui.painter(), c, 8.0, 3, 2.4, g.ink, 0.5 * ci as f32);
                ui.painter().circle_filled(c, 3.6, tints[ci % tints.len()]);
                text(ui.painter(), kk, o + vec2(26.0, 0.5 * head), Align2::LEFT_CENTER, cat, k.strong(18.0), g.ink, cw - 30.0);
                for (r, (i, p)) in lib.iter().enumerate().filter(|(_, p)| p.category == *cat).enumerate() {
                    let b = Rect::from_min_size(o + vec2(0.0, head + r as f32 * row), vec2(cw - 8.0, row));
                    let resp = ui.interact(b, ui.id().with(("preset", i)), Sense::click());
                    let on = shelf.cur == Some(i);
                    if on {
                        ui.painter().circle_filled(pos2(b.left() + 11.0, b.center().y), 5.0, g.red);
                    }
                    let font = if on || resp.hovered() { k.strong(16.0) } else { k.name(16.0) };
                    text(ui.painter(), kk, pos2(b.left() + 26.0, b.center().y), Align2::LEFT_CENTER, &p.name, font, g.ink, b.width() - 28.0);
                    if resp.hovered() {
                        tip = &p.comment;
                    }
                    if resp.clicked() {
                        shelf.load(ctx, i);
                        shelf.look(ctx);
                        close = true;
                    }
                }
            }
        });
    });
    let mut job = egui::text::LayoutJob::simple(tip.to_owned(), k.name(15.0), g.dim, card.width() - 48.0);
    job.wrap.max_rows = if tip_h > 40.0 { 2 } else { 1 };
    job.wrap.overflow_character = Some('…');
    let pt = ui.painter();
    let galley = pt.layout_job(job);
    pt.galley(pos2(card.left() + 24.0, card.bottom() - 0.5 * (tip_h + galley.size().y) - 2.0), galley, g.dim);
    if close {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), false));
    }
}
