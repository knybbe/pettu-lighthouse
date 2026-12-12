//! Low-res pixel rendering. The world is drawn twice into small render
//! targets — a "lit" version (what the beam reveals) and a "dark" version
//! (silhouettes, lanterns) — and a GLSL 100 shader composites them with the
//! beam/glow/lightning mask, procedural waves and ordered dithering.

use macroquad::prelude::*;

use crate::nights::LIGHTHOUSE;
use crate::sim::{Boat, BoatState, Fog, World, LENS_HALF, LENS_RANGE, MEMORY_TIME};

/// Layout of the low-res world on the screen.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Logical (CSS) pixels per world pixel.
    pub zoom: f32,
    pub rt_w: u32,
    pub rt_h: u32,
    /// World coordinate of render-target pixel (0,0). Integer.
    pub origin: Vec2,
    /// Logical screen position of render-target pixel (0,0).
    pub offset: Vec2,
}

impl View {
    /// Fit `focus` (world rect) into the logical screen rect `avail`.
    pub fn fit(screen: Vec2, dpi: f32, avail: Rect, focus: Rect) -> View {
        let raw = (avail.w / focus.w).min(avail.h / focus.h) * dpi; // device px per world px
        let int = raw.floor();
        // Integer scaling when it doesn't waste much space; otherwise fractional.
        let dev_zoom = if int >= 3.0 && int / raw >= 0.9 { int } else { raw.max(0.5) };
        let zoom = dev_zoom / dpi;
        let center_screen = vec2(avail.x + avail.w / 2.0, avail.y + avail.h / 2.0);
        let center_world = focus.center();
        let world_at_screen0 = center_world - center_screen / zoom;
        let origin = vec2(world_at_screen0.x.floor(), world_at_screen0.y.floor());
        let offset = (origin - world_at_screen0) * zoom;
        let rt_w = (screen.x / zoom).ceil() as u32 + 2;
        let rt_h = (screen.y / zoom).ceil() as u32 + 2;
        View { zoom, rt_w, rt_h, origin, offset }
    }

    pub fn to_screen(self, w: Vec2) -> Vec2 {
        self.offset + (w - self.origin) * self.zoom
    }

    pub fn to_world(self, s: Vec2) -> Vec2 {
        self.origin + (s - self.offset) / self.zoom
    }
}

pub struct LightParams {
    pub beam_angle: f32,
    pub half_width: f32,
    pub range: f32,
    pub glow: f32,
    pub flash: f32,
    pub fog: f32,
    pub time: f32,
    pub wind: Vec2,
    pub dim: f32,
    /// 0 = full swell, 1 = mostly flat sea (map screen).
    pub calm: f32,
    /// Parked second lens angle, if any.
    pub lens: Option<f32>,
}

pub struct Renderer {
    lit: RenderTarget,
    dark: RenderTarget,
    /// Allocated texture size; only the top-left `view.rt_w x rt_h` is used.
    size: (u32, u32),
    /// Old targets are kept alive: deleting GL textures that a batch might
    /// still reference produces errors, and growth is rare.
    retired: Vec<RenderTarget>,
    mat: Material,
}

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying mediump vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}
"#;

const FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying mediump vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform sampler2D DarkTex;
uniform vec2 RtSize;
uniform vec2 Origin;
uniform vec2 LightPos;
uniform vec4 Beam;   // angle, half width, range, glow radius
uniform vec4 Env;    // time, flash, fog, dim
uniform vec2 Wind;
uniform float Calm;
uniform vec4 Beam2;  // angle, half width, range, on

float bayer2(vec2 a) { a = floor(a); return fract(dot(a, vec2(0.5, a.y * 0.75))); }
float bayer4(vec2 a) { return bayer2(0.5 * a) * 0.25 + bayer2(a); }

void main() {
    vec2 px = floor(uv * RtSize);
    vec2 suv = (px + 0.5) / RtSize;
    vec4 lit = texture2D(Texture, suv);
    vec4 drk = texture2D(DarkTex, suv);
    vec2 w = Origin + px;
    float t = Env.x;
    float b = bayer4(px);

    // Procedural swell: long broken crest lines drifting with the wind.
    vec2 q = w - Wind * t * 0.8;
    float bend = sin(q.x * 0.07 + t * 0.4) * 2.2 + sin(q.x * 0.023 - t * 0.2) * 3.0;
    float crest = sin(q.y * 0.42 + bend + t * 1.1);
    float breakup = sin(q.x * 0.21 - q.y * 0.09 + t * 0.8) + 0.6 * sin(q.x * 0.11 + q.y * 0.17 - t * 0.6);
    float wv = (crest + 0.35 * breakup) * (1.0 - 0.45 * Calm);
    float band = step(0.95, wv) + step(1.22, wv);
    vec3 seaDark = vec3(0.016, 0.030, 0.068) + band * vec3(0.006, 0.012, 0.024);
    vec3 seaLit = vec3(0.19, 0.23, 0.27) + band * vec3(0.09, 0.10, 0.10) + step(1.30, wv) * vec3(0.20, 0.20, 0.18);

    // Light mask: beam cone + lighthouse glow, dithered into 4 levels.
    vec2 d = w + 0.5 - LightPos;
    float dist = length(d);
    float ang = atan(d.y, d.x);
    float da = abs(mod(ang - Beam.x + 3.14159265, 6.2831853) - 3.14159265);
    float edge = Beam.y + 1.2 / max(dist, 1.0);
    float cone = (1.0 - smoothstep(edge * 0.55, edge * 1.06, da))
               * (1.0 - smoothstep(Beam.z * 0.6, Beam.z, dist))
               * smoothstep(1.0, 4.0, dist);
    float da2 = abs(mod(ang - Beam2.x + 3.14159265, 6.2831853) - 3.14159265);
    float edge2 = Beam2.y + 1.2 / max(dist, 1.0);
    float cone2 = Beam2.w * (1.0 - smoothstep(edge2 * 0.55, edge2 * 1.06, da2))
               * (1.0 - smoothstep(Beam2.z * 0.6, Beam2.z, dist))
               * smoothstep(1.0, 4.0, dist);
    float glow = 1.0 - smoothstep(Beam.w * 0.35, Beam.w, dist);
    float L = max(max(cone, cone2 * 0.75), glow * 0.85);
    L = clamp(floor(L * 4.0 + b) / 4.0, 0.0, 1.0);
    float flash = Env.y;
    float Lf = max(L, flash);

    vec3 litC = mix(seaLit, lit.rgb, lit.a);
    vec3 darkC = mix(seaDark, drk.rgb, drk.a);
    vec3 warm = vec3(1.40, 1.12, 0.66);
    vec3 cold = vec3(0.86, 0.93, 1.18);
    vec3 tint = mix(warm, cold, step(L + 0.01, flash));
    vec3 c = mix(darkC, litC * tint, Lf);

    // Volumetric haze in the beam (rain / fog scatter).
    float haze = cone * (1.0 - dist / max(Beam.z, 1.0)) * (0.16 + 0.20 * Env.z);
    haze = floor(haze * 24.0 + b) / 24.0;
    c += vec3(1.0, 0.78, 0.36) * haze;
    // Warm wash inside the cone so the beam reads as lamplight.
    c += vec3(0.34, 0.22, 0.04) * floor(cone * (1.0 - dist / max(Beam.z, 1.0)) * 6.0 + b) / 6.0;
    c += vec3(0.20, 0.14, 0.03) * floor(cone2 * 4.0 + b) / 8.0;

    // Fog veil.
    c = mix(c, vec3(0.26, 0.30, 0.34) * (0.38 + 0.62 * Lf), Env.z * 0.40);
    c *= Env.w;
    gl_FragColor = vec4(c, 1.0);
}
"#;

fn new_rt(w: u32, h: u32) -> RenderTarget {
    let rt = render_target(w, h);
    rt.texture.set_filter(FilterMode::Nearest);
    rt
}

impl Renderer {
    pub fn new() -> Renderer {
        let mat = load_material(
            ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("RtSize", UniformType::Float2),
                    UniformDesc::new("Origin", UniformType::Float2),
                    UniformDesc::new("LightPos", UniformType::Float2),
                    UniformDesc::new("Beam", UniformType::Float4),
                    UniformDesc::new("Env", UniformType::Float4),
                    UniformDesc::new("Wind", UniformType::Float2),
                    UniformDesc::new("Calm", UniformType::Float1),
                    UniformDesc::new("Beam2", UniformType::Float4),
                ],
                textures: vec!["DarkTex".to_string()],
                ..Default::default()
            },
        )
        .expect("lighting shader failed to compile");
        Renderer { lit: new_rt(256, 256), dark: new_rt(256, 256), size: (256, 256), retired: Vec::new(), mat }
    }

    fn ensure(&mut self, w: u32, h: u32) {
        if w > self.size.0 || h > self.size.1 {
            let nw = w.max(self.size.0).div_ceil(64) * 64;
            let nh = h.max(self.size.1).div_ceil(64) * 64;
            let old_lit = std::mem::replace(&mut self.lit, new_rt(nw, nh));
            let old_dark = std::mem::replace(&mut self.dark, new_rt(nw, nh));
            self.retired.push(old_lit);
            self.retired.push(old_dark);
            self.size = (nw, nh);
        }
    }

    fn camera(&self, view: &View, rt: &RenderTarget) -> Camera2D {
        let w = self.size.0 as f32;
        let h = self.size.1 as f32;
        Camera2D {
            target: view.origin + vec2(w / 2.0, h / 2.0),
            zoom: vec2(2.0 / w, 2.0 / h),
            render_target: Some(rt.clone()),
            ..Default::default()
        }
    }

    /// Draw a frame: `lit_pass` and `dark_pass` draw in world coordinates.
    pub fn frame(
        &mut self,
        view: &View,
        light: &LightParams,
        mut lit_pass: impl FnMut(),
        mut dark_pass: impl FnMut(),
    ) {
        self.ensure(view.rt_w, view.rt_h);
        set_camera(&self.camera(view, &self.lit));
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        lit_pass();
        set_camera(&self.camera(view, &self.dark));
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        dark_pass();
        set_default_camera();

        let m = &self.mat;
        m.set_uniform("RtSize", vec2(self.size.0 as f32, self.size.1 as f32));
        m.set_uniform("Origin", view.origin);
        m.set_uniform("LightPos", LIGHTHOUSE);
        m.set_uniform("Beam", vec4(light.beam_angle, light.half_width, light.range, light.glow));
        m.set_uniform(
            "Env",
            vec4(light.time % 1000.0, light.flash, light.fog, light.dim),
        );
        m.set_uniform("Wind", light.wind);
        m.set_uniform("Calm", light.calm);
        m.set_uniform(
            "Beam2",
            match light.lens {
                Some(a) => vec4(a, LENS_HALF, LENS_RANGE, 1.0),
                None => vec4(0.0, 0.0, 1.0, 0.0),
            },
        );
        m.set_texture("DarkTex", self.dark.texture.clone());
        gl_use_material(m);
        draw_texture_ex(
            &self.lit.texture,
            view.offset.x,
            view.offset.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(view.rt_w as f32 * view.zoom, view.rt_h as f32 * view.zoom)),
                source: Some(Rect::new(0.0, 0.0, view.rt_w as f32, view.rt_h as f32)),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }
}

// ------------------------------------------------------------------ palette

pub const C_FOAM: Color = Color::new(0.78, 0.86, 0.90, 1.0);
pub const C_ROCK: Color = Color::new(0.44, 0.39, 0.40, 1.0);
pub const C_ROCK_HI: Color = Color::new(0.66, 0.60, 0.58, 1.0);
pub const C_ROCK_LO: Color = Color::new(0.24, 0.21, 0.24, 1.0);
pub const C_GRANITE: Color = Color::new(0.60, 0.50, 0.47, 1.0);
pub const C_GRASS: Color = Color::new(0.27, 0.36, 0.22, 1.0);
pub const C_PINE: Color = Color::new(0.13, 0.24, 0.16, 1.0);
pub const C_SIL: Color = Color::new(0.045, 0.060, 0.095, 1.0);
pub const C_SIL_EDGE: Color = Color::new(0.08, 0.11, 0.16, 1.0);
pub const C_LANTERN: Color = Color::new(1.0, 0.78, 0.35, 1.0);
pub const C_WARN: Color = Color::new(1.0, 0.30, 0.22, 1.0);
pub const C_TRUST: Color = Color::new(1.0, 0.86, 0.42, 1.0);

pub fn px(x: f32, y: f32, c: Color) {
    draw_rectangle(x.floor(), y.floor(), 1.0, 1.0, c);
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a)
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

// ------------------------------------------------------------------- scenes

/// Transient visual effects owned by the game screen.
#[derive(Default)]
pub struct Effects {
    pub particles: Vec<Particle>,
    pub rings: Vec<(Vec2, f32, Color)>,
    pub flares: Vec<(Vec2, f32)>,
}

pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub color: Color,
}

impl Effects {
    pub fn wreck(&mut self, at: Vec2, seed: u32) {
        for i in 0..18 {
            let a = hash(seed * 31 + i) * std::f32::consts::TAU;
            let s = 4.0 + hash(seed * 17 + i * 3) * 14.0;
            let color = if i % 3 == 0 { C_FOAM } else { Color::new(0.55, 0.34, 0.18, 1.0) };
            self.particles.push(Particle { pos: at, vel: vec2(a.cos(), a.sin()) * s, life: 1.2, color });
        }
        self.rings.push((at, 0.0, C_FOAM));
        self.flares.push((at, 0.0));
    }

    pub fn saved(&mut self, at: Vec2) {
        self.rings.push((at, 0.0, C_TRUST));
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.pos += p.vel * dt;
            p.vel *= 1.0 - 2.5 * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
        for r in &mut self.rings {
            r.1 += dt;
        }
        self.rings.retain(|r| r.1 < 1.0);
        for f in &mut self.flares {
            f.1 += dt;
        }
        self.flares.retain(|f| f.1 < 4.0);
    }

    pub fn draw(&self, lit: bool) {
        for p in &self.particles {
            px(p.pos.x, p.pos.y, with_alpha(p.color, (p.life / 1.2).min(1.0) * if lit { 1.0 } else { 0.6 }));
        }
        for &(c, t, col) in &self.rings {
            let r = 2.0 + t * 12.0;
            draw_circle_lines(c.x.floor() + 0.5, c.y.floor() + 0.5, r, 1.0, with_alpha(col, 1.0 - t));
        }
        for &(c, t) in &self.flares {
            // Red distress flare drifting up, visible in the dark.
            let blink = if (t * 6.0) as i32 % 2 == 0 { 1.0 } else { 0.55 };
            let a = (1.0 - t / 4.0) * blink;
            let y = c.y - t * 3.0;
            draw_circle(c.x, y, 2.5, with_alpha(C_WARN, a * 0.25));
            px(c.x, y, with_alpha(Color::new(1.0, 0.5, 0.4, 1.0), a));
        }
    }
}

pub fn draw_land(land: &[(Vec2, f32)], lit: bool, time: f32) {
    let foam_a = 0.55 + 0.25 * (time * 1.7).sin();
    for &(c, r) in land {
        if lit {
            draw_circle(c.x, c.y, r + 1.6, with_alpha(C_FOAM, foam_a));
        } else {
            draw_circle(c.x, c.y, r + 1.2, with_alpha(C_SIL_EDGE, 0.8));
        }
    }
    for &(c, r) in land {
        draw_circle(c.x, c.y, r, if lit { C_GRANITE } else { C_SIL });
    }
    if lit {
        for &(c, r) in land {
            draw_circle(c.x - 0.5, c.y - 1.0, (r - 2.5).max(1.0), C_GRASS);
        }
        // Pines.
        for (i, &(c, r)) in land.iter().enumerate() {
            for k in 0..3u32 {
                let a = hash(i as u32 * 7 + k) * std::f32::consts::TAU;
                let d = hash(i as u32 * 13 + k + 5) * (r - 3.5).max(0.0);
                let p = c + vec2(a.cos(), a.sin()) * d;
                draw_rectangle(p.x.floor(), p.y.floor(), 2.0, 2.0, C_PINE);
                px(p.x, p.y, Color::new(0.2, 0.34, 0.22, 1.0));
            }
        }
    }
}

pub fn draw_harbor(lit: bool, time: f32) {
    // Wooden jetty and a boathouse on the south shore.
    if lit {
        draw_rectangle(95.0, 99.0, 2.0, 12.0, Color::new(0.45, 0.32, 0.20, 1.0));
        for y in (99..111).step_by(2) {
            px(95.0, y as f32, Color::new(0.58, 0.43, 0.27, 1.0));
        }
        draw_rectangle(84.0, 97.0, 5.0, 4.0, Color::new(0.62, 0.20, 0.16, 1.0));
        draw_rectangle(84.0, 96.0, 5.0, 1.0, Color::new(0.30, 0.28, 0.30, 1.0));
    } else {
        draw_rectangle(95.0, 99.0, 2.0, 12.0, C_SIL_EDGE);
    }
    // Harbor lights: always visible.
    let blink = 0.75 + 0.25 * (time * 2.0).sin();
    let green = Color::new(0.35, 1.0, 0.5, blink);
    let red = Color::new(1.0, 0.3, 0.3, blink);
    if !lit {
        draw_circle(96.5, 111.5, 2.5, with_alpha(green, 0.25));
        draw_circle(82.5, 104.5, 2.5, with_alpha(red, 0.25));
    }
    px(96.0, 111.0, green);
    px(82.0, 104.0, red);
}

pub fn draw_rocks(world: &World, time: f32, lit: bool) {
    for (i, r) in world.rocks.iter().enumerate() {
        let (c, rr) = (r.pos, r.r);
        let f = 0.45 + 0.3 * (time * 2.1 + i as f32).sin();
        if lit {
            draw_circle(c.x, c.y, rr + 1.2, with_alpha(C_FOAM, f));
            draw_circle(c.x + 0.6, c.y + 0.6, rr, C_ROCK_LO);
            draw_circle(c.x, c.y, rr - 0.4, C_ROCK);
            draw_circle(c.x - rr * 0.3, c.y - rr * 0.3, (rr * 0.45).max(0.8), C_ROCK_HI);
        } else if !r.fogged {
            // Rocks in clear water show as dark shapes ringed by surf.
            draw_circle(c.x, c.y, rr + 1.4, with_alpha(Color::new(0.50, 0.62, 0.72, 1.0), 0.45 + f * 0.45));
            draw_circle(c.x, c.y, rr, Color::new(0.17, 0.17, 0.21, 1.0));
            draw_circle(c.x - rr * 0.3, c.y - rr * 0.3, (rr * 0.4).max(0.8), Color::new(0.26, 0.26, 0.30, 1.0));
        }
    }
}

/// Soft fog banks; `dense` hides what is underneath (dark pass).
pub fn draw_fog(fog: &[Fog], time: f32, dense: bool) {
    for (i, f) in fog.iter().enumerate() {
        let base = if dense { Color::new(0.30, 0.34, 0.40, 1.0) } else { Color::new(0.75, 0.78, 0.80, 1.0) };
        let a = if dense { 0.32 } else { 0.10 };
        for k in 0..3 {
            let o = vec2((time * 0.3 + i as f32 * 2.0 + k as f32 * 2.1).sin(), (time * 0.23 + k as f32 * 1.7).cos()) * f.r * 0.18;
            for s in [1.0, 0.8, 0.6] {
                draw_circle(f.pos.x + o.x, f.pos.y + o.y, f.r * s, with_alpha(base, a));
            }
        }
    }
}

/// Fog-hidden rocks that were lit recently, drawn faintly on top of the fog.
pub fn draw_remembered(world: &World) {
    for r in world.rocks.iter().filter(|r| r.fogged && r.seen > 0.0) {
        let a = (r.seen / MEMORY_TIME).min(1.0) * 0.8;
        draw_circle_lines(r.pos.x, r.pos.y, r.r + 0.5, 1.0, with_alpha(Color::new(0.85, 0.80, 0.70, 1.0), a));
        draw_circle(r.pos.x, r.pos.y, r.r - 0.5, with_alpha(Color::new(0.10, 0.10, 0.13, 1.0), a));
    }
}

pub fn draw_buoys(routes: &[Vec<Vec2>], time: f32) {
    // Channel markers at each bend; red to port, green to starboard-ish.
    for path in routes {
        for (k, w) in path.windows(3).enumerate() {
            let p = w[1];
            let dir = (w[2] - w[0]).normalize_or_zero();
            let side = vec2(-dir.y, dir.x) * 5.5;
            let bob = ((time * 2.0 + p.x).sin() * 0.6).round();
            let (a, b) = (p + side, p - side);
            let _ = k;
            draw_rectangle(a.x.floor(), a.y.floor() + bob, 1.0, 2.0, Color::new(0.85, 0.2, 0.2, 1.0));
            draw_rectangle(b.x.floor(), b.y.floor() - bob, 1.0, 2.0, Color::new(0.2, 0.7, 0.3, 1.0));
        }
    }
}

pub fn draw_lighthouse(lit: bool, time: f32, beam_angle: f32) {
    let base = vec2(LIGHTHOUSE.x, LIGHTHOUSE.y + 7.0);
    if lit {
        draw_circle(base.x, base.y, 3.2, Color::new(0.30, 0.27, 0.28, 1.0));
        draw_rectangle(88.0, 85.0, 4.0, 7.0, Color::new(0.93, 0.92, 0.88, 1.0));
        draw_rectangle(88.0, 87.0, 4.0, 2.0, Color::new(0.78, 0.18, 0.15, 1.0));
        draw_rectangle(91.0, 85.0, 1.0, 7.0, Color::new(0.70, 0.70, 0.70, 1.0));
        draw_rectangle(87.0, 82.0, 6.0, 1.0, Color::new(0.25, 0.22, 0.24, 1.0));
        draw_rectangle(88.0, 81.0, 4.0, 1.0, Color::new(0.65, 0.15, 0.12, 1.0));
    } else {
        draw_rectangle(88.0, 85.0, 4.0, 7.0, Color::new(0.16, 0.17, 0.22, 1.0));
        draw_rectangle(87.0, 82.0, 6.0, 1.0, Color::new(0.10, 0.10, 0.14, 1.0));
    }
    // Lamp room with a rotating lens glint.
    draw_rectangle(88.0, 83.0, 4.0, 2.0, Color::new(1.0, 0.92, 0.55, 1.0));
    let g = vec2(beam_angle.cos(), beam_angle.sin());
    px(90.0 + g.x * 1.5, 84.0 + g.y * 0.6, WHITE);
    let pulse = 0.5 + 0.1 * (time * 3.0).sin();
    draw_circle(LIGHTHOUSE.x, LIGHTHOUSE.y, 4.0, Color::new(1.0, 0.85, 0.4, if lit { 0.15 } else { pulse * 0.4 }));
}

fn rot(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

pub fn draw_boat(b: &Boat, lit: bool, time: f32) {
    if b.state == BoatState::Wrecked {
        if lit && b.done_t < 30.0 {
            // Broken hull bits.
            let p = b.pos;
            px(p.x - 1.0, p.y, Color::new(0.45, 0.28, 0.16, 1.0));
            px(p.x + 1.0, p.y + 1.0, Color::new(0.45, 0.28, 0.16, 1.0));
            px(p.x, p.y - 1.0, Color::new(0.85, 0.85, 0.80, 1.0));
        }
        return;
    }
    let p = b.pos;
    let f = vec2(1.0, 0.0);
    let h = b.heading;
    if lit {
        // Wake.
        for k in 1..5 {
            let q = p + rot(f * (-3.0 - k as f32 * 1.6), h);
            let a = 0.55 - k as f32 * 0.1;
            px(q.x, q.y, with_alpha(C_FOAM, a));
        }
        // Hull: a chunky pixel boat (7x3) oriented along the heading.
        let hull = Color::new(0.92, 0.90, 0.84, 1.0);
        let deck = Color::new(0.62, 0.42, 0.24, 1.0);
        let stripe = Color::new(0.75, 0.22, 0.18, 1.0);
        for i in -3..=3 {
            let c = p + rot(vec2(i as f32, 0.0), h);
            px(c.x, c.y, if i == 3 { hull } else if i <= -2 { stripe } else { deck });
            if i < 3 {
                let half = if i == 2 { 0.6 } else { 1.0 };
                let l = p + rot(vec2(i as f32, -half), h);
                let r = p + rot(vec2(i as f32, half), h);
                px(l.x, l.y, hull);
                px(r.x, r.y, hull);
            }
        }
        let cab = p + rot(vec2(-1.0, 0.0), h);
        draw_rectangle(cab.x.floor(), cab.y.floor(), 1.0, 1.0, Color::new(0.30, 0.42, 0.60, 1.0));
    }
    let lantern = p + rot(vec2(1.0, 0.0), h);
    let flick = 0.85 + 0.15 * (time * 9.0 + b.id as f32 * 1.7).sin();
    if !lit {
        draw_circle(lantern.x + 0.5, lantern.y + 0.5, 3.5, with_alpha(C_LANTERN, 0.22 * flick));
        draw_circle(lantern.x + 0.5, lantern.y + 0.5, 1.6, with_alpha(C_LANTERN, 0.45 * flick));
    }
    px(lantern.x, lantern.y, with_alpha(C_LANTERN, flick));
}

/// Ring cue: red blinking when an unlit boat is about to hit something,
/// faint gold while a captain is steering in the light.
pub fn draw_status_ring(b: &Boat, time: f32) {
    if b.state != BoatState::Sailing {
        return;
    }
    let n = 20;
    let r = 6.5;
    if b.in_danger() {
        let urgent = b.danger < 2.0;
        let on = (time * if urgent { 8.0 } else { 4.0 }) as i32 % 2 == 0;
        if on {
            for k in 0..n {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                px(b.pos.x + a.cos() * r, b.pos.y + a.sin() * r, C_WARN);
            }
        }
    } else if b.steering() {
        for k in (0..n).step_by(2) {
            let a = k as f32 / n as f32 * std::f32::consts::TAU + time;
            px(b.pos.x + a.cos() * r, b.pos.y + a.sin() * r, with_alpha(C_TRUST, 0.7));
        }
    }
}

pub fn draw_docked(count: usize, lit: bool, time: f32) {
    // Saved boats moored along the jetty.
    for i in 0..count.min(6) {
        let y = 101.0 + i as f32 * 2.0;
        let x = if i % 2 == 0 { 93.0 } else { 98.0 };
        if lit {
            draw_rectangle(x - 1.0, y, 3.0, 1.0, Color::new(0.88, 0.86, 0.80, 1.0));
        }
        let flick = 0.8 + 0.2 * (time * 7.0 + i as f32).sin();
        px(x, y, with_alpha(C_LANTERN, flick * 0.8));
    }
}

/// Rain streaks across the whole render target.
pub fn draw_rain(view: &View, amount: f32, wind: Vec2, time: f32, lit: bool) {
    if amount <= 0.0 {
        return;
    }
    let w = view.rt_w as f32;
    let h = view.rt_h as f32;
    let n = (w * h / 260.0 * amount) as u32;
    let slant = (wind.x * 0.25).clamp(-1.5, 1.5);
    let col = if lit { Color::new(0.88, 0.90, 0.95, 0.55) } else { Color::new(0.50, 0.60, 0.78, 0.42) };
    let fall = 140.0;
    for i in 0..n {
        let speed = fall * (0.8 + 0.4 * hash(i * 3 + 1));
        let x0 = hash(i * 7 + 2) * (w + 20.0);
        let y0 = hash(i * 11 + 3) * h;
        let y = (y0 + time * speed) % (h + 6.0) - 3.0;
        let x = (x0 + y * slant * 0.5 + time * wind.x * 3.0).rem_euclid(w + 20.0) - 10.0;
        let p = view.origin + vec2(x.floor(), y.floor());
        px(p.x, p.y, col);
        px(p.x, p.y + 1.0, col);
        px(p.x - slant.round(), p.y + 2.0, with_alpha(col, 0.5));
    }
}

pub fn draw_world_lit(world: &World, fx: &Effects, view: &View, time: f32, rings: bool) {
    let n = &world.night;
    draw_rocks(world, time, true);
    draw_land(&n.land, true, time);
    draw_harbor(true, time);
    draw_buoys(&n.routes, time);
    draw_docked(world.home, true, time);
    for b in &world.boats {
        if b.state != BoatState::Home {
            draw_boat(b, true, time);
        }
    }
    draw_lighthouse(true, time, world.beam_angle);
    draw_fog(&world.fog, time, false);
    fx.draw(true);
    draw_rain(view, n.rain, n.current, time, true);
    if rings {
        for b in &world.boats {
            draw_status_ring(b, time);
        }
    }
}

pub fn draw_world_dark(world: &World, fx: &Effects, view: &View, time: f32, rings: bool) {
    let n = &world.night;
    draw_rocks(world, time, false);
    draw_land(&n.land, false, time);
    draw_harbor(false, time);
    draw_docked(world.home, false, time);
    draw_fog(&world.fog, time, true);
    draw_remembered(world);
    for b in &world.boats {
        if b.state != BoatState::Home {
            draw_boat(b, false, time);
        }
    }
    draw_lighthouse(false, time, world.beam_angle);
    fx.draw(false);
    draw_rain(view, n.rain, n.current, time, false);
    if rings {
        for b in &world.boats {
            draw_status_ring(b, time);
        }
    }
}
