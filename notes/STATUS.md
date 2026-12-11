# Pettu Lighthouse: status (prototype v0.1.0, Preview)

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
  1. Harbor Light: tutorial, 2 boats, calm, "Drag to aim the light" hint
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
- **Screens & Preview label**: title (live autopilot demo, `PREVIEW` pill,
  Daily Storm button) → archipelago map (5 island nodes, stars, NEW marker,
  `PREVIEW` pill in top-right corner, Daily Storm button) → level → win/lose
  or Daily result panel. Pause panel with Resume / Retry / Map / Sound. Mute
  button in the HUD and on the map.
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
  night-sea porthole, load %, WebGL/timeout error card, accessible Share
  toast (`popover="manual"` with class fallback), and `v0.1.0 · <sha>` badge.
  In-canvas primary buttons (`Play`, `Next`, `Daily Storm`, `Share`) and
  `PREVIEW` pills borrow the Yearly Labs sky-blue primary accent.
- **Licence**: proprietary (`LICENSE`, `license-file = "LICENSE"` and
  `publish = false` in `Cargo.toml`).
- **CI**: `.github/workflows/pages.yml` deploys on push to `main` or manual
  dispatch only.
- **Tests**: `cargo test` (9 tests passing, 0 warnings, `cargo clippy` clean)
  covers channel clearance, always-lit win, idle loss, autopilot win, WAV
  encoding, UTC civil date math, Daily Storm determinism/validity across 30
  consecutive dates, and Share text formatting. An ignored `difficulty_report`
  benchmark tests a sluggish pilot across campaign levels.

## Controls

- Touch: drag anywhere on the sea and the beam turns toward your finger
  (speed limited). Tap buttons.
- Mouse: the beam follows the cursor whenever it moves over the sea, no
  button needed (click-dragging works too). Click buttons.
- Keyboard: A/D or ←/→ rotate (overrides mouse until it moves again), P/Esc
  pause, R restart, M mute, Enter/Space confirm, ←/→ on the map select level.

## Sizes

- wasm (release, `opt-level = "z"`, LTO, strip; `wasm-opt` is not installed on
  this machine): **482,458 bytes raw (~471 KB), 186,977 bytes gzip (~183 KB)**.
- `mq_js_bundle.js`: 37,407 bytes (~36.5 KB).
- `index.html`: 16,726 bytes (~16.3 KB).

## How the e2e runs

```sh
./scripts/build-web.sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory site &   # any free port
cd tests/e2e && npm install        # playwright 1.66.0 (chromium build 1259)
BASE_URL=http://127.0.0.1:8765 node run.mjs   # or: run.mjs shots | session | daily
```

- `session`: fresh 412×915 touch phone (CDP touch) and 1440×900 desktop
  mouse — start, open level 1, lose on purpose, Retry, win via `?debug=1`
  telemetry, confirm level 2 unlocked with stars on map, reload and confirm
  localStorage persistence.
- `daily`: plays `?daily=2026-12-11&debug=1` twice (phone touch with stubbed
  `navigator.share` + desktop mouse with stubbed `navigator.clipboard.writeText`),
  asserts identical `seed` and `hash`, asserts exact 3-line Share text format
  and `"Shared!"` / `"Copied!"` toast, saves Daily result panel screenshots,
  and checks the map `daily` button afterwards.
- `shots`: 5 viewports (412×915, 360×780, 844×390, 820×1180, 1440×900) ×
  light/dark — loading page (with 1.5 s delayed wasm), title, map, level
  intro, level in progress, and pause panel to `tests/e2e/shots/` (gitignored).
- Chromium flags: `--use-angle=swiftshader --enable-unsafe-swiftshader`.
- **Last result**: **PASSED** (`node run.mjs all` — `session-phone-412x915`,
  `session-desktop-1440x900`, `daily-share-phone-412x915`,
  `daily-clipboard-desktop-1440x900` (`seed=2605881371`, `hash=3008df64`),
  and all 10 light/dark viewport screenshot passes with 0 console/page/WebGL
  errors; all screenshots visually reviewed).

## Decisions and notes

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
