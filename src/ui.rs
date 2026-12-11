//! Screen-space UI helpers: crisp text, pixel-style buttons and icons.
//! All coordinates are logical (CSS) pixels.

use macroquad::prelude::*;

pub const INK: Color = Color::new(0.95, 0.93, 0.86, 1.0);
pub const INK_DIM: Color = Color::new(0.70, 0.74, 0.80, 1.0);
pub const GOLD: Color = Color::new(1.0, 0.82, 0.38, 1.0);
pub const PANEL: Color = Color::new(0.04, 0.07, 0.13, 0.92);
pub const PANEL_EDGE: Color = Color::new(0.95, 0.78, 0.40, 1.0);
pub const BTN: Color = Color::new(0.09, 0.14, 0.24, 0.95);
pub const BTN_HOT: Color = Color::new(0.14, 0.24, 0.39, 1.0);
/// Yearly Labs dark-mode primary sky-blue accent (`hsl(198, 93.2%, 59.6%)`).
pub const ACCENT: Color = Color::new(0.22, 0.74, 0.97, 1.0);
pub const ACCENT_INK: Color = Color::new(0.03, 0.055, 0.10, 1.0);
pub const ACCENT_HOT: Color = Color::new(0.49, 0.83, 0.99, 1.0);
pub const RED: Color = Color::new(1.0, 0.36, 0.30, 1.0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Per-frame pointer state shared by all widgets.
pub struct Pointer {
    pub pos: Vec2,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    /// Where the current/last press started.
    pub press_at: Option<Vec2>,
    /// A widget consumed this frame's press.
    pub consumed: bool,
}

pub struct Ui {
    pub dpi: f32,
    pub k: f32,
    pub p: Pointer,
    /// Device-pixel font sizes whose glyphs are already in the atlas.
    ready_sizes: Vec<u16>,
    pending: std::cell::RefCell<Vec<u16>>,
    /// Buttons laid out this frame (id, rect) — exported in debug mode.
    pub buttons: Vec<(String, Rect)>,
}

/// Characters pre-rasterised for every font size in use.
const GLYPHS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~äöåÄÖÅ·";

impl Ui {
    pub fn new(p: Pointer) -> Ui {
        Ui { dpi: 1.0, k: 1.0, p, ready_sizes: Vec::new(), pending: Default::default(), buttons: Vec::new() }
    }

    /// Rasterise glyphs for font sizes first requested last frame. Must run
    /// before anything is drawn: growing macroquad's glyph atlas mid-frame
    /// deletes a texture that queued draws still reference.
    pub fn warm_fonts(&mut self) {
        let pending: Vec<u16> = self.pending.borrow_mut().drain(..).collect();
        if pending.is_empty() {
            return;
        }
        let chars: Vec<char> = GLYPHS.chars().collect();
        let font = get_default_font();
        for fs in pending {
            if !self.ready_sizes.contains(&fs) {
                font.populate_font_cache(&chars, fs);
                self.ready_sizes.push(fs);
            }
        }
    }

    /// Snap a logical size to a font size ladder (≈8% steps) in device px,
    /// falling back to the nearest cached size until the new one is warmed.
    fn font_px(&self, size: f32) -> (u16, f32) {
        let want = (size * self.dpi).max(6.0);
        let q = (want.ln() / 1.08f32.ln()).round();
        let snapped = 1.08f32.powf(q).round() as u16;
        let fs = if self.ready_sizes.contains(&snapped) {
            snapped
        } else {
            let mut p = self.pending.borrow_mut();
            if !p.contains(&snapped) {
                p.push(snapped);
            }
            match self.ready_sizes.iter().min_by_key(|&&r| (r as i32 - snapped as i32).abs()) {
                Some(&r) => r,
                None => snapped,
            }
        };
        (fs, want / fs as f32 / self.dpi)
    }

    pub fn text_size(&self, s: &str, size: f32) -> Vec2 {
        if self.ready_sizes.is_empty() {
            // Nothing cached yet (first frame): estimate, never rasterise mid-frame.
            self.font_px(size);
            return vec2(s.chars().count() as f32 * size * 0.55, size);
        }
        let (fs, scale) = self.font_px(size);
        let d = measure_text(s, None, fs, scale);
        vec2(d.width, size)
    }

    /// Draw text with its vertical centre at `cy`.
    pub fn text(&self, s: &str, x: f32, cy: f32, size: f32, color: Color, align: Align) {
        if self.ready_sizes.is_empty() {
            self.font_px(size);
            return;
        }
        let (fs, scale) = self.font_px(size);
        let d = measure_text(s, None, fs, scale);
        let x = match align {
            Align::Left => x,
            Align::Center => x - d.width / 2.0,
            Align::Right => x - d.width,
        };
        let y = cy - d.height / 2.0 + d.offset_y;
        let params = TextParams { font_size: fs, font_scale: scale, color, ..Default::default() };
        draw_text_ex(s, x.round(), y.round(), params);
    }

    pub fn text_shadow(&self, s: &str, x: f32, cy: f32, size: f32, color: Color, align: Align) {
        let o = (size / 14.0).max(1.0);
        self.text(s, x + o, cy + o, size, Color::new(0.0, 0.0, 0.0, 0.75 * color.a), align);
        self.text(s, x, cy, size, color, align);
    }

    pub fn panel(&self, r: Rect) {
        let b = 2.0 * self.k;
        draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, b, PANEL_EDGE);
        // Pixel corner notches.
        for (cx, cy) in [(r.x, r.y), (r.right() - b, r.y), (r.x, r.bottom() - b), (r.right() - b, r.bottom() - b)] {
            draw_rectangle(cx, cy, b, b, PANEL);
        }
    }

    fn hot(&self, r: Rect) -> bool {
        r.contains(self.p.pos)
    }

    /// Press-and-release-inside button. Returns true when activated.
    pub fn button_frame(&mut self, id: &str, r: Rect) -> bool {
        self.buttons.push((id.to_string(), r));
        let hot = self.hot(r);
        let pressed_inside = self.p.press_at.is_some_and(|s| r.contains(s));
        if self.p.pressed && hot {
            self.p.consumed = true;
        }
        let active = pressed_inside && self.p.down;
        let b = (2.0 * self.k).round();
        let fill = if active || (hot && !self.p.down) { BTN_HOT } else { BTN };
        draw_rectangle(r.x, r.y, r.w, r.h, fill);
        let edge = if active { GOLD } else if hot { ACCENT } else { Color::new(0.32, 0.52, 0.72, 0.85) };
        draw_rectangle_lines(r.x, r.y, r.w, r.h, b, edge);
        self.p.released && hot && pressed_inside
    }

    pub fn button(&mut self, r: Rect, label: &str) -> bool {
        let clicked = self.button_frame(label, r);
        let size = (r.h * 0.42).min(22.0 * self.k);
        self.text(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, INK, Align::Center);
        clicked
    }

    /// Accent-styled primary button using the Yearly Labs sky-blue primary token.
    pub fn button_primary(&mut self, id: &str, r: Rect, label: &str) -> bool {
        self.buttons.push((id.to_string(), r));
        let hot = self.hot(r);
        let pressed_inside = self.p.press_at.is_some_and(|s| r.contains(s));
        if self.p.pressed && hot {
            self.p.consumed = true;
        }
        let active = pressed_inside && self.p.down;
        let b = (2.0 * self.k).round();
        let fill = if active || (hot && !self.p.down) { ACCENT_HOT } else { ACCENT };
        draw_rectangle(r.x, r.y, r.w, r.h, fill);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, b, if active { GOLD } else { ACCENT_HOT });
        let max_w = (r.w - 14.0).max(20.0);
        let base = (self.text_size(label, 10.0).x / 10.0).max(0.5);
        let size = (r.h * 0.42).min(20.0 * self.k).min(max_w / base).max(11.0);
        self.text(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, ACCENT_INK, Align::Center);
        self.p.released && hot && pressed_inside
    }

    /// Small sky-blue pill badge (e.g. "PREVIEW") drawn at `(x, cy)` with alignment.
    pub fn pill(&self, label: &str, x: f32, cy: f32, size: f32, align: Align) -> Rect {
        let tw = self.text_size(label, size).x;
        let px = size * 0.65;
        let h = (size * 1.65).round();
        let w = (tw + px * 2.0).round();
        let rx = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let ry = (cy - h / 2.0).round();
        let r = h * 0.5;
        let mid_w = (w - h).max(0.0);
        // Outer accent border (seamless rounded pill), then inner dark fill.
        draw_circle(rx + r, ry + r, r, ACCENT);
        draw_circle(rx + w - r, ry + r, r, ACCENT);
        draw_rectangle(rx + r, ry, mid_w, h, ACCENT);
        let b = 1.5;
        let ir = (r - b).max(1.0);
        let fill = Color::new(0.05, 0.11, 0.20, 0.95);
        draw_circle(rx + r, ry + r, ir, fill);
        draw_circle(rx + w - r, ry + r, ir, fill);
        draw_rectangle(rx + r, ry + b, mid_w, (h - b * 2.0).max(1.0), fill);
        self.text(label, rx + w / 2.0, cy, size, ACCENT, Align::Center);
        Rect::new(rx, ry, w, h)
    }
}

pub fn icon_pause(r: Rect, c: Color) {
    let w = r.w * 0.14;
    let h = r.h * 0.42;
    let cx = r.x + r.w / 2.0;
    let cy = r.y + r.h / 2.0;
    draw_rectangle(cx - w * 1.6, cy - h / 2.0, w, h, c);
    draw_rectangle(cx + w * 0.6, cy - h / 2.0, w, h, c);
}

pub fn icon_speaker(r: Rect, c: Color, muted: bool) {
    let s = r.w.min(r.h) * 0.5;
    let cx = r.x + r.w / 2.0 - s * 0.25;
    let cy = r.y + r.h / 2.0;
    draw_rectangle(cx - s * 0.5, cy - s * 0.2, s * 0.3, s * 0.4, c);
    draw_triangle(
        vec2(cx - s * 0.25, cy - s * 0.2),
        vec2(cx + s * 0.2, cy - s * 0.55),
        vec2(cx + s * 0.2, cy + s * 0.55),
        c,
    );
    draw_triangle(vec2(cx - s * 0.25, cy - s * 0.2), vec2(cx + s * 0.2, cy + s * 0.55), vec2(cx - s * 0.25, cy + s * 0.2), c);
    let t = (s * 0.1).max(1.5);
    if muted {
        let a = vec2(cx + s * 0.4, cy - s * 0.3);
        let b = vec2(cx + s * 0.9, cy + s * 0.3);
        draw_line(a.x, a.y, b.x, b.y, t, RED);
        draw_line(a.x, b.y, b.x, a.y, t, RED);
    } else {
        draw_line(cx + s * 0.4, cy - s * 0.2, cx + s * 0.4, cy + s * 0.2, t, c);
        draw_line(cx + s * 0.65, cy - s * 0.4, cx + s * 0.65, cy + s * 0.4, t, c);
    }
}

/// A small top-down boat glyph.
pub fn icon_boat(cx: f32, cy: f32, s: f32, c: Color) {
    draw_rectangle(cx - s * 0.5, cy - s * 0.18, s * 0.8, s * 0.36, c);
    draw_triangle(vec2(cx + s * 0.3, cy - s * 0.18), vec2(cx + s * 0.55, cy), vec2(cx + s * 0.3, cy + s * 0.18), c);
    draw_rectangle(cx - s * 0.2, cy - s * 0.1, s * 0.22, s * 0.2, Color::new(0.4, 0.3, 0.2, 1.0));
}

pub fn icon_wreck(cx: f32, cy: f32, s: f32, c: Color) {
    let t = (s * 0.14).max(1.5);
    draw_line(cx - s * 0.4, cy - s * 0.4, cx + s * 0.4, cy + s * 0.4, t, c);
    draw_line(cx - s * 0.4, cy + s * 0.4, cx + s * 0.4, cy - s * 0.4, t, c);
}

pub fn icon_star(cx: f32, cy: f32, r: f32, c: Color) {
    let mut pts = [Vec2::ZERO; 10];
    for (i, p) in pts.iter_mut().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rr = if i % 2 == 0 { r } else { r * 0.45 };
        *p = vec2(cx + a.cos() * rr, cy + a.sin() * rr);
    }
    let center = vec2(cx, cy);
    for i in 0..10 {
        draw_triangle(center, pts[i], pts[(i + 1) % 10], c);
    }
}

pub fn stars_row(cx: f32, cy: f32, r: f32, got: u8) {
    for i in 0..3 {
        let x = cx + (i as f32 - 1.0) * r * 2.4;
        let c = if (i as u8) < got { GOLD } else { Color::new(0.25, 0.28, 0.35, 1.0) };
        icon_star(x, cy, r, c);
    }
}

/// Wind arrow pointing along `dir`, length scaled by strength (0..1).
pub fn icon_wind(cx: f32, cy: f32, s: f32, dir: Vec2, strength: f32, c: Color) {
    if strength <= 0.01 {
        draw_circle_lines(cx, cy, s * 0.25, (s * 0.08).max(1.5), c);
        return;
    }
    let d = dir.normalize_or_zero();
    let len = s * (0.45 + 0.45 * strength.min(1.0));
    let a = vec2(cx, cy) - d * len * 0.5;
    let b = vec2(cx, cy) + d * len * 0.5;
    let t = (s * 0.1).max(2.0);
    draw_line(a.x, a.y, b.x, b.y, t, c);
    let n = vec2(-d.y, d.x);
    let h = s * 0.25;
    draw_triangle(b + d * h * 0.6, b - d * h * 0.6 + n * h * 0.7, b - d * h * 0.6 - n * h * 0.7, c);
    // Feathers on the tail.
    let f = a + d * t;
    draw_line(f.x, f.y, f.x - (d.x + n.x) * h * 0.6, f.y - (d.y + n.y) * h * 0.6, t * 0.7, c);
}
