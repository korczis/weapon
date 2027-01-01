// The console of `weapon serve` in a real browser: a real weapon with real configurations, and a
// scanner that answers with a record of the real one (tests/scanner.mjs).

import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { accessible, launch, open as browse, overflow, PHONE, NO_STORAGE, WAIT } from './site-suite.mjs';
import { desk, deskHanded, deskStrange } from './desk-suite.mjs';
import { banner, log, open, progress, scanner } from './scanner.mjs';
import { grant, joined, library, run, weapon } from './weapon-server.mjs';

const LOCAL = 'e2elocal';
const VALID = '2999-01-01T00:00:00Z';
// Markup, and a character that turns the direction: undrawn, it would read "exe.png".
const HOSTILE = '<img src=x onerror="window.hit=1"><b>bold</b>\u202Egnp.exe';
const SHOWN = HOSTILE.replace('\u202E', '\\u{202E}');
/** Nothing on the page turns or hides the text beside it, in no element and in no attribute. */
const straight = async (page) => {
  const lacking = await page.evaluate(() => {
    const { facts } = JSON.parse(document.querySelector('[data-page-data]').textContent).words;
    return [...document.querySelectorAll('[data-fact]')].map((el) => el.dataset.fact).filter((name) => !facts[name]);
  });
  assert.deepEqual(lacking, [], 'a fact without a word');
  assert.deepEqual(await page.evaluate(() => [...document.querySelectorAll('[data-console] *')]
    .flatMap((el) => [...el.attributes].map((one) => one.value).concat([...el.childNodes].filter((one) => one.nodeType === 3).map((one) => one.data)))
    .filter((text) => /[\p{Cf}\u0007]/u.test(text))), []);
};
const SEARCHES = JSON.parse(readFileSync(new URL('searches.json', import.meta.url), 'utf8'));
const TOOLS = { start: 'masscan_scan_start', stop: 'masscan_jobs_cancel' };
const DESK = { width: 1280, height: 1000 };

/** Four hosts of the later scan: two with one certificate, two with the same open ports. */
const GROUPS = { check: true, output: { comp: [0, 0, 2, 2, 0, 2] } };
const alike = (text) => [open('192.0.2.1', 443), open('192.0.2.2', 443), banner('192.0.2.1', 443, 'X509', text), banner('192.0.2.2', 443, 'X509', text),
  ...['192.0.2.3', '192.0.2.4'].flatMap((ip) => [open(ip, 22), open(ip, 80)])];

/** What the parts share: the page, its words, and short names for what a reader looks at. */
async function reader(browser, l, options, env) {
  const view = await browse(browser, { locale: l.lang, colorScheme: l.lang === 'cs' ? 'dark' : 'light', viewport: DESK, timezoneId: 'Europe/Prague', ...options }, env);
  const { page } = view;
  const it = (name, value) => page.locator(value === undefined ? `[data-${name}]` : `[data-${name}="${value}"]`);
  const words = async () => JSON.parse(await page.locator('[data-page-data]').textContent()).words;
  return {
    ...view,
    prepare: env.prepare,
    token: LOCAL,
    hostile: [HOSTILE, SHOWN],
    straight: () => straight(page),
    until,
    it,
    act: (name) => it('act', name),
    /** Without a text any will do; a word the page does not have is no text. */
    said: (name, kind, ...texts) => {
      assert.ok(texts.every((text) => typeof text === 'string'), `no word to look for in ${name}, ${kind}`);
      const [text] = texts;
      return page.locator(`[data-said=${name}]${kind ? `[data-kind=${kind}]` : ''}:visible`, text ? { hasText: text } : {}).first().waitFor({ timeout: WAIT })
        .catch(async () => assert.fail(`${name} never says ${kind}: ${text}; it says ${await page.locator(`[data-said=${name}]`).allTextContents()}`));
    },
    words,
    async go(server, query = '', local = LOCAL) {
      await view.visitOwn('about:blank');
      await view.visitOwn(`${server.url}console?lang=${l.lang}${query}${local ? `#local=${local}` : ''}`);
      await page.locator('[data-said=link][data-kind=on]').waitFor({ timeout: WAIT });
      return words();
    },
    /** Ends the connection and makes a new one; the button says which of the two it does. */
    async redial() {
      const { connect, disconnect } = (await words()).connection;
      const press = async (label) => {
        assert.equal(await it('act', 'connect').textContent(), label);
        await it('act', 'connect').click();
      };
      await press(disconnect);
      await it('said', 'link').and(page.locator('[data-kind=off]')).waitFor({ timeout: WAIT });
      await press(connect);
      await it('said', 'link').and(page.locator('[data-kind=on]')).waitFor({ timeout: WAIT });
    },
    set: (name, value) => page.locator(`[data-view]:visible [data-field=${name}]:visible`).fill(value),
    warnings: () => page.locator('[data-untrusted]:visible').count(),
    /** In light and in dark; the page is left as it was. */
    async shot(name, full = true, again = () => {}) {
      if (!env.shots) return;
      const was = await page.evaluate(() => document.documentElement.classList.contains('dark'));
      for (const dark of [!was, was]) {
        await page.evaluate((on) => document.documentElement.classList.toggle('dark', on), dark);
        await again(); // a drawing takes its colours when it is made
        await page.screenshot({ path: join(env.shots, `console-${name}-${l.lang}-${dark ? 'dark' : 'light'}.png`), fullPage: full });
      }
    },
  };
}

const until = async (fits, what) => {
  for (const end = Date.now() + WAIT; Date.now() < end;) {
    if (await fits()) return;
    await new Promise((done) => { setTimeout(done, 50); });
  }
  throw new Error(`never: ${what}`);
};
const started = (scan) => scan.calls.filter((name) => name === TOOLS.start).length;
const rows = async (r) => Number(await r.page.locator('[data-table=records] table').getAttribute('aria-rowcount')) - 1;
const found = (r, n) => until(async () => await rows(r) === n, `${n} records`);
const ended = (r, text) => until(async () => (await r.it('end').textContent()).includes(text), `the end says ${text}`);

/** A scanner and a weapon that may start and stop its jobs, and has a second one that is not there. */
async function whole(allow = Object.values(TOOLS), modes = {}) {
  const scan = await scanner();
  const server = await weapon({ local: LOCAL, ...modes, config: (dir) => {
    writeFileSync(join(dir, 'engagement.toml'), grant(VALID));
    return `engagement = '${join(dir, 'engagement.toml')}'\n${library(dir, GROUPS)}${joined('masscan', scan.url, allow)}\n${joined('away', 'http://127.0.0.1:9/mcp', [])}`;
  } });
  return { scan, server, end() { try { server.end(); } finally { scan.close(); } } }; // one that stays open keeps the suite running for ever
}

/** From a missing token to the end of a scan that lost its server on the way. */
async function scans(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  // Without the token the page says how to get one, and with an old one that it is old.
  let w = await r.go(server, '', '');
  await said('token', 'missing', w.no_token.replaceAll('`', ''));
  assert.deepEqual(await page.locator('[data-said=token] code').allTextContents(), w.no_token.split('`').filter((_, i) => i % 2), 'what is typed or printed stands as code');
  await it('local').fill('of-an-earlier-start');
  await it('local').press('Tab');
  await said('token', 'stale', w.stale.replaceAll('`', ''));
  await it('local').fill(LOCAL);
  await it('local').press('Tab');
  await page.locator('[data-said=token][data-kind=good]').waitFor({ state: 'attached', timeout: WAIT });
  w = await r.go(server);
  assert.equal(new URL(page.url()).hash, '');
  await said('engagement', 'valid', w.engagements.valid);
  assert.equal(await it('engagement').locator('[data-fact=targets]').textContent(), '192.0.2.0/24');
  await said('jobs', 'done', w.jobs_none);
  // A time is the reader's own, with its zone; a field has the reader's word and the schema's name.
  assert.match(await it('engagement').locator('[data-fact=expires]').textContent(), /2999.*1:00:00.*(GMT|CET|SEČ)/);
  const label = await page.locator('[data-view=scan] label', { has: page.locator('text="targets"') }).textContent();
  assert.equal(label, `${w.labels.targets} * targets`);

  // What weapon or the scanner refuses is told, and there is nothing to start.
  await r.set('targets', '198.51.100.0/24');
  await act('plan').click();
  await said('answer', 'error', 'outside');
  // Told in the server's words, which are English on every page.
  assert.ok((await it('new').locator('[data-said=answer]').textContent()).startsWith(w.refused));
  assert.match(await it('new').locator('[data-said=answer] [lang=en]').textContent(), /^198\.51\.100\.0-/);
  assert.equal(await act('start').count(), 0);
  await r.set('targets', '');
  await act('plan').click();
  await said('answer', 'error', w.labels.targets);
  await r.set('targets', '192.0.2.0/28');
  scan.state.refusing = true;
  await act('plan').click();
  await said('answer', 'error', '--allow');
  scan.state.refusing = false;
  assert.equal(await act('start').count(), 0);

  // A plan can be started; an edit takes that away, also one made while the plan was asked for.
  await act('plan').click();
  await act('start').waitFor();
  assert.equal(await it('answer').locator('[data-fact=ranges]:visible').textContent(), '192.0.2.0/28');
  // The plan is whole: who scans, for how long, and what is left out by the engagement and by the form.
  // A list may be written with commas, as the page itself shows one.
  await r.set('exclude', '192.0.2.97, 192.0.2.99');
  await act('plan').click();
  await act('start').waitFor();
  for (const [name, text] of [['remote', 'masscan'], ['seconds', '60'], ['exclude', '192.0.2.250, 192.0.2.97, 192.0.2.99']]) assert.equal(await it('new').locator(`[data-fact=${name}]`).textContent(), text);
  // Half a number is not a missing one, and a field is called by one name.
  await r.set('rate', '');
  await page.locator('[data-view=scan] [data-field=rate]').pressSequentially('1e');
  await act('plan').click();
  await said('answer', 'error', w.not_number.replace('{name}', w.labels.rate));
  await r.set('rate', '');
  await act('plan').click();
  await until(async () => await page.locator('[data-new] [data-said=answer]').textContent() === `${w.failed}: ${w.missing.replace('{name}', w.labels.rate)}`, 'one name for the field');
  await r.set('rate', '100');
  await act('plan').click();
  await act('start').waitFor();
  await r.set('rate', '50');
  assert.equal(await act('start').count(), 0);
  await page.evaluate(() => {
    document.querySelector('[data-view=scan] [data-act=plan]').click();
    document.querySelector('[data-view=scan] [data-field=rate]').dispatchEvent(new Event('input', { bubbles: true }));
  });
  await said('answer', 'changed', w.changed);
  assert.equal(await act('start').count(), 0);
  assert.equal(started(scan), 0);

  // By the keyboard alone: plan, then start. Two presses start one scan.
  await page.locator('[data-view=scan] [data-field=offline]').focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await act('start').waitFor();
  await page.keyboard.press('Tab');
  assert.equal(await page.evaluate(() => document.activeElement.dataset.act), 'start');
  await page.evaluate(() => { const start = document.activeElement; start.click(); start.click(); });
  await it('started').waitFor();
  assert.equal(started(scan), 1);
  await said('follow', 'following');
  const [job] = scan.jobs;
  assert.equal(await it('jobs').locator('li').getAttribute('data-live'), 'true');
  assert.equal(await it('open').textContent(), w.one_at_a_time);
  assert.match(await it('jobs').locator('[data-fact=created]').textContent(), /GMT|CET|SEČ/);
  assert.equal(await r.warnings(), 0, 'numbers alone need no warning');

  // What a scanned host sends is text. The rest of the page tells how far it is.
  scan.tell(job, [progress(50), log(), open('192.0.2.1', 22), banner('192.0.2.1', 22, 'ssh', HOSTILE)]);
  await found(r, 2);
  await page.locator('[data-table=records] tr[data-at="1"]').click();
  assert.equal(await it('watch').locator('[data-detail] [data-fact=untrusted_text]').textContent(), SHOWN);
  assert.equal(await page.locator('[data-console] img, [data-console] b').count(), 0);
  assert.equal(await page.evaluate(() => window.hit), undefined);
  await straight(page);
  assert.equal(await it('progress').locator('[data-fact=percent]').textContent(), '50');
  assert.equal(await it('counts').textContent(), w.two_counts);
  assert.equal(await r.warnings(), 1, 'one warning beside the text of a stranger');
  await page.locator('[data-kind=log]').waitFor();
  await ended(r, w.states.running);
  await accessible(page, `${l.lang} /console, following`);
  await r.shot('desktop');

  // Twelve thousand records, and the server dies in the middle: nothing is lost, nothing twice.
  const many = Array.from({ length: 12000 }, (_, i) => open(`192.0.2.${i % 250}`, i));
  many[5001] = banner('192.0.2.1', 5001, 'http', SEARCHES.text);
  scan.tell(job, many.slice(0, 5000));
  await until(async () => await rows(r) > 500, 'the first pages');
  await server.restart();
  await said('follow', 'waiting', w.resumes);
  scan.tell(job, many.slice(5000));
  await found(r, 12002);
  assert.ok(await page.locator('[data-table=records] tr[data-at]').count() < 40, 'every record is drawn');
  const filter = it('watch').locator('[data-filter]');
  // The same rule as in every list of the site, over all that one line says.
  for (const one of [...SEARCHES.cases, { query: '5001 HTTP 192.0.2.1 coverage', found: true }]) {
    await filter.fill(one.query);
    await found(r, one.query ? Number(one.found) : 12002);
  }
  await filter.fill('');
  await found(r, 12002);
  const grid = page.locator('[data-table=records] table');
  await grid.focus();
  for (const [key, at] of [['End', 12001], ['ArrowUp', 12000], ['PageUp', 11993], ['Home', 0], ['ArrowDown', 1], ['PageDown', 8]]) {
    await page.keyboard.press(key);
    await until(async () => await grid.getAttribute('aria-activedescendant') === `records-${at}`, `${key} chooses line ${at}`);
  }
  await page.keyboard.press('x');
  await said('follow', 'following', '12');

  // Stop asks first. Accepted is not over: the job is told as running until it says that it ended.
  await act('stop').click();
  assert.equal(await it('ask').textContent(), w.stop_ask);
  // By the keyboard: the focus goes back to where the question came from, and after a yes to the job.
  await page.keyboard.press('Enter');
  assert.equal(await focused(page), 'stop');
  assert.ok(!scan.calls.includes(TOOLS.stop));
  await page.keyboard.press('Enter');
  await page.keyboard.press('Shift+Tab');
  assert.equal(await focused(page), 'stop-yes');
  await page.keyboard.press('Enter');
  await said('stop', 'done', w.stopping);
  assert.equal(await focused(page), 'h3');
  assert.ok(scan.calls.includes(TOOLS.stop));
  await ended(r, w.states.running);
  await said('follow', 'following');
  scan.end(job, 'cancelled', 'cancelled', true);
  await said('follow', 'over', w.over);
  await ended(r, w.ends.cancelled);
  await ended(r, w.end_partial);
  assert.equal(await page.locator('[data-said=stop]').textContent(), '', 'it is over: nothing runs until it says so');
  // The connection was made anew on the way; the list is of the same scanner and says the end.
  assert.equal(await it('jobs').locator('li').getAttribute('data-live'), 'false');
}

/** Jobs this page did not start, and every way to have found nothing. */
async function others(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  const w = await r.go(server);
  const line = (job) => it('job', job.view.id);
  const choose = async (job, how) => {
    await act('refresh').click();
    await line(job).locator(`[data-act=${how}]`).click();
  };
  // Another client's job has a label of its own; its first events are gone already.
  const other = scan.add({}, Array.from({ length: 20 }, (_, i) => open('192.0.2.9', i + 1)));
  other.view.plan.ports = HOSTILE;
  scan.forget(other, 10);
  await choose(other, 'follow');
  assert.equal(await line(other).locator('[data-fact=ports]').textContent(), SHOWN);
  assert.equal(await r.warnings(), 1, 'the list warns, the numbers of the job do not');
  assert.equal(await page.locator('[data-console] img').count(), 0);
  await found(r, 12);
  await act('unfollow').click();
  await said('follow', 'left', w.left);
  await choose(other, 'follow');
  scan.end(other);
  await said('follow', 'over');
  await found(r, 20);
  await ended(r, w.end_missed.split('{')[0]);

  // The scanner's list lags behind. It tells of the followed job what the job tells, and offers no
  // second way to follow it.
  const lags = scan.add({}, [open('192.0.2.9', 1), open('192.0.2.9', 2)]);
  lags.listed = { records: 0, state: 'queued' };
  const count = () => line(lags).locator('[data-fact=records]').textContent();
  await act('refresh').click();
  await line(lags).waitFor();
  assert.equal(await count(), '0');
  await line(lags).locator('[data-act=follow]').click();
  await until(async () => await count() === '2', 'the list has the records of the table');
  assert.ok((await line(lags).textContent()).includes(w.states.running));
  assert.equal(await line(lags).locator('[data-followed]').textContent(), w.followed);
  assert.equal(await line(lags).locator('button').count(), 0);
  scan.tell(lags, [open('192.0.2.9', 3)]);
  await until(async () => await count() === '3', 'the list follows the job');
  await act('unfollow').click();
  assert.equal(await line(lags).locator('[data-act=follow]').textContent(), w.follow);
  scan.end(lags);
  lags.listed = {};

  // A job that is over is read from its records, page by page, and its link leads to it again.
  scan.state.page = 7;
  await choose(other, 'show');
  await ended(r, w.ends.succeeded);
  await found(r, 20);
  assert.equal(new URL(page.url()).searchParams.get('job'), other.view.id);
  await r.go(server, `&remote=masscan&job=${other.view.id}`);
  await found(r, 20);
  // Two at once: the last choice stands.
  const none = scan.add();
  scan.end(none);
  await act('refresh').click();
  await line(none).waitFor();
  await page.evaluate((ids) => ids.forEach((id) => document.querySelector(`[data-job="${id}"] [data-act=show]`).click()), [other, none].map((job) => job.view.id));
  await ended(r, w.end_nothing);
  await found(r, 0);

  for (const [state, partial, input, text] of [['succeeded', false, { offline: true }, w.end_offline], ['failed', true, {}, w.ends.failed],
    ['interrupted', true, {}, w.ends.interrupted], ['dissolved', false, {}, 'dissolved']]) {
    const job = scan.add(input);
    scan.end(job, state, null, partial);
    await choose(job, 'show');
    await ended(r, text);
  }
  // Offline probes are made and not sent. The focus on a button that goes when a job ends is not lost.
  const dry = scan.add({ offline: true }, [progress(50)]);
  await choose(dry, 'follow');
  await it('progress').locator('[data-fact=made]').waitFor();
  assert.equal(await it('progress').locator('[data-fact=sent]').count(), 0);
  await ended(r, w.states.running);
  await act('unfollow').focus();
  await page.keyboard.press('Enter');
  await said('follow', 'left', w.left);
  // What stood there is told as the last word, and nothing looks as if it went on.
  assert.equal(await it('end').textContent(), w.last_known.replace('{state}', w.states.running));
  assert.equal(await page.locator('progress').isVisible(), false);
  assert.equal(await focused(page), 'h3');
  await choose(dry, 'follow');
  await act('stop').focus();
  scan.end(dry);
  await ended(r, w.end_offline);
  assert.equal(await focused(page), 'h3');
  // One that is followed and that nobody lists any more.
  const gone = scan.add();
  await choose(gone, 'follow');
  await said('follow', 'following');
  const [first] = scan.jobs.splice(0, 1);
  await said('follow', 'error', 'no job');
  scan.jobs.unshift(first);
  await said('follow', 'following');
  scan.end(gone);
  await said('follow', 'over');
  await r.go(server, '&remote=masscan&job=20260101000000-000000000000');
  await said('follow', 'error', 'no job');
  // A link to one that runs follows it.
  const runs = scan.add({}, [open('192.0.2.8', 80)]);
  await r.go(server, `&remote=masscan&job=${runs.view.id}`);
  await found(r, 1);
  // Choosing another job leaves the first.
  await line(none).locator('[data-act=show]').click();
  await ended(r, w.end_nothing);

  // The scanner that is not there says so, and what the operator closed is told in words.
  await it('remote').selectOption('away');
  await said('jobs', 'error', 'away');
  await r.set('targets', '192.0.2.0/28');
  await act('plan').click();
  await said('answer', 'error');
  await it('remote').selectOption('masscan');
  await said('jobs', 'done');

  // An expired engagement, and one that cannot be read.
  for (const [text, state] of [[grant('2001-01-01T00:00:00Z'), 'expired'], ['x', 'invalid']]) {
    writeFileSync(join(server.dir, 'engagement.toml'), text);
    await r.go(server);
    await said('engagement', state, w.engagements[state]);
    assert.match(await page.locator('[data-said=engagement]').getAttribute('class'), /danger/, 'it does not look like a valid one');
    if (state === 'invalid') continue;
    await act('plan').click();
    await said('answer', 'error', 'the engagement has expired');
  }
  await r.redial();
  await said('link', 'on');
}

/** A scanner whose tools the operator did not allow, no scanner at all, and a server that keeps quiet. */
async function closed(r, l) {
  const { page, it, act, said } = r;
  const { scan, server, end } = await whole([]);
  try {
    const w = await r.go(server);
    await act('plan').click();
    await it('closed').first().waitFor();
    assert.equal(await act('start').count(), 0);
    assert.match(await it('answer').locator('[data-why]').textContent(), /masscan_scan_start/);
    const job = scan.add();
    await act('refresh').click();
    await act('follow').click();
    assert.match(await it('stopping').locator('[data-why]').textContent(), /masscan_jobs_cancel/);
    assert.equal(await act('stop').count(), 0);
    scan.end(job);
    await said('follow', 'over', w.over);
  } finally { end(); }
  for (const [introspect, word] of [[true, 'no_scanner'], [false, 'no_look']]) {
    const bare = await weapon({ local: LOCAL, introspect });
    try {
      const w = await r.go(bare);
      assert.equal(await page.locator('[data-none]:visible').textContent(), w[word]);
    } finally { bare.end(); }
  }
  const lone = await weapon({ local: LOCAL, config: () => joined('away', 'http://127.0.0.1:9/mcp', []) });
  try {
    const w = await r.go(lone);
    await said('engagement', 'none', w.engagements.none);
  } finally { lone.end(); }
}

/** What a mode that is off refuses is not offered, and all the rest works. */
async function modes(r, l) {
  const { page, it, act } = r;
  const asked = [];
  page.on('request', (one) => { if (one.method() === 'POST') asked.push(new URL(one.url()).pathname.slice(1)); });
  const blind = await whole(undefined, { introspect: false });
  try {
    const w = await r.go(blind.server, '&view=operations');
    const entry = (name) => it('entry', name);
    for (const name of ['tools', 'call', 'scan', 'jobs', 'records', 'stop', 'events', 'compare', 'engagement']) {
      await entry(name).locator('summary').first().click();
      assert.equal(await entry(name).locator('[data-shut]').textContent(), w.mode_off.replace('{mode}', 'introspect'));
      assert.equal(await entry(name).locator('form').count(), 0);
    }
    await entry('library').locator('summary').first().click();
    await entry('library').locator('form').waitFor(); // what shows no neighbour is offered
    assert.deepEqual(asked, [], 'nothing is asked that would be refused');
  } finally { blind.end(); }
  const open = await whole();
  try {
    // What the engagement leaves out comes with the plan.
    await r.go(open.server, '&view=operations');
    const entry = (name) => it('entry', name);
    await entry('scan').locator('summary').first().click();
    await entry('scan').locator('[data-field=remote]').fill('masscan');
    await entry('scan').locator('[data-field=targets]').fill('192.0.2.0/28');
    await entry('scan').locator('[data-field=ports]').fill('80');
    await entry('scan').locator('[data-field=rate]').fill('100');
    await entry('scan').locator('[data-field=seconds]').fill('60');
    await entry('scan').locator('[data-field=exclude]').fill('192.0.2.99');
    await entry('scan').locator('[data-act=plan]').click();
    await act('start').waitFor();
    for (const [name, text] of [['remote', 'masscan'], ['seconds', '60'], ['exclude', '192.0.2.250, 192.0.2.99']]) assert.equal(await entry('scan').locator(`[data-fact=${name}]`).textContent(), text);
  } finally { open.end(); }
  const still = await whole(undefined, { orchestrate: false });
  try {
    const w = await r.go(still.server);
    assert.equal(await it('new').locator('[data-shut]').textContent(), w.mode_off.replace('{mode}', 'orchestrate'));
    assert.equal(await act('plan').count(), 0);
  } finally { still.end(); }
}

/** An answer that comes when `release` is called, the server's or this one; `asked` waits until it is asked for. */
async function delay(page, name, fits = () => true, answer = null) {
  let release;
  let heard;
  const free = new Promise((done) => { release = done; });
  const asked = new Promise((done) => { heard = done; });
  let once = false;
  await page.route(`**/${name}`, async (route) => {
    if (once || !fits(route.request().postDataJSON())) return route.fallback();
    once = true;
    const told = answer || { response: await route.fetch() };
    heard();
    await free;
    return route.fulfill(told);
  });
  return { asked, release };
}
const focused = (page) => page.evaluate(() => {
  const el = document.activeElement;
  return el.dataset.act || el.dataset.field || el.tagName.toLowerCase();
});

/** The reader chooses another scanner, or other jobs, while an answer is under way. */
async function switched(r, l) {
  const { page, it, act, said } = r;
  const [one, two] = [await scanner(), await scanner()];
  // Every stand-in numbers its jobs from one, and no two of this test shall have one id.
  const add = (...what) => {
    const job = two.add(...what);
    job.view.id = job.view.id.replace('-0', '-2');
    return job;
  };
  const server = await weapon({ local: LOCAL, config: (dir) => {
    writeFileSync(join(dir, 'engagement.toml'), grant(VALID));
    const all = [['masscan', one.url], ['second', two.url], ['away', 'http://127.0.0.1:9/mcp']];
    return `engagement = '${join(dir, 'engagement.toml')}'\n${all.map(([name, url]) => joined(name, url, Object.values(TOOLS))).join('\n')}`;
  } });
  /** As if the choice were made at the worst moment, whatever the page allows then. */
  const turn = (name) => it('remote').evaluate((el, value) => {
    el.value = value;
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }, name);
  const refusal = { status: 400, json: { error: 'too late' } };
  try {
    const w = await r.go(server);
    await said('jobs', 'done');
    // A scan that starts on one scanner is followed and stopped there.
    await act('plan').click();
    assert.equal(await it('answer').locator('[data-fact=remote]').textContent(), 'masscan');
    const start = await delay(page, 'scan', (input) => !input.plan);
    await act('start').click();
    await start.asked;
    assert.ok(await it('remote').isDisabled(), 'the form stays while its scan starts');
    await turn('second');
    start.release();
    await said('follow', 'following');
    await until(() => it('remote').isEnabled(), 'another scanner can be chosen');
    assert.deepEqual([started(one), started(two)], [1, 0]);
    const [job] = one.jobs;
    const title = await it('watch').locator('h3').first().textContent();
    assert.equal(title, w.job.replace('{job}', job.view.id).replace('{scanner}', 'masscan'));
    const address = new URL(page.url()).searchParams;
    assert.deepEqual([address.get('remote'), address.get('job')], ['masscan', job.view.id]);
    one.tell(job, [open('192.0.2.1', 22)]);
    await found(r, 1);
    await act('stop').click();
    const stop = await delay(page, 'stop');
    await act('stop-yes').click();
    await stop.asked;
    assert.ok(one.calls.includes(TOOLS.stop) && !two.calls.includes(TOOLS.stop));

    // The answer about one job says nothing beside another.
    const other = add({}, [open('192.0.2.2', 80)]);
    await act('refresh').click();
    await it('job', other.view.id).locator('[data-act=follow]').click();
    stop.release();
    await found(r, 1);
    await page.waitForTimeout(300);
    assert.equal(await page.locator('[data-said=stop]').textContent(), '');
    one.end(job, 'cancelled', 'cancelled', true);

    // A followed job ends under its own scanner, also when another one is chosen.
    await turn('masscan');
    await it('job', job.view.id).waitFor();
    // Its scanner does not even have to say what it ran: the end came over the socket.
    const unread = await delay(page, 'jobs', (input) => input.remote === 'second', refusal);
    two.end(other);
    await unread.asked;
    unread.release();
    await said('follow', 'over', w.over);
    await ended(r, w.end_found.replace('{n}', 1));
    assert.equal(await it('jobs').locator('li').getAttribute('data-job'), job.view.id);

    // Where it does say, that is told: this one sent nothing.
    const dry = add({ offline: true });
    await turn('second');
    await it('job', dry.view.id).locator('[data-act=follow]').click();
    await said('follow', 'following');
    await turn('masscan');
    await it('job', job.view.id).waitFor();
    two.end(dry);
    await ended(r, w.end_offline);

    // A reader who went on while the list was read is not taken back to the button.
    const slow = await delay(page, 'jobs', (input) => input.remote === 'masscan');
    await act('refresh').click();
    await slow.asked;
    await it('remote').focus();
    slow.release();
    await page.locator('[data-act=refresh]:enabled').waitFor();
    assert.equal(await focused(page), 'select');

    // The jobs of the scanner before are gone at once, and an answer that is late does not return.
    const list = await delay(page, 'jobs', (input) => input.remote === 'masscan');
    await act('refresh').click();
    await list.asked;
    await turn('second');
    assert.equal(await it('job', job.view.id).count(), 0);
    await it('job', other.view.id).waitFor();
    list.release();
    await page.waitForTimeout(300);
    assert.equal(await it('job', job.view.id).count(), 0);
    assert.equal(await it('job', other.view.id).count(), 1);
    await it('remote').selectOption('away');
    await said('jobs', 'error', 'away');
    assert.equal(await it('jobs').locator('li').count(), 0);
    assert.equal(await it('before').locator('option').count(), 1);
    // Records that cannot be read any more are no word about the job chosen since.
    await it('remote').selectOption('second');
    const last = add();
    two.end(last);
    await act('refresh').click();
    await it('job', last.view.id).waitFor();
    const read = await delay(page, 'records', undefined, refusal);
    await it('job', other.view.id).locator('[data-act=show]').click();
    await read.asked;
    await it('job', last.view.id).locator('[data-act=show]').click();
    await ended(r, w.end_nothing);
    read.release();
    await page.waitForTimeout(300);
    await said('follow', 'over');

    // The list is drawn anew when a job ends; the keyboard stays where it was.
    const runs = add();
    await act('refresh').click();
    await it('job', runs.view.id).locator('[data-act=follow]').focus();
    await page.keyboard.press('Enter');
    await said('follow', 'following');
    two.end(runs);
    await said('follow', 'over');
    assert.equal(await page.evaluate(() => document.activeElement.closest('[data-job]')?.dataset.job), runs.view.id);
    const again = add();
    await act('refresh').click();
    await it('job', again.view.id).locator('[data-act=follow]').click();
    await act('stop').click();
    const kept = await delay(page, 'stop', undefined, refusal);
    await act('stop-yes').click();
    await kept.asked;
    await it('job', last.view.id).locator('[data-act=show]').click();
    kept.release();
    await page.waitForTimeout(300);
    assert.equal(await page.locator('[data-said=stop]').textContent(), '');
    two.jobs.shift();
    await it('job', runs.view.id).locator('button').focus();
    two.jobs.shift();
    await page.evaluate(() => document.querySelector('[data-act=refresh]').click());
    await it('job', runs.view.id).waitFor({ state: 'detached' });
    assert.equal(await focused(page), 'refresh');

    // A comparison names its jobs, and goes when others are chosen.
    await it('tab', 'compare').click();
    const pick = async (name, job) => it(name).selectOption(job.view.id);
    await pick('before', last);
    await pick('after', other);
    await act('compare').click();
    await it('pair').waitFor();
    for (const text of [last.view.id, other.view.id, 'second']) assert.ok((await it('pair').textContent()).includes(text), text);
    await pick('after', last);
    assert.equal(await it('compared').textContent(), '');
    assert.equal(await page.locator('[data-said=compare]').textContent(), '');
    for (const answer of [null, refusal]) {
      await pick('after', other);
      const late = await delay(page, 'compare', undefined, answer);
      await act('compare').click();
      await late.asked;
      await pick('after', last);
      late.release();
      await until(() => act('compare').isEnabled(), 'the answer is here');
      assert.equal(await it('compared').textContent(), '');
      assert.equal(await page.locator('[data-said=compare]').textContent(), '');
    }

    // What changes something is asked for twice, under its own name. Two presses of Enter change nothing.
    await it('tab', 'operations').click();
    const form = it('entry', 'stop').locator('form');
    const mine = add();
    await it('entry', 'stop').locator('summary').first().click();
    const calls = two.calls.filter((name) => name === TOOLS.stop).length;
    const stops = () => two.calls.filter((name) => name === TOOLS.stop).length - calls;
    await form.locator('[data-field=remote]').fill('second');
    await form.locator('[data-field=job]').fill(mine.view.id);
    assert.equal(await form.locator('[data-act=send]').textContent(), w.acts.stop);
    await page.keyboard.press('Enter');
    await form.locator('[data-sure]').waitFor();
    assert.equal(await focused(page), 'unsure');
    await page.keyboard.press('Enter');
    assert.equal(await focused(page), 'send');
    assert.equal(await form.locator('[data-act=sure]').count(), 0);
    await page.keyboard.press('Enter');
    await form.locator('[data-sure]').waitFor();
    await form.locator('[data-field=job]').pressSequentially('x');
    assert.equal(await form.locator('[data-act=sure]').count(), 0, 'an edit takes the question away');
    await form.locator('[data-field=job]').fill(mine.view.id);
    await page.keyboard.press('Enter');
    assert.equal(stops(), 0);
    await accessible(page, `${l.lang} /console, asked twice`);
    await r.shot('sure', false);
    await page.keyboard.press('Shift+Tab');
    assert.equal(await focused(page), 'sure');
    await page.keyboard.press('Enter');
    await form.locator('pre', { hasText: mine.view.id }).waitFor();
    assert.equal(await focused(page), 'send');
    assert.equal(stops(), 1);
    // So is a tool of a joined server that changes something and is permitted.
    await it('entry', 'tools').locator('summary').first().click();
    await it('entry', 'tools').locator('[data-act=send]').first().click();
    const tool = it('entry', TOOLS.stop);
    await tool.locator('summary').click();
    assert.equal(await tool.locator('[data-act=send]').textContent(), w.run.replace('{name}', TOOLS.stop));
    await tool.locator('input').first().fill(mine.view.id);
    await tool.locator('[data-act=send]').click();
    await tool.locator('[data-act=unsure]').click();
  } finally {
    server.end();
    [one, two].forEach((scan) => scan.close());
  }
}

/** A text of the page with its values, numbers as the reader writes them. */
const filled = (text, values, l) => text.replace(/\{(\w+)\}/g, (_, key) => (typeof values[key] === 'number' ? values[key].toLocaleString(l.lang) : values[key]));

/** A graph of the console is moved by the same controls as one of the site (site/static/assets/parts.js). */
async function moves({ page, it, act }, w) {
  const { zoom_out: out, zoom_in: near, fit, flip, maximize, restore } = w.graph;
  const controls = page.locator('figure:has([data-graph]) button:visible');
  const box = () => it('graph').evaluate((el) => [el.clientWidth, el.clientHeight, el._dir, el._full]);
  for (const viewport of [DESK, PHONE.viewport]) {
    await page.setViewportSize(viewport);
    await until(async () => (await box())[0] < viewport.width && await act('fit').isEnabled(), 'drawn for this width');
    const names = await controls.evaluateAll((all) => all.map((one) => one.getAttribute('aria-label') || one.textContent));
    assert.deepEqual(names, [out, near, fit, flip, maximize], `the controls at ${viewport.width}`);
    const small = await controls.evaluateAll((all) => all.map((one) => one.getBoundingClientRect()).filter((one) => one.height < 44 || one.width < 44).length);
    assert.equal(small, 0, 'a control too small for a finger');
    for (const name of ['in', 'out', 'fit']) await act(name).click();
    const [, , was] = await box();
    await controls.nth(3).click();
    await until(async () => (await box())[2] !== was, 'the layout is flipped');
    await controls.nth(4).click();
    await until(async () => (await box())[3], 'it fills the screen');
    const frame = await page.locator('figure:has([data-graph])').boundingBox();
    assert.deepEqual([frame.x, frame.y, frame.width, frame.height], [0, 0, viewport.width, viewport.height]);
    assert.equal(await controls.nth(4).textContent(), restore);
    await page.keyboard.press('Escape');
    await until(async () => !(await box())[3], 'the page is back');
    assert.ok(await overflow(page) <= 0, 'the graph scrolls the page sideways');
  }
  await page.setViewportSize(DESK);
}

/** A drawing whose library does not come says so beside its table, and is drawn when it is asked for again. */
async function undrawn(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  const w = await r.go(server);
  const before = scan.add({}, [open('192.0.2.1', 443)]);
  scan.end(before);
  const after = scan.add({}, alike('one certificate'));
  scan.end(after);
  await act('refresh').click();
  await it('job', after.view.id).waitFor();
  await it('tab', 'compare').click();
  await it('before').selectOption(before.view.id);
  await it('after').selectOption(after.view.id);
  const missing = page.locator('figure [data-missing]');
  const again = missing.locator('[data-again]');
  // It is brought when the reader comes near.
  const near = async () => {
    await act('compare').click();
    await said('compare', 'done');
    await page.locator('figure').scrollIntoViewIfNeeded();
  };
  const drawn = () => page.waitForFunction(() => document.querySelector('[data-graph]')?._cy?.nodes().length === 6, null, { timeout: WAIT });
  for (const [file, viewport] of [['elk.js', DESK], ['graph.js', PHONE.viewport]]) {
    await page.setViewportSize(viewport);
    let asked = 0;
    let broken = true;
    await page.route(`**/editor/${file}`, (route) => {
      asked += 1;
      return broken ? route.abort() : route.fallback();
    });
    await near();
    await missing.waitFor({ timeout: WAIT });
    assert.equal(await missing.locator('[role=status]').textContent(), `${w.graph.missing} ${w.graph_instead}`);
    assert.ok(await it('graph').isHidden(), 'a blank box beside the answer');
    assert.equal(await it('groups').locator('tbody tr').count(), 2);
    assert.ok(await overflow(page) <= 0);
    await accessible(page, `${l.lang} /console without its drawing`);
    await r.shot(`undrawn-${viewport.width}`);
    // Tried again in vain it says the same; then it is drawn, and the keyboard stands on the drawing.
    await again.focus();
    await page.keyboard.press('Enter');
    await until(async () => asked === 2 && await missing.locator('[role=status]').textContent() === `${w.graph.missing} ${w.graph_instead}`, 'a second try');
    // Another comparison asks again as well, without a reload.
    await near();
    await until(async () => asked === 3 && await missing.isVisible(), 'a third try');
    broken = false;
    await again.focus();
    await page.keyboard.press('Enter');
    await drawn();
    await missing.waitFor({ state: 'hidden', timeout: WAIT });
    assert.ok(await it('graph').evaluate((el) => el === document.activeElement), 'the keyboard lost its place');
    await said('compare', 'done');
    await page.unroute(`**/editor/${file}`);
    // The next width begins as a new page, with nothing brought yet.
    await r.go(server, `&view=compare&remote=masscan&before=${before.view.id}&after=${after.view.id}`);
    await until(async () => await it('after').inputValue() === after.view.id, 'both jobs are chosen');
  }
}

/** A job in the address waits for the token: without one, or with an old one, it is opened once a good one is typed. */
async function asked(r, l, { scan, server }) {
  const { page, it, said } = r;
  const job = scan.add({}, [open('192.0.2.9', 80), open('192.0.2.9', 81)]);
  const type = async (text) => {
    await it('local').fill(text);
    await it('local').press('Tab');
  };
  const w = await r.go(server, `&remote=masscan&job=${job.view.id}`, '');
  await said('token', 'missing');
  await type('of-an-earlier-start');
  await said('token', 'stale');
  assert.equal(await it('job', job.view.id).count(), 0);
  await type(LOCAL);
  await said('follow', 'following');
  await found(r, 2);
  assert.ok((await it('watch').textContent()).includes(job.view.id));
  // Typed once more it is not opened a second time, and the keyboard keeps its place in a list that is
  // read anew: the followed job has no button, so it stands on the line that says it is followed.
  await it('job', job.view.id).locator('[data-followed]').focus();
  const other = scan.add({}, []);
  await it('local').dispatchEvent('change');
  await it('job', other.view.id).waitFor();
  assert.equal(await page.evaluate(() => document.activeElement.closest('[data-job]')?.dataset.job), job.view.id, 'the keyboard lost its place');
  assert.equal(await it('job', job.view.id).locator('[data-followed]').textContent(), w.followed);
  assert.equal(await rows(r), 2);
}

/** Without JavaScript both pages say what is missing and what does the same in a terminal. */
async function scriptless(r, l, { server }) {
  for (const viewport of [DESK, PHONE.viewport]) {
    const context = await r.context.browser().newContext({ viewport, locale: l.lang, javaScriptEnabled: false });
    await r.prepare?.(context, []);
    const page = await context.newPage();
    for (const [name, command] of [['console', 'weapon jobs'], ['editor', 'weapon rhai count.rhai']]) {
      await page.goto(`${server.url}${name}?lang=${l.lang}`);
      const words = JSON.parse(await page.locator('[data-page-data]').textContent()).words;
      const told = page.locator('[data-no-script]');
      assert.ok(await told.isVisible(), `${name} says nothing`);
      assert.equal(await told.textContent(), words.no_script.replaceAll('`', ''));
      assert.equal(await told.locator('code').first().textContent(), command);
      assert.equal(await page.locator('button:visible').count(), 0, 'a button that does nothing');
      assert.ok(await overflow(page) <= 0);
    }
    await context.close();
  }
  await r.visitOwn(`${server.url}console?lang=${l.lang}`);
  assert.ok(await r.page.locator('[data-no-script]').isHidden(), 'it is said to a reader who has scripts');
}

/** The console and the editor carry the head of the site: the mark that leads home, and light or dark. */
async function heads(r, l, { server }) {
  const { page, it } = r;
  const mark = page.locator('header a:has(img)');
  const seen = [];
  for (const viewport of [DESK, PHONE.viewport]) {
    await page.setViewportSize(viewport);
    for (const name of ['console', 'editor']) {
      await r.visitOwn(`${server.url}${name}?lang=${l.lang}`);
      const dark = () => page.evaluate(() => document.documentElement.classList.contains('dark'));
      const was = await dark();
      if (seen.length) assert.equal(was, seen.at(-1).dark, `${name} forgot what the reader chose`);
      await it('theme-toggle').click();
      assert.equal(await dark(), !was, `${name}: the switch does nothing`);
      assert.equal(new URL(await mark.getAttribute('href'), page.url()).pathname, '/console');
      assert.ok(await mark.locator('img').evaluate((img) => img.complete && img.naturalWidth > 0), 'the mark has no picture');
      for (const part of [mark, it('theme-toggle')]) assert.ok((await part.boundingBox()).height >= 44);
      assert.ok(await overflow(page) <= 0, `${name} scrolls sideways`);
      const links = await page.locator('header nav a').allTextContents();
      assert.ok(links.length === 2 && links.includes((await r.words()).link), links.join());
      seen.push({ dark: !was, head: [await mark.evaluate((el) => el.outerHTML), await it('theme-toggle').evaluate((el) => el.outerHTML)] });
    }
  }
  assert.equal(new Set(seen.map((one) => String(one.head))).size, 1, 'two pages, two heads');
  // Both pages connect in the same place, before anything else, with the same words.
  const boxes = [];
  for (const name of ['console', 'editor']) {
    await r.visitOwn(`${server.url}${name}?lang=${l.lang}`);
    await it('said', 'link').and(page.locator('[data-kind=on]')).waitFor({ timeout: WAIT });
    assert.ok(await page.locator('[data-link]').evaluate((el) => [...document.querySelectorAll('main :is(button, input, select, textarea)')].every((one) => el.contains(one)
      || el.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING)), `${name}: something stands above the connection`);
    assert.equal(await it('address').count(), 0, 'the page speaks to no other server, so it asks for no address');
    const told = [await it('said', 'link').textContent()];
    await r.redial();
    boxes.push([...told, await it('local').evaluate((el) => el.closest('label').textContent)]);
  }
  assert.deepEqual(boxes[0], boxes[1]);
}

/** What a reader typed stays: another scanner, the other language and a reload take only the plan. */
async function typed(r, l, { server }) {
  const { page, it, act, said } = r;
  const NEW = { targets: '192.0.2.4/30\n192.0.2.9', exclude: '192.0.2.5', ports: '22,443', rate: '77', seconds: '33' };
  let change = () => {};
  await page.routeWebSocket(/\/live$/, (ws) => {
    const to = ws.connectToServer();
    ws.onMessage((text) => to.send(text));
    to.onMessage((text) => {
      const frame = JSON.parse(text);
      if (frame.type === 'hello') change(frame.operations.find((one) => one.name === 'scan').input.properties.action.properties);
      ws.send(JSON.stringify(frame));
    });
  });
  const field = (name) => it('new').locator(`[data-field=${name}]`);
  const holds = async (what, but = []) => {
    for (const [name, value] of Object.entries(NEW)) if (!but.includes(name)) assert.equal(await field(name).inputValue(), value, `${what}: ${name}`);
    if (!but.includes('offline')) assert.ok(await field('offline').isChecked(), `${what}: it would send`);
    assert.equal(await act('start').count(), 0, `${what}: a plan of other values starts`);
  };
  await r.go(server);
  await said('jobs', 'done');
  for (const [name, value] of Object.entries(NEW)) await field(name).fill(value);
  await field('offline').check();
  await act('plan').click();
  await act('start').waitFor();
  await it('remote').selectOption('away');
  await holds('another scanner');
  assert.equal(await it('left').count(), 0);
  await it('remote').selectOption('masscan');
  await said('jobs', 'done');
  await act('plan').click();
  await act('start').waitFor();
  const at = page.locator('[data-kind=on][data-said=link]');
  await r.leave();
  await page.locator('[data-lang]').click();
  await at.waitFor({ timeout: WAIT });
  assert.equal(await page.getAttribute('html', 'lang'), l.other);
  await holds('the other language');
  await r.visitOwn(page.url());
  await at.waitFor({ timeout: WAIT });
  await holds('a reload');
  // A form that has no such field, or not for such a value, says what it leaves out, and by name.
  change = (all) => {
    delete all.offline;
    all.seconds = { enum: ['1', '2'] };
    all.exclude = { type: 'boolean' };
  };
  await r.visitOwn(page.url());
  await at.waitFor({ timeout: WAIT });
  await holds('a form of another shape', ['offline', 'seconds', 'exclude']);
  const w = await r.words();
  assert.equal(await it('left').textContent(), w.not_taken.replace('{values}', `action.exclude: 192.0.2.5; action.seconds: 33; action.offline: ${w.yes}`));
  assert.equal(await field('exclude').isChecked(), false);
  // It is not forgotten: the form that takes it has it again.
  change = () => {};
  await r.visitOwn(page.url());
  await at.waitFor({ timeout: WAIT });
  await holds('the first form again');
  // What is changed back is no longer kept, and every other form keeps its own.
  await field('offline').uncheck();
  await it('tab', 'operations').click();
  await it('entry', 'compare').locator('summary').first().click();
  await it('entry', 'compare').locator('[data-field=before]').fill('mine');
  await r.visitOwn(page.url());
  await at.waitFor({ timeout: WAIT });
  await it('entry', 'compare').locator('summary').first().click();
  assert.equal(await it('entry', 'compare').locator('[data-field=before]').inputValue(), 'mine');
  await it('tab', 'scan').click();
  assert.equal(await field('offline').isChecked(), false);
  assert.equal(await field('rate').inputValue(), NEW.rate);
}

/** A script nobody saved stays in its tab, and is replaced only when the reader says so. */
async function written(r, l, { server }) {
  const { page, it, act } = r;
  const root = '[data-rhai-editor]';
  const ready = () => page.waitForFunction((at) => document.querySelector(at)?.editor, root, { timeout: WAIT });
  const script = () => page.evaluate((at) => document.querySelector(at).editor.state.doc.toString(), root);
  const MINE = 'let mine = 6 * 7;\nmine';
  const same = async (what) => {
    await ready();
    assert.equal(await script(), MINE, `${what}: the script is lost`);
    assert.equal(await it('name').inputValue(), 'mine.rhai', `${what}: its name is lost`);
  };
  await r.visitOwn(`${server.url}editor?lang=${l.lang}`);
  await ready();
  await page.evaluate(([at, insert]) => {
    const { editor } = document.querySelector(at);
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert } });
  }, [root, MINE]);
  await it('name').fill('mine.rhai');
  await r.leave();
  await page.locator('[data-lang]').click();
  await page.waitForURL(new RegExp(`lang=${l.other}`));
  await same('the other language');
  await r.leave();
  await page.locator('header nav a[href^="/console"]').click();
  await page.waitForURL(/console/);
  await r.leave();
  await page.locator('header nav a[href^="/editor"]').click();
  await page.waitForURL(/editor/);
  await same('the console and back');
  await r.visitOwn(page.url());
  await same('a reload');
  assert.ok(await it('question').isHidden());
  // It is still unsaved: the list asks, and so does an address with an example, once.
  await it('pick').selectOption('example:count.rhai');
  await it('question').waitFor();
  await act('keep').click();
  const link = `${server.url}editor?lang=${l.lang}&example=count.rhai`;
  await r.visitOwn(link);
  await same('an address with an example');
  await it('question').waitFor();
  assert.match(await it('question').textContent(), /count\.rhai/);
  await act('keep').click();
  await it('name').fill('mine.rhai'); // the reader goes on
  await r.visitOwn(link);
  await same('the same address again');
  assert.ok(await it('question').isHidden(), 'it asks again after a reload');
}

/** Two jobs beside each other: what changed, and who answered alike. */
async function compares(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  const before = scan.add({}, [open('192.0.2.1', 443), open('192.0.2.9', 80)]);
  const after = scan.add({}, alike(HOSTILE));
  const empty = scan.add();
  [before, after, empty].forEach((job) => scan.end(job));
  scan.state.page = Infinity;
  const w = await r.go(server, `&view=compare&before=${before.view.id}`);
  const choose = async (name, job) => {
    await it(name).locator(`option[value="${job.view.id}"]`).waitFor({ state: 'attached' });
    await it(name).selectOption(job.view.id);
  };
  await until(async () => await it('before').inputValue() === before.view.id, 'the linked job is chosen');
  await act('compare').click();
  await said('compare', 'error', w.choose_both);
  await choose('after', before);
  await act('compare').click();
  await said('compare', 'error', 'same job');
  // Which job it is: when it ran and how it ended come first, and they fit beside the arrow of the list.
  // A job of another year says which, in place of the seconds. The clock is set, or this would hold in the year of the record only.
  for (const [now, rest] of [['2026-12-31T12:00:00Z', { second: '2-digit' }], ['2027-01-02T12:00:00Z', { year: 'numeric' }]]) for (const viewport of [DESK, PHONE.viewport]) {
    await page.clock.setSystemTime(now);
    await r.go(server, `&view=compare&before=${before.view.id}`);
    await choose('after', before);
    await page.setViewportSize(viewport);
    const list = await it('after').evaluate((el) => {
      const { paddingLeft, paddingRight, font } = getComputedStyle(el);
      const pen = Object.assign(document.createElement('canvas').getContext('2d'), { font });
      const text = el.selectedOptions[0].textContent;
      return { text, arrow: parseFloat(paddingRight), room: el.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight), takes: pen.measureText(text.split(' · ').slice(0, 2).join(' · ')).width };
    });
    const time = new Date(before.view.created).toLocaleString(l.lang, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', timeZone: 'Europe/Prague', ...rest });
    assert.ok(list.text.startsWith(`${time} · ${w.states.succeeded} · 192.0.2.`) && list.text.endsWith(before.view.id), list.text);
    assert.ok(list.arrow >= 36 && list.takes <= list.room, `at ${viewport.width}: ${JSON.stringify(list)}`);
  }
  await page.setViewportSize(DESK);
  await choose('after', after);
  const drawn = async () => {
    await act('compare').click();
    await it('graph').scrollIntoViewIfNeeded(); // it is drawn when the reader comes near
    await page.waitForFunction(() => document.querySelector('[data-graph]')?._cy?.nodes().length === 6, null, { timeout: WAIT });
  };
  await drawn();
  const count = (name) => page.locator(`[data-table=${name}] table`).getAttribute('aria-rowcount');
  await until(async () => await count('opened') === '6' && await count('closed') === '2', 'five opened, one closed');
  const groups = it('groups').locator('tbody tr');
  assert.equal(await groups.count(), 2);
  assert.ok((await groups.first().textContent()).includes(SHOWN));
  assert.equal(await page.locator('[data-console] img, [data-console] b').count(), 0);
  await moves(r, w);
  assert.equal(await r.warnings(), 1, 'one warning above the groups');
  await accessible(page, `${l.lang} /console, compared`);
  await r.shot('compare', true, drawn);
  // The same again: the drawing's files are here already. Then what cannot be told, in words.
  const real = await (await page.request.post(`${server.url}compare`, { headers: { authorization: `Bearer ${LOCAL}` }, data: { remote: 'masscan', before: before.view.id, after: after.view.id } })).json();
  const told = (change) => page.route('**/compare', (route) => route.fulfill({ json: { ...real, ...change } }), { times: 1 });
  await told({ groups: [{ ...real.groups[0], hosts: Array.from({ length: 90 }, (_, i) => `192.0.2.${i}`) }], caveats: [{ code: 'later', values: {}, says: 'one' }, { code: 'cut', values: { list: 'closed', told: 10000, all: 10001, hosts: 9, all_hosts: 12 }, says: 'two' }], closed: [{ odd: 1 }] });
  await act('compare').click();
  await it('crowded').waitFor();
  // A reason this page has no words for stands in the server's, as such.
  assert.deepEqual(await it('caveats').locator('li').evaluateAll((all) => all.map((one) => [one.textContent, one.querySelector('[lang=en]') !== null])),
    [['one', true], [filled(w.caveat.cut, { list: w.closed, told: 10000, all: 10001, hosts: 9, all_hosts: 12 }, l), false]]);
  assert.equal(await page.locator('[data-table=unanswered]').count(), 0, 'masscan tells no silent ports');
  await told({ unanswered: [{ ip: '192.0.2.9', port: 443, proto: 'tcp', open_in: 'before' }] });
  await act('compare').click();
  await until(async () => await page.locator('[data-table=unanswered]').count() === 1 && await count('unanswered') === '2', 'the port without an answer');
  const row = await page.locator('[data-table=unanswered] table').innerText();
  assert.ok(row.includes(w.facts.open_in) && row.includes(w.before) && !/open_in/.test(row), row);
  const [{ hosts, shared: [one] }] = real.groups;
  await told({ groups: [{ hosts, shared: [{ banner: { ...one.banner, service: 'x\u202Ey\u0007' } }] }] });
  await act('compare').click();
  await it('graph').scrollIntoViewIfNeeded();
  const label = await (await page.waitForFunction(() => document.querySelector('[data-graph]')?._cy?.nodes('[role=\'surface\']').map((node) => node.data('label'))[0])).jsonValue();
  // On a plain screen the drawing is made finer than the screen: at 1 the labels lose their strokes.
  const fine = await page.evaluate(() => [...document.querySelectorAll('[data-graph] canvas')].map((one) => one.width / one.clientWidth));
  assert.ok(fine.length && fine.every((times) => times >= 1.99), `the drawing is ${fine} times as fine as the screen`);
  assert.ok(label.startsWith('x\\u{202E}y\\u{7} '), label);
  await straight(page);
  await told({ groups: [], not_grouped: 'why' });
  await act('compare').click();
  await it('ungrouped').waitFor();
  assert.equal(await r.warnings(), 0);
  // Jobs chosen the wrong way round: the caveat names the fields as they are called here.
  await choose('before', after);
  await choose('after', before);
  await act('compare').click();
  await it('caveat', 'swapped').waitFor();
  assert.equal(await it('caveat', 'swapped').textContent(), filled(w.caveat.swapped, { before: w.before, after: w.after }, l));
  assert.ok([w.before, w.after].every((name) => w.caveat.swapped.includes('{') && name.length > 5));
  assert.equal(await it('caveats').locator('[lang]').count(), 0, 'a caveat the page has no words for');
  assert.doesNotMatch(await it('caveats').textContent(), /[`{}]/);
  await choose('after', empty);
  await act('compare').click();
  await it('none').waitFor();
  assert.equal(await it('caveat', 'no_open_port').textContent(), filled(w.caveat.no_open_port, { job: w.after }, l));
  assert.equal(await it('grouped').textContent(), w.groups_none);
  await r.go(server, '&view=compare&before=20260101000000-000000000000');
  await until(async () => (await it('before').inputValue()).endsWith('000000000000'), 'a job older than the list');
}

/** The calls the page shows beside a form are sent as they stand; each has to answer. */
async function sampled({ it }, server, name) {
  const calls = it('entry', name).locator('[data-calls]');
  await calls.locator('summary').click();
  const text = (surface) => calls.locator(`[data-call=${surface}] pre`).textContent();
  assert.deepEqual(await calls.locator('[data-call]').evaluateAll((all) => all.map((one) => one.dataset.call)), ['HTTP', 'MCP', 'Rhai', 'WebMCP']);
  const stdout = await run('bash', ['-c', await text('HTTP')], { env: { ...process.env, WEAPON_LOCAL_TOKEN: LOCAL } });
  assert.ok(!('error' in JSON.parse(stdout)), stdout);
  const told = await server.mcp(JSON.parse(await text('MCP')));
  assert.ok(!told.isError, JSON.stringify(told));
  const script = await fetch(`${server.url}rhai`, { method: 'POST', headers: { authorization: `Bearer ${LOCAL}`, 'content-type': 'application/json' }, body: JSON.stringify({ script: await text('Rhai') }) });
  assert.equal(script.status, 200, await script.text());
}

/**
 * A stand-in for `window.toolManager`, which no browser had on 2026-12-30. It takes what the interface
 * of the specification takes (https://webmachinelearning.github.io/webmcp/) and refuses the rest.
 * The same questions go to the interface of a real browser, in `agents`.
 */
function toolManager() {
  const tools = new Map();
  const one = (value, ...all) => { if (!all.includes(value)) throw new TypeError(`not one of ${all}: ${value}`); };
  window.toolManager = {
    tools,
    async registerTool({ name, naturalLanguageProperties: told, execute, signal, ...more }) {
      if (Object.keys(more).length) throw new TypeError(`unknown: ${Object.keys(more)}`);
      if (!/^[\w.-]{1,128}$/.test(name) || tools.has(name)) throw new DOMException(`the name ${name} is taken or invalid`, 'InvalidStateError');
      const { title, description, inputSchema, outputSchema, annotations, ...rest } = told;
      if (Object.keys(rest).length || title !== undefined) throw new TypeError('unknown property');
      if (!description) throw new DOMException('no description', 'InvalidStateError');
      [inputSchema, outputSchema].forEach((schema) => one(typeof schema, 'object'));
      one(typeof execute, 'function');
      one(annotations.effectHint, 'unknown', 'none', 'modifies', 'consequential');
      one(annotations.outputTrustHint, 'unknown', 'trusted', 'untrusted');
      one(annotations.audienceHint, 'unknown', 'user', 'developer');
      signal.throwIfAborted();
      tools.set(name, { name, description, inputSchema, reads: annotations.effectHint === 'none', untrusted: annotations.outputTrustHint === 'untrusted', execute });
      signal.addEventListener('abort', () => tools.delete(name));
      await window.slow; // until a test lets it go on
    },
  };
}

/** What an agent sees and does, in either shape of the interface. */
const AGENT = {
  list: () => (window.toolManager ? [...window.toolManager.tools.values()].map(({ execute, ...tool }) => tool)
    : document.modelContext.getTools().then((all) => all.map(({ name, description, inputSchema, annotations }) => ({
      name, description, inputSchema: typeof inputSchema === 'string' ? JSON.parse(inputSchema) : inputSchema, reads: annotations.readOnlyHint, untrusted: annotations.untrustedContentHint })))),
  call: async ([name, input]) => {
    window.cancel = new AbortController();
    const { signal } = window.cancel;
    if (window.toolManager) return window.toolManager.tools.get(name).execute(input, { signal });
    const tool = (await document.modelContext.getTools()).find((one) => one.name === name);
    // The browser CI pins (153) takes the input as JSON; from 155 on it is an object.
    const old = Number(/Chrome\/(\d+)/.exec(navigator.userAgent)[1]) < 155;
    const told = await document.modelContext.executeTool(tool, old ? JSON.stringify(input || {}) : input, { signal });
    return typeof told === 'string' ? JSON.parse(told) : told;
  },
};

/** An agent reads at once, plans, and gets no further without the person at the page. */
async function agents(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  const list = () => page.evaluate(AGENT.list);
  const answers = [];
  const call = async (name, input) => {
    const told = await page.evaluate(AGENT.call, [name, input]);
    answers.push(told);
    assert.equal(told.untrusted, true);
    return told;
  };
  const asks = it('asks');
  const log = () => readFileSync(join(server.dir, 'audit.jsonl'), 'utf8').trim().split('\n').map((line) => JSON.parse(line));
  const job = scan.add({}, [banner('192.0.2.7', 80, 'http.title', HOSTILE)]);
  scan.end(job);

  // Without the token the tools are there, and every one is refused in the page's own words.
  let w = await r.go(server, '&view=operations', '');
  await said('agent', 'on');
  assert.equal((await call('weapon_jobs', { remote: 'masscan' })).refused, w.needs_token);

  w = await r.go(server, '&view=operations');
  await said('agent', 'on', w.agent_on.split('{')[0]);
  const { tools } = await server.mcp({ jsonrpc: '2.0', id: 1, method: 'tools/list' });
  const shown = tools.filter((tool) => tool._meta).map(({ name, description, inputSchema, annotations }) => ({ name, description, inputSchema, reads: annotations.readOnlyHint, untrusted: true }));
  const by = (a, b) => a.name.localeCompare(b.name);
  assert.deepEqual((await list()).sort(by), shown.sort(by));
  assert.ok(!shown.some(({ name }) => /exec|rhai|invoke/.test(name)));

  // A read runs at once. What a scanned host wrote stays text, in an answer that says what it is.
  const read = await call('weapon_records', { remote: 'masscan', job: job.view.id });
  assert.ok(JSON.stringify(read.answer).includes(JSON.stringify(HOSTILE).slice(1, -1)));
  assert.equal(read.about, w.untrusted);
  assert.match((await call('weapon_records', { remote: 'masscan', job: 'none' })).refused, /not_found/);
  assert.ok((await call('weapon_engagement')).answer.state, 'nothing sent is an empty input');
  assert.equal(await asks.count(), 0);

  // A scan: refused unplanned, planned, refused when it is not what was planned.
  const input = { remote: 'masscan', action: { targets: ['192.0.2.0/30'], ports: '80', rate: 10, seconds: 5 } };
  const before = started(scan);
  assert.equal((await call('weapon_scan', input)).refused, w.agent_plan_first);
  assert.equal((await call('weapon_scan', { ...input, plan: false })).refused, w.agent_plan_first);
  const plan = async () => assert.ok((await call('weapon_scan', { ...input, plan: true })).answer);
  await plan();
  assert.equal((await call('weapon_scan', { ...input, action: { ...input.action, rate: 11 } })).refused, w.agent_plan_first);
  // The same in another order is the same. It waits for a person, and a script is none.
  const { action, remote } = input;
  let asked = call('weapon_scan', { action, remote });
  await asks.waitFor();
  assert.ok(await act('agent-allow').isDisabled(), 'nobody allows by a press meant for something else');
  await page.locator('[data-act=agent-allow]:enabled').waitFor();
  assert.ok((await asks.textContent()).includes('192.0.2.0/30'));
  await accessible(page, `${l.lang} /console, an agent asks`);
  await r.shot('agent', false);
  await page.evaluate(() => document.querySelector('[data-act=agent-allow]').click());
  assert.equal(await asks.count(), 1);
  await act('agent-refuse').click();
  assert.equal((await asked).refused, w.agent_refused);
  assert.equal((await call('weapon_scan', input)).refused, w.agent_plan_first, 'a plan is used once');
  assert.equal(started(scan), before, 'nothing has started');
  await plan();
  asked = call('weapon_scan', input);
  await act('agent-allow').click();
  assert.ok((await asked).answer.id);
  assert.equal(started(scan), before + 1);

  // What changes a job waits too, and the agent can take its call back.
  const running = scan.add({}, []);
  asked = page.evaluate(AGENT.call, ['weapon_stop', { remote: 'masscan', job: running.view.id }]).catch(() => null);
  await asks.waitFor();
  await page.evaluate(() => window.cancel.abort());
  await asks.waitFor({ state: 'detached' });
  await asked;
  assert.ok(!scan.calls.includes(TOOLS.stop));
  asked = call('weapon_stop', { remote: 'masscan', job: running.view.id });
  await act('agent-allow').click();
  assert.ok((await asked).answer);
  assert.ok(scan.calls.includes(TOOLS.stop));
  scan.jobs.forEach((one) => scan.end(one));

  // The calls stand in the log under a name of their own; the token stands nowhere.
  const lines = log();
  assert.ok(lines.some((line) => line.caller === 'webmcp' && line.action !== 'refused'), 'a call of the agent');
  assert.ok(!JSON.stringify([shown, answers, lines]).includes(LOCAL));
  assert.equal(await page.evaluate(() => window.hit), undefined);

  // The shown call works in this browser as it stands.
  await it('entry', 'jobs').locator('summary').first().click();
  await sampled(r, server, 'jobs');
  if (await page.evaluate(() => !window.toolManager)) {
    const text = await it('entry', 'jobs').locator('[data-call=WebMCP] pre').textContent();
    const old = parseInt(page.context().browser().version(), 10) < 155;
    const fits = old ? text.replace(/executeTool\(tool, ([^]*)\);$/, 'executeTool(tool, JSON.stringify($1));') : text;
    const told = await page.evaluate((code) => (0, eval)(`(async () => { ${code.replace('await document.modelContext.exec', 'return document.modelContext.exec')} })()`), fits);
    assert.ok(JSON.stringify(told).includes('untrusted'));
  }
  const odd = await page.evaluate(() => window.weaponTools.samples('x', 'weapon_x', { a: null, b: [true, 'it\'s'], c: { d: -1 } }));
  assert.equal(odd.Rhai, 'operate("x", #{ "a": (), "b": [true, "it\'s"], "c": #{ "d": -1 } })');
  assert.ok(odd.HTTP.endsWith(`-d '{"a":null,"b":[true,"it'\\''s"],"c":{"d":-1}}'`));

  // The connection goes: what waits is refused and nothing is offered, until it is back.
  asked = call('weapon_stop', { remote: 'masscan', job: running.view.id });
  await asks.waitFor();
  await server.restart();
  assert.equal((await asked).refused, w.agent_gone);
  await until(async () => (await list()).length === shown.length, 'offered again');

  // One name is taken: said on the page, the others are offered.
  await page.addInitScript(() => {
    const execute = async () => ({});
    const [description, inputSchema] = ['Another script', { type: 'object' }];
    if (window.toolManager) window.toolManager.tools.set('weapon_stop', {});
    else document.modelContext?.registerTool({ name: 'weapon_stop', description, inputSchema, execute, annotations: { readOnlyHint: true } });
  });
  await r.go(server, '&view=operations');
  await said('agent', 'error');
  assert.equal((await list()).length, shown.length);

  // The lab of the public site plays a recording with this script: it offers nothing.
  const asksFor = [];
  page.on('request', (one) => asksFor.push(new URL(one.url()).pathname));
  await page.addInitScript(() => {
    let kept;
    Object.defineProperty(window, 'weaponLive', { get: () => kept, set(live) { kept = { ...live, recorded: true }; } });
  });
  await r.go(server, '&view=operations');
  await it('entry', 'jobs').locator('summary').first().click();
  await it('entry', 'jobs').locator('form').waitFor();
  assert.deepEqual((await list()).map(({ name }) => name).filter(Boolean), await page.evaluate(() => (window.toolManager ? [] : ['weapon_stop'])));
  assert.equal(await it('calls').locator('visible=true').count(), 0);
  assert.ok(asksFor.includes('/editor/console.js') && !asksFor.includes('/editor/webmcp.js'));
}

/** The same in the specification's own shape, by the stand-in. */
async function manager(r, l, place) {
  await r.page.addInitScript(toolManager);
  await agents(r, l, place);
}

/** The public site plays a recording to the same script. An agent there finds no tool, at any time. */
async function laboratory(r, l) {
  const { page, it } = r;
  const asked = [];
  page.on('request', (one) => asked.push(new URL(one.url()).pathname));
  await r.visit(`${l.prefix}topics/scan-console/`);
  const none = async (when) => {
    assert.ok(await page.evaluate(() => Boolean(document.modelContext)), 'this browser has the interface');
    assert.deepEqual(await page.evaluate(AGENT.list), [], when);
  };
  const link = (kind) => page.locator(`[data-said=link][data-kind=${kind}]`).waitFor({ timeout: WAIT });
  await link('on');
  assert.equal(await page.evaluate(() => window.weaponLive.recorded), true);
  await none('connected to the recording');
  await page.locator('[data-cut]').click();
  await link('error');
  await none('cut off');
  await link('on');
  await none('connected again');
  assert.equal(await page.locator('[data-said=agent]').allTextContents().then((all) => all.join('')), '');
  assert.equal(await it('calls').locator('visible=true').count(), 0);
  assert.ok(asked.some((path) => path.endsWith('/console.js')) && !asked.some((path) => path.endsWith('/webmcp.js')));
}

/** The connection is made anew while a slow browser still registers, and a call comes too late. */
async function late(r, l, { server }) {
  const { page, act, said } = r;
  await page.addInitScript(toolManager);
  await page.addInitScript(() => { window.slow = new Promise((done) => { window.hurry = done; }); });
  const w = await r.go(server, '&view=operations');
  await until(() => page.evaluate(() => window.toolManager.tools.size > 0), 'registering');
  await page.evaluate(() => { window.held = window.toolManager.tools.get('weapon_jobs').execute; window.slow = null; });
  await r.redial();
  await said('agent', 'on');
  assert.equal((await page.evaluate(() => window.held({ remote: 'masscan' }))).refused, w.agent_gone);
  // The older registration ends now, and says nothing over the newer one.
  await page.evaluate(() => window.hurry());
  await page.waitForTimeout(300);
  await said('agent', 'on');
}

/** Every operation is a form made from its schema, and so is every tool of a joined server. */
async function operations(r, l, { scan, server }) {
  const { page, it, said } = r;
  const ready = [scan.add(), scan.add()];
  ready.forEach((job) => scan.end(job));
  const w = await r.go(server);
  await said('jobs', 'done');
  await it('tab', 'operations').click();
  assert.equal(new URL(page.url()).searchParams.get('view'), 'operations');
  const { paths } = await (await page.request.get(`${server.url}openapi.json`)).json();
  const { operations: names } = await (await page.request.get(server.url)).json();
  const entry = (name) => it('entry', name);
  const top = await page.locator('[data-view=operations] > details').evaluateAll((all) => all.map((one) => one.dataset.entry));
  assert.deepEqual(top.map((name) => `/${name}`), names);
  // It says how many and which these are, and where every call of the server is; the site has one name for each list.
  const about = await page.locator('[data-view=operations] > p').first().textContent();
  assert.ok(about.startsWith(w.operations_about.split('{n}')[0]) && about.includes(String(names.length)), about);
  assert.equal(await page.locator('a[data-api]').getAttribute('href'), '/swagger');
  assert.equal(await page.locator('[data-view=operations] > h2').textContent(), w.operations_title);
  assert.equal((await page.request.get(`${server.url}swagger`)).status(), 200);
  for (const name of top) {
    await entry(name).locator('summary').first().click();
    await entry(name).locator('form').waitFor();
    const { schema } = paths[`/${name}`].post.requestBody.content['application/json'];
    const leaves = (of) => Object.entries(of.properties).flatMap(([key, one]) => (one.properties ? leaves(one) : [key]));
    const wanted = leaves(schema).filter((key) => name !== 'scan' || key !== 'plan');
    const shown = await entry(name).locator('[data-field]').evaluateAll((all) => all.map((one) => one.dataset.field));
    assert.deepEqual(shown.sort(), wanted.sort(), `the form of ${name}`);
    assert.ok((await entry(name).locator('p').first().textContent()).startsWith(w.asks[name].replaceAll('`', '')));
  }
  // This browser has no WebMCP: the page says so, and everything here works all the same.
  assert.equal(await page.evaluate(() => Boolean(window.toolManager || document.modelContext)), false);
  await said('agent', 'none', w.agent_none);
  await sampled(r, server, 'engagement');
  assert.match(await entry('engagement').locator('[data-call=WebMCP] pre').textContent(), /ToolSource[^]*weapon_engagement/);
  const send = (name, act = 'send') => entry(name).locator(`[data-act=${act}]`).first().click();
  const answer = (name, text) => entry(name).locator('pre', { hasText: text }).first().waitFor({ timeout: WAIT });
  await send('engagement');
  await answer('engagement', '"state"');
  assert.equal(await entry('engagement').locator('[data-untrusted]').count(), 0, 'weapon itself is trusted');
  await send('jobs');
  await answer('jobs', '"more"');
  assert.equal(await entry('jobs').locator('[data-untrusted]').count(), 1);
  // What this server has is filled in; the tool and the library of the examples it does not have.
  const value = (name, field) => entry(name).locator(`[data-field=${field}]`).inputValue();
  assert.deepEqual([await value('records', 'remote'), await value('records', 'job')], ['masscan', ready[1].view.id]);
  assert.deepEqual([await value('compare', 'before'), await value('compare', 'after')], ready.map((job) => job.view.id));
  for (const [name, field] of [['call', 'tool'], ['call', 'args'], ['library', 'name'], ['library', 'questions']]) assert.equal(await value(name, field), '');
  await send('records');
  await answer('records', '"next"');
  await send('compare');
  await answer('compare', '"opened"');
  await entry('library').locator('[data-field=name]').fill('x');
  await entry('library').locator('[data-field=questions]').fill('[');
  await send('library');
  await entry('library').locator('[data-said=answer][data-kind=error]', { hasText: w.not_json.replace('{name}', w.labels.questions) }).waitFor();
  // A script has room for its lines, and is rehearsed on the job that the page filled in.
  assert.equal(await value('react', 'job'), ready[1].view.id);
  await entry('react').locator('textarea[data-field=script]').fill('// each finding\non("masscan.*", |event| {\n  log(event.name);\n});');
  await send('react');
  await answer('react', '"firings"');
  // An operation that sends packets only plans at first, here as well.
  const before = started(scan);
  await send('scan', 'plan');
  await entry('scan').locator('[data-act=start]').click();
  await answer('scan', '"id"');
  assert.equal(started(scan), before + 1);
  scan.end(scan.jobs[0]);
  // The tools of the joined server: one that reads runs, one that sends packets does not.
  await send('tools');
  // The list comes in pages. Each press of the button brings the next one.
  await until(async () => {
    const more = entry('tools').locator('[data-act=more]:enabled');
    if (await more.count()) await more.click();
    return await entry('masscan_scan_run').count() === 1;
  }, 'the tool on a later page');
  await entry('masscan_jobs_list').locator('summary').click();
  await entry('masscan_jobs_list').locator('[data-field=limit]').fill('1');
  await send('masscan_jobs_list');
  await answer('masscan_jobs_list', '"next"');
  await entry('masscan_scan_run').locator('summary').click();
  await entry('masscan_scan_run').locator('[data-closed]').waitFor();
  // A search names what may be called, and its contract is read before there is a form.
  await entry('find_tools').locator('[data-field=words]').fill('jobs list');
  await send('find_tools');
  const found = entry('masscan/masscan_jobs_list');
  await found.locator('summary').click();
  await found.locator('[data-act=contract]').click();
  await found.locator('[data-field=limit]').fill('1');
  await found.locator('form [type=submit]').click();
  await found.locator('[data-answer]', { hasText: '"next"' }).waitFor();
  // The plan has every kind of field there is.
  await entry('masscan_scan_plan').locator('summary').click();
  await entry('masscan_scan_plan').locator('select').first().waitFor();
  await accessible(page, `${l.lang} /console, operations`);
  await r.shot('operations', false);
}

/** The tools of joined servers: what waits says so, a contract is read on demand, and a list goes on. */
async function decided(r, l, { server }) {
  const { page, it } = r;
  const entry = (name) => it('entry', name);
  const tool = (remote, name, more) => ({ id: `${remote}/${name}`, remote, name, about: `About ${name}`, effect: 'read', decision: 'approved', permitted: true, ...more });
  const closed = { permitted: false };
  const pages = {
    0: { tools: [tool('a', 'new', { ...closed, decision: 'waits' }), tool('a', 'other', { ...closed, decision: 'changed' }), tool('b', 'sends', { ...closed, effect: 'emit', about: undefined })], found: 5, next: 3, unanswered: [{ remote: 'gone', why: 'no answer' }], left_out: 0 },
    3: { tools: [tool('b', 'long'), tool('b', 'look')], found: 5, next: null, unanswered: [], left_out: 0 },
  };
  const asked = [];
  let fails = 0;
  const answers = (name, answer) => page.route(`**/${name}`, async (route) => {
    const input = route.request().postDataJSON();
    asked.push([name, input]);
    if (fails > 0) { fails -= 1; await route.fulfill({ status: 400, json: { error: 'not now' } }); return; }
    await route.fulfill({ json: answer(input) });
  });
  await answers('find_tools', ({ words, after = 0 }) => (words === 'none' ? { tools: [], found: 0, next: null, unanswered: [], left_out: 0 } : pages[after]));
  await answers('read_tools', ({ tools: [id] }) => ({ tools: [id === 'b/long'
    ? { remote: 'b', name: 'long', effect: 'read', decision: 'approved', permitted: true, too_long: 50000 }
    : { ...tool('b', 'look'), description: 'Looks around', inputSchema: { type: 'object', properties: { far: { type: 'integer' } } } }] }));
  await answers('call', (input) => ({ told: input.tool }));
  const w = await r.go(server);
  await it('tab', 'operations').click();
  await entry('find_tools').locator('summary').first().click();
  const send = () => entry('find_tools').locator('form [type=submit]').first().click();
  await entry('find_tools').locator('[data-field=words]').fill('none');
  await send();
  await entry('find_tools').locator('[data-none]', { hasText: w.labels.all }).waitFor();
  await entry('find_tools').locator('[data-field=words]').fill('');
  await send();
  await entry('find_tools').locator('[data-unanswered]', { hasText: 'gone' }).waitFor();
  for (const [id, text] of [['a/new', w.tool_waits], ['a/other', w.tool_changed], ['b/sends', w.not_permitted]]) {
    await entry(id).locator('summary').click();
    const said = await entry(id).locator('[data-closed]').textContent();
    assert.equal(said, text.replaceAll('`', '').replace('{remote}', 'a'), id);
  }
  // A page that does not come is told, and the button asks once more.
  fails = 1;
  const more = entry('find_tools').locator('[data-act=more]');
  await more.click();
  await entry('find_tools').locator('[data-said=more][data-kind=error]', { hasText: 'not now' }).waitFor();
  await more.click();
  await entry('b/look').waitFor();
  assert.equal(await more.count(), 0);
  assert.equal(await entry('a/new').count(), 1, 'the first page stays');
  await entry('b/long').locator('summary').click();
  await entry('b/long').locator('[data-act=contract]').click();
  await entry('b/long').locator('[data-closed]', { hasText: '50' }).waitFor();
  await entry('b/look').locator('summary').click();
  fails = 1;
  await entry('b/look').locator('[data-act=contract]').click();
  await entry('b/look').locator('[data-said=contract][data-kind=error]', { hasText: 'not now' }).waitFor();
  await accessible(page, `${l.lang} /console, tools`);
  await entry('b/look').locator('[data-act=contract]').click();
  await entry('b/look').locator('[data-field=far]').fill('7');
  await entry('b/look').locator('form [type=submit]').click();
  await entry('b/look').locator('pre', { hasText: '"told"' }).waitFor();
  assert.deepEqual(asked.at(-1), ['call', { remote: 'b', tool: 'look', args: { far: 7 } }]);
  await r.shot('tools', false);
}

/** A link that says nothing is dead, and a job that fails again and again is left alone. */
async function silence(r, l, { scan, server }) {
  const { page, it, said } = r;
  // A link that died stays dead, and only a new one speaks. One that spoke again would tell the page a place in
  // the events behind one that was lost, and no connection does that.
  let [links, dead, limit, follows] = [0, 0, 0, 0];
  await page.routeWebSocket(/\/live$/, (ws) => {
    const to = ws.connectToServer();
    links += 1;
    const mine = links;
    ws.onMessage((text) => {
      follows += JSON.parse(text).type === 'follow';
      to.send(text);
    });
    to.onMessage((text) => {
      const frame = JSON.parse(text);
      // How long is the server's to say. The number here is no default of either, so that the page
      // is seen to read it.
      if (frame.type === 'hello') for (const scanner of frame.scanners) limit = scanner.silence_ms += 7000;
      if (mine > dead) ws.send(JSON.stringify(frame));
    });
  });
  await page.clock.install();
  const job = scan.add({}, [open('192.0.2.7', 80)]);
  const w = await r.go(server, `&remote=masscan&job=${job.view.id}`);
  await found(r, 1);
  dead = links;
  scan.tell(job, [open('192.0.2.7', 81)]);
  await page.waitForTimeout(500);
  // After a few seconds without a word the page says so, and that the scan may go on.
  await page.clock.fastForward(5000);
  await said('follow', 'mute', filled(w.no_word, { n: 5 }, l));
  await ended(r, w.last_known.replace('{state}', w.states.running));
  // So it does when the scanner does not answer Stop. An answer that comes after all counts.
  let answer;
  const held = new Promise((done) => { answer = done; });
  await page.route('**/stop', async (route) => { await held; await route.fulfill({ status: 400, json: { error: 'too late' } }); }, { times: 1 });
  await it('act', 'stop').click();
  await it('act', 'stop-yes').click();
  await said('stop', 'busy', w.asking);
  await page.clock.fastForward(5000);
  await said('stop', 'mute', filled(w.stop_no_word, { n: 5 }, l));
  answer();
  await said('stop', 'error', 'too late');
  // A scanner that is slow, and no slower than it may be, is not given up.
  const asked = follows;
  await page.clock.fastForward(limit - 15_000); // ten seconds passed above
  await page.waitForTimeout(300);
  assert.equal(follows, asked);
  await page.clock.fastForward(limit + 1000);
  // A slow machine may lose the first new question or its answer to that leap. The page then asks again: after
  // the pause of an error, or when nothing was said for the whole limit. Neither is waited for in real time.
  // An answer under way is, for three seconds: a leap in that time would end the question it belongs to.
  let [heard, since] = [follows, Date.now()];
  const pause = async () => {
    if (follows !== heard) [heard, since] = [follows, Date.now()];
    const kind = await it('said', 'follow').getAttribute('data-kind');
    if (kind === 'error') await page.clock.fastForward(29_000);
    if (kind !== 'mute' || Date.now() - since < 3000) return;
    await page.clock.fastForward(limit + 1000);
    since = Date.now();
  };
  await until(async () => { await pause(); return await rows(r) === 2; }, '2 records');
  assert.ok(follows > asked);
  scan.state.failing = Infinity; // also when a slow machine loses an answer to the leaps of the clock
  await said('follow', 'error', w.again.split('{')[0]);
  await until(async () => {
    // Only the pause after an error is skipped; an answer that is under way is waited for.
    await pause();
    return await it('watch').locator('[data-act=unfollow]:visible').count() === 0;
  }, 'the job is left alone');
  await said('follow', 'error', 'no job');
  await ended(r, w.last_known.replace('{state}', w.states.running));
  scan.state.failing = 0;
  // Left while the connection is lost: that holds, also when the server is back.
  await it('act', 'refresh').click();
  await it('job', job.view.id).locator('[data-act=follow]').click();
  await said('follow', 'following');
  await page.clock.pauseAt(await page.evaluate(() => Date.now() + 1000));
  await server.restart();
  await said('follow', 'waiting');
  await it('act', 'unfollow').click();
  await said('follow', 'left', w.left);
  const events = () => scan.calls.filter((name) => name === 'masscan_jobs_events').length;
  const before = events();
  await page.clock.resume();
  await said('link', 'on');
  await page.waitForTimeout(500);
  await said('follow', 'left', w.left);
  assert.equal(events(), before, 'nobody asks for its events');
  // A server that is gone: the page says so and tries again.
  server.end();
  await said('link', 'error');
  await it('act', 'refresh').click();
  await said('jobs', 'error', w.unreachable);
}

/** What the configuration does not name, what no word stands for, and answers that never come. */
async function strange(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  let ws;
  let asked;
  let end = {};
  let other = () => {};
  const odd = { type: 'object', required: ['x'], properties: { x: { type: 'string' }, y: { type: 'integer', description: 'A number' }, z: { type: 'object' } }, examples: [{ z: { deep: 1 } }] };
  const extra = [{ name: 'mystery', about: 'Nobody described it', effect: 'odd', needs: [], input: odd }, { name: 'bare', about: 'It asks for nothing', effect: 'read', needs: [], input: { type: 'object' } }];
  await page.routeWebSocket(/\/live$/, (route) => {
    ws = route;
    const to = route.connectToServer();
    route.onMessage((text) => { asked = JSON.parse(text); to.send(text); });
    to.onMessage((text) => {
      const frame = JSON.parse(text);
      if (frame.type === 'hello') {
        frame.operations.push(...extra);
        frame.scanners[0].places.progress.percent = null;
        other(frame);
      }
      if (frame.type === 'followed') Object.assign(frame, end);
      route.send(JSON.stringify(frame));
    });
  });
  const answers = (name, json, status = 200) => page.route(`**/${name}`, (route) => route.fulfill({ status, json }), { times: 1 });
  const job = scan.add({}, [progress(50), log()]);
  await answers('engagement', { state: 'unheard', expires: 'at dusk' });
  await answers('jobs', { more: true, jobs: [{ id: 'j', state: 'dreaming', open: false, created: null, ranges: null }] });
  const w = await r.go(server);
  await said('engagement', 'unheard', 'unheard');
  assert.equal(await it('engagement').locator('[data-fact=expires]').textContent(), 'at dusk');
  await said('jobs', 'done', w.jobs_more.split('{')[0]);
  assert.match(await it('before').locator('option').nth(1).textContent(), /dreaming/);
  // When a job was made is told as a time, with its year when that is another one, or as it came.
  const bygone = Date.UTC(2019, 4, 6, 10);
  await answers('jobs', { jobs: ['some day', bygone].map((created, i) => ({ id: `k${i}`, state: 'succeeded', open: false, created, ranges: '192.0.2.7' })) });
  await act('refresh').click();
  await it('before').locator('option', { hasText: 'k1' }).waitFor({ state: 'attached' });
  const labels = await it('before').locator('option').allTextContents();
  assert.ok(labels.some((text) => text.startsWith('some day · ')), `${labels}`);
  assert.ok(labels.some((text) => text.includes('2019') && /12:00(?!:)/.test(text) && text.endsWith('k1')), `${labels}`);

  // A form without words or an example, and one that asks for nothing at all.
  await it('tab', 'operations').click();
  await it('entry', 'mystery').locator('summary').click();
  assert.equal(await it('entry', 'mystery').locator('[data-field=z]').inputValue(), '{"deep":1}');
  await it('entry', 'mystery').locator('[data-field=x]').fill('1');
  await answers('mystery', '"said"');
  await it('entry', 'mystery').locator('[data-act=send]').click();
  await it('entry', 'mystery').locator('[data-act=sure]').click(); // nobody said that it only reads
  await it('entry', 'mystery').locator('pre', { hasText: 'said' }).waitFor();
  await it('entry', 'bare').locator('summary').click();
  await answers('bare', { a: 1 });
  await it('entry', 'bare').locator('[data-act=send]').click();
  await it('entry', 'bare').locator('pre').waitFor();
  await it('tab', 'scan').click();

  // Two lines of the log with fields nobody named; the last one stands.
  await act('refresh').click();
  await act('follow').click();
  await page.locator('[data-kind=log]').waitFor();
  const last = log();
  last.data = { note: { deep: 1 } };
  scan.tell(job, [last]);
  await page.locator('[data-kind=log] [data-fact=note]', { hasText: '"deep":1' }).waitFor();
  assert.equal(await page.locator('[data-kind=log]').count(), 1);
  assert.equal(await page.locator('progress').evaluate((bar) => bar.value), 0);
  // A stop that fails can be asked again.
  await answers('stop', { error: 'not now' }, 400);
  await act('stop').click();
  await act('stop-yes').click();
  await said('stop', 'error', 'not now');
  await act('stop').waitFor();
  // An error that does not know its cursor goes on from the last one; a refusal ends it.
  ws.send(JSON.stringify({ type: 'error', id: asked.id, message: 'lost its thread' }));
  await said('follow', 'error', 'lost its thread');
  await said('follow', 'following');
  ws.send(JSON.stringify({ type: 'refused', id: asked.id, message: 'no room' }));
  await said('follow', 'error', 'no room');
  scan.end(job, 'pondering', 'why not');
  // A state without a word is heard as the scanner says it.
  const two = scan.add();
  await act('refresh').click();
  await it('job', two.view.id).locator('[data-act=follow]').click();
  await said('follow', 'following');
  scan.end(two, 'musing');
  await ended(r, 'musing');

  // The scanner began anew in the middle: what the events did not bring stands in the records.
  const torn = scan.add({}, [open('192.0.2.1', 1)]);
  await act('refresh').click();
  await it('job', torn.view.id).locator('[data-act=follow]').click();
  await found(r, 1);
  // The same where nobody can know it. And each cursor goes back with the number that came with it.
  for (const [flag, words] of [['lost', w.end_lost], ['unsure', w.end_unsure]]) {
    const one = flag === 'lost' ? torn : scan.add({}, [open('192.0.2.1', 1)]);
    if (one !== torn) {
      await act('refresh').click();
      await it('job', one.view.id).locator('[data-act=follow]').click();
      await found(r, 1);
    }
    end = { [flag]: true };
    const all = scan.calls.length;
    scan.end(one);
    await ended(r, words);
    await found(r, 1);
    assert.ok(scan.calls.slice(all).includes('masscan_jobs_results'), 'the records are read');
  }
  end = {};

  // The server came back with another configuration: what it allows now counts, for the job and the form.
  const again = scan.add({}, [open('192.0.2.1', 1)]);
  await act('refresh').click();
  await it('job', again.view.id).locator('[data-act=follow]').click();
  await act('stop').waitFor();
  other = (frame) => Object.assign(frame.scanners[0], { start: 'no start today', stop: 'no stop today' });
  await r.redial();
  await it('stopping').locator('[data-why]', { hasText: 'no stop today' }).waitFor();
  assert.equal(await act('stop').count(), 0);
  await act('plan').click();
  await it('answer').locator('[data-why]', { hasText: 'no start today' }).waitFor();
  // And one that has this scanner no more says so.
  other = (frame) => frame.scanners.splice(0, 1);
  await r.redial();
  await said('follow', 'error', w.scanner_gone);
  await said('jobs', 'error', w.scanner_gone);
  assert.equal(await it('remote').inputValue(), 'masscan');
  other = () => {};
  await r.redial();
  await said('jobs', 'done');
  assert.equal(await it('remote').locator('option').count(), 2);
  scan.end(again);

  // Records that cannot be read, or that nobody waits for any more.
  const forgotten = () => {
    const one = scan.add({}, [open('192.0.2.1', 1), open('192.0.2.1', 2), open('192.0.2.1', 3)]);
    scan.forget(one, 3);
    scan.end(one);
    one.listed = { state: 'running' }; // the list is older than the end
    return one;
  };
  const one = forgotten();
  await answers('records', { error: 'the disk is gone' }, 400);
  await act('refresh').click();
  await it('job', one.view.id).locator('[data-act=follow]').click();
  await said('follow', 'error', 'the disk is gone');
  let release;
  const held = new Promise((done) => { release = done; });
  const waiting = new Promise((done) => {
    page.route('**/records', async (route) => { done(); await held; await route.continue(); }, { times: 1 });
  });
  await it('job', one.view.id).locator('[data-act=follow]').click();
  await waiting;
  await it('job', job.view.id).locator('[data-act=show]').click();
  await ended(r, 'pondering');
  release();
  await found(r, 0);
  // More records than the page keeps: it says so.
  await answers('records', { records: Array.from({ length: 100_001 }, (_, i) => ({ ip: '192.0.2.1', port: i })), total: 100_001, next: null });
  await it('job', job.view.id).locator('[data-act=show]').click();
  await found(r, 100_000);
  const kept = w.dropped.split(/\{\w+\}/)[2];
  assert.ok((await it('watch').locator('[data-count]').textContent()).includes(kept));
}

/** On a phone: nothing scrolls sideways, and a finger hits every control. */
async function phone(r, l, { scan, server }) {
  const { page, it } = r;
  const job = scan.add({}, alike(HOSTILE));
  scan.tell(job, [progress(40)]);
  await r.go(server, `&remote=masscan&job=${job.view.id}`);
  await found(r, 8);
  // The scanner counts six open ports, the table has the two texts as well.
  assert.equal(await it('progress').locator('[data-fact=found]').textContent(), '6');
  // What the screen cuts off is named and shaded, and a tap shows it whole.
  const w = await r.words();
  const box = page.locator('[data-table=records]');
  const shaded = (on) => until(async () => (await it('edge').first().getAttribute('data-more') !== null) === on, `a shade: ${on}`);
  assert.ok((await it('watch').locator('[data-beside]').textContent()).includes(w.facts.untrusted_text));
  await shaded(true);
  await box.evaluate((el) => el.scrollTo(el.scrollWidth, 0));
  await shaded(false);
  await box.evaluate((el) => el.scrollTo(0, 0));
  await shaded(true);
  await box.locator('tr[data-at="2"]').click();
  assert.equal(await it('detail').locator('[data-fact=untrusted_text]').first().textContent(), SHOWN);
  for (const view of ['operations', 'compare', 'scan']) {
    await it('tab', view).click();
    if (view === 'operations') await it('entry', 'scan').locator('summary').click();
    assert.ok(await overflow(page) <= 0, `${view} scrolls sideways`);
    const small = await page.$$eval('button, a, input:not([type=checkbox]), select, textarea, summary, label:has(+ input[type=checkbox])', (all) => all
      .filter((one) => one.checkVisibility() && one.getBoundingClientRect().height < 44).map((one) => one.outerHTML.slice(0, 120)));
    assert.deepEqual(small, [], `${view}: too small for a finger`);
    await accessible(page, `${l.lang} /console on a phone, ${view}`);
    await r.shot(`phone-${view}`);
  }
  // The other language keeps the job and the view.
  await page.locator('[data-lang]').click();
  await page.locator('[data-said=link][data-kind=on]').waitFor({ timeout: WAIT });
  assert.equal(await page.getAttribute('html', 'lang'), l.other);
  await found(r, 8);
  scan.end(job);
}

/** WebMCP is an extra: without its script, and while it is still on its way, the console is whole. The
    page says what is missing, and asks for it again. */
async function unoffered(r, l, { server }) {
  const { page, it, act, said } = r;
  const missing = it('view', 'operations').locator('[data-missing]');
  const status = missing.locator('[role=status]');
  const calls = it('entry', 'tools').locator('[data-calls]');
  for (const viewport of [DESK, PHONE.viewport]) {
    await page.setViewportSize(viewport);
    let asked = 0;
    let broken = true;
    let release;
    let held = new Promise((done) => { release = done; });
    await page.route('**/editor/webmcp.js', async (route) => {
      asked += 1;
      if (asked === 1 || !broken) await held;
      return broken ? route.abort() : route.fallback();
    });
    await r.visitOwn('about:blank');
    // Its script has not answered yet, and a scan can be planned.
    const early = async () => {
      await it('new').locator('[data-act=plan]').waitFor({ timeout: WAIT });
      await said('engagement', 'valid');
    };
    const [w] = await Promise.all([r.go(server), early().finally(release)]);
    await it('tab', 'operations').click();
    await missing.waitFor({ timeout: WAIT });
    assert.equal(await status.textContent(), w.agent_missing);
    assert.equal(await page.evaluate(async () => (await document.modelContext.getTools()).length), 0);
    await it('entry', 'tools').locator('summary').first().click();
    await it('entry', 'tools').locator('form [type=submit]').click();
    await it('entry', 'tools').locator('[data-entry]').first().waitFor({ timeout: WAIT });
    assert.ok(await calls.isHidden(), 'an empty list of calls');
    assert.ok(await overflow(page) <= 0);
    await accessible(page, `${l.lang} /console without webmcp.js`);
    await r.shot(`unoffered-${viewport.width}`, false);
    // Asked again in vain it says the same; then the tools are offered, without a reload.
    await missing.locator('[data-again]').focus();
    await page.keyboard.press('Enter');
    await until(async () => asked === 2 && await status.textContent() === w.agent_missing, 'a second try');
    // A connection that ends takes the button along, and the next one asks by itself.
    await r.redial();
    await until(async () => asked === 3 && await missing.isVisible() && await status.textContent() === w.agent_missing, 'a third try');
    // The script comes when the connection is gone: nobody is offered anything until there is one.
    const offered = () => page.evaluate(async () => (await document.modelContext.getTools()).length);
    broken = false;
    held = new Promise((done) => { release = done; });
    await missing.locator('[data-again]').click();
    await until(async () => await status.textContent() === w.agent_bringing, 'it is on its way');
    await it('act', 'connect').click();
    await missing.waitFor({ state: 'hidden', timeout: WAIT });
    release();
    await calls.waitFor({ timeout: WAIT }); // of the form that was open all the time
    assert.equal(await calls.locator('[data-call=WebMCP]').count(), 1);
    assert.equal(await offered(), 0, 'offered without a server');
    await said('agent', 'off', w.agent_off);
    await it('act', 'connect').click();
    await said('agent', 'on', w.agent_on.split('{')[0]);
    assert.ok(await offered() > 0);
    // The keyboard goes on beside the button that is gone, also when the connection took it.
    broken = true;
    await r.go(server);
    await it('tab', 'operations').click();
    await missing.waitFor({ timeout: WAIT });
    await missing.locator('[data-again]').focus();
    await it('act', 'connect').evaluate((el) => el.click());
    await said('agent', 'off', w.agent_off);
    assert.ok(await it('said', 'agent').evaluate((el) => el === document.activeElement), 'the keyboard went with the connection');
    await it('act', 'connect').click();
    await missing.waitFor({ timeout: WAIT });
    broken = false;
    await missing.locator('[data-again]').focus();
    await page.keyboard.press('Enter');
    await said('agent', 'on', w.agent_on.split('{')[0]);
    await missing.waitFor({ state: 'hidden', timeout: WAIT });
    assert.ok(await it('said', 'agent').evaluate((el) => el === document.activeElement), 'the keyboard lost its place');
    assert.ok(await offered() > 0);
    await page.unroute('**/editor/webmcp.js');
    await page.evaluate(() => sessionStorage.clear());
  }
}

/** Without CodeMirror the editor is a plain box with a name: it runs, saves and keeps the draft, and
    the text and the cursor go on in CodeMirror when that comes after all. */
async function uncoloured(r, l, { server }) {
  const { page, it, act } = r;
  const area = page.locator('[data-rhai-editor] textarea');
  const missing = page.locator('[data-rhai-editor] [data-missing]');
  const status = missing.locator('[role=status]');
  const line = (kind, text) => page.locator(`[data-line=${kind}]`, { hasText: text }).first().waitFor({ timeout: WAIT });
  /** On the full screen the script is as large as the room left, and nothing lies over anything else. */
  const filled = async (name) => {
    await act('full').click();
    const boxes = await page.locator('[data-rhai-editor] > *').evaluateAll((all) => all.map((el) => {
      const inside = [...el.querySelectorAll('*')].filter((one) => one.offsetParent && !one.closest('.cm-editor, [data-out]')).map((one) => one.getBoundingClientRect().bottom);
      return [el.getBoundingClientRect().top, Math.max(el.getBoundingClientRect().bottom, ...inside)];
    }));
    for (const [i, [top]] of boxes.entries()) assert.ok(i === 0 || top >= boxes[i - 1][1], `${name}: ${i} lies over what is above it: ${JSON.stringify(boxes)}`);
    const { height } = await page.locator('[data-code] :is(textarea, .cm-editor)').boundingBox();
    assert.ok(height >= 200, `${name}: ${height} px for the script`);
    await r.shot(name, false);
    await act('full').press('Escape');
  };
  for (const viewport of [DESK, PHONE.viewport]) {
    await page.setViewportSize(viewport);
    let asked = 0;
    let broken = true;
    await page.route('**/editor/codemirror.js', (route) => {
      asked += 1;
      return broken ? route.abort() : route.fallback();
    });
    await r.visitOwn(`${server.url}editor?lang=${l.lang}#local=${LOCAL}`);
    await area.waitFor({ timeout: WAIT });
    const w = await r.words();
    assert.equal(await status.textContent(), w.missing);
    assert.equal(await page.getByLabel(w.editing, { exact: true }).count(), 1, 'a box without a name');
    assert.equal(await it('keys').textContent(), w.keys_plain, 'keys that do nothing here');
    assert.ok((await area.inputValue()).length > 0);
    await page.locator('[data-state=on]').waitFor({ timeout: WAIT });
    assert.ok(await overflow(page) <= 0);
    await accessible(page, `${l.lang} /editor without CodeMirror`);
    await r.shot(`uncoloured-${viewport.width}`);
    await area.fill('let a = 1;\na + 41');
    await area.press('ControlOrMeta+Enter');
    await line('result', '= 42');
    // A fault of the run takes the cursor to its place.
    await area.fill(`let a = 1;${'\n'.repeat(60)}  nope(a)`);
    await act('run').click();
    await line('error', 'nope');
    await page.waitForFunction(() => document.activeElement.matches('textarea') && document.activeElement.selectionStart === 'let a = 1;'.length + 62, null, { timeout: WAIT });
    assert.ok(await area.evaluate((el) => el.scrollTop) > 0, 'the fault is out of sight');
    await area.fill('1 +');
    await act('run').click();
    await line('error', /./);
    // It is saved under its name, opened again, and kept over a reload.
    const named = `plain-${viewport.width}.rhai`;
    await area.fill('print("plain");');
    await it('name').fill(named);
    await area.press('ControlOrMeta+s');
    await line('log', named);
    await it('pick').selectOption('example:count.rhai');
    assert.match(await area.inputValue(), /count/);
    await it('pick').selectOption(`file:${named}`);
    await page.waitForFunction(() => document.querySelector('textarea').value === 'print("plain");', null, { timeout: WAIT });
    await area.fill('let kept = 7;\nkept');
    await r.visitOwn(page.url());
    await area.waitFor({ timeout: WAIT });
    assert.equal(await area.inputValue(), 'let kept = 7;\nkept');
    assert.equal(await it('name').inputValue(), named);
    // Unsaved text is replaced only when the reader says so, here as well.
    await it('pick').selectOption('example:count.rhai');
    await it('question').waitFor();
    await act('keep').click();
    assert.ok(await area.evaluate((el) => el === document.activeElement));
    await filled(`uncoloured-full-${viewport.width}`);
    // Asked again in vain; the text can be written meanwhile, and then goes on in colour.
    const was = asked;
    await it('again').click();
    await until(async () => asked === was + 1 && await status.textContent() === w.missing, 'a second try');
    await area.fill('let kept = 8;\nkept');
    await area.evaluate((el) => el.setSelectionRange(3, 3));
    // The keyboard goes along from the box, and stays with whoever writes something else.
    const elsewhere = viewport !== DESK;
    if (elsewhere) await it('local').focus();
    broken = false;
    // Two presses before it is there bring it once.
    await it('again').evaluate((el) => { el.click(); el.click(); });
    await page.locator('.cm-line .tok-keyword').first().waitFor({ timeout: WAIT });
    const now = await page.evaluate(() => {
      const { state, hasFocus } = document.querySelector('[data-rhai-editor]').editor;
      return [state.doc.toString(), state.selection.main.head, hasFocus, document.querySelectorAll('.cm-editor, [data-rhai-editor] textarea').length];
    });
    assert.deepEqual(now, ['let kept = 8;\nkept', 3, !elsewhere, 1]);
    if (elsewhere) {
      assert.ok(await it('local').evaluate((el) => el === document.activeElement), 'the keyboard was taken from a token');
      await page.locator('.cm-content').focus();
    }
    assert.ok(await missing.isHidden());
    assert.equal(await it('keys').textContent(), w.keys);
    assert.equal(await it('name').inputValue(), named);
    await page.locator('[data-state=on]').waitFor({ timeout: WAIT });
    await page.keyboard.press('ControlOrMeta+Enter');
    await line('result', '= 8');
    await filled(`coloured-full-${viewport.width}`);
    await page.unroute('**/editor/codemirror.js');
    await page.evaluate(() => sessionStorage.clear());
    await r.visitOwn('about:blank');
  }
}

/** The connection breaks while a script is written and a scan is followed: the page says so, tries again
    after a pause that grows, and goes on by itself once the server is back. */
async function broken(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  let down = false;
  let line;
  await page.routeWebSocket(/\/live$/, (route) => {
    line = route;
    if (down) route.close();
    else route.connectToServer();
  });
  const away = async (w, off) => {
    down = true;
    await line.close();
    for (const n of [1, 2]) await said('link', 'error', w.connection.lost.replace('{n}', n));
    await off();
    down = false;
    await said('link', 'on');
    // It stood again, so the next pause is the shortest.
    await line.close();
    await said('link', 'error', w.connection.lost.replace('{n}', 1));
    await said('link', 'on');
  };
  await r.visitOwn(`${server.url}editor?lang=${l.lang}#local=${LOCAL}`);
  await said('link', 'on');
  await page.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('6 * 7');
  await away(await r.words(), async () => assert.ok(await act('run').isDisabled(), 'run without a server'));
  assert.equal(await page.locator('.cm-line').textContent(), '6 * 7');
  await act('run').click();
  await page.locator('[data-line=result]', { hasText: '= 42' }).waitFor({ timeout: WAIT });

  const job = scan.add({}, [open('192.0.2.7', 80)]);
  const w = await r.go(server, `&remote=masscan&job=${job.view.id}`);
  await found(r, 1);
  await away(w, async () => { scan.tell(job, [open('192.0.2.7', 81)]); });
  await found(r, 2);
  scan.end(job);
  await said('follow', 'over', w.over);
}

/** A browser that lets no page store anything: /editor and /console work, and what is typed stays
    as long as the page does. */
async function unkept(r, l, { server }) {
  const { page, it, act, said } = r;
  await page.addInitScript(NO_STORAGE);
  const dark = () => page.evaluate(() => document.documentElement.classList.contains('dark'));
  for (const colorScheme of ['dark', 'light']) {
    await page.emulateMedia({ colorScheme });
    await r.visitOwn(`${server.url}editor?lang=${l.lang}#local=${LOCAL}`);
    assert.equal(await dark(), colorScheme === 'dark');
    await said('link', 'on');
    await page.locator('.cm-content').click();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('6 * 7');
    await act('run').click();
    await page.locator('[data-line=result]', { hasText: '= 42' }).waitFor({ timeout: WAIT });
    await it('name').fill('unkept.rhai');
    await act('save').click();
    await page.locator('[data-line=log]', { hasText: 'unkept.rhai' }).waitFor({ timeout: WAIT });
    await it('theme-toggle').click();
    assert.equal(await dark(), colorScheme !== 'dark', 'the button of the look does nothing');

    const w = await r.go(server);
    assert.equal(await dark(), colorScheme === 'dark');
    assert.equal(new URL(page.url()).hash, '', 'the token stands in the address');
    await said('engagement', 'valid');
    await r.set('ports', '443');
    await act('plan').click();
    await it('answer').locator('[data-fact=transmits]').first().waitFor({ timeout: WAIT });
    // A form that is made anew has what was typed.
    await it('remote').selectOption('away');
    await it('remote').selectOption('masscan');
    assert.equal(await it('new').locator('[data-field=ports]').inputValue(), '443');
    await it('tab', 'operations').click();
    await it('entry', 'tools').locator('summary').first().click();
    await it('entry', 'tools').locator('form [type=submit]').click();
    await it('entry', 'tools').locator('[data-entry]').first().waitFor({ timeout: WAIT });
    // A token typed by hand is used, and one that is wrong is said to be.
    await it('local').fill('of-an-earlier-start');
    await it('local').press('Tab');
    await said('token', 'stale', w.stale.replaceAll('`', ''));
    await it('local').fill(LOCAL);
    await it('local').press('Tab');
    await page.locator('[data-said=token][data-kind=good]').waitFor({ state: 'attached', timeout: WAIT });
  }
}

/** The parts share no server, so they can run side by side. */
export const consoles = [scans, others, modes, switched, compares, undrawn, heads, asked, scriptless, typed, written, uncoloured, operations, decided, agents, unoffered, laboratory, manager, late, silence, strange, broken, unkept, phone, desk, deskStrange, deskHanded, closed].map((part) => {
  const run = async (browser, l, env) => {
    if (!env.console) return;
    const place = [closed, laboratory, switched, modes, deskHanded].includes(part) ? null : await whole();
    // Chrome has its WebMCP behind this flag, the pinned browser of CI (153) as well.
    const own = [agents, unoffered, laboratory].includes(part) ? await launch(browser.browserType(), ['--enable-blink-features=WebMCP']) : browser;
    const r = await reader(own, l, [phone, desk, deskHanded].includes(part) ? PHONE : {}, env);
    try {
      await part(r, l, place);
      // A server that was killed, or one that refuses, makes the browser itself write a line.
      await r.close(`${l.lang} console ${part.name}`, /Failed to load resource|WebSocket connection to/);
    } finally {
      if (own !== browser) await own.close();
      place?.end();
    }
  };
  Object.defineProperty(run, 'name', { value: `console-${part.name}` });
  return run;
});
