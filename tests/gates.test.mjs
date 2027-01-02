// Each gate of scripts/gates is put before the state it must refuse. CI runs this with a floor of
// 100 % of their lines.

import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { createServer } from 'node:http';
import { createServer as createNet } from 'node:net';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { createServer as createTls } from 'node:tls';
import { patient } from './ask.mjs';
import * as address from '../scripts/gates/address.mjs';
import * as baseline from '../scripts/gates/baseline.mjs';
import * as ci from '../scripts/gates/ci-model.mjs';
import * as domain from '../scripts/gates/domain.mjs';
import * as done from '../scripts/gates/done.mjs';
import * as existence from '../scripts/gates/existence.mjs';
import * as production from '../scripts/gates/production.mjs';
import * as operations from '../scripts/gates/operations.mjs';
import * as regions from '../scripts/gates/regions.mjs';
import * as proofs from '../scripts/gates/proofs.mjs';
import * as rules from '../scripts/gates/rules.mjs';
import * as generated from '../scripts/gates/generated.mjs';
import * as numbers from '../scripts/gates/numbers.mjs';
import * as papers from '../scripts/gates/papers.mjs';
import * as read from '../scripts/gates/read.mjs';
import * as served from '../scripts/gates/served.mjs';
import * as translations from '../scripts/gates/translations.mjs';
import * as audit from '../scripts/gates/site-audit.mjs';
import * as uses from '../scripts/gates/uses.mjs';
import * as sources from '../scripts/gates/sources.mjs';

const ROOT = join(import.meta.dirname, '..');
const TMP = mkdtempSync(join(tmpdir(), 'weapon-gates-'));
after(() => rmSync(TMP, { recursive: true, force: true }));

let made = 0;
function folder(files) {
  const root = join(TMP, `${made += 1}`);
  mkdirSync(root);
  write(root, files);
  return root;
}
function write(root, files) {
  for (const [file, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), text);
  }
}
const git = (root, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.org', '-c', 'commit.gpgsign=false',
  '-c', 'core.hooksPath=/dev/null', ...args], { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
const commit = (root, title) => { git(root, 'add', '-A'); git(root, 'commit', '-q', '--allow-empty', '-m', title); return git(root, 'rev-parse', 'HEAD'); };

/** What a call printed, and what it answered. */
async function heard(call) {
  const lines = [];
  const { log, error } = console;
  console.log = (line) => lines.push(line);
  console.error = (line) => lines.push(line);
  try { return { code: await call(), said: lines.join('\n') }; } finally { Object.assign(console, { log, error }); }
}

const entry = (check, finding) => ({ check, finding, reason: 'known', issue: '#1' });
const list = (...entries) => JSON.stringify({ entries });

test('a test that is ended from outside leaves none of its programs running', async () => {
  const held = join(import.meta.dirname, 'held.mjs');
  const hold = join(mkdtempSync(join(tmpdir(), 'held-')), 'hold');
  // It starts one more, as masscand starts its scanner, that nobody tells of a killed parent.
  const script = `import { spawn } from 'node:child_process';
    import { rmSync, writeFileSync } from 'node:fs';
    import { held } from ${JSON.stringify(held)};
    const hold = ${JSON.stringify(hold)};
    writeFileSync(hold, '');
    const more = 'while [ -e "$0" ]; do sleep 0.1; done & echo $$ $!; wait';
    held(spawn('sh', ['-c', more, hold], { stdio: ['ignore', 'inherit', 'ignore'] }), () => rmSync(hold));
    setInterval(() => {}, 1000);`;
  for (const [signal, code] of [['SIGHUP', 129], ['SIGINT', 130], ['SIGTERM', 143]]) {
    const runner = spawn(process.execPath, ['--input-type=module', '-e', script], { stdio: ['ignore', 'pipe', 'inherit'] });
    const pids = String(await new Promise((told) => { runner.stdout.once('data', told); })).trim().split(' ').map(Number);
    assert.equal(pids.length, 2);
    const over = new Promise((told) => { runner.once('exit', told); });
    runner.kill(signal);
    assert.equal(await over, code);
    const runs = () => pids.some((pid) => { try { return process.kill(pid, 0); } catch { return false; } });
    for (let i = 0; runs() && i < 100; i++) await new Promise((done) => { setTimeout(done, 50); });
    assert.equal(runs(), false, `${signal} left it running`);
  }
});

test('no gate and no baseline stands outside these tests', () => {
  // The coverage floor counts only a file that something loads.
  const own = readFileSync(import.meta.filename, 'utf8');
  const files = readdirSync(join(ROOT, 'scripts/gates')).sort();
  for (const file of files.filter((f) => f.endsWith('.mjs'))) assert.ok(own.includes(`from '../scripts/gates/${file}';`), `no test imports ${file}`);
  assert.deepEqual(files.filter((f) => !f.endsWith('.mjs')).map((f) => `scripts/gates/${f}`), [...Object.keys(baseline.SEEDS), existence.LIST, generated.LIST, operations.LIST, regions.LIST].sort());
  // The floor of the Rust coverage has no switch either.
  const floor = readFileSync(join(ROOT, 'scripts/coverage.sh'), 'utf8');
  assert.match(floor, /--fail-under-lines 100 /);
  assert.doesNotMatch(floor, /WEAPON_/);
  assert.match(floor, /^node scripts\/gates\/regions\.mjs "\$\{parts\}"$/m);
});

test('a baseline entry needs every field, and stands once', () => {
  assert.throws(() => baseline.entriesOf('{}', 'b.json'), /no list of entries/);
  assert.throws(() => baseline.entriesOf(list({ check: 'a', finding: 'x', reason: ' ' }), 'b.json'), /lacks reason, issue/);
  assert.throws(() => baseline.entriesOf(list(entry('a', 'x'), entry('a', 'x')), 'b.json'), /listed twice: a: x/);
});

test('a new fault, a fault that is gone and a longer baseline are refused', () => {
  const judged = baseline.refusals({ file: 'b.json', findings: [entry('a', 'new'), entry('a', 'old')],
    entries: [entry('a', 'old'), entry('b', 'gone')], before: [entry('a', 'old')] });
  assert.deepEqual(judged, ['not listed: a: new', 'no longer fails, take it out of b.json: b: gone', 'added to b.json, which only shrinks: b: gone']);
});

const KEPT = 'scripts/gates/existence-baseline.json';

test('the baseline is compared with main, and on main with what was there before the push', async () => {
  const root = folder({ [KEPT]: list(entry('a', 'x')) });
  git(root, 'init', '-q', '-b', 'main');
  const first = commit(root, 'one');
  assert.throws(() => baseline.baseCommit(root, ''), /no base commit/, 'no origin/main');
  git(root, 'update-ref', 'refs/remotes/origin/main', first);
  assert.throws(() => baseline.baseCommit(root, ''), /no base commit/, 'main with one commit has nothing before it');
  write(root, { [KEPT]: list(entry('a', 'x'), entry('a', 'y')) });
  const second = commit(root, 'longer');
  const found = [entry('a', 'x'), entry('a', 'y')];
  const judged = (options) => heard(() => baseline.verdict('gate', root, KEPT, found, { before: '', ...options }));
  const branch = await judged();
  assert.equal(branch.code, 1);
  assert.match(branch.said, /refused, added to scripts\/gates\/existence-baseline\.json, which only shrinks: a: y/);
  git(root, 'update-ref', 'refs/remotes/origin/main', second);
  assert.equal(baseline.baseCommit(root, ''), first);
  assert.equal((await judged({ grown: false })).code, 0);
  // One push of two commits: the first of them made the list longer.
  const third = commit(root, 'three');
  git(root, 'update-ref', 'refs/remotes/origin/main', third);
  assert.equal(baseline.baseCommit(root, ''), second);
  assert.equal(baseline.baseCommit(root, first), first);
  assert.equal((await judged({ before: first })).code, 1);
  assert.throws(() => baseline.baseCommit(root, 'f'.repeat(40)), /before the push.*start the workflow by hand/);
  // No common history with main: nothing is guessed.
  git(root, 'checkout', '-q', '--orphan', 'alone');
  commit(root, 'alone');
  assert.throws(() => baseline.baseCommit(root, ''), /no base commit/);
});

test('a baseline under a new name is refused, and a first one holds what was agreed', async () => {
  assert.throws(() => baseline.verdict('gate', TMP, 'scripts/gates/new-baseline.json', []), /new-baseline\.json is no baseline of this repository/);
  const audited = 'scripts/gates/site-audit-baseline.json';
  const root = folder({});
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'none yet'));
  write(root, { [audited]: list(entry('a', 'x')) });
  commit(root, 'seeded');
  const { code, said } = await heard(() => baseline.verdict('gate', root, audited, [entry('a', 'x')], { before: '' }));
  assert.equal(code, 1);
  assert.match(said, /holds 1 at its first commit, more than the 0 agreed/);
});

test('the baseline is judged the same when main moved on while CI ran, and never in a shallow clone', async () => {
  const up = folder({ [KEPT]: list(entry('a', 'x'), entry('a', 'y')) });
  git(up, 'init', '-q', '-b', 'main');
  git(up, 'config', 'uploadpack.allowAnySHA1InWant', 'true');
  const base = commit(up, 'base');
  const merge = (name, files) => {
    git(up, 'checkout', '-q', '-b', name);
    write(up, files);
    commit(up, name);
    git(up, 'checkout', '-q', 'main');
    git(up, 'merge', '-q', '--no-ff', '-m', name, name);
    return git(up, 'rev-parse', 'HEAD');
  };
  const [a, b, c] = [merge('a', { a: 'a' }), merge('b', { b: 'b' }), merge('c', { [KEPT]: list(entry('a', 'x')) })];
  /** The clone of a run for `head` while origin/main is `main`: whole as the job makes it, or as it was before. */
  const clone = (head, main, shallow) => {
    const root = folder({});
    git(up, 'update-ref', 'refs/heads/main', main);
    git(root, 'init', '-q');
    git(root, 'remote', 'add', 'origin', `file://${up}`);
    if (shallow) git(root, 'fetch', '-q', '--depth=1', 'origin', head);
    git(root, 'fetch', '-q', ...(shallow ? ['--depth=2'] : []), 'origin', '+refs/heads/main:refs/remotes/origin/main');
    git(root, 'checkout', '-q', '--detach', head);
    return root;
  };
  const judged = (root) => heard(() => baseline.verdict('gate', root, KEPT, baseline.entriesOf(readFileSync(join(root, KEPT), 'utf8'), KEPT), { before: '' }));
  for (const [head, main, was] of [[a, a, base], [a, b, base], [a, c, base], [b, c, a], [c, c, b]]) {
    const root = clone(head, main);
    assert.equal(baseline.baseCommit(root, ''), was);
    assert.equal((await judged(root)).code, 0);
    await assert.rejects(judged(clone(head, main, true)), /needs the whole history.*fetch-depth: 0/);
  }
});

const HEAD = 'a'.repeat(40);
const LIVE = 'b'.repeat(40);
/** Replays the answers of git, curl and gh; what is not named answers well. */
function replay(changed = {}) {
  const good = { fetch: {}, 'rev-parse': { stdout: `${HEAD}\n` }, 'origin/main': {}, [LIVE]: {},
    curl: { stdout: JSON.stringify({ built_at: 'x', commit: LIVE }) }, pulls: {}, runs: { stdout: '7\n' }, jobs: { stdout: 'success\n' }, ...changed };
  return (argv) => {
    const [program, verb] = argv;
    const key = { git: verb === 'merge-base' ? argv.at(-1) : verb, curl: 'curl', gh: argv[2]?.split('/').at(-1).split('?')[0] }[program];
    const answer = good[key];
    return { status: 0, stdout: '', ...(typeof answer === 'function' ? answer(argv) : answer) };
  };
}

test('done: only a commit that is merged, served and verified passes', () => {
  const asked = (changed) => { const { code, line } = done.judge(replay(changed), 'HEAD'); return `${code} ${line}`; };
  assert.equal(asked(), '0 done: aaaaaaaa is on main, served by bbbbbbbb and verified there');
  assert.match(asked({ 'origin/main': { status: 1 } }), /^10 FAIL not yet: aaaaaaaa is not on origin\/main/);
  assert.match(asked({ [LIVE]: { status: 1 } }), /^10 FAIL not yet: production serves bbbbbbbb, which does not contain aaaaaaaa/);
  assert.match(asked({ jobs: { stdout: 'failure\n' } }), /^10 FAIL not yet: Verify production of bbbbbbbb is failure/);
  assert.match(asked({ runs: {} }), /^10 .* is missing/);
  for (const [fact, why] of [['fetch', 'could not fetch'], ['rev-parse', 'no commit here'], ['curl', 'names no commit'], ['runs', 'the runs'], ['jobs', 'jobs of run 7']]) {
    assert.match(asked({ [fact]: { status: 128 } }), new RegExp(`^12 could not tell: .*${why}`));
  }
  assert.match(asked({ curl: { stdout: '<html>' } }), /^12 /);
  assert.match(asked({ 'origin/main': { status: 128 } }), /^12 .*could not compare/);
  assert.match(asked({ [LIVE]: { status: 128 } }), /^12 .*unknown here/);
});

test('done: a squashed branch is followed to the commit it became', () => {
  const squashed = 'd'.repeat(40);
  const asked = (pulls) => done.judge(replay({ 'origin/main': (argv) => ({ status: argv[3] === squashed ? 0 : 1 }), pulls }), 'HEAD');
  assert.deepEqual(asked({ stdout: `${squashed}\n` }), { code: 0, line: 'done: aaaaaaaa, merged as dddddddd, is on main, served by bbbbbbbb and verified there' });
  // Nothing merged with this head, or a commit GitHub does not know: not yet, and what to ask instead.
  for (const pulls of [{}, { status: 1 }]) {
    const { code, line } = asked(pulls);
    assert.equal(code, 10);
    assert.match(line, /^FAIL not yet: aaaaaaaa is not on origin\/main.*just done <that commit>/);
  }
  // Only the head of the pull request was merged as it stood.
  const query = [];
  done.judge((argv) => { query.push(argv.join(' ')); return replay({ 'origin/main': { status: 1 } })(argv); }, 'HEAD');
  assert.match(query.find((q) => q.includes('/pulls')), new RegExp(`merged_at != null and .base.ref == "main" and .head.sha == "${HEAD}"`));
});

test('done: the program answers with the exit code finish reads', async () => {
  assert.equal(done.shell(['git', 'rev-parse', '--show-toplevel']).status, 0);
  assert.deepEqual(done.shell(['no-such-program']), { status: null, stdout: '' });
  const no = await heard(() => done.main([], replay({ 'origin/main': { status: 1 } })));
  assert.equal(no.code, 10);
  assert.match(no.said, /^FAIL not yet: aaaaaaaa is not on origin\/main/);
  // Without a network and a remote nothing can be read, which is 12 and never 0.
  const root = folder({});
  cpSync(join(ROOT, 'scripts/gates'), join(root, 'scripts/gates'), { recursive: true });
  cpSync(join(ROOT, 'site/config.toml'), join(root, 'site/config.toml'));
  cpSync(join(ROOT, 'Cargo.toml'), join(root, 'Cargo.toml'));
  git(root, 'init', '-q', '-b', 'main');
  const run = spawnSync(process.execPath, ['scripts/gates/done.mjs'], { cwd: root, encoding: 'utf8' });
  assert.deepEqual([run.status, run.stdout], [12, 'could not tell: git could not fetch origin/main\n']);
});

const OLD = 'c'.repeat(40);
const NEW = 'e'.repeat(40);
/**
 * Production serves `there`; `listed` is what GitHub says of its deployments, one answer after the other.
 * History is OLD, LIVE, HEAD, NEW in this order; a commit of `beside` is on none of it, one of `unknown` is not here.
 */
function world({ there = LIVE, listed = [[['ACTIVE', LIVE]]], beside = [], unknown = [], gh = 0 } = {}) {
  const order = [OLD, LIVE, HEAD, NEW];
  const answers = [...listed];
  const ancestor = (older, newer) => {
    if ([older, newer].some((c) => unknown.includes(c))) return 128;
    return [older, newer].some((c) => beside.includes(c)) || order.indexOf(older) > order.indexOf(newer) ? 1 : 0;
  };
  return ([program, verb, , older, newer]) => ({
    git: () => ({ status: verb === 'fetch' ? 0 : ancestor(older, newer), stdout: '' }),
    gh: () => ({ status: gh, stdout: (answers.length > 1 ? answers.shift() : answers[0]).map((d) => `${d.join(' ')}\n`).join('') }),
    curl: () => ({ status: there ? 0 : 22, stdout: JSON.stringify({ commit: there }) }) })[program]();
}
const wait = { seconds: 0.05, pause: 0.02 };
const publish = (facts, replaces) => heard(() => served.main(['may-publish'], { GITHUB_SHA: HEAD, REPLACES: replaces }, world(facts), wait));
async function kept(facts, why, replaces) {
  const { code, said } = await publish(facts, replaces);
  assert.equal(code, 1);
  assert.match(said, why);
}
const may = { code: 0, said: `served: ${HEAD} may be published` };

test('served: only a descendant of the live commit is published', async () => {
  assert.deepEqual(await publish(), may);
  await kept({ beside: [LIVE] }, /b{40} is live.*does not descend from it.*replaces=b{40}$/);
  await kept({ unknown: [LIVE] }, /unknown in this history/);
  await kept({ gh: 1 }, /did not list its deployments/);
  // The site can lag behind the deployment, so either one is enough to refuse.
  await kept({ there: OLD, listed: [[['ACTIVE', NEW]]] }, /^served: refused, e{40} is live/);
  // A person can name what is live, and nothing else.
  assert.deepEqual(await publish({ beside: [LIVE] }, LIVE), may);
  await kept({ beside: [LIVE] }, /b{40} is live/, OLD);
});

test('served: a site nobody can name is refused, and one run says every name that is needed', async () => {
  await kept({ there: '' }, /does not say which commit.*replaces=unknown$/);
  await kept({ listed: [[['INACTIVE', LIVE]]] }, /GitHub names no active deployment.*replaces=none$/);
  await kept({ listed: [[]] }, /no active deployment/);
  assert.deepEqual(await publish({ listed: [[]] }, 'none'), may);
  // An unreadable site over a rewritten history needs two names at once.
  const both = { there: '', unknown: [LIVE] };
  await kept(both, /replaces=unknown,b{40}$/);
  await kept(both, /b{40} is live/, 'unknown');
  await kept(both, /does not say which commit/, LIVE);
  assert.deepEqual(await publish(both, `unknown, ${LIVE}`), may);
});

test('served: two deploys at once end with the newer one', async () => {
  const live = ['ACTIVE', LIVE];
  const coming = (commit, state = 'IN_PROGRESS') => [live, [state, commit], ['IN_PROGRESS', HEAD]];
  // Its own deployment, which the job itself opened, is none of the others.
  assert.deepEqual(await publish({ listed: [coming(HEAD)] }), may);
  for (const state of ['WAITING', 'QUEUED', 'PENDING', 'IN_PROGRESS']) {
    await kept({ listed: [coming(NEW, state)] }, /e{40} is newer and is being deployed/);
  }
  await kept({ listed: [coming(NEW)], beside: [NEW] }, /e{40} is being deployed, and .* does not descend/);
  // An older one is waited for, and not for ever.
  assert.deepEqual(await publish({ there: OLD, listed: [[['ACTIVE', OLD], ['QUEUED', LIVE]], [['ACTIVE', LIVE]]] }), may);
  await kept({ there: OLD, listed: [[['ACTIVE', OLD], ['QUEUED', LIVE]]] }, /b{40} is older and still being deployed.*replaces=b{40}$/);
  assert.deepEqual(await publish({ there: OLD, listed: [[['ACTIVE', OLD], ['QUEUED', LIVE]]] }, LIVE), may);
});

test('served: production is waited for until it contains the commit', async () => {
  const asked = (facts) => heard(() => served.main(['holds'], { GITHUB_SHA: HEAD }, world(facts), wait));
  assert.deepEqual(await asked({ there: NEW }), { code: 0, said: NEW });
  assert.deepEqual(await asked({}), { code: 1, said: `served: refused, production does not serve ${HEAD}` });
  await assert.rejects(served.main(['else'], { GITHUB_SHA: HEAD }), /may-publish or holds/);
  await assert.rejects(served.main(['holds'], {}), /names no commit/);
  assert.equal(served.shell(['git', '--version']).status, 0);
  assert.equal(served.shell(['no-such-program']).stdout, '');
});

/** Verify production while it serves the commits of `sites` in turn; `bad` are the commits whose suite fails. */
async function verified(sites, bad = [], options = {}) {
  const did = [];
  let now = sites[0];
  const act = (argv, env = {}) => {
    did.push(argv.join(' '));
    if (argv[1] !== 'scripts/verify-production.mjs') return options.refuses === argv[1] ? 1 : 0;
    const judged = env.SERVED;
    // The next deploy lands while the suite runs.
    now = sites[sites.indexOf(judged) + 1] ?? judged;
    return bad.includes(judged) ? 1 : 0;
  };
  const run = (argv) => world({ there: now })(argv);
  const answer = await heard(() => production.main({ GITHUB_SHA: HEAD }, { run, act, pause: 0.001, looks: 2, ...options }));
  return { ...answer, did };
}

test('production: the suite and the audit run on the tree that is served', async () => {
  const { code, did } = await verified([HEAD]);
  assert.equal(code, 0);
  assert.deepEqual(did, [`git checkout -q --detach ${HEAD}`, 'bash scripts/site-deps.sh --browser', 'node scripts/gates/domain.mjs', 'node scripts/verify-production.mjs',
    'node scripts/gates/site-audit.mjs https://weaponized.dev/']);
  const broken = await verified([HEAD], [HEAD]);
  assert.equal(broken.code, 1);
  assert.match(broken.said, /refused, a{40} is served and did not pass/);
  // What one of them refuses hides nothing of the others. Without the tree none of them is asked.
  for (const [refuses, asks] of [['scripts/gates/domain.mjs', 5], ['scripts/gates/site-audit.mjs', 5], ['scripts/site-deps.sh', 2]]) {
    const one = await verified([HEAD], [], { refuses });
    assert.deepEqual([one.code, one.did.length], [1, asks], refuses);
  }
});

test('production: a deploy during the check starts it again on the new tree, and only then', async () => {
  const again = await verified([HEAD, NEW], [HEAD]);
  assert.equal(again.code, 0);
  assert.ok(again.did.includes(`git checkout -q --detach ${NEW}`));
  assert.equal((await verified([HEAD, NEW], [HEAD, NEW])).code, 1);
  // The time is bounded: no other round begins once it is over.
  const late = await verified([HEAD, NEW], [HEAD], { seconds: 0 });
  assert.equal(late.code, 1);
  assert.match(late.said, /the time is over/);
  assert.match((await verified([LIVE], [], { seconds: 0 })).said, /production does not serve a{40}/);
  await assert.rejects(production.main({}), /names no commit/);
  assert.equal(production.start(['node', '-e', 'process.exit(process.env.SERVED === "x" ? 3 : 4)'], { SERVED: 'x' }), 3);
});

const FAKE = `const fs = require('node:fs'); const a = process.argv.slice(2); const out = a[a.indexOf('--out') + 1];
(async () => {
  const told = a[0].startsWith('http://127') ? (await fetch(a[0])).status : 'live';
  if (told !== 'live' && fs.existsSync(__dirname + '/broken')) process.exit(2);
  fs.writeFileSync(out + '.json', JSON.stringify({ summary: { incomplete: false }, checks: [
    { id: 'seo.title', status: 'FAIL', summary: 's', evidence: ['asked ' + told] }, { id: 'ok', status: 'PASS' }] }));
})();\n`;
const recorded = (text) => `source: x\nsha256: ${createHash('sha256').update(text).digest('hex')}\n`;

test('site audit: what fails is a finding, and so is a run that was cut short', () => {
  const report = { summary: { incomplete: true }, checks: [{ id: 'a', status: 'FAIL', evidence: ['x', 'y'], summary: 's' },
    { id: 'b', status: 'ERROR', summary: 'broke' }, { id: 'c', status: 'SKIP' }, { id: 'd', status: 'PASS' }] };
  assert.deepEqual(audit.findings(report).map((f) => `${f.check}: ${f.finding}`), ['a: x', 'a: y', 'b: broke', 'audit.whole: the audit ran out of time']);
});

test('site audit: without a browser of its own it takes the installed Chrome', async () => {
  assert.deepEqual(await audit.browser(async () => ({ close() {} })), []);
  assert.match((await audit.browser(async () => { throw new Error('none'); }))[1], /Google Chrome$/);
});

test('site audit: the build is served as Pages serves it', async () => {
  const site = folder({ 'index.html': 'home', 'a/index.html': 'a', '404.html': 'none', 'x.bin': 'x' });
  const server = await audit.serve(site);
  const get = async (path) => {
    const answer = await fetch(`http://127.0.0.1:${server.address().port}${path}`, { redirect: 'manual' });
    return [answer.status, answer.headers.get('location') ?? answer.headers.get('content-type'), await answer.text()];
  };
  const html = 'text/html; charset=utf-8';
  assert.deepEqual(await get('/'), [200, html, 'home']);
  assert.deepEqual(await get('/a?q=1'), [301, '/a/?q=1', '']);
  assert.deepEqual(await get('/x.bin'), [200, 'application/octet-stream', 'x']);
  assert.deepEqual(await get('/none'), [404, html, 'none']);
  assert.deepEqual(await get('/elsewhere/'), [404, html, 'none']);
  server.close();
});

test('site audit: a fault, an unbuilt site, a changed audit and a broken run are refused', async () => {
  assert.ok(audit.vendored(join(ROOT, 'scripts/vendor/site-audit')));
  const file = 'scripts/gates/site-audit-baseline.json';
  const vendor = 'scripts/vendor/site-audit';
  const root = folder({ [`${vendor}/site-audit.cjs`]: FAKE, [`${vendor}/VERSION`]: recorded(FAKE), [file]: list(entry('seo.title', 'asked 200')) });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  const run = (...args) => heard(() => audit.main(args, { root }));
  assert.match((await run()).said, /site\/public is not built/);
  write(root, { 'site/public/index.html': 'home', 'site/public/404.html': 'none' });
  assert.equal((await run()).code, 0, 'the listed fault is tolerated');
  const live = await run('https://example.org/');
  assert.equal(live.code, 1);
  assert.match(live.said, /not listed: seo\.title: asked live/);
  write(root, { [`${vendor}/broken`]: '' });
  assert.deepEqual(await run(), { code: 2, said: 'site-audit: the audit did not finish, exit 2' });
  write(root, { [`${vendor}/site-audit.cjs`]: `${FAKE}//` });
  assert.match((await run()).said, /is not the file VERSION records/);
});

const HAS = { command: ['scan'], http: ['/scan', '/jobs/{id}'], mcp: ['weapon_scan'], webmcp: ['weapon_scan'], rhai: ['operate'] };
const SCAN = `short_title: Scan
docs: [README.md]
rules: [project.scoped]
- Commands: scan
- Routes: /scan, /jobs/{id}
- Tools: weapon_scan
- Functions: operate
- Topic: scan
`;
const page = '<section data-lab="x"><code>scan</code>';
const SITE = { 'index.html': 'href="/topics/scan/"', 'cs/index.html': 'href="/cs/topics/scan/"', 'topics/scan/index.html': page,
  'cs/topics/scan/index.html': page, 'sitemap.xml': '/topics/scan/< /cs/topics/scan/<' };
const BINDS = '---\nid: project.scoped\nclass: blocking\nstatus: active\n[Scan](../../features/scan.md)';
const FILES = { 'README.md': 'Run `weapon scan`.', '.ai/repo/rules/project/scoped.v1.md': BINDS, 'lib.rs': '#[cfg(test)]' };
const RULE_FILE = '.ai/repo/rules/project/scoped.v1.md';
const TESTS = 'everywhere("scan", get(state, "/jobs/1") run("operate(1)")';
const seen = (files) => ({ file: (f) => files[f] ?? '', rule: () => files[RULE_FILE] ?? '', held: (f) => Boolean(files[f]) });
function matrix(texts, { files = FILES, site = SITE, tests = TESTS, has = HAS } = {}) {
  const features = Object.entries(texts).map(([id, text]) => existence.feature(id, text));
  const { findings, matrix: table } = existence.judge(features, has, { ...seen(files), site: (f) => site[f] ?? '', tests });
  return { table, said: findings.map((f) => `${f.check}: ${f.finding}`) };
}

test('existence: a feature on every surface has no finding', () => {
  const { said, table } = matrix({ scan: SCAN });
  assert.deepEqual(said, []);
  assert.match(table, /\| \[Scan\]\(scan\.md\) \|( yes \|){12}$/);
});

test('existence: a new entry point without a feature, and a name nobody has, are refused', () => {
  assert.deepEqual(matrix({ scan: SCAN }, { has: { ...HAS, command: ['scan', 'arsenal'] } }).said, ['registry.command: no feature names arsenal']);
  assert.deepEqual(matrix({ scan: SCAN }, { has: { ...HAS, http: ['/scan'] } }).said, ['scan.http: the program has no /jobs/{id}']);
});

test('existence: every missing surface is a gap of its own', () => {
  const without = (what) => matrix({ scan: SCAN }, what).said;
  assert.deepEqual(without({ tests: 'everywhere("scan", run("operate(1)")' }), ['scan.tested: no test uses /jobs/{id}']);
  assert.deepEqual(without({ files: { ...FILES, 'README.md': '<!-- derived:surfaces -->`weapon scan`<!-- /derived -->' } }), ['scan.documented: README.md does not say how it is reached']);
  const ruled = (text) => without({ files: { ...FILES, '.ai/repo/rules/project/scoped.v1.md': text } });
  const unbound = ['scan.enforced: the rule project.scoped is missing, is not blocking or does not name this feature'];
  assert.deepEqual(ruled(''), unbound);
  assert.deepEqual(ruled(BINDS.replace('blocking', 'advisory')), unbound);
  // A rule about something else enforces nothing here, whatever words it holds.
  assert.deepEqual(ruled(BINDS.replace('features/scan.md', 'features/look.md')), unbound);
  assert.deepEqual(without({ site: { ...SITE, 'cs/topics/scan/index.html': '<section data-lab="x">' } }), ['scan.explained: cs/topics/scan does not say how it is reached']);
  assert.deepEqual(without({ site: { ...SITE, 'index.html': '' } }), ['scan.landing: en landing does not link to it']);
  assert.deepEqual(without({ site: { ...SITE, 'topics/scan/index.html': '`scan`' } }), ['scan.lab: topics/scan has nothing to try']);
  assert.deepEqual(without({ site: { ...SITE, 'sitemap.xml': '' } }), ['scan.production: topics/scan is not in the sitemap production is checked by']);
  const bare = matrix({ scan: SCAN, bare: '- Source: lib.rs, old.rs' }, {}).said;
  assert.deepEqual(matrix({ scan: SCAN }, { has: { ...HAS, webmcp: [] } }).said, ['scan.webmcp: none of its tools is offered to the agent of a browser (WebMCP)']);
  assert.equal(bare.length, 12);
  assert.ok(bare.includes('bare.tested: no test uses old.rs') && bare.includes('bare.documented: no document') && bare.includes('bare.enforced: no project rule'));
});

test('existence: a word in a test is no use of the entry point', () => {
  const words = { command: ['jobs', '{"jobs": []}'], mcp: ['weapon_new', 'assert_eq!(names, ["weapon_new"])'], rhai: ['print', 'fn print(x) { print(x) }'], http: ['/jobs', 'let u = "/jobs"; get(u)'] };
  for (const [kind, [name, text]] of Object.entries(words)) assert.equal(existence.used(kind, name, text), false, text);
  const calls = { command: ['weapon(&["jobs", "x"])', 'c.args(["--root", ".", "jobs"])', 'c.arg("jobs")', '"$BIN" --root "$LAB" jobs)', 'everywhere(\n  "jobs", '],
    mcp: ['call_tool(&s, "weapon_jobs", &x)', 'call("weapon_jobs", x)', 'json!({ "name": "weapon_jobs", "arguments": {} })', 'everywhere("jobs"'],
    http: ['post(\n state(),\n "/jobs", x)', '("GET", "/jobs", None)', '.uri("/jobs?x=1")', 'format!("ws://{host}/jobs")', 'view.visitOwn(`${env.live}jobs?lang=cs`)', 'everywhere("jobs"'],
    rhai: ['r#"let a = 1; jobs(a)"#', '"jobs()"', "type('print(jobs(1))')"] };
  const names = { command: 'jobs', mcp: 'weapon_jobs', http: '/jobs', rhai: 'jobs' };
  for (const [kind, texts] of Object.entries(calls)) for (const text of texts) assert.equal(existence.used(kind, names[kind], text), true, text);
  // Two features of one command: the test of the command proves neither alone.
  const twin = SCAN.replace('Scan', 'Twin');
  assert.deepEqual(matrix({ scan: SCAN, twin }).said.filter((s) => s.includes('tested')), ['scan', 'twin'].map((id) => `${id}.tested: every entry point is also another feature's: name its Source`));
  assert.deepEqual(matrix({ scan: SCAN, twin: `${twin}- Source: lib.rs\n` }).said.filter((s) => s.startsWith('twin.tested')), []);
});

test('existence: "not applicable" is listed, and never hides what was there', async () => {
  const pairs = (list) => JSON.stringify({ pairs: [...list, 'scan.webmcp'] });
  const readme = '.ai/repo/features/README.md';
  const feature = '.ai/repo/features/scan.md';
  const less = `${SCAN.replace('- Tools: weapon_scan\n', '')}- mcp: not applicable, x\n- webmcp: not applicable, x\n`;
  const root = folder({ ...FILES, ...Object.fromEntries(Object.entries(SITE).map(([f, text]) => [`site/public/${f}`, text])), [feature]: less,
    [readme]: '<!-- matrix -->\n<!-- /matrix -->\n', [KEPT]: list(), [existence.LIST]: pairs([]), 'crates/a.rs': TESTS, 'tests/a.mjs': '', 'demo/tests/a.sh': '' });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'no matrix yet'));
  commit(root, 'two');
  const has = { ...HAS, mcp: [], webmcp: [] };
  const judged = () => heard(() => existence.main(['--write'], root, has));
  assert.match((await judged()).said, /not listed: scan\.mcp: does not apply, and scripts\/gates\/not-applicable\.json does not hold it/);
  write(root, { [existence.LIST]: pairs(['scan.mcp']) });
  const { code, said } = await judged();
  assert.equal(code, 0, said);
  assert.match(said, /new since main, for the reviewer: scan\.mcp/);
  write(root, { [existence.LIST]: pairs(['scan.mcp', 'scan.lab']) });
  assert.match((await judged()).said, /scan\.lab: is in scripts\/gates\/not-applicable\.json and applies/);
  // What main had, as a surface or as a tolerated gap, is not explained away.
  for (const [cell, on] of [['yes', 'main has it'], ['gap', 'main lists it as a gap']]) {
    write(root, { [existence.LIST]: pairs(['scan.mcp']) });
    write(root, { [readme]: readFileSync(join(root, readme), 'utf8').replace('n/a', cell) });
    git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'on main'));
    commit(root, 'after');
    const hidden = await judged();
    assert.equal(hidden.code, 1);
    assert.match(hidden.said, new RegExp(`scan\\.mcp: does not apply, and ${on}`));
  }
  assert.equal(existence.cellsOf('no table here').size, 0);
  // The file holds a second table after the matrix, whose rows name no feature.
  const two = `<!-- matrix -->\n| Feature | mcp |\n| --- | --- |\n| [Scan](scan.md) | yes |\n<!-- /matrix -->\n\n| Operation | mcp |\n| --- | --- |\n| \`scan\` | 5 |\n`;
  assert.deepEqual([...existence.cellsOf(two)], [['scan.mcp', 'yes']]);
});

test('existence: a reason answers a gap, and only a gap', () => {
  const reason = `${SCAN.replace('- Tools: weapon_scan\n', '')}- mcp: not applicable, no agent scans\n- webmcp: not applicable, no page either\n`;
  const { said, table } = matrix({ scan: reason }, { has: { ...HAS, mcp: [], webmcp: [] } });
  assert.deepEqual(said, []);
  assert.match(table, /yes \| yes \| n\/a \| yes \| n\/a \| yes/);
  assert.deepEqual(existence.judge([existence.feature('scan', reason)], { ...HAS, mcp: [], webmcp: [] }, { ...seen(FILES), site: (f) => SITE[f] ?? '', tests: TESTS }).exempt, ['scan.mcp', 'scan.webmcp']);
  assert.deepEqual(matrix({ scan: `${SCAN}- mcp: not applicable, no agent scans` }).said, ['scan.mcp: is there, and the file says it does not apply: no agent scans']);
  assert.throws(() => existence.feature('scan', '- fax: not applicable, x'), /no such surface: fax/);
});

test('existence: the program is asked, and the gate refuses a new command and a stale matrix', async () => {
  const has = existence.program(ROOT);
  assert.ok(has.command.includes('scan') && has.http.includes('/scan') && has.mcp.includes('weapon_scan') && has.rhai.includes('operate'));
  assert.throws(() => existence.program(TMP), /did not answer: cargo build/);

  const site = Object.fromEntries(Object.entries(SITE).map(([f, text]) => [`site/public/${f}`, text]));
  const readme = '.ai/repo/features/README.md';
  const root = folder({ ...FILES, '.ai/repo/features/scan.md': SCAN, [readme]: 'x\n<!-- matrix -->\n<!-- /matrix -->\ny\n',
    'scripts/gates/existence-baseline.json': list(), [existence.LIST]: '{ "pairs": [] }', 'crates/a/src/lib.rs': `"scan"\n#[cfg(test)]\n${TESTS}`, 'crates/a/benches/b.rs': '',
    'crates/a/tests/t.rs': '', 'tests/a.mjs': '', 'demo/tests/a.sh': '' });
  git(root, 'init', '-q', '-b', 'main');
  assert.throws(() => existence.main([], root, HAS), /site\/public is not built/);
  write(root, site);
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  assert.match((await heard(() => existence.main([], root, HAS))).said, /registry\.matrix: .*README\.md is stale/);
  const written = await heard(() => existence.main(['--write'], root, HAS));
  assert.equal(written.code, 0);
  assert.match(written.said, /0 surfaces do not apply, as the features' files say/);
  assert.match(readFileSync(join(root, readme), 'utf8'), /\[Scan\][\s\S]*<!-- \/matrix -->\ny\n$/);
  assert.equal((await heard(() => existence.main([], root, HAS))).code, 0);
  // The version in the name of a rule's file changes, and its id stays (12).
  rmSync(join(root, RULE_FILE));
  write(root, { [RULE_FILE.replace('.v1.', '.v2.')]: BINDS });
  assert.equal((await heard(() => existence.main([], root, HAS))).code, 0);
  // A call in a comment is no test (5).
  write(root, { 'crates/a/src/lib.rs': `"scan"\n#[cfg(test)]\n// TODO ${TESTS}\n/* ${TESTS} */\n` });
  assert.match((await heard(() => existence.main([], root, HAS))).said, /scan\.tested: no test uses scan/);
  write(root, { 'crates/a/src/lib.rs': `"scan"\n#[cfg(test)]\n${TESTS}` });
  const grown = await heard(() => existence.main([], root, { ...HAS, command: ['scan', 'arsenal'] }));
  assert.equal(grown.code, 1);
  assert.match(grown.said, /refused, not listed: registry\.command: no feature names arsenal/);
});

const CI = ['.ai/repo/ci', '.ai/repo/policy.yaml', '.github', '.githooks', 'justfile'];
/** The gate on this repository's own files, with one of them changed. */
function changed(file, from, to) {
  const root = folder({});
  for (const path of CI) cpSync(join(ROOT, path), join(root, path), { recursive: true });
  const text = readFileSync(join(root, file), 'utf8');
  assert.ok(typeof from === 'string' ? text.includes(from) : from.test(text), `${file} holds ${from}`);
  writeFileSync(join(root, file), text.replace(from, () => to));
  return heard(() => ci.main(root));
}

/** The gate on this repository's own files after `change`, which gets the folder. */
function altered(change) {
  const root = folder({});
  for (const path of CI) cpSync(join(ROOT, path), join(root, path), { recursive: true });
  change(root);
  return heard(() => ci.main(root));
}

test('proofs: every model shares cases with the code, or its reason is listed', async () => {
  assert.equal((await heard(() => proofs.main(ROOT))).code, 0);
  const put = (unasked, name) => ({
    'tests/proof-cases.json': JSON.stringify({ about: 'x', unasked, [name]: [{ in: {}, out: 1 }] }),
    'scripts/gates/proofs-baseline.json': JSON.stringify({ entries: [{ check: 'Weapon.holds', finding: 'no question of lean/Check.lean reaches it', reason: 'r', issue: 'i' }] }),
    // The name alone, away from the file with the cases, is no test of them.
    'crates/a/src/a.rs': 'include_str!("tests/proof-cases.json"); asked("score", x); all["depth"]',
    'crates/a/src/b.rs': 'asked("covers", x)',
  });
  const root = folder(put(['Weapon.holds'], 'score'));
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  for (const [unasked, name, refused] of [
    [['Weapon.holds'], 'score', null], [['Weapon.holds'], 'depth', null],
    [['Weapon.holds', 'Weapon.covers'], 'score', /not listed: Weapon\.covers: no question of lean\/Check\.lean reaches it/],
    [['Weapon.holds'], 'covers', /not listed: covers: no Rust test takes its cases from tests\/proof-cases\.json/],
    [[], 'score', /no longer fails, take it out of scripts\/gates\/proofs-baseline\.json: Weapon\.holds/],
  ]) {
    write(root, put(unasked, name));
    const { code, said } = await heard(() => proofs.main(root));
    assert.equal(code, refused ? 1 : 0, said);
    if (refused) assert.match(said, refused);
  }
});

test('read: a version goes out with texts that somebody has read', async () => {
  const LIST = 'docs/readings.json';
  const root = folder({
    'Cargo.toml': '[workspace.package]\nversion = "0.1.0"\n', 'README.md': 'One.\n<!-- derived:a -->\nold\n<!-- /derived -->\n',
    'docs/adr/1.md': 'kept', 'docs/a.md': 'Two.', 'site/i18n/topics/t.toml': 'en = "Three."', [LIST]: '{ "about": "x", "readings": [], "texts": {} }',
  });
  git(root, 'init', '-q', '-b', 'main');
  commit(root, 'one');
  const ask = (options = [], today = '2027-01-10') => heard(() => read.main(options, root, today));
  const refuses = async (why, today) => {
    const { code, said } = await ask([], today);
    assert.equal(code, why ? 1 : 0, said);
    if (why) assert.match(said, why);
    return said;
  };
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'two'));
  commit(root, 'three');
  await refuses(/holds no reading/);
  for (const [options, why] of [[['--record'], /by whom/], [['--record', 'a reader'], /how many sentences/], [['--record', 'a reader', '-1'], /how many sentences/]]) {
    const { code, said } = await ask(options);
    assert.equal(code, 1);
    assert.match(said, why);
  }
  assert.match((await ask(['--record', 'a reader', '2', '#66'])).said, /3 texts of version 0\.1\.0 are read, as of 2027-01-10/);
  const { about, readings, texts } = JSON.parse(readFileSync(join(root, LIST), 'utf8'));
  assert.deepEqual([about, readings], ['x', [{ date: '2027-01-10', version: '0.1.0', reader: 'a reader', wrong: 2, open: ['#66'] }]]);
  assert.deepEqual(Object.keys(texts), ['README.md', 'docs/a.md', 'site/i18n/topics/t.toml']);
  assert.match(await refuses(), /OK, 3 texts, 0 changed/);

  // Between two versions a text may change, and a list that a program writes changes nothing.
  write(root, { 'docs/a.md': 'Two, better.', 'README.md': 'One.\n<!-- derived:a -->\nnew\n<!-- /derived -->\n' });
  assert.match(await refuses(), /1 changed or new since the last reading/);
  assert.match((await ask(['--list'])).said, /^docs\/a\.md\n/);
  await refuses(null, '2027-02-09');
  await refuses(/is 31 days old, and 30 are the most/, '2027-02-10');
  await refuses(/is in the future/, '2027-01-09');

  // A new version needs a reading of its own, of these very texts.
  write(root, { 'Cargo.toml': '[workspace.package]\nversion = "0.2.0"\n' });
  await refuses(/nobody has read the texts for version 0\.2\.0; the last reading was of 0\.1\.0/);
  await ask(['--record', 'a reader', '0'], '2027-01-11');
  await refuses(null, '2027-01-11');
  write(root, { 'docs/a.md': 'Two, worse.' });
  await refuses(/version 0\.2\.0 is new, and docs\/a\.md is not as it was read on 2027-01-11/, '2027-01-11');

  // What was recorded stays.
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'four'));
  commit(root, 'five');
  await refuses(null, '2027-01-11');
  const kept = JSON.parse(readFileSync(join(root, LIST), 'utf8'));
  const put = (all) => write(root, { [LIST]: JSON.stringify({ ...kept, readings: all }) });
  const [one, two] = kept.readings;
  put([{ ...one, wrong: 0 }, two]);
  await refuses(/the reading of 2027-01-10 was changed or taken out/, '2027-01-11');
  put([one, two, { ...one, version: '0.2.0' }]);
  await refuses(/the reading of 2027-01-10 stands after a later one/, '2027-01-11');
  put([one, two, { ...two, date: 'today' }]);
  await refuses(/has no date: today/, '2027-01-11');
});

/** A rule file with what holds it. */
const RULE = (held, head = 'class: blocking') => `---\nid: project.x\ntitle: X\nstatus: active\n${head}\n---\n\n# Verification\n\n\`\`\`json\n${JSON.stringify(held)}\n\`\`\`\n`;

test('rules: a rule names what holds it, and a gate its rule', async () => {
  assert.equal((await heard(() => rules.main([], ROOT))).code, 0);
  const files = {
    '.ai/repo/ci/gates.yaml': 'gates:\n  - id: all\n    runs: bash scripts/all.sh\n    summary: s\n  - id: real\n    runs: bash scripts/real.sh\n    summary: r\n',
    'scripts/all.sh': 'cargo llvm-cov --workspace\nnode tests/a.mjs\nfor f in docs/*/run*.mjs; do node "$f"; done\n', 'scripts/real.sh': 'cargo test --test b -- --ignored\n',
    'tests/a.mjs': "import './b.mjs';", 'tests/b.mjs': "import './a.mjs';", 'tests/alone.mjs': '', 'docs/x/run.mjs': '',
    'crates/a.rs': '#[test]\nfn holds() {}\n#[tokio::test]\n#[ignore = "real"]\nasync fn asks() {}\nfn helper() {}\n// fn gone() was here, #[test] fn gone() {}\n',
    'crates/none.rs': '// #[test]\nfn helper() {}\n',
    '.ai/repo/rules/project/README.md': '<!-- held-by -->\n<!-- /held-by -->\n',
    'scripts/gates/rules-baseline.json': JSON.stringify({ entries: [] }),
  };
  const good = { gates: ['all', 'real'], tests: ['crates/a.rs::holds', 'crates/a.rs::asks', 'tests/b.mjs', 'docs/x/run.mjs', 'crates/a.rs'] };
  const file = '.ai/repo/rules/project/x.v1.md';
  const root = folder({ ...files, [file]: RULE(good) });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  const judged = (options = ['--write']) => heard(() => rules.main(options, root));
  const { code, said } = await judged();
  assert.equal(code, 0, said);
  assert.match(readFileSync(join(root, '.ai/repo/rules/project/README.md'), 'utf8'), /\| \[X\]\(x\.v1\.md\) \| all, real \|[\s\S]*\| real \| r \| \[X\]\(x\.v1\.md\) \|/);
  assert.equal((await judged([])).code, 0);
  const cases = [
    [RULE(good).replace(/```json[\s\S]*/, ''), /project\.x: does not say which gates and tests hold it/],
    [RULE({ gates: ['all', 'real'], tests: [] }), /does not say which gates and tests hold it/],
    [RULE({ ...good, gates: ['all', 'real', 'gone'] }), /names the gate gone, which gates\.yaml does not have/],
    [RULE({ ...good, tests: ['tests/gone.mjs'] }), /names tests\/gone\.mjs, which is not there/],
    [RULE({ ...good, tests: ['crates/a.rs::hold'] }), /names crates\/a\.rs::hold, which is no test/],
    // A comment and a helper hold nothing (4).
    [RULE({ ...good, tests: ['crates/a.rs::gone'] }), /names crates\/a\.rs::gone, which is no test/],
    [RULE({ ...good, tests: ['crates/a.rs::helper'] }), /names crates\/a\.rs::helper, which is no test/],
    [RULE({ ...good, tests: ['crates/none.rs'] }), /names crates\/none\.rs, which is no test/],
    [RULE({ ...good, tests: ['tests/alone.mjs'] }), /names tests\/alone\.mjs, which none of its gates runs/],
    [RULE({ ...good, gates: ['all'] }), /names crates\/a\.rs::asks, which none of its gates runs[\s\S]*real: no project rule names this gate/],
    [RULE(good, 'class: advisory'), /project\.x: binds nobody: its status is active and its class advisory[\s\S]*all: no project rule names this gate/],
    [RULE(good, 'class: blocknig'), /project\.x: has the class blocknig, which is none of blocking, advisory/],
    [RULE(good, ''), /project\.x: has the class undefined/],
    [RULE(good).replace('status: active', 'status: deprecated'), /project\.x: binds nobody: its status is deprecated and its class blocking/],
    [RULE(good).replace('status: active', 'status: on'), /project\.x: has the status on, which is none of/],
    [good.gates.join(' '), /x\.v1\.md: has the status undefined/],
  ];
  for (const [text, why] of cases) {
    write(root, { [file]: text });
    const told = await judged();
    assert.equal(told.code, 1, `${why}`);
    assert.match(told.said, why);
  }
  // A file under another name is a rule too.
  write(root, { [file]: RULE(good), '.ai/repo/rules/project/other.md': RULE(good, 'class: advisory').replace('project.x', 'project.other') });
  assert.match((await judged()).said, /project\.other: binds nobody/);
  rmSync(join(root, '.ai/repo/rules/project/other.md'));
  write(root, { [file]: RULE(good).replace('title: X', 'title: Y') });
  assert.match((await judged([])).said, /README\.md is stale: node scripts\/gates\/rules\.mjs --write/);
});

test('generated: the list names everything a program writes, writes it again and asks its checks', async () => {
  const judged = await heard(() => generated.main([], ROOT));
  assert.equal(judged.code, 0, judged.said);
  assert.ok(generated.shape('a/**')('a/b/c.rs') && generated.shape('**Cargo.toml')('x/Cargo.toml') && !generated.shape('a/*.md')('a/b/c.md'));

  const entry = { files: ['a.md#list', 'b.json'], from: ['src/*.txt'], write: 'bash make.sh --write', check: 'bash make.sh --check', gate: 'made', hook: true };
  const far = { files: ['far.json'], from: ['src/*.txt'], measured: 'by hand', check: 'bash make.sh --far', gate: 'far', needs: 'a radio' };
  const make = '#!/usr/bin/env bash\nif [ "$1" == "--write" ]; then { echo "<!-- list -->"; cat src/one.txt; echo "<!-- /list -->"; } > a.md; cp src/one.txt b.json; exit; fi\n[ "$1" == "--check" ] && cmp -s src/one.txt b.json\n';
  const files = {
    'scripts/gates/generated.json': JSON.stringify({ entries: [entry, far] }),
    '.ai/repo/ci/gates.yaml': 'gates:\n  - id: made\n    runs: bash make.sh --check\n    summary: s\n  - id: far\n    runs: bash make.sh --far\n    summary: s\n',
    'make.sh': make, 'src/one.txt': 'one\n', 'a.md': '<!-- list -->\none\n<!-- /list -->\n', 'b.json': 'one\n', 'far.json': '{}',
  };
  const list = (...entries) => JSON.stringify({ entries });
  const cases = [
    [{}, null],
    [{ 'scripts/gates/generated.json': list(entry, { ...far, measured: '' }) }, /far\.json: needs one of write and measured/],
    [{ 'scripts/gates/generated.json': list({ files: ['a.md#list', 'b.json'], write: 'x', check: 'y', gate: 'z' }) }, /a\.md#list: needs from/],
    [{ 'scripts/gates/generated.json': list({ ...entry, files: ['a.md#list', 'a.md#other', 'b.json', 'gone.json'] }, far) }, /a\.md#other is not there[\s\S]*gone\.json is not there/],
    [{ 'scripts/gates/generated.json': list({ ...entry, from: ['lib/*'] }, far) }, /its source lib\/\* is not there/],
    [{ 'scripts/gates/generated.json': list({ ...entry, write: 'bash other.sh' }, far) }, /other\.sh is not there/],
    [{ 'scripts/gates/generated.json': list({ ...entry, gate: 'far' }, far) }, /the gate far does not run `bash make\.sh --check`/],
    [{ 'scripts/gates/generated.json': list({ ...entry, gate: 'gone' }, far) }, /the gate gone does not run/],
    [{ 'scripts/gates/generated.json': list({ ...entry, check: 'cargo check' }, far) }, /the gate made does not run `cargo check`/],
    [{ 'new.md': '<!-- table -->\n1\n<!-- /table -->\n' }, /new\.md#table is generated, and no entry names it/],
    [{ 'scripts/gates/generated.json': list({ ...entry, files: ['**.md#li*', 'b.json'] }, far), 'new.md': '<!-- list -->\n1\n<!-- /list -->\n' }, null],
    [{ 'new.json': '{ "about": "Written by make.sh --write" }' }, /new\.json is generated, and no entry names it/],
    // Each way to say so (14).
    ...["if (process.argv.includes('--write')) go();", "if (process.argv[2] === '--write') go();", 'const own = new Set(["--check"]);'].map((text) => [{ 'new.mjs': text }, /new\.mjs writes or checks something, and no entry names it/]),
    ...['case "$1" in --write) go ;; esac', 'case "$1" in\n  -w | --write | x) go ;;\nesac', '[ "$1" = "--check" ] && go'].map((text) => [{ 'new.sh': text }, /new\.sh writes or checks something/]),
    [{ 'new.sh': 'cargo fmt --all --check\n# --write) of old\n', 'new.mjs': "// takes '--write'\n" }, null],
    ...[['new.md', '<!-- Generated by new.sh -->\n'], ['new.toml', '# generated by new.sh\n'], ['new.rs', '// @generated by x\n'], ['new.yaml', '# GENERATED BY x\n']].map(([file, text]) => [{ [file]: text }, new RegExp(`${file} is generated, and no entry names it`)]),
  ];
  const at = (change) => {
    const root = folder({ ...files, ...change });
    git(root, 'init', '-q', '-b', 'main');
    commit(root, 'one');
    return root;
  };
  for (const [change, why] of cases) {
    const { code, said } = await heard(() => generated.main([], at(change)));
    assert.equal(code, why ? 1 : 0, `${why}: ${said}`);
    if (why) assert.match(said, why);
  }

  const root = at({});
  const asked = async (...options) => heard(() => generated.main(options, root));
  assert.equal((await asked('--check')).code, 0);
  write(root, { 'b.json': 'by hand\n' });
  const refused = await asked('--check');
  assert.equal(refused.code, 1);
  assert.match(refused.said, /bash make\.sh --check refuses/);
  assert.match(refused.said, /not done, far\.json needs a radio/);
  assert.equal((await asked('--write')).code, 0);
  assert.equal(readFileSync(join(root, 'b.json'), 'utf8'), 'one\n');
  assert.match((await asked('--check', '--all')).said, /bash make\.sh --far refuses/);

  // The hook: nothing due, a source staged, a file its author has not staged whole, a writer that fails.
  assert.equal((await asked('--staged')).code, 0);
  write(root, { 'src/one.txt': 'two\n' });
  git(root, 'add', 'src/one.txt');
  assert.match((await asked('--staged')).said, /b\.json written again and staged/);
  assert.equal(git(root, 'show', ':b.json'), 'two');
  write(root, { 'src/one.txt': 'three\n' });
  git(root, 'add', 'src/one.txt');
  write(root, { 'b.json': 'mine\n' });
  const mixed = await asked('--staged');
  assert.equal(mixed.code, 1);
  assert.match(mixed.said, /b\.json is generated and holds changes that are not staged/);
  assert.equal(git(root, 'show', ':b.json'), 'two');
  // The author stages one state of the source and works on: the file must not tell the later one.
  git(root, 'add', 'b.json');
  write(root, { 'src/one.txt': 'four\n' });
  const ahead = await asked('--staged');
  assert.equal(ahead.code, 1);
  assert.match(ahead.said, /b\.json was written from src\/one\.txt, which this commit leaves out/);
  assert.equal(git(root, 'show', ':b.json'), 'three');
  assert.equal(readFileSync(join(root, 'b.json'), 'utf8'), 'three\n');
  // A source that is staged whole again passes, and so does one whose change alters nothing.
  git(root, 'add', 'src/one.txt');
  assert.equal((await asked('--staged')).code, 0);
  assert.equal(git(root, 'show', ':b.json'), 'four');
  write(root, { 'make.sh': 'exit 3\n' });
  assert.match((await asked('--staged')).said, /bash make\.sh --write failed/);
});

test('sources: a comment, a string and a block are told from what runs', () => {
  const { bareOf, codeOf, commandsOf, testsOf } = sources;
  const rust = 'let a = "// no"; // x\nlet b = r#""q" // no"#; /* y\n z */ let c = \'"\'; let d: &\'a str = "\\"";\n';
  assert.equal(codeOf('a.rs', rust), 'let a = "// no"; \nlet b = r#""q" // no"#; \n let c = \'"\'; let d: &\'a str = "\\"";\n');
  assert.equal(bareOf('a.rs', rust), 'let a = ""; \nlet b = ""; \n let c = ""; let d: &\'a str = "";\n');
  const js = 'const a = /["\'`/]/g; // x\nconst b = `${c("`")} // no ${`in ${d}`} \\` e`; /* y */\nconst f = 1 / 2; // z\n';
  assert.equal(codeOf('a.mjs', js), 'const a = /["\'`/]/g; \nconst b = `${c("`")} // no ${`in ${d}`} \\` e`; \nconst f = 1 / 2; \n');
  assert.match(bareOf('a.mjs', js), /const b = ``; \nconst f/);
  assert.equal(codeOf('a.mjs', 'a = `open'), 'a = `open');
  assert.equal(codeOf('a.lean', '/- x\n -/ def a := "--" -- y\n'), '\n def a := "--" \n');
  assert.throws(() => codeOf('a.txt', ''), /a\.txt is no source/);
  const shell = 'set -e # x\ncat <<EOF\nnode no.mjs # it\'s\nEOF\nnode \\\n  a.mjs ${b#c}\nif x; then\n  node no.mjs\nfi\nf() {\n  node no.mjs\n}\necho "\\"#" \\#\nexit 0\nnode no.mjs\n';
  assert.deepEqual(commandsOf(shell), ['set -e', 'cat', 'node a.mjs ${b#c}', 'echo "\\"#" \\#', 'exit 0']);
  // Before `set -e` and after `set +e` a command may fail unseen.
  assert.deepEqual(commandsOf('node no.mjs\nset -euo pipefail\nnode a.mjs\nset +e\nnode no.mjs\n'), ['set -euo pipefail', 'node a.mjs']);
  assert.deepEqual(testsOf('#[test]\nfn a() {}\n    #[tokio::test(flavor = "x")]\n    #[ignore = "why"]\n    async fn b() {}\n// #[test]\nfn c() {}\nlet d = "#[test] fn d()";\n#[cfg(test)]\nmod t {}\n'),
    [{ name: 'a', ignored: false }, { name: 'b', ignored: true }]);
});

test('sources: no gate opens a file by itself', () => {
  const own = sources.sources(ROOT);
  assert.throws(() => own.text('scripts/lean.sh'), /is a source: a gate asks for its code/);
  assert.equal(own.text('no/such.md'), '');
  const opens = (code) => /readFile|createReadStream|\bopen(?:Sync)?\(|readSync/.test(code);
  assert.ok(opens(sources.codeOf('a.mjs', "import { readFileSync as f } from 'node:fs';")));
  // The audit serves the built site and hashes the audit it was given: bytes, and no reading of either.
  // The report of the coverage is no file of the repository.
  const may = ['scripts/gates/sources.mjs', 'scripts/gates/site-audit.mjs', 'scripts/gates/regions.mjs'];
  const gates = own.files().filter((f) => /^scripts\/gates\/.*\.mjs$/.test(f));
  assert.deepEqual(gates.filter((f) => opens(own.code(f))).sort(), may.sort());
});

/** This repository in a folder, with a base commit: a plant is put in, judged by a gate and taken out. */
const copy = (() => {
  let root;
  return () => {
    if (root) return root;
    root = folder({});
    for (const file of sources.sources(ROOT).files().filter((f) => !f.startsWith('external/'))) {
      mkdirSync(dirname(join(root, file)), { recursive: true });
      cpSync(join(ROOT, file), join(root, file));
    }
    git(root, 'init', '-q', '-b', 'main');
    git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
    commit(root, 'two');
    return root;
  };
})();
async function planted(gate, plants) {
  const root = copy();
  const passed = [];
  for (const [file, change, why] of plants) {
    const before = readFileSync(join(root, file), 'utf8');
    const after = change(before);
    assert.notEqual(after, before, `${file}: ${why}`);
    write(root, { [file]: after });
    const { code, said } = await heard(() => gate([], root));
    if (code !== 1 || !why.test(said)) passed.push(`${why}: ${said}`);
    write(root, { [file]: before });
  }
  assert.deepEqual(passed, []);
  assert.equal((await heard(() => gate([], root))).code, 0);
}
const swap = (from, to) => (text) => text.replace(from, () => to);

test('the review of 2026-12-30: a check that does not run, a test that is gone and cases nobody asks', async () => {
  const build = 'scripts/site-build.sh';
  const cards = 'node scripts/cards.mjs --check\n';
  const lost = (what) => new RegExp(`the gate site does not run \`node scripts/${what}\\.mjs --check\``);
  await planted(generated.main, [
    [build, swap(cards, ''), lost('cards')],
    [build, swap(cards, `# ${cards}`), lost('cards')],
    [build, swap('node scripts/editor-build.mjs', '# node scripts/editor-build.mjs'), lost('editor-build')],
    [build, swap(cards, 'node scripts/cards.mjs --check || true\n'), lost('cards')],
    [build, swap(cards, `if false; then\n${cards}fi\n`), lost('cards')],
    [build, swap(cards, `set +e\n${cards}`), lost('cards')],
  ]);
  const rule = (name) => new RegExp(`names crates/weapon/tests/rules\\.rs::${name}, which is no test`);
  const holds = 'crates/weapon/tests/rules.rs';
  await planted(rules.main, [
    [holds, swap(/#\[test\]\nfn nothing_private_is_published[\s\S]*?\n}\n/, '// nothing_private_is_published was here\n'), rule('nothing_private_is_published')],
    ['.ai/repo/rules/project/nothing-private-is-published.v1.md', swap('rules.rs::nothing_private_is_published', 'rules.rs::tracked'), rule('tracked')],
  ]);
  await planted((options, root) => proofs.main(root), [
    ['crates/weapon-core/tests/proof_cases.rs', swap(/#\[test\]\nfn the_exec_gate_answers_as_its_model[\s\S]*?\n}\n/, '// asked("exec", later);\n'), /not listed: exec: no Rust test takes its cases/],
  ]);
  await planted(numbers.main, ['5-10 minutes', '41/50 hosts', '41 `alerts`', '41 *hosts*', '41&nbsp;hosts', '41 "hosts"']
    .map((said) => ['docs/reactions.md', (text) => `${text}\nIt takes ${said}.\n`, /not listed: docs\/reactions\.md: (?:5-10 minutes|41\/50 hosts|41 alerts|41.hosts)/]));
});

test('translations: a Czech document says what its English says today', async () => {
  const judged = await heard(() => translations.main([], ROOT));
  assert.equal(judged.code, 0, judged.said);

  const en = '# One\n\n[Česky](a.cs.md)\n\n## Two\n\nAt most 10,000 values of `x.y`, 2.5 MiB.\n\n<!-- settings -->\nold 7\n<!-- /settings -->\n\n```sh\nweapon list # all\n```\n';
  const cs = '# Jedna\n\n[English](a.md)\n\n## Dvě\n\nNejvýš 10 000 hodnot `x.y`, 2,5 MiB.\n\n<!-- settings -->\nstaré 8\n<!-- /settings -->\n\n```sh\nweapon list # vše\n```\n';
  const made = `<!-- of: ${translations.mark(en)} -->\n${cs}`;
  const of = (english, czech) => translations.faults('docs/a.md', 'docs/a.cs.md', (f) => ({ 'docs/a.md': english, 'docs/a.cs.md': czech })[f]);
  assert.deepEqual(of(en, made), []);
  // A block inside a list is indented, and its marks are not those of a name.
  const inList = (text, words) => `${text}\n1. ${words}\n\n   \`\`\`sh\n   weapon jobs m\n   \`\`\`\n\n   ${words} \`y\`.\n`;
  const [listed, told] = [inList(en, 'Look'), inList(cs, 'Podívejte se')];
  const twin = `<!-- of: ${translations.mark(listed)} -->\n${told}`;
  assert.deepEqual(of(listed, twin), []);
  const drawn = (text, words, to = 'B') => `${text}\n\`\`\`mermaid\nA["${words}"] --> ${to}\n\`\`\`\n`;
  const drawing = drawn(en, 'modes');
  const theirs = (to) => `<!-- of: ${translations.mark(drawing)} -->\n${drawn(cs, 'režimy', to)}`;
  assert.deepEqual(of(drawing, theirs('B')), []);
  assert.match(of(drawing, theirs('C')).join(), /^the blocks are not/);
  assert.match(of(listed, twin.replace('jobs m', 'jobs n')).join(), /^the blocks are not/);
  assert.equal(translations.mark(en.replace('old 7', 'new 9')), translations.mark(en), 'a list that a program writes changes no mark');
  assert.deepEqual(of('', made), ['its English, docs/a.md, is not there']);
  const stale = /not made from today's English/;
  for (const [english, czech, why] of [
    [en.replace('At most', 'At least'), made, stale],
    [en, cs, stale],
    [en, made.replace('10 000', '1 000'), /lacks the number 10000;the English has no number 1000$/],
    [en, made.replace('`x.y`', '`x.z`'), /lacks the name x\.y;the English has no name x\.z$/],
    [en, made.replace('## Dvě', '### Dvě'), /^the headings are not/],
    [en, made.replace('weapon list', 'weapon jobs'), /^the blocks are not/],
    [en, made.replace('(a.md)', '(b.md)'), /do not link to each other/],
  ]) assert.match(of(english, czech).join(';'), why);

  const LIST = 'scripts/gates/translations-baseline.json';
  const root = folder({ [LIST]: list(), 'docs/a.md': en, 'docs/a.cs.md': cs, 'docs/adr/0001-x.md': 'x', 'AGENTS.md': 'x' });
  git(root, 'init', '-q', '-b', 'main');
  commit(root, 'one');
  git(root, 'update-ref', 'refs/remotes/origin/main', 'HEAD');
  commit(root, 'two');
  const asked = (...options) => heard(() => translations.main(options, root));
  assert.match((await asked()).said, stale);
  assert.equal((await asked('--made', 'docs/a.cs.md')).code, 0);
  assert.equal((await asked()).code, 0);
  assert.equal(readFileSync(join(root, 'docs/a.cs.md'), 'utf8'), made);
  await asked('--made', 'docs/a.cs.md');
  assert.equal(readFileSync(join(root, 'docs/a.cs.md'), 'utf8'), made, 'the mark stands once');
  for (const wrong of ['docs/a.md', 'docs/b.cs.md']) assert.throws(() => translations.main(['--made', wrong], root), /is no Czech document beside its English/);
  write(root, { 'docs/b.md': '# B\n' });
  assert.match((await asked()).said, /not listed: docs\/b\.md: has no Czech twin/);
  write(root, { [LIST]: list(entry('docs/b.md', 'has no Czech twin')) });
  assert.match((await asked()).said, /which only shrinks: docs\/b\.md/);
});

test('experiments: a file is left out by its name alone, and only one that another takes', () => {
  const { code, files } = sources.sources(ROOT);
  const all = files().filter((f) => /^docs\/experiments\/[^/]+\/[^/]+\.mjs$/.test(f));
  const shared = all.filter((f) => f.endsWith('.shared.mjs'));
  const taken = (file) => all.some((f) => f !== file && code(f).includes(`/${file.split('/').at(-1)}'`));
  assert.deepEqual(shared.filter((f) => !taken(f)), []);
  const root = folder({ 'docs/experiments/new-one/run.mjs': 'export const ports = 3; process.exit(1);\n', 'docs/experiments/a/run.mjs': 'export {};\n',
    'docs/experiments/a/x.shared.mjs': 'process.exit(1);\n', weapon: '' });
  mkdirSync(join(root, 'scripts'));
  cpSync(join(ROOT, 'scripts/experiments.sh'), join(root, 'scripts/experiments.sh'));
  chmodSync(join(root, 'weapon'), 0o755);
  const run = spawnSync('bash', ['scripts/experiments.sh', 'weapon'], { cwd: root, encoding: 'utf8' });
  assert.equal(run.status, 1);
  assert.match(run.stdout, /FAILED: docs\/experiments\/new-one\/run\.mjs\n2 experiments, 1 failed/);
});

test('address: the site has one, and a configuration without it is refused', () => {
  assert.equal(address.address('base_url = "https://a.example/b"\n'), 'https://a.example/b/');
  assert.throws(() => address.address('title = "x"'), /names no base_url/);
  assert.ok(address.SITE.endsWith('/'));
  assert.equal(address.repository('repository = "https://github.com/a/b-c"\n'), 'a/b-c');
  assert.throws(() => address.repository('repository = "https://example.com/a/b"'), /names no repository/);
  assert.match(address.REPOSITORY, /^[\w-]+\/[\w-]+$/);
});

test('uses: a capability that nothing runs is refused unless it is listed with its reason', async () => {
  const kept = 'scripts/gates/uses-baseline.json';
  const root = folder({ [kept]: list(entry('uses', 'local-a')) });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  const found = [{ check: 'uses', finding: 'local-a', why: [] }];
  assert.equal((await heard(() => uses.main(root, found))).code, 0);
  const more = await heard(() => uses.main(root, [...found, { check: 'uses', finding: 'local-b', why: [] }]));
  assert.equal(more.code, 1);
  assert.match(more.said, /not listed: uses: local-b/);
  assert.match((await heard(() => uses.main(root, []))).said, /no longer fails, take it out of .*: uses: local-a/);
  // The programs are asked about this repository, and one that cannot answer says why.
  assert.ok(uses.alone(ROOT).every((f) => f.check === 'uses' && f.finding.startsWith('local-')));
  assert.throws(() => uses.alone(ROOT, join(TMP, 'no-site')), /weapon-site .* did not answer/);
});

test('papers: an article below the bar is refused unless it is listed, and one above it leaves the list', async () => {
  const kept = 'scripts/gates/papers-baseline.json';
  const root = folder({ [kept]: list(entry('paper', 'topics/a'), entry('connections', 'topics/a: theorems')) });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  const found = [{ check: 'paper', finding: 'topics/a', why: ['0 figures'] }, { check: 'connections', finding: 'topics/a: theorems', why: [] }];
  assert.equal((await heard(() => papers.main(root, found))).code, 0);
  const more = await heard(() => papers.main(root, [...found, { check: 'connections', finding: 'services/b: benchmarks', why: [] }]));
  assert.equal(more.code, 1);
  assert.match(more.said, /not listed: connections: services\/b: benchmarks/);
  assert.match((await heard(() => papers.main(root, found.slice(1)))).said, /no longer fails, take it out of .*: paper: topics\/a/);
  // The program of the site is asked about this repository, and one that cannot answer says why.
  assert.ok(papers.lacking(ROOT).every((f) => ['paper', 'connections'].includes(f.check)));
  assert.throws(() => papers.lacking(ROOT, join(TMP, 'no-site')), /weapon-site papers did not answer/);
});

test('numbers: a number in a text has a claim, a program or a cited work behind it', async () => {
  const judged = await heard(() => numbers.main([], ROOT));
  assert.equal(judged.code, 0, judged.said);

  const claims = numbers.claims('# file = "no.md"\n[[claim]]\nfile = "docs/a.md"\nsays = [\n  "takes {a/b} seconds and {a/c:w} pages of 7 files",\n  "ends with {a/d}",\n]\n\n[[list]]\nfile = "docs/a.md"\nin = "Seven"\nof = "tools"\n[list.names]\na = "7 files"\n\n[[claim]]\nfile = "docs/b.md"\nsays = ["{a/e} doors"]\n');
  const says = claims.get('docs/a.md');
  assert.equal(says.length, 2);
  assert.deepEqual([...claims.keys()], ['docs/a.md', 'docs/b.md']);
  const cases = [
    ['It takes **10,000** seconds and four\npages of 7 files.', says, ['7 files']],
    ['It takes [10](test:a/b) seconds and four pages of 7 files. It ends with 22 steps.', says, ['7 files']],
    ['It takes 10 seconds.', says, ['10 seconds']],
    ['Of 99.8 % and 10 000 lidí, 10 MiB.\n\n| 41 alerts |\n- 3 pages\n1. The first', [], ['99.8 %', '10 000 lidí', '10 MiB', '41 alerts', '3 pages']],
    // Two numbers for one noun, and marks around either (15).
    ['It takes 5-10 minutes, 41/50 hosts, 41 `alerts`, 41 *hosts*, *7* tools, 8&nbsp;ports, 9 "doors" and 3 `--flags`.', [], ['5-10 minutes', '41/50 hosts', '41 alerts', '41 hosts', '7 tools', '8 ports', '9 doors', '3 flags']],
    ['Act 264/2025 Coll. and 4 `7x`, 2026-12-29 nine.', [], []],
    ['In 2026 nothing, 27 December, 1.59.0 with, 4 and 5, `12 files`, [x](a/9 b), port 80.', [], []],
    ['They saw 31 % of them [@seen]. We saw 32 % of them.', [], ['32 %']],
    ['<!-- derived:x -->\n5 tools\n<!-- /derived -->\n```sh\n6 tools\n```\n7 tools', [], ['7 tools']],
  ];
  for (const [text, held, found] of cases) assert.deepEqual(numbers.loose(text, 'docs/a.md', held), found, text);
  assert.deepEqual(numbers.loose('rate = 80 # 80 packets\nen = "8 packets\\n9 hosts"\n', 'site/i18n/a.toml'), ['8 packets', '9 hosts']);
  assert.deepEqual(numbers.loose('links = "9 roads"\ntext = """\nlinks 41 hosts\ncode of 3 doors\n"""\n', 'site/i18n/a.toml'), ['41 hosts', '3 doors']);
  // The mark of a translated text is none, but what stands in the text is.
  assert.deepEqual(numbers.loose('a = { cs = "84 dveří", of = "84ef2430" }\n', 'site/i18n/a.toml'), ['84 dveří']);

  // An address in a law is no count, and a calculation holds its numbers in the text it names alone.
  const law = 'Podle § 1487 občanského zákoníku, §§ 172, 173 a 189 ZŘS, čl. 6 odst. 1 GDPR a § 35b notářského řádu do 15 dnů.';
  assert.deepEqual(numbers.loose(law, 'docs/a.md'), ['15 dnů']);
  const results = numbers.calculated([{ text: 'docs/a.md', numbers: ['73.9', '2200'] }, { text: 'docs/a.md', numbers: ['41'] }]);
  const example = '73.9 % of it, 73,9 % z něj, 2,200 crowns, 2 200 korun, 41 steps, 42 steps.';
  assert.deepEqual(numbers.loose(example, 'docs/a.md', [], results.get('docs/a.md')), ['42 steps']);
  assert.equal(results.get('docs/b.md'), undefined);

  const LIST = 'scripts/gates/numbers-baseline.json';
  const root = folder({ 'README.md': '3 tools and 4 doors.\n', 'docs/adr/1.md': '9 lives\n', 'docs/claims.toml': '', [LIST]: list(entry('README.md', '3 tools; 4 doors')) });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  const asked = (...options) => heard(() => numbers.main(options, root));
  assert.equal((await asked()).code, 0);
  assert.match((await asked('--list')).said, /README\.md: 3 tools; 4 doors/);
  write(root, { 'README.md': '3 tools and 5 doors.\n' });
  const refused = await asked();
  assert.equal(refused.code, 1);
  assert.match(refused.said, /not listed: README\.md: 5 doors[\s\S]*no longer fails[^\n]*4 doors/);
  write(root, { [LIST]: list(entry('README.md', '3 tools; 5 doors')) });
  assert.match((await asked()).said, /only shrinks: README\.md: 5 doors/);
  write(root, { 'README.md': '3 tools.\n', [LIST]: list(entry('README.md', '3 tools')) });
  assert.equal((await asked()).code, 0);
});

test('ci model: this repository agrees with itself', async () => {
  assert.equal((await heard(() => ci.main())).code, 0);
  assert.match((await heard(() => ci.main(TMP))).said, /gates\.yaml is missing/);
});

const RUST_CHECKOUT = '          fetch-depth: 0\n      - name: Rust as rust-toolchain.toml pins it\n        run: rustup toolchain install\n      - name: Show toolchain\n';
const SITE_CHECKOUT = '          fetch-depth: 0\n      - name: What the tests of this run said\n';

test('ci model: each way out is refused', async () => {
  const [model, policy, action, flow, hook] = ['.ai/repo/ci/gates.yaml', '.ai/repo/policy.yaml', '.github/actions/site/action.yml', '.github/workflows/ci.yml', '.githooks/pre-push'];
  const audited = '      run: node scripts/gates/site-audit.mjs\n';
  const loose = /the step "[^"]+" of the job \w+ may be skipped or ignored/;
  const more = /the step "[^"]+" of the job \w+ does more than its gates/;
  const step = (name, line, in_ = '    ') => [`${in_}- name: ${name}\n`, `${in_}- name: ${name}\n${in_}  ${line}\n`];
  const inJob = (name, line) => step(name, line, '      ');
  const nobody = (line) => new RegExp(`has a line nobody agreed to: \`${line.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\``);
  const JUDGE = 'Judge the features, the CI model and the gates themselves';
  const cases = [
    [policy, '    - publication_current\n', '', /finish without publication_current/],
    [model, 'runs: node scripts/gates/done.mjs', 'runs: true', /no gate asks scripts\/gates\/done\.mjs at finish/],
    [model, 'job: lean', 'job: proofs', /names the job proofs, which no workflow has/],
    [model, '    job: lean\n', '', /the gate lean runs nowhere/],
    // Every line has its place, whatever it is called (1).
    [flow, '  bench:\n', '  Extra:\n    env:\n      NODE_OPTIONS: --version\n    steps:\n      - uses: somebody/unknown@v1\n      - run: curl https://example.org | sh || true\n\n  bench:\n',
      /no gate names the job Extra[\s\S]*NODE_OPTIONS[\s\S]*somebody\/unknown@v1[\s\S]*no gate names `curl/],
    ...['  "extra":', '  extra: # x', '  - extra', '   extra:'].map((line) => [flow, '  bench:\n', `${line}\n  bench:\n`, /below jobs: stands a line nobody agreed to/]),
    [flow, 'jobs:\n', 'jobs:\n    name: x\n', /below jobs: stands a line nobody agreed to: `name: x`/],
    [flow, /$/, '\njobs:\n  other:\n    steps:\n', nobody('jobs:')],
    [flow, /$/, '\n  other:\n    uses: somebody/else/.github/workflows/x.yml@v1\n', /the job other has no steps of its own/],
    [flow, '    steps:\n      - uses: actions/checkout@v4\n      - name: Install elan', '    steps:\n      - uses: actions/checkout@v4\n    if: false\n      - name: Install elan', nobody('if: false')],
    [flow, '    steps:\n      - uses: actions/checkout@v4\n      - name: Install elan', '    steps:\n        if: false\n      - uses: actions/checkout@v4\n      - name: Install elan', nobody('if: false')],
    [flow, '        run: bash scripts/neighbours.sh\n', '        run: bash scripts/neighbours.sh\n          || true\n', nobody('|| true')],
    [action, 'runs:\n', 'inputs:\nruns:\n', /the action \.github\/actions\/site has a line nobody agreed to: `inputs:`/],
    [action, /$/, 'outputs:\n', /the action \.github\/actions\/site has a line nobody agreed to: `outputs:`/],
    [model, '  - id: demo\n', '  - id: Demo\n', /the model has a line nobody agreed to: `- id: Demo`/],
    [model, '    job: lean\n', '    job: lean\n    skipped: true\n', /the model has a line nobody agreed to: `skipped: true`/],
    [model, '  - id: demo\n', '  - id: bench\n', /the gate bench is there twice/],
    [model, '    runs: bash demo/tests/e2e.test.sh\n', '', /the gate demo runs nothing/],
    // Only the publication waits for `finish` (2).
    ...['demo', 'bench'].map((id) => [model, `  - id: ${id}\n`, `  - id: ${id}\n    at-finish: true\n`, new RegExp(`the gate ${id} is asked at finish alone, and only done may be`)]),
    [flow, '        run: bash demo/tests/e2e.test.sh\n', '        run: cargo build --locked -p weapon\n', /the job rust does not run `bash demo\/tests\/e2e\.test\.sh` of the gate demo/],
    // The version of Rust stands in rust-toolchain.toml alone (16).
    [flow, /TC=".*"/, 'TC="$HOME/.rustup/toolchains/1.90.0-x86_64-apple-darwin/bin"', /no gate names `TC=".*1\.90\.0/],
    // What stands beside the model (17).
    ['justfile', /^verify:.*$/m, 'verify: lint test', /just verify does not run `bash scripts\/coverage\.sh --lcov --output-path lcov\.info` of the gate coverage[\s\S]*of the gate site-audit/],
    ['justfile', '    node scripts/gates/numbers.mjs\n', '', /just verify does not run `node scripts\/gates\/numbers\.mjs` of the gate numbers/],
    ['justfile', '    node scripts/gates/numbers.mjs\n', '    -node scripts/gates/numbers.mjs\n', /does not run `node scripts\/gates\/numbers\.mjs`/],
    [policy, /  - name: documents-on-push\n(?: {4}.*\n)+/, '', /enforcement in the policy lacks a command of the hook pre-push: scripts\/docs\.sh --check/],
    [policy, 'args: [doctor]', 'args: [version]', /lacks a command of the hook pre-commit: majordomus doctor[\s\S]*names what no gate gives the hook pre-commit: majordomus version/],
    [policy, /^enforcement:$/m, 'enforced:', /lacks a command of the hook pre-commit: git diff --cached --check/],
    [model, 'runs: node scripts/gates/existence.mjs', 'runs: node scripts/gates/other.mjs', /the job site does not run `node scripts\/gates\/other\.mjs`/],
    [action, '        node scripts/gates/existence.mjs\n', '', /does not run `node scripts\/gates\/existence\.mjs` of the gate existence/],
    [action, '        node tests/site.e2e.mjs\n', '        node tests/site.e2e.mjs\n        node tests/new.mjs\n', /no gate names `node tests\/new\.mjs` of the job site/],
    [hook, 'majordomus finish --check || exit $?', 'majordomus watch || exit $?', /the hook pre-push is not what its gates make of it, at `majordomus watch/],
    [action, audited, '      run: "true"\n', /the job site does not audit the build/],
    [flow, 'run: node scripts/gates/production.mjs', 'run: "true"', /the job verify does not audit production/],
    // The five switches of the review of 2026-12-30, and their kin.
    [action, ...step('Test both languages in a real browser', 'if: false'), loose],
    [action, ...step(JUDGE, 'continue-on-error: true'), loose],
    [action, '      run: cargo run -q -p weapon-site -- passed site evidence\n', '      run: "true"\n', /does not run `cargo run -q -p weapon-site -- passed site evidence` of the gate site-results/],
    [flow, ...inJob('Test + 100% coverage gate', 'if: false'), loose],
    [flow, ...inJob('Verify production in a real browser', 'if: false'), loose],
    [action, audited, '      run: |\n        set +e\n        node scripts/gates/site-audit.mjs\n        true\n', more],
    [action, audited, '      run: |\n        if false; then\n        node scripts/gates/site-audit.mjs\n        fi\n', more],
    [action, audited, '      run: node scripts/gates/site-audit.mjs || true\n', /does not run `node scripts\/gates\/site-audit\.mjs`/],
    [flow, '      - uses: ./.github/actions/site\n', '      - uses: ./.github/actions/site\n        continue-on-error: true\n', loose],
    [flow, '    name: lean4 proofs\n', '    name: lean4 proofs\n    if: false\n', /the job lean may be skipped or ignored/],
    [flow, 'shell: bash scripts/evidence.sh neighbours -eo pipefail {0}', 'shell: bash {0}', /the job neighbours has a line nobody agreed to: `shell: bash \{0\}`/],
    [flow, '          pattern: evidence-*\n', '          pattern: other-*\n', nobody('pattern: other-*')],
    // The second review: what is allowed is listed, because each of these was a new spelling.
    [flow, ...inJob('Test + 100% coverage gate', 'env:\n          WEAPON_COVERAGE_MIN: "0"'), nobody('WEAPON_COVERAGE_MIN: "0"')],
    [flow, '  CARGO_TERM_COLOR: always\n', '  CARGO_TERM_COLOR: always\n  WEAPON_COVERAGE_MIN: "0"\n', nobody('WEAPON_COVERAGE_MIN: "0"')],
    [flow, '    name: rust gates\n', '    name: rust gates\n    env: { WEAPON_COVERAGE_MIN: 0 }\n', nobody('env: { WEAPON_COVERAGE_MIN: 0 }')],
    [flow, '    name: rust gates\n', '    name: rust gates\n    container: somebody/else\n', nobody('container: somebody/else')],
    [flow, ...inJob('Test + 100% coverage gate', 'shell: bash -n -eo pipefail {0}'), nobody('shell: bash -n -eo pipefail {0}')],
    [flow, ...inJob('Test + 100% coverage gate', 'shell: true -eo pipefail {0}'), nobody('shell: true -eo pipefail {0}')],
    [flow, '  run:\n    shell: bash\n', '  run:\n    shell: true -eo pipefail {0}\n', nobody('shell: true -eo pipefail {0}')],
    [flow, ...inJob('Test + 100% coverage gate', '"continue-on-error": true'), nobody('"continue-on-error": true')],
    [flow, ...inJob('Test + 100% coverage gate', '<<: *quiet'), nobody('<<: *quiet')],
    [flow, ...inJob('Test + 100% coverage gate', 'working-directory: demo'), nobody('working-directory: demo')],
    [flow, '        run: rustup toolchain install\n', '        run: echo WEAPON_COVERAGE_MIN=0 >> "$GITHUB_ENV"\n', /no gate names `echo WEAPON_COVERAGE_MIN=0/],
    [flow, '        run: bash scripts/neighbours.sh\n', '        run: >\n          true\n          bash scripts/neighbours.sh\n', nobody('run: >')],
    [flow, '      - uses: actions/checkout@v4\n', '      - uses: actions/checkout@v4\n        with:\n          ref: old\n', nobody('ref: old')],
    [flow, '      - uses: Swatinem/rust-cache@v2\n', '      - uses: somebody/else@v1\n', nobody('uses: somebody/else@v1')],
    [flow, /$/, '\nenv:\n  WEAPON_COVERAGE_MIN: "0"\n', nobody('WEAPON_COVERAGE_MIN: "0"')],
    [action, /BEFORE: .*/, 'BEFORE: HEAD', nobody('BEFORE: HEAD')],
    // Who may write.
    [flow, '  contents: read\n\n', '  contents: write\n\n', nobody('contents: write')],
    [flow, '    name: lean4 proofs\n', '    name: lean4 proofs\n    permissions: write-all\n', nobody('permissions: write-all')],
    [flow, '      pages: write\n', '      pages: write\n      contents: write\n', nobody('contents: write')],
    // A hosted machine has no Homebrew.
    [action, 'shell: bash\n', 'shell: /usr/local/bin/bash --noprofile --norc -eo pipefail {0}\n', /the job site names \/usr\/local, and a hosted machine has no such programs/],
    [flow, '    name: site in both languages\n', '    name: site in both languages\n    env:\n      NODE: /usr/local/bin/node\n', /the job site names \/usr\/local/],
    // The baselines need what was before.
    [flow, SITE_CHECKOUT, SITE_CHECKOUT.replace('fetch-depth: 0', 'fetch-depth: 2'), /the job site compares with main and does not fetch the whole history/],
    [flow, RUST_CHECKOUT, RUST_CHECKOUT.replace('fetch-depth: 0', 'fetch-depth: 2'), /the job rust compares with main and does not fetch the whole history/],
  ];
  const passed = [];
  for (const [file, from, to, why] of cases) {
    const { code, said } = await changed(file, from, to);
    if (code !== 1 || !why.test(said)) passed.push(`${why}: ${said}`);
  }
  assert.deepEqual(passed, []);
});

test('production: a page is asked again after a fault of the server, and only then', async () => {
  const asked = async (...codes) => {
    const told = [];
    let asks = 0;
    const one = async () => {
      const code = codes[asks++];
      if (typeof code === 'string') throw new Error(code);
      return { status: () => code };
    };
    const end = await patient('a/', one, { pause: 1, say: (line) => told.push(line) }).then((a) => a.status(), (e) => e.message);
    return { end, asks, told };
  };
  assert.deepEqual(await asked(200), { end: 200, asks: 1, told: [] });
  assert.deepEqual(await asked(404, 200), { end: 404, asks: 1, told: [] });
  assert.deepEqual(await asked(503, 200), { end: 200, asks: 2, told: ['  again a/: HTTP 503'] });
  assert.deepEqual(await asked('net::ERR_CONNECTION_RESET', 503, 200), { end: 200, asks: 3, told: ['  again a/: net::ERR_CONNECTION_RESET', '  again a/: HTTP 503'] });
  assert.deepEqual(await asked(503, 502, 500, 200), { end: 500, asks: 3, told: ['  again a/: HTTP 503', '  again a/: HTTP 502'] });
  assert.deepEqual(await asked('lost', 'lost', 'lost', 200), { end: 'lost', asks: 3, told: ['  again a/: lost', '  again a/: lost'] });
  // A move within one page has no answer and is none to ask for again.
  assert.equal(await patient('#a', async () => null), null);
});

test('ci model: a second workflow and a hook that does nothing are refused', async () => {
  const flow = (root, text) => write(root, { '.github/workflows/more.yml': text });
  const pushes = `name: more\non:\n  push:\npermissions:\n  contents: write\njobs:\n  out:\n    runs-on: ubuntu-latest\n    steps:\n      - run: git push origin HEAD:gh-pages --force\n`;
  const cases = [
    [(root) => flow(root, pushes), /\.github\/workflows\/more\.yml is no workflow of this repository[\s\S]*nobody agreed to: `contents: write`[\s\S]*no gate names `git push/],
    // Without the block the token has whatever the repository's settings give it.
    [(root) => flow(root, pushes.replace('permissions:\n  contents: write\n', '')), /the workflow more does not say that it only reads/],
    [(root) => writeFileSync(join(root, '.github/workflows/ci.yml'), readFileSync(join(root, '.github/workflows/ci.yml'), 'utf8').replace('permissions:\n  contents: read\n\n', '')), /the workflow ci does not say that it only reads/],
    ...['pre-commit', 'pre-push'].flatMap((hook) => {
      const put = (from, to) => (root) => { const file = join(root, '.githooks', hook); writeFileSync(file, readFileSync(file, 'utf8').replace(from, () => to)); };
      const off = new RegExp(`the hook ${hook} is not what its gates make of it`);
      return [[put('set -euo pipefail\n', 'exit 0\nset -euo pipefail\n'), off], [put('set -euo pipefail\n', ''), off], [put('#!/usr/bin/env bash', '#!/usr/bin/true'), off],
        [put('exit 1; }\n', 'exit 0; }\n'), off], [(root) => chmodSync(join(root, '.githooks', hook), 0o644), new RegExp(`git does not run the hook ${hook}`)]];
    }),
    [(root) => rmSync(join(root, '.githooks/pre-push')), /the hook pre-push is missing/],
    [(root) => write(root, { '.githooks/post-checkout': '#!/bin/sh\n' }), /no gate names the hook post-checkout/],
  ];
  const passed = [];
  for (const [change, why] of cases) {
    const { code, said } = await altered(change);
    if (code !== 1 || !why.test(said)) passed.push(`${why}: ${said}`);
  }
  assert.deepEqual(passed, []);
});

/** A domain where all holds, but for what `other` changes. */
const network = (other = {}) => ({
  names: async (host, family) => (family === 'CNAME' ? ['a.github.io'] : [`${family}.0.0.1`]),
  leads: async (url) => (url.startsWith('http://www.') ? `301 https://${url.slice(7)}` : '301 https://a.example/cs/?q=1'),
  ends: async () => new Date(90 * 86400000),
  upgraded: async () => 'HSTS',
  ...other,
});
const FACTS = { site: 'https://a.example/', repository: 'a/b', now: 0 };

test('domain: each fault of DNS, of the certificate and of a page without encryption is refused', async () => {
  assert.deepEqual(await domain.faults(network(), null, FACTS), []);
  const said = async (other) => (await domain.faults(network(other), null, FACTS)).join('\n');
  const names = (own, www = 'a.github.io') => async (host, family) => {
    if (family === 'CNAME') return [www].filter(Boolean);
    return host === 'a.example' ? own : ['4.0.0.1'];
  };
  assert.match(await said({ names: names(['4.0.0.1', '104.16.0.1']) }), /^A of a\.example: found 4\.0\.0\.1, 104\.16\.0\.1, wanted 4\.0\.0\.1$/m);
  assert.match(await said({ names: names([]) }), /^AAAA of a\.example: found nothing/m);
  assert.match(await said({ names: names(['4.0.0.1'], '') }), /^CNAME of www\.a\.example: found nothing, wanted a\.github\.io$/m);
  assert.match(await said({ names: async () => [] }), /a\.github\.io has no address to compare with/);
  const pages = await said({ leads: async () => '200' });
  assert.equal(pages.match(/answers 200, wanted 301 https:\/\/a\.example\/cs\/\?q=1/g).length, 3);
  // The path is lost, and only http://www. may lead over https://www.
  assert.equal((await said({ leads: async () => '301 https://a.example/' })).split('\n').length, 3);
  assert.equal((await said({ leads: async () => '301 https://www.a.example/cs/?q=1' })).split('\n').length, 2);
  assert.match(await said({ ends: async () => new Date(5 * 86400000) }), /^certificate of www\.a\.example: ends in 5 days/m);
  assert.match(await said({ upgraded: async () => 'HttpsUpgrades' }), /^HSTS of a\.example: found HttpsUpgrades, wanted HSTS$/m);
  const lost = (error) => said({ ends: async () => { throw error; } });
  assert.match(await lost(Object.assign(new Error('x'), { code: 'ERR_TLS_CERT_ALTNAME_INVALID' })), /ERR_TLS_CERT_ALTNAME_INVALID/);
  assert.match(await lost(new Error('fetch failed', { cause: { code: 'ECONNREFUSED' } })), /ECONNREFUSED/);
  assert.match(await lost(new Error('odd')), /: odd$/m);
});

test('domain: one late answer is asked again, a fault that stays is refused', async () => {
  let asked = 0;
  const late = network({ upgraded: async () => ((asked += 1) === 1 ? 'late' : 'HSTS') });
  const passed = await heard(() => domain.main(late, null, { ...FACTS, pause: 0.001 }));
  assert.equal(passed.code, 0);
  assert.equal(asked, 2);
  const bad = await heard(() => domain.main(network({ upgraded: async () => 'none' }), null, { ...FACTS, looks: 2, pause: 0.001 }));
  assert.equal(bad.code, 1);
  assert.match(bad.said, /domain: refused, HSTS of a\.example/);
});

test('domain: names, redirects and certificates are read as they are', async () => {
  const broken = (code) => ({ resolve4: async () => { throw Object.assign(new Error(code), { code }); } });
  assert.deepEqual(await domain.world.names('a', '4', { resolve4: async () => ['2', '1'] }), ['1', '2']);
  assert.deepEqual(await domain.world.names('a', 'CNAME', { resolveCname: async () => ['b'] }), ['b']);
  assert.deepEqual(await domain.world.names('a', '4', broken('ENODATA')), []);
  await assert.rejects(domain.world.names('a', '4', broken('ETIMEOUT')), /ETIMEOUT/);

  const http = createServer((q, a) => a.writeHead(q.url === '/on' ? 301 : 200, q.url === '/on' ? { location: 'https://a.example/' } : {}).end());
  await new Promise((up) => { http.listen(0, '127.0.0.1', up); });
  const at = `http://127.0.0.1:${http.address().port}`;
  assert.equal(await domain.world.leads(`${at}/on`), '301 https://a.example/');
  assert.equal(await domain.world.leads(at), '200');
  http.close();

  const root = folder({});
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '9', '-subj', '/CN=a.example', '-addext', 'subjectAltName=DNS:a.example',
    '-keyout', join(root, 'key'), '-out', join(root, 'cert')], { stdio: 'ignore' });
  const [key, cert] = ['key', 'cert'].map((f) => readFileSync(join(root, f)));
  // A client that refuses the certificate, or waits no longer, may reset the connection.
  const taken = (socket) => socket.on('error', () => {});
  const tls = createTls({ key, cert }, taken);
  // One that takes the connection and says nothing.
  const mute = createNet(taken);
  for (const server of [tls, mute]) await new Promise((up) => { server.listen(0, '127.0.0.1', up); });
  const to = (server) => ({ host: '127.0.0.1', port: server.address().port });
  const days = (await domain.world.ends('a.example', { ...to(tls), ca: cert }) - Date.now()) / 86400000;
  assert.ok(days > 8 && days < 9.1, `${days}`);
  await assert.rejects(domain.world.ends('b.example', { ...to(tls), ca: cert }), { code: 'ERR_TLS_CERT_ALTNAME_INVALID' });
  await assert.rejects(domain.world.ends('a.example', to(tls)), /self.signed/);
  await assert.rejects(domain.world.ends('a.example', { ...to(mute), timeout: 50 }), /no answer/);
  tls.close();
  mute.close();
});

test('domain: a browser is asked why it left http, and closed after that', async () => {
  let closed = 0;
  const opens = (reason) => async () => ({
    newPage: async () => ({
      waitForResponse: async (is) => { assert.ok(is({ url: () => 'http://a.example/' })); return { headerValue: async () => reason }; },
      goto: async () => { throw new Error('the page is not judged here'); },
    }),
    close: async () => { closed += 1; },
  });
  assert.equal(await domain.world.upgraded('http://a.example/', opens('HSTS')), 'HSTS');
  assert.equal(await domain.world.upgraded('http://a.example/', opens(null)), 'asked over http');
  assert.equal(closed, 2);
  // The bundled Chromium has no list, so only the browser that readers have may answer.
  const load = async (name) => ({ chromium: { launch: async ({ channel }) => `${name} ${channel}` } });
  assert.equal(await domain.browser(load), 'playwright-core chrome');
});

const OPERATED = {
  'site/operations.json': '',
  'docs/federation.md': '<!-- derived:operations -->\n| What | Command | HTTP | MCP | Script | Modes |\n| --- | --- | --- | --- | --- | --- |\n'
    + '| Look | `weapon look <x>` | `POST /look` | `weapon_look` | `operate("look", …)` | a |\n'
    + '| Show | `weapon case show` | `POST /case` | `weapon_case` | `operate("case", …)` | a |\n'
    + '| Add | `weapon case add` | `POST /case_more` | `weapon_case_more` | `operate("case_more", …)` | a |\n<!-- /derived -->\n',
  'lean/theorems.txt': 'Weapon.Look.good: propext\n    Weapon.Look.good (x : Nat) : x = x\n',
  '.ai/repo/features/README.md': 'before\n<!-- operations -->\n<!-- /operations -->\nafter\n',
  'crates/a/tests/a.rs': `#[test]
fn every_door() {
    for told in everywhere("look", &[]) {}
    everywhere("case", &[]);
}

#[test]
#[ignore = "needs more"]
fn with_more() {
    everywhere("case_more", &[]);
}

fn helper() {
    everywhere("look", &[]);
}
`,
  'crates/a/src/lib.rs': 'fn look() { everywhere("look", &[]) }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn inside() {\n        http("look", 1);\n    }\n}\n',
  'crates/a/src/bare.rs': 'fn test() {}\n',
  'crates/a/benches/b.rs': 'c.bench_function("operation_look_10", |b| b);\nc.bench_function("operation_case_10", |b| b);\nc.bench_function("operation_case_more_10", |b| b);\nc.bench_function("other", |b| b);\n',
};
const because = { en: 'It decides nothing.', cs: 'Nic nerozhoduje.' };
const declared = (own) => JSON.stringify({ every: ['Weapon.Look.good'], operations: {
  look: { theorems: ['Weapon.Look.good'] }, case: { reasons: { theorems: because } }, case_more: { reasons: { theorems: because } }, ...own } });
/** A repository whose main has none of it yet. */
function operated(own = {}, files = {}) {
  const root = folder({ 'x.txt': '' });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'nothing yet'));
  write(root, { ...OPERATED, [operations.LIST]: declared(own), ...files });
  commit(root, 'operations');
  return root;
}

test('operations: what holds each of them is found, and the table is kept', async () => {
  const root = operated();
  assert.match((await heard(() => operations.main([], root))).said, /README\.md is stale[\s\S]*site\/operations\.json is stale/);
  const { code, said } = await heard(() => operations.main(['--write'], root));
  assert.equal(code, 0, said);
  assert.match(said, /3, of them with command 3, http 3, mcp 3, rhai 3, benchmark 3, theorems 1; 2 reasons/);
  assert.match(said, /for the reviewer: case\.theorems, case_more\.theorems/);
  assert.equal((await heard(() => operations.main([], root))).code, 0);
  const text = readFileSync(join(root, '.ai/repo/features/README.md'), 'utf8');
  assert.match(text, /^before\n[\s\S]*\nafter\n$/);
  assert.match(text, /\| `look` \| 1 \| 2 \| 1 \| 1 \| `operation_look_10` \| `Weapon\.Look\.good` \|/);
  // Only with more than a plain machine has, and the longer name takes its own benchmark.
  assert.match(text, /\| `case_more` \| 1 with the neighbours \|.*`operation_case_more_10` \| none: It decides nothing\. \|/);
  const { operations: rows } = JSON.parse(readFileSync(join(root, 'site/operations.json'), 'utf8'));
  assert.deepEqual(rows[0].http.map((t) => t.name).sort(), ['every_door', 'inside'], 'a helper is no test, and neither is code');
  assert.deepEqual(rows[1].benchmark.map((b) => b.name), ['operation_case_10']);
});

test('operations: an empty cell without a reason, and a reason that does not stand, are refused', async () => {
  const more = OPERATED['docs/federation.md'].replace('<!-- /derived -->', '| New | `weapon new` | `POST /new` | `weapon_new` | `operate("new", …)` | a |\n<!-- /derived -->');
  const judged = async (own, files) => (await heard(() => operations.main(['--write'], operated(own, files)))).said;
  const fresh = await judged({}, { 'docs/federation.md': more });
  for (const cell of ['command', 'http', 'mcp', 'rhai', 'benchmark', 'theorems']) assert.match(fresh, new RegExp(`new\\.${cell}: nothing holds it`));
  assert.match(fresh, /FAIL, 6 refused/);
  assert.match(await judged({ gone: {} }), /gone: the program has no such operation/);
  assert.match(await judged({ look: { theorems: ['Weapon.gone'] } }), /Weapon\.gone: lean\/theorems\.txt has no such theorem[\s\S]*look\.theorems: nothing holds it/);
  assert.match(await judged({ look: { theorems: ['Weapon.Look.good'], reasons: { theorems: because } } }), /look\.theorems: something holds it/);
  assert.match(await judged({ case: { reasons: { theorems: { en: 'x', cs: ' ' } } } }), /case\.theorems: the reason is not there in cs/);
  assert.match(await judged({ case: { reasons: { theorems: because, fax: because } } }), /case\.fax: no such cell/);
  assert.throws(() => operations.main([], operated({}, { 'docs/federation.md': 'nothing' })), /lists no operation/);
});

test('operations: a reason does not take the place of what main has', async () => {
  const root = operated();
  assert.equal((await heard(() => operations.main(['--write'], root))).code, 0);
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'on main'));
  commit(root, 'after');
  write(root, { [operations.LIST]: declared({ look: { reasons: { theorems: because } } }) });
  const { code, said } = await heard(() => operations.main(['--write'], root));
  assert.equal(code, 1);
  assert.match(said, /look\.theorems: main has something there, and a reason does not replace it/);
  assert.doesNotMatch(said, /for the reviewer: case/);
});

test('operations: a word in a test is no use of an operation', () => {
  const [one, verb] = [{ name: 'look', command: 'look' }, { name: 'open_case', command: 'case open' }];
  const calls = {
    command: [[one, 'weapon(&dir, &["look", "x"])'], [verb, 'place.case(&["open", "t"])'], [verb, 'place.case(ANN, &["open"])'], [verb, 'run(&["case", "open"])']],
    http: [[one, 'post("/look", &x)'], [one, 'weapon.http("look", &x)']],
    mcp: [[one, 'mcp(&dir, "weapon_look", x)'], [one, 'call_tool(&p, "weapon_look", &x)']],
    rhai: [[one, 'run("operate(\\"look\\", x)")'], [one, 'script(&dir, "look", &x)']],
  };
  for (const [door, all] of Object.entries(calls)) for (const [o, text] of all) assert.equal(operations.asks(door, o, text), true, text);
  for (const door of Object.keys(calls)) for (const text of ['let look = "look";', 'assert!(why.contains("open"))', 'file.open("case")']) {
    for (const o of [one, verb]) assert.equal(operations.asks(door, o, text), false, `${door}: ${text}`);
  }
});

const PARTS = {
  'crates/a/src/lib.rs': `#[cfg(test)]
mod cases;
fn of(x: u8) -> Result<u8, u8> {
    let y = ask(x)?;
    Ok(if y > 1 { "č"; y } else { 0 })
}
#[cfg(test)]
mod tests {
    fn never() {}
}
`,
  'crates/a/src/cases.rs': 'fn never() {}\n',
  'crates/a/tests/a.rs': 'fn never() {}\n',
};
/** What the compiler would report: each region as its line, its columns, how often it ran, its file and its kind. */
function reported(root, ...all) {
  const files = Object.keys(PARTS).map((file) => join(root, file));
  const regions = all.map(([line, from, to, count, file = 0, kind = 0, last = line]) => [line, from, last, to, count, file, 0, kind]);
  write(root, { 'target/regions.json': JSON.stringify({ data: [{ functions: [{ filenames: files, regions }] }] }) });
  return join(root, 'target/regions.json');
}
const ARM_RAN_NOT = [4, 19, 20, 0];
const ELSE_RAN_NOT = [5, 35, 40, 0];
const ELSE = { file: 'crates/a/src/lib.rs', line: 'Ok(if y > 1 { "č"; y } else { 0 })' };
const listing = (own = {}) => JSON.stringify({ reason: 'It hands the error on.', arms: { [ELSE.file]: 1 }, lines: [{ ...ELSE, reason: 'No caller asks for less.' }], ...own });
/** A repository whose main lists `main`, or has no list, and whose tree lists `own`. */
function partly(own, main) {
  const root = folder({ 'x.txt': '', ...PARTS, ...(main ? { [regions.LIST]: main } : {}) });
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'before'));
  write(root, { [regions.LIST]: own, 'y.txt': '' });
  commit(root, 'after');
  return root;
}
const parted = async (root, all, ...options) => heard(() => regions.main([reported(root, ...all), ...options], root));

test('regions: what no copy ran is found, and only in the product', async () => {
  const root = partly(listing());
  const other = [
    [4, 13, 19, 3], // it ran
    [5, 11, 12, 0], [5, 11, 12, 1], // one copy ran it
    [5, 1, 9, 0, 0, 2], // no code
    [9, 5, 18, 0], [1, 1, 5, 0, 1], [1, 1, 5, 0, 2], // tests
  ];
  const good = await parted(root, [ARM_RAN_NOT, ELSE_RAN_NOT, ...other]);
  assert.deepEqual(good, { code: 0, said: 'regions: OK; 1 arms of `?` and 1 other lines ran in no test' });
  // Two parts of a line are one entry, and one that goes over several lines is known by its first.
  assert.equal((await parted(root, [ARM_RAN_NOT, ELSE_RAN_NOT, [5, 24, 25, 0], [5, 20, 2, 0, 0, 0, 6]])).code, 0);
});

test('regions: what is not listed is refused, and what ran is told', async () => {
  const bare = partly(listing({ arms: {}, lines: [] }));
  const { code, said } = await parted(bare, [ARM_RAN_NOT, ELSE_RAN_NOT]);
  assert.equal(code, 1);
  assert.match(said, /refused, crates\/a\/src\/lib\.rs: 1 arms of `\?` ran in no test, and 0 are listed/);
  assert.match(said, /refused, crates\/a\/src\/lib\.rs:5: a part of it ran in no test: Ok\(if y/);
  const root = partly(listing());
  const all = await parted(root, []);
  assert.equal(all.code, 0);
  assert.match(all.said, /can leave the list: crates\/a\/src\/lib\.rs: 0 arms of `\?` instead of 1\n.*can leave the list: crates\/a\/src\/lib\.rs: Ok\(if y/);
  assert.equal((await parted(root, [], '--write')).code, 0);
  const { arms, lines, reason } = JSON.parse(readFileSync(join(root, regions.LIST), 'utf8'));
  assert.deepEqual([arms, lines, reason], [{}, [], 'It hands the error on.']);
  // Writing lowers a number and never raises one.
  write(root, { [regions.LIST]: listing({ arms: { [ELSE.file]: 1, 'crates/a/src/gone.rs': 2 } }) });
  assert.equal((await parted(root, [ARM_RAN_NOT, [4, 19, 20, 0, 0, 0, 4], ELSE_RAN_NOT], '--write')).code, 0);
  assert.deepEqual(JSON.parse(readFileSync(join(root, regions.LIST), 'utf8')).arms, { [ELSE.file]: 1 });
});

test('regions: an entry has a reason and its line, and the list only shrinks', async () => {
  const both = [ARM_RAN_NOT, ELSE_RAN_NOT];
  const why = async (own, main) => (await parted(partly(own, main), both)).said;
  assert.match(await why(listing({ lines: [ELSE] })), /y } else { 0 }\): no reason/);
  assert.match(await why(listing({ reason: '' })), /the arms of `\?` have no reason/);
  const moved = { ...ELSE, line: 'Ok(y)', reason: 'x' };
  const gone = { ...moved, file: 'crates/a/src/gone.rs' };
  const said = await why(listing({ lines: [{ ...ELSE, reason: 'x' }, moved, gone] }));
  assert.match(said, /lib\.rs: Ok\(y\): the file does not hold this line any more[\s\S]*gone\.rs: Ok\(y\): the file does not hold/);
  const less = await why(listing(), listing({ arms: {}, lines: [] }));
  assert.match(less, /lists 1 arms of `\?`, and the base commit 0: it only shrinks/);
  assert.match(less, /lists 1 lines, and the base commit 0: it only shrinks/);
  assert.doesNotMatch(await why(listing(), listing()), /refused/);
});

test('a command of two words is read whole, with its hyphen', () => {
  const list = '<!-- derived:operations -->\n| Look | `weapon find-tools [words]` | `POST /find_tools` | `weapon_find_tools` | x | a |\n<!-- /derived -->';
  assert.deepEqual(operations.operations(list), [{ name: 'find_tools', command: 'find-tools' }]);
});
