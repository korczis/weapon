// Opens the published site in a real browser, in both languages, once production serves the
// expected commit.
//
// Verify the deployed site in a real browser, against production, in both languages.
//
// First production must serve the commit under test: data/build.json names it, and both home
// pages were built from it (the CDN may keep an older page for some minutes). Then the browser
// suite of the build (tests/site-suite.mjs) runs on the live address, as a reader reaches it.
//
// Env:
//   BASE_URL     the live base (default: the address of site/config.toml)
//   SERVED       the commit production must serve; unset, the check judges what is served
//   SHOTS        a directory for the screenshots
//   WAIT_SECONDS how long to wait for that commit (default 1800: Pages can take over 15 min)

import { mkdirSync } from 'node:fs';
import { chromium } from 'playwright-core';
import { LANGS, launch, suite } from '../tests/site-suite.mjs';
import { SITE } from './gates/address.mjs';

const BASE = (process.env.BASE_URL || SITE).replace(/\/?$/, '/');
const SHA = process.env.SERVED || '';
const SHOTS = process.env.SHOTS || '';
const WAIT_SECONDS = Number(process.env.WAIT_SECONDS || 1800);

/** Why production does not serve the commit yet, or nothing. The query is new each time. */
async function behind(attempt) {
  const pages = LANGS.map((l) => l.prefix);
  for (const path of ['data/build.json', ...pages.map((p) => `${p}?nocache=${SHA}-${attempt}`), ...pages]) {
    try {
      const bust = path.endsWith('.json') ? `?nocache=${SHA}-${attempt}-${Date.now()}` : '';
      const answer = await fetch(BASE + path + bust, { cache: 'no-store' });
      if (!answer.ok) return `HTTP ${answer.status} for ${path}`;
      if (!(await answer.text()).includes(SHA)) return `${path || 'the home page'} is of another commit`;
    } catch (e) {
      return `fetch threw: ${e.cause?.code || e.code || e.message}`;
    }
  }
  return '';
}

async function waitForCommit() {
  const deadline = Date.now() + WAIT_SECONDS * 1000;
  for (let attempt = 1; ; attempt++) {
    const why = await behind(attempt);
    if (!why) return console.log(`  ok    production serves ${SHA} (attempt ${attempt})`);
    if (Date.now() > deadline) throw new Error(`production does not serve ${SHA} after ${WAIT_SECONDS} s: ${why}`);
    await new Promise((done) => { setTimeout(done, 15000); });
  }
}

try {
  if (SHOTS) mkdirSync(SHOTS, { recursive: true });
  if (SHA) await waitForCommit();
  const build = await (await fetch(`${BASE}data/build.json?nocache=${Date.now()}`, { cache: 'no-store' })).json();
  if (!build.results) throw new Error('production was published without the results of its tests');
  const browser = await launch(chromium);
  try {
    await suite(browser, { base: BASE, shots: SHOTS });
  } finally {
    await browser.close();
  }
  console.log('verify-production: OK, production works in Czech and in English');
} catch (e) {
  console.error(`verify-production: FAIL: ${e.message}`);
  process.exitCode = 1;
}
