//! Deterministic game simulation: beam, boats, rocks, wind, lightning.
//! No rendering or platform code in here so it can be unit tested natively.

use crate::levels::{Level, GLOW_RADIUS, HARBOR, LIGHTHOUSE};
use macroquad::math::{vec2, Vec2};
use std::f32::consts::{PI, TAU};

/// Seconds a captain keeps trusting the channel after the light left them.
pub const CONFIDENCE_TIME: f32 = 1.5;
/// Extra trust given to a freshly arrived boat.
pub const SPAWN_GRACE: f32 = 2.5;
pub const BOAT_SPEED: f32 = 6.0;
pub const DARK_SPEED_FACTOR: f32 = 0.7;
pub const BOAT_TURN_RATE: f32 = 1.9;
pub const BOAT_RADIUS: f32 = 2.0;
pub const WAYPOINT_RADIUS: f32 = 6.0;
pub const HARBOR_RADIUS: f32 = 5.0;
pub const BEAM_MAX_SPEED: f32 = 2.3;
pub const BEAM_ACCEL: f32 = 10.0;
pub const BEAM_HALF_WIDTH: f32 = 0.27;
pub const FLASH_TIME: f32 = 0.3;
/// Fraction of the wind that still pushes a confidently steered boat.
pub const LIT_WIND_FACTOR: f32 = 0.12;
/// Playfield bounds (outside them a boat is lost at sea).
pub const BOUNDS_MIN: f32 = -28.0;
pub const BOUNDS_MAX: f32 = 208.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoatState {
    Sailing,
    Saved,
    Wrecked,
}

#[derive(Clone, Debug)]
pub struct Boat {
    pub id: usize,
    pub path: usize,
    pub pos: Vec2,
    pub heading: f32,
    pub trust: f32,
    pub wp: usize,
    pub state: BoatState,
    pub lit: bool,
    /// Seconds since the boat became saved/wrecked (for effects).
    pub done_t: f32,
    /// Seconds spent in the dark (for warning blink).
    pub dark_t: f32,
}

impl Boat {
    pub fn confidence(&self) -> f32 {
        (self.trust / CONFIDENCE_TIME).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    Spawn(usize),
    Saved(usize),
    Wreck(usize, Vec2),
    Lost(usize),
    Flash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Playing,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug)]
pub enum BeamInput {
    None,
    /// Rotate toward a world-space angle.
    Target(f32),
    /// -1 / +1 keyboard rotation.
    Turn(f32),
}

pub struct Beam {
    pub angle: f32,
    pub vel: f32,
    pub half_width: f32,
    pub range: f32,
}

impl Beam {
    pub fn update(&mut self, input: BeamInput, dt: f32) {
        let desired = match input {
            BeamInput::None => 0.0,
            BeamInput::Target(a) => {
                let diff = wrap_angle(a - self.angle);
                // Proportional controller that eases in near the target.
                (diff * 7.0).clamp(-BEAM_MAX_SPEED, BEAM_MAX_SPEED)
            }
            BeamInput::Turn(dir) => dir.clamp(-1.0, 1.0) * BEAM_MAX_SPEED,
        };
        let dv = desired - self.vel;
        let max_dv = BEAM_ACCEL * dt;
        self.vel += dv.clamp(-max_dv, max_dv);
        self.angle = wrap_angle(self.angle + self.vel * dt);
    }

    /// Is a world point inside the beam cone?
    pub fn lights(&self, p: Vec2) -> bool {
        let d = p - LIGHTHOUSE;
        let dist = d.length();
        if dist > self.range {
            return false;
        }
        let a = d.y.atan2(d.x);
        // A little angular slack for the boat's own size.
        let slack = (BOAT_RADIUS * 1.5 / dist.max(1.0)).min(0.2);
        wrap_angle(a - self.angle).abs() <= self.half_width + slack
    }
}

pub fn wrap_angle(a: f32) -> f32 {
    let mut a = (a + PI) % TAU;
    if a < 0.0 {
        a += TAU;
    }
    a - PI
}

/// Small deterministic PRNG so levels replay identically.
#[derive(Clone)]
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(2654435761).wrapping_add(0x9E3779B9) | 1)
    }
    pub fn next_f32(&mut self) -> f32 {
        // xorshift32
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
    pub level: Level,
    pub time: f32,
    pub beam: Beam,
    pub boats: Vec<Boat>,
    next_spawn: usize,
    pub saved: usize,
    pub wrecks: usize,
    pub flash: f32,
    next_flash: f32,
    rng: Rng,
    pub outcome: Outcome,
}

impl World {
    pub fn new(level: Level) -> Self {
        let mut rng = Rng::new(level.seed);
        let next_flash = match level.lightning {
            Some((a, b)) => rng.range(a, b) * 0.5,
            None => f32::INFINITY,
        };
        let range = level.beam_range;
        World {
            beam: Beam {
                angle: level.start_angle,
                vel: 0.0,
                half_width: BEAM_HALF_WIDTH,
                range,
            },
            level,
            time: 0.0,
            boats: Vec::new(),
            next_spawn: 0,
            saved: 0,
            wrecks: 0,
            flash: 0.0,
            next_flash,
            rng,
            outcome: Outcome::Playing,
        }
    }

    pub fn total_boats(&self) -> usize {
        self.level.spawns.len()
    }

    pub fn needed(&self) -> usize {
        self.total_boats() - self.level.allowed_wrecks
    }

    pub fn stars(&self) -> u8 {
        match self.wrecks {
            0 => 3,
            1 => 2,
            _ => 1,
        }
    }

    pub fn glow_radius(&self) -> f32 {
        GLOW_RADIUS * (1.0 - self.level.fog * 0.25)
    }

    pub fn is_lit(&self, p: Vec2) -> bool {
        self.flash > 0.0 || self.beam.lights(p) || (p - LIGHTHOUSE).length() < self.glow_radius()
    }

    pub fn update(&mut self, dt: f32, input: BeamInput, events: &mut Vec<SimEvent>) {
        if self.outcome != Outcome::Playing {
            // Let effects keep animating, but freeze the simulation.
            for b in &mut self.boats {
                b.done_t += dt;
            }
            self.flash = (self.flash - dt).max(0.0);
            self.beam.update(input, dt);
            return;
        }
        self.time += dt;
        self.beam.update(input, dt);

        // Lightning.
        self.flash = (self.flash - dt).max(0.0);
        if self.time >= self.next_flash {
            self.flash = FLASH_TIME;
            events.push(SimEvent::Flash);
            if let Some((a, b)) = self.level.lightning {
                self.next_flash = self.time + self.rng.range(a, b);
            }
        }

        // Spawns.
        while self.next_spawn < self.level.spawns.len()
            && self.level.spawns[self.next_spawn].0 <= self.time
        {
            let path_idx = self.level.spawns[self.next_spawn].1;
            let path = &self.level.paths[path_idx];
            let d = path[1] - path[0];
            self.boats.push(Boat {
                id: self.next_spawn,
                path: path_idx,
                pos: path[0],
                heading: d.y.atan2(d.x),
                trust: CONFIDENCE_TIME + SPAWN_GRACE,
                wp: 1,
                state: BoatState::Sailing,
                lit: false,
                done_t: 0.0,
                dark_t: 0.0,
            });
            events.push(SimEvent::Spawn(self.next_spawn));
            self.next_spawn += 1;
        }

        let wind = self.level.wind;
        for i in 0..self.boats.len() {
            if self.boats[i].state != BoatState::Sailing {
                self.boats[i].done_t += dt;
                continue;
            }
            let lit = self.is_lit(self.boats[i].pos);
            let b = &mut self.boats[i];
            b.lit = lit;
            if lit {
                b.trust = b.trust.max(CONFIDENCE_TIME);
                b.dark_t = 0.0;
            } else {
                b.trust = (b.trust - dt).max(0.0);
                if b.trust <= 0.0 {
                    b.dark_t += dt;
                }
            }
            let path = &self.level.paths[b.path];
            let target = path[b.wp];
            let confident = b.trust > 0.0;
            let speed;
            let drift;
            if confident {
                let to = target - b.pos;
                let want = to.y.atan2(to.x);
                let diff = wrap_angle(want - b.heading);
                let max_turn = BOAT_TURN_RATE * dt;
                b.heading = wrap_angle(b.heading + diff.clamp(-max_turn, max_turn));
                // Slow down for sharp turns so boats can't orbit a waypoint.
                speed = BOAT_SPEED * (1.0 - 0.5 * (diff.abs() / PI));
                drift = wind * LIT_WIND_FACTOR;
            } else {
                speed = BOAT_SPEED * DARK_SPEED_FACTOR;
                drift = wind;
            }
            b.pos += vec2(b.heading.cos(), b.heading.sin()) * speed * dt + drift * dt;

            let is_last = b.wp + 1 == path.len();
            if is_last {
                if (b.pos - HARBOR).length() < HARBOR_RADIUS {
                    b.state = BoatState::Saved;
                    self.saved += 1;
                    events.push(SimEvent::Saved(b.id));
                    continue;
                }
            } else if (b.pos - target).length() < WAYPOINT_RADIUS {
                b.wp += 1;
            }

            // Collisions.
            let hit = self
                .level
                .rocks
                .iter()
                .chain(self.level.land.iter())
                .any(|&(c, r)| (b.pos - c).length() < r + BOAT_RADIUS);
            if hit {
                b.state = BoatState::Wrecked;
                self.wrecks += 1;
                events.push(SimEvent::Wreck(b.id, b.pos));
            } else if b.pos.x < BOUNDS_MIN
                || b.pos.y < BOUNDS_MIN
                || b.pos.x > BOUNDS_MAX
                || b.pos.y > BOUNDS_MAX
            {
                b.state = BoatState::Wrecked;
                self.wrecks += 1;
                events.push(SimEvent::Lost(b.id));
            }
        }

        if self.wrecks > self.level.allowed_wrecks {
            self.outcome = Outcome::Lost;
        } else if self.next_spawn == self.level.spawns.len()
            && self.boats.iter().all(|b| b.state != BoatState::Sailing)
        {
            self.outcome = if self.saved >= self.needed() {
                Outcome::Won
            } else {
                Outcome::Lost
            };
        }
    }

    /// The boat that most urgently needs light (used by the demo/autopilot).
    pub fn neediest_boat(&self) -> Option<&Boat> {
        self.boats
            .iter()
            .filter(|b| b.state == BoatState::Sailing)
            .filter(|b| (b.pos - LIGHTHOUSE).length() > self.glow_radius() - 2.0)
            .min_by(|a, b| a.trust.partial_cmp(&b.trust).unwrap())
    }
}

/// Simple autopilot used by the title-screen demo and the level tests.
pub struct Autopilot {
    current: Option<usize>,
}

impl Default for Autopilot {
    fn default() -> Self {
        Self::new()
    }
}

impl Autopilot {
    pub fn new() -> Self {
        Autopilot { current: None }
    }

    pub fn input(&mut self, w: &World) -> BeamInput {
        // Light the least trusting boat, with hysteresis against ping-pong.
        let current = self
            .current
            .and_then(|id| w.boats.iter().find(|b| b.id == id && b.state == BoatState::Sailing));
        let pick = match (current, w.neediest_boat()) {
            (Some(c), Some(n)) if n.trust + 0.35 < c.trust => Some(n),
            (Some(c), _) => Some(c),
            (None, n) => n,
        };
        match pick {
            Some(b) => {
                self.current = Some(b.id);
                // Aim a bit ahead along the heading.
                let ahead = b.pos + vec2(b.heading.cos(), b.heading.sin()) * 3.0;
                let d = ahead - LIGHTHOUSE;
                BeamInput::Target(d.y.atan2(d.x))
            }
            None => {
                self.current = None;
                BeamInput::None
            }
        }
    }
}
