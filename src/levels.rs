//! Hand-authored level data. World units are low-res pixels; the playable
//! core is a 180x180 square with Pettu island and its lighthouse in the middle.

use macroquad::math::{vec2, Vec2};

pub const CORE: f32 = 180.0;
pub const LIGHTHOUSE: Vec2 = Vec2::new(90.0, 84.0);
pub const HARBOR: Vec2 = Vec2::new(90.0, 113.0);
pub const GLOW_RADIUS: f32 = 22.0;
pub const LEVEL_COUNT: usize = 5;

#[derive(Clone, Debug)]
pub struct Level {
    pub number: usize,
    pub name: &'static str,
    pub intro: &'static str,
    pub rocks: Vec<(Vec2, f32)>,
    pub land: Vec<(Vec2, f32)>,
    pub paths: Vec<Vec<Vec2>>,
    /// (time in seconds, path index)
    pub spawns: Vec<(f32, usize)>,
    pub allowed_wrecks: usize,
    /// Drift in px/s applied to boats in the dark.
    pub wind: Vec2,
    pub fog: f32,
    pub rain: f32,
    pub beam_range: f32,
    /// Lightning interval range in seconds.
    pub lightning: Option<(f32, f32)>,
    pub start_angle: f32,
    pub seed: u32,
}

fn pts(p: &[(f32, f32)]) -> Vec<Vec2> {
    p.iter().map(|&(x, y)| vec2(x, y)).collect()
}

/// Spawn schedule: boats cycle through `order` (path indices), `spacing`
/// seconds apart with a fixed little rhythm so arrivals don't feel metronomic.
fn schedule(order: &[usize], count: usize, spacing: f32) -> Vec<(f32, usize)> {
    const RHYTHM: [f32; 5] = [0.0, 0.35, -0.25, 0.15, -0.3];
    (0..count)
        .map(|i| {
            let t = 0.5 + i as f32 * spacing + if i == 0 { 0.0 } else { RHYTHM[i % 5] * spacing };
            (t, order[i % order.len()])
        })
        .collect()
}

fn circles(p: &[(f32, f32, f32)]) -> Vec<(Vec2, f32)> {
    p.iter().map(|&(x, y, r)| (vec2(x, y), r)).collect()
}

/// Pettu island: a cluster of blobs, harbor on the south side.
pub fn pettu_land() -> Vec<(Vec2, f32)> {
    circles(&[
        (90.0, 86.0, 11.0),
        (82.0, 93.0, 7.0),
        (99.0, 92.0, 7.0),
        (95.0, 79.0, 7.0),
        (84.0, 79.0, 6.0),
    ])
}

// Named channels, all ending in the harbor.
fn route_ne() -> Vec<Vec2> {
    pts(&[(176.0, 6.0), (142.0, 38.0), (138.0, 74.0), (124.0, 112.0), (106.0, 120.0), (90.0, 113.0)])
}
fn route_nw() -> Vec<Vec2> {
    pts(&[(4.0, 8.0), (38.0, 38.0), (42.0, 76.0), (56.0, 112.0), (74.0, 120.0), (90.0, 113.0)])
}
fn route_e() -> Vec<Vec2> {
    pts(&[(178.0, 96.0), (150.0, 100.0), (134.0, 128.0), (106.0, 128.0), (90.0, 113.0)])
}
fn route_w() -> Vec<Vec2> {
    pts(&[(2.0, 100.0), (28.0, 96.0), (40.0, 128.0), (72.0, 130.0), (90.0, 113.0)])
}
fn route_s() -> Vec<Vec2> {
    pts(&[(98.0, 178.0), (112.0, 152.0), (86.0, 140.0), (90.0, 113.0)])
}
fn route_sw() -> Vec<Vec2> {
    pts(&[(6.0, 174.0), (40.0, 154.0), (60.0, 160.0), (76.0, 132.0), (90.0, 113.0)])
}
fn route_se() -> Vec<Vec2> {
    pts(&[(176.0, 172.0), (144.0, 150.0), (128.0, 160.0), (106.0, 136.0), (90.0, 113.0)])
}
fn route_n() -> Vec<Vec2> {
    pts(&[(80.0, 2.0), (66.0, 32.0), (50.0, 52.0), (52.0, 90.0), (64.0, 118.0), (90.0, 113.0)])
}

/// All eight named archipelago channels (NE, NW, E, W, S, SW, SE, N).
pub fn all_routes() -> [Vec<Vec2>; 8] {
    [route_ne(), route_nw(), route_e(), route_w(), route_s(), route_sw(), route_se(), route_n()]
}

/// Minimum free water between a channel centre line and a rock edge.
pub const CHANNEL_CLEARANCE: f32 = 5.5;

pub fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    (seg_closest(p, a, b) - p).length()
}

fn seg_closest(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    a + ab * t
}

/// Rocks are authored roughly; nudge any that crowd a channel of this level
/// so every channel keeps a navigable width. Deterministic.
pub fn settle_rocks(mut l: Level) -> Level {
    for _ in 0..12 {
        let mut moved = false;
        for rock in l.rocks.iter_mut() {
            for path in &l.paths {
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
    l
}

pub fn level(n: usize) -> Level {
    settle_rocks(level_raw(n))
}

fn level_raw(n: usize) -> Level {
    let land = pettu_land();
    match n {
        1 => Level {
            number: 1,
            name: "Harbor Light",
            intro: "Keep the boats in your light",
            rocks: circles(&[
                (126.0, 50.0, 5.0),
                (120.0, 58.0, 3.0),
                (152.0, 58.0, 4.0),
                (126.0, 86.0, 3.0),
                (150.0, 96.0, 4.0),
                (112.0, 98.0, 3.0),
                (36.0, 52.0, 3.0),
                (26.0, 30.0, 4.0),
                (52.0, 30.0, 3.0),
                (34.0, 92.0, 4.0),
                (58.0, 90.0, 3.0),
                (66.0, 64.0, 3.0),
            ]),
            land,
            paths: vec![route_ne(), route_nw()],
            spawns: vec![(0.5, 0), (22.0, 1)],
            allowed_wrecks: 1,
            wind: vec2(0.0, 0.0),
            fog: 0.0,
            rain: 0.35,
            beam_range: 150.0,
            lightning: None,
            start_angle: -1.0,
            seed: 11,
        },
        2 => Level {
            number: 2,
            name: "Busy Evening",
            intro: "More boats - choose who needs light",
            rocks: circles(&[
                (126.0, 50.0, 5.0),
                (152.0, 58.0, 4.0),
                (126.0, 86.0, 3.0),
                (112.0, 98.0, 3.0),
                (164.0, 110.0, 4.0),
                (136.0, 112.0, 3.0),
                (150.0, 140.0, 4.0),
                (120.0, 140.0, 3.0),
                (16.0, 112.0, 4.0),
                (40.0, 110.0, 4.0),
                (24.0, 138.0, 3.0),
                (54.0, 140.0, 3.0),
                (100.0, 160.0, 4.0),
                (122.0, 166.0, 3.0),
                (74.0, 150.0, 4.0),
            ]),
            land,
            paths: vec![route_ne(), route_e(), route_w(), route_s()],
            spawns: schedule(&[0, 2, 1, 3], 8, 7.5),
            allowed_wrecks: 1,
            wind: vec2(0.0, 0.0),
            fog: 0.0,
            rain: 0.45,
            beam_range: 150.0,
            lightning: None,
            start_angle: -0.8,
            seed: 22,
        },
        3 => Level {
            number: 3,
            name: "Westerly",
            intro: "Wind pushes unlit boats off course",
            rocks: circles(&[
                (26.0, 30.0, 4.0),
                (52.0, 30.0, 3.0),
                (54.0, 60.0, 4.0),
                (30.0, 62.0, 3.0),
                (58.0, 92.0, 3.0),
                (66.0, 64.0, 3.0),
                (92.0, 40.0, 4.0),
                (40.0, 140.0, 3.0),
                (100.0, 160.0, 4.0),
                (122.0, 166.0, 3.0),
                (74.0, 150.0, 4.0),
                (126.0, 50.0, 5.0),
                (152.0, 58.0, 4.0),
                (126.0, 86.0, 3.0),
                (150.0, 80.0, 3.0),
                (56.0, 172.0, 3.0),
            ]),
            land,
            paths: vec![route_nw(), route_n(), route_sw(), route_s(), route_ne()],
            spawns: schedule(&[1, 0, 2, 4, 3], 9, 7.0),
            allowed_wrecks: 2,
            wind: vec2(3.0, 1.0),
            fog: 0.0,
            rain: 0.6,
            beam_range: 150.0,
            lightning: None,
            start_angle: -1.9,
            seed: 33,
        },
        4 => Level {
            number: 4,
            name: "Sea Fog",
            intro: "Fog shortens your beam",
            rocks: circles(&[
                (164.0, 110.0, 4.0),
                (136.0, 112.0, 3.0),
                (150.0, 140.0, 4.0),
                (120.0, 140.0, 3.0),
                (162.0, 160.0, 3.0),
                (16.0, 112.0, 4.0),
                (40.0, 110.0, 4.0),
                (24.0, 138.0, 3.0),
                (54.0, 140.0, 3.0),
                (126.0, 50.0, 5.0),
                (152.0, 58.0, 4.0),
                (126.0, 86.0, 3.0),
                (26.0, 30.0, 4.0),
                (52.0, 30.0, 3.0),
                (58.0, 92.0, 3.0),
                (36.0, 52.0, 3.0),
            ]),
            land,
            paths: vec![route_e(), route_se(), route_w(), route_ne(), route_nw()],
            spawns: schedule(&[0, 2, 1, 3, 4], 11, 5.8),
            allowed_wrecks: 2,
            wind: vec2(-1.4, -1.0),
            fog: 1.0,
            rain: 0.3,
            beam_range: 88.0,
            lightning: None,
            start_angle: 0.3,
            seed: 44,
        },
        _ => Level {
            number: 5,
            name: "The Storm",
            intro: "Wind, rain and lightning. Hold on!",
            rocks: circles(&[
                (126.0, 50.0, 5.0),
                (152.0, 58.0, 4.0),
                (126.0, 86.0, 3.0),
                (164.0, 110.0, 4.0),
                (136.0, 112.0, 3.0),
                (150.0, 140.0, 4.0),
                (120.0, 140.0, 3.0),
                (26.0, 30.0, 4.0),
                (52.0, 30.0, 3.0),
                (36.0, 52.0, 3.0),
                (58.0, 92.0, 3.0),
                (16.0, 112.0, 4.0),
                (40.0, 110.0, 4.0),
                (24.0, 138.0, 3.0),
                (54.0, 140.0, 3.0),
                (100.0, 160.0, 4.0),
                (74.0, 150.0, 4.0),
                (122.0, 166.0, 3.0),
                (92.0, 40.0, 4.0),
                (66.0, 64.0, 3.0),
            ]),
            land,
            paths: vec![
                route_ne(),
                route_nw(),
                route_e(),
                route_w(),
                route_s(),
                route_se(),
                route_n(),
            ],
            spawns: schedule(&[0, 3, 6, 2, 1, 4, 5], 15, 4.8),
            allowed_wrecks: 3,
            wind: vec2(2.2, 2.6),
            fog: 0.35,
            rain: 1.0,
            beam_range: 125.0,
            lightning: Some((5.0, 11.0)),
            start_angle: -0.8,
            seed: 55,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::*;

    #[test]
    fn channels_are_clear() {
        let mut problems = Vec::new();
        for n in 1..=LEVEL_COUNT {
            let l = level(n);
            for (pi, path) in l.paths.iter().enumerate() {
                for w in path.windows(2) {
                    for &(c, r) in l.rocks.iter().chain(l.land.iter()) {
                        let d = seg_dist(c, w[0], w[1]);
                        if d <= r + CHANNEL_CLEARANCE {
                            problems.push(format!(
                                "L{n} path{pi} {:?}->{:?} vs ({},{}) r{r}: d={d:.1}",
                                w[0], w[1], c.x, c.y
                            ));
                        }
                    }
                }
            }
        }
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }

    fn run(n: usize, mut pilot: impl FnMut(&World) -> BeamInput) -> (Outcome, usize, usize, f32) {
        let mut w = World::new(level(n));
        let mut ev = Vec::new();
        let dt = 1.0 / 60.0;
        while w.outcome == Outcome::Playing && w.time < 400.0 {
            let input = pilot(&w);
            w.update(dt, input, &mut ev);
        }
        (w.outcome, w.saved, w.wrecks, w.time)
    }

    #[test]
    fn always_lit_boats_reach_harbor() {
        for n in 1..=LEVEL_COUNT {
            let mut w = World::new(level(n));
            w.beam.half_width = 10.0; // floodlight everything
            w.beam.range = 1000.0;
            let mut ev = Vec::new();
            while w.outcome == Outcome::Playing && w.time < 400.0 {
                w.update(1.0 / 60.0, BeamInput::None, &mut ev);
            }
            assert_eq!(w.wrecks, 0, "level {n} wrecked with full light: {ev:?}");
            assert_eq!(w.outcome, Outcome::Won);
            println!("level {n}: full-light duration {:.1}s", w.time);
        }
    }

    #[test]
    fn dark_level_one_is_lost() {
        // Beam parked pointing away from every route (south-east-ish, no boats there).
        let (o, _, wrecks, t) = run(1, |_| BeamInput::Target(1.0));
        println!("level 1 dark: {o:?} wrecks {wrecks} at {t:.1}s");
        assert_eq!(o, Outcome::Lost);
        assert!(t < 60.0);
    }

    #[test]
    fn autopilot_wins_every_level() {
        for n in 1..=LEVEL_COUNT {
            let mut ap = Autopilot::new();
            let (o, saved, wrecks, t) = run(n, |w| ap.input(w));
            println!("level {n}: {o:?} saved {saved} wrecks {wrecks} in {t:.1}s");
            assert_eq!(o, Outcome::Won, "autopilot lost level {n}");
        }
    }

    #[test]
    fn idle_player_loses_every_level() {
        for n in 1..=LEVEL_COUNT {
            let (o, saved, wrecks, t) = run(n, |_| BeamInput::None);
            println!("level {n} idle: {o:?} saved {saved} wrecks {wrecks} at {t:.1}s");
            assert_eq!(o, Outcome::Lost, "idle play should not win level {n}");
        }
    }
}

#[cfg(test)]
mod difficulty {
    use super::*;
    use crate::sim::*;

    /// Not a pass/fail test: prints how a sluggish "human-like" pilot fares.
    #[test]
    #[ignore]
    fn difficulty_report() {
        for react in [0.4f32, 0.8, 1.2] {
            for n in 1..=LEVEL_COUNT {
                let mut wins = 0;
                let mut wrecks_total = 0;
                for seed in 0..10u32 {
                    let mut w = World::new(level(n));
                    let mut ap = Autopilot::new();
                    let mut ev = Vec::new();
                    let mut held = BeamInput::None;
                    let mut next = 0.0;
                    let mut rng = Rng::new(seed + 100);
                    while w.outcome == Outcome::Playing && w.time < 400.0 {
                        if w.time >= next {
                            held = match ap.input(&w) {
                                BeamInput::Target(a) => BeamInput::Target(a + rng.range(-0.15, 0.15)),
                                x => x,
                            };
                            next = w.time + react * rng.range(0.6, 1.4);
                        }
                        w.update(1.0 / 60.0, held, &mut ev);
                    }
                    wins += (w.outcome == Outcome::Won) as u32;
                    wrecks_total += w.wrecks;
                }
                println!("react {react:.1}s level {n}: wins {wins}/10, avg wrecks {:.1}", wrecks_total as f32 / 10.0);
            }
        }
    }
}
