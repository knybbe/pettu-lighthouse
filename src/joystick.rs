//! On-screen touch joystick for aiming the beam.
//!
//! Absolute aiming: the stick's direction is the beam's target direction.
//! The beam still turns toward it with its normal top speed and inertia.
//! Inside the dead zone (20 % of the radius) the last direction is kept, and
//! after release the beam finishes turning to the last direction and stops.

use macroquad::prelude::*;

pub const SIDE_KEY: &str = "pettu-lighthouse-joystick-side";
/// Fraction of the base radius that counts as "centred".
pub const DEAD_ZONE: f32 = 0.2;
/// Touches that start within this multiple of the radius grab the stick.
pub const HIT_SCALE: f32 = 1.25;
/// Distance from the canvas edges in CSS px. The canvas already sits inside
/// the `env(safe-area-inset-*)` padding of `#wrap`, so this margin is on top
/// of the safe area.
pub const MARGIN: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn parse(s: &str) -> Side {
        if s.trim().eq_ignore_ascii_case("left") {
            Side::Left
        } else {
            Side::Right
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
    pub fn flip(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

pub struct Joystick {
    pub side: Side,
    pub visible: bool,
    pub centre: Vec2,
    pub radius: f32,
    /// Knob offset from the centre, clamped to `radius`.
    pub knob: Vec2,
    /// Touch id currently driving the stick.
    pub touch: Option<u64>,
    /// Last direction (screen/world angle, radians) chosen outside the dead zone.
    pub target: Option<f32>,
}

impl Joystick {
    pub fn new(side: Side) -> Joystick {
        Joystick { side, visible: false, centre: Vec2::ZERO, radius: 58.0, knob: Vec2::ZERO, touch: None, target: None }
    }

    /// Base radius for a UI scale `k` (56–64 CSS px).
    pub fn radius_for(k: f32) -> f32 {
        (58.0 * k).clamp(56.0, 64.0)
    }

    /// Place the stick in the bottom corner of `area` (CSS px).
    pub fn layout(&mut self, area: Rect, k: f32) {
        self.radius = Self::radius_for(k);
        let r = self.radius;
        let cy = area.bottom() - MARGIN - r;
        let cx = match self.side {
            Side::Left => area.x + MARGIN + r,
            Side::Right => area.right() - MARGIN - r,
        };
        self.centre = vec2(cx, cy);
    }

    /// Screen rect covered by the base (for overlap avoidance).
    pub fn rect(&self) -> Rect {
        let r = self.radius;
        Rect::new(self.centre.x - r, self.centre.y - r, r * 2.0, r * 2.0)
    }

    pub fn hit(&self, p: Vec2) -> bool {
        self.visible && p.distance(self.centre) <= self.radius * HIT_SCALE
    }

    /// Hide the stick and drop any grab (the target direction is kept).
    pub fn hide(&mut self) {
        self.visible = false;
        self.touch = None;
        self.knob = Vec2::ZERO;
    }

    /// Forget the aim (new level, keyboard took over).
    pub fn reset_aim(&mut self) {
        self.target = None;
    }

    fn drag(&mut self, p: Vec2) {
        let d = p - self.centre;
        self.knob = d.clamp_length_max(self.radius);
        if d.length() > self.radius * DEAD_ZONE {
            self.target = Some(d.y.atan2(d.x));
        }
    }

    /// A touch started. Returns true when the stick claimed it.
    pub fn touch_start(&mut self, id: u64, p: Vec2) -> bool {
        if self.touch.is_some() || !self.hit(p) {
            return false;
        }
        self.touch = Some(id);
        self.drag(p);
        true
    }

    /// Returns true when `id` belongs to the stick.
    pub fn touch_move(&mut self, id: u64, p: Vec2) -> bool {
        if self.touch != Some(id) {
            return false;
        }
        self.drag(p);
        true
    }

    /// Returns true when `id` belonged to the stick.
    pub fn touch_end(&mut self, id: u64, p: Vec2) -> bool {
        if self.touch != Some(id) {
            return false;
        }
        self.drag(p);
        self.touch = None;
        self.knob = Vec2::ZERO;
        true
    }

    pub fn active(&self) -> bool {
        self.touch.is_some()
    }

    pub fn draw(&self, beam_angle: f32) {
        if !self.visible {
            return;
        }
        let c = self.centre;
        let r = self.radius;
        let on = self.active();
        let lamp = Color::new(1.0, 0.82, 0.38, 1.0);
        let a = if on { 0.85 } else { 0.42 };
        // Dark well + warm ring.
        draw_circle(c.x, c.y, r, Color::new(0.01, 0.03, 0.08, if on { 0.38 } else { 0.24 }));
        draw_circle_lines(c.x, c.y, r, 3.0, Color::new(lamp.r, lamp.g, lamp.b, a));
        draw_circle_lines(c.x, c.y, r * DEAD_ZONE, 1.5, Color::new(lamp.r, lamp.g, lamp.b, a * 0.45));
        // Pixel ticks at N/E/S/W.
        for i in 0..4 {
            let t = i as f32 * std::f32::consts::FRAC_PI_2;
            let p = c + vec2(t.cos(), t.sin()) * (r - 9.0);
            draw_rectangle((p.x - 2.0).round(), (p.y - 2.0).round(), 4.0, 4.0, Color::new(lamp.r, lamp.g, lamp.b, a * 0.6));
        }
        // Beam direction marker on the rim.
        let bp = c + vec2(beam_angle.cos(), beam_angle.sin()) * r;
        draw_circle(bp.x, bp.y, 4.0, Color::new(1.0, 0.95, 0.75, a));
        // Knob.
        let k = c + self.knob;
        let kr = r * 0.5;
        draw_circle(k.x, k.y, kr, Color::new(lamp.r, lamp.g, lamp.b, if on { 0.62 } else { 0.32 }));
        draw_circle_lines(k.x, k.y, kr, 2.0, Color::new(1.0, 0.93, 0.7, if on { 0.95 } else { 0.5 }));
        draw_circle(k.x, k.y, kr * 0.35, Color::new(1.0, 0.95, 0.8, if on { 0.9 } else { 0.45 }));
    }

    /// Debug telemetry fragment.
    pub fn json(&self) -> String {
        format!(
            r#"{{"side":"{}","visible":{},"cx":{:.1},"cy":{:.1},"r":{:.1},"knob":[{:.1},{:.1}],"active":{},"target":{}}}"#,
            self.side.name(),
            self.visible,
            self.centre.x,
            self.centre.y,
            self.radius,
            self.knob.x,
            self.knob.y,
            self.active(),
            self.target.map(|t| format!("{t:.3}")).unwrap_or_else(|| "null".to_string())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick(side: Side) -> Joystick {
        let mut j = Joystick::new(side);
        j.layout(Rect::new(0.0, 0.0, 412.0, 915.0), 1.03);
        j.visible = true;
        j
    }

    #[test]
    fn layout_corners_and_size() {
        let r = stick(Side::Right);
        assert!((56.0..=64.0).contains(&r.radius));
        assert!((r.centre.x + r.radius - (412.0 - MARGIN)).abs() < 0.01);
        assert!((r.centre.y + r.radius - (915.0 - MARGIN)).abs() < 0.01);
        let l = stick(Side::Left);
        assert!((l.centre.x - l.radius - MARGIN).abs() < 0.01);
        let mut side = Joystick::new(Side::Left);
        side.layout(Rect::new(70.0, 0.0, 774.0, 390.0), 1.0);
        assert!(side.rect().x >= 70.0 + MARGIN - 0.01, "left stick must clear the HUD column");
    }

    #[test]
    fn absolute_aim_dead_zone_and_clamp() {
        let mut j = stick(Side::Right);
        let c = j.centre;
        assert!(j.touch_start(7, c));
        assert_eq!(j.target, None, "centre press keeps no direction");
        j.touch_move(7, c + vec2(0.0, -40.0));
        let up = j.target.unwrap();
        assert!((up + std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        // Inside the dead zone: direction kept.
        j.touch_move(7, c + vec2(3.0, 2.0));
        assert_eq!(j.target, Some(up));
        // Following the finger outside the base clamps the knob.
        j.touch_move(7, c + vec2(500.0, 0.0));
        assert!((j.knob.length() - j.radius).abs() < 0.01);
        assert!(j.target.unwrap().abs() < 1e-4);
        assert!(j.touch_end(7, c + vec2(500.0, 0.0)));
        assert!(!j.active());
        assert_eq!(j.knob, Vec2::ZERO);
        assert!(j.target.is_some(), "release keeps the last direction");
    }

    #[test]
    fn only_touches_starting_on_the_stick_count() {
        let mut j = stick(Side::Right);
        assert!(!j.touch_start(1, vec2(206.0, 450.0)), "centre-screen touch must not grab");
        assert!(!j.touch_move(1, j.centre));
        assert_eq!(j.target, None);
        // Forgiving hit area (1.2x radius).
        let edge = j.centre + vec2(-j.radius * 1.2, 0.0);
        assert!(j.touch_start(2, edge));
        // A second finger can't steal it.
        assert!(!j.touch_start(3, j.centre));
        assert!(!j.touch_end(3, j.centre));
        assert!(j.active());
        j.hide();
        assert!(!j.touch_start(4, j.centre), "hidden stick ignores touches");
    }

    #[test]
    fn side_parse() {
        assert_eq!(Side::parse("left"), Side::Left);
        assert_eq!(Side::parse("right"), Side::Right);
        assert_eq!(Side::parse(""), Side::Right);
        assert_eq!(Side::Right.flip(), Side::Left);
    }
}
