# Brief addition 3: licence, Preview label, Yearly Labs theme for page chrome

1. Licence: this game is proprietary (Kim wants to monetise later). Do NOT use MIT or any open-source licence anywhere (Cargo.toml `license` field must not say MIT/Apache; use `license-file = "LICENSE"` and `publish = false`). Create LICENSE with exactly this text:

   Copyright (c) 2026 Kim Nyberg. All rights reserved.

   Pettu Lighthouse, including its source code, art, sound and level designs,
   is proprietary. The source is published for viewing only. No licence is
   granted to copy, modify, distribute, sublicense, sell, or create derivative
   works of any part of it without prior written permission from Kim Nyberg.
   Playing the published browser build at knybbe.github.io for personal,
   non-commercial use is permitted.

   THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.

   README: "© 2026 Kim Nyberg. All rights reserved. See LICENSE." Third-party crates (macroquad etc., MIT/Apache) keep their own licences — mention that in README.

2. Show a small "PREVIEW" label: on the loading page (a pill next to the title / version badge) and in the game title screen (and small, unobtrusive, in a corner of the map screen). Not on the gameplay HUD if it would clutter.

3. Any UI chrome outside the game canvas (loading page, error message, toast for Share if done in HTML) uses the Yearly Labs theme tokens (NOT Modus). Tokens (HSL), from yearlylabs.com global.css:
   light: --background 216 100% 97.1%; --foreground 215 60% 10.8%; --muted 213 87.9% 93.5%; --muted-foreground 214 27.5% 40%; --card 0 0% 100%; --primary 200 98% 39.4%; --primary-foreground 0 0% 100%; --primary-hover 201 96.3% 32.2%; --secondary 221 83.2% 53.3%; --border 212 76.3% 88.4%
   dark:  --background 223 52.9% 6.7%; --foreground 208 100% 97.1%; --muted 217 32.6% 17.5%; --muted-foreground 208 34.5% 67.1%; --card 222 47.4% 11.2%; --primary 198 93.2% 59.6%; --primary-foreground 223 52.9% 6.7%; --primary-hover 199 95.5% 73.9%; --secondary 213 93.9% 67.8%; --border 214 52% 24.5%
   Font: system UI sans stack; pill buttons (border-radius 9999px), semibold 600 headings. Switch light/dark with prefers-color-scheme. The in-canvas game art stays the moody night pixel style, but in-game UI buttons/panels may borrow the primary sky-blue accent so it feels related.
   Screenshot the loading page in both light and dark in the matrix.

Commit as Kim Nyberg <kny@iki.fi>. Do not push.
