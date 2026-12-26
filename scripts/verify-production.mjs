// Verify the deployed weapon site in a real browser, against production.
//
// The owner's bar: a production check sees what a reader sees — it runs a real
// browser against the live URL, not a loopback build. It first confirms production
// serves the commit under test (site/data/build.json → .commit === GITHUB_SHA),
// then loads the page, asserts the landing's structure rendered and the capability
// dashboard populated, and fails on any console or page error.
//
// Node built-ins + playwright-core only (the weapon runner's node is Homebrew's at
// /usr/local/bin/node; the asdf shim is broken). Chromium comes from
// `playwright-core install chromium-headless-shell` in CI, or the system channel.
//
// Env:
//   BASE_URL     the live base, e.g. https://korczis.github.io/weapon/ (default)
//   GITHUB_SHA   the commit production must serve before the browser check (optional
//                locally; when set, the script polls build.json until it matches)
//   SHOTS        directory for the screenshots (default $RUNNER_TEMP/shots or ./shots)
//   WAIT_SECONDS how long to wait for production to serve GITHUB_SHA (default 1800;
//                GitHub Pages deploy->edge propagation to the runner can exceed 15 min)

import { chromium } from 'playwright-core';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

const BASE = (process.env.BASE_URL || 'https://korczis.github.io/weapon/').replace(/\/?$/, '/');
const SHA = process.env.GITHUB_SHA || '';
const SHOTS = process.env.SHOTS || join(process.env.RUNNER_TEMP || '.', 'shots');
const WAIT_SECONDS = Number(process.env.WAIT_SECONDS || 1800);
const BUST = `?nocache=${SHA || Date.now()}`;

const fail = (msg) => { console.error(`verify-production: FAIL — ${msg}`); process.exit(1); };
const ok = (msg) => console.log(`  ok  ${msg}`);

// 1) Production serves the commit under test (skipped when GITHUB_SHA is unset).
async function waitForCommit() {
  if (!SHA) { console.log('  --  GITHUB_SHA unset: not gating on the served commit'); return; }
  const deadline = Date.now() + WAIT_SECONDS * 1000;
  // Remember why each attempt did not match, so a timeout names its cause instead
  // of hanging silently: a swallowed fetch error (e.g. the runner node's missing CA
  // store throwing UNABLE_TO_GET_ISSUER_CERT_LOCALLY) is what made earlier runs look
  // like CDN lag when production was already serving the commit.
  let last = 'no attempt completed';
  for (let attempt = 1; ; attempt++) {
    try {
      // Bust per attempt: a constant key lets the Pages CDN cache the first
      // (possibly pre-deploy) response for the whole window, so the poll never
      // sees the new build.json even after it is live.
      const res = await fetch(`${BASE}data/build.json?nocache=${SHA}-${attempt}-${Date.now()}`, {
        cache: 'no-store',
      });
      if (res.ok) {
        const { commit } = await res.json();
        if (commit === SHA) { ok(`production serves ${SHA} (attempt ${attempt})`); return; }
        last = `served ${commit || '(no commit field)'} , want ${SHA}`;
      } else {
        last = `HTTP ${res.status} for data/build.json`;
      }
    } catch (e) { last = `fetch threw: ${e.cause?.code || e.code || e.message}`; }
    if (Date.now() > deadline) {
      fail(`production did not serve ${SHA} within ${WAIT_SECONDS}s (last: ${last})`);
    }
    await new Promise((r) => setTimeout(r, 15000));
  }
}

// 2) Resolve a Chromium: a downloaded headless shell (CI) or the system Chrome channel.
async function launch() {
  const errors = [];
  try {
    return { browser: await chromium.launch(), errors };
  } catch (e1) {
    for (const channel of ['chrome', 'chromium', 'msedge']) {
      try { return { browser: await chromium.launch({ channel }), errors }; } catch { /* next */ }
    }
    fail(`no Chromium available (${e1.message}); run: node node_modules/playwright-core/cli.js install chromium-headless-shell`);
  }
}

async function main() {
  mkdirSync(SHOTS, { recursive: true });
  await waitForCommit();

  const { browser } = await launch();
  const consoleErrors = [];
  const pageErrors = [];
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => pageErrors.push(e.message));

  const url = `${BASE}${BUST}`;
  const resp = await page.goto(url, { waitUntil: 'networkidle', timeout: 60000 });
  if (!resp || !resp.ok()) fail(`GET ${url} → ${resp ? resp.status() : 'no response'}`);
  ok(`loaded ${url} (${resp.status()})`);

  // Title and H1 carry the reframed, CEH framing — never the old "Weaponize" line.
  const title = await page.title();
  if (!/CEH|purple-team/i.test(title)) fail(`title lacks the CEH/purple-team framing: ${title}`);
  if (/weaponize your/i.test(title)) fail(`title still says "Weaponize your": ${title}`);
  ok(`title: ${title}`);

  const h1 = (await page.locator('h1').first().innerText()).replace(/\s+/g, ' ').trim();
  if (!h1) fail('no visible H1');
  if (/weaponize your/i.test(h1)) fail(`H1 still says "Weaponize your": ${h1}`);
  ok(`H1: ${h1}`);

  // Every landing section rendered (derived entity + marketing sections).
  for (const id of ['what', 'surfaces', 'instrument', 'stack', 'capabilities', 'ecosystem', 'extend', 'architecture']) {
    const n = await page.locator(`#${id}`).count();
    if (n < 1) fail(`section #${id} missing`);
  }
  ok('all 8 landing sections present');

  // The capability dashboard populated from the derived capabilities.json (a non-zero count).
  await page.locator('#capabilities').scrollIntoViewIfNeeded();
  await page.waitForTimeout(500);
  const dashText = await page.locator('#capabilities').innerText();
  const nums = (dashText.match(/\d+/g) || []).map(Number);
  if (!nums.some((x) => x > 0)) fail('capability dashboard shows no non-zero counts');
  ok(`capability dashboard populated (max count ${Math.max(...nums)})`);

  await page.screenshot({ path: join(SHOTS, 'weapon-production-desktop.png'), fullPage: true });
  await context.close();

  // Mobile-first bar: a real phone reader loads at 390px (a fresh context, never a
  // resize of the desktop page — a resize measures the graphs mid-relayout, not what
  // a reader sees). Trigger every lazy figure, let its resize settle, then assert no
  // horizontal overflow.
  const mobile = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true });
  const mp = await mobile.newPage();
  await mp.goto(`${BASE}${BUST}`, { waitUntil: 'networkidle', timeout: 60000 });
  for (const id of ['capabilities', 'ecosystem', 'architecture', 'stack', 'extend']) {
    await mp.locator(`#${id}`).scrollIntoViewIfNeeded().catch(() => {});
    await mp.waitForTimeout(700);
  }
  await mp.evaluate(() => window.scrollTo(0, 0));
  await mp.waitForTimeout(500);
  const overflow = await mp.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  if (overflow > 2) fail(`horizontal overflow at 390px: ${overflow}px`);
  ok('no horizontal overflow at 390px');
  await mp.screenshot({ path: join(SHOTS, 'weapon-production-phone.png'), fullPage: true });
  await mobile.close();

  await browser.close();

  if (pageErrors.length) fail(`page errors: ${pageErrors.join(' | ')}`);
  if (consoleErrors.length) fail(`console errors: ${consoleErrors.join(' | ')}`);
  ok('no console or page errors');
  console.log('verify-production: OK — production renders the reframed weapon landing in a real browser');
}

main().catch((e) => fail(e.stack || e.message));
