// The console of `weapon serve` in a real browser: a real weapon with real configurations, and a
// scanner that answers with a record of the real one (tests/scanner.mjs).

import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { accessible, open as browse, overflow, PHONE, WAIT } from './site-suite.mjs';
import { banner, log, open, progress, scanner } from './scanner.mjs';
import { grant, joined, library, weapon } from './weapon-server.mjs';

const LOCAL = 'e2elocal';
const VALID = '2999-01-01T00:00:00Z';
const HOSTILE = '<img src=x onerror="window.hit=1"><b>bold</b>';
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
    it,
    act: (name) => it('act', name),
    said: (name, kind, text) => page.locator(`[data-said=${name}]${kind ? `[data-kind=${kind}]` : ''}:visible`, text ? { hasText: text } : {}).first().waitFor({ timeout: WAIT })
      .catch(async () => assert.fail(`${name} never says ${kind}: ${text}; it says ${await page.locator(`[data-said=${name}]`).allTextContents()}`)),
    words,
    async go(server, query = '', local = LOCAL) {
      await view.visitOwn('about:blank');
      await view.visitOwn(`${server.url}console?lang=${l.lang}${query}${local ? `#local=${local}` : ''}`);
      await page.locator('[data-said=link][data-kind=on]').waitFor({ timeout: WAIT });
      return words();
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
async function whole(allow = Object.values(TOOLS)) {
  const scan = await scanner();
  const server = await weapon({ local: LOCAL, config: (dir) => {
    writeFileSync(join(dir, 'engagement.toml'), grant(VALID));
    return `engagement = '${join(dir, 'engagement.toml')}'\n${library(dir, GROUPS)}${joined('masscan', scan.url, allow)}\n${joined('away', 'http://127.0.0.1:9/mcp', [])}`;
  } });
  return { scan, server, end() { server.end(); scan.close(); } };
}

/** From a missing token to the end of a scan that lost its server on the way. */
async function scans(r, l, { scan, server }) {
  const { page, it, act, said } = r;
  // Without the token the page says how to get one, and with an old one that it is old.
  let w = await r.go(server, '', '');
  await said('token', 'missing', w.no_token);
  await it('local').fill('of-an-earlier-start');
  await it('local').press('Tab');
  await said('token', 'stale', w.stale);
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
  assert.equal(await act('start').count(), 0);
  await r.set('targets', '');
  await act('plan').click();
  await said('answer', 'error', 'targets');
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
  assert.equal(await it('watch').locator('[data-detail] [data-fact=untrusted_text]').textContent(), HOSTILE);
  assert.equal(await page.locator('[data-console] img, [data-console] b').count(), 0);
  assert.equal(await page.evaluate(() => window.hit), undefined);
  assert.equal(await it('progress').locator('[data-fact=percent]').textContent(), '50');
  assert.equal(await it('counts').textContent(), w.two_counts);
  assert.equal(await r.warnings(), 1, 'one warning beside the text of a stranger');
  await page.locator('[data-kind=log]').waitFor();
  await ended(r, w.states.running);
  await accessible(page, `${l.lang} /console, following`);
  await r.shot('desktop');

  // Twelve thousand records, and the server dies in the middle: nothing is lost, nothing twice.
  const many = Array.from({ length: 12000 }, (_, i) => open(`192.0.2.${i % 250}`, i));
  scan.tell(job, many.slice(0, 5000));
  await until(async () => await rows(r) > 500, 'the first pages');
  await server.restart();
  await said('follow', 'waiting', w.resumes);
  scan.tell(job, many.slice(5000));
  await found(r, 12002);
  assert.ok(await page.locator('[data-table=records] tr[data-at]').count() < 40, 'every record is drawn');
  const filter = it('watch').locator('[data-filter]');
  for (const text of ['192.0.2.249', 'BOLD']) {
    await filter.fill(text);
    await found(r, job.events.filter((one) => one.type === 'record' && JSON.stringify(one.data).toLowerCase().includes(text.toLowerCase())).length);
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
  await act('stop-no').click();
  assert.ok(!scan.calls.includes(TOOLS.stop));
  await act('stop').click();
  await act('stop-yes').click();
  await said('stop', 'done', w.stopping);
  assert.ok(scan.calls.includes(TOOLS.stop));
  await ended(r, w.states.running);
  await said('follow', 'following');
  scan.end(job, 'cancelled', 'cancelled', true);
  await said('follow', 'over', w.over);
  await ended(r, w.ends.cancelled);
  await ended(r, w.end_partial);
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
  assert.equal(await line(other).locator('[data-fact=ports]').textContent(), HOSTILE);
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
  }
  await act('connect').click();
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
  await choose('after', before);
  await act('compare').click();
  await said('compare', 'error', 'same job');
  await choose('after', after);
  const drawn = async () => {
    await act('compare').click();
    await page.waitForFunction(() => document.querySelector('[data-graph]')?._cy?.nodes().length === 6, null, { timeout: WAIT });
  };
  await drawn();
  const count = (name) => page.locator(`[data-table=${name}] table`).getAttribute('aria-rowcount');
  await until(async () => await count('opened') === '6' && await count('closed') === '2', 'five opened, one closed');
  const groups = it('groups').locator('tbody tr');
  assert.equal(await groups.count(), 2);
  assert.ok((await groups.first().textContent()).includes(HOSTILE));
  assert.equal(await page.locator('[data-console] img, [data-console] b').count(), 0);
  for (const name of ['in', 'out', 'fit']) await act(name).click();
  assert.equal(await r.warnings(), 1, 'one warning above the groups');
  await accessible(page, `${l.lang} /console, compared`);
  await r.shot('compare', true, drawn);
  // The same again: the drawing's files are here already. Then what cannot be told, in words.
  const real = await (await page.request.post(`${server.url}compare`, { headers: { authorization: `Bearer ${LOCAL}` }, data: { remote: 'masscan', before: before.view.id, after: after.view.id } })).json();
  const told = (change) => page.route('**/compare', (route) => route.fulfill({ json: { ...real, ...change } }), { times: 1 });
  await told({ groups: [{ ...real.groups[0], hosts: Array.from({ length: 90 }, (_, i) => `192.0.2.${i}`) }], caveats: ['one', 'two'], closed: [{ odd: 1 }] });
  await act('compare').click();
  await it('crowded').waitFor();
  assert.equal(await it('caveats').locator('li').count(), 2);
  await told({ groups: [], not_grouped: 'why' });
  await act('compare').click();
  await it('ungrouped').waitFor();
  assert.equal(await r.warnings(), 0);
  await choose('before', after);
  await choose('after', empty);
  await act('compare').click();
  await it('none').waitFor();
  assert.equal(await it('grouped').textContent(), w.groups_none);
  await r.go(server, '&view=compare&before=20260101000000-000000000000');
  await until(async () => (await it('before').inputValue()).endsWith('000000000000'), 'a job older than the list');
}

/** Every operation is a form made from its schema, and so is every tool of a joined server. */
async function operations(r, l, { scan, server }) {
  const { page, it, said } = r;
  const w = await r.go(server);
  await it('tab', 'operations').click();
  assert.equal(new URL(page.url()).searchParams.get('view'), 'operations');
  const { paths } = await (await page.request.get(`${server.url}openapi.json`)).json();
  const { operations: names } = await (await page.request.get(server.url)).json();
  const entry = (name) => it('entry', name);
  const top = await page.locator('[data-view=operations] > details').evaluateAll((all) => all.map((one) => one.dataset.entry));
  assert.deepEqual(top.map((name) => `/${name}`), names);
  for (const name of top) {
    await entry(name).locator('summary').first().click();
    await entry(name).locator('form').waitFor();
    const { schema } = paths[`/${name}`].post.requestBody.content['application/json'];
    const leaves = (of) => Object.entries(of.properties).flatMap(([key, one]) => (one.properties ? leaves(one) : [key]));
    const wanted = leaves(schema).filter((key) => name !== 'scan' || key !== 'plan');
    const shown = await entry(name).locator('[data-field]').evaluateAll((all) => all.map((one) => one.dataset.field));
    assert.deepEqual(shown.sort(), wanted.sort(), `the form of ${name}`);
    assert.ok((await entry(name).locator('p').first().textContent()).startsWith(w.asks[name]));
  }
  const send = (name, act = 'send') => entry(name).locator(`[data-act=${act}]`).first().click();
  const answer = (name, text) => entry(name).locator('pre', { hasText: text }).first().waitFor({ timeout: WAIT });
  await send('engagement');
  await answer('engagement', '"state"');
  assert.equal(await entry('engagement').locator('[data-untrusted]').count(), 0, 'weapon itself is trusted');
  await send('jobs');
  await answer('jobs', '"more"');
  assert.equal(await entry('jobs').locator('[data-untrusted]').count(), 1);
  await entry('library').locator('[data-field=questions]').fill('[');
  await send('library');
  await entry('library').locator('[data-said=answer][data-kind=error]', { hasText: 'questions' }).waitFor();
  // An operation that sends packets only plans at first, here as well.
  const before = started(scan);
  await send('scan', 'plan');
  await entry('scan').locator('[data-act=start]').click();
  await answer('scan', '"id"');
  assert.equal(started(scan), before + 1);
  scan.end(scan.jobs[0]);
  // The tools of the joined server: one that reads runs, one that sends packets does not.
  await send('tools');
  await entry('masscan_scan_run').waitFor();
  await entry('masscan_jobs_list').locator('summary').click();
  await entry('masscan_jobs_list').locator('[data-field=limit]').fill('1');
  await send('masscan_jobs_list');
  await answer('masscan_jobs_list', '"next"');
  await entry('masscan_scan_run').locator('summary').click();
  await entry('masscan_scan_run').locator('[data-closed]').waitFor();
  // The plan has every kind of field there is.
  await entry('masscan_scan_plan').locator('summary').click();
  await entry('masscan_scan_plan').locator('select').first().waitFor();
  await accessible(page, `${l.lang} /console, operations`);
  await r.shot('operations', false);
}

/** A link that says nothing is dead, and a job that fails again and again is left alone. */
async function silence(r, l, { scan, server }) {
  const { page, it, said } = r;
  let mute = false;
  await page.routeWebSocket(/\/live$/, (ws) => {
    const to = ws.connectToServer();
    to.onMessage((text) => { if (!mute) ws.send(text); });
  });
  await page.clock.install();
  const job = scan.add({}, [open('192.0.2.7', 80)]);
  const w = await r.go(server, `&remote=masscan&job=${job.view.id}`);
  await found(r, 1);
  mute = true;
  scan.tell(job, [open('192.0.2.7', 81)]);
  await page.waitForTimeout(500);
  mute = false;
  await page.clock.fastForward(31_000);
  await found(r, 2);
  scan.state.failing = 9;
  await said('follow', 'error', w.again.split('{')[0]);
  await until(async () => {
    // Only the pause after an error is skipped; an answer that is under way is waited for.
    if (await page.locator('[data-said=follow][data-kind=error]').count()) await page.clock.fastForward(29_000);
    return await it('watch').locator('[data-act=unfollow]:visible').count() === 0;
  }, 'the job is left alone');
  await said('follow', 'error', 'no job');
  scan.state.failing = 0;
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
  const odd = { type: 'object', required: ['x'], properties: { x: { type: 'string' }, y: { type: 'integer', description: 'A number' } } };
  const extra = [{ name: 'mystery', about: 'Nobody described it', effect: 'odd', input: odd }, { name: 'bare', about: 'It asks for nothing', effect: 'read', input: { type: 'object' } }];
  await page.routeWebSocket(/\/live$/, (route) => {
    ws = route;
    const to = route.connectToServer();
    route.onMessage((text) => { asked = JSON.parse(text); to.send(text); });
    to.onMessage((text) => {
      const frame = JSON.parse(text);
      if (frame.type === 'hello') {
        frame.operations.push(...extra);
        frame.scanners[0].places.progress.percent = null;
      }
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

  // A form without words or an example, and one that asks for nothing at all.
  await it('tab', 'operations').click();
  await it('entry', 'mystery').locator('summary').click();
  await it('entry', 'mystery').locator('[data-field=x]').fill('1');
  await answers('mystery', '"said"');
  await it('entry', 'mystery').locator('[data-act=send]').click();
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
  assert.ok((await it('watch').locator('[data-beside]').textContent()).includes(w.columns.untrusted_text));
  await shaded(true);
  await box.evaluate((el) => el.scrollTo(el.scrollWidth, 0));
  await shaded(false);
  await box.evaluate((el) => el.scrollTo(0, 0));
  await shaded(true);
  await box.locator('tr[data-at="2"]').click();
  assert.equal(await it('detail').locator('[data-fact=untrusted_text]').first().textContent(), HOSTILE);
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

/** The parts share no server, so they can run side by side. */
export const consoles = [scans, others, compares, operations, silence, strange, phone, closed].map((part) => {
  const run = async (browser, l, env) => {
    if (!env.console) return;
    const place = part === closed ? null : await whole();
    const r = await reader(browser, l, part === phone ? PHONE : {}, env);
    try {
      await part(r, l, place);
      // A server that was killed, or one that refuses, makes the browser itself write a line.
      await r.close(`${l.lang} console ${part.name}`, /Failed to load resource|WebSocket connection to/);
    } finally {
      place?.end();
    }
  };
  Object.defineProperty(run, 'name', { value: `console-${part.name}` });
  return run;
});
