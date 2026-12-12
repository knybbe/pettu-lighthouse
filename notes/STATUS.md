# Pettu Lighthouse: status (v0.2.1, Preview)

_Updated 2026-12-12._

## v0.2.1: readability polish

Six visual and balance fixes on top of the v0.2.0 loop (no gameplay rule changes otherwise):

- **Bigger, separable boats** (`render::draw_boat`, `render::BOAT_COLORS`, `App::draw_overlays`). Boat sprites are ~2.3× larger (~16×7 world px, ~32 CSS px long on a 412 px phone) with a dark contrasting outer rim, bright ivory/silver hull, angled white sail, V-wake, and per-boat colour (`id % 6`: cyan, amber, emerald, violet, yellow, coral) applied to the deck band, glowing bow lantern halo and 3 alternating stern flag shapes. Collision physics keep `BOAT_RADIUS = 2.0`. The status ring radius is 11.2 world px, the tap hit radius is `max(32 CSS px, 12 × zoom)` (≥64 CSS px diameter), and the focus/lock target box is `≥44×44` CSS px with a dark-haloed gold lock bracket and white-rimmed red `!` danger badge.
- **Readable harbour and safe channels** (`render::draw_harbor`, `render::draw_channels`, `App::draw_overlays`). The harbour at `(90, 113)` now has twin wooden piers with warm pier lamps, a red boathouse with lit windows, a pulsing golden safe-haven ring, red/green entrance beacons, and a screen-space `"HARBOUR"` badge with a downward glow chevron on the south shore. Each active route draws a 2×2 dotted centreline (gold-tinted when locked, sea-chart cyan otherwise) plus outlined red/green lateral buoys from spawn to harbour — clearly visible outside fog in both modes, smoothly hidden under unlit fog (`fog_cover ≥ 0.30`), and revealed where lit.
- **Visible, wispy fog banks** (`render::draw_fog`). Fog patches compensate for WebGL render-target + shader alpha compositing so both dark-mode and light-mode fog banks read immediately before lighting as ~45–65 % semi-transparent lighter-than-sea silvery/pearl mist with 5 cloud lobes, broken wispy rim puffs/arcs around the `0.86 × r` rock-hiding boundary, and drifting interior mist streaks. Boats are drawn with dark/bright rims and coloured lanterns so boats in fog stay easy to locate.
- **Distinct light and dark modes in-canvas** (`web/index.html`, `platform::light_mode`, `render::FRAGMENT`, `ui::Palette`). JS tracks `matchMedia("(prefers-color-scheme: light)")` (including live `change` events and `?theme=light|dark`) and exposes `pettu_light_mode`. Dark mode keeps the stormy night palette; light mode switches the shader and world passes to a Nordic dusk/dawn teal-blue sea, dithered dawn sky/horizon band, lighter twilight granite rocks, island and lighthouse, and switches HUD bars, buttons and modal panels to bright Yearly Labs surfaces with WCAG AA+ dark-navy, burnished-amber and crimson text.
- **Legible HUD captions** (`src/main.rs`, `src/ui.rs`). Added `NIGHT`/`STORM`, `HOME`, `WRECKS` and `SCORE` counter labels, dynamically measured `OIL` and `%` labels, and enlarged button captions (`far · cheap` / `wide · costly`, `on/off`, `slow`, `park`). Accounting for ProggyClean's ~0.44 cap-height ratio, captions use nominal 28.5–30 px (~12.5–13.2 CSS px ink height) on desktop/tablet (`≥760×700`) and 19.5–22 px (~10 CSS px ink height) on phones without overlap across 360×780, 412×915, 844×390, 820×1180 and 1440×900. `FONT_SIZES` pre-warms `[16, 20, 24, 30, 38, 56]` at DPI-scaled device sizes so the glyph atlas never resizes mid-session.
- **Easier Daily Storm** (`nights::daily_difficulty`, `sim::World`). Daily Storm (played without run upgrades) now uses 2 fog banks (was 3), 6 flanking + 2 outer rocks (was 8 + 3), max 3 simultaneous boats (was 4), 7.6 s spawn interval (was 7.0 s), 1.9 px/s current (was 2.2), 4 wrecks allowed (was 3), +25 oil tank bonus (145 oil vs 120), and `0.90×` boat speed on Daily only. Run nights 1–5 are unchanged. Validated deterministically across 20 consecutive UTC dates (bot keeper wins with ≤1 wreck; idle keeper loses on wrecks) plus a slower 0.85 s reaction keeper test on `2026-12-11`.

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

### Last results (v0.2.1)

- `cargo test`: 15 passed (including 20-date Daily Storm validation and human-paced keeper check). `cargo clippy --all-targets -- -D warnings` and `cargo clippy --target wasm32-unknown-unknown -- -D warnings`: 0 warnings.
- Local e2e (`2026-12-12`, SwiftShader):
  - `a11y` **PASSED**: axe clean on loading, game and error card in both light and dark modes; focus rings verified on title, HUD and pause controls; hidden boat targeting and arrow cycling verified.
  - `daily` **PASSED**: `?daily=2026-12-11` deterministic across phone and desktop (`seed 2605881371`, `hash e50f8207`); idle phone run lost on 4 wrecks (`2 home ☆☆☆ 0:56`), while the desktop e2e tapper bot won (`7 home ★★☆ 1:25`, 1 wreck, 94 oil left); Share and clipboard toasts verified.
  - `session` **PASSED**: `412×915` touch and `1440×900` mouse both won night 1 by tapping boats, picked an upgrade, lost idle night 2 on wrecks, stored best run, and restarted via Again.
  - Night-in-progress screenshots saved and inspected in `shots-021-agy/` across `412×915`, `820×1180` and `1440×900` (plus `360×780` and `844×390`) in light and dark modes with 0 console or `glBindTexture` WebGL errors and no HUD overlaps.

## Sizes

- wasm (release, `opt-level = "z"`, LTO, strip; no `wasm-opt`):
  **516,806 bytes raw, 202,701 bytes gzip** (target ≤ 250 KB gzip).
- `mq_js_bundle.js` 37,407 bytes, `index.html` 22,066 bytes.

## Known weaknesses

- Collision radius (`BOAT_RADIUS = 2.0`) is smaller than the enlarged visual hull/sail (~16×7 world px) so channel clearance and v0.2.0 route geometry stay forgiving; visual hull edges can graze a rock pixel without wrecking if the boat centre stays clear.
- Balance has been tuned against the bot keeper, a 0.85 s human-paced keeper sim and the e2e tapper, not yet against fresh human playtests of v0.2.1.
- Lit captains follow the fixed channel. "Steer toward the aim point" is only indirect, through what the beam reveals (they avoid visible rocks). Pointing at open sea doesn't redirect a boat.
- No boat–boat collisions, and the beam isn't occluded by rocks or islands.
- The upgrade pool is small (7) and there is no run seed display or replay.
- The Share text uses emoji. The in-canvas font is ProggyClean, so canvas text sticks to the pre-warmed ASCII + åäö set.
- The headless e2e runs on SwiftShader. Real mobile GPU frame times are not benchmarked.
