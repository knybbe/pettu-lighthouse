You are continuing work on the Pettu Lighthouse prototype in /workspace/pettu-lighthouse (Rust + macroquad, WASM). A previous coding session (see notes/BRIEF.md and notes/STATUS.md) built the game and hit a usage limit with UNCOMMITTED changes (difficulty tuning in src/levels.rs, src/main.rs, src/render.rs, src/sim.rs, tests/e2e/run.mjs, plus README.md and notes/).

Do this, autonomously, in order:
1. Review the uncommitted diff, run `cargo test`, `cargo build --release --target wasm32-unknown-unknown`, scripts/build-web.sh and the e2e session test (see tests/e2e/run.mjs / notes/STATUS.md for how; serve site/ with python3 -m http.server on a free port, kill it afterwards). Fix anything broken, then commit as Kim Nyberg <kny@iki.fi>.
2. Implement notes/BRIEF-3.md (proprietary LICENSE, Preview label, Yearly Labs theme for page chrome). Commit.
3. Implement notes/BRIEF-2.md (Daily Storm mode with share). Keep it small and solid. Commit.
4. Re-run cargo test, build, e2e session test (phone touch + desktop) and the screenshot matrix. Read the screenshot PNGs yourself and fix anything clipped, overlapping, unreadable or ugly. Commit.
5. Update notes/STATUS.md (incl. wasm raw+gzip size, Daily Storm, known weaknesses, next ideas) and README.md. Final commit. Do NOT push, do not create GitHub repos. Do not leave background processes running.
All commits as Kim Nyberg <kny@iki.fi> (git config is already set in the repo).
