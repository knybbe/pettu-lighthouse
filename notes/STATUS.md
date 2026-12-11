# Pettu Lighthouse: status (prototype v0.1.0)

_Updated 2026-12-11._

## What's done

- **Game**: the full core loop is in. A rotating beam with a top speed and
  inertia. Boats follow hand-authored channels while lit or trusting (1.5 s
  confidence ring, plus 2.5 s grace when a boat arrives). In the dark they
  hold their heading, slow to 70 % speed and drift with the wind. Rocks and
  the island wreck them, and drifting out of bounds counts as "lost at sea".
  Lightning flashes reveal everything for 0.3 s and also refresh the
  captains' trust. A faint glow around the lighthouse lights the harbor
  approach.
- **5 levels** (`src/levels.rs`), deterministic data:
  1. Harbor Light: tutorial, 2 boats, calm, "Drag to aim the light" hint
  2. Busy Evening: 8 boats from 4 channels
  3. Westerly: 9 boats, strong wind (HUD wind arrow, rain slants)
  4. Sea Fog: 11 boats, beam range 88 instead of 150, fog veil
  5. The Storm: 15 boats, gale, fog, heavy rain, lightning

  Win = every boat resolved with wrecks ≤ allowed (needed = boats − allowed).
  Stars: 0 wrecks = 3, 1 wreck = 2, otherwise 1. Level length: L1 ≈ 50 s,
  the others ≈ 65–95 s of sea time plus the reading/result time.
- **Screens**: title (with a live autopilot demo behind it) → archipelago
  map (5 island nodes on a route, stars, NEW marker, locked nodes greyed
  out) → level → win/lose panel (Retry / Map / Next). Pause panel with
  Resume / Retry / Map / Sound. Mute button in the HUD and on the map.
- **Progress persists** in localStorage (`pettu-lighthouse-progress-v1`,
  e.g. `3,2,0,0,0`) through a tiny miniquad JS plugin (`pettu`) in
  index.html. The mute setting persists too. Natively it's saved under
  `~/.local/share/pettu-lighthouse/`.
- **Rendering**: the world is drawn into two low-res render targets (lit
  pass and dark pass). One GLSL 100 shader composites them: beam cone and
  glow mask with 4×4 Bayer dithering, procedural swell, a warm haze in the
  cone, a fog veil and a cold lightning tint. Nearest filtering, with
  integer scaling when it wastes less than 10 % of the space, otherwise
  fractional.
- **Layout**: the 188×188 world core always fits the free area. Spare space
  shows more sea. Portrait and desktop use a top HUD bar. Short landscape
  screens (wider than 1.45× the height and under 640 px tall) use a left HUD
  column so the playfield is bigger. All buttons are ≥ 44 CSS px. Safe-area
  padding is in CSS, and the device pixel ratio is capped at 2.
- **Audio**: crash, harbor chime, foghorn on boat arrival, thunder, UI
  click, win/lose stingers and a rain/surf loop, all synthesised in Rust as
  WAVs. Decoding starts only after the title tap. M or the speaker button
  mutes.
- **Web shell** (`web/index.html`): inline CSS, an animated CSS lighthouse,
  fetch with load %, and a clear message if WebGL is missing, loading fails
  or startup takes over 20 s. Includes favicon, description, theme-color, OG
  tags and a version badge (`v0.1.0 · <sha>`, also shown on the title
  screen).
- **CI**: `.github/workflows/pages.yml` deploys on push to main or manual
  dispatch only.
- **Tests**: `cargo test` checks channel clearance, that an always-lit run
  wins every level, that an idle player loses every level, that the
  autopilot wins every level, and the WAV encoding. There is also a
  difficulty report (`cargo test --release difficulty -- --ignored
  --nocapture`) using a pilot with slow reactions.

## Controls

- Touch: drag anywhere on the sea and the beam turns toward your finger
  (speed limited). Tap buttons.
- Mouse: the beam follows the cursor whenever it moves over the sea, no
  button needed. Click buttons. I chose hover-follow because it is the most
  comfortable on desktop. Click-dragging works too.
- Keyboard: A/D or ←/→ rotate (overrides the mouse until it moves again),
  P/Esc pause, R restart, M mute, Enter/Space confirm (title → map → play,
  result → next/retry), ←/→ on the map choose a level.

## Sizes

- wasm (release, opt-level z, LTO, strip; wasm-opt is not installed on this
  machine): **WASM_RAW bytes raw, WASM_GZ bytes gzip**.
- mq_js_bundle.js: 37 KB. index.html: about 9 KB.

## How the e2e runs

```sh
./scripts/build-web.sh
cd site && python3 -m http.server 8765 --bind 127.0.0.1 &   # any free port
cd tests/e2e && npm install        # playwright 1.66.0 (chromium build 1259)
BASE_URL=http://127.0.0.1:8765 node run.mjs          # or: run.mjs shots | session
```

- `session`: a fresh 412×915 touch phone (CDP touch events). Start, open
  level 1 by tapping its island, lose on purpose by holding the beam south
  of the lighthouse, Retry, then win by dragging toward the neediest boat
  from the `?debug=1` telemetry. Then back to the map, where level 2 must be
  unlocked with stars on level 1. Finally reload and check that the
  progress persisted. The same flow runs at 1440×900 with mouse hover. Any
  console error, page error or failed request fails the run.
- `shots`: 5 viewports × light/dark, saving the loading page (the wasm
  request is delayed by 1.5 s so the loader is visible), title, map, level
  intro, level in progress and the pause panel to `tests/e2e/shots/`
  (gitignored).
- Chromium flags: `--use-angle=swiftshader --enable-unsafe-swiftshader`.
- The test taps real button positions: in debug mode the game logs
  `{"ev":"ui","buttons":[{id,x,y,w,h}]}` whenever the visible buttons
  change.
- Last result: E2E_RESULT

## Decisions and notes

- macroquad 0.4.16 / miniquad 0.4.11. `web/mq_js_bundle.js` is copied
  unmodified from the macroquad 0.4.16 crate. Two loader workarounds live
  in index.html instead of the vendored file. (1) The bundle's quad_net
  plugin assigns an undeclared `register_plugin` in strict mode, so
  index.html declares it first. (2) Fatal `alert()` calls are redirected
  into the page's error box.
- Recent Rust no longer allows undefined imports on wasm32 by default, and
  quad-snd's audio functions are plain externs. `.cargo/config.toml` adds
  `--allow-undefined` for the wasm target.
- macroquad's glyph atlas deletes its texture when it grows. If that
  happens mid-frame, the console shows "glBindTexture called with an
  already deleted texture". The UI snaps font sizes to an 8 % ladder and
  rasterises new sizes at the start of the next frame (one frame uses the
  nearest cached size). Render targets only grow, and old ones are kept for
  the same reason.
- Native audio is behind the `native-audio` feature: it needs ALSA headers,
  which this machine doesn't have. The web build always has sound. The
  future Tauri wrapper would host the web build anyway.
- Rocks are authored roughly. `settle_rocks` deterministically nudges any
  rock that crowds a channel so every channel stays navigable, and a unit
  test enforces this.
- Playwright: the brief mentioned chromium 1255, but the shared
  `~/.cache/ms-playwright` now has build 1259, which matches playwright
  1.66.0. I didn't install any browsers.

## Known weaknesses

- The island, boats and rocks are small on tall phones because the whole
  180 px channel network has to fit the width. The extra vertical space is
  just sea.
- Boats ignore each other (no boat–boat collisions), and the beam isn't
  blocked by rocks or islands.
- Difficulty is tuned against a bot (see the difficulty report), not
  against people. Levels 3–5 may be too hard or too easy for humans.
- No onboarding beyond the L1 hint. The trust ring's meaning has to be
  inferred (there's one tip on the lose panel).
- Text uses macroquad's built-in ProggyClean font. It's crisp and on theme,
  but there's no real typographic hierarchy.
- The audio is basic synthesis. Sounds can stack when many events happen at
  once (no voice limiting).
- No headless test plays through levels 2–5 in the browser (the autopilot
  covers them in `cargo test`).
- Headless screenshots use SwiftShader. Performance on real phones hasn't
  been measured, though the shader is a single cheap full-screen pass.

## Ideas for next iteration

- Make the beam narrower or wider by holding (a focus vs. flood trade-off),
  or add a brief "overcharge" sweep.
- Arrival warnings at the screen edge (foghorn direction indicator).
- Different boat types: slow barges, fast motorboats, a sailboat that
  tacks.
- Show the channel buoys faintly in the dark after they've been lit once
  ("memory" of the sea).
- Endless mode with a high score. Daily seed.
- Better art: hand-made sprites for boats, the lighthouse and islands, and
  real Pettu/Särkisalo geography on the map.
- A Tauri v2 desktop wrapper around `site/`.
- wasm-opt in CI (binaryen) to save roughly 15–25 % size.
