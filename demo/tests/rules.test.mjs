// What demo/rules refuses, and what its rules say of runs written here by hand.
// Run by demo/tests/e2e.test.sh with the weapon binary in WEAPON_BIN.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DETECT, detections, header, TECHNIQUES } from '../rules/detections.mjs';
import { inFolder, ran, record, RUNS, terminal } from '../rules/record.mjs';
import { counted, evaluate, listed, main, REFUSALS, results } from '../rules/run.mjs';

const WEAPON = resolve(process.env.WEAPON_BIN);
const REPO = fileURLToPath(new URL('../..', import.meta.url));
const read = (file) => readFileSync(join(REPO, file), 'utf8');
const GOOD = '# detection: a-rule\n# reads: audit-log, network\n# techniques: T1059, T1083\n# blind: this\n# blind: that\n';

test('every detection has a header, in the comments of its language', () => {
  const all = detections();
  assert.deepEqual(all.map((d) => d.file), readdirSync(DETECT).filter((f) => !['README.md', 'README.cs.md'].includes(f)).sort());
  assert.deepEqual(all.filter((d) => d.rule).map((d) => d.rule), ['parent_name', 'refused_calls']);
  assert.deepEqual(header('a-rule.rules', GOOD), { name: 'a-rule', file: 'a-rule.rules',
    reads: ['audit-log', 'network'], techniques: ['T1059', 'T1083'], blind: ['this', 'that'], rule: null });
  assert.deepEqual(header('a-rule.rhai', GOOD.replace('T1059, T1083', 'none')).techniques, []);
});

test('a detection without its header is refused, and so is a technique that is not listed', () => {
  for (const [text, why] of [
    ['nothing here', /one line `detection: \.\.\.`, and has 0.*`reads:.*`techniques:.*`blind:/],
    [GOOD.replace('a-rule', 'another'), /called `another`, and its file `a-rule`/],
    [GOOD.replace('network', 'the-news'), /reads `the-news`, which is none of/],
    [GOOD.replace('T1083', 'T9999'), /`T9999` is not in demo\/rules\/techniques\.json/],
    [GOOD.replace('T1083', 'none'), /`none` is not in/],
    [GOOD.replace('T1059', 'toString'), /`toString` is not in/],
    [GOOD.replace('T1059, T1083', ''), /one line `techniques: \.\.\.`, and has 1/],
    [`${GOOD}# techniques: T1021\n`, /`techniques: \.\.\.`, and has 2/],
    [GOOD.replace(/# blind.*\n/g, ''), /`blind: \.\.\.` for each thing/],
    [GOOD.replace('blind: that', 'blind:'), /`blind: \.\.\.` for each thing/],
  ]) assert.throws(() => header('a-rule.rules', text), why);
  inFolder((dir) => {
    writeFileSync(join(dir, 'bare.yml'), 'title: a rule\n');
    assert.throws(() => detections(dir), /demo\/detect\/bare\.yml: it needs/);
  });
});

test('the list of techniques holds only what a paper names', () => {
  const papers = readdirSync(join(REPO, 'site/i18n/use-cases')).map((f) => read(`site/i18n/use-cases/${f}`));
  const text = [read('PAPER.md'), read('site/i18n/references.toml'), ...papers].join('\n');
  assert.deepEqual(Object.keys(TECHNIQUES).filter((id) => !new RegExp(`\\b${id}\\b`, 'i').test(text)), []);
});

const line = (action, caller = 'cli') => ({ action, caller });
const step = (name, intruder, more) => ({ name, intruder, techniques: intruder ? ['T1059'] : [], 'audit-log': [], 'process-starts': [], ...more });
const rule = (name, input) => {
  const { file, reads, techniques, rule: called } = detections().find((d) => d.name === name);
  return { name, file, reads: reads[0], techniques, function: called, input };
};
const refusals = (at_least, among) => rule('refused-calls', { at_least, among });
const verdicts = (one, steps) => evaluate(WEAPON, [one], [{ steps }])[0].map((r) => r.verdict);

test('each verdict is given where it belongs', () => {
  const start = (parent) => [{ what: 'x', parent }];
  const parents = rule('parent-name', { names: ['node'] });
  assert.deepEqual(verdicts(parents, [
    step('a', true, { 'process-starts': start('node') }), step('b', true, { 'process-starts': start('bash') }),
    step('c', true), step('d', true, { techniques: ['T1083'], 'process-starts': start('bash') }),
    step('e', false, { 'process-starts': start('node') }), step('f', false, { 'process-starts': start('bash') }), step('g', false),
  ]), ['seen', 'missed', 'not covered', 'not covered', 'false alarm', 'quiet', 'not covered']);
  assert.deepEqual(counted([{ verdict: 'seen' }, { verdict: 'quiet' }, { verdict: 'quiet' }]),
    { seen: 1, missed: 0, 'not covered': 0, 'false alarm': 0, quiet: 2 });
});

test('refused requests are counted by caller, among the last ones, on both sides of the threshold', () => {
  const says = (at_least, among, lines) => verdicts(refusals(at_least, among), [step('a', true, { 'audit-log': lines })])[0];
  const [no, yes, other] = [line('refused'), line('invoke'), line('refused', 'mcp')];
  assert.equal(says(3, 10, [no, no, no]), 'seen');
  assert.equal(says(3, 10, [no, no]), 'missed');
  assert.equal(says(3, 10, [no, other, no]), 'missed');
  assert.equal(says(3, 4, [no, yes, no, no]), 'seen');
  assert.equal(says(3, 3, [no, yes, no, no]), 'missed');
  assert.equal(says(1, 1, [yes]), 'missed');
});

test('actions and fields nobody here knows change nothing', () => {
  const plain = [line('refused'), line('refused'), line('refused')];
  const newer = plain.flatMap((l) => [{ ...l, before: 'ab', seal: 'cd' }, line('invoke.end'), { action: 'chain' }, { odd: 1 }]);
  for (const among of [3, 10]) {
    const [a, b] = [plain, newer].map((lines) => evaluate(WEAPON, [refusals(3, among)], [{ steps: [step('a', true, { 'audit-log': lines })] }]));
    assert.deepEqual(a, b);
  }
  assert.deepEqual(verdicts(refusals(1, 1), [step('a', true, { 'audit-log': [line('invoke.end')] })]), ['not covered']);
});

test('what a recording says stays text', () => {
  const odd = '"); throw "out"; ("\n`${1}` \\ \u0000 ř';
  const steps = [step(odd, true, { 'process-starts': [{ parent: odd }] })];
  const [[row]] = evaluate(WEAPON, [rule('parent-name', { names: [odd] })], [{ steps }]);
  assert.deepEqual([row.step, row.verdict], [odd, 'seen']);
});

test('a run that did not start what was planned is refused, and so is a program that fails', () => {
  const only = (one) => [{ name: 'r', intruder: true, steps: [{ name: 's', starts: [], ...one }] }];
  assert.throws(() => record(WEAPON, only({ weapon: ['list'], starts: ['x'] })), /s: the lab started nothing, and the plan is x/);
  const typed = ['bash', '-c', 'just -f db/justfile migrate; true'];
  assert.throws(() => record(WEAPON, only({ typed })), /started local-db-just-migrate, and the plan is nothing/);
  assert.throws(() => record(WEAPON, only({ typed: ['bash', '-c', 'exit 3'] })), /exit 3.* failed: exit 3/);
  assert.throws(() => record(WEAPON, only({ typed: ['bash', '-c', 'mkdir -p .weapon; echo x > .weapon/audit.jsonl'] })), /line 1 is no JSON/);
  assert.throws(() => ran(['/no/such/program']), /ENOENT/);
});

test('a terminal is asked for in the way of each system', () => {
  assert.deepEqual(terminal(['a', "it's"], 'darwin'), ['script', '-q', '/dev/null', 'a', "it's"]);
  assert.deepEqual(terminal(['a', "it's"], 'linux'), ['script', '-qec', "'a' 'it'\\''s'", '/dev/null']);
});

test('the names come from the probe, and a probe without any is refused', () => {
  assert.deepEqual(listed(), ['weapon', 'node', 'python3', 'sh']);
  assert.throws(() => listed('nothing'), /lists no name any more/);
});

test('gaps are listed as gaps, and a step that was covered and not seen is not among them', () => {
  const runs = record(WEAPON);
  const usual = results(WEAPON, REFUSALS, runs);
  assert.deepEqual(usual.uncovered, ['discovery', 'listing', 'recon pipeline']);
  assert.deepEqual(usual.unseen, ['the same recipes typed']);
  const strict = results(WEAPON, { at_least: 9, among: 10 }, runs);
  assert.deepEqual(strict.unseen, ['the same recipes typed', 'six refused requests']);
  assert.equal(strict.counts['refused-calls']['false alarm'], 0);
  // The lab's own record says how each step was started.
  const terminals = runs.flatMap((run) => run.steps).map((s) => [...new Set(s['process-starts'].map((p) => p.terminal))]);
  assert.deepEqual(terminals.filter((t) => t.length), RUNS.flatMap((r) => r.steps).filter((s) => s.starts.length).map(() => [true]));
});

test('the command line takes thresholds, and refuses what is none', () => {
  assert.match(main([WEAPON, '--at-least', '6']), /at least 6 of the last 10/);
  assert.throws(() => main([]), /usage: /);
  for (const wrong of ['0', '-1', '1.5', 'x', '10000']) assert.throws(() => main([WEAPON, `--at-least=${wrong}`]), /whole number from 1 to 9999/);
  assert.throws(() => main([WEAPON, '--at-least', '11']), /more than --among/);
  const run = (...args) => spawnSync('node', [join(REPO, 'demo/rules/run.mjs'), ...args], { encoding: 'utf8' });
  assert.match(run(WEAPON).stdout, /Gaps, .*: discovery, listing, recon pipeline\n/);
  const refused = run();
  assert.equal(refused.status, 1);
  assert.match(refused.stderr, /^usage: /);
});
