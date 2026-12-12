# Pettu Lighthouse

A small pixel-art browser game (v0.2.1, Preview). You keep the lighthouse on
Pettu island in the Särkisalo archipelago, Finland. Fishing boats come in from
the sea edge and need to reach the harbour below the lighthouse through
channels lined with rocks. Tap a boat and the beam swings onto it and follows
it. A lit captain steers along the channel and around the rocks they can see.
A boat nobody lights keeps its heading and drifts with the current, usually
onto a rock. Every few seconds you decide which boat gets the light, and the
lamp oil decides how wastefully you can do it.

Play: https://knybbe.github.io/pettu-lighthouse/

- **Runs of 5 short nights** (about 1–2 minutes each) with rising difficulty:
  more channels, more boats at once, stronger current, more fog banks, and
  lightning on the last night. Each night: bring N boats home (6 → 10) before
  3 wrecks or dawn.
- **Lamp oil**: the beam burns oil all the time. *Focus* (narrow, long
  reach) is cheap. *Flood* (wide, short reach) burns about 2.25× as much.
  Switch the lamp off to save oil. With an empty tank the beam goes dark. Oil
  refills between nights.
- **Fog banks** drift across the sea and hide the rocks under them. A rock
  under fog only shows where the beam lights it, then stays faintly
  remembered for 4 s. Lit captains avoid only the rocks they can see.
- **Danger cue**: an unlit boat that will hit something within 5 s gets a
  blinking red ring and a red "!". That's when you choose whom to help.
- **Keeper upgrades**: after each won night, pick 1 of 3: bigger oil tank,
  faster beam, foghorn (slows every boat for 4 s, with a cooldown), second
  lens (park a weaker beam on a spot), harbour lanterns (wider safe light),
  trusted captains (lit boats turn and sail faster), clean wick (−25 % burn).
- **Score**: 100 per boat home, +25 per streak step (no wreck in between), +300
  for a night with no wrecks, plus 2 per unit of oil left. Your best run is
  saved in `localStorage` (`pettu-lighthouse-run-v2`). Share works on the
  run-over and victory panels.
- **Daily Storm**: one deterministic night seeded from the UTC date (4
  channels, 2 fog banks, lightning, 7 boats, 4 wrecks allowed). It's the same
  for everyone that day, today's best is saved and you can Share it (`?daily`
  opens it directly). We kept it as a single night instead of a mini-run so it
  stays a quick one-sitting challenge with a comparable result.

## Controls

| Action | Touch | Mouse | Keyboard |
| --- | --- | --- | --- |
| Light a boat (beam locks on and follows it) | tap the boat | click the boat | ←/→/↑/↓ cycle boats and the harbour (focus ring), Enter/Space selects; or Tab to the hidden "Light boat N" buttons |
| Aim at a spot on the sea | tap it, or drag to sweep | click / drag | Tab to "Light the harbour approach" |
| Focus ↔ Flood beam | big FOCUS/FLOOD button (bottom right) | click it | F |
| Lamp on/off (save oil) | LAMP button (bottom left) | click it | O |
| Foghorn / park second lens (once unlocked) | HORN / LENS buttons | click | H / L |
| Pick an upgrade | tap a card | click | 1 / 2 / 3, or Tab + Enter |
| Pause | pause button | click | P or Esc |
| Mute | speaker button | click | M |

The beam turns at a fixed speed (faster with the upgrade). A small gold
crosshair marks a sea target, and a rotating gold bracket marks a locked
boat. Tapping a target turns the lamp back on if it was off. On phones the
beam-mode button sits under the right thumb. In short landscape the stats
are in a left column and the controls in a right column.

**Keyboard and screen readers.** The canvas has `role="application"` and an
`aria-label` that describes the controls. A visually hidden layer of real
`<button>`s mirrors every canvas control for the current screen. That
includes one button per boat on the water, and toggles (`Wide flood beam`,
`Lamp`, `Second lens parked`, `Sound`) carry `aria-pressed`. Tab or the arrow
keys move through them, and the matching canvas control or boat gets a
bright focus ring.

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
`PETTU_DEBUG=1`, `PETTU_NIGHT=n` and `PETTU_DAILY=YYYY-MM-DD` from the
environment and save progress under `~/.local/share/pettu-lighthouse/`.

### URL parameters & debug hooks

- `?daily` jumps straight into today's Daily Storm after the title tap;
  `?daily=YYYY-MM-DD` replays a specific date.
- `?debug=1` logs machine-readable `PETTU {...}` lines to the console:
  `state` (title / night / upgrade / result), `night` (seed, goal, routes,
  fog, rocks, tank), `boats` every 200 ms (night, phase, oil, tank, beam mode,
  lamp, beam angle, aim target, keyboard cursor, lighthouse position and zoom
  in CSS px, home/goal, wrecks/limit, score, rock counts
  (total/visible/fogged), fog banks and every boat's `id, x, y, lit, steer,
  danger, state`), plus `aim`, `spawn`, `home`, `wreck`, `win`, `lose`,
  `offers`, `pick`, `over`, `mode`, `lamp`, `lens`, `horn`, `oilout`,
  `share`, `focus` and `ui` (button rectangles).
- Debug-only test hooks (ignored without `?debug=1`): `speed=N` (1–8×
  simulation speed), `night=N` (start the run at night N), `seed=N` (fixed run
  seed), `goal=N` (override the night goal).
- Natively the same keys are read from `PETTU_DEBUG`, `PETTU_SPEED`, and so on.

### Tests

```sh
cargo test                  # sim: oil burn per mode, steering, drift, fog, win/lose, upgrades, daily
cd tests/e2e && npm install
BASE_URL=http://127.0.0.1:8000 node run.mjs   # a11y + session + daily + shots
```

Run a single suite with `node run.mjs a11y|session|daily|shots`.

## Tech

Rust and [macroquad](https://github.com/not-fl3/macroquad) 0.4, compiled to
`wasm32-unknown-unknown` and loaded with macroquad's own JS loader, with no
wasm-bindgen. The world is drawn into two small render targets (a lit pass
and a dark pass). A GLSL 100 shader combines them using the beam, glow and
lightning mask, procedural waves and ordered dithering. Sound effects are
WAVs synthesised in Rust at runtime. Nights are generated from a seed
(channels, rocks past every bend, flanking rocks, fog banks, current) and
only used if a bot keeper wins them and an idle keeper loses them.

## Credits

Made for Newborg Game Labs. Design and code: Kim Nyberg.

## Licence

© 2026 Kim Nyberg. All rights reserved. See [LICENSE](LICENSE).

Third-party Rust crates (such as macroquad and its dependencies, licensed under MIT / Apache-2.0) retain their own licences.
