//! The editor. Flat colours, black lines and red balls: every control is a
//! small drawing of what it does, and the strings are a stretch of sea with
//! a canoe on it (see [`picture`]).
//!
//! - [`plan`]: what there is, and where it goes in a window of any size;
//! - [`paint`]: the three grounds, the lettering, the shapes;
//! - [`controls`]: the drawings one can take hold of;
//! - [`picture`]: the strings and the hands, and the pick and pickup below;
//! - [`library`]: the presets.
//!
//! No virtual keyboard: play it from yours.

pub mod controls;
pub mod library;
pub mod paint;
pub mod picture;
pub mod plan;

use crate::params::KauaitarParams;
use crate::params::KauaitarParamsParamId as P;
use egui::{Align2, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use paint::{GROUNDS, Look, load_hand, mix, text};
use plan::{GROUPS, plan};
use truce_core::editor::PluginContext;

pub const WINDOW_W: u32 = 1240;
pub const WINDOW_H: u32 = 700;
pub const MIN_W: u32 = if cfg!(target_os = "ios") { 320 } else { 480 };
pub const MIN_H: u32 = if cfg!(target_os = "ios") { 320 } else { 380 };
pub const MAX_W: u32 = 2800;
pub const MAX_H: u32 = 1900;

type Ctx = PluginContext<KauaitarParams>;

pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = GROUNDS[0].ground;
    v.window_fill = GROUNDS[0].ground;
    v
}

pub fn kauaitar_ui(ui: &mut Ui, ctx: &Ctx) {
    let win = ui.max_rect();
    let p = plan(win);
    let g = &GROUNDS[controls::enum_index(ctx, P::Build, 3)];
    let k = Look { safe: win, s: p.s, g, hand: load_hand(ui.ctx()) };
    ui.painter().rect_filled(win, CornerRadius::ZERO, g.ground);
    let moves = picture::picture(ui, ctx, k, p.art);
    picture::ruler(ui, ctx, k, p.ruler);

    let show = |ui: &mut Ui, placed: &plan::Placed| {
        for (it, cell) in placed.cells(p.title_h) {
            controls::control(ui, ctx, k, it, cell, g.accent[placed.g]);
        }
    };
    if let Some(tabs) = p.tabs {
        let id = egui::Id::new("kauaitar-tab");
        let mut cur: usize = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0);
        let w = tabs.width() / GROUPS.len() as f32;
        for (i, group) in GROUPS.iter().enumerate() {
            let r = Rect::from_min_size(pos2(tabs.left() + i as f32 * w, tabs.top()), vec2(w, tabs.height()));
            let resp = ui.interact(r, ui.id().with(("tab", i)), Sense::click());
            if resp.clicked() {
                cur = i;
                ui.ctx().data_mut(|d| d.insert_temp(id, i));
            }
            let on = i == cur;
            paint::field(ui.painter(), r.shrink2(vec2(3.0, 1.0)), 20 + i as u32, if on { g.wash } else { mix(g.ground, g.deep, 0.5) });
            text(ui.painter(), k, r.center(), Align2::CENTER_CENTER, group.title, if on { k.strong(18.0) } else { k.name(18.0) }, if on || resp.hovered() { g.ink } else { g.dim }, w - 8.0);
        }
        let placed = &p.groups[cur.min(GROUPS.len() - 1)];
        paint::field(ui.painter(), placed.r, 3, g.wash);
        show(ui, placed);
    } else {
        for placed in &p.groups {
            paint::field(ui.painter(), placed.r, 3 * placed.g as u32 + 1, g.wash);
            text(ui.painter(), k, placed.r.min + vec2(14.0 * k.s, 0.56 * p.title_h), Align2::LEFT_CENTER, GROUPS[placed.g].title, k.strong(21.0), g.ink, placed.r.width() - 20.0);
        }
        for placed in &p.groups {
            show(ui, placed);
        }
    }

    let shelf = library::shelf(ui, ctx);
    if let Ok(mut shelf) = shelf.lock() {
        library::header(ui, ctx, k, p.header, &mut shelf);
        library::browser(ui, ctx, k, Rect::from_min_max(pos2(win.left(), p.header.bottom()), win.max), &mut shelf);
    }
    // While something sounds, thirty frames a second. Otherwise only a look
    // now and then, in case the host has moved a control or a key is down.
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(if moves { 33 } else { 90 }));
}

#[cfg(test)]
pub(crate) mod tests;
