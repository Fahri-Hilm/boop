//! Palette and lightweight drawing effects for the settings window.

use egui::epaint::{Mesh, RectShape, Shape};
use egui::{pos2, vec2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, TextureHandle, TextureId, Vec2};

use crate::backdrop::{Backdrop, BackgroundKind, BorderStyle};

pub mod theme {
    use egui::Color32;
    pub const BG: Color32 = Color32::from_rgb(0x14, 0x13, 0x15);
    pub const PANEL: Color32 = Color32::from_rgb(0x1B, 0x1A, 0x1D);
    pub const CARD: Color32 = Color32::from_rgb(0x22, 0x21, 0x24);
    pub const TILE: Color32 = Color32::from_rgb(0x1A, 0x19, 0x1C);
    pub const LOCKED: Color32 = Color32::from_rgb(0x1D, 0x1C, 0x1F);
    pub const RAISED: Color32 = Color32::from_rgb(0x2E, 0x2C, 0x30);
    pub const HOVER: Color32 = Color32::from_rgb(0x3A, 0x33, 0x2E);
    pub const SUNKEN: Color32 = Color32::from_rgb(0x11, 0x10, 0x12);
    pub const LINE: Color32 = Color32::from_rgb(0x36, 0x32, 0x31);
    pub const BADGE: Color32 = Color32::from_rgb(0x2E, 0x27, 0x1C);
    pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xEC, 0xE1);
    pub const MUTED: Color32 = Color32::from_rgb(0xA9, 0xA1, 0x95);
    pub const DIM: Color32 = Color32::from_rgb(0x7A, 0x73, 0x6B);
    pub const WOOD: Color32 = Color32::from_rgb(0x8B, 0x5E, 0x3C);
    pub const WOOD_DARK: Color32 = Color32::from_rgb(0x4A, 0x34, 0x24);
    pub const WOOD_LIGHT: Color32 = Color32::from_rgb(0xB0, 0x7C, 0x52);
    pub const GOLD: Color32 = Color32::from_rgb(0xD9, 0xB2, 0x3E);
    pub const GOLD_SOFT: Color32 = Color32::from_rgb(0xF0, 0xD2, 0x78);
    pub const INK: Color32 = Color32::from_rgb(0x1E, 0x17, 0x0C);
    pub const GOOD: Color32 = Color32::from_rgb(0x8C, 0xC4, 0x74);
    pub const BAD: Color32 = Color32::from_rgb(0xE0, 0x6C, 0x5C);
}

use theme::*;

/// Left-to-right gradient over a rectangle.
pub fn hgradient(p: &Painter, rect: Rect, from: Color32, to: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), from);
    m.colored_vertex(rect.right_top(), to);
    m.colored_vertex(rect.right_bottom(), to);
    m.colored_vertex(rect.left_bottom(), from);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// Rounded rectangle filled with a diagonal gradient.
pub fn rounded_gradient(rect: Rect, radius: f32, from: Color32, to: Color32) -> Shape {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let color_at = |q: Pos2| {
        let t = ((q.x - rect.left()) / rect.width().max(1.0)) * 0.75 + ((q.y - rect.top()) / rect.height().max(1.0)) * 0.25;
        from.lerp_to_gamma(to, t.clamp(0.0, 1.0))
    };
    let mut m = Mesh::default();
    m.colored_vertex(rect.center(), color_at(rect.center()));
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    const STEPS: u32 = 6;
    for (c, start) in corners {
        for i in 0..=STEPS {
            let a = (start + 90.0 * i as f32 / STEPS as f32).to_radians();
            let q = c + Vec2::angled(a) * r;
            m.colored_vertex(q, color_at(q));
        }
    }
    let n = 4 * (STEPS + 1);
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    Shape::mesh(m)
}

/// Soft radial glow.
pub fn glow(p: &Painter, center: Pos2, radius: f32, color: Color32) {
    const N: u32 = 24;
    let mut m = Mesh::default();
    m.colored_vertex(center, color);
    for i in 0..N {
        let a = std::f32::consts::TAU * i as f32 / N as f32;
        m.colored_vertex(center + Vec2::angled(a) * radius, Color32::TRANSPARENT);
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(Shape::mesh(m));
}

/// Draw a shortcut as keycaps. Returns false when they don't fit.
pub fn keycaps(p: &Painter, rect: Rect, binding: &str, hot: bool) -> bool {
    let caps: Vec<_> = binding
        .split('+')
        .filter(|s| !s.is_empty())
        .map(|s| p.layout_no_wrap(s.to_owned(), FontId::monospace(12.0), TEXT))
        .collect();
    if caps.is_empty() {
        return false;
    }
    let total: f32 = caps.iter().map(|g| g.size().x + 12.0).sum::<f32>() + 4.0 * (caps.len() - 1) as f32;
    if total > rect.width() - 8.0 {
        return false;
    }
    let mut x = rect.center().x - total / 2.0;
    for g in caps {
        let cap = Rect::from_min_size(pos2(x, rect.top() + 4.0), vec2(g.size().x + 12.0, rect.height() - 9.0));
        p.rect_filled(cap.translate(vec2(0.0, 1.5)), 4, Color32::BLACK);
        p.rect(cap, 4, RAISED, Stroke::new(1.0_f32, if hot { WOOD } else { LINE }), StrokeKind::Inside);
        p.galley(cap.center() - g.size() / 2.0, g, TEXT);
        x = cap.right() + 4.0;
    }
    true
}

/// Thin progress bar.
pub fn bar(p: &Painter, rect: Rect, frac: f32, color: Color32) {
    p.rect_filled(rect, 2, RAISED);
    let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    if f > 0.0 {
        let mut fill = rect;
        fill.set_width((rect.width() * f).max(4.0));
        p.rect_filled(fill, 2, color);
    }
}

/// Segmented audio level meter with an envelope strip and a noise gate marker.
pub fn level_meter(p: &Painter, rect: Rect, level: f32, envelope: f32, gate: f32) {
    let bars = Rect::from_min_max(rect.min + vec2(0.0, 2.0), pos2(rect.right(), rect.bottom() - 9.0));
    let n = ((bars.width() / 10.0) as usize).clamp(12, 64);
    let step = bars.width() / n as f32;
    let level = level.clamp(0.0, 1.0);
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        let seg = Rect::from_min_size(pos2(bars.left() + i as f32 * step, bars.top()), vec2((step - 2.5).max(1.0), bars.height()));
        let lit = if t < 0.6 { GOOD.lerp_to_gamma(GOLD, t / 0.6) } else { GOLD.lerp_to_gamma(BAD, (t - 0.6) / 0.4) };
        let color = if t <= level {
            if t <= gate { SUNKEN.lerp_to_gamma(lit, 0.3) } else { lit }
        } else {
            SUNKEN
        };
        p.rect_filled(seg, 2, color);
    }
    let track = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 5.0), pos2(rect.right(), rect.bottom() - 1.0));
    p.rect_filled(track, 2, SUNKEN);
    let mut env = track;
    env.set_width(track.width() * envelope.clamp(0.0, 1.0));
    p.rect_filled(env, 2, GOLD_SOFT);
    let gx = rect.left() + rect.width() * gate.clamp(0.0, 1.0);
    p.line_segment([pos2(gx, rect.top()), pos2(gx, rect.bottom())], Stroke::new(2.0_f32, GOLD));
}

/// Static previews of the procedural backgrounds, rendered once per window.
#[derive(Default)]
pub struct Backdrops {
    items: Vec<(BackgroundKind, TextureHandle)>,
}

impl Backdrops {
    pub fn get(&mut self, ctx: &egui::Context, kind: BackgroundKind) -> Option<TextureId> {
        if !kind.is_animated() || kind.needs_file() {
            return None;
        }
        if let Some((_, t)) = self.items.iter().find(|(k, _)| *k == kind) {
            return Some(t.id());
        }
        const SIZE: usize = 96;
        let mut b = Backdrop::new();
        b.configure(kind, "", 0.0, BorderStyle::None, SIZE as u32);
        b.tick(1.5);
        if !b.has_background() {
            return None;
        }
        let mut px = vec![0u32; SIZE * SIZE];
        b.paint_background(&mut px);
        let pixels = px
            .iter()
            .map(|&p| Color32::from_rgba_premultiplied((p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8))
            .collect();
        let t = ctx.load_texture("backdrop", egui::ColorImage { size: [SIZE, SIZE], pixels }, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.items.push((kind, t));
        Some(id)
    }
}

/// Draw a square texture so it fills `rect`, cropping the overflow around the center.
pub fn cover(p: &Painter, tex: TextureId, rect: Rect, radius: u8) {
    let aspect = rect.width() / rect.height().max(1.0);
    let uv = if aspect > 1.0 {
        Rect::from_center_size(pos2(0.5, 0.5), vec2(1.0, 1.0 / aspect))
    } else {
        Rect::from_center_size(pos2(0.5, 0.5), vec2(aspect, 1.0))
    };
    p.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(tex, uv));
}
