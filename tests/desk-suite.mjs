// The cases of `weapon serve` on its own page, in a real browser over a real server: a constructed
// case from its first document to the report, by the forms and links a reader has, and what the page
// says when something is missing, refused or broken.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { appendFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DEVICE, simulated } from './manager-simulated.mjs';
import { accessible, overflow, WAIT } from './site-suite.mjs';
import { weapon } from './weapon-server.mjs';

const TITLE = 'One payment provider';
const CONTRACT = 'Example Pay Ltd processes all card payments of the shop.\nEither side may end the contract with 30 days notice.\n';
const LOG = `id,at,actor\n${Array.from({ length: 230 }, (_, i) => `${i + 1},2026-05-01T10:00:00Z,anna`).join('\n')}\n`;

/** What a reader does on the page, and the same operations over HTTP for what is not looked at. */
function hands(r, server) {
  const { page, it } = r;
  const part = (name) => page.locator(`[data-part=${name}]`);
  const idle = () => page.locator('[data-opened]:not([aria-busy]) [data-said=case][data-kind=done]').waitFor({ timeout: WAIT, state: 'attached' });
  return {
    idle,
    async op(name, input, token = r.token) {
      const answer = await page.request.post(`${server.url}${name}`, { data: input, headers: { authorization: `Bearer ${token}` } });
      const told = await answer.json();
      assert.ok(answer.ok(), `${name}: ${told.error}`);
      return told;
    },
    part: async (name) => {
      await part(name).click();
      await idle();
      assert.equal(await part(name).getAttribute('aria-current'), 'page');
      assert.equal(new URL(page.url()).searchParams.get('part'), name);
    },
    fold: async (name, within = page) => {
      await within.locator(`[data-fold=${name}] > summary`).first().click();
      const own = within.locator(`[data-fold=${name}]`).first();
      await own.locator('> div > *').first().waitFor({ timeout: WAIT });
      return own;
    },
    /** Fills a form by the names of its fields and sends it, with the second press a change needs. */
    async send(form, values) {
      for (const [name, value] of Object.entries(values)) {
        const field = form.locator(`[data-field=${name}]`);
        const kind = await field.evaluate((el) => (el.type === 'checkbox' || el.type === 'file' ? el.type : el.localName));
        if (kind === 'checkbox') await field.setChecked(value);
        else if (kind === 'file') await field.setInputFiles(value);
        else if (kind === 'select') await field.selectOption(value);
        else await field.fill(value);
      }
      await form.locator('[data-act=send]').click();
      await form.locator('[data-act=sure]').click();
    },
    to: (place, within = '') => page.locator(`[data-body] ${within} [data-to="${place}"]`).first(),
    statement: (id) => it('statement', id),
  };
}

/** From an empty server to the report, on a phone, by the page alone. */
export async function desk(r, l, { server }) {
  const { page, it, said, until } = r;
  const { idle, part, fold, send, to, statement } = hands(r, server);
  const words = (await r.go(server));
  const [w, told] = [words.desk, words.case];
  await it('tab', 'cases').click();
  await said('cases', 'done', w.cases_none);
  // The services come from the server with their steps, in the language of the page.
  const supplier = await fold('critical-supplier');
  await supplier.locator('ol li').nth(3).waitFor({ timeout: WAIT });

  await send(await fold('open'), { title: TITLE, question: 'What stops when the provider fails?', client: 'Example Ltd', service: 'critical-supplier', synthetic: true });
  await said('cases', 'done', w.counted.replace('{n}', '1'));
  await idle();
  assert.equal(await page.locator('[data-opened] [data-title]').textContent(), TITLE);
  assert.equal(await page.locator('[data-opened] [data-synthetic]').textContent(), w.synthetic);
  assert.equal(await page.locator('[data-opened] [data-end]').textContent(), told.ends.open);
  const steps = await page.locator('[data-step]').evaluateAll((all) => all.map((one) => one.dataset.done));
  assert.ok(steps.length > 3 && steps.every((done) => done === 'false'), String(steps));
  assert.equal(await it('lacks').textContent(), told.lacks['a confirmed decision']);
  for (const [name, none] of [['timeline', w.timeline_none], ['relations', w.relations_none], ['statements', w.none], ['artifacts', w.artifacts_none], ['runs', w.runs_none]]) {
    await part(name);
    assert.ok((await page.locator('[data-body] [data-none]').textContent()) === none, name);
  }

  // A file brings its name and type; a text needs both written.
  await part('artifacts');
  let form = await fold('add');
  await form.locator('[data-field=base64]').setInputFiles({ name: 'contract.txt', mimeType: 'text/plain', buffer: Buffer.from(CONTRACT) });
  assert.deepEqual([await form.locator('[data-field=name]').inputValue(), await form.locator('[data-field=media]').inputValue()], ['contract.txt', 'text/plain']);
  // Taken back, it is gone; what it had filled in stays for the next one.
  await form.locator('[data-field=base64]').setInputFiles([]);
  await send(form, { base64: { name: 'contract.txt', mimeType: 'text/plain', buffer: Buffer.from(CONTRACT) }, source: 'the client' });
  await page.locator('[data-viewer=a1]').waitFor({ timeout: WAIT });
  await idle();
  assert.deepEqual(await page.locator('[data-line]').evaluateAll((all) => all.map((one) => one.dataset.line)), ['a1#L1', 'a1#L2']);
  form = await fold('add');
  assert.equal(await form.locator('[data-field=source]').inputValue(), '', 'what was sent stays in the form');
  await send(form, { name: 'log.csv', media: 'text/csv', source: 'the client', text: LOG });
  await page.locator('[data-viewer=a2]').waitFor({ timeout: WAIT });
  await idle();
  await send(await fold('read', it('artifact', 'a2')), { reader: 'table' });
  await it('run', 'x1').waitFor({ timeout: WAIT });
  await idle();
  assert.equal(await it('run', 'x1').getAttribute('data-whole'), 'true');

  // From a line of the material to a statement about it, in a form with the facts of its kind only.
  await part('artifacts');
  await to('a1', '[data-artifact=a1] > div').click();
  await page.locator('[data-viewer=a1]').waitFor({ timeout: WAIT });
  await idle();
  await to('a1#L1', '[data-line]').click();
  await page.locator('[data-line="a1#L1"][data-here]').waitFor({ timeout: WAIT });
  await idle();
  const state = async (kind, values) => {
    const place = it('fold', 'state');
    const marked = () => page.locator('[data-statement].border-s-brand').evaluateAll((all) => all.map((one) => one.dataset.statement).join());
    const before = await marked();
    if (!await place.evaluate((el) => el.open)) await place.locator('summary').first().click();
    await place.locator('[data-kind]').first().selectOption(kind);
    await send(place, values);
    await until(async () => ![before, ''].includes(await marked()), `${kind} is stated`);
    await idle();
  };
  await page.locator('[data-viewer] [data-to="a1#L1"]').last().click();
  await until(async () => new URL(page.url()).searchParams.get('part') === 'statements', 'the form of a statement');
  await idle();
  const about = it('fold', 'state');
  await about.locator('[data-kind]').first().selectOption('entity');
  assert.equal(await about.locator('[data-field=supports]').inputValue(), 'a1#L1');
  assert.deepEqual(await about.locator('[data-field]').evaluateAll((all) => all.map((one) => one.dataset.field).sort()),
    ['by', 'contradicts', 'identifier', 'jurisdiction', 'owner', 'replaces', 'scheme', 'supports', 'text', 'type', 'valid_from', 'valid_to'].sort());
  assert.equal(await about.locator('[data-field=type] option[value=company]').textContent(), told.values.company);
  await about.locator('[data-kind]').first().selectOption('');
  assert.equal(await about.locator('form').count(), 0);
  await state('entity', { text: 'Online shop', by: 'an analyst', type: 'service' });
  await state('entity', { text: r.hostile[0], type: 'company', supports: 'a1#L1' });
  assert.ok((await statement('e2').textContent()).includes(r.hostile[1]));
  assert.equal(await page.evaluate(() => window.hit), undefined);
  await r.straight();
  await state('entity', { text: 'Example Bank, which takes over the card payments of the shop one day', type: 'company', supports: 'a1' });
  await state('relation', { text: 'The shop depends on it', from: 'e1', to: 'e2', relation: 'depends_on', standing: 'asserted', basis: 'document', supports: 'a1#L1' });
  await state('relation', { text: 'The bank may replace it', from: 'e3', to: 'e2', relation: 'replaces', standing: 'candidate', basis: 'document', supports: 'a1#L2' });
  await state('event', { text: 'Anna logged in', at: '2026-05-01T10:00:00Z', actor: 'anna', supports: 'a2#L2', contradicts: 'a2#L3' });
  assert.equal(await about.locator('[data-field=by]').count(), 0, 'the form is closed after it was sent');
  // What is not known needs no place, and the form does not ask for one.
  await state('question', { text: 'Would the change work?' });

  // A review offers only the ways there are. What was judged for good offers none.
  form = await fold('review', statement('e1'));
  assert.deepEqual(await form.locator('[data-field=to] option').evaluateAll((all) => all.map((one) => one.value)), ['', 'confirmed', 'undecided', 'rejected']);
  assert.equal(await form.locator('[data-field=by]').inputValue(), 'an analyst', 'the name stays for the next form');
  await send(form, { to: 'confirmed', by: 'a reviewer', why: 'The contract says so', supports: 'a1#L1' });
  await statement('e1').getByText(told.states.confirmed).first().waitFor({ timeout: WAIT });
  await idle();
  assert.equal(await statement('e1').locator('[data-fold=review]').count(), 0);
  // A correction names the old statement, and each leads to the other.
  await state('entity', { text: 'The online shop', type: 'service', replaces: 'e1', supports: 'a1#L1' });
  assert.ok((await statement('e1').textContent()).includes(w.replaced_by));
  assert.equal(await statement('e1').locator('[data-fold=review]').count(), 0);
  await it('only').selectOption('decision');
  await page.locator('[data-body] [data-none]').waitFor();
  await it('only').selectOption('draft');
  assert.equal(await page.locator('[data-statement]').count(), 7);

  await part('timeline');
  assert.equal(await it('event').count(), 1);
  await it('event', 't1').locator('[data-to="a2#L2"]').click();
  await page.locator('[data-line="a2#L2"][data-here]').waitFor({ timeout: WAIT });
  await idle();

  // Every relation is drawn, also between entities whose ids look like those of the drawing's lines.
  await part('relations');
  await page.waitForFunction(() => document.querySelector('[data-graph]')?._cy?.edges().length === 2, null, { timeout: WAIT });
  assert.deepEqual(await page.evaluate(() => document.querySelector('[data-graph]')._cy.edges().map((e) => [e.data('source'), e.data('target'), e.style('line-style')])),
    [['e1', 'e2', 'solid'], ['e3', 'e2', 'dotted']]);
  await accessible(page, `${l.lang} /console, the relations of a case`);
  await r.shot('case-relations');

  await part('runs');
  await send(await fold('source'), { source: 'a company register', asked: 'company 00000000', outcome: 'unavailable' });
  await it('run', 'x2').waitFor({ timeout: WAIT });
  await idle();
  assert.equal(await it('run', 'x2').getAttribute('data-whole'), 'false');
  assert.equal(await it('together').textContent(), told.outcomes.partial.together);
  await accessible(page, `${l.lang} /console, the runs of a case`);

  // The report as a client reads it, to look at, to take along and to keep.
  await part('report');
  const text = await page.locator('[data-body] pre').textContent();
  assert.ok(text.startsWith(`# ${TITLE}`), text.slice(0, 80));
  for (const [name, holds] of [['report.md', TITLE], ['manifest.json', '"weapon-case-report"']]) {
    const [file] = await Promise.all([page.waitForEvent('download'), it('file', name).click()]);
    assert.match(file.suggestedFilename(), new RegExp(`^c-.*-${name.replace('.', '\\.')}$`));
    assert.ok(readFileSync(await file.path(), 'utf8').includes(holds), name);
  }
  await it('act', 'keep').click();
  await page.locator('[data-viewer]').getByText('report.md').waitFor({ timeout: WAIT });
  await idle();

  for (const name of ['overview', 'statements', 'timeline', 'artifacts', 'report']) {
    await part(name);
    assert.ok(await overflow(page) <= 0, `${name} is wider than a phone`);
    await accessible(page, `${l.lang} /console, ${name} of a case`);
    await r.shot(`case-${name}`);
  }

  // The other language and a new load show the same place.
  await part('statements');
  await to('a1#L2').click();
  await page.locator('[data-here]').waitFor({ timeout: WAIT });
  await idle();
  const other = l.lang === 'cs' ? 'en' : 'cs';
  const there = await page.locator(`[data-lang][lang=${other}]`).evaluate((a) => a.href);
  assert.ok(there.includes('at=a1%23L2'), there);
  await r.visitOwn(there); // not pressed: the counts of the lines that ran go with the page
  await page.locator('[data-line="a1#L2"][data-here]').waitFor({ timeout: WAIT });
  await idle();
  assert.equal(await page.locator('[data-part=runs]').textContent(), (await r.words()).desk.runs);

  // Deleting asks for the title, and then the case is nowhere.
  await part('overview');
  form = await fold('forget');
  await send(form, { title: 'Another one' });
  await form.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
  await send(form, { title: TITLE });
  await said('cases', 'done', (await r.words()).desk.cases_none);
  assert.ok(await it('opened').isHidden());
  assert.equal(new URL(page.url()).searchParams.get('case'), null);
  await registers(r, other, { server });
}

/** A service that names its registers: the case offers them, counts the people asked and refuses what no case keeps. */
async function registers(r, lang, { server }) {
  const { page, it, said } = r;
  const { idle, part, fold, send } = hands(r, server);
  const { desk: w, case: told } = await r.words();
  const service = await fold('before-marriage');
  const entry = service.locator('[data-register=insolvency]');
  await entry.waitFor({ timeout: WAIT });
  const text = await entry.textContent();
  for (const wanted of [w.access.anyone, w.shows, w.hides, w.after]) assert.ok(text.includes(wanted), `${wanted}: ${text}`);
  await send(await fold('open'), { title: 'Before a wedding', question: 'What does each bring in?', client: 'Both of them', service: 'before-marriage', synthetic: true });
  await said('cases', 'done', w.counted.replace('{n}', '1'));
  await idle();
  const state = (id) => page.locator(`[data-body] [data-register=${id}]`);
  assert.equal(await state('insolvency').getAttribute('data-done'), 'false');
  assert.ok((await state('criminal').textContent()).includes(w.access.shown));
  const name = { en: 'Insolvency register', cs: 'Insolvenční rejstřík' }[lang];
  for (const [i, asked] of ['the first of them', 'the second of them'].entries()) {
    await part('runs');
    const form = await fold('source');
    const offered = await page.locator('#registers option').evaluateAll((all) => all.map((one) => one.value));
    assert.ok(offered.includes(name) && !offered.some((one) => /criminal|trest/i.test(one)), String(offered));
    assert.equal(await form.locator('[data-field=source]').getAttribute('list'), 'registers');
    await send(form, { source: name, asked, outcome: 'unavailable' });
    await it('run', `x${i + 1}`).waitFor({ timeout: WAIT });
    await idle();
    await part('overview');
    // Asked about one of the two is not asked.
    assert.equal(await state('insolvency').getAttribute('data-done'), String(i === 1));
  }
  assert.ok((await state('insolvency').textContent()).includes(told.outcomes.unavailable.word));
  assert.ok(await overflow(page) <= 0, 'the registers are wider than a phone');
  // A long badge takes a line of its own and leaves the name whole.
  const narrow = await page.locator('[data-body] [data-register]').evaluateAll((all) => all.filter((li) => li.children[1].getBoundingClientRect().width < 120).map((li) => li.dataset.register));
  assert.deepEqual(narrow, [], 'a name is squeezed beside its badge');
  await accessible(page, `${lang} /console, the registers of a case`);
  await r.shot('case-registers');
  await part('runs');
  const form = await fold('source');
  await send(form, { source: 'criminal', asked: 'the first of them', outcome: 'unavailable' });
  await form.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
  await part('overview');
  await send(await fold('forget'), { title: 'Before a wedding' });
  await said('cases', 'done', w.cases_none);
}

/** The way of the material: handed over, signed by a witness and by the recipient, and exported, by an agent for a person. */
export async function deskHanded(r, l) {
  const { page, it } = r;
  const [ann, bot] = ['ann_'.repeat(9), 'bot_'.repeat(9)];
  Object.assign(process.env, { WEAPON_E2E_ANN: ann, WEAPON_E2E_BOT: bot });
  // Another machine, as far as a test has one: weapon starts nothing that lies in the tree it examines.
  const far = mkdtempSync(join(tmpdir(), 'weapon-far-'));
  const server = await weapon({ local: r.token, config: () => {
    const [key, client] = ['key', 'client'].map((name) => {
      execFileSync('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-C', '', '-f', join(far, name)]);
      return readFileSync(join(far, `${name}.pub`), 'utf8').trim();
    });
    // It stands for a program that reaches another machine: that one signs, and may refuse.
    writeFileSync(join(far, 'witness'), `#!/bin/sh
cd '${far}' || exit 1
cat > asked
[ -e away ] && { echo 'nobody is there' >&2; exit 1; }
rm -f asked.sig
ssh-keygen -q -Y sign -n weapon-checkpoint -f key asked 2>/dev/null
cat asked asked.sig
`);
    chmodSync(join(far, 'witness'), 0o755);
    mkdirSync(join(far, 'intake'));
    writeFileSync(join(far, 'intake/disk.raw'), 'a constructed disk');
    return `intake = '${join(far, 'intake')}'
[[principal]]
id = 'ann'
kind = 'person'
token_env = 'WEAPON_E2E_ANN'
[[principal]]
id = 'assistant'
kind = 'agent'
for = 'ann'
token_env = 'WEAPON_E2E_BOT'
[[witness]]
name = 'far-away'
key = '${key}'
command = ['${join(far, 'witness')}']
[[witness]]
name = 'the-client'
key = '${client}'
`;
  } });
  try {
    const { idle, fold, send, op } = hands(r, server);
    const { case: id } = await op('open_case', { title: TITLE, question: 'What stops?', client: 'Example Ltd' });
    const all = await r.go(server, `&view=cases&case=${id}&part=custody`, bot);
    const [w, { steps }] = [all.desk, all.case];
    await idle();
    assert.equal(await it('confirmed').textContent(), w.confirmed_none);
    assert.equal(await page.locator('[data-body] [data-none]').textContent(), w.way_none);
    await op('add_evidence', { case: id, name: 'contract.txt', media: 'text/plain', source: 'the client', text: CONTRACT });
    await op('add_evidence', { case: id, name: 'rows.csv', media: 'text/csv', source: 'the client', text: 'id\n1\n' });
    await op('read_evidence', { case: id, artifact: 'a2', reader: 'table' });
    await it('act', 'refresh').last().click();
    await idle();
    const way = () => page.locator('[data-way]').evaluateAll((li) => li.map((one) => `${one.dataset.way} ${one.dataset.what}`));
    assert.deepEqual((await way()).slice(0, 2), ['a1 received', 'a2 received']);
    assert.ok((await way()).includes('x1 processed'));

    // Nothing was handed over, so there is no receipt to choose; then there is one.
    let form = await fold('handle');
    assert.equal(await form.locator('[data-field=of]').count(), 0);
    assert.equal(await form.locator('[data-field=act] option[value=handed_over]').textContent(), steps.handed_over);
    await send(form, { act: 'handed_over', artifacts: 'a1', by: 'an analyst', to: 'the client', why: 'It was asked for' });
    const handed = it('way', 'k1');
    await handed.waitFor({ timeout: WAIT });
    await idle();
    const told = await handed.textContent();
    for (const wanted of [steps.handed_over, `assistant, ${w.acts_for.replace('{name}', 'ann')}`, 'an analyst', 'the client', 'It was asked for']) assert.ok(told.includes(wanted), `${wanted}: ${told}`);
    assert.equal(await handed.locator('[data-to=a1]').count(), 1);
    form = await fold('handle');
    assert.equal(await form.locator('[data-field=of] option[value=k1]').textContent(), 'k1 the client');
    await send(form, { act: 'receipt_confirmed', of: 'k1', by: 'the client', why: 'It arrived' });
    await it('way', 'k2').waitFor({ timeout: WAIT });
    await idle();
    // A person acts for nobody else.
    await op('handle', { case: id, act: 'retention_changed', by: 'an analyst', why: 'The client wrote', keep_days: 30 }, ann);
    await it('act', 'refresh').last().click();
    await idle();
    const [who, days] = [w.shown_by, w.keep_days].map((name) => it('way', 'k3').locator('dt', { hasText: name }).locator('+ dd').textContent());
    assert.deepEqual([await who, await days], ['ann', '30']);

    // The witness signs, and the page says up to which line.
    await send(await fold('witness'), {});
    await it('sealed').waitFor({ timeout: WAIT });
    await idle();
    assert.ok((await it('witness', 'far-away').textContent()).startsWith(w.signed), await it('witness', 'far-away').textContent());
    const { lines } = (await op('case', { case: id })).shown;
    assert.ok((await it('confirmed').textContent()).startsWith('far-away'), await it('confirmed').textContent());
    assert.equal(await it('unconfirmed').count(), 0);

    // It is away: the export is written all the same, names what was left out, and says what nobody confirmed.
    writeFileSync(join(far, 'away'), '');
    await send(await fold('export'), { by: 'an analyst', why: 'The client asked for it', leave_out: '[{"artifact": "a2", "why": "privileged"}]' });
    await it('verdict', 'unknown').waitFor({ timeout: WAIT });
    await idle();
    assert.ok((await it('witness', 'far-away').textContent()).includes('nobody is there'), await it('witness', 'far-away').textContent());
    assert.ok((await it('checks').textContent()).includes('privileged'), await it('checks').textContent());
    assert.equal(await it('unconfirmed').textContent(), w.unconfirmed.replace('{n}', '1'));
    assert.ok(existsSync(await it('sealed').locator('code').first().textContent()));

    // Its recipient signs what the last statement says, in their own name and with their own key.
    const signed = readFileSync(join(far, 'asked'), 'utf8').replace(/^by .*$/m, 'by the-client');
    writeFileSync(join(far, 'receipt'), signed);
    execFileSync('ssh-keygen', ['-q', '-Y', 'sign', '-n', 'weapon-checkpoint', '-f', join(far, 'client'), join(far, 'receipt')], { stdio: 'ignore' });
    form = await fold('bring');
    await send(form, { statement: signed.replace('the-client', 'nobody'), signature: 'x' });
    await form.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
    await send(form, { statement: signed, signature: readFileSync(join(far, 'receipt.sig'), 'utf8') });
    await it('witness', 'the-client').waitFor({ timeout: WAIT });
    await idle();
    assert.ok((await it('confirmed').textContent()).startsWith('the-client'), await it('confirmed').textContent());
    assert.ok(!(await it('confirmed').textContent()).includes('undefined'));

    // With everybody there, a whole export holds. The page fits a phone and a reader without a mouse.
    rmSync(join(far, 'away'));
    await send(await fold('export'), { by: 'an analyst', why: 'Now the whole of it' });
    await it('verdict', 'holds').waitFor({ timeout: WAIT });
    await idle();
    assert.ok((await op('case', { case: id })).shown.lines > lines);
    assert.ok(await overflow(page) <= 0, 'custody is wider than a phone');
    await accessible(page, `${l.lang} /console, the custody of a case`);
    await r.shot('case-custody');

    // A file of the intake folder, with what somebody says of it, and a working copy of that.
    await hands(r, server).part('artifacts');
    form = await fold('take');
    assert.equal(await form.locator('[data-field=kind] option[value=snapshot]').textContent(), all.case.acquisitions.snapshot.word);
    const taken = { name: 'disk.raw', kind: 'snapshot', source: 'the client', by: 'an analyst', range: 'one folder' };
    await send(form, taken);
    await form.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
    await send(form, { ...taken, consistency: 'not known' });
    await page.locator('[data-viewer]').getByText('"kind": "snapshot"').waitFor({ timeout: WAIT });
    await idle();
    const { shown } = await op('case', { case: id, view: 'artifacts' });
    const { id: record } = shown.at(-1);
    await send(await fold('copy', it('artifact', record)), { by: 'an analyst', why: 'to look into it' });
    await it('copied').waitFor({ timeout: WAIT });
    await idle();
    assert.equal(readFileSync(join(await it('copied').locator('code').first().textContent(), 'disk.raw'), 'utf8'), 'a constructed disk');
    assert.ok(await overflow(page) <= 0, 'a working copy is wider than a phone');
    await accessible(page, `${l.lang} /console, a working copy`);
  } finally {
    server.end();
    rmSync(far, { recursive: true });
  }
}

/** What a long case, a broken one and a server that refuses look like. */
export async function deskStrange(r, l, { server }) {
  const { page, it, said, until } = r;
  const { idle, part, fold, send, op, to } = hands(r, server);
  const { case: id } = await op('open_case', { title: TITLE, question: 'What stops?', client: 'Example Ltd', scope: 'the contract' });
  const long = `${'x'.repeat(2100)}\n${Array.from({ length: 450 }, (_, i) => `line ${i + 2}`).join('\n')}\n`;
  await op('add_evidence', { case: id, name: 'long.txt', media: 'text/plain', source: 'the client', text: long });
  await op('add_evidence', { case: id, name: 'picture.png', media: 'image/png', source: 'the client', base64: Buffer.from([0xff, 0xfe, 0x00, 0x81]).toString('base64') });
  await op('add_evidence', { case: id, name: 'pages.txt', media: 'text/plain', source: 'the client', text: 'one\n\ftwo\n' });
  await op('add_evidence', { case: id, name: 'rows.csv', media: 'text/csv', source: 'the client', text: 'id\n1\n' });
  await op('read_evidence', { case: id, artifact: 'a4', reader: 'table' });
  const claim = (n, supports) => op('state', { case: id, kind: 'claim', text: `Claim ${n}`, by: 'an analyst', facts: { standing: 'source' }, supports });
  await claim(1, ['a1#L300', 'a3#P2']);
  for (let n = 2; n <= 60; n += 10) await Promise.all(Array.from({ length: Math.min(10, 61 - n) }, (_, i) => claim(n + i, ['a1'])));
  await op('review', { case: id, item: 'c1', to: 'rejected', by: 'a reviewer', why: 'It says something else' });

  // An address of an old or mistyped link leads to the overview; without a service there are no steps.
  let w = (await r.go(server, `&view=cases&case=${id}&part=nowhere`)).desk;
  await idle();
  assert.equal(await it('free').textContent(), w.no_service);
  await it('act', 'look').first().click();
  await idle();
  await until(() => page.evaluate(() => document.activeElement.matches('[data-title]')), 'the keyboard stands on the title');

  await part('statements');
  const shown = () => page.locator('[data-statement]').count();
  assert.equal(await shown(), 50);
  await it('act', 'more').click();
  assert.equal(await shown(), 60);
  await page.locator('[data-to="a1#L300"]').first().click();
  await page.locator('[data-line="a1#L300"][data-here]').waitFor({ timeout: WAIT });
  await idle();
  assert.equal(await page.locator('[data-line]').first().getAttribute('data-line'), 'a1#L297');
  // The number of a line has the statement that cites it beside it.
  assert.ok(await page.locator('[data-line="a1#L300"] [data-to=c1]').count());
  await page.getByRole('link', { name: w.earlier }).click();
  await until(async () => await page.locator('[data-here]').getAttribute('data-line').catch(() => '') === 'a1#L246', 'earlier lines');
  await idle();
  // With another key held a link is the browser's own.
  // Asked of the click itself, because a browser without a window opens no tab for it.
  await page.evaluate(() => addEventListener('click', (event) => {
    window.left = !event.defaultPrevented && event.target.closest('a') !== null;
    event.preventDefault();
  }, { once: true }));
  const here = page.url();
  await to('a1#L246', '[data-line]').click({ modifiers: ['ControlOrMeta'] });
  assert.ok(await page.evaluate(() => window.left), 'the page took a click that belongs to the browser');
  assert.equal(page.url(), here);
  await part('artifacts');
  await to('a1', '[data-artifact=a1] > div').click();
  await page.locator('[data-viewer=a1]').waitFor({ timeout: WAIT });
  await idle();
  assert.ok((await page.locator('[data-line="a1#L1"]').textContent()).includes(w.cut));
  await page.getByRole('link', { name: w.later }).click();
  await page.locator('[data-line="a1#L201"][data-here]').waitFor({ timeout: WAIT });
  await idle();
  await to('a2', '[data-artifact=a2] > div').click();
  await it('bytes').waitFor({ timeout: WAIT });
  await idle();
  await to('a5', '[data-artifact=a5] > div').click();
  await it('maker').waitFor({ timeout: WAIT });
  await idle();
  await part('statements');
  await page.locator('[data-to="a3#P2"]').first().click();
  await page.locator('[data-viewer=a3]').waitFor({ timeout: WAIT });
  await idle();

  // A file the browser cannot read any more, one of no known type and one that is too large.
  const add = it('fold', 'add');
  await add.locator('summary').click();
  const path = join(server.dir, 'gone.weird');
  writeFileSync(path, 'x');
  await add.locator('[data-field=name]').fill('mine.bin');
  await add.locator('[data-field=source]').fill('the client');
  await add.locator('[data-field=base64]').setInputFiles(path);
  assert.deepEqual([await add.locator('[data-field=name]').inputValue(), await add.locator('[data-field=media]').inputValue()], ['mine.bin', 'application/octet-stream']);
  rmSync(path);
  await add.locator('[data-act=send]').click();
  await add.locator('[data-act=sure]').click();
  await add.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
  await add.locator('[data-field=base64]').setInputFiles({ name: 'large.bin', mimeType: '', buffer: Buffer.alloc(3 << 20, 1) });
  await add.locator('[data-act=send]').click();
  await add.locator('[data-act=sure]').click();
  const all = await r.words();
  await add.locator('[data-said=answer][data-kind=error]', { hasText: all.too_large.split('`')[0] }).waitFor({ timeout: WAIT });

  // What the server does not answer is said in its place, and asked for again.
  const answer = async (name, fits, how) => {
    const at = (url) => url.pathname === `/${name}`;
    let done = false;
    await page.route(at, async (route) => {
      if (done || !fits(route.request().postDataJSON())) return route.fallback();
      done = true;
      return how(route);
    });
  };
  const bad = (route) => route.fulfill({ status: 502, contentType: 'text/html', body: '<h1>Bad gateway</h1>' });
  await it('act', 'refresh').last().click();
  await idle();
  await part('overview');
  await answer('case', (input) => input.view === 'timeline', bad);
  await page.locator('[data-part=timeline]').click();
  await said('case', 'error', 'HTTP 502');
  await part('timeline');
  // Of two parts asked for the last one stays, whether the first comes late or fails late.
  for (const how of [(route) => route.fallback(), bad]) {
    await page.locator('[data-act=refresh]').last().click();
    await idle();
    let let_go;
    const held = new Promise((done) => { let_go = done; });
    const seen = new Promise((done) => {
      answer('report', () => true, async (route) => {
        done();
        await held;
        await how(route);
      });
    });
    await page.locator('[data-part=report]').click();
    await seen;
    await part('runs');
    const came = page.waitForResponse((one) => one.url().endsWith('/report'));
    let_go();
    await came;
    await page.evaluate(() => new Promise(requestAnimationFrame));
    assert.equal(await page.locator('[data-body] pre').count(), 0);
    assert.equal(await it('run', 'x1').count(), 1);
  }
  await part('report');
  await answer('report', (input) => input.keep, bad);
  await it('act', 'keep').click();
  await said('keep', 'error', 'HTTP 502');

  // At its end a case lacks nothing.
  await op('state', { case: id, kind: 'decision', text: 'It stops', by: 'an analyst', facts: { result: 'decided' }, supports: ['a1#L2'] });
  await op('review', { case: id, item: 'd1', to: 'confirmed', by: 'a reviewer', why: 'The contract says so' });
  await it('act', 'refresh').last().click();
  await idle();
  // Without a witness in the configuration an export is written too, and says that nobody was asked.
  await part('custody');
  await send(await fold('export'), { by: 'an analyst', why: 'The client asked for it' });
  await it('unasked').waitFor({ timeout: WAIT });
  await idle();
  assert.equal(await it('sealed').locator('[data-verdict]').getAttribute('data-verdict'), 'unknown');
  await part('overview');
  assert.equal(await page.locator('[data-opened] [data-end]').textContent(), (await r.words()).case.ends.answered);
  assert.equal(await it('lacks').count(), 0);

  // A case whose time is up says so; one whose journal is broken says why and hides no other.
  const due = async (route) => {
    const told = await (await route.fetch()).json();
    if (told.cases) told.cases.forEach((one) => { one.due = true; });
    else told.shown.due = true;
    await route.fulfill({ json: told });
  };
  await answer('cases', () => true, due);
  await answer('case', (input) => input.view === 'overview', due);
  await it('act', 'refresh').last().click();
  await page.locator('[data-opened] [data-due]').waitFor({ timeout: WAIT });
  await page.locator(`[data-case="${id}"] [data-due]`).waitFor({ timeout: WAIT });
  const { case: other } = await op('open_case', { title: 'Broken', question: 'q', client: 'Example Ltd' });
  const folder = join(server.dir, 'audit.jsonl.cases', other);
  const journal = readdirSync(folder).find((name) => name.endsWith('.jsonl'));
  appendFileSync(join(folder, journal), 'not a line\n');
  await r.go(server, '&view=cases');
  await page.locator(`[data-case="${other}"] [data-why]`).waitFor({ timeout: WAIT });
  assert.equal(await page.locator('[data-act=look]').count(), 1);
  await answer('cases', () => true, bad);
  await it('act', 'refresh').last().click();
  await said('cases', 'error', 'HTTP 502');

  // Its script comes when the view is opened; without it the rest of the console works.
  const script = (route) => route.abort();
  await page.route('**/editor/desk.js', script);
  w = (await r.go(server)).desk;
  await it('tab', 'cases').click();
  const gap = page.locator('[data-view=cases] [data-missing]');
  await gap.getByText(w.unbrought).waitFor({ timeout: WAIT });
  await page.unroute('**/editor/desk.js', script);
  await gap.locator('button').click();
  await said('cases', 'done');
  assert.ok(await gap.isHidden());
  // A token typed later is used here too, and on another view it brings nothing.
  await page.evaluate(() => sessionStorage.clear());
  await r.go(server, '&view=cases', '');
  await said('cases', 'error');
  await it('local').fill(r.token);
  await it('local').press('Tab');
  await said('cases', 'done');
  await it('tab', 'operations').click();
  await it('local').fill('');
  await it('local').press('Tab');
  assert.ok(await page.locator('[data-view=cases]').isHidden());

  const blind = await weapon({ local: r.token, introspect: false });
  try {
    const { no_look: none } = await r.go(blind, '&view=cases');
    await page.locator('[data-view=cases] [data-none]', { hasText: none }).waitFor({ timeout: WAIT });
  } finally {
    blind.end();
  }
}

/** A measure on a device: proposed by one person, authorized by another, sent by the first, and followed to its end. */
export async function deskMeasured(r, l) {
  const { page, it } = r;
  const [ann, ben] = ['ann_'.repeat(9), 'ben_'.repeat(9)];
  Object.assign(process.env, { WEAPON_E2E_ANN: ann, WEAPON_E2E_BEN: ben, WEAPON_E2E_SYSTEM: 'constructed' });
  const system = await simulated();
  const person = (id) => `[[principal]]\nid = '${id}'\nkind = 'person'\ntoken_env = 'WEAPON_E2E_${id.toUpperCase()}'\n`;
  const server = await weapon({ local: r.token, config: () => `${person('ann')}${person('ben')}[[manager]]
name = 'edr'
kind = 'defender'
tenant = 'example'
client_id = 'weapon'
secret_env = 'WEAPON_E2E_SYSTEM'
allow = ['isolate']
api = '${system.url}'
` });
  try {
    const { idle, fold, send, op } = hands(r, server);
    const { case: id } = await op('open_case', { title: 'Cut a device off', question: 'Is it safe?', client: 'Example Ltd', synthetic: true }, ann);
    const review = (item, to, by) => op('review', { case: id, item, to, by: 'somebody', why: 'It was checked' }, by);
    const all = await r.go(server, `&view=cases&case=${id}&part=statements`, ann);
    const [w, told] = [all.desk, all.case];
    await idle();

    // The form of an action asks for what a measure needs, and the server says what is missing.
    const place = await fold('state');
    await place.locator('[data-kind]').first().selectOption('action');
    const wanted = { text: 'Cut desk-1 off', by: 'ann', owner: 'the client', measure: 'isolate', system: 'edr', device: DEVICE.id,
      device_name: DEVICE.computerDnsName, before: 'collected_first', touches: 'open connections' };
    await send(place, wanted);
    await place.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
    await send(place, { keeps: 'management_only' });
    const one = it('statement', 'm1');
    await one.waitFor({ timeout: WAIT });
    await idle();
    // Nobody authorized it, so nothing offers to send it.
    assert.equal(await one.locator('[data-fold=measure]').count(), 0);
    await review('m1', 'reviewed', ann);
    await review('m1', 'authorized', ben);
    const again = async () => {
      await it('act', 'refresh').last().click();
      await idle();
    };
    await again();

    const order = (n) => it('order', `o${n}`);
    const start = async () => {
      const form = await fold('measure', one);
      assert.equal(await form.locator('[data-about]').textContent(), w.measure_about);
      await send(form, { device: 'desk-2', by: 'ann', why: 'It still sends' });
      await form.locator('[data-said=answer][data-kind=error]').waitFor({ timeout: WAIT });
      await send(form, { device: DEVICE.computerDnsName });
    };
    const look = async (n, stage) => {
      await order(n).locator('[data-act=measure-state]').click();
      await order(n).getByText(told.stages[stage].word, { exact: true }).waitFor({ timeout: WAIT });
      await idle();
    };
    // The first answer gets lost: nobody knows, and nobody may send it again before the system was asked.
    system.world.lose = true;
    await start();
    await order(1).getByText(told.stages.not_known.word, { exact: true }).waitFor({ timeout: WAIT });
    await idle();
    assert.equal(await one.locator('[data-fold=measure]').count(), 0);
    system.world.status = 'Failed';
    await look(1, 'failed');
    assert.equal(await order(1).locator('[data-act=measure-state]').count(), 0);

    // It failed, so it may be sent once more. What the system says is the material for the next review.
    Object.assign(system.world, { lose: false, status: 'Succeeded' });
    await start();
    await order(2).getByText(told.stages.accepted.word, { exact: true }).waitFor({ timeout: WAIT });
    await idle();
    assert.equal(system.world.sent.length, 2);
    // Who showed the token stands beside the name that was typed, and a simulated system says so.
    await order(2).getByText(`edr, ${w.simulated}`, { exact: true }).waitFor({ timeout: WAIT });
    assert.match(await order(2).textContent(), new RegExp(`ann \\(${w.token_of} ann\\)`));
    const count = await order(2).locator('[data-to]').count();
    assert.ok(count, 'the answer of the system has no link');
    assert.ok(await overflow(page) <= 0, 'an order is wider than a phone');
    await accessible(page, `${l.lang} /console, a measure`);
    await r.shot('case-measure');
    // A system that cannot be reached leaves the order as it was, and the page says why.
    const { sent } = system.world;
    system.world.sent = [];
    await order(2).locator('[data-act=measure-state]').click();
    await order(2).locator('[data-kind=error]').waitFor({ timeout: WAIT });
    system.world.sent = sent;
    await look(2, 'confirmed');
    assert.equal(await one.locator('[data-fold=measure]').count(), 0);
  } finally {
    server.end();
    system.end();
  }
}
