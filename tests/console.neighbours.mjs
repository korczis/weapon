// The console against the real masscand, masscan and algoglyph (scripts/neighbours.sh). masscan
// runs the offline scan itself; what a transmitting scan would find is played
// (tests/scanner-real.mjs), so nothing is sent.

import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { chromium } from 'playwright-core';
import { banner, open, start } from './scanner-real.mjs';
import { launch, WAIT } from './site-suite.mjs';
import { grant, joined, weapon } from './weapon-server.mjs';

const lab = process.env.WEAPON_ALGOGLYPH_LAB;
assert.ok(lab, 'WEAPON_ALGOGLYPH_LAB names no library; run scripts/neighbours.sh');
const groups = readFileSync(new URL('../federation/algoglyph.toml', import.meta.url), 'utf8');
const real = await start();
const server = await weapon({ local: 'local', config: (dir) => {
  writeFileSync(join(dir, 'engagement.toml'), grant('2999-01-01T00:00:00Z'));
  const sha256 = createHash('sha256').update(readFileSync(lab)).digest('hex');
  return `engagement = '${join(dir, 'engagement.toml')}'\n[groups]\n${groups}\n[[library]]\nname = 'algoglyph'\npath = '${lab}'\nsha256 = '${sha256}'\n`
    + "input = 'ag_lab_input'\nrun = 'ag_lab_run'\noutput = 'ag_lab_output'\nfuel = 200000000000\nmemory_mib = 512\n"
    + joined('masscan', real.url, ['masscan_scan_start', 'masscan_jobs_cancel']);
} });
const browser = await launch(chromium);
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.setDefaultTimeout(WAIT);
  await page.goto(`${server.url}console#local=local`);
  const words = JSON.parse(await page.locator('[data-page-data]').textContent()).words;
  const act = (name) => page.locator(`[data-act=${name}]:visible`).first();
  const ends = (text) => page.locator('[data-end]', { hasText: text }).waitFor();
  /** Plan and start; gives the job's id once the page follows it. */
  async function scan(offline) {
    await page.locator('[data-field=offline]:visible').setChecked(offline);
    await act('plan').click();
    await act('start').click();
    const text = await page.locator('[data-started]').textContent();
    return /\d{14}-[0-9a-f]{12}/.exec(text)[0];
  }
  await scan(true);
  await ends(words.ends.succeeded);
  await ends(words.end_offline);

  real.finds([open('192.0.2.1', 443)]);
  real.hold(false);
  const before = await scan(false);
  await ends('1');
  const text = '<b>one</b>';
  real.finds(['192.0.2.1', '192.0.2.2'].flatMap((ip) => [open(ip, 443), banner(ip, 443, 'X509', text)]));
  real.hold(true);
  const after = await scan(false);
  await page.waitForFunction(() => document.querySelector('[data-table=records] table').getAttribute('aria-rowcount') === '5');
  real.hold(false);
  await ends(words.ends.succeeded);
  // One that is stopped ends as cancelled, in the scanner's own time.
  real.hold(true);
  await scan(false);
  await act('stop').click();
  await act('stop-yes').click();
  await ends(words.ends.cancelled);

  await page.locator('[data-tab=compare]').click();
  await page.locator('[data-before]').selectOption(before);
  await page.locator('[data-after]').selectOption(after);
  // The real library groups the hosts in this answer, so it has a bound of its own and says how long
  // it took.
  const asked = performance.now();
  await act('compare').click();
  await page.locator('[data-said=compare]:is([data-kind=done], [data-kind=error])').waitFor({ timeout: 120_000 });
  const took = `the comparison took ${((performance.now() - asked) / 1000).toFixed(1)} s`;
  await page.locator('[data-graph]').scrollIntoViewIfNeeded(); // it is drawn when the reader comes near
  await page.waitForFunction(() => document.querySelector('[data-graph]')?._cy?.nodes().length === 3).catch(async (e) => {
    const nodes = await page.evaluate(() => document.querySelector('[data-graph]')?._cy?.nodes().map((n) => n.id()));
    const said = await page.locator('[data-said=compare], [data-compared]').allInnerTexts();
    throw new Error(`${took}, then the graph held ${JSON.stringify(nodes) ?? 'nothing'} and the page said: ${said.join(' | ').slice(0, 2000)}`, { cause: e });
  });
  assert.ok((await page.locator('table[data-groups] tbody').textContent()).includes(text));
  assert.equal(await page.locator('[data-console] b').count(), 0);
  assert.deepEqual(errors, []);
  console.log('console: a real scanner planned, ran, was stopped and compared; ' + took);
} finally {
  await browser.close();
  server.end();
  real.end();
}
