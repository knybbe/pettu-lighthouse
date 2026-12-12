//! Night generation. World units are low-res pixels; the playable core is a
//! 180x180 square with Pettu island, its lighthouse and the harbour in the
//! middle. Every night picks a few of the eight archipelago channels, lines
//! their bends with rocks and lets fog banks drift across the sea. Everything
//! is deterministic from a seed so runs and the Daily Storm replay exactly.

use crate::sim::{Fog, Rng};
use macroquad::math::{vec2, Vec2};
use std::f32::consts::TAU;

pub const CORE: f32 = 180.0;
pub const LIGHTHOUSE: Vec2 = Vec2::new(90.0, 84.0);
pub const HARBOR: Vec2 = Vec2::new(90.0, 113.0);
/// Nights in a full run.
pub const RUN_NIGHTS: usize = 5;
/// Minimum free water between a channel centre line and a rock edge.
pub const CHANNEL_CLEARANCE: f32 = 5.5;

/// Everything that defines one night before it is played.
#[derive(Clone, Debug)]
pub struct Night {
    /// 1-based night in the run (Daily Storm uses its own difficulty).
    pub number: usize,
    pub seed: u32,
    pub rocks: Vec<(Vec2, f32)>,
    pub land: Vec<(Vec2, f32)>,
    /// Safe channels from the sea edge to the harbour.
    pub routes: Vec<Vec<Vec2>>,
    pub fog: Vec<Fog>,
    /// Sea current in px/s that pushes boats which nobody lights.
    pub current: Vec2,
    /// Boats to bring home to win the night.
    pub goal: usize,
    /// Wrecks that end the night.
    pub wreck_limit: usize,
    /// Seconds between arrivals (fewer when the sea is empty).
    pub spawn_every: f32,
    pub max_boats: usize,
    /// The night is lost if the goal isn't reached by dawn.
    pub dawn: f32,
    pub rain: f32,
    pub lightning: Option<(f32, f32)>,
    pub start_angle: f32,
    /// Extra lamp oil on top of keeper tank (used to ease Daily Storm).
    pub oil_bonus: f32,
    /// Boat speed multiplier (1.0 on run nights, slightly slower on Daily Storm).
    pub speed_mul: f32,
}

fn pts(p: &[(f32, f32)]) -> Vec<Vec2> {
    p.iter().map(|&(x, y)| vec2(x, y)).collect()
}

fn circles(p: &[(f32, f32, f32)]) -> Vec<(Vec2, f32)> {
    p.iter().map(|&(x, y, r)| (vec2(x, y), r)).collect()
}

/// Pettu island: a cluster of blobs, harbour on the south side.
pub fn pettu_land() -> Vec<(Vec2, f32)> {
    circles(&[(90.0, 86.0, 11.0), (82.0, 93.0, 7.0), (99.0, 92.0, 7.0), (95.0, 79.0, 7.0), (84.0, 79.0, 6.0)])
}

/// All eight named archipelago channels (NE, NW, E, W, S, SW, SE, N), each
/// starting at the sea edge and ending in the harbour.
pub fn all_routes() -> [Vec<Vec2>; 8] {
    [
        pts(&[(176.0, 6.0), (142.0, 38.0), (138.0, 74.0), (124.0, 112.0), (106.0, 120.0), (90.0, 113.0)]),
        pts(&[(4.0, 8.0), (38.0, 38.0), (42.0, 76.0), (56.0, 112.0), (74.0, 120.0), (90.0, 113.0)]),
        pts(&[(178.0, 96.0), (150.0, 100.0), (134.0, 128.0), (106.0, 128.0), (90.0, 113.0)]),
        pts(&[(2.0, 100.0), (28.0, 96.0), (40.0, 128.0), (72.0, 130.0), (90.0, 113.0)]),
        pts(&[(98.0, 178.0), (112.0, 152.0), (86.0, 140.0), (90.0, 113.0)]),
        pts(&[(6.0, 174.0), (40.0, 154.0), (60.0, 160.0), (76.0, 132.0), (90.0, 113.0)]),
        pts(&[(176.0, 172.0), (144.0, 150.0), (128.0, 160.0), (106.0, 136.0), (90.0, 113.0)]),
        pts(&[(80.0, 2.0), (66.0, 32.0), (50.0, 52.0), (52.0, 90.0), (64.0, 118.0), (90.0, 113.0)]),
    ]
}

pub fn seg_closest(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    a + ab * t
}

pub fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    (seg_closest(p, a, b) - p).length()
}

/// Nudge rocks that crowd a channel so every channel keeps a navigable width.
pub fn settle_rocks(rocks: &mut [(Vec2, f32)], routes: &[Vec<Vec2>]) {
    for _ in 0..12 {
        let mut moved = false;
        for rock in rocks.iter_mut() {
            for path in routes {
                for w in path.windows(2) {
                    let q = seg_closest(rock.0, w[0], w[1]);
                    let d = rock.0 - q;
                    let need = rock.1 + CHANNEL_CLEARANCE + 0.2;
                    let len = d.length();
                    if len < need {
                        let dir = if len > 0.01 {
                            d / len
                        } else {
                            let s = (w[1] - w[0]).normalize();
                            vec2(-s.y, s.x)
                        };
                        rock.0 = q + dir * need;
                        moved = true;
                    }
                }
            }
        }
        if !moved {
            break;
        }
    }
}

/// Difficulty knobs for one night.
#[derive(Clone, Copy, Debug)]
pub struct Difficulty {
    pub routes: usize,
    pub goal: usize,
    pub wreck_limit: usize,
    pub spawn_every: f32,
    pub max_boats: usize,
    pub current: f32,
    pub fog_banks: usize,
    pub flank_rocks: usize,
    pub outer_rocks: usize,
    pub oil_bonus: f32,
    pub speed_mul: f32,
    pub rain: f32,
    pub lightning: bool,
}

/// Rising difficulty over a run (night 1..=5).
pub fn difficulty(night: usize) -> Difficulty {
    let n = night.clamp(1, RUN_NIGHTS);
    let i = n - 1;
    Difficulty {
        routes: [2, 3, 3, 4, 4][i],
        goal: [6, 7, 8, 9, 10][i],
        wreck_limit: 3,
        spawn_every: [9.0, 8.0, 7.4, 6.8, 6.3][i],
        max_boats: [3, 3, 4, 4, 4][i],
        current: [1.4, 1.8, 2.1, 2.4, 2.7][i],
        fog_banks: [1, 2, 2, 3, 3][i],
        flank_rocks: [4, 6, 8, 9, 10][i],
        outer_rocks: 3,
        oil_bonus: 0.0,
        speed_mul: 1.0,
        rain: [0.35, 0.45, 0.6, 0.75, 1.0][i],
        lightning: n >= 5,
    }
}

/// Daily Storm: one deterministic storm night played without run upgrades,
/// eased so a careful keeper with base stats can reliably bring most boats home.
pub fn daily_difficulty() -> Difficulty {
    Difficulty {
        routes: 4,
        goal: 7,
        wreck_limit: 4,
        spawn_every: 7.6,
        max_boats: 3,
        current: 1.9,
        fog_banks: 2,
        flank_rocks: 6,
        outer_rocks: 2,
        oil_bonus: 25.0,
        speed_mul: 0.90,
        rain: 0.7,
        lightning: true,
    }
}

/// Build a night candidate from a seed. Use [`crate::sim::valid_night`] to
/// check it; [`night`] does the retries.
pub fn generate(number: usize, seed: u32, d: &Difficulty) -> Night {
    let mut rng = Rng::new(seed);
    let land = pettu_land();
    let mut all = all_routes();
    let mut order: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
    for i in (1..order.len()).rev() {
        let j = (rng.next_f32() * (i + 1) as f32) as usize % (i + 1);
        order.swap(i, j);
    }
    let routes: Vec<Vec<Vec2>> = order.iter().take(d.routes).map(|&i| std::mem::take(&mut all[i])).collect();

    let mut rocks: Vec<(Vec2, f32)> = Vec::new();
    // A rock dead ahead past every bend: a boat that holds its heading in the
    // dark sails straight onto it.
    for path in &routes {
        let n = path.len();
        for i in 1..n.saturating_sub(2) {
            let dir = (path[i] - path[i - 1]).normalize_or_zero();
            let r = rng.range(3.0, 4.6);
            let pos = path[i] + dir * (r + CHANNEL_CLEARANCE + rng.range(1.5, 4.0));
            rocks.push((pos, r));
        }
    }
    // Rocks flanking the channels, so drift with the current is dangerous too.
    for k in 0..d.flank_rocks {
        let path = &routes[k % routes.len()];
        let seg = (rng.next_f32() * (path.len() - 2) as f32) as usize;
        let seg = seg.min(path.len() - 3);
        let t = rng.range(0.25, 0.8);
        let base = path[seg].lerp(path[seg + 1], t);
        let dir = (path[seg + 1] - path[seg]).normalize_or_zero();
        let perp = vec2(-dir.y, dir.x);
        let side = if rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
        let r = rng.range(2.8, 4.4);
        rocks.push((base + perp * side * (r + CHANNEL_CLEARANCE + rng.range(1.0, 4.0)), r));
    }
    // A few outer skerries.
    for _ in 0..d.outer_rocks {
        rocks.push((vec2(rng.range(16.0, CORE - 16.0), rng.range(16.0, CORE - 16.0)), rng.range(2.5, 4.0)));
    }
    settle_rocks(&mut rocks, &routes);
    // Drop rocks outside the visible sea, on the island, near the harbour
    // mouth or on top of another rock.
    let mut kept: Vec<(Vec2, f32)> = Vec::new();
    for &(p, r) in &rocks {
        let inside = p.x > 6.0 && p.x < CORE - 6.0 && p.y > 6.0 && p.y < CORE - 6.0;
        let off_land = land.iter().all(|&(c, lr)| (p - c).length() > lr + r + 3.0);
        let off_harbor = (p - HARBOR).length() > 16.0;
        let apart = kept.iter().all(|&(c, kr)| (p - c).length() > kr + r + 1.5);
        let clear = routes.iter().all(|path| path.windows(2).all(|w| seg_dist(p, w[0], w[1]) > r + CHANNEL_CLEARANCE));
        if inside && off_land && off_harbor && apart && clear {
            kept.push((p, r));
        }
    }

    // Fog banks start over the outer half of a channel and drift slowly.
    let mut fog = Vec::new();
    for k in 0..d.fog_banks {
        let path = &routes[k % routes.len()];
        let at = path[1].lerp(path[2], rng.range(0.0, 0.8));
        let a = rng.range(0.0, TAU);
        fog.push(Fog {
            pos: at + vec2(rng.range(-8.0, 8.0), rng.range(-8.0, 8.0)),
            vel: vec2(a.cos(), a.sin()) * rng.range(1.0, 2.2),
            r: rng.range(20.0, 27.0),
        });
    }

    let ca = rng.range(0.0, TAU);
    let current = vec2(ca.cos(), ca.sin()) * d.current;
    // Start the beam pointing at open water between the channels.
    let first = routes[0][0] - LIGHTHOUSE;
    let start_angle = first.y.atan2(first.x) + 1.4;

    Night {
        number,
        seed,
        rocks: kept,
        land,
        routes,
        fog,
        current,
        goal: d.goal,
        wreck_limit: d.wreck_limit,
        spawn_every: d.spawn_every,
        max_boats: d.max_boats,
        dawn: 120.0 + d.goal as f32 * d.spawn_every,
        rain: d.rain,
        lightning: if d.lightning { Some((7.0, 14.0)) } else { None },
        start_angle,
        oil_bonus: d.oil_bonus,
        speed_mul: d.speed_mul,
    }
}

/// Mix a run seed and night number into a night seed.
pub fn night_seed(run_seed: u32, night: usize, sub: u32) -> u32 {
    let mut h = run_seed ^ 0x9E37_79B9u32.wrapping_mul(night as u32 + 1);
    h = h.wrapping_add(sub.wrapping_mul(0x85EB_CA6B));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h.max(1)
}

/// A validated night: the first candidate (deterministic in the seed) that a
/// careful keeper can win and an idle one loses.
pub fn night(number: usize, run_seed: u32, d: &Difficulty) -> Night {
    let mut first = None;
    for sub in 0..24u32 {
        let n = generate(number, night_seed(run_seed, number, sub), d);
        if crate::sim::valid_night(&n) {
            return n;
        }
        first.get_or_insert(n);
    }
    first.expect("at least one candidate")
}

/// Short name shown in the night intro banner.
pub fn night_title(n: &Night) -> String {
    format!("Night {} of {}", n.number, RUN_NIGHTS)
}
