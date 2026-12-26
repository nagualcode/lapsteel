//! The editor as a hand meets it: pointer events in, parameters out.

use super::controls::{grounds, split};
use super::library::{open_id, shelf};
use super::plan::{Kind, MIN_CELL};
use super::*;
use crate::presets;
use egui::Pos2;
use std::sync::atomic::Ordering;
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

/// Opens the preset list in the pictures.
pub(crate) static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const SIZE: (f32, f32) = (WINDOW_W as f32, WINDOW_H as f32);

fn window((w, h): (f32, f32)) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w, h))
}

/// Whatever the window, the plan stays inside it, nothing overlaps, and
/// controls keep a size a finger can use.
#[test]
fn the_plan_fits_every_window() {
    for (w, h) in [SIZE, (480.0, 380.0), (600.0, 1000.0), (900.0, 900.0), (1400.0, 420.0), (820.0, 1180.0), (1180.0, 820.0), (375.0, 812.0), (812.0, 375.0), (375.0, 667.0), (667.0, 375.0), (320.0, 1180.0), (320.0, 320.0), (1920.0, 1080.0), (2800.0, 1900.0)] {
        let win = window((w, h));
        let p = plan(win);
        let inside = win.expand(0.5);
        for (name, r) in [("header", p.header), ("picture", p.art), ("ruler", p.ruler)] {
            assert!(inside.contains_rect(r), "{w}x{h} {name}: {r:?}");
        }
        assert!(p.header.bottom() <= p.art.top() + 0.5 && p.art.bottom() <= p.ruler.top() + 0.5, "{w}x{h}");
        for placed in &p.groups {
            assert!(inside.contains_rect(placed.r), "{w}x{h} group {}: {:?}", placed.g, placed.r);
            assert!(p.ruler.bottom() <= placed.r.top() + 0.5, "{w}x{h} ruler over group {}", placed.g);
            let cells = &placed.cells;
            for (i, (it, r)) in cells.iter().enumerate() {
                assert!(placed.r.expand(0.5).contains_rect(*r), "{w}x{h} {:?} leaves its field", it.kind);
                assert!(r.width() / it.ids.len() as f32 >= MIN_CELL - 0.5 && r.height() >= 44.0, "{w}x{h} {:?}: {:.0} x {:.0}", it.kind, r.width(), r.height());
                assert!(cells[..i].iter().all(|(_, q)| !q.shrink(0.5).intersects(*r)), "{w}x{h} {:?} over another", it.kind);
            }
        }
        if p.tabs.is_none() {
            for i in 0..p.groups.len() {
                for j in 0..i {
                    assert!(!p.groups[i].r.shrink(1.0).intersects(p.groups[j].r), "{w}x{h}");
                }
            }
        }
        if w >= 480.0 && h >= 380.0 {
            assert!(p.art.height() >= 72.0, "{w}x{h} picture {:.0} high", p.art.height());
        }
    }
}

/// An editor context that writes into `params`, as a host would.
fn live(params: &Arc<KauaitarParams>) -> Ctx {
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
    let _ = egui.run_ui(input, |ui| {
        kauaitar_ui(ui, ctx);
    });
}

fn click(egui: &egui::Context, ctx: &Ctx, size: (f32, f32), at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() };
    frame(egui, ctx, size, vec![egui::Event::PointerMoved(at)]);
    frame(egui, ctx, size, vec![button(true)]);
    frame(egui, ctx, size, vec![button(false)]);
    frame(egui, ctx, size, vec![]);
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() }
}

/// Press at `from`, move by `by` in steps, let go.
fn drag(egui: &egui::Context, ctx: &Ctx, size: (f32, f32), from: Pos2, by: egui::Vec2) {
    frame(egui, ctx, size, vec![egui::Event::PointerMoved(from)]);
    frame(egui, ctx, size, vec![button(from, true)]);
    for i in 1..=8 {
        frame(egui, ctx, size, vec![egui::Event::PointerMoved(from + by * (i as f32 / 8.0))]);
    }
    frame(egui, ctx, size, vec![button(from + by, false)]);
    frame(egui, ctx, size, vec![]);
}

/// Where the control of `id` is in a window, and its item.
fn find(size: (f32, f32), id: P) -> (&'static plan::Item, Rect, Look) {
    let win = window(size);
    let p = plan(win);
    let k = Look { safe: win, s: p.s, g: &GROUNDS[0], hand: true };
    let want: u32 = id.into();
    let &(it, r) = p.groups.iter().flat_map(|g| &g.cells).find(|(it, _)| it.ids.iter().any(|(i, _)| u32::from(*i) == want)).expect("a control for every parameter");
    (it, r, k)
}

fn editor() -> (Arc<KauaitarParams>, Ctx, egui::Context) {
    let params = Arc::new(KauaitarParams::new());
    let ctx = live(&params);
    let egui = egui::Context::default();
    frame(&egui, &ctx, SIZE, vec![]);
    frame(&egui, &ctx, SIZE, vec![]);
    (params, ctx, egui)
}

/// The preset the controls are set to.
fn current(egui: &egui::Context, ctx: &Ctx) -> Option<usize> {
    let mut cur = None;
    let _ = egui.run_ui(egui::RawInput::default(), |ui| cur = shelf(ui, ctx).lock().unwrap().cur);
    cur
}

/// The preset list opens, loads what is touched, silences the strings
/// and closes; the veil closes it without loading anything.
#[test]
fn the_preset_list_answers() {
    let (params, ctx, egui) = editor();
    let open = |e: &egui::Context| e.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false);
    // The name in the middle of the header.
    let name = pos2(0.5 * SIZE.0, 20.0);
    click(&egui, &ctx, SIZE, name);
    assert!(open(&egui), "the list did not open");
    let epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
    let before = current(&egui, &ctx);
    // Down the list until a line answers: not every spot is one.
    let mut y = 90.0;
    while open(&egui) {
        assert!(y < 400.0, "nothing in the list answers");
        click(&egui, &ctx, SIZE, pos2(0.5 * SIZE.0, y));
        y += 9.0;
    }
    assert_eq!(params.ui.preset_epoch.load(Ordering::Relaxed), epoch + 1, "strings not silenced");
    let cur = current(&egui, &ctx).expect("a preset is loaded");
    assert_ne!(Some(cur), before);
    // Next, with the arrow at the right of the name.
    let mut x = 0.5 * SIZE.0 + 150.0;
    while current(&egui, &ctx) == Some(cur) {
        assert!(x < SIZE.0 - 90.0, "no arrow answers");
        click(&egui, &ctx, SIZE, pos2(x, 20.0));
        if open(&egui) {
            click(&egui, &ctx, SIZE, pos2(x, 20.0));
        }
        x += 8.0;
    }
    assert_eq!(current(&egui, &ctx), Some((cur + 1) % presets::library().len()));
    // Open again and touch the veil at the edge.
    click(&egui, &ctx, SIZE, name);
    assert!(open(&egui));
    click(&egui, &ctx, SIZE, pos2(6.0, SIZE.1 - 6.0));
    assert!(!open(&egui));
    assert_eq!(current(&egui, &ctx), Some((cur + 1) % presets::library().len()), "the veil changed the preset");
}

/// Every name can be dragged like a knob, up for more; a double click
/// restores the factory setting. Switches and choices answer a click.
#[test]
fn every_control_answers() {
    for g in &GROUPS {
        for it in g.items {
            for (i, &(id, name)) in it.ids.iter().enumerate() {
                let (params, ctx, egui) = editor();
                let (_, cell, k) = find(SIZE, id);
                let factory = ctx.get_param(id);
                let (d, cap) = split(k, cell);
                match it.kind {
                    Kind::Overlap | Kind::Eye | Kind::Star | Kind::Spark | Kind::Jacks | Kind::Steel => {
                        click(&egui, &ctx, SIZE, cell.center());
                        assert_ne!(ctx.get_param(id), factory, "{name} does not switch");
                    }
                    Kind::Guitars | Kind::Amps => {
                        // What stands where, left to right.
                        let order: &[usize] = if it.kind == Kind::Guitars { &[0, 1, 2] } else { &[0, 3, 4, 1, 2] };
                        let n = order.len();
                        for (at, value) in order.iter().enumerate().rev() {
                            let u = (at as f32 + 0.5) / n as f32;
                            click(&egui, &ctx, SIZE, pos2(cell.left() + u * cell.width(), cell.center().y));
                            assert_eq!(ctx.get_param(id), *value as f32 / (n - 1) as f32, "{name} {value}");
                        }
                    }
                    Kind::Tuning => {
                        click(&egui, &ctx, SIZE, pos2(cell.right() - 8.0, cell.center().y));
                        let one = ctx.get_param(id);
                        assert!(one > factory, "the arrow of {name}");
                        click(&egui, &ctx, SIZE, pos2(cell.left() + 8.0, cell.center().y));
                        assert_eq!(ctx.get_param(id), factory, "the arrow back of {name}");
                        drag(&egui, &ctx, SIZE, d.center(), vec2(0.0, 60.0));
                        assert!(ctx.get_param(id) > one, "dragging {name}");
                    }
                    _ => {
                        params.set_normalized(id.into(), 0.4);
                        let w = cap.width() / it.ids.len() as f32;
                        let at = pos2(cap.left() + (i as f32 + 0.5) * w, cap.center().y);
                        drag(&egui, &ctx, SIZE, at, vec2(0.0, -50.0));
                        let up = ctx.get_param(id);
                        assert!((up - 0.65).abs() < 0.03, "{name}: 0.4 dragged up by 50 is {up}");
                        for _ in 0..2 {
                            frame(&egui, &ctx, SIZE, vec![egui::Event::PointerMoved(at)]);
                            frame(&egui, &ctx, SIZE, vec![button(at, true)]);
                            frame(&egui, &ctx, SIZE, vec![button(at, false)]);
                        }
                        assert!((ctx.get_param(id) - factory).abs() < 1e-3, "{name} was not restored");
                    }
                }
            }
        }
    }
}

/// Where several parameters share a drawing, each red ball follows the
/// pointer exactly, and sets what it is on.
#[test]
fn handles_follow_the_pointer() {
    for (kind, id) in [(Kind::Slide, P::Glide), (Kind::Ripple, P::Vibrato), (Kind::Islands, P::Middle), (Kind::Wave, P::Tremolo), (Kind::Stone, P::Echo), (Kind::Palm, P::Far)] {
        let (it, cell, k) = find(SIZE, id);
        assert_eq!(it.kind, kind);
        let hs = grounds(kind, k, split(k, cell).0);
        assert_eq!(hs.iter().map(|h| h.ids().count()).sum::<usize>(), it.ids.len(), "{kind:?}: one handle per parameter");
        for h in &hs {
            let (params, ctx, egui) = editor();
            for id in h.ids() {
                params.set_normalized(id.into(), 0.4);
            }
            let from = h.pos(&ctx);
            // A little further along each range that it has.
            let by = |v: Option<(P, f32, f32)>| v.map_or(0.0, |(_, a, b)| 0.3 * (b - a));
            let by = vec2(by(h.x), by(h.y));
            drag(&egui, &ctx, SIZE, from, by);
            let to = h.pos(&ctx);
            assert!(to.distance(from + by) < 1.5, "{kind:?}: dragged to {:?}, went to {to:?}", from + by);
            for id in h.ids() {
                assert!((ctx.get_param(id) - 0.7).abs() < 0.03, "{kind:?}: {}", ctx.get_param(id));
            }
        }
    }
}

/// Pick and pickup move along the string under the picture.
#[test]
fn pick_and_pickup_slide_along_their_string() {
    let (_, ctx, egui) = editor();
    let ruler = plan(window(SIZE)).ruler;
    let hs = picture::beads(ruler);
    for (h, id) in hs.iter().zip([P::PickAt, P::PickupAt]) {
        let (from, before) = (h.pos(&ctx), ctx.get_param(id));
        drag(&egui, &ctx, SIZE, from, vec2(-30.0, 0.0));
        assert!((h.pos(&ctx).x - (from.x - 30.0)).abs() < 1.5);
        assert!(ctx.get_param(id) > before, "further from the bridge");
    }
}

/// The tabs of a small window change the group.
#[test]
fn tabs_answer() {
    let params = Arc::new(KauaitarParams::new());
    let ctx = live(&params);
    let egui = egui::Context::default();
    let size = (480.0, 380.0);
    frame(&egui, &ctx, size, vec![]);
    let p = plan(window(size));
    let tabs = p.tabs.expect("tabs in a small window");
    click(&egui, &ctx, size, pos2(tabs.left() + 0.7 * tabs.width(), tabs.center().y));
    // The amplifier is up: drag its volume.
    let before = ctx.get_param(P::Volume);
    let (_, cell, _) = find(size, P::Volume);
    drag(&egui, &ctx, size, cell.center(), vec2(0.0, -40.0));
    let after = ctx.get_param(P::Volume);
    assert!(after > before + 0.1, "volume {before} -> {after}");
}

/// A preset sets every parameter there is, by a name the editor knows and
/// the renderer too, to a value within its range.
#[test]
fn presets_know_every_parameter() {
    let infos = KauaitarParams::new().param_infos();
    for p in presets::library() {
        let mut ids: Vec<u32> = Vec::new();
        for (key, v) in &p.values {
            let id: u32 = library::key_id(key).unwrap_or_else(|| panic!("{}: {key}", p.name)).into();
            let range = &infos.iter().find(|i| i.id == id).expect("a parameter").range;
            let back = range.denormalize(range.normalize(*v));
            assert!((back - v).abs() < 1e-3 * v.abs().max(1.0), "{}: {key} = {v} becomes {back}", p.name);
            assert!(crate::params::set_named(&mut Default::default(), key, *v), "{key}");
            ids.push(id);
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), infos.len(), "{}", p.name);
    }
}

/// Every parameter has a place in the editor, and only one.
#[test]
fn every_parameter_has_a_control() {
    let mut ids: Vec<u32> = GROUPS.iter().flat_map(|g| g.items).flat_map(|i| i.ids).map(|(p, _)| (*p).into()).collect();
    ids.extend([P::PickAt, P::PickupAt].map(u32::from));
    ids.sort_unstable();
    let mut all: Vec<u32> = KauaitarParams::new().param_infos().iter().map(|i| i.id).collect();
    all.sort_unstable();
    assert_eq!(ids, all);
}

/// What a frame costs before it reaches the graphics card.
/// `cargo test --release --lib --no-default-features editor_cost -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn editor_cost() {
    use crate::params::store_f32;
    let (params, ctx, egui) = editor();
    for (name, sounding) in [("at rest", false), ("four strings sounding", true)] {
        let mut best = f64::MAX;
        let mut size = (0, 0);
        for round in 0..200 {
            for s in 0..4 {
                store_f32(&params.ui.level[s + 2], if sounding { 0.3 + 0.01 * (round % 7) as f32 } else { 0.0 });
                store_f32(&params.ui.fret[s + 2], 9.0);
            }
            params.ui.held.store(if sounding { 0b11_1100 } else { 0 }, Ordering::Relaxed);
            let input = egui::RawInput { screen_rect: Some(window(SIZE)), time: Some(f64::from(round) / 30.0), focused: true, ..Default::default() };
            let t = std::time::Instant::now();
            let out = egui.run_ui(input, |ui| {
                kauaitar_ui(ui, &ctx);
            });
            let shapes = egui.tessellate(out.shapes, 2.0);
            best = best.min(t.elapsed().as_secs_f64());
            size = shapes.iter().fold((0, 0), |a, p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => (a.0 + m.vertices.len(), a.1 + m.indices.len() / 3),
                egui::epaint::Primitive::Callback(_) => a,
            });
        }
        println!("{name}: {:.2} ms a frame, {} vertices, {} triangles", 1e3 * best, size.0, size.1);
    }
}
