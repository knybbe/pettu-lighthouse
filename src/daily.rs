//! Daily Storm: deterministic UTC-seeded level generator, validation, share
//! formatting and best-result storage.

use crate::nights::{self, Night};

pub const DAILY_SAVE_KEY: &str = "pettu-lighthouse-daily-v2";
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

pub struct DailyNight {
    pub date: String,
    pub seed: u32,
    pub layout_hash: u32,
    pub night: Night,
}

fn hash_f32(h: &mut u32, v: f32) {
    let q = (v * 100.0).round() as i32;
    for b in q.to_le_bytes() {
        *h ^= b as u32;
        *h = h.wrapping_mul(0x0100_0193);
    }
}

/// Stable layout hash covering rocks, routes, fog, current and pacing.
pub fn night_layout_hash(n: &Night) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &(p, r) in &n.rocks {
        hash_f32(&mut h, p.x);
        hash_f32(&mut h, p.y);
        hash_f32(&mut h, r);
    }
    for path in &n.routes {
        hash_f32(&mut h, path.len() as f32);
        for &p in path {
            hash_f32(&mut h, p.x);
            hash_f32(&mut h, p.y);
        }
    }
    for f in &n.fog {
        hash_f32(&mut h, f.pos.x);
        hash_f32(&mut h, f.pos.y);
        hash_f32(&mut h, f.r);
    }
    hash_f32(&mut h, n.current.x);
    hash_f32(&mut h, n.current.y);
    hash_f32(&mut h, n.goal as f32);
    hash_f32(&mut h, n.wreck_limit as f32);
    hash_f32(&mut h, n.spawn_every);
    hash_f32(&mut h, n.oil_bonus);
    hash_f32(&mut h, n.speed_mul);
    h
}

/// The Daily Storm: one validated night, identical for every keeper on `date`.
pub fn daily_night(date: &str) -> DailyNight {
    let seed = date_seed(date);
    let night = nights::night(0, seed, &nights::daily_difficulty());
    DailyNight { date: date.to_string(), seed, layout_hash: night_layout_hash(&night), night }
}

pub fn format_time(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Share text for a finished Daily Storm run.
pub fn share_text(date: &str, results: &[bool], won: bool, stars: u8, secs: f32) -> String {
    let saved = results.iter().filter(|&&ok| ok).count();
    let row: String = results.iter().map(|&ok| if ok { '⛵' } else { '💥' }).collect();
    let got_stars = if won { stars.min(3) } else { 0 };
    let star_str: String = (0..3).map(|i| if i < got_stars { '★' } else { '☆' }).collect();
    let time_str = format_time(secs);
    format!(
        "Pettu Lighthouse · Daily Storm {date}\n🌩️ {row} {saved} home {star_str} {time_str}\n{DAILY_SHARE_URL}"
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
        format!("{saved}/{total} home · new best")
    } else if let Some(b) = best.filter(|b| b.saved > 0) {
        format!("{saved}/{total} home · best today: {}/{}", b.saved, b.total)
    } else {
        format!("{saved}/{total} home")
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
    fn daily_is_deterministic_and_valid() {
        let a = daily_night("2026-12-11");
        let b = daily_night("2026-12-11");
        assert_eq!(a.seed, b.seed);
        assert_eq!(a.layout_hash, b.layout_hash);
        let c = daily_night("2026-12-12");
        assert_ne!(a.seed, c.seed);
        assert_ne!(a.layout_hash, c.layout_hash);
        let base = 1_796_947_200i64;
        for day in 0..20 {
            let (y, m, d) = utc_date_from_epoch(base + day * 86_400);
            let ds = format!("{y:04}-{m:02}-{d:02}");
            let dn = daily_night(&ds);
            assert!(crate::sim::valid_night(&dn.night), "daily {ds} failed validation");
            assert_eq!(dn.night.fog.len(), 2);
            assert_eq!(dn.night.wreck_limit, 4);
            assert!(dn.night.oil_bonus > 0.0);
            assert!(dn.night.speed_mul < 1.0);
        }
        // A slower human-paced keeper (0.85s reaction) should also win 2026-12-11.
        let dn = daily_night("2026-12-11");
        let mut slow_keeper = crate::sim::Keeper::default();
        slow_keeper.react = 0.85;
        let res = crate::sim::simulate(&dn.night, &crate::sim::Stats::default(), Some(&mut slow_keeper), 1.0 / 30.0);
        assert_eq!(res.outcome, crate::sim::Outcome::Won, "slower human-paced keeper should win eased Daily Storm");
    }

    #[test]
    fn share_text_matches_format() {
        let txt = share_text("2026-12-11", &[true, true, false, true, true, true], true, 2, 64.2);
        assert_eq!(
            txt,
            "Pettu Lighthouse · Daily Storm 2026-12-11\n🌩️ ⛵⛵💥⛵⛵⛵ 5 home ★★☆ 1:04\nhttps://knybbe.github.io/pettu-lighthouse/?daily"
        );
        let lost = share_text("2026-12-11", &[false, false, false, false], false, 1, 35.0);
        assert!(lost.contains("💥💥💥💥 0 home ☆☆☆ 0:35"));
    }

    #[test]
    fn daily_new_best_requires_saved_and_beating_prev() {
        let zero = DailyBest { date: "2026-12-11".into(), saved: 0, total: 10, stars: 0, secs: 57 };
        let five = DailyBest { date: "2026-12-11".into(), saved: 5, total: 10, stars: 0, secs: 60 };
        let eight = DailyBest { date: "2026-12-11".into(), saved: 8, total: 10, stars: 1, secs: 70 };
        let eight_slower = DailyBest { date: "2026-12-11".into(), saved: 8, total: 10, stars: 1, secs: 80 };

        // 0 saved is never a new best, even with no previous score.
        assert!(!zero.qualifies_as_new_best(None));
        assert_eq!(result_summary(0, 10, false, None), "0/10 home");
        assert_eq!(result_summary(0, 10, true, None), "0/10 home");

        // Positive saved with no previous best is a new best.
        assert!(five.qualifies_as_new_best(None));
        assert_eq!(result_summary(5, 10, true, Some(&five)), "5/10 home · new best");

        // Lower or zero score when a previous best exists shows "best today: x/y".
        assert!(!zero.qualifies_as_new_best(Some(&five)));
        assert_eq!(result_summary(0, 10, false, Some(&five)), "0/10 home · best today: 5/10");
        assert!(!eight_slower.qualifies_as_new_best(Some(&eight)));
        assert_eq!(result_summary(8, 10, false, Some(&eight)), "8/10 home · best today: 8/10");

        // Beating previous best qualifies as new best.
        assert!(eight.qualifies_as_new_best(Some(&five)));
        assert_eq!(result_summary(8, 10, true, Some(&eight)), "8/10 home · new best");

        // Legacy 0-saved best is ignored as a previous best.
        assert!(five.qualifies_as_new_best(Some(&zero)));
        assert_eq!(result_summary(0, 10, false, Some(&zero)), "0/10 home");
    }
}
