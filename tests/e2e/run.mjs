// Pettu Lighthouse v0.2 end-to-end checks.
//
//   BASE_URL=http://127.0.0.1:8000 node run.mjs [a11y|session|daily|shots|all]
//
// a11y    axe (loading, game, error card; light + dark), canvas attributes,
//         hidden controls with aria-pressed toggles, Tab focus ring on canvas
//         controls and boats, arrow-key target cycling + Enter, roving arrows.
// session 412x915 touch (CDP touchscreen taps) and 1440x900 mouse: tap boats
//         to win night 1, pick an upgrade, then do nothing and lose night 2.
// daily   ?daily=2026-12-11 twice (share + clipboard), same seed/hash, Share text.
// shots   5 viewports x light/dark: loading, title, night with fog and boats,
//         upgrade picker, run over.
// Every page fails on any console error, page error or WebGL texture error.

import { chromium } from 'playwright';
import AxeBuilder from '@axe-core/playwright';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const BASE = (process.env.BASE_URL || process.argv.find(a => a.startsWith('http')) || 'http://127.0.0.1:8000').replace(/\/$/, '');
const MODE = process.argv.find(a => ['shots', 'session', 'daily', 'a11y', 'all'].includes(a)) || 'all';
const SHOTS = process.env.SHOTS_DIR || join(HERE, 'shots');
mkdirSync(SHOTS, { recursive: true });
const BUST = process.env.CACHE_BUST ? `&cb=${process.env.CACHE_BUST}` : '';

const VIEWPORTS = [
  { name: 'phone-412x915', width: 412, height: 915, mobile: true },
  { name: 'phone-360x780', width: 360, height: 780, mobile: true },
  { name: 'phone-land-844x390', width: 844, height: 390, mobile: true },
  { name: 'tablet-820x1180', width: 820, height: 1180, mobile: true },
  { name: 'desktop-1440x900', width: 1440, height: 900, mobile: false },
];

const sleep = ms => new Promise(r => setTimeout(r, ms));
const url = q => `${BASE}/?${q}${BUST}`;

function launch() {
  return chromium.launch({
    args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required'],
  });
}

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
      else if (/glBindTexture|deleted texture|INVALID_OPERATION|attempt to use a deleted/i.test(text)) this.errors.push(`webgl: ${text}`);
      if (!text.startsWith('PETTU ')) return;
      let ev;
      try { ev = JSON.parse(text.slice(6)); } catch { this.errors.push(`bad telemetry: ${text}`); return; }
      if (ev.ev === 'boats') { this.boats = ev; return; }
      if (ev.ev === 'ui') this.ui = ev;
      this.events.push(ev);
      if (!['ui', 'focus', 'aim'].includes(ev.ev)) console.log(`  [${label}] ${JSON.stringify(ev)}`);
    });
    page.on('pageerror', e => this.errors.push(`pageerror: ${e.message}`));
    page.on('requestfailed', r => { if (!r.url().includes('favicon')) this.errors.push(`requestfailed: ${r.url()} ${r.failure()?.errorText}`); });
  }
  mark() { return this.events.length; }
  async next(pred, what, timeout = 30000, start = 0) {
    const t0 = Date.now();
    while (Date.now() - t0 < timeout) {
      for (let i = start; i < this.events.length; i++) if (pred(this.events[i])) return this.events[i];
      await sleep(50);
    }
    throw new Error(`[${this.label}] timed out waiting for ${what}`);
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
  if (opts.delayWasm) await page.route('**/*.wasm', async route => { await sleep(opts.delayWasm); await route.continue(); });
  return { context, page, game };
}

async function press(page, vp, x, y) {
  if (vp.mobile) await page.touchscreen.tap(x, y);
  else await page.mouse.click(x, y);
}

async function tapButton(game, vp, id) {
  const b = await game.button(id);
  await press(game.page, vp, b.x, b.y);
}

/** Tap/click from title into a run (or daily with ?daily). */
async function startFromTitle(game, vp) {
  await game.next(e => e.ev === 'state' && e.screen === 'title', 'title');
  await sleep(400);
  const m = game.mark();
  await press(game.page, vp, vp.width / 2, vp.height * 0.45);
  return game.next(e => e.ev === 'night', 'night start', 30000, m);
}

/**
 * Keeper bot driven only by taps/clicks on boats: keeps the beam locked on
 * one boat and switches when another is about to hit a rock or the current
 * one is safe near the harbour.
 */
async function keepLight(game, vp, until, timeout = 180000) {
  const t0 = Date.now();
  let lastTap = 0;
  while (!until() && Date.now() - t0 < timeout) {
    const b = game.boats;
    if (b && b.phase === 'Playing' && !b.paused) {
      const near = s => Math.hypot(s.x - b.lh[0], s.y - b.lh[1]) < 24 * b.zoom;
      const cands = b.list.filter(s => !near(s));
      const cur = b.aim?.kind === 'boat' ? cands.find(s => s.id === b.aim.id) : null;
      const score = s => (s.lit ? 99 : (s.danger ?? 20));
      const needy = cands.slice().sort((a, c) => score(a) - score(c))[0];
      let pick = cur;
      if (!cur) pick = needy;
      else if (needy && needy.id !== cur.id && needy.danger !== null && needy.danger < 2.5 && cur.danger === null
        && Math.hypot(cur.x - b.lh[0], cur.y - b.lh[1]) < 60 * b.zoom) pick = needy;
      if (pick && (!cur || pick.id !== cur.id) && Date.now() - lastTap > 250) {
        lastTap = Date.now();
        await press(game.page, vp, pick.x, pick.y);
      }
    }
    await sleep(120);
  }
}

// ------------------------------------------------------------------ session

async function session(browser, vp) {
  const label = `session-${vp.name}`;
  const { context, page, game } = await newGame(browser, vp, 'dark', label);
  await page.goto(url('debug=1&speed=2&seed=4242'));
  const night = await startFromTitle(game, vp);
  if (night.night !== 1) throw new Error('run should start on night 1');
  await sleep(1500);
  await page.screenshot({ path: join(SHOTS, `${label}-night1.png`) });

  console.log(`[${label}] tapping boats to win night 1…`);
  let m = 0;
  let done = null;
  game.next(e => e.ev === 'win' || e.ev === 'lose', 'night 1 result', 200000, m).then(e => { done = e; }).catch(() => {});
  await keepLight(game, vp, () => done);
  if (!done || done.ev !== 'win') throw new Error(`[${label}] expected to win night 1, got ${JSON.stringify(done)}`);
  if (!game.events.some(e => e.ev === 'aim')) throw new Error('no aim events');
  const offers = await game.next(e => e.ev === 'offers', 'upgrade offers', 5000);
  if (offers.list.length !== 3) throw new Error(`expected 3 offers: ${JSON.stringify(offers)}`);
  await game.next(e => e.ev === 'state' && e.screen === 'upgrade', 'upgrade screen', 8000);
  await sleep(500);
  await page.screenshot({ path: join(SHOTS, `${label}-upgrade.png`) });
  m = game.mark();
  await tapButton(game, vp, 'up0');
  const pick = await game.next(e => e.ev === 'pick', 'pick', 5000, m);
  if (pick.id !== offers.list[0]) throw new Error(`picked ${pick.id}, offered ${offers.list[0]}`);
  const n2 = await game.next(e => e.ev === 'night' && e.night === 2, 'night 2', 10000, m);
  if (pick.id === 'tank' && !(n2.tank > 120)) throw new Error(`tank upgrade not applied: ${JSON.stringify(n2)}`);

  console.log(`[${label}] doing nothing in night 2…`);
  const lose = await game.next(e => e.ev === 'lose' || e.ev === 'win', 'night 2 result', 120000, m);
  if (lose.ev !== 'lose' || lose.night !== 2) throw new Error(`idle night 2 should be lost: ${JSON.stringify(lose)}`);
  await game.next(e => e.ev === 'over', 'run over', 5000, m);
  await game.next(e => e.ev === 'state' && e.screen === 'result', 'result screen', 8000, m);
  await sleep(500);
  await page.screenshot({ path: join(SHOTS, `${label}-run-over.png`) });
  const best = await page.evaluate(() => localStorage.getItem('pettu-lighthouse-run-v2'));
  if (!best) throw new Error('best run not stored');
  // Again → new run on night 1.
  m = game.mark();
  await tapButton(game, vp, 'Retry');
  await game.next(e => e.ev === 'night' && e.night === 1, 'new run', 10000, m);
  game.assertClean();
  await context.close();
  console.log(`session ok: ${label} (best ${best})`);
}

// -------------------------------------------------------------------- daily

function assertShareFormat(text, date) {
  const lines = text.split('\n');
  if (lines.length !== 3) throw new Error(`share text should have 3 lines: ${JSON.stringify(text)}`);
  if (lines[0] !== `Pettu Lighthouse · Daily Storm ${date}`) throw new Error(`bad share header ${JSON.stringify(lines[0])}`);
  const m = lines[1].match(/^🌩️ ([⛵💥]*) (\d+) home ([★☆]{3}) (\d+:\d{2})$/u);
  if (!m) throw new Error(`bad share body ${JSON.stringify(lines[1])}`);
  if ([...m[1]].filter(c => c === '⛵').length !== Number(m[2])) throw new Error(`emoji count mismatch ${lines[1]}`);
  if (lines[2] !== 'https://knybbe.github.io/pettu-lighthouse/?daily') throw new Error(`bad url ${lines[2]}`);
}

async function dailyOnce(browser, vp, mode, date) {
  const label = `daily-${mode}-${vp.name}`;
  const { context, page, game } = await newGame(browser, vp, 'dark', label);
  await page.addInitScript((mode) => {
    window.__sent = [];
    if (mode === 'share') {
      Object.defineProperty(navigator, 'share', { configurable: true, value: async d => { window.__sent.push(d?.text ?? ''); } });
    } else {
      Object.defineProperty(navigator, 'share', { configurable: true, value: undefined });
      Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async t => { window.__sent.push(t); } } });
    }
  }, mode);
  await page.goto(url(`daily=${date}&debug=1&speed=3`));
  await startFromTitle(game, vp);
  const d = await game.next(e => e.ev === 'daily', 'daily event', 5000);
  if (d.date !== date) throw new Error(`daily date ${d.date}`);
  let done = null;
  game.next(e => e.ev === 'win' || e.ev === 'lose', 'daily result', 200000).then(e => { done = e; }).catch(() => {});
  if (mode === 'clipboard') await keepLight(game, vp, () => done);
  else while (!done) await sleep(200);
  await game.next(e => e.ev === 'state' && e.screen === 'result', 'result', 8000);
  await sleep(400);
  await page.screenshot({ path: join(SHOTS, `${label}-result.png`) });
  const m = game.mark();
  await tapButton(game, vp, 'Share');
  const share = await game.next(e => e.ev === 'share', 'share', 5000, m);
  await sleep(400);
  const sent = await page.evaluate(() => window.__sent);
  if (sent.length !== 1 || sent[0] !== share.text) throw new Error(`share mismatch ${JSON.stringify(sent)}`);
  assertShareFormat(sent[0], date);
  const toast = await page.locator('#toast-txt').textContent();
  if (toast !== (mode === 'share' ? 'Shared!' : 'Copied!')) throw new Error(`toast ${toast}`);
  game.assertClean();
  await context.close();
  console.log(`daily ok: ${label} (${done.ev}, ${sent[0].split('\n')[1]})`);
  return { seed: d.seed, hash: d.hash };
}

async function dailyTest(browser) {
  const a = await dailyOnce(browser, VIEWPORTS[0], 'share', '2026-12-11');
  const b = await dailyOnce(browser, VIEWPORTS[4], 'clipboard', '2026-12-11');
  if (a.seed !== b.seed || a.hash !== b.hash) throw new Error(`daily not deterministic ${JSON.stringify([a, b])}`);
  console.log(`daily determinism ok: seed=${a.seed} hash=${a.hash}`);
}

// --------------------------------------------------------------------- a11y

async function a11yState(page) {
  return page.evaluate(() => {
    const nav = document.getElementById('a11y-controls');
    return {
      screen: nav.dataset.screen,
      display: getComputedStyle(nav).display,
      pointerEvents: getComputedStyle(nav).pointerEvents,
      buttons: [...nav.querySelectorAll('button')].map(b => ({ label: b.textContent.trim(), pressed: b.getAttribute('aria-pressed') })),
    };
  });
}

async function waitScreen(page, screen, timeout = 10000) {
  const t0 = Date.now();
  let s;
  while (Date.now() - t0 < timeout) {
    s = await a11yState(page);
    if (s.screen === screen && s.buttons.length) return s;
    await sleep(50);
  }
  throw new Error(`a11y screen ${screen} not reached: ${JSON.stringify(s)}`);
}

async function clickHidden(page, label) {
  const ok = await page.evaluate(want => {
    const b = [...document.querySelectorAll('#a11y-controls button')].find(b => b.textContent.trim() === want);
    if (!b) return false;
    b.focus(); b.click(); return true;
  }, label);
  if (!ok) throw new Error(`hidden button "${label}" not found`);
}

async function axeClean(page, label) {
  const res = await new AxeBuilder({ page }).analyze();
  if (res.violations.length) throw new Error(`[${label}] axe: ${res.violations.map(v => `${v.id}: ${v.nodes.map(n => n.html).join(' | ')}`).join('\n')}`);
}

async function pixelDiff(page, a, b) {
  return page.evaluate(async ([a64, b64]) => {
    const load = async s => createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob());
    const [ia, ib] = await Promise.all([load(a64), load(b64)]);
    const px = img => { const c = new OffscreenCanvas(img.width, img.height); const x = c.getContext('2d'); x.drawImage(img, 0, 0); return x.getImageData(0, 0, img.width, img.height).data; };
    const da = px(ia), db = px(ib);
    let n = 0;
    for (let i = 0; i < da.length; i += 4) if (Math.max(Math.abs(da[i] - db[i]), Math.abs(da[i + 1] - db[i + 1]), Math.abs(da[i + 2] - db[i + 2])) > 60) n++;
    return n;
  }, [a.toString('base64'), b.toString('base64')]);
}

/** Tab until `label` is focused; assert the focus event and a visible ring. */
async function focusRing(game, label, wantId, shot, diff = true) {
  const page = game.page;
  await page.evaluate(() => document.getElementById('glcanvas').focus());
  await sleep(150);
  let ev = null;
  for (let i = 0; i < 16 && !ev; i++) {
    const m = game.mark();
    await page.keyboard.press('Tab');
    const active = await page.evaluate(() => document.activeElement?.textContent?.trim() || '');
    if (active === label) ev = await game.next(e => e.ev === 'focus' && e.id === wantId, `focus ${wantId}`, 5000, m);
  }
  if (!ev) throw new Error(`could not Tab to "${label}"`);
  await sleep(200);
  await page.screenshot({ path: join(SHOTS, `focus-${shot}.png`) });
  if (diff) {
    const clip = { x: Math.max(0, ev.x - 10), y: Math.max(0, ev.y - 10), width: ev.w + 20, height: ev.h + 20 };
    const on = await page.screenshot({ clip });
    const m = game.mark();
    await page.evaluate(() => document.getElementById('glcanvas').focus());
    await game.next(e => e.ev === 'focus' && e.id === null, 'blur', 5000, m);
    await sleep(200);
    const off = await page.screenshot({ clip });
    const n = await pixelDiff(page, on, off);
    if (n < 150) throw new Error(`focus ring on ${wantId} not visible (${n} px)`);
    console.log(`  focus ring ok: ${label} -> ${wantId} (${n} px)`);
  } else {
    console.log(`  focus ok: ${label} -> ${wantId}`);
  }
}

async function a11yTest(browser) {
  const vp = VIEWPORTS[4];
  for (const scheme of ['light', 'dark']) {
    const { context, page, game } = await newGame(browser, vp, scheme, `axe-${scheme}`, { delayWasm: 3000 });
    await page.goto(url('debug=1'));
    await sleep(500);
    await axeClean(page, `loading-${scheme}`);
    await game.next(e => e.ev === 'state' && e.screen === 'title', 'title');
    await sleep(500);
    await axeClean(page, `game-${scheme}`);
    game.assertClean();
    await context.close();
    const ctx = await browser.newContext({ viewport: { width: vp.width, height: vp.height }, colorScheme: scheme });
    const p = await ctx.newPage();
    await p.route('**/*.wasm', r => r.fulfill({ status: 404, body: 'nope' }));
    await p.goto(url('x=1'));
    await p.locator('#err .btn').waitFor({ state: 'visible', timeout: 10000 });
    await axeClean(p, `error-${scheme}`);
    await ctx.close();
    console.log(`axe ok (${scheme}): loading, game, error card`);
  }

  const { context, page, game } = await newGame(browser, vp, 'dark', 'a11y-flow');
  await page.addInitScript(() => localStorage.setItem('pettu-lighthouse-joystick-side', 'left'));
  await page.goto(url('debug=1&seed=99'));
  await game.next(e => e.ev === 'state' && e.screen === 'title', 'title');
  if (await page.evaluate(() => localStorage.getItem('pettu-lighthouse-joystick-side')) !== null) throw new Error('old joystick key not removed');
  const canvas = await page.evaluate(() => { const c = document.getElementById('glcanvas'); return { role: c.getAttribute('role'), tab: c.getAttribute('tabindex'), label: c.getAttribute('aria-label') }; });
  if (canvas.role !== 'application' || canvas.tab !== '0') throw new Error(`canvas attrs ${JSON.stringify(canvas)}`);
  for (const kw of ['tap', 'arrow', 'Tab', 'F ', 'oil']) if (!canvas.label.includes(kw)) throw new Error(`aria-label missing ${kw}`);
  if (/joystick/i.test(canvas.label)) throw new Error('aria-label still mentions the joystick');
  const title = await waitScreen(page, 'title');
  if (title.display === 'none' || title.pointerEvents !== 'none') throw new Error('a11y layer style');
  const snd = title.buttons.find(b => b.label === 'Sound');
  if (!snd || snd.pressed !== 'true') throw new Error(`Sound toggle aria-pressed: ${JSON.stringify(title.buttons)}`);
  if (title.buttons.some(b => /joystick/i.test(b.label))) throw new Error('joystick toggle still present');
  await sleep(300);
  await focusRing(game, 'Play', 'start', 'title-play');
  await focusRing(game, 'Sound', 'mute', 'title-sound');

  let m = game.mark();
  await clickHidden(page, 'Play');
  await game.next(e => e.ev === 'night' && e.night === 1, 'night via a11y', 10000, m);
  let lvl = await waitScreen(page, 'level');
  const mode = lvl.buttons.find(b => b.label === 'Wide flood beam');
  const lamp = lvl.buttons.find(b => b.label === 'Lamp');
  if (mode?.pressed !== 'false' || lamp?.pressed !== 'true') throw new Error(`toggles: ${JSON.stringify(lvl.buttons)}`);
  await focusRing(game, 'Pause', 'pause', 'level-pause');
  await focusRing(game, 'Wide flood beam', 'mode', 'level-mode');
  m = game.mark();
  await clickHidden(page, 'Wide flood beam');
  await game.next(e => e.ev === 'mode' && e.mode === 'wide', 'mode wide', 5000, m);
  await sleep(200);
  lvl = await a11yState(page);
  if (lvl.buttons.find(b => b.label === 'Wide flood beam')?.pressed !== 'true') throw new Error('aria-pressed not updated on mode toggle');
  await clickHidden(page, 'Wide flood beam');

  // Boats appear as Tab targets with a focus ring on the canvas.
  await game.next(e => e.ev === 'spawn', 'first boat', 15000);
  await sleep(600);
  await focusRing(game, 'Light boat 1', 'boat0', 'level-boat', false);
  m = game.mark();
  await page.keyboard.press('Enter');
  const aim1 = await game.next(e => e.ev === 'aim' && e.aim?.kind === 'boat' && e.aim.id === 0, 'Enter on hidden boat button locks it', 5000, m);
  // Roving arrows inside the hidden layer.
  const before = await page.evaluate(() => document.activeElement?.textContent?.trim());
  await page.keyboard.press('ArrowDown');
  const after = await page.evaluate(() => document.activeElement?.textContent?.trim());
  if (before === after) throw new Error('arrow keys do not move between hidden controls');
  // Canvas arrow-key cycling with visible ring, Enter selects.
  await page.evaluate(() => document.getElementById('glcanvas').focus());
  await sleep(100);
  m = game.mark();
  await page.keyboard.press('ArrowRight');
  await sleep(400);
  if (game.boats.cursor === null) throw new Error('ArrowRight did not select a target');
  await page.screenshot({ path: join(SHOTS, 'focus-canvas-cursor.png') });
  await page.keyboard.press('ArrowRight');
  await sleep(300);
  const cursor = game.boats.cursor;
  await page.keyboard.press('Enter');
  if (cursor === 'harbour') await game.next(e => e.ev === 'aim' && e.aim?.kind === 'point', 'Enter aims harbour', 5000, m);
  else await game.next(e => e.ev === 'aim' && e.aim?.kind === 'boat' && e.aim.id === cursor, 'Enter locks cycled boat', 5000, m);
  console.log(`  keyboard targeting ok (hidden boat ${aim1.aim.id}, cursor ${cursor})`);
  // F key toggles the beam mode.
  m = game.mark();
  await page.keyboard.press('f');
  await game.next(e => e.ev === 'mode', 'F toggles mode', 5000, m);

  m = game.mark();
  await clickHidden(page, 'Pause');
  await game.next(e => e.ev === 'pause' && e.paused, 'pause', 5000, m);
  const pause = await waitScreen(page, 'pause');
  for (const want of ['Resume', 'Restart run', 'Title screen', 'Sound']) if (!pause.buttons.some(b => b.label === want)) throw new Error(`pause missing ${want}`);
  await focusRing(game, 'Resume', 'Resume', 'pause-resume');
  await clickHidden(page, 'Sound');
  await sleep(200);
  if ((await a11yState(page)).buttons.find(b => b.label === 'Sound')?.pressed !== 'false') throw new Error('Sound aria-pressed not false after mute');
  await clickHidden(page, 'Sound');
  m = game.mark();
  await clickHidden(page, 'Resume');
  await game.next(e => e.ev === 'pause' && !e.paused, 'resume', 5000, m);
  const live = await page.locator('#live').textContent();
  if (!live) throw new Error('no aria-live announcements');
  game.assertClean();
  await context.close();
  console.log('a11y flow ok');
}

// -------------------------------------------------------------------- shots

async function shots(browser) {
  for (const vp of VIEWPORTS) {
    for (const scheme of ['light', 'dark']) {
      const label = `${vp.name}-${scheme}`;
      const { context, page, game } = await newGame(browser, vp, scheme, label, { delayWasm: 1200 });
      await page.goto(url('debug=1&night=3&goal=2&speed=2&seed=31337'));
      await sleep(600);
      await page.screenshot({ path: join(SHOTS, `${label}-1-loading.png`) });
      await game.next(e => e.ev === 'state' && e.screen === 'title', 'title');
      await sleep(1200);
      await page.screenshot({ path: join(SHOTS, `${label}-2-title.png`) });
      await startFromTitle(game, vp);
      let done = null;
      game.next(e => e.ev === 'win' || e.ev === 'lose', 'result', 150000).then(e => { done = e; }).catch(() => {});
      // Night in progress: wait for at least two boats and play a little.
      const t0 = Date.now();
      await keepLight(game, vp, () => done || ((game.boats?.list.length ?? 0) >= 2 && Date.now() - t0 > 5000), 30000);
      await page.screenshot({ path: join(SHOTS, `${label}-3-night.png`) });
      const fog = game.boats?.fog?.length ?? 0;
      if (fog < 1) throw new Error(`[${label}] expected fog banks in night 3`);
      await keepLight(game, vp, () => done);
      if (done?.ev !== 'win') throw new Error(`[${label}] shots night should be won: ${JSON.stringify(done)}`);
      await game.next(e => e.ev === 'state' && e.screen === 'upgrade', 'upgrade', 8000);
      await sleep(500);
      await page.screenshot({ path: join(SHOTS, `${label}-4-upgrade.png`) });
      const m = game.mark();
      await tapButton(game, vp, 'up1');
      await game.next(e => e.ev === 'night' && e.night === 4, 'night 4', 10000, m);
      await game.next(e => e.ev === 'state' && e.screen === 'result', 'run over (idle)', 120000, m);
      await sleep(500);
      await page.screenshot({ path: join(SHOTS, `${label}-5-run-over.png`) });
      await tapButton(game, vp, 'Title');
      await sleep(300);
      game.assertClean();
      await context.close();
      console.log(`shots ok: ${label}`);
    }
  }
}

// --------------------------------------------------------------------- main

const browser = await launch();
let failed = false;
try {
  if (MODE === 'all' || MODE === 'a11y') await a11yTest(browser);
  if (MODE === 'all' || MODE === 'session') { await session(browser, VIEWPORTS[0]); await session(browser, VIEWPORTS[4]); }
  if (MODE === 'all' || MODE === 'daily') await dailyTest(browser);
  if (MODE === 'all' || MODE === 'shots') await shots(browser);
} catch (e) {
  failed = true;
  console.error('E2E FAILED:', e.message);
} finally {
  await browser.close();
}
if (failed) process.exit(1);
console.log('E2E PASSED');
