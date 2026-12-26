//! Paint: the three grounds, the lettering, and the few shapes everything
//! in the editor is made of. Flat colours and black lines, no shadows, no
//! gradients: a frame costs a few thousand triangles.

use egui::{Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Lettering cut by hand: a renamed subset of an open typeface
/// (assets/kauaitar-hand-OFL.txt).
const LIGHT: &[u8] = include_bytes!("../../assets/kauaitar-hand-light.ttf");
const REGULAR: &[u8] = include_bytes!("../../assets/kauaitar-hand-regular.ttf");
const FACES: [(&str, &[u8]); 2] = [("kauaitar-light", LIGHT), ("kauaitar-regular", REGULAR)];

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// One ground and the paints that go with it. The guitar on the lap sets
/// which: night for the pan, dusk for the plank, day for the koa.
pub struct Ground {
    pub ground: Color32,
    /// A shade lighter, for the fields the controls lie on.
    pub wash: Color32,
    /// A shade darker, for what is switched off.
    pub deep: Color32,
    /// Lettering and thin lines.
    pub ink: Color32,
    /// The names of things, a step behind their values.
    pub dim: Color32,
    pub faint: Color32,
    /// Heavy shapes.
    pub solid: Color32,
    pub paper: Color32,
    pub yellow: Color32,
    /// What moves, and what can be moved.
    pub red: Color32,
    pub green: Color32,
    pub blue: Color32,
    /// The guitar's body.
    pub body: Color32,
    /// The colour of each group of controls: bar, picks, guitar, amplifier,
    /// hall.
    pub accent: [Color32; 5],
}

pub const GROUNDS: [Ground; 3] = [
    Ground {
        ground: rgb(0x1B4796),
        wash: rgb(0x2353A8),
        deep: rgb(0x143877),
        ink: rgb(0xFBF6E9),
        dim: rgb(0xC3CDE0),
        faint: rgb(0x6E89BE),
        solid: rgb(0x0F131C),
        paper: rgb(0xFBF6E9),
        yellow: rgb(0xFFC71F),
        red: rgb(0xF2432F),
        green: rgb(0x3DB882),
        blue: rgb(0x74C7EA),
        body: rgb(0xFFC71F),
        accent: [rgb(0xFFC71F), rgb(0xFBF6E9), rgb(0x3DB882), rgb(0x74C7EA), rgb(0xFFA24A)],
    },
    Ground {
        ground: rgb(0xF2A83A),
        wash: rgb(0xF7B858),
        deep: rgb(0xDB8F22),
        ink: rgb(0x17120E),
        dim: rgb(0x4B3517),
        faint: rgb(0xA76F1E),
        solid: rgb(0x17120E),
        paper: rgb(0xFFF7E3),
        yellow: rgb(0xFFE47E),
        red: rgb(0xD3281C),
        green: rgb(0x167652),
        blue: rgb(0x1B4796),
        body: rgb(0x1B4796),
        accent: [rgb(0x1B4796), rgb(0xFFF7E3), rgb(0x167652), rgb(0x1B4796), rgb(0xFFF1B8)],
    },
    Ground {
        ground: rgb(0xBCE2D1),
        wash: rgb(0xCDEDDF),
        deep: rgb(0x97C9B4),
        ink: rgb(0x13201B),
        dim: rgb(0x3D574D),
        faint: rgb(0x7BA394),
        solid: rgb(0x13201B),
        paper: rgb(0xFFFDF5),
        yellow: rgb(0xFFC71F),
        red: rgb(0xDF3828),
        green: rgb(0x1C8558),
        blue: rgb(0x1E5CB3),
        body: rgb(0xF09A35),
        accent: [rgb(0xEA8A1C), rgb(0xFFFDF5), rgb(0x1C8558), rgb(0x1E5CB3), rgb(0xFFC71F)],
    },
];

/// Sizes and edges every drawing needs.
#[derive(Clone, Copy)]
pub struct Look {
    /// The whole window: lettering is kept inside it.
    pub safe: Rect,
    /// Size of the controls, 1 = as drawn.
    pub s: f32,
    pub g: &'static Ground,
    /// The lettering is loaded.
    pub hand: bool,
}

impl Look {
    fn font(&self, face: usize, size: f32) -> FontId {
        // The face is narrow: below 13 points it is no longer read at a glance.
        let size = (size * self.s).max(13.0);
        if self.hand { FontId::new(size, FontFamily::Name(FACES[face].0.into())) } else { FontId::proportional(0.85 * size) }
    }
    /// Names.
    pub fn name(&self, size: f32) -> FontId {
        self.font(0, size)
    }
    /// Values and titles.
    pub fn strong(&self, size: f32) -> FontId {
        self.font(1, size)
    }
    /// Weight of a drawn line.
    pub fn line(&self) -> f32 {
        (2.2 * self.s).clamp(1.8, 4.0)
    }
}

/// Load the lettering once; it is there from the next pass on.
pub fn load_hand(ctx: &egui::Context) -> bool {
    let family = FontFamily::Name(FACES[0].0.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return true;
    }
    let id = egui::Id::new("kauaitar-font");
    if !ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        let mut defs = ctx.fonts(|f| f.definitions().clone());
        for (name, data) in FACES {
            defs.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(data)));
            // Whatever the subset lacks comes from the standard faces.
            let mut chain = vec![name.to_owned()];
            chain.extend(defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
            defs.families.insert(FontFamily::Name(name.into()), chain);
        }
        ctx.set_fonts(defs);
        ctx.data_mut(|d| d.insert_temp(id, true));
        // Lay this very frame out again with the face in place.
        ctx.request_discard("lettering");
    }
    false
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Chance that is the same every time: 0..1.
pub fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA77);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// ---------------------------------------------------------------------------
// Lettering: always measured, always inside the window.
// ---------------------------------------------------------------------------

/// Text no wider than `room` (cut with an ellipsis), pushed inside the
/// window. Returns its rectangle.
pub fn text(pt: &Painter, k: Look, at: Pos2, align: Align2, s: &str, font: FontId, col: Color32, room: f32) -> Rect {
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

pub fn width_of(pt: &Painter, s: &str, font: FontId) -> f32 {
    pt.layout_no_wrap(s.to_owned(), font, Color32::WHITE).size().x
}

/// The same lettering, smaller if the words would not fit otherwise. Below
/// 12 points it is cut instead.
pub fn fit(pt: &Painter, s: &str, font: FontId, room: f32) -> FontId {
    let w = width_of(pt, s, font.clone());
    if w <= room { font } else { FontId { size: (font.size * room / w).floor().max(12.0), ..font } }
}

// ---------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------

/// A drawn line with round ends.
pub fn line(pt: &Painter, pts: Vec<Pos2>, w: f32, col: Color32) {
    if let (Some(a), Some(b)) = (pts.first(), pts.last()) {
        if w > 2.5 {
            pt.circle_filled(*a, 0.5 * w, col);
            pt.circle_filled(*b, 0.5 * w, col);
        }
        pt.add(Shape::line(pts, Stroke::new(w, col)));
    }
}

pub fn seg(pt: &Painter, a: Pos2, b: Pos2, w: f32, col: Color32) {
    line(pt, vec![a, b], w, col);
}

/// `n` + 1 points of a curve given over 0..1.
pub fn curve(n: usize, f: impl Fn(f32) -> Pos2) -> Vec<Pos2> {
    (0..=n).map(|i| f(i as f32 / n as f32)).collect()
}

/// The area between two edges with as many points each. The edges are drawn
/// over in the same colour, which smooths them.
pub fn ribbon(pt: &Painter, a: &[Pos2], b: &[Pos2], col: Color32) {
    let n = a.len().min(b.len());
    if n < 2 {
        return;
    }
    let mut m = Mesh::default();
    m.reserve_vertices(2 * n);
    m.reserve_triangles(2 * n);
    for i in 0..n {
        m.colored_vertex(a[i], col);
        m.colored_vertex(b[i], col);
        if i > 0 {
            let k = 2 * i as u32;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k + 1, k);
        }
    }
    pt.add(Shape::mesh(m));
    let edge = Stroke::new(1.0_f32, col);
    pt.add(Shape::line(a[..n].to_vec(), edge));
    pt.add(Shape::line(b[..n].to_vec(), edge));
}

/// A closed shape that can be seen whole from its centre.
pub fn blob(pt: &Painter, c: Pos2, rim: Vec<Pos2>, col: Color32) {
    let mut m = Mesh::default();
    let n = rim.len() as u32;
    m.colored_vertex(c, col);
    for p in &rim {
        m.colored_vertex(*p, col);
    }
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    pt.add(Shape::mesh(m));
    pt.add(Shape::closed_line(rim, Stroke::new(1.0_f32, col)));
}

/// A rim around `c`: the radius for every angle.
pub fn rim(c: Pos2, n: usize, r: impl Fn(f32) -> f32) -> Vec<Pos2> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32;
            c + r(a) * vec2(a.cos(), a.sin())
        })
        .collect()
}

/// What moves, and what can be taken hold of.
pub fn ball(pt: &Painter, k: Look, c: Pos2, r: f32, hot: bool, off: bool) {
    let r = if hot { 1.22 * r } else { r };
    pt.circle_filled(c, r, if off { k.g.faint } else { k.g.red });
    if hot {
        pt.circle_filled(c, 0.38 * r, k.g.paper);
    }
}

/// A star as a child draws one: lines crossing in the middle.
pub fn star(pt: &Painter, c: Pos2, r: f32, arms: usize, w: f32, col: Color32, turn: f32) {
    for i in 0..arms {
        let a = turn + PI * i as f32 / arms as f32;
        let d = r * vec2(a.cos(), a.sin());
        pt.line_segment([c - d, c + d], Stroke::new(w, col));
    }
}

/// An eye: almond, iris, and a pupil that looks along `gaze`.
pub fn eye(pt: &Painter, k: Look, c: Pos2, w: f32, h: f32, white: Color32, gaze: Vec2) {
    let lid = |sign: f32| curve(16, |u| c + vec2((2.0 * u - 1.0) * w, sign * h * (PI * u).sin()));
    ribbon(pt, &lid(-1.0), &lid(1.0), white);
    pt.circle_filled(c + gaze * 0.35 * w, 0.62 * h, k.g.solid);
}

/// A field of paint under a group of controls: a rectangle nobody would
/// call straight.
pub fn field(pt: &Painter, r: Rect, seed: u32, col: Color32) {
    let c = r.center();
    let (hw, hh) = (0.5 * r.width(), 0.5 * r.height());
    let wob = |a: f32| 1.0 + 0.012 * (3.0 * a + 6.3 * hash(seed)).sin() + 0.010 * (5.0 * a + 6.3 * hash(seed + 1)).sin();
    let pts = (0..96)
        .map(|i| {
            let a = TAU * i as f32 / 96.0;
            // A superellipse: nearly the rectangle, with soft corners.
            let (co, si) = (a.cos(), a.sin());
            let p = |v: f32, e: f32| v.signum() * v.abs().powf(e);
            let (ex, ey) = (0.16, 0.16);
            c + vec2(hw * p(co, ex), hh * p(si, ey)) * wob(a)
        })
        .collect();
    blob(pt, c, pts, col);
}

pub fn chevron(pt: &Painter, c: Pos2, dir: f32, r: f32, w: f32, col: Color32) {
    line(pt, vec![c + vec2(-0.5 * dir * r, -r), c + vec2(0.5 * dir * r, 0.0), c + vec2(-0.5 * dir * r, r)], w, col);
}

/// Rectangle by its middle.
pub fn around(c: Pos2, w: f32, h: f32) -> Rect {
    Rect::from_center_size(c, vec2(w, h))
}

/// `u` across and `v` down a rectangle.
pub fn at(r: Rect, u: f32, v: f32) -> Pos2 {
    pos2(lerp(r.left(), r.right(), u), lerp(r.top(), r.bottom(), v))
}
