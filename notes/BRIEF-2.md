# Brief addition: Daily Storm mode (virality)

Add a "Daily Storm" mode, reachable from the title screen and the map (clearly labelled button, e.g. "Daily Storm · 2026-12-11").
- A procedurally generated level seeded from the current UTC date (YYYY-MM-DD -> deterministic hash -> seed). Identical for everyone on the same UTC date: same rocks, channels, spawn schedule, wind, fog. Get the UTC date from JS (Date) via a tiny JS plugin function or from macroquad/miniquad `date::now()` (seconds since epoch, UTC) -> compute the civil date in Rust. Use your own deterministic PRNG (don't depend on platform rand differences). Difficulty around level 3-4. Generated levels must be valid: every channel path must be clear of rocks and reach the harbor (validate, re-roll sub-seed deterministically if invalid).
- Debug hook: ?daily=YYYY-MM-DD overrides the date (for tests), and debug=1 logs the seed.
- Result panel after a daily run: per-boat emoji row in spawn order (⛵ saved via 🟨? keep it simple: 🚤/⛵ = saved, 💥 = wrecked), stars, time, e.g.
    Pettu Lighthouse · Daily Storm 2026-12-11
    🌩️ ⛵⛵💥⛵⛵⛵ 5/6 saved ★★☆
    https://knybbe.github.io/pettu-lighthouse/?daily
  Share button: uses navigator.share({text}) when available, else navigator.clipboard.writeText, else a fallback textarea/prompt; show a "Copied!" toast. This needs a small JS plugin (miniquad plugin registering a JS function that Rust calls with the string) — the button tap must trigger the share within the user-gesture (call the JS from the touch/mouse-up handler frame; if the browser rejects, fall back to clipboard). Opening the URL with ?daily goes straight to today's Daily Storm after the title tap.
- Remember today's best daily result in localStorage (if storage exists) and show it on the button.
- Extend the e2e: play the daily with ?daily=2026-12-11&debug=1 twice and assert the logged seed + level layout hash are identical; stub navigator.share / clipboard in the page and assert the share text format after finishing (win or lose).
- Update README, notes/STATUS.md. Commit as Kim Nyberg <kny@iki.fi>. Do not push. Re-run full e2e + screenshot matrix and look at the shots (include a daily result panel shot).
