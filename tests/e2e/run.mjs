// Pettu Lighthouse end-to-end checks.
//
//   BASE_URL=http://127.0.0.1:8000 node run.mjs [shots|session|all]
//
// 1. Screenshot matrix (5 viewports x light/dark): loading page, title, map,
//    level in progress -> shots/
// 2. First-session test on a 412x915 touch phone: start, lose level 1 on
//    purpose, retry, win by steering the beam toward boats reported by the
//    ?debug=1 console telemetry, then check level 2 is unlocked on the map.
//    The same smoke runs at 1440x900 with a mouse.
// Fails on any console error or page error.

import { chromium } from 'playwright';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const BASE = (process.env.BASE_URL || process.argv.find(a => a.startsWith('http')) || 'http://127.0.0.1:8000').replace(/\/$/, '');
const MODE = process.argv.find(a => ['shots', 'session', 'all'].includes(a)) || 'all';
const SHOTS = join(HERE, 'shots');
mkdirSync(SHOTS, { recursive: true });

const VIEWPORTS = [
  { name: 'phone-412x915', width: 412, height: 915, mobile: true },
  { name: 'phone-360x780', width: 360, height: 780, mobile: true },
  { name: 'phone-land-844x390', width: 844, height: 390, mobile: true },
  { name: 'tablet-820x1180', width: 820, height: 1180, mobile: true },
  { name: 'desktop-1440x900', width: 1440, height: 900, mobile: false },
];

const sleep = ms => new Promise(r => setTimeout(r, ms));

function launch() {
  return chromium.launch({
    args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required'],
  });
}

/** Wraps a page: collects PETTU telemetry and console errors. */
class Game {
  constructor(page, label) {
    this.page = page;
    this.label = label;
    this.events = [];
    this.errors = [];
    this.boats = null;
    this.ui = null;
    page.on('console', msg => {
      const text = msg.text();
      if (msg.type() === 'error') this.errors.push(`console.error: ${text}`);
      if (!text.startsWith('PETTU ')) return;
      let ev;
      try { ev = JSON.parse(text.slice(6)); } catch { this.errors.push(`bad telemetry: ${text}`); return; }
      ev._at = Date.now();
      if (ev.ev === 'boats') this.boats = ev;
      else {
        if (ev.ev === 'ui') this.ui = ev;
        this.events.push(ev);
        if (ev.ev !== 'ui') console.log(`  [${label}] ${JSON.stringify(ev)}`);
      }
    });
    page.on('pageerror', e => this.errors.push(`pageerror: ${e.message}`));
    page.on('requestfailed', r => this.errors.push(`requestfailed: ${r.url()} ${r.failure()?.errorText}`));
  }

  async waitFor(pred, what, timeout = 30000) {
    const t0 = Date.now();
    let seen = 0;
    while (Date.now() - t0 < timeout) {
      for (; seen < this.events.length; seen++) {
        if (pred(this.events[seen])) return this.events[seen];
      }
      await sleep(50);
    }
    throw new Error(`[${this.label}] timed out waiting for ${what}`);
  }

  /** Current position in the event log (take it before triggering an action). */
  mark() { return this.events.length; }

  /** Wait for an event at or after `start` (default: now). */
  async next(pred, what, timeout, start = this.events.length) {
    return this.waitFor((e) => this.events.indexOf(e) >= start && pred(e), what, timeout);
  }

  async button(id, timeout = 10000) {
    const t0 = Date.now();
    while (Date.now() - t0 < timeout) {
      const b = this.ui?.buttons.find(b => b.id === id);
      if (b) return { x: b.x + b.w / 2, y: b.y + b.h / 2, w: b.w, h: b.h };
      await sleep(50);
    }
    throw new Error(`[${this.label}] button ${id} not shown (ui: ${JSON.stringify(this.ui)})`);
  }

  assertClean() {
    if (this.errors.length) throw new Error(`[${this.label}] console/page errors:\n  ${this.errors.join('\n  ')}`);
  }
}

async function newGame(browser, vp, scheme, label, opts = {}) {
  const context = await browser.newContext({
    viewport: { width: vp.width, height: vp.height },
    deviceScaleFactor: vp.mobile ? 2 : 1,
    isMobile: vp.mobile,
    hasTouch: vp.mobile,
    colorScheme: scheme,
  });
  const page = await context.newPage();
  const game = new Game(page, label);
  if (opts.delayWasm) {
    await page.route('**/*.wasm', async route => { await sleep(opts.delayWasm); await route.continue(); });
  }
  return { context, page, game };
}

/** Tap (touch) or click (mouse) at CSS px. */
async function press(page, vp, x, y) {
  if (vp.mobile) await page.touchscreen.tap(x, y);
  else await page.mouse.click(x, y);
}

// ------------------------------------------------------------------ shots

async function screenshotMatrix(browser) {
  for (const vp of VIEWPORTS) {
    for (const scheme of ['light', 'dark']) {
      const label = `${vp.name}-${scheme}`;
      const { context, page, game } = await newGame(browser, vp, scheme, label, { delayWasm: 1500 });
      await page.goto(`${BASE}/?debug=1`);
      await sleep(700);
      await page.screenshot({ path: join(SHOTS, `${label}-1-loading.png`) });
      await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
      await sleep(1200);
      await page.screenshot({ path: join(SHOTS, `${label}-2-title.png`) });
      await press(page, vp, vp.width / 2, vp.height * 0.6);
      await game.waitFor(e => e.ev === 'state' && e.screen === 'map', 'map');
      await sleep(700);
      await page.screenshot({ path: join(SHOTS, `${label}-3-map.png`) });
      const play = await game.button('Play');
      await press(page, vp, play.x, play.y);
      await game.waitFor(e => e.ev === 'state' && e.screen === 'level', 'level');
      await sleep(1200);
      await page.screenshot({ path: join(SHOTS, `${label}-4-level-intro.png`) });
      // Aim at the first boat for a bit so the shot shows the beam on a boat.
      await steer(game, vp, 4000);
      await page.screenshot({ path: join(SHOTS, `${label}-5-level.png`) });
      const pause = await game.button('pause');
      const pm = game.mark();
      await press(page, vp, pause.x, pause.y);
      await game.next(e => e.ev === 'pause' && e.paused, 'pause', 10000, pm);
      await sleep(400);
      await page.screenshot({ path: join(SHOTS, `${label}-6-paused.png`) });
      game.assertClean();
      await context.close();
      console.log(`shots ok: ${label}`);
    }
  }
}

// ---------------------------------------------------------------- steering

/** A pointer that can be held down and moved (CDP touch for mobile). */
async function pointer(game, vp) {
  const page = game.page;
  if (!vp.mobile) {
    return {
      async move(x, y) { await page.mouse.move(x, y, { steps: 2 }); },
      async up() {},
    };
  }
  const cdp = await page.context().newCDPSession(page);
  let down = false;
  return {
    async move(x, y) {
      const pts = [{ x, y, id: 1, radiusX: 8, radiusY: 8, force: 1 }];
      await cdp.send('Input.dispatchTouchEvent', { type: down ? 'touchMove' : 'touchStart', touchPoints: pts });
      down = true;
    },
    async up() {
      if (down) await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      down = false;
    },
  };
}

/** Pick the boat that most needs light: lowest confidence, outside the glow. */
function pickBoat(b, current) {
  const list = (b?.list || []).filter(x => Math.hypot(x.x - b.lh[0], x.y - b.lh[1]) > 30);
  if (!list.length) return null;
  const cur = list.find(x => x.id === current);
  const needy = list.reduce((a, c) => (c.conf < a.conf ? c : a));
  if (cur && !(needy.conf + 0.25 < cur.conf)) return cur;
  return needy;
}

/** Steer the beam toward boats for `ms` (or until `until()` is true). */
async function steer(game, vp, ms, until = () => false) {
  const p = await pointer(game, vp);
  const t0 = Date.now();
  let current = null;
  while (Date.now() - t0 < ms && !until()) {
    const b = game.boats;
    const boat = pickBoat(b, current);
    if (boat) {
      current = boat.id;
      // Aim slightly beyond the boat along the lighthouse ray.
      const dx = boat.x - b.lh[0], dy = boat.y - b.lh[1];
      const d = Math.hypot(dx, dy) || 1;
      const reach = Math.min(d + 20, Math.min(vp.width, vp.height) * 0.45);
      const tx = b.lh[0] + (dx / d) * reach, ty = b.lh[1] + (dy / d) * reach;
      await p.move(clamp(tx, 4, vp.width - 4), clamp(ty, 80, vp.height - 4));
    }
    await sleep(80);
  }
  await p.up();
}

/** Point the beam somewhere with no boats (south of the lighthouse). */
async function aimAway(game, vp, until, timeout) {
  const p = await pointer(game, vp);
  const t0 = Date.now();
  let k = 0;
  while (!until() && Date.now() - t0 < timeout) {
    const lh = game.boats?.lh || [vp.width / 2, vp.height / 2];
    const tx = lh[0] + Math.sin(k) * 6, ty = Math.min(lh[1] + 160, vp.height - 6);
    await p.move(tx, ty);
    k += 0.5;
    await sleep(150);
  }
  await p.up();
}

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

// ----------------------------------------------------------------- session

async function firstSession(browser, vp) {
  const label = `session-${vp.name}`;
  const { context, page, game } = await newGame(browser, vp, 'dark', label);
  await page.goto(`${BASE}/?debug=1`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  await sleep(500);
  await press(page, vp, vp.width / 2, vp.height * 0.6);
  const map = await game.waitFor(e => e.ev === 'state' && e.screen === 'map', 'map');
  if (map.unlocked !== 1) throw new Error(`fresh session should only unlock level 1, got ${map.unlocked}`);

  // Open level 1 by tapping its island twice (select, then play).
  const node = await game.button('node1');
  await press(page, vp, node.x, node.y);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'level' && e.level === 1, 'level 1');

  // Lose on purpose.
  console.log(`[${label}] aiming away from the boats to lose…`);
  let lost = false;
  game.next(e => e.ev === 'lose', 'lose', 120000).then(() => { lost = true; }).catch(() => {});
  await aimAway(game, vp, () => lost, 120000);
  const lose = await game.waitFor(e => e.ev === 'lose', 'lose event', 5000);
  if (lose.level !== 1) throw new Error('lost the wrong level');
  await page.screenshot({ path: join(SHOTS, `${label}-lose.png`) });

  // Retry from the result panel.
  const retry = await game.button('Retry', 8000);
  await sleep(300);
  let m = game.mark();
  await press(page, vp, retry.x, retry.y);
  await game.next(e => e.ev === 'state' && e.screen === 'level' && e.level === 1, 'retry → level 1', 30000, m);

  // Win by steering the beam toward boats from the telemetry.
  console.log(`[${label}] steering toward the boats to win…`);
  let done = null;
  game.next(e => e.ev === 'win' || e.ev === 'lose', 'result', 150000, m).then(e => { done = e; }).catch(() => {});
  await steer(game, vp, 150000, () => done);
  if (!done || done.ev !== 'win') throw new Error(`expected to win level 1, got ${JSON.stringify(done)}`);
  await sleep(1800);
  await page.screenshot({ path: join(SHOTS, `${label}-win.png`) });

  const mapBtn = await game.button('Map', 8000);
  m = game.mark();
  await press(page, vp, mapBtn.x, mapBtn.y);
  const map2 = await game.next(e => e.ev === 'state' && e.screen === 'map', 'map after win', 30000, m);
  if (map2.unlocked < 2) throw new Error(`level 2 should be unlocked, got ${JSON.stringify(map2)}`);
  if (!(map2.stars[0] >= 1)) throw new Error('level 1 should show stars');
  await sleep(600);
  await page.screenshot({ path: join(SHOTS, `${label}-map-unlocked.png`) });

  // Progress persists across reloads (localStorage).
  m = game.mark();
  await page.reload();
  await game.next(e => e.ev === 'state' && e.screen === 'title', 'title after reload', 30000, m);
  await sleep(300);
  m = game.mark();
  await press(page, vp, vp.width / 2, vp.height * 0.6);
  const map3 = await game.next(e => e.ev === 'state' && e.screen === 'map', 'map after reload', 30000, m);
  if (map3.unlocked < 2) throw new Error('progress did not persist across reload');

  game.assertClean();
  await context.close();
  console.log(`session ok: ${label}`);
}

// -------------------------------------------------------------------- main

const browser = await launch();
let failed = false;
try {
  if (MODE === 'all' || MODE === 'session') {
    await firstSession(browser, VIEWPORTS[0]);
    await firstSession(browser, VIEWPORTS[4]);
  }
  if (MODE === 'all' || MODE === 'shots') await screenshotMatrix(browser);
} catch (e) {
  failed = true;
  console.error('E2E FAILED:', e.message);
} finally {
  await browser.close();
}
if (failed) process.exit(1);
console.log('E2E PASSED');
