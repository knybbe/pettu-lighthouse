# Pettu Lighthouse

A small pixel-art browser game. You are the lighthouse keeper on Pettu island
in the Särkisalo archipelago, Finland, on a stormy night. Boats feel their way
through the dark toward the little harbor below the lighthouse. Swing the beam
to show them the channel. A captain only follows the channel while their boat
is lit, plus a moment of trust afterwards (the ring around each boat). In the
dark a boat keeps its heading and drifts with the wind, and the rocks are
only visible in your light or when lightning flashes.

Play: https://knybbe.github.io/pettu-lighthouse/ (placeholder)

- 5 levels: tutorial, busy evening, wind, sea fog, full storm
- Win by bringing enough boats home. Stars: 3 for no wrecks, 2 for one, 1 otherwise
- Progress is saved in the browser (localStorage)

## Controls

| Action | Touch | Mouse | Keyboard |
| --- | --- | --- | --- |
| Aim the beam | drag anywhere on the sea; the beam turns toward your finger | the beam follows the cursor (no button needed) | A / D or Left / Right |
| Pause | pause button (top left) | click it | P or Esc |
| Restart level | Pause → Retry | | R |
| Mute | speaker button (top right) | click it | M |
| Confirm / next | tap | click | Enter or Space |

The beam has a top rotation speed and a little inertia, so swinging across
the map takes time. That delay is where the tension comes from.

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

`site/` is a self-contained static site (index.html, mq_js_bundle.js and the
.wasm file). If `wasm-opt` is installed, the script uses it.

### Native

```sh
cargo run --release
```

On Linux, native builds run without sound by default because macroquad's
audio backend needs the ALSA headers. With `libasound2-dev` installed, use
`cargo run --release --features native-audio`. Native builds read
`PETTU_DEBUG=1` and `PETTU_LEVEL=n` from the environment and save progress
under `~/.local/share/pettu-lighthouse/`.

### Debug hooks

- `?debug=1` logs machine-readable lines to the browser console, for example
  `PETTU {"ev":"state","screen":"level","level":1,...}`, the boat positions
  in CSS pixels every 250 ms (`"ev":"boats"`), the `spawn`, `saved`, `wreck`,
  `win` and `lose` events, and the button rectangles (`"ev":"ui"`).
- `?level=N` goes straight to level N after the title tap.

### Tests

```sh
cargo test                  # simulation + level balance (autopilot wins, idle loses)
cd tests/e2e && npm install
BASE_URL=http://127.0.0.1:8000 node run.mjs   # screenshots + first-session test
```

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
