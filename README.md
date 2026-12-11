# Pettu Lighthouse

A small pixel-art browser game (v0.1.2, Preview). You are the lighthouse keeper on
Pettu island in the Särkisalo archipelago, Finland, on a stormy night. Boats
feel their way through the dark toward the little harbor below the lighthouse.
Swing the beam to show them the channel. A captain only follows the channel
while their boat is lit, plus a moment of trust afterwards (the ring around
each boat). In the dark a boat keeps its heading and drifts with the wind, and
the rocks are only visible in your light or when lightning flashes.

Play: https://knybbe.github.io/pettu-lighthouse/ (placeholder)

- **5 campaign levels**: tutorial, busy evening, wind, sea fog, full storm
- **Daily Storm**: a deterministic daily storm seeded from the current UTC
  date, identical for every keeper that day, with today's best score saved and
  one-tap emoji Share (`?daily` opens it directly)
- Win by bringing enough boats home. Stars: 3 for no wrecks, 2 for one, 1 otherwise
- Progress and daily best are saved in the browser (`localStorage`)

## Controls

| Action | Touch | Mouse | Keyboard |
| --- | --- | --- | --- |
| Aim the beam | on-screen joystick in a bottom corner: the beam turns to the direction you push | the beam follows the cursor (no button needed) | A / D or Left / Right |
| Joystick side | "Joystick: right / left" button on the title screen and pause menu | same | Tab to the hidden "Joystick" button, Enter |
| Pause | pause button (top left) | click it | P or Esc |
| Restart level | Pause → Retry | | R |
| Mute | speaker button (top right / bottom left in landscape) | click it | M |
| Confirm / next | tap | click | Enter or Space |

The beam has a top rotation speed and a little inertia, so swinging across
the map takes time. That delay is where the tension comes from.

**Touch joystick.** On touch screens the beam is steered only with the
joystick (bottom right by default; switch to left on the title screen or in
the pause menu, saved in `localStorage` as `pettu-lighthouse-joystick-side`).
Aiming is absolute: push the stick toward where you want the light and the
beam turns there at its normal speed. The centre 20 % of the stick is a dead
zone that keeps the last direction, and letting go leaves the beam where you
pointed. Touches that start elsewhere on the sea do nothing, so you can't
swing the light by accident, and a second finger can still tap HUD buttons
while your thumb is on the stick. On desktop the joystick only appears after
touch input, and it hides again when you use the mouse.

**Keyboard.** Tab moves through hidden accessible buttons for the current
screen. The matching canvas button gets a bright focus ring.

## Build and run

You need Rust (stable) and the `wasm32-unknown-unknown` target:

```sh
rustup target add wasm32-unknown-unknown
```

### Web

```sh
./scripts/build-web.sh                 # builds release wasm, assembles site/
cd site && python3 -m http.server 8000  # open http://localhost:8000
```

`site/` is a self-contained static site (`index.html`, `mq_js_bundle.js` and
the `.wasm` file). If `wasm-opt` is installed, the script uses it.

### Native

```sh
cargo run --release
```

On Linux, native builds run without sound by default because macroquad's
audio backend needs the ALSA headers. With `libasound2-dev` installed, use
`cargo run --release --features native-audio`. Native builds read
`PETTU_DEBUG=1`, `PETTU_LEVEL=n` and `PETTU_DAILY=YYYY-MM-DD` from the
environment and save progress under `~/.local/share/pettu-lighthouse/`.

### URL parameters & debug hooks

- `?daily` jumps straight into today's Daily Storm after the title tap.
- `?daily=YYYY-MM-DD` overrides the UTC date for Daily Storm (useful for
  replaying or testing a specific day's storm).
- `?level=N` goes straight to campaign level `N` after the title tap.
- `?debug=1` logs machine-readable lines to the browser console (`PETTU {...}`),
  including state transitions, daily seed and layout hash, boat positions in
  CSS pixels every 250 ms (`"ev":"boats"`), `spawn`/`saved`/`wreck`/`win`/`lose`
  events, share payloads, and button rectangles (`"ev":"ui"`). The `boats` lines
  also carry the beam angle and joystick state (`side`, `visible`, centre,
  radius, knob offset, target). `"ev":"joy"` logs joystick layout changes,
  `"ev":"joyside"` logs side toggles, and `"ev":"focus"` logs the canvas
  control that has keyboard focus (id and rect).

### Tests

```sh
cargo test                  # simulation, level balance, Daily Storm validation, WAVs
cd tests/e2e && npm install
BASE_URL=http://127.0.0.1:8000 node run.mjs   # session + daily + screenshot matrix
```

You can also run a single e2e target with `node run.mjs session`,
`node run.mjs daily`, `node run.mjs a11y`, `node run.mjs joystick` or
`node run.mjs shots`.

## Tech

Rust and [macroquad](https://github.com/not-fl3/macroquad) 0.4, compiled to
`wasm32-unknown-unknown` and loaded with macroquad's own JS loader, with no
wasm-bindgen. The world is drawn into two small render targets (a lit pass
and a dark pass). A GLSL 100 shader combines them using the beam, glow and
lightning mask, procedural waves and ordered dithering. Sound effects are
WAVs synthesised in Rust at runtime.

## Credits

Made for Newborg Game Labs. Design and code: Kim Nyberg.

## Licence

© 2026 Kim Nyberg. All rights reserved. See [LICENSE](LICENSE).

Third-party Rust crates (such as macroquad and its dependencies, licensed under MIT / Apache-2.0) retain their own licences.
