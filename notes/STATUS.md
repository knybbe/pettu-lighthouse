# Pettu Lighthouse: status (v0.2.0, Preview)

_Updated 2026-12-12._

## v0.2.0: core gameplay rework

The v0.1.2 playtest said it was "not that fun, controls are still wonky, and
it is basically just watching timers and trying to hit the boats with light
all the time". v0.2.0 replaces the loop so that every few seconds there is a
choice about which boat to help:

- **Tap-to-aim** (`src/main.rs`, `sim::Aim`). Tap or click a boat and the
  beam locks on and tracks it until the next tap. Tap or drag on the sea to
  aim at a spot. The beam turns at a fixed speed (1.7 rad/s, +40 % per
  upgrade level). A gold crosshair marks a point target and a rotating gold
  bracket marks a locked boat. Tapping a target relights the lamp if it was
  off. The joystick is gone completely: `src/joystick.rs`, its title/pause
  toggles, a11y button, telemetry and e2e suite. The page calls
  `localStorage.removeItem("pettu-lighthouse-joystick-side")` at startup.
- **Lamp oil** (`sim::BeamMode`, `World::burn_rate`). The tank holds 120
  units. Narrow focus: half-width 0.15 rad, reach 150, 0.6/s. Wide flood:
  half-width 0.46, reach 74, 1.35/s. The lamp can be switched off (0/s), and
  the parked second lens costs +0.25/s. Wide all night runs dry at about
  89 s, before dawn on every night (asserted in a test), and focus alone lasts
  200 s. An empty tank turns the beam off. The small harbour glow stays, so
  boats drift. Oil refills each night, and oil left adds 2 points per unit.
- **Fog banks** (`sim::Fog`, `render::draw_fog`). There are 1–3 soft
  patches that drift and wrap. Rocks under fog (cover > 0.35) are hidden in
  the dark pass and only show where the beam or lens lights them. They then
  stay faintly remembered for 4 s (`MEMORY_TIME`). Captains avoid only the
  rocks that are visible.
- **Guiding boats** (`World::update`). Boats arrive at the sea edge on one
  of the night's channels. Arrivals are staggered (`spawn_every` ×0.8–1.2),
  start early when fewer than 2 boats are sailing, and are capped at
  `max_boats` (3–4), so 2–4 boats compete for the light. A lit boat (beam,
  lens, harbour glow or lightning, plus 0.6 s grace) steers to its next
  channel waypoint at speed 7. It skips waypoints it has already passed and
  picks the nearest clear heading around visible rocks with a 12 px
  look-ahead. An unlit boat keeps its heading at 80 % speed and drifts with
  the full current. Every bend has a rock dead ahead, so holding course in
  the dark ends on a rock. Rocks and land wreck a boat, and leaving the map
  counts as lost.
  **Danger cue instead of timers**: each unlit boat simulates its drift 5 s
  ahead. If it would hit something, it gets a blinking red ring (faster
  under 2 s) and a red "!" badge. Lit, steering boats show a faint gold
  ring. There are no trust or patience meters.
- **Nights, run and upgrades** (`src/nights.rs`). Nights are generated from
  a seed: pick 2–4 of the 8 channels, add rocks past bends, flanking rocks
  and skerries, fog banks and a current, and settle every rock to keep 5.5 px
  of clearance from all channels. A candidate is only used if the bot keeper
  wins it with at most 1 wreck and an idle keeper loses it
  (`sim::valid_night`). Otherwise the sub-seed is rolled, up to 24 tries.
  Difficulty for nights 1–5: goal 6/7/8/9/10 boats, 2/3/3/4/4 channels, spawn
  every 9.0/8.0/7.4/6.8/6.3 s, current 1.4–2.7 px/s, 1/2/2/3/3 fog banks,
  lightning on night 5. A night is lost at 3 wrecks or at dawn
  (`120 s + goal × spawn_every`). After each won night you pick 1 of 3
  upgrades: Bigger oil tank (+35 %, ×3), Oiled gears (beam +40 %, ×2),
  Foghorn (button H: all boats at 40 % speed for 4 s, cooldown 20 s, or 12 s
  at level 2), Second lens (L: park a 0.13 rad / 105 reach beam), Harbour
  lanterns (glow +30 %, ×2), Trusted captains (turn +35 %, a little faster),
  Clean wick (−25 % burn, ×2). Flow: title → night 1 → upgrade → … → night
  5 → victory, or run over on any lost night. Both panels have Share / Again
  / Title. Score: 100 per boat home + 25 × streak (capped at 8), +300 for a
  night without wrecks, +2 per unit of oil left. The best run is stored in
  `pettu-lighthouse-run-v2` (`score,nights`).
- **Daily Storm** is kept as **one deterministic night** (date-seeded via
  FNV-1a, validated the same way). It has 4 channels, 3 fog banks,
  lightning, goal 7 and base keeper stats, so results are comparable and it's
  a quick one-sitting challenge. Stars: 3 for no wrecks, 2 for one, 1
  otherwise. The best result is stored in `pettu-lighthouse-daily-v2` (the
  key was bumped because scoring changed). Share text:
  `Pettu Lighthouse · Daily Storm DATE` / `🌩️ ⛵💥⛵… N home ★★☆ m:ss` /
  `…/?daily`. The emoji row only lists boats that finished (home or
  wrecked).
- **Glyph atlas / glBindTexture fix** (`src/ui.rs`). The root cause was that
  macroquad caches glyphs at `ceil(font_size × dpi)`, but v0.1.x warmed the
  raw sizes `[16,24,36,56]` and then passed those device sizes as
  `font_size`. On DPR-2 screens every glyph was cached at 32/48/72/112 px
  lazily, mid-session, which grew the atlas and deleted its texture while
  batches still used it. Now `warm_fonts` picks logical sizes whose device
  size it pre-rasterises (and re-warms only if the DPI changes). `font_px`
  snaps to them, and any character outside the warmed set is replaced with
  `?`, so the atlas can't grow mid-session. The e2e fails on any console
  message that mentions `glBindTexture` / deleted texture /
  `INVALID_OPERATION`. The tablet 820×1180 shots pass clean.
- **Phone-first layout.** Portrait and desktop use a 2-row top HUD: pause,
  night `N2/5`, boats home/goal, wrecks/limit, score, mute, and below them a
  full-width OIL gauge with %. A bottom control bar holds a big FOCUS/FLOOD
  toggle (right thumb, ≥132×64 CSS px) and the LAMP, HORN and LENS buttons
  on the left (≥48×64). Short landscape (844×390) uses a left stats column
  with a vertical oil gauge and a right controls column. All targets are
  ≥44 px. Safe-area insets are padding in CSS. The first-night hint ("Tap a
  boat to light its way home", then "FOCUS reaches far · FLOOD is wide but
  burns 2x oil") sits at the bottom of the field, above the controls.
- **Accessibility.** The hidden button layer now has one "Light boat N"
  button per boat on the water plus "Light the harbour approach". Toggles
  ("Wide flood beam", "Lamp", "Second lens parked", "Sound") carry
  `aria-pressed`. Arrow keys move between hidden buttons (roving), and Tab
  works too. The focused control or boat gets the canvas focus ring. With the
  canvas focused, arrow keys cycle a target cursor (focus ring) and
  Enter/Space selects. F/O/H/L/P/M are shortcuts, and 1/2/3 pick upgrades.
  The canvas `aria-label` describes the new controls. aria-live announces
  night start, pause, mode/lamp changes, out of oil, upgrades and results.

## Kept from v0.1.x

Web shell with the Yearly Labs theme (light/dark), Preview pill,
lazy-loaded wasm with a progress %, WebGL/timeout error card, Share
(navigator.share → clipboard → textarea → prompt) with a toast, the
two-render-target dithered lighting shader (now with a second-lens cone),
synthesised audio and the proprietary licence.

## Tests

- `cargo test`: 15 tests. Oil burn per mode (focus 0.6/s, flood 2–2.5×
  focus, off 0, wide runs dry before dawn), empty oil turns the beam off, a
  lit boat reaches the harbour on every route, an unlit boat drifts into a
  rock, the danger warning comes before the wreck, the bot keeper wins nights
  1–5 while idle loses each of them on wrecks, dawn ends a night, upgrade
  effects (tank, turn speed measured, wick, glow, lens one-shot, foghorn
  cooldown, lens lights a parked spot), fog hides rocks until lit then
  remembers for 4 s, Daily determinism and validity over 10 dates, Daily
  share/new-best formatting, run share format. `cargo clippy --all-targets`
  is clean on native and `wasm32-unknown-unknown`.
- `tests/e2e/run.mjs` (Playwright + axe, SwiftShader). Fails on any console
  error, page error, failed request or WebGL texture warning.
  - `a11y`: axe with no rules disabled on loading, game and error card, in
    light and dark. Canvas role/tabindex/label, with no joystick mentions;
    the old joystick key is removed at startup. Sound `aria-pressed`. Tab
    focus rings (pixel-diffed) on Play, Sound, Pause, the mode toggle and
    Resume. Activating the mode toggle flips `aria-pressed`. Tab to "Light
    boat 1" + Enter locks that boat. Arrow keys rove in the hidden layer.
    Canvas ArrowRight×2 + Enter locks the cycled target. The F key works.
    Pause menu labels, mute `aria-pressed=false`, resume, aria-live.
  - `session`: 412×915 touch (CDP touchscreen taps on boats from telemetry)
    and 1440×900 mouse, at `speed=2`. Win night 1 by tapping boats, get 3
    offers, tap the first card (pick event, night 2 starts), do nothing and
    lose night 2 on wrecks, run-over panel, best run stored, "Again" starts a
    new run.
  - `daily`: `?daily=2026-12-11` on phone (idle, stubbed `navigator.share`)
    and desktop (bot, stubbed clipboard). Same seed/hash, exact Share format,
    "Shared!" / "Copied!" toast.
  - `shots`: 412×915, 360×780, 844×390, 820×1180 and 1440×900, each in light
    and dark: loading, title, night 3 in progress (fog + ≥2 boats), upgrade
    picker, run over. Uses `night=3&goal=2&speed=2`.

### Last results

- `cargo test`: 15 passed. `cargo clippy --all-targets` and
  `cargo clippy --target wasm32-unknown-unknown`: 0 warnings.
- Local e2e (2026-12-12, `python3 -m http.server` on 127.0.0.1:8765): all
  four suites **PASSED**, run separately (`a11y`, `session`, `daily`,
  `shots`) because a combined run is longer than the local 10-minute command
  limit. Console was clean in every context, including the tablet 820×1180
  passes, with no glBindTexture or deleted-texture warnings. Session: phone
  and desktop both won night 1 by tapping boats (0 wrecks), picked "Clean
  wick", and lost idle night 2 on wrecks. Daily: seed 2605881371, hash
  f243fbe1, identical on both runs (the phone run was idle and lost; the
  desktop bot got 6 of 7 home and lost). Screenshots were reviewed at all 5
  viewports in light and dark for HUD/control/panel overlap.
- **Live e2e** against https://knybbe.github.io/pettu-lighthouse/ (badge
  `v0.2.0 · 680628d`, cache-busted, after the Pages workflow succeeded):
  `a11y`, `session`, `daily` and the 10-pass `shots` matrix all **PASSED**,
  with 0 console/WebGL errors. Daily seed/hash matched locally
  (2605881371 / f243fbe1). Screenshots are in `shots-020/` (untracked).

## Sizes

- wasm (release, `opt-level = "z"`, LTO, strip; no `wasm-opt`):
  **502,618 bytes raw, 196,664 bytes gzip** (target ≤ 250 KB gzip).
- `mq_js_bundle.js` 37,407 bytes, `index.html` 21,321 bytes.

## Known weaknesses

- Boats are small on tall phones (the 188 px world has to fit 360–412 px of
  width). The tap hit radius is generous (32 CSS px or 9 world px), but
  boats sitting close together can be hard to tell apart.
- Balance has been tuned against the bot keeper and the e2e tapper, not
  against human playtests. The Daily Storm is fairly hard (the e2e bot
  brought 6 of 7 boats home and lost).
- Lit captains follow the fixed channel. "Steer toward the aim point" is
  only indirect, through what the beam reveals (they avoid visible rocks).
  Pointing at open sea doesn't redirect a boat.
- No boat–boat collisions, and the beam isn't occluded by rocks or islands.
- The upgrade pool is small (7) and there is no run seed display or replay.
- The Share text uses emoji. The in-canvas font is ProggyClean, so canvas
  text sticks to the pre-warmed ASCII + åäö set.
- The headless e2e runs on SwiftShader. Real mobile GPU frame times are not
  benchmarked.
