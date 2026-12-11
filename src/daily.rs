//! Daily Storm: deterministic UTC-seeded level generator, validation, share
//! formatting and best-result storage.

use crate::levels::{all_routes, pettu_land, seg_dist, settle_rocks, Level, CHANNEL_CLEARANCE, CORE, HARBOR, LIGHTHOUSE};
use crate::sim::{Autopilot, BeamInput, BoatState, Outcome, World};
use macroquad::math::{vec2, Vec2};
use std::f32::consts::TAU;

pub const DAILY_SAVE_KEY: &str = "pettu-lighthouse-daily-v1";
pub const DAILY_SHARE_URL: &str = "https://knybbe.github.io/pettu-lighthouse/?daily";

/// Convert Unix epoch seconds (UTC) to civil `(year, month, day)`.
/// Howard Hinnant's algorithm — exact for all proleptic Gregorian dates.
pub fn utc_date_from_epoch(secs: i64) -> (i32, u32, u32) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

pub fn today_utc_string() -> String {
    let secs = macroquad::miniquad::date::now().floor() as i64;
    let (y, m, d) = utc_date_from_epoch(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Validate a `YYYY-MM-DD` override string from `?daily=YYYY-MM-DD`.
pub fn parse_date_override(s: &str) -> Option<String> {
    let b = s.trim().as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1970..=2999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Deterministic FNV-1a + finalizer hash of a date string (`YYYY-MM-DD`).
pub fn date_seed(date: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in b"pettu-daily-v1:".iter().chain(date.as_bytes()) {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h.max(1)
}

/// Small self-contained deterministic PRNG (SplitMix32-style) — platform-neutral.
#[derive(Clone)]
struct DailyRng(u32);

impl DailyRng {
    fn new(seed: u32) -> Self {
        DailyRng(seed)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x85EB_CA6B);
        z = (z ^ (z >> 13)).wrapping_mul(0xC2B2_AE35);
        z ^ (z >> 16)
    }
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next_f32()
    }
    fn range_usize(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo {
            return lo;
        }
        lo + (self.next_u32() as usize) % (hi - lo + 1)
    }
}

pub struct DailyLevel {
    pub date: String,
    pub seed: u32,
    pub layout_hash: u32,
    pub level: Level,
}

fn hash_f32(h: &mut u32, v: f32) {
    let q = (v * 100.0).round() as i32;
    for b in q.to_le_bytes() {
        *h ^= b as u32;
        *h = h.wrapping_mul(0x0100_0193);
    }
}

/// Stable layout hash covering rocks, paths, spawns, wind, fog and beam range.
pub fn level_layout_hash(l: &Level) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &(p, r) in &l.rocks {
        hash_f32(&mut h, p.x);
        hash_f32(&mut h, p.y);
        hash_f32(&mut h, r);
    }
    for path in &l.paths {
        hash_f32(&mut h, path.len() as f32);
        for &p in path {
            hash_f32(&mut h, p.x);
            hash_f32(&mut h, p.y);
        }
    }
    for &(t, pi) in &l.spawns {
        hash_f32(&mut h, t);
        hash_f32(&mut h, pi as f32);
    }
    hash_f32(&mut h, l.wind.x);
    hash_f32(&mut h, l.wind.y);
    hash_f32(&mut h, l.fog);
    hash_f32(&mut h, l.beam_range);
    h
}

fn generate_candidate(base_seed: u32, sub: u32) -> Level {
    let sub_seed = base_seed.wrapping_add(sub.wrapping_mul(0x9E37_79B9));
    let mut rng = DailyRng::new(sub_seed);
    let land = pettu_land();

    // Pick 4 or 5 distinct channels out of the 8 archipelago routes.
    let mut routes = all_routes();
    let mut order: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
    for i in (1..order.len()).rev() {
        let j = rng.range_usize(0, i);
        order.swap(i, j);
    }
    let route_count = rng.range_usize(4, 5);
    let mut paths: Vec<Vec<Vec2>> = Vec::with_capacity(route_count);
    for &idx in order.iter().take(route_count) {
        let mut path = std::mem::take(&mut routes[idx]);
        // Slightly vary middle waypoints while keeping start and harbor anchored.
        let len = path.len();
        for p in path.iter_mut().take(len.saturating_sub(2)).skip(1) {
            let candidate = vec2(
                (p.x + rng.range(-5.0, 5.0)).clamp(14.0, CORE - 14.0),
                (p.y + rng.range(-5.0, 5.0)).clamp(14.0, CORE - 14.0),
            );
            let clear_land = land.iter().all(|&(c, r)| (candidate - c).length() > r + CHANNEL_CLEARANCE + 4.0);
            if clear_land {
                *p = candidate;
            }
        }
        paths.push(path);
    }

    // Generate 15-18 rocks: most flanking active channels so drifting in the dark
    // is genuinely dangerous, plus a few outer skerries.
    let rock_count = rng.range_usize(15, 18);
    let mut rocks: Vec<(Vec2, f32)> = Vec::with_capacity(rock_count);
    for i in 0..rock_count {
        let r = rng.range(3.0, 4.8);
        let pos = if i < rock_count - 3 {
            let path = &paths[i % paths.len()];
            let seg = rng.range_usize(0, path.len().saturating_sub(3));
            let t = rng.range(0.25, 0.8);
            let base = path[seg].lerp(path[seg + 1], t);
            let dir = (path[seg + 1] - path[seg]).normalize_or_zero();
            let perp = vec2(-dir.y, dir.x);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let off = r + CHANNEL_CLEARANCE + rng.range(2.0, 9.0);
            base + perp * side * off
        } else {
            vec2(rng.range(16.0, CORE - 16.0), rng.range(16.0, CORE - 16.0))
        };
        let pos = vec2(pos.x.clamp(12.0, CORE - 12.0), pos.y.clamp(12.0, CORE - 12.0));
        // Skip rocks that overlap Pettu island or sit right on top of another rock.
        let hits_land = land.iter().any(|&(c, lr)| (pos - c).length() < lr + r + 5.0);
        let hits_rock = rocks.iter().any(|&(c, rr)| (pos - c).length() < rr + r + 3.0);
        if !hits_land && !hits_rock {
            rocks.push((pos, r));
        }
    }

    // Difficulty around level 3-4: 8-10 boats, real wind, optional fog/lightning.
    let boat_count = rng.range_usize(8, 10);
    let spacing = rng.range(5.9, 6.9);
    const RHYTHM: [f32; 5] = [0.0, 0.30, -0.22, 0.14, -0.26];
    let mut spawns = Vec::with_capacity(boat_count);
    let mut last_path = usize::MAX;
    for i in 0..boat_count {
        let t = 0.5 + i as f32 * spacing + if i == 0 { 0.0 } else { RHYTHM[i % 5] * spacing };
        let mut pi = rng.range_usize(0, paths.len() - 1);
        if pi == last_path && paths.len() > 1 {
            pi = (pi + 1) % paths.len();
        }
        last_path = pi;
        spawns.push((t, pi));
    }

    let wind_ang = rng.range(0.0, TAU);
    let wind_mag = rng.range(1.7, 2.8);
    let wind = vec2(wind_ang.cos(), wind_ang.sin()) * wind_mag;

    let flavor = rng.range_usize(0, 2);
    let (fog, beam_range, rain, lightning) = match flavor {
        // Foggy squall (L4-ish)
        0 => (rng.range(0.55, 0.85), rng.range(98.0, 114.0), rng.range(0.35, 0.65), None),
        // Storm gale with lightning (L3/L5-ish)
        1 => (rng.range(0.0, 0.2), rng.range(135.0, 150.0), rng.range(0.7, 1.0), Some((6.5, 13.0))),
        // Mixed misty wind
        _ => (rng.range(0.25, 0.45), rng.range(115.0, 134.0), rng.range(0.55, 0.85), Some((9.0, 16.0))),
    };

    // Start beam pointing roughly away from the first boat so the player engages right away.
    let first_start = paths[spawns[0].1][0] - LIGHTHOUSE;
    let start_angle = first_start.y.atan2(first_start.x) + 1.1;

    let raw = Level {
        number: 0,
        name: "Daily Storm",
        intro: "Same storm for every keeper today",
        rocks,
        land,
        paths,
        spawns,
        allowed_wrecks: 2,
        wind,
        fog,
        rain,
        beam_range,
        lightning,
        start_angle,
        seed: sub_seed,
    };
    let mut settled = settle_rocks(raw);
    // Drop any rock pushed outside the visible playfield or into Pettu island.
    settled.rocks.retain(|&(p, r)| {
        p.x > 6.0
            && p.x < CORE - 6.0
            && p.y > 6.0
            && p.y < CORE - 6.0
            && settled.land.iter().all(|&(c, lr)| (p - c).length() > lr + r + 2.0)
    });
    settled
}

fn is_valid_daily(l: &Level) -> bool {
    if l.paths.is_empty() || l.spawns.is_empty() {
        return false;
    }
    // 1. Every channel ends at harbor and stays clear of all rocks and land.
    for path in &l.paths {
        if path.len() < 2 || (*path.last().unwrap() - HARBOR).length() > 0.5 {
            return false;
        }
        for w in path.windows(2) {
            for &(c, r) in l.rocks.iter().chain(l.land.iter()) {
                if seg_dist(c, w[0], w[1]) <= r + CHANNEL_CLEARANCE {
                    return false;
                }
            }
        }
    }
    // 2. Full light wins with 0 wrecks.
    {
        let mut w = World::new(l.clone());
        w.beam.half_width = 10.0;
        w.beam.range = 1000.0;
        let mut ev = Vec::new();
        while w.outcome == Outcome::Playing && w.time < 260.0 {
            w.update(1.0 / 30.0, BeamInput::None, &mut ev);
        }
        if w.outcome != Outcome::Won || w.wrecks != 0 {
            return false;
        }
    }
    // 3. Idle play loses (level actually requires lighting boats).
    {
        let mut w = World::new(l.clone());
        let mut ev = Vec::new();
        while w.outcome == Outcome::Playing && w.time < 260.0 {
            w.update(1.0 / 30.0, BeamInput::None, &mut ev);
        }
        if w.outcome != Outcome::Lost {
            return false;
        }
    }
    // 4. Autopilot wins (level is fair and beatable).
    {
        let mut w = World::new(l.clone());
        let mut ap = Autopilot::new();
        let mut ev = Vec::new();
        while w.outcome == Outcome::Playing && w.time < 260.0 {
            let inp = ap.input(&w);
            w.update(1.0 / 30.0, inp, &mut ev);
        }
        if w.outcome != Outcome::Won {
            return false;
        }
    }
    true
}

/// Generate a guaranteed-valid Daily Storm level for `date` (`YYYY-MM-DD`).
pub fn daily_level(date: &str) -> DailyLevel {
    let base_seed = date_seed(date);
    for sub in 0..64u32 {
        let lvl = generate_candidate(base_seed, sub);
        if is_valid_daily(&lvl) {
            let layout_hash = level_layout_hash(&lvl);
            return DailyLevel {
                date: date.to_string(),
                seed: base_seed,
                layout_hash,
                level: lvl,
            };
        }
    }
    // Deterministic fallback (should never be hit, tested across many dates).
    let mut lvl = crate::levels::level(3);
    lvl.number = 0;
    lvl.name = "Daily Storm";
    lvl.intro = "Same storm for every keeper today";
    lvl.seed = base_seed;
    let layout_hash = level_layout_hash(&lvl);
    DailyLevel {
        date: date.to_string(),
        seed: base_seed,
        layout_hash,
        level: lvl,
    }
}

/// Per-boat result in spawn order: `true` = saved, `false` = wrecked/not saved.
pub fn boat_results(world: &World) -> Vec<bool> {
    let total = world.total_boats();
    let mut out = vec![false; total];
    for b in &world.boats {
        if b.id < total {
            out[b.id] = b.state == BoatState::Saved;
        }
    }
    out
}

pub fn format_time(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Share text for a finished Daily Storm run.
pub fn share_text(date: &str, results: &[bool], won: bool, stars: u8, secs: f32) -> String {
    let saved = results.iter().filter(|&&ok| ok).count();
    let total = results.len();
    let row: String = results.iter().map(|&ok| if ok { '⛵' } else { '💥' }).collect();
    let got_stars = if won { stars.min(3) } else { 0 };
    let star_str: String = (0..3).map(|i| if i < got_stars { '★' } else { '☆' }).collect();
    let time_str = format_time(secs);
    format!(
        "Pettu Lighthouse · Daily Storm {date}\n🌩️ {row} {saved}/{total} saved {star_str} {time_str}\n{DAILY_SHARE_URL}"
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyBest {
    pub date: String,
    pub saved: usize,
    pub total: usize,
    pub stars: u8,
    pub secs: u32,
}

impl DailyBest {
    pub fn load_for(date: &str) -> Option<Self> {
        let raw = crate::platform::store_get(DAILY_SAVE_KEY)?;
        let parts: Vec<&str> = raw.trim().split(',').collect();
        if parts.len() != 5 || parts[0] != date {
            return None;
        }
        let saved: usize = parts[1].parse().ok()?;
        if saved == 0 {
            return None;
        }
        Some(DailyBest {
            date: parts[0].to_string(),
            saved,
            total: parts[2].parse().ok()?,
            stars: parts[3].parse::<u8>().ok()?.min(3),
            secs: parts[4].parse().ok()?,
        })
    }

    pub fn is_better_than(&self, prev: &DailyBest) -> bool {
        (self.stars, self.saved, std::cmp::Reverse(self.secs))
            > (prev.stars, prev.saved, std::cmp::Reverse(prev.secs))
    }

    /// True only when at least one boat was saved AND this run beats `prev` (if any).
    pub fn qualifies_as_new_best(&self, prev: Option<&DailyBest>) -> bool {
        self.saved > 0 && prev.is_none_or(|p| p.saved == 0 || self.is_better_than(p))
    }

    pub fn save(&self) {
        let s = format!("{},{},{},{},{}", self.date, self.saved, self.total, self.stars, self.secs);
        crate::platform::store_set(DAILY_SAVE_KEY, &s);
    }
}

/// Format the Daily Storm result panel summary line.
pub fn result_summary(saved: usize, total: usize, new_best: bool, best: Option<&DailyBest>) -> String {
    if new_best && saved > 0 {
        format!("{saved}/{total} saved · new best")
    } else if let Some(b) = best.filter(|b| b.saved > 0) {
        format!("{saved}/{total} saved · best today: {}/{}", b.saved, b.total)
    } else {
        format!("{saved}/{total} saved")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_civil_dates_are_exact() {
        assert_eq!(utc_date_from_epoch(0), (1970, 1, 1));
        assert_eq!(utc_date_from_epoch(951_782_400), (2000, 2, 29)); // leap year
        assert_eq!(utc_date_from_epoch(1_796_947_200), (2026, 12, 11));
        assert_eq!(utc_date_from_epoch(1_796_947_200 + 86_399), (2026, 12, 11));
        assert_eq!(utc_date_from_epoch(1_796_947_200 + 86_400), (2026, 12, 12));
    }

    #[test]
    fn daily_is_deterministic_and_valid_across_dates() {
        let a = daily_level("2026-12-11");
        let b = daily_level("2026-12-11");
        assert_eq!(a.seed, b.seed);
        assert_eq!(a.layout_hash, b.layout_hash);
        assert_eq!(a.level.rocks.len(), b.level.rocks.len());

        let c = daily_level("2026-12-12");
        assert_ne!(a.seed, c.seed);
        assert_ne!(a.layout_hash, c.layout_hash);

        // Validate 30 consecutive days all produce valid, clear, winnable levels.
        let base = 1_796_947_200i64;
        for day in 0..30 {
            let (y, m, d) = utc_date_from_epoch(base + day * 86_400);
            let ds = format!("{y:04}-{m:02}-{d:02}");
            let dl = daily_level(&ds);
            assert!(is_valid_daily(&dl.level), "daily {ds} failed validation");
        }
    }

    #[test]
    fn share_text_matches_format() {
        let txt = share_text("2026-12-11", &[true, true, false, true, true, true], true, 2, 64.2);
        assert_eq!(
            txt,
            "Pettu Lighthouse · Daily Storm 2026-12-11\n🌩️ ⛵⛵💥⛵⛵⛵ 5/6 saved ★★☆ 1:04\nhttps://knybbe.github.io/pettu-lighthouse/?daily"
        );
        let lost = share_text("2026-12-11", &[false, false, false, false], false, 1, 35.0);
        assert!(lost.contains("0/4 saved ☆☆☆ 0:35"));
    }

    #[test]
    fn daily_new_best_requires_saved_and_beating_prev() {
        let zero = DailyBest { date: "2026-12-11".into(), saved: 0, total: 10, stars: 0, secs: 57 };
        let five = DailyBest { date: "2026-12-11".into(), saved: 5, total: 10, stars: 0, secs: 60 };
        let eight = DailyBest { date: "2026-12-11".into(), saved: 8, total: 10, stars: 1, secs: 70 };
        let eight_slower = DailyBest { date: "2026-12-11".into(), saved: 8, total: 10, stars: 1, secs: 80 };

        // 0 saved is never a new best, even with no previous score.
        assert!(!zero.qualifies_as_new_best(None));
        assert_eq!(result_summary(0, 10, false, None), "0/10 saved");
        assert_eq!(result_summary(0, 10, true, None), "0/10 saved");

        // Positive saved with no previous best is a new best.
        assert!(five.qualifies_as_new_best(None));
        assert_eq!(result_summary(5, 10, true, Some(&five)), "5/10 saved · new best");

        // Lower or zero score when a previous best exists shows "best today: x/y".
        assert!(!zero.qualifies_as_new_best(Some(&five)));
        assert_eq!(result_summary(0, 10, false, Some(&five)), "0/10 saved · best today: 5/10");
        assert!(!eight_slower.qualifies_as_new_best(Some(&eight)));
        assert_eq!(result_summary(8, 10, false, Some(&eight)), "8/10 saved · best today: 8/10");

        // Beating previous best qualifies as new best.
        assert!(eight.qualifies_as_new_best(Some(&five)));
        assert_eq!(result_summary(8, 10, true, Some(&eight)), "8/10 saved · new best");

        // Legacy 0-saved best is ignored as a previous best.
        assert!(five.qualifies_as_new_best(Some(&zero)));
        assert_eq!(result_summary(0, 10, false, Some(&zero)), "0/10 saved");
    }
}
