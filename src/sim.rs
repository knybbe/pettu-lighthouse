//! Deterministic night simulation: tap-to-aim beam, lamp oil, fog banks,
//! boats that steer only while lit, keeper upgrades. No rendering or platform
//! code in here so it can be unit tested natively.

use crate::nights::{Night, HARBOR, LIGHTHOUSE};
use macroquad::math::{vec2, Vec2};
use std::f32::consts::{PI, TAU};

pub const BOAT_SPEED: f32 = 7.0;
pub const DARK_SPEED_FACTOR: f32 = 0.8;
pub const BOAT_TURN_RATE: f32 = 2.0;
pub const BOAT_RADIUS: f32 = 2.0;
pub const WAYPOINT_RADIUS: f32 = 6.0;
pub const HARBOR_RADIUS: f32 = 5.0;
/// Seconds a captain keeps steering after the light leaves them.
pub const LIGHT_GRACE: f32 = 0.6;
/// A freshly arrived boat steers on its own for a moment.
pub const SPAWN_GRACE: f32 = 2.5;
/// Look-ahead for the "about to hit a rock" warning.
pub const DANGER_HORIZON: f32 = 5.0;
/// How long a fog-hidden rock stays remembered after being lit.
pub const MEMORY_TIME: f32 = 4.0;
pub const FLASH_TIME: f32 = 0.3;
/// Fraction of the current that still pushes a steered boat.
pub const LIT_CURRENT: f32 = 0.15;
pub const BOUNDS_MIN: f32 = -26.0;
pub const BOUNDS_MAX: f32 = 206.0;
/// Second lens: weaker, parked beam.
pub const LENS_HALF: f32 = 0.13;
pub const LENS_RANGE: f32 = 105.0;
pub const LENS_BURN: f32 = 0.25;
pub const HORN_TIME: f32 = 4.0;
pub const HORN_SLOW: f32 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BeamMode {
    /// Thin, long reach, cheap.
    Narrow,
    /// Wide cone, short reach, burns about twice as much.
    Wide,
}

impl BeamMode {
    pub fn half_width(self) -> f32 {
        match self {
            BeamMode::Narrow => 0.15,
            BeamMode::Wide => 0.46,
        }
    }
    pub fn range(self) -> f32 {
        match self {
            BeamMode::Narrow => 150.0,
            BeamMode::Wide => 74.0,
        }
    }
    /// Oil per second.
    pub fn burn(self) -> f32 {
        match self {
            BeamMode::Narrow => 0.6,
            BeamMode::Wide => 1.35,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            BeamMode::Narrow => "narrow",
            BeamMode::Wide => "wide",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Aim {
    None,
    Point(Vec2),
    Boat(usize),
}

/// Keeper upgrades picked between nights.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Upgrade {
    Tank,
    Turn,
    Foghorn,
    Lens,
    Glow,
    Steering,
    Wick,
}

pub const ALL_UPGRADES: [Upgrade; 7] =
    [Upgrade::Tank, Upgrade::Turn, Upgrade::Foghorn, Upgrade::Lens, Upgrade::Glow, Upgrade::Steering, Upgrade::Wick];

impl Upgrade {
    pub fn id(self) -> &'static str {
        match self {
            Upgrade::Tank => "tank",
            Upgrade::Turn => "turn",
            Upgrade::Foghorn => "foghorn",
            Upgrade::Lens => "lens",
            Upgrade::Glow => "glow",
            Upgrade::Steering => "steering",
            Upgrade::Wick => "wick",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Upgrade::Tank => "Bigger oil tank",
            Upgrade::Turn => "Oiled gears",
            Upgrade::Foghorn => "Foghorn",
            Upgrade::Lens => "Second lens",
            Upgrade::Glow => "Harbour lanterns",
            Upgrade::Steering => "Trusted captains",
            Upgrade::Wick => "Clean wick",
        }
    }
    pub fn desc(self) -> &'static str {
        match self {
            Upgrade::Tank => "+35% lamp oil every night",
            Upgrade::Turn => "The beam swings 40% faster",
            Upgrade::Foghorn => "Button: slow all boats for 4 s",
            Upgrade::Lens => "Park a weaker 2nd beam on a spot",
            Upgrade::Glow => "Wider safe light around the harbour",
            Upgrade::Steering => "Lit boats turn and sail faster",
            Upgrade::Wick => "The lamp burns 25% less oil",
        }
    }
    fn max(self) -> u8 {
        match self {
            Upgrade::Lens => 1,
            Upgrade::Foghorn | Upgrade::Glow | Upgrade::Steering | Upgrade::Wick | Upgrade::Turn => 2,
            Upgrade::Tank => 3,
        }
    }
}

/// Keeper stats, modified by upgrades.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    pub levels: [u8; 7],
}


impl Stats {
    pub fn level(&self, u: Upgrade) -> u8 {
        self.levels[ALL_UPGRADES.iter().position(|&x| x == u).unwrap()]
    }
    pub fn can_take(&self, u: Upgrade) -> bool {
        self.level(u) < u.max()
    }
    pub fn apply(&mut self, u: Upgrade) {
        let i = ALL_UPGRADES.iter().position(|&x| x == u).unwrap();
        self.levels[i] = (self.levels[i] + 1).min(u.max());
    }
    pub fn tank(&self) -> f32 {
        120.0 * (1.0 + 0.35 * self.level(Upgrade::Tank) as f32)
    }
    /// Beam turn speed in rad/s.
    pub fn turn_speed(&self) -> f32 {
        1.7 * (1.0 + 0.4 * self.level(Upgrade::Turn) as f32)
    }
    pub fn glow(&self) -> f32 {
        20.0 * (1.0 + 0.3 * self.level(Upgrade::Glow) as f32)
    }
    pub fn steer(&self) -> f32 {
        1.0 + 0.35 * self.level(Upgrade::Steering) as f32
    }
    pub fn burn_mul(&self) -> f32 {
        1.0 - 0.25 * self.level(Upgrade::Wick) as f32
    }
    pub fn has_horn(&self) -> bool {
        self.level(Upgrade::Foghorn) > 0
    }
    pub fn horn_cooldown(&self) -> f32 {
        if self.level(Upgrade::Foghorn) >= 2 {
            12.0
        } else {
            20.0
        }
    }
    pub fn has_lens(&self) -> bool {
        self.level(Upgrade::Lens) > 0
    }
    /// Three distinct upgrade offers, deterministic in `seed`.
    pub fn offers(&self, seed: u32) -> Vec<Upgrade> {
        let mut pool: Vec<Upgrade> = ALL_UPGRADES.iter().copied().filter(|&u| self.can_take(u)).collect();
        let mut rng = Rng::new(seed);
        let mut out = Vec::new();
        while out.len() < 3 && !pool.is_empty() {
            let i = (rng.next_f32() * pool.len() as f32) as usize % pool.len();
            out.push(pool.remove(i));
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    pub pos: Vec2,
    pub vel: Vec2,
    pub r: f32,
}

impl Fog {
    /// Fog density 0..1 at `p`.
    pub fn cover(&self, p: Vec2) -> f32 {
        let d = (p - self.pos).length() / self.r;
        (1.0 - (d - 0.6) / 0.4).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rock {
    pub pos: Vec2,
    pub r: f32,
    /// Under a fog bank right now.
    pub fogged: bool,
    /// Remaining "remembered" time after being lit.
    pub seen: f32,
}

impl Rock {
    pub fn visible(&self) -> bool {
        !self.fogged || self.seen > 0.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoatState {
    Sailing,
    Home,
    Wrecked,
}

#[derive(Clone, Debug)]
pub struct Boat {
    pub id: usize,
    pub route: usize,
    pub pos: Vec2,
    pub heading: f32,
    pub wp: usize,
    pub state: BoatState,
    pub lit: bool,
    /// Steering time left (light grace / spawn grace).
    pub steer_t: f32,
    pub done_t: f32,
    /// Seconds until it hits something if it keeps drifting (INFINITY = safe).
    pub danger: f32,
}

impl Boat {
    pub fn steering(&self) -> bool {
        self.steer_t > 0.0
    }
    pub fn in_danger(&self) -> bool {
        self.state == BoatState::Sailing && self.danger < DANGER_HORIZON
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    Spawn(usize),
    Home(usize),
    Wreck(usize, Vec2),
    Lost(usize),
    Flash,
    OilOut,
    Horn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Playing,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoseReason {
    Wrecks,
    Dawn,
}

pub fn wrap_angle(a: f32) -> f32 {
    let mut a = (a + PI) % TAU;
    if a < 0.0 {
        a += TAU;
    }
    a - PI
}

fn angle_to(p: Vec2) -> f32 {
    let d = p - LIGHTHOUSE;
    d.y.atan2(d.x)
}

/// Is `p` inside a cone from the lighthouse?
pub fn in_cone(p: Vec2, angle: f32, half: f32, range: f32, slack_r: f32) -> bool {
    let d = p - LIGHTHOUSE;
    let dist = d.length();
    if dist > range + slack_r {
        return false;
    }
    let slack = (slack_r * 1.2 / dist.max(1.0)).min(0.25);
    wrap_angle(d.y.atan2(d.x) - angle).abs() <= half + slack
}

/// Small deterministic PRNG so nights replay identically.
#[derive(Clone)]
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(2654435761).wrapping_add(0x9E3779B9) | 1)
    }
    pub fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next_f32()
    }
}

pub struct World {
    pub night: Night,
    pub stats: Stats,
    pub time: f32,
    pub beam_angle: f32,
    pub mode: BeamMode,
    pub lamp_on: bool,
    pub aim: Aim,
    pub lens_angle: Option<f32>,
    pub oil: f32,
    pub boats: Vec<Boat>,
    pub rocks: Vec<Rock>,
    pub fog: Vec<Fog>,
    pub home: usize,
    pub wrecks: usize,
    pub streak: usize,
    pub score: u32,
    pub horn_t: f32,
    pub horn_cd: f32,
    pub flash: f32,
    next_flash: f32,
    next_spawn: f32,
    spawned: usize,
    last_route: usize,
    rng: Rng,
    pub outcome: Outcome,
    pub lose_reason: Option<LoseReason>,
    /// Per-boat result in arrival order (true = home).
    pub results: Vec<bool>,
}

impl World {
    pub fn new(night: Night, stats: Stats) -> Self {
        let mut rng = Rng::new(night.seed ^ 0x5bd1_e995);
        let next_flash = night.lightning.map(|(a, b)| rng.range(a, b) * 0.6).unwrap_or(f32::INFINITY);
        let rocks = night.rocks.iter().map(|&(pos, r)| Rock { pos, r, fogged: false, seen: 0.0 }).collect();
        World {
            beam_angle: night.start_angle,
            fog: night.fog.clone(),
            oil: stats.tank() + night.oil_bonus,
            stats,
            time: 0.0,
            mode: BeamMode::Narrow,
            lamp_on: true,
            aim: Aim::None,
            lens_angle: None,
            boats: Vec::new(),
            rocks,
            home: 0,
            wrecks: 0,
            streak: 0,
            score: 0,
            horn_t: 0.0,
            horn_cd: 0.0,
            flash: 0.0,
            next_flash,
            next_spawn: 0.8,
            spawned: 0,
            last_route: usize::MAX,
            rng,
            outcome: Outcome::Playing,
            lose_reason: None,
            results: Vec::new(),
            night,
        }
    }

    pub fn beam_on(&self) -> bool {
        self.lamp_on && self.oil > 0.0
    }

    pub fn beam_half(&self) -> f32 {
        self.mode.half_width()
    }

    pub fn beam_range(&self) -> f32 {
        if self.beam_on() {
            self.mode.range()
        } else {
            0.0
        }
    }

    pub fn glow_radius(&self) -> f32 {
        self.stats.glow()
    }

    pub fn tank(&self) -> f32 {
        self.stats.tank() + self.night.oil_bonus
    }

    pub fn burn_rate(&self) -> f32 {
        let mut b = 0.0;
        if self.lamp_on {
            b += self.mode.burn();
        }
        if self.lens_angle.is_some() {
            b += LENS_BURN;
        }
        b * self.stats.burn_mul()
    }

    pub fn lens_lit(&self, p: Vec2, slack: f32) -> bool {
        self.oil > 0.0 && self.lens_angle.is_some_and(|a| in_cone(p, a, LENS_HALF, LENS_RANGE, slack))
    }

    pub fn beam_lights(&self, p: Vec2, slack: f32) -> bool {
        self.beam_on() && in_cone(p, self.beam_angle, self.beam_half(), self.mode.range(), slack)
    }

    pub fn is_lit(&self, p: Vec2) -> bool {
        self.flash > 0.0
            || (p - LIGHTHOUSE).length() < self.glow_radius()
            || self.beam_lights(p, BOAT_RADIUS)
            || self.lens_lit(p, BOAT_RADIUS)
    }

    pub fn fog_cover(&self, p: Vec2) -> f32 {
        self.fog.iter().map(|f| f.cover(p)).fold(0.0, f32::max)
    }

    pub fn boat(&self, id: usize) -> Option<&Boat> {
        self.boats.iter().find(|b| b.id == id && b.state == BoatState::Sailing)
    }

    pub fn sailing(&self) -> impl Iterator<Item = &Boat> {
        self.boats.iter().filter(|b| b.state == BoatState::Sailing)
    }

    /// Aim at a boat (locks on) or a sea point; turns the lamp back on.
    pub fn set_aim(&mut self, aim: Aim) {
        self.aim = aim;
        if self.oil > 0.0 {
            self.lamp_on = true;
        }
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            BeamMode::Narrow => BeamMode::Wide,
            BeamMode::Wide => BeamMode::Narrow,
        };
    }

    pub fn toggle_lamp(&mut self) {
        self.lamp_on = !self.lamp_on;
    }

    pub fn horn_ready(&self) -> bool {
        self.stats.has_horn() && self.horn_cd <= 0.0
    }

    pub fn foghorn(&mut self, events: &mut Vec<SimEvent>) -> bool {
        if !self.horn_ready() || self.outcome != Outcome::Playing {
            return false;
        }
        self.horn_t = HORN_TIME;
        self.horn_cd = self.stats.horn_cooldown();
        events.push(SimEvent::Horn);
        true
    }

    /// Park the second lens where the main beam points (or unpark it there).
    pub fn park_lens(&mut self) -> bool {
        if !self.stats.has_lens() {
            return false;
        }
        match self.lens_angle {
            Some(a) if wrap_angle(a - self.beam_angle).abs() < 0.08 => self.lens_angle = None,
            _ => self.lens_angle = Some(self.beam_angle),
        }
        true
    }

    fn target_angle(&mut self) -> Option<f32> {
        match self.aim {
            Aim::None => None,
            Aim::Point(p) => Some(angle_to(p)),
            Aim::Boat(id) => match self.boat(id) {
                Some(b) => Some(angle_to(b.pos + vec2(b.heading.cos(), b.heading.sin()) * 2.0)),
                None => {
                    self.aim = Aim::None;
                    None
                }
            },
        }
    }

    fn hits(&self, p: Vec2) -> bool {
        self.rocks.iter().any(|r| (p - r.pos).length() < r.r + BOAT_RADIUS)
            || self.night.land.iter().any(|&(c, r)| (p - c).length() < r + BOAT_RADIUS)
    }

    fn out_of_bounds(p: Vec2) -> bool {
        p.x < BOUNDS_MIN || p.y < BOUNDS_MIN || p.x > BOUNDS_MAX || p.y > BOUNDS_MAX
    }

    fn spawn(&mut self, events: &mut Vec<SimEvent>) {
        let n = self.night.routes.len();
        let mut ri = (self.rng.next_f32() * n as f32) as usize % n;
        if ri == self.last_route && n > 1 {
            ri = (ri + 1) % n;
        }
        self.last_route = ri;
        let path = &self.night.routes[ri];
        let d = path[1] - path[0];
        let id = self.spawned;
        self.boats.push(Boat {
            id,
            route: ri,
            pos: path[0],
            heading: d.y.atan2(d.x),
            wp: 1,
            state: BoatState::Sailing,
            lit: false,
            steer_t: SPAWN_GRACE,
            done_t: 0.0,
            danger: f32::INFINITY,
        });
        self.results.push(false);
        self.spawned += 1;
        events.push(SimEvent::Spawn(id));
    }

    /// Seconds until a drifting boat hits something (INFINITY if not within the horizon).
    fn drift_danger(&self, b: &Boat, speed_mul: f32) -> f32 {
        let boat_v = BOAT_SPEED * self.night.speed_mul * DARK_SPEED_FACTOR;
        let v = vec2(b.heading.cos(), b.heading.sin()) * boat_v + self.night.current;
        let v = v * speed_mul;
        let mut p = b.pos;
        let step = 0.2;
        let mut t = 0.0;
        while t < DANGER_HORIZON {
            p += v * step;
            t += step;
            if (p - HARBOR).length() < HARBOR_RADIUS {
                return f32::INFINITY;
            }
            if self.hits(p) || Self::out_of_bounds(p) {
                return t;
            }
        }
        f32::INFINITY
    }

    /// Heading toward `want` that avoids rocks the captain can see.
    fn avoid(&self, pos: Vec2, want: f32, look: f32) -> f32 {
        let blocked = |h: f32| {
            let dir = vec2(h.cos(), h.sin());
            self.rocks.iter().filter(|r| r.visible() || self.is_lit(r.pos)).any(|r| {
                let rel = r.pos - pos;
                let along = rel.dot(dir);
                along > 0.0 && along < look + r.r && (rel - dir * along).length() < r.r + BOAT_RADIUS + 1.2
            }) || self.night.land.iter().any(|&(c, r)| {
                let rel = c - pos;
                let along = rel.dot(dir);
                along > 0.0 && along < look * 0.6 + r && (rel - dir * along).length() < r + BOAT_RADIUS + 0.5 && (c - HARBOR).length() > r + 4.0
            })
        };
        if !blocked(want) {
            return want;
        }
        for k in 1..=6 {
            let off = k as f32 * 0.25;
            for h in [want + off, want - off] {
                if !blocked(h) {
                    return h;
                }
            }
        }
        want
    }

    pub fn update(&mut self, dt: f32, events: &mut Vec<SimEvent>) {
        // The beam keeps turning even after the night ends (nice for the panels).
        if let Some(t) = self.target_angle() {
            let diff = wrap_angle(t - self.beam_angle);
            let max = self.stats.turn_speed() * dt;
            self.beam_angle = wrap_angle(self.beam_angle + diff.clamp(-max, max));
        }
        if self.outcome != Outcome::Playing {
            for b in &mut self.boats {
                b.done_t += dt;
            }
            self.flash = (self.flash - dt).max(0.0);
            return;
        }
        self.time += dt;

        // Oil.
        if self.oil > 0.0 {
            self.oil -= self.burn_rate() * dt;
            if self.oil <= 0.0 {
                self.oil = 0.0;
                self.lens_angle = None;
                events.push(SimEvent::OilOut);
            }
        }
        self.horn_t = (self.horn_t - dt).max(0.0);
        self.horn_cd = (self.horn_cd - dt).max(0.0);

        // Lightning.
        self.flash = (self.flash - dt).max(0.0);
        if self.time >= self.next_flash {
            self.flash = FLASH_TIME;
            events.push(SimEvent::Flash);
            if let Some((a, b)) = self.night.lightning {
                self.next_flash = self.time + self.rng.range(a, b);
            }
        }

        // Fog drifts and wraps around the sea.
        for f in &mut self.fog {
            f.pos += f.vel * dt;
            let span = BOUNDS_MAX - BOUNDS_MIN;
            if f.pos.x < BOUNDS_MIN {
                f.pos.x += span;
            } else if f.pos.x > BOUNDS_MAX {
                f.pos.x -= span;
            }
            if f.pos.y < BOUNDS_MIN {
                f.pos.y += span;
            } else if f.pos.y > BOUNDS_MAX {
                f.pos.y -= span;
            }
        }
        for i in 0..self.rocks.len() {
            let p = self.rocks[i].pos;
            let r = self.rocks[i].r;
            let fogged = self.fog_cover(p) > 0.35;
            let lit = self.flash > 0.0 || self.beam_lights(p, r) || self.lens_lit(p, r) || (p - LIGHTHOUSE).length() < self.glow_radius();
            let rock = &mut self.rocks[i];
            rock.fogged = fogged;
            rock.seen = if lit { MEMORY_TIME } else { (rock.seen - dt).max(0.0) };
        }

        // Arrivals: 2-4 boats compete for the beam.
        let sailing = self.sailing().count();
        if sailing < self.night.max_boats && (self.time >= self.next_spawn || (sailing < 2 && self.time + 3.5 >= self.next_spawn)) {
            self.spawn(events);
            self.next_spawn = self.time + self.night.spawn_every * self.rng.range(0.8, 1.2);
        }

        let current = self.night.current;
        let horn = if self.horn_t > 0.0 { HORN_SLOW } else { 1.0 };
        let steer = self.stats.steer();
        for i in 0..self.boats.len() {
            if self.boats[i].state != BoatState::Sailing {
                self.boats[i].done_t += dt;
                continue;
            }
            let lit = self.is_lit(self.boats[i].pos);
            {
                let b = &mut self.boats[i];
                b.lit = lit;
                b.steer_t = if lit { b.steer_t.max(LIGHT_GRACE) } else { (b.steer_t - dt).max(0.0) };
            }
            let b = self.boats[i].clone();
            let path = &self.night.routes[b.route];
            let mut wp = b.wp;
            // Skip waypoints the boat has already passed.
            while wp + 1 < path.len() {
                let a = path[wp - 1];
                let w = path[wp];
                let past = (b.pos - a).dot(w - a) >= (w - a).length_squared();
                if (b.pos - w).length() < WAYPOINT_RADIUS || past {
                    wp += 1;
                } else {
                    break;
                }
            }
            let mut heading = b.heading;
            let base_speed = BOAT_SPEED * self.night.speed_mul;
            let (speed, drift) = if b.steering() {
                let to = path[wp] - b.pos;
                let want = self.avoid(b.pos, to.y.atan2(to.x), 12.0);
                let diff = wrap_angle(want - heading);
                let max_turn = BOAT_TURN_RATE * steer * dt;
                heading = wrap_angle(heading + diff.clamp(-max_turn, max_turn));
                let s = base_speed * (1.0 + 0.1 * (steer - 1.0) / 0.35) * (1.0 - 0.5 * diff.abs() / PI);
                (s, current * LIT_CURRENT)
            } else {
                (base_speed * DARK_SPEED_FACTOR, current)
            };
            let pos = b.pos + (vec2(heading.cos(), heading.sin()) * speed + drift) * horn * dt;
            let danger = if b.steering() { f32::INFINITY } else { self.drift_danger(&Boat { pos, heading, ..b.clone() }, horn) };
            let hit = self.hits(pos);
            let lost = Self::out_of_bounds(pos);
            let home = (pos - HARBOR).length() < HARBOR_RADIUS;
            let bm = &mut self.boats[i];
            bm.pos = pos;
            bm.heading = heading;
            bm.wp = wp;
            bm.danger = danger;
            if home {
                bm.state = BoatState::Home;
                self.home += 1;
                self.streak += 1;
                self.score += 100 + 25 * (self.streak as u32 - 1).min(8);
                self.results[bm.id] = true;
                events.push(SimEvent::Home(bm.id));
            } else if hit || lost {
                bm.state = BoatState::Wrecked;
                self.wrecks += 1;
                self.streak = 0;
                events.push(if hit { SimEvent::Wreck(bm.id, pos) } else { SimEvent::Lost(bm.id) });
            }
        }

        if self.home >= self.night.goal {
            self.outcome = Outcome::Won;
            if self.wrecks == 0 {
                self.score += 300;
            }
            self.score += (self.oil * 2.0).round() as u32;
        } else if self.wrecks >= self.night.wreck_limit {
            self.outcome = Outcome::Lost;
            self.lose_reason = Some(LoseReason::Wrecks);
        } else if self.time >= self.night.dawn {
            self.outcome = Outcome::Lost;
            self.lose_reason = Some(LoseReason::Dawn);
        }
    }

    /// Stars for a won night: 3 = no wrecks, 2 = one, 1 otherwise.
    pub fn stars(&self) -> u8 {
        match (self.outcome, self.wrecks) {
            (Outcome::Won, 0) => 3,
            (Outcome::Won, 1) => 2,
            (Outcome::Won, _) => 1,
            _ => 0,
        }
    }

    /// Candidate keyboard targets: sailing boats in arrival order.
    pub fn target_ids(&self) -> Vec<usize> {
        self.sailing().map(|b| b.id).collect()
    }
}

/// A simple keeper bot (title demo, tests, night validation): taps the boat
/// that needs light most, like a human would every half second.
pub struct Keeper {
    next: f32,
    pub react: f32,
}

impl Default for Keeper {
    fn default() -> Self {
        Keeper { next: 0.0, react: 0.45 }
    }
}

impl Keeper {
    pub fn act(&mut self, w: &mut World) {
        if w.time < self.next || w.outcome != Outcome::Playing {
            return;
        }
        self.next = w.time + self.react;
        let glow = w.glow_radius();
        let cands: Vec<&Boat> = w.sailing().filter(|b| (b.pos - LIGHTHOUSE).length() > glow - 2.0).collect();
        if cands.is_empty() {
            if w.lamp_on && w.sailing().count() == 0 {
                w.lamp_on = false;
            }
            return;
        }
        let current = match w.aim {
            Aim::Boat(id) => cands.iter().find(|b| b.id == id).copied(),
            _ => None,
        };
        let neediest = cands
            .iter()
            .min_by(|a, b| {
                let ka = if a.lit { 99.0 } else { a.danger.min(20.0) - a.steer_t };
                let kb = if b.lit { 99.0 } else { b.danger.min(20.0) - b.steer_t };
                ka.partial_cmp(&kb).unwrap()
            })
            .copied();
        let pick = match (current, neediest) {
            (Some(c), Some(n)) if n.id != c.id && n.danger < 2.5 && !c.in_danger() && (c.pos - HARBOR).length() < 60.0 => n,
            (Some(c), _) => c,
            (None, Some(n)) => n,
            (None, None) => return,
        };
        let (pick_id, pick_pos) = (pick.id, pick.pos);
        if w.aim != Aim::Boat(pick_id) {
            w.set_aim(Aim::Boat(pick_id));
        }
        let far = (pick_pos - LIGHTHOUSE).length() > 62.0;
        let want = if far { BeamMode::Narrow } else { BeamMode::Wide };
        if w.mode != want {
            w.toggle_mode();
        }
        if !w.lamp_on && w.oil > 0.0 {
            w.lamp_on = true;
        }
    }
}

/// Run a night to the end with an optional keeper; returns the finished world.
pub fn simulate(night: &Night, stats: &Stats, keeper: Option<&mut Keeper>, dt: f32) -> World {
    let mut w = World::new(night.clone(), stats.clone());
    let mut ev = Vec::new();
    let mut k = keeper;
    while w.outcome == Outcome::Playing && w.time < 400.0 {
        if let Some(k) = k.as_deref_mut() {
            k.act(&mut w);
        } else if w.time == 0.0 {
            // Idle keeper: lamp on, never touches anything.
        }
        w.update(dt, &mut ev);
        ev.clear();
    }
    w
}

/// A night is fair if the keeper bot wins it and an idle keeper loses it.
pub fn valid_night(n: &Night) -> bool {
    if n.routes.is_empty() {
        return false;
    }
    let base = Stats::default();
    let mut k = Keeper::default();
    let won = simulate(n, &base, Some(&mut k), 1.0 / 30.0);
    if won.outcome != Outcome::Won || won.wrecks > 1 {
        return false;
    }
    let idle = simulate(n, &base, None, 1.0 / 30.0);
    idle.outcome == Outcome::Lost
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nights::{self, difficulty};

    fn n1() -> Night {
        nights::night(1, 12345, &difficulty(1))
    }

    #[test]
    fn oil_burn_rates_per_mode() {
        let mut w = World::new(n1(), Stats::default());
        let mut ev = Vec::new();
        let start = w.oil;
        for _ in 0..60 {
            w.update(1.0 / 60.0, &mut ev);
        }
        let narrow = start - w.oil;
        assert!((narrow - 0.6).abs() < 0.02, "narrow burn {narrow}");
        w.toggle_mode();
        let s = w.oil;
        for _ in 0..60 {
            w.update(1.0 / 60.0, &mut ev);
        }
        let wide = s - w.oil;
        assert!(wide > narrow * 2.0 && wide < narrow * 2.5, "wide burn {wide}");
        w.toggle_lamp();
        let s = w.oil;
        for _ in 0..60 {
            w.update(1.0 / 60.0, &mut ev);
        }
        assert_eq!(s, w.oil, "lamp off burns nothing");
        // Wasting oil (wide all night) runs dry before dawn.
        let wide_secs = Stats::default().tank() / BeamMode::Wide.burn();
        assert!(wide_secs < w.night.dawn * 0.6, "wide lasts {wide_secs}s, dawn {}", w.night.dawn);
    }

    #[test]
    fn empty_oil_turns_beam_off() {
        let mut w = World::new(n1(), Stats::default());
        w.oil = 0.01;
        let mut ev = Vec::new();
        w.update(0.1, &mut ev);
        assert!(!w.beam_on());
        assert!(ev.contains(&SimEvent::OilOut));
        assert_eq!(w.beam_range(), 0.0);
    }

    #[test]
    fn lit_boat_steers_home() {
        let n = n1();
        for ri in 0..n.routes.len() {
            let mut w = World::new(n.clone(), Stats::default());
            w.night.goal = 1;
            w.next_spawn = 0.0;
            w.last_route = usize::MAX;
            let mut ev = Vec::new();
            w.update(1.0 / 60.0, &mut ev);
            // Force the boat onto route `ri`.
            let p = &w.night.routes[ri];
            let d = p[1] - p[0];
            w.boats[0].route = ri;
            w.boats[0].pos = p[0];
            w.boats[0].heading = d.y.atan2(d.x);
            w.night.max_boats = 1;
            w.set_aim(Aim::Boat(0));
            while w.outcome == Outcome::Playing && w.time < 120.0 {
                w.update(1.0 / 60.0, &mut ev);
            }
            assert_eq!(w.outcome, Outcome::Won, "route {ri}: lit boat should reach the harbour, events {ev:?}");
        }
    }

    #[test]
    fn unlit_boat_drifts_into_rock() {
        let n = n1();
        let mut w = World::new(n, Stats::default());
        w.lamp_on = false;
        w.night.max_boats = 1;
        let mut ev = Vec::new();
        while w.wrecks == 0 && w.time < 60.0 {
            w.update(1.0 / 60.0, &mut ev);
        }
        assert_eq!(w.wrecks, 1, "an unlit boat should come to grief: {ev:?}");
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Wreck(..) | SimEvent::Lost(_))));
        assert_eq!(w.home, 0);
    }

    #[test]
    fn danger_warning_precedes_wreck() {
        let mut w = World::new(n1(), Stats::default());
        w.lamp_on = false;
        w.night.max_boats = 1;
        let mut ev = Vec::new();
        let mut warned = false;
        while w.wrecks == 0 && w.time < 60.0 {
            w.update(1.0 / 60.0, &mut ev);
            warned |= w.boats.iter().any(|b| b.in_danger());
        }
        assert!(warned);
    }

    #[test]
    fn win_and_lose_conditions() {
        for night in 1..=nights::RUN_NIGHTS {
            let n = nights::night(night, 777, &difficulty(night));
            let mut k = Keeper::default();
            let w = simulate(&n, &Stats::default(), Some(&mut k), 1.0 / 30.0);
            println!("night {night}: {:?} home {} wrecks {} t {:.0}s oil {:.0} score {}", w.outcome, w.home, w.wrecks, w.time, w.oil, w.score);
            assert_eq!(w.outcome, Outcome::Won, "keeper should win night {night}");
            assert!(w.time < 200.0);
            let idle = simulate(&n, &Stats::default(), None, 1.0 / 30.0);
            println!("night {night} idle: {:?} {:?} at {:.0}s", idle.outcome, idle.lose_reason, idle.time);
            assert_eq!(idle.outcome, Outcome::Lost, "idle should lose night {night}");
            assert_eq!(idle.lose_reason, Some(LoseReason::Wrecks));
        }
    }

    #[test]
    fn dawn_ends_the_night() {
        let mut w = World::new(n1(), Stats::default());
        w.night.dawn = 1.0;
        w.night.max_boats = 0;
        let mut ev = Vec::new();
        while w.outcome == Outcome::Playing {
            w.update(0.1, &mut ev);
        }
        assert_eq!(w.lose_reason, Some(LoseReason::Dawn));
    }

    #[test]
    fn upgrade_effects() {
        let mut s = Stats::default();
        let base = s.clone();
        s.apply(Upgrade::Tank);
        assert!(s.tank() > base.tank() * 1.3);
        s.apply(Upgrade::Turn);
        assert!(s.turn_speed() > base.turn_speed() * 1.3);
        s.apply(Upgrade::Wick);
        assert!(s.burn_mul() < 0.8);
        s.apply(Upgrade::Glow);
        assert!(s.glow() > base.glow());
        s.apply(Upgrade::Lens);
        assert!(!s.can_take(Upgrade::Lens));
        assert_eq!(s.offers(5).len(), 3);
        assert!(!s.offers(5).contains(&Upgrade::Lens));

        // Foghorn slows boats and has a cooldown.
        s.apply(Upgrade::Foghorn);
        let mut w = World::new(n1(), s.clone());
        let mut ev = Vec::new();
        assert!(w.foghorn(&mut ev));
        assert!(!w.foghorn(&mut ev), "cooldown");
        assert_eq!(w.horn_t, HORN_TIME);

        // Second lens lights a parked spot and burns a little extra oil.
        let r0 = w.burn_rate();
        assert!(w.park_lens());
        assert!(w.burn_rate() > r0);
        let a = w.beam_angle;
        let spot = LIGHTHOUSE + vec2(a.cos(), a.sin()) * 60.0;
        w.beam_angle += 2.0;
        assert!(w.lens_lit(spot, 1.0));

        // Faster turning reaches the target sooner.
        let turn_time = |st: &Stats| {
            let mut w = World::new(n1(), st.clone());
            let tgt = LIGHTHOUSE + vec2((w.beam_angle + 2.5).cos(), (w.beam_angle + 2.5).sin()) * 50.0;
            w.set_aim(Aim::Point(tgt));
            let mut ev = Vec::new();
            let mut t = 0.0;
            while wrap_angle(angle_to(tgt) - w.beam_angle).abs() > 0.01 && t < 10.0 {
                w.update(1.0 / 60.0, &mut ev);
                t += 1.0 / 60.0;
            }
            t
        };
        assert!(turn_time(&s) < turn_time(&base) * 0.8);
    }

    #[test]
    fn fog_hides_rocks_until_lit() {
        let mut w = World::new(n1(), Stats::default());
        let rock = w.rocks[0];
        w.fog = vec![Fog { pos: rock.pos, vel: Vec2::ZERO, r: 25.0 }];
        w.lamp_on = false;
        w.night.max_boats = 0;
        let mut ev = Vec::new();
        w.update(0.1, &mut ev);
        if (rock.pos - LIGHTHOUSE).length() > w.glow_radius() + rock.r {
            assert!(!w.rocks[0].visible());
            w.set_aim(Aim::Point(rock.pos));
            w.beam_angle = angle_to(rock.pos);
            w.update(0.1, &mut ev);
            assert!(w.rocks[0].visible());
            w.lamp_on = false;
            for _ in 0..30 {
                w.update(0.1, &mut ev);
            }
            assert!(w.rocks[0].visible(), "remembered for a while");
            for _ in 0..20 {
                w.update(0.1, &mut ev);
            }
            assert!(!w.rocks[0].visible(), "forgotten again");
        }
    }
}
