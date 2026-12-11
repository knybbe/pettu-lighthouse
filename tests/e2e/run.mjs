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
// 3. Joystick (412x915 touch): steer only via the on-screen joystick to win
//    level 1 with the Right and Left settings, check a centre-screen drag does
//    not move the beam, multi-touch pause, side persistence; desktop shows the
//    stick only after touch input. a11y also checks the keyboard focus ring.
// Fails on any console error or page error.

import { chromium } from 'playwright';
import AxeBuilder from '@axe-core/playwright';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const BASE = (process.env.BASE_URL || process.argv.find(a => a.startsWith('http')) || 'http://127.0.0.1:8000').replace(/\/$/, '');
const MODE = process.argv.find(a => ['shots', 'session', 'daily', 'a11y', 'joystick', 'all'].includes(a)) || 'all';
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
    this.joy = null;
    page.on('console', msg => {
      const text = msg.text();
      if (msg.type() === 'error') this.errors.push(`console.error: ${text}`);
      if (!text.startsWith('PETTU ')) return;
      let ev;
      try { ev = JSON.parse(text.slice(6)); } catch { this.errors.push(`bad telemetry: ${text}`); return; }
      ev._at = Date.now();
      if (ev.ev === 'boats') this.boats = ev;
      else if (ev.ev === 'joy') { this.joy = ev; this.events.push(ev); }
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
      const held = await steer(game, vp, 4000, () => false, true);
      await page.screenshot({ path: join(SHOTS, `${label}-5-level${vp.mobile ? '-joystick-right' : ''}.png`) });
      await held.up();
      const pause = await game.button('pause');
      const pm = game.mark();
      await press(page, vp, pause.x, pause.y);
      await game.next(e => e.ev === 'pause' && e.paused, 'pause', 10000, pm);
      await sleep(400);
      await page.screenshot({ path: join(SHOTS, `${label}-6-paused.png`) });
      if (vp.mobile) {
        // Flip the joystick to the left from the pause menu and capture it.
        const toggle = await game.button('joyside');
        let tm = game.mark();
        await press(page, vp, toggle.x, toggle.y);
        await game.next(e => e.ev === 'joyside' && e.side === 'left', 'joyside', 5000, tm);
        await sleep(300);
        await page.screenshot({ path: join(SHOTS, `${label}-7-paused-joystick-left.png`) });
        const resume = await game.button('Resume');
        tm = game.mark();
        await press(page, vp, resume.x, resume.y);
        await game.next(e => e.ev === 'joy' && e.visible && e.side === 'left', 'left joystick', 5000, tm);
        await steer(game, vp, 2500);
        await page.screenshot({ path: join(SHOTS, `${label}-8-level-joystick-left.png`) });
      }
      game.assertClean();
      await context.close();
      console.log(`shots ok: ${label}`);
    }
  }
}

// ---------------------------------------------------------------- steering

/**
 * A pointer that aims the beam at a screen point. Mouse: move the cursor
 * there. Touch: the beam is steered ONLY through the on-screen joystick — the
 * touch always starts on the stick and the knob is pushed toward the target's
 * direction as seen from the lighthouse.
 */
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
      const b = game.boats;
      const j = b?.joy;
      if (!j || !j.visible) { await this.up(); return; }
      const dx = x - b.lh[0], dy = y - b.lh[1];
      const d = Math.hypot(dx, dy) || 1;
      if (!down) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: j.cx, y: j.cy, id: 1, radiusX: 8, radiusY: 8, force: 1 }] });
        down = true;
      }
      const kx = j.cx + (dx / d) * j.r * 0.8, ky = j.cy + (dy / d) * j.r * 0.8;
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: kx, y: ky, id: 1, radiusX: 8, radiusY: 8, force: 1 }] });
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
async function steer(game, vp, ms, until = () => false, hold = false) {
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
  if (!hold) await p.up();
  return p;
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

  // Enter level 2 after progress exists to capture the compact (icon-only) HUD.
  const play2 = await game.button('Play', 8000);
  m = game.mark();
  await press(page, vp, play2.x, play2.y);
  await game.next(e => e.ev === 'state' && e.screen === 'level' && e.level === 2, 'level 2 after reload', 30000, m);
  await sleep(600);
  await page.screenshot({ path: join(SHOTS, `${label}-level2-compact-hud.png`) });

  game.assertClean();
  await context.close();
  console.log(`session ok: ${label}`);
}

// ------------------------------------------------------------------- daily

function assertShareFormat(text, date, boats) {
  const lines = text.split('\n');
  if (lines.length !== 3) throw new Error(`share text should have 3 lines, got: ${JSON.stringify(text)}`);
  if (lines[0] !== `Pettu Lighthouse · Daily Storm ${date}`) {
    throw new Error(`unexpected share header: ${JSON.stringify(lines[0])}`);
  }
  const re = /^🌩️ ([⛵💥]+) (\d+)\/(\d+) saved ([★☆]{3}) (\d+:\d{2})$/;
  const m = lines[1].match(re);
  if (!m) throw new Error(`unexpected share body: ${JSON.stringify(lines[1])}`);
  const icons = [...m[1]];
  if (icons.length !== boats || Number(m[3]) !== boats) {
    throw new Error(`expected ${boats} boats in share line, got ${JSON.stringify(lines[1])}`);
  }
  const savedCount = icons.filter(c => c === '⛵').length;
  if (savedCount !== Number(m[2])) {
    throw new Error(`saved emoji count ${savedCount} != ${m[2]} in ${JSON.stringify(lines[1])}`);
  }
  if (lines[2] !== 'https://knybbe.github.io/pettu-lighthouse/?daily') {
    throw new Error(`unexpected share url: ${JSON.stringify(lines[2])}`);
  }
}

async function runDailyOnce(browser, vp, mode, date) {
  const label = `daily-${mode}-${vp.name}`;
  const { context, page, game } = await newGame(browser, vp, 'dark', label);
  if (mode === 'share') {
    await page.addInitScript(() => {
      window.__shared = [];
      Object.defineProperty(navigator, 'share', {
        configurable: true,
        value: async (data) => { window.__shared.push(data?.text ?? ''); },
      });
    });
  } else {
    await page.addInitScript(() => {
      window.__copied = [];
      Object.defineProperty(navigator, 'share', { configurable: true, value: undefined });
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: { writeText: async (text) => { window.__copied.push(text); } },
      });
    });
  }

  await page.goto(`${BASE}/?daily=${date}&debug=1`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  await sleep(400);
  // Tapping title with ?daily=YYYY-MM-DD goes straight into Daily Storm.
  let m = game.mark();
  await press(page, vp, vp.width / 2, vp.height * 0.58);
  const dailyEv = await game.next(e => e.ev === 'daily', 'daily event', 30000, m);
  if (dailyEv.date !== date) throw new Error(`expected daily date ${date}, got ${dailyEv.date}`);

  console.log(`[${label}] daily seed=${dailyEv.seed} hash=${dailyEv.hash} boats=${dailyEv.boats}`);
  let done = null;
  game.next(e => e.ev === 'win' || e.ev === 'lose', 'daily finish', 150000, m).then(e => { done = e; }).catch(() => {});
  if (mode === 'share') {
    await aimAway(game, vp, () => done, 120000);
  } else {
    await steer(game, vp, 150000, () => done);
  }
  if (!done) throw new Error(`[${label}] daily run did not finish`);
  await sleep(1800);
  await page.screenshot({ path: join(SHOTS, `${label}-result.png`) });

  // Daily result screen should expose Share, Retry, Map in the hidden a11y layer.
  const dailyA11y = await waitA11yScreen(page, 'result');
  for (const want of ['Share', 'Retry', 'Map']) {
    if (!dailyA11y.labels.includes(want)) {
      throw new Error(`[${label}] daily result a11y missing "${want}": ${JSON.stringify(dailyA11y.labels)}`);
    }
  }

  const shareBtn = await game.button('Share', 8000);
  m = game.mark();
  await press(page, vp, shareBtn.x, shareBtn.y);
  const shareEv = await game.next(e => e.ev === 'share', 'share event', 10000, m);
  await sleep(400);
  await page.screenshot({ path: join(SHOTS, `${label}-shared.png`) });

  const delivered = await page.evaluate((m) => (m === 'share' ? window.__shared : window.__copied), mode);
  if (!delivered || delivered.length !== 1) {
    throw new Error(`[${label}] expected 1 ${mode} call, got ${JSON.stringify(delivered)}`);
  }
  if (delivered[0] !== shareEv.text) {
    throw new Error(`[${label}] JS share text did not match Rust event`);
  }
  assertShareFormat(delivered[0], date, dailyEv.boats);

  const toastText = await page.locator('#toast-txt').textContent();
  const wantToast = mode === 'share' ? 'Shared!' : 'Copied!';
  if (toastText !== wantToast) {
    throw new Error(`[${label}] expected toast "${wantToast}", got "${toastText}"`);
  }

  // Return to map and verify the daily button is present with saved best.
  const mapBtn = await game.button('Map', 8000);
  m = game.mark();
  await press(page, vp, mapBtn.x, mapBtn.y);
  await game.next(e => e.ev === 'state' && e.screen === 'map', 'map after daily', 30000, m);
  await game.button('daily', 8000);

  game.assertClean();
  await context.close();
  console.log(`daily ok: ${label} (${done.ev} ${done.saved}/${done.total})`);
  return { seed: dailyEv.seed, hash: dailyEv.hash };
}

async function dailyTest(browser) {
  const date = '2026-12-11';
  const a = await runDailyOnce(browser, VIEWPORTS[0], 'share', date);
  const b = await runDailyOnce(browser, VIEWPORTS[4], 'clipboard', date);
  if (a.seed !== b.seed || a.hash !== b.hash) {
    throw new Error(`Daily Storm not deterministic! run1=${JSON.stringify(a)} run2=${JSON.stringify(b)}`);
  }
  console.log(`daily determinism ok: seed=${a.seed} hash=${a.hash}`);
}


// ------------------------------------------------------------------- focus

/** Count pixels that differ clearly between two PNG buffers (decoded in the page). */
async function pixelDiff(page, a, b) {
  return page.evaluate(async ([a64, b64]) => {
    const load = async (s) => createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob());
    const [ia, ib] = await Promise.all([load(a64), load(b64)]);
    const data = (img) => {
      const c = new OffscreenCanvas(img.width, img.height);
      const x = c.getContext('2d');
      x.drawImage(img, 0, 0);
      return x.getImageData(0, 0, img.width, img.height).data;
    };
    const da = data(ia), db = data(ib);
    let n = 0;
    for (let i = 0; i < da.length; i += 4) {
      const d = Math.max(Math.abs(da[i] - db[i]), Math.abs(da[i + 1] - db[i + 1]), Math.abs(da[i + 2] - db[i + 2]));
      if (d > 60) n++;
    }
    return { n, total: da.length / 4 };
  }, [a.toString('base64'), b.toString('base64')]);
}

/**
 * Press Tab until the hidden button `label` has focus, assert the game reports
 * the matching focused control id, and that the control region visibly changes
 * (focus ring) compared to the unfocused state. Saves both screenshots.
 */
async function checkFocusRing(game, label, wantId, shot) {
  const page = game.page;
  // Unfocused reference: focus the canvas.
  await page.evaluate(() => document.getElementById('glcanvas').focus());
  await game.waitFor(e => e.ev === 'focus' && e.id === null, 'focus cleared', 5000).catch(() => {});
  let ev = null;
  for (let i = 0; i < 12 && !ev; i++) {
    const m = game.mark();
    await page.keyboard.press('Tab');
    const active = await page.evaluate(() => document.activeElement?.textContent?.trim() || '');
    if (active === label) {
      ev = await game.next(e => e.ev === 'focus' && e.id === wantId, `focus event for ${wantId}`, 5000, m);
    }
  }
  if (!ev) throw new Error(`[${game.label}] could not Tab to hidden button "${label}"`);
  await sleep(250);
  const pad = 10;
  const clip = { x: Math.max(0, ev.x - pad), y: Math.max(0, ev.y - pad), width: ev.w + pad * 2, height: ev.h + pad * 2 };
  const focused = await page.screenshot({ clip });
  await page.screenshot({ path: join(SHOTS, `focus-${shot}.png`) });
  const m = game.mark();
  await page.evaluate(() => document.getElementById('glcanvas').focus());
  await game.next(e => e.ev === 'focus' && e.id === null, 'focus cleared on blur', 5000, m);
  await sleep(250);
  const plain = await page.screenshot({ clip });
  await page.screenshot({ path: join(SHOTS, `focus-${shot}-none.png`) });
  const diff = await pixelDiff(page, focused, plain);
  if (diff.n < 150) throw new Error(`[${game.label}] focus ring on "${wantId}" not visible enough (${diff.n} px changed)`);
  console.log(`  focus ring ok: ${label} -> ${wantId} (${diff.n}/${diff.total} px changed)`);
}

// -------------------------------------------------------------------- a11y

async function getA11yState(page) {
  return page.evaluate(() => {
    const nav = document.getElementById('a11y-controls');
    if (!nav) return null;
    const style = getComputedStyle(nav);
    const buttons = [...nav.querySelectorAll('button')].map(b => ({
      label: b.textContent.trim(),
      display: getComputedStyle(b).display,
      pointerEvents: getComputedStyle(b).pointerEvents,
    }));
    return {
      screen: nav.dataset.screen || '',
      display: style.display,
      pointerEvents: style.pointerEvents,
      labels: buttons.map(b => b.label),
      buttons,
    };
  });
}

async function waitA11yScreen(page, screen, timeout = 10000) {
  const t0 = Date.now();
  let last = null;
  while (Date.now() - t0 < timeout) {
    last = await getA11yState(page);
    if (last && last.screen === screen && last.labels.length > 0) return last;
    await sleep(50);
  }
  throw new Error(`timed out waiting for a11y screen "${screen}", last: ${JSON.stringify(last)}`);
}

async function activateA11yButton(page, label) {
  const ok = await page.evaluate((want) => {
    const nav = document.getElementById('a11y-controls');
    const btn = [...nav.querySelectorAll('button')].find(b => b.textContent.trim() === want);
    if (!btn) return false;
    btn.focus();
    btn.click();
    return true;
  }, label);
  if (!ok) throw new Error(`hidden a11y button "${label}" not found`);
}

async function assertAxeClean(page, label) {
  const res = await new AxeBuilder({ page }).analyze();
  if (res.violations.length > 0) {
    const detail = res.violations.map(v => `${v.id} (${v.impact}): ${v.nodes.map(n => n.html).join(' | ')}`).join('\n  ');
    throw new Error(`[${label}] axe violations:\n  ${detail}`);
  }
}

async function a11yTest(browser) {
  const vp = VIEWPORTS[4];

  // 1. Axe checks on loading screen and error card in both light and dark modes.
  for (const scheme of ['light', 'dark']) {
    const { context, page, game } = await newGame(browser, vp, scheme, `axe-load-${scheme}`, { delayWasm: 4000 });
    await page.goto(`${BASE}/?debug=1`);
    await sleep(500);
    await assertAxeClean(page, `loading-${scheme}`);
    await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
    await sleep(600);
    await assertAxeClean(page, `game-${scheme}`);
    game.assertClean();
    await context.close();
    console.log(`axe ok: loading + game (${scheme})`);

    // Error card (404 wasm) contrast and landmark/tabindex checks.
    const errCtx = await browser.newContext({ viewport: { width: vp.width, height: vp.height }, colorScheme: scheme });
    const errPage = await errCtx.newPage();
    await errPage.route('**/*.wasm', route => route.fulfill({ status: 404, body: 'Not found' }));
    await errPage.goto(`${BASE}/`);
    await errPage.locator('#err .btn').waitFor({ state: 'visible', timeout: 10000 });
    await assertAxeClean(errPage, `error-card-${scheme}`);
    await errCtx.close();
    console.log(`axe ok: error-card (${scheme})`);
  }

  // 2. Canvas aria-label + visually hidden buttons across title/map/level/pause/result.
  const { context, page, game } = await newGame(browser, vp, 'dark', 'a11y-flow');
  await page.goto(`${BASE}/?debug=1`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');

  const canvasInfo = await page.evaluate(() => {
    const c = document.getElementById('glcanvas');
    return {
      role: c?.getAttribute('role'),
      ariaLabel: c?.getAttribute('aria-label') || '',
      tabIndex: c?.getAttribute('tabindex'),
    };
  });
  if (canvasInfo.role !== 'application') throw new Error(`expected canvas role="application", got ${JSON.stringify(canvasInfo)}`);
  if (canvasInfo.tabIndex !== '0') throw new Error(`expected canvas tabindex="0", got ${JSON.stringify(canvasInfo)}`);
  for (const kw of ['beam', 'P', 'M', 'R']) {
    if (!canvasInfo.ariaLabel.includes(kw)) {
      throw new Error(`canvas aria-label missing "${kw}": ${canvasInfo.ariaLabel}`);
    }
  }

  // Title screen hidden controls.
  const titleA11y = await waitA11yScreen(page, 'title');
  if (titleA11y.display === 'none') throw new Error('a11y layer must not use display:none');
  if (titleA11y.pointerEvents !== 'none') throw new Error('a11y layer must set pointer-events:none');
  if (!titleA11y.labels.includes('Play') || !titleA11y.labels.some(l => l.startsWith('Daily Storm')) || !titleA11y.labels.some(l => l.startsWith('Sound:'))) {
    throw new Error(`unexpected title a11y labels: ${JSON.stringify(titleA11y.labels)}`);
  }

  // Keyboard focus ring on the canvas controls matching the hidden buttons.
  await sleep(500);
  await checkFocusRing(game, 'Play', 'start', 'title-play');
  await checkFocusRing(game, 'Sound: on', 'mute', 'title-sound');
  await checkFocusRing(game, 'Joystick: right', 'joyside', 'title-joystick');
  if (!titleA11y.labels.includes('Joystick: right')) throw new Error(`title a11y missing joystick toggle: ${JSON.stringify(titleA11y.labels)}`);

  // Activate hidden Play button on title -> opens map.
  let m = game.mark();
  await activateA11yButton(page, 'Play');
  await game.next(e => e.ev === 'state' && e.screen === 'map', 'map via a11y Play', 10000, m);
  const mapA11y = await waitA11yScreen(page, 'map');
  for (const want of ['Play', 'Play level 1']) {
    if (!mapA11y.labels.includes(want)) throw new Error(`map a11y missing "${want}": ${JSON.stringify(mapA11y.labels)}`);
  }
  if (!mapA11y.labels.some(l => l.startsWith('Daily Storm')) || !mapA11y.labels.some(l => l.startsWith('Sound:'))) {
    throw new Error(`map a11y missing Daily Storm / Sound: ${JSON.stringify(mapA11y.labels)}`);
  }

  // Activate hidden "Play level 1" -> enters level 1.
  m = game.mark();
  await activateA11yButton(page, 'Play level 1');
  await game.next(e => e.ev === 'state' && e.screen === 'level' && e.level === 1, 'level 1 via a11y', 10000, m);
  const levelA11y = await waitA11yScreen(page, 'level');
  if (!levelA11y.labels.includes('Pause') || !levelA11y.labels.some(l => l.startsWith('Sound:'))) {
    throw new Error(`level a11y unexpected: ${JSON.stringify(levelA11y.labels)}`);
  }

  await checkFocusRing(game, 'Pause', 'pause', 'level-pause');

  // Activate hidden "Pause" button -> verify real pause in debug telemetry.
  m = game.mark();
  await activateA11yButton(page, 'Pause');
  await game.next(e => e.ev === 'pause' && e.paused === true, 'pause via a11y', 10000, m);
  const pauseA11y = await waitA11yScreen(page, 'pause');
  for (const want of ['Resume', 'Retry', 'Map', 'Sound: on', 'Joystick: right']) {
    if (!pauseA11y.labels.includes(want)) throw new Error(`pause a11y missing "${want}": ${JSON.stringify(pauseA11y.labels)}`);
  }
  await checkFocusRing(game, 'Resume', 'Resume', 'pause-resume');
  await checkFocusRing(game, 'Joystick: right', 'joyside', 'pause-joystick');

  // Toggle sound via hidden button and verify label updates.
  await activateA11yButton(page, 'Sound: on');
  await sleep(150);
  const mutedA11y = await getA11yState(page);
  if (!mutedA11y.labels.includes('Sound: off')) throw new Error(`expected Sound: off after toggle, got ${JSON.stringify(mutedA11y.labels)}`);
  await activateA11yButton(page, 'Sound: off');
  await sleep(150);

  // Resume via hidden button -> verify unpaused in telemetry.
  m = game.mark();
  await activateA11yButton(page, 'Resume');
  await game.next(e => e.ev === 'pause' && e.paused === false, 'resume via a11y', 10000, m);
  await waitA11yScreen(page, 'level');

  // Win level 1 to check campaign result screen hidden buttons (Retry, Map, Next).
  let done = null;
  game.next(e => e.ev === 'win' || e.ev === 'lose', 'level 1 finish', 150000, m).then(e => { done = e; }).catch(() => {});
  await steer(game, vp, 150000, () => done);
  if (!done || done.ev !== 'win') throw new Error(`expected level 1 win in a11yTest, got ${JSON.stringify(done)}`);
  const resultA11y = await waitA11yScreen(page, 'result');
  for (const want of ['Retry', 'Map', 'Next']) {
    if (!resultA11y.labels.includes(want)) throw new Error(`result a11y missing "${want}": ${JSON.stringify(resultA11y.labels)}`);
  }
  const liveText = await page.locator('#live').textContent();
  if (!liveText || !liveText.includes('Harbor safe')) {
    throw new Error(`expected aria-live win announcement, got ${JSON.stringify(liveText)}`);
  }

  // Return to map via hidden Map button and verify "Play level 2" is now exposed.
  m = game.mark();
  await activateA11yButton(page, 'Map');
  await game.next(e => e.ev === 'state' && e.screen === 'map', 'map after win via a11y', 10000, m);
  const map2A11y = await waitA11yScreen(page, 'map');
  if (!map2A11y.labels.includes('Play level 2')) {
    throw new Error(`expected "Play level 2" on unlocked map, got ${JSON.stringify(map2A11y.labels)}`);
  }

  game.assertClean();
  await context.close();
  console.log('a11y flow ok: canvas + title/map/level/pause/result + live region');
}


// ---------------------------------------------------------------- joystick

const angDiff = (a, b) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));

async function waitBeamStill(game, timeout = 8000) {
  const t0 = Date.now();
  let last = null;
  while (Date.now() - t0 < timeout) {
    const b = game.boats;
    if (b && last && b !== last && angDiff(b.beam, last.beam) < 0.001) return b.beam;
    last = b;
    await sleep(300);
  }
  throw new Error(`[${game.label}] beam never settled`);
}

/** Win level 1 on a touch phone steering only with the joystick. */
async function winWithJoystick(game, vp, side, m) {
  const j = await game.next(e => e.ev === 'joy' && e.visible, 'joystick visible', 15000, m);
  if (j.side !== side) throw new Error(`expected joystick ${side}, got ${JSON.stringify(j)}`);
  if (side === 'right' ? j.cx < vp.width / 2 : j.cx > vp.width / 2) throw new Error(`joystick not on the ${side}: ${JSON.stringify(j)}`);
  if (j.r < 56 || j.r > 64) throw new Error(`joystick radius ${j.r} outside 56–64`);
  if (j.cy + j.r > vp.height - 16 + 0.5) throw new Error('joystick violates bottom margin');
  let done = null;
  game.next(e => e.ev === 'win' || e.ev === 'lose', 'result', 150000, m).then(e => { done = e; }).catch(() => {});
  await steer(game, vp, 150000, () => done);
  if (!done || done.ev !== 'win') throw new Error(`[${game.label}] expected joystick win (${side}), got ${JSON.stringify(done)}`);
  console.log(`  joystick ${side}: won level 1 (${done.saved} saved, ${done.wrecks} wrecks)`);
}

async function joystickTest(browser) {
  const vp = VIEWPORTS[0];
  const { context, page, game } = await newGame(browser, vp, 'dark', 'joystick-412x915');
  const cdp = await context.newCDPSession(page);
  const touch = (type, pts) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: pts.map(p => ({ radiusX: 8, radiusY: 8, force: 1, ...p })) });
  await page.goto(`${BASE}/?debug=1&level=1`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  const titleA11y = await waitA11yScreen(page, 'title');
  if (!titleA11y.labels.includes('Joystick: right')) throw new Error(`default should be right: ${JSON.stringify(titleA11y.labels)}`);
  await sleep(300);
  let m = game.mark();
  await press(page, vp, vp.width / 2, vp.height * 0.45);
  await game.next(e => e.ev === 'state' && e.screen === 'level' && e.level === 1, 'level 1', 30000, m);
  const j = await game.next(e => e.ev === 'joy' && e.visible, 'joystick visible', 15000, m);

  // A drag that starts in the middle of the screen must not move the beam.
  await sleep(1500);
  const before = await waitBeamStill(game);
  const cx = vp.width / 2, cy = vp.height / 2;
  await touch('touchStart', [{ x: cx, y: cy, id: 5 }]);
  for (let i = 1; i <= 10; i++) {
    await touch('touchMove', [{ x: cx + i * 15, y: cy - i * 25, id: 5 }]);
    await sleep(80);
  }
  await touch('touchEnd', []);
  await sleep(700);
  const after = game.boats.beam;
  if (angDiff(before, after) > 0.002) throw new Error(`centre drag moved the beam: ${before} -> ${after}`);
  console.log(`  centre drag ignored (beam ${before.toFixed(3)} -> ${after.toFixed(3)})`);

  // The joystick turns the beam toward the stick direction (absolute aim): push left.
  await touch('touchStart', [{ x: j.cx, y: j.cy, id: 1 }]);
  await touch('touchMove', [{ x: j.cx - j.r, y: j.cy, id: 1 }]);
  await sleep(2500);
  if (angDiff(game.boats.beam, Math.PI) > 0.15) throw new Error(`joystick left should aim the beam west, beam=${game.boats.beam}`);
  // Second finger taps Pause while the thumb holds the stick.
  const pauseBtn = await game.button('pause');
  m = game.mark();
  await touch('touchStart', [{ x: j.cx - j.r, y: j.cy, id: 1 }, { x: pauseBtn.x, y: pauseBtn.y, id: 2 }]);
  await sleep(60);
  // Lift only the second finger (CDP touchEnd lists the points that end).
  await touch('touchEnd', [{ x: pauseBtn.x, y: pauseBtn.y, id: 2 }]);
  await game.next(e => e.ev === 'pause' && e.paused, 'multi-touch pause', 5000, m);
  await touch('touchEnd', []);
  await sleep(300);
  await page.screenshot({ path: join(SHOTS, 'joystick-412x915-pause-menu.png') });
  const resume = await game.button('Resume');
  m = game.mark();
  await press(page, vp, resume.x, resume.y);
  await game.next(e => e.ev === 'pause' && !e.paused, 'resume', 5000, m);
  console.log('  multi-touch: pause tapped while holding the joystick');

  await winWithJoystick(game, vp, 'right', 0);

  // Switch to Left from the pause menu of level 2, then reload: it persists.
  await sleep(1800);
  const next = await game.button('Next', 8000);
  m = game.mark();
  await press(page, vp, next.x, next.y);
  await game.next(e => e.ev === 'state' && e.screen === 'level' && e.level === 2, 'level 2', 30000, m);
  await sleep(500);
  const p2 = await game.button('pause');
  m = game.mark();
  await press(page, vp, p2.x, p2.y);
  await game.next(e => e.ev === 'pause' && e.paused, 'pause level 2', 5000, m);
  const toggle = await game.button('joyside');
  m = game.mark();
  await press(page, vp, toggle.x, toggle.y);
  await game.next(e => e.ev === 'joyside' && e.side === 'left', 'joyside left', 5000, m);
  const pauseA11y = await waitA11yScreen(page, 'pause');
  if (!pauseA11y.labels.includes('Joystick: left')) throw new Error(`pause a11y label not updated: ${JSON.stringify(pauseA11y.labels)}`);
  await sleep(200);
  await page.screenshot({ path: join(SHOTS, 'joystick-412x915-pause-toggled-left.png') });
  const stored = await page.evaluate(() => localStorage.getItem('pettu-lighthouse-joystick-side'));
  if (stored !== 'left') throw new Error(`side not stored: ${stored}`);
  const resume2 = await game.button('Resume');
  m = game.mark();
  await press(page, vp, resume2.x, resume2.y);
  const jl = await game.next(e => e.ev === 'joy' && e.visible && e.side === 'left', 'joystick moved left', 5000, m);
  if (jl.cx > vp.width / 2) throw new Error(`joystick did not move left: ${JSON.stringify(jl)}`);

  m = game.mark();
  await page.reload();
  await game.next(e => e.ev === 'state' && e.screen === 'title', 'title after reload', 30000, m);
  const t2 = await waitA11yScreen(page, 'title');
  if (!t2.labels.includes('Joystick: left')) throw new Error(`side did not persist: ${JSON.stringify(t2.labels)}`);
  await sleep(300);
  m = game.mark();
  await press(page, vp, vp.width / 2, vp.height * 0.45);
  await game.next(e => e.ev === 'state' && e.screen === 'level' && e.level === 1, 'level 1 again', 30000, m);
  await winWithJoystick(game, vp, 'left', m);
  game.assertClean();
  await context.close();

  // Desktop: no joystick until touch input; mouse use hides it again.
  const dvp = VIEWPORTS[4];
  const ctx2 = await browser.newContext({ viewport: { width: dvp.width, height: dvp.height }, hasTouch: true, colorScheme: 'dark' });
  const page2 = await ctx2.newPage();
  const g2 = new Game(page2, 'joystick-desktop');
  await page2.goto(`${BASE}/?debug=1&level=1`);
  await g2.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  await page2.mouse.move(300, 300);
  await sleep(200);
  m = g2.mark();
  await page2.mouse.click(dvp.width / 2, dvp.height * 0.45);
  await g2.next(e => e.ev === 'state' && e.screen === 'level', 'level', 30000, m);
  await sleep(800);
  if (g2.joy?.visible) throw new Error(`joystick should be hidden for mouse users: ${JSON.stringify(g2.joy)}`);
  m = g2.mark();
  await page2.touchscreen.tap(dvp.width / 2, dvp.height / 2);
  await g2.next(e => e.ev === 'joy' && e.visible && e.touch, 'joystick after touch', 5000, m);
  await sleep(500);
  await page2.screenshot({ path: join(SHOTS, 'joystick-desktop-1440x900-after-touch.png') });
  m = g2.mark();
  await page2.mouse.move(500, 500, { steps: 3 });
  await g2.next(e => e.ev === 'joy' && !e.visible && !e.touch, 'joystick hidden after mouse', 5000, m);
  g2.assertClean();
  await ctx2.close();
  console.log('joystick ok: right + left wins, centre drag ignored, multi-touch pause, persistence, desktop show/hide');
}

// -------------------------------------------------------------------- main

const browser = await launch();
let failed = false;
try {
  if (MODE === 'all' || MODE === 'a11y') await a11yTest(browser);
  if (MODE === 'all' || MODE === 'session') {
    await firstSession(browser, VIEWPORTS[0]);
    await firstSession(browser, VIEWPORTS[4]);
  }
  if (MODE === 'all' || MODE === 'joystick') await joystickTest(browser);
  if (MODE === 'all' || MODE === 'daily') await dailyTest(browser);
  if (MODE === 'all' || MODE === 'shots') await screenshotMatrix(browser);
} catch (e) {
  failed = true;
  console.error('E2E FAILED:', e.message);
} finally {
  await browser.close();
}
if (failed) process.exit(1);
console.log('E2E PASSED');
