# Pettu Lighthouse: status (prototype v0.1.2, Preview)

_Updated 2026-12-11._

## What's done

- **Game**: the full core loop is in. A rotating beam with a top speed and
  inertia. Boats follow hand-authored (or daily-generated) channels while lit
  or trusting (1.5 s confidence ring, plus 2.5 s grace when a boat arrives).
  In the dark they hold their heading, slow to 70 % speed and drift with the
  wind. Rocks and the island wreck them, and drifting out of bounds counts as
  "lost at sea". Lightning flashes reveal everything for 0.3 s and refresh the
  captains' trust. A faint glow around the lighthouse lights the harbor
  approach.
- **5 campaign levels** (`src/levels.rs`), deterministic data:
  1. Harbor Light: tutorial, 2 boats, calm, "Use the joystick to aim the
     light" hint on touch ("Drag to aim the light" with a mouse), placed so it
     never overlaps the joystick
  2. Busy Evening: 8 boats from 4 channels
  3. Westerly: 9 boats, strong wind (HUD wind arrow, rain slants)
  4. Sea Fog: 11 boats, beam range 88 instead of 150, fog veil
  5. The Storm: 15 boats, gale, fog, heavy rain, lightning

  Win = every boat resolved with wrecks ≤ allowed (needed = boats − allowed).
  Stars: 0 wrecks = 3, 1 wreck = 2, otherwise 1.
- **Daily Storm mode** (`src/daily.rs`):
  - Reachable from both the title screen and the archipelago map via a clearly
    labelled sky-blue button (`Daily Storm · YYYY-MM-DD`, plus today's best
    score and stars once played).
  - Procedurally generated from the current UTC date (`miniquad::date::now()`
    converted via civil-date math in Rust, hashed with FNV-1a + self-contained
    deterministic SplitMix32-style PRNG). Identical rocks, channels, spawns,
    wind, fog and lightning for every player on the same UTC day; difficulty
    around levels 3–4 (8–10 boats, 2 allowed wrecks).
  - Every generated candidate is validated (all channels end at harbor and
    clear rocks/land, full-light wins with 0 wrecks, idle loses, autopilot
    wins); invalid candidates deterministically roll the sub-seed.
  - `?daily` jumps straight into today's Daily Storm after the title tap;
    `?daily=YYYY-MM-DD` overrides the UTC date (and with `?debug=1` logs the
    seed and layout hash).
  - Daily result panel shows the per-boat saved/wrecked row in spawn order,
    stars, elapsed time, and a **Share** button (triggers `navigator.share`,
    falling back to `navigator.clipboard.writeText`, hidden textarea copy, or
    `window.prompt`, and shows a Yearly Labs pill toast `"Shared!"` /
    `"Copied!"`).
  - Today's best result persists in localStorage (`pettu-lighthouse-daily-v1`).
    `"new best"` only displays when `saved > 0` and the run beats the previous
    best; otherwise the panel shows `"best today: x/y"` (or just `"x/y saved"`
    if no prior best exists). Campaign results also never show `"new best"` for
    a 0-saved run.
- **Screens, Preview label & first-play HUD**: title (live autopilot demo,
  `PREVIEW` pill, Daily Storm button) → archipelago map (5 island nodes, stars,
  NEW marker, `PREVIEW` pill in top-right corner, Daily Storm button) → level →
  win/lose or Daily result panel. Pause panel with Resume / Retry / Map / Sound.
  Mute button in the HUD and on the map. On a player's first session (before any
  progress is stored), `"saved"` and `"wrecks"` labels appear beneath the
  HUD counters in both top-bar and landscape side-column layouts. Since
  v0.1.2 they use an 18 CSS px font, about 10 px ink height (up from about 6).
  The top bar grows by 18 px and the landscape column by 22 px while they
  show. Once progress exists, the HUD switches to the compact icon-only
  layout.
- **Touch joystick (v0.1.2)** (`src/joystick.rs`): touch devices steer the
  beam only with an on-screen joystick in a bottom corner of the play field,
  bottom right by default.
  - **Control scheme: absolute aiming.** The stick's direction is the beam's
    target angle. The beam turns there with the existing top speed and
    inertia, so it stays readable and precise. A 20 % dead zone keeps the
    last direction, and after release the beam settles on the last direction
    (flick and let go works). Keyboard input clears the joystick target.
  - Base radius `58 × k`, clamped to 56–64 CSS px, with the knob at half that.
    It sits 16 px from the canvas edges. The canvas is already inset by
    `env(safe-area-inset-*)` (the `#wrap` padding), so the margin comes on
    top of the safe area. In landscape the stick sits inside the play field,
    to the right of the left HUD column. Warm lamp-gold ring and knob over a
    dark well, about 40 % opacity idle and brighter while held. A small rim
    dot shows the current beam direction.
  - Hit area is 1.25 × the radius. The grabbing touch id is tracked, the knob
    follows the finger outside the base (clamped), and touches that start
    elsewhere never aim the beam. macroquad's touch-to-mouse simulation is
    off. Touches are read in order through an input subscriber, and the first
    non-joystick touch acts as the UI pointer, so a second finger can tap
    Pause while the thumb holds the stick.
  - Visibility: shown during play when the last input was touch (initially
    `matchMedia("(pointer: coarse)")`). Hidden while paused or on result
    panels. On desktop it appears after a touch and hides again on real mouse
    input.
  - Setting: a `Joystick: right/left` button on the title screen (under the
    Daily button, or beside it on short landscape screens) and in the pause
    menu. It is stored in `localStorage` `pettu-lighthouse-joystick-side`, and
    the hidden accessible layer has the same toggle on title and pause.
  - Tutorial hint text avoids the stick. It moves beside the stick when
    there's room (landscape, tablet) and above it otherwise (portrait phones).
- **Accessibility**: `<canvas id="glcanvas">` exposes `role="application"`,
  `tabindex="0"`, and a descriptive `aria-label` covering aiming and keyboard
  shortcuts. A visually hidden `<nav id="a11y-controls">` layer (1×1 clipped,
  `pointer-events: none`, not `display: none`) mirrors real `<button>` elements
  for the active screen (`title`, `map`, `level`, `pause`, `result`), kept in
  sync from Rust via the `pettu_sync(json)` plugin call and activating actions
  via the exported `pettu_action(code, arg)` wasm function. An `aria-live="polite"`
  region announces level start, pause/resume, win, and lose events.
  **Visible keyboard focus (v0.1.2):** each entry in the `pettu_sync` JSON
  carries the canvas control id (`start`, `daily`, `mute`, `joyside`,
  `pause`, `Resume`, `sound`, `nodeN`, …). JS `focusin`/`focusout` on the
  layer calls the exported `pettu_focus(code, arg)`, and Rust draws a 3 px
  bright outline with a dark halo plus a light fill tint on the matching
  canvas control, clearing it on blur. The title screen now has a visible
  speaker button and a focusable "Tap to start" target, so every hidden
  button has a canvas counterpart. The viewport meta no longer sets
  `maximum-scale=1, user-scalable=no`. `touch-action:none` on the
  page/canvas still blocks double-tap and pinch zoom during play, and axe
  now runs with no rules disabled. All page
  content is wrapped in proper landmarks (`<main>`, `role="region"`).
- **Progress persists** in localStorage (`pettu-lighthouse-progress-v1`,
  `pettu-lighthouse-daily-v1`, `pettu-lighthouse-muted`) through the `pettu`
  miniquad JS plugin in `web/index.html`. Natively saved under
  `~/.local/share/pettu-lighthouse/`.
- **Rendering**: two low-res render targets (lit pass and dark pass)
  composited by one GLSL 100 shader with beam cone, glow, 4×4 Bayer dithering,
  procedural swell, warm beam haze, fog veil and cold lightning tint.
- **Layout**: the 188×188 world core always fits the free area; spare space
  shows more sea. Short landscape screens (`sw > sh * 1.45 && sh < 640`) use a
  left HUD column. All buttons are ≥ 44 CSS px. Safe-area padding is in CSS,
  and device pixel ratio is capped at 2.
- **Audio**: crash, harbor chime, foghorn, thunder, UI click, win/lose
  stingers and a rain/surf loop, synthesised in Rust as WAVs. Audio starts
  only after a user gesture.
- **Web shell & Yearly Labs theme** (`web/index.html`): inline CSS using the
  Yearly Labs HSL tokens with automatic `prefers-color-scheme` light/dark
  switching (`color-scheme: light dark`), system UI sans stack, semibold
  headings, pill buttons and `PREVIEW` badge, animated CSS lighthouse in a
  night-sea porthole, load %, WebGL/timeout error card (with native `<button>`
  Reload), accessible Share toast (`popover="manual"` with class fallback), and
  `v0.1.2 · <sha>` badge. Light-mode `--primary` is darkened to
  `hsl(201 96% 28%)` (6.9:1 against white) so the `PREVIEW` pill and Reload
  button exceed WCAG 4.5:1 contrast while preserving the Yearly Labs look and
  dark-mode styling. In-canvas primary buttons (`Play`, `Next`, `Daily Storm`,
  `Share`) and `PREVIEW` pills borrow the Yearly Labs sky-blue primary accent.
- **Licence**: proprietary (`LICENSE`, `license-file = "LICENSE"` and
  `publish = false` in `Cargo.toml`).
- **CI**: `.github/workflows/pages.yml` deploys on push to `main` or manual
  dispatch only.
- **Tests**: `cargo test` (15 tests passing, including 4 joystick tests for
  layout and margins, absolute aim, dead zone, knob clamp, hit area, single
  owner and side parsing; 0 warnings, `cargo clippy` clean
  on both native and `wasm32-unknown-unknown`) covers channel clearance,
  always-lit win, idle loss, autopilot win, WAV encoding, UTC civil date math,
  Daily Storm determinism/validity across 30 consecutive dates, Share text
  formatting, and Daily/Campaign `new best` guards). An ignored
  `difficulty_report` benchmark tests a sluggish pilot across campaign levels.

## Controls

- Touch: push the joystick (bottom right, or left via the toggle) toward
  where the light should point. Other touches on the sea don't aim. Tap
  buttons, including with a second finger while holding the stick.
- Mouse: the beam follows the cursor whenever it moves over the sea, no
  button needed (click-dragging works too). Click buttons.
- Keyboard: A/D or ←/→ rotate (overrides mouse until it moves again), P/Esc
  pause, R restart, M mute, Enter/Space confirm, ←/→ on the map select level.

## Sizes

- wasm (release, `opt-level = "z"`, LTO, strip; `wasm-opt` is not installed on
  this machine): **498,056 bytes raw (~486 KB), 192,938 bytes gzip (~188 KB)**.
- `mq_js_bundle.js`: 37,407 bytes (~36.5 KB).
- `index.html`: 20,421 bytes (~19.9 KB).

## How the e2e runs

```sh
./scripts/build-web.sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory site &   # any free port
cd tests/e2e && npm install        # playwright 1.66.0 + @axe-core/playwright
BASE_URL=http://127.0.0.1:8765 node run.mjs   # or: run.mjs a11y | shots | session | daily | joystick
```

- `a11y`: runs `@axe-core/playwright` (no rules disabled) on the loading screen, active game page, and 404 error card
  in both light and dark modes (0 violations); asserts canvas `role`,
  `tabindex="0"`, and `aria-label`; walks `title → map → level → pause → level
  → result → map` through the visually hidden `<button>` layer, confirming real
  pause/resume via debug telemetry, sound toggle updates, and `aria-live`
  announcements. **Focus ring:** presses Tab until a given hidden button is
  focused (title Play/Sound/Joystick, level Pause, pause Resume/Joystick),
  asserts the `"ev":"focus"` telemetry reports the matching canvas control
  id, and pixel-diffs that control's region with and without focus (decoded
  in the page). Saves `shots/focus-*.png` and `focus-*-none.png`.
- `joystick`: 412×915 touch phone. Asserts the default is Right (side,
  56–64 px radius, 16 px bottom margin). A CDP touch drag starting at the
  screen centre must leave the beam angle unchanged. Pushing the stick left
  aims the beam west. A second finger taps Pause while the stick is held
  (multi-touch). Then it wins level 1 steering **only** via joystick drags
  that start on the knob. In level 2 it toggles the side in the pause menu
  (`joyside` event, a11y label `Joystick: left`, localStorage), checks the
  stick moves, reloads, checks the title a11y label persists, and wins
  level 1 again with Left. On a 1440×900 desktop with touch, the stick is
  hidden for mouse play, shows after a tap, and hides again after mouse
  movement. Shots: `joystick-412x915-pause-menu.png`,
  `joystick-412x915-pause-toggled-left.png`,
  `joystick-desktop-1440x900-after-touch.png`.
- `session`: fresh 412×915 touch phone (CDP touch) and 1440×900 desktop
  mouse — start, open level 1, lose on purpose, Retry, win via `?debug=1`
  telemetry, confirm level 2 unlocked with stars on map, reload and confirm
  localStorage persistence and compact post-progress HUD in level 2.
- `daily`: plays `?daily=2026-12-11&debug=1` twice (phone touch with stubbed
  `navigator.share` + desktop mouse with stubbed `navigator.clipboard.writeText`),
  asserts identical `seed` and `hash`, asserts exact 3-line Share text format
  and `"Shared!"` / `"Copied!"` toast, verifies hidden `Share`/`Retry`/`Map`
  result controls, saves Daily result panel screenshots, and checks the map
  `daily` button afterwards.
- `shots`: 5 viewports (412×915, 360×780, 844×390, 820×1180, 1440×900) ×
  light/dark: loading page (with 1.5 s delayed wasm), title, map, level
  intro, level in progress, and pause panel, saved to `tests/e2e/shots/`
  (gitignored). Touch viewports steer through the joystick and capture it
  held (`5-level-joystick-right`), the pause menu after toggling
  (`7-paused-joystick-left`) and play with the Left stick
  (`8-level-joystick-left`).
- Touch steering in every suite (`session`, `daily`, `a11y`, `shots`) goes
  through the joystick: each drag starts on the stick, and the knob is pushed
  toward the target's direction from the lighthouse.
- Chromium flags: `--use-angle=swiftshader --enable-unsafe-swiftshader`.
- **Last result (v0.1.2)**: **PASSED**. `node run.mjs all` passed axe
  (loading, game, error card; light and dark; no disabled rules), `a11y-flow`
  with 6 focus-ring checks, both `session` runs, `joystick` (Right and Left
  wins, centre drag ignored, multi-touch pause, persistence, desktop
  show/hide) and both `daily` runs (`seed=2605881371`, `hash=3008df64`), all
  with 0 console/page/WebGL errors. The 10-pass `shots` matrix was rerun on
  its own (`node run.mjs shots`) after the combined run hit the local 10 min
  command limit during the last viewport; it also passed. Screenshots were
  reviewed for joystick, HUD and hint overlap at 412×915, 360×780, 844×390
  (Right and Left), 820×1180 and desktop after touch.

## Decisions and notes

- Joystick uses absolute aiming rather than rate control. The beam already
  has a speed cap and inertia, so mapping stick angle to beam angle stays
  readable and precise, and a flick-and-release leaves the light where you
  pointed. Rate control (stick = rotation speed) would put a second layer of
  smoothing on top of the beam's own inertia (not prototyped).
- Joystick visibility follows the last input type (touch vs. real mouse)
  rather than device sniffing, seeded with `(pointer: coarse)` at start-up.

- macroquad 0.4.16 / miniquad 0.4.11. `web/mq_js_bundle.js` is vendored
  unmodified from macroquad 0.4.16; strict-mode `register_plugin` declaration
  and fatal `alert()` redirection live in `web/index.html`.
- `.cargo/config.toml` passes `--allow-undefined` for `wasm32-unknown-unknown`
  for quad-snd's audio externs.
- macroquad's glyph atlas deletes its old GL texture when it grows, which
  caused `glBindTexture called with an already deleted texture` on high-DPR
  tablets when new screens introduced new font sizes. `src/ui.rs` now
  pre-warms 4 fixed sizes (`[16, 24, 36, 56]`) once at startup before any text
  is drawn and snaps all text to the nearest cached size, eliminating
  mid-session atlas reallocation entirely. Render targets only grow and keep
  retired targets alive for the same reason.
- Native audio is behind the `native-audio` feature (requires ALSA dev
  headers); the web build always includes audio.

## Known weaknesses

- The island, boats and rocks are small on tall portrait phones because the
  full 180 px channel network has to fit the narrow width; extra vertical
  space is open sea.
- Boats ignore each other (no boat–boat collisions), and the lighthouse beam
  isn't occluded by rocks or islands.
- Campaign and Daily Storm difficulty is tuned against bots (`Autopilot` and
  a sluggish reaction model), not yet playtested by humans.
- No onboarding beyond the Level 1 hint and lose-panel tip; the trust ring's
  meaning is mostly inferred.
- In-canvas text uses macroquad's built-in ProggyClean pixel font (no custom
  font or typographic hierarchy inside the canvas).
- Synthesised audio has no voice limiting when multiple events overlap.
- Headless e2e uses SwiftShader; real mobile GPU frame times haven't been
  benchmarked on device yet.
- Native `cargo run` prints Daily Storm share text to stdout rather than
  writing to the OS clipboard.

## Ideas for next iteration

- Focus vs. flood beam mechanic (narrow bright beam vs. wider dimmer sweep)
  or brief overcharge pulse.
- Off-screen / edge arrival indicators paired with the foghorn.
- Distinct boat archetypes: slow barges, fast launches, tacking sailboats.
- Faint "sea memory" for channel buoys after being lit once.
- Endless survival mode and Daily Storm streak counter.
- Custom pixel-art sprites for boats, lighthouse and islands, plus real
  Pettu/Särkisalo archipelago coastlines on the map.
- Tauri v2 desktop wrapper around `site/`.
- Add `wasm-opt` (binaryen) in CI to trim another ~15–25 % off the wasm size.
