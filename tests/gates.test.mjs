// Each gate of scripts/gates is put before the state it must refuse. CI runs this with a floor of
// 100 % of their lines.

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import * as baseline from '../scripts/gates/baseline.mjs';
import * as ci from '../scripts/gates/ci-model.mjs';
import * as done from '../scripts/gates/done.mjs';
import * as existence from '../scripts/gates/existence.mjs';
import * as served from '../scripts/gates/served.mjs';
import * as audit from '../scripts/gates/site-audit.mjs';

const ROOT = join(import.meta.dirname, '..');
const TMP = mkdtempSync(join(tmpdir(), 'weapon-gates-'));
after(() => rmSync(TMP, { recursive: true, force: true }));

let made = 0;
function folder(files) {
  const root = join(TMP, `${made += 1}`);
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

test('the baseline is compared with main, and on main with the commit before', async () => {
  const root = folder({ 'b.json': list(entry('a', 'x')) });
  git(root, 'init', '-q', '-b', 'main');
  const first = commit(root, 'one');
  assert.throws(() => baseline.entriesBefore(root, 'b.json'), /no base commit/);
  git(root, 'update-ref', 'refs/remotes/origin/main', first);
  assert.equal(baseline.baseCommit(root), null, 'main with one commit has nothing before it');
  write(root, { 'b.json': list(entry('a', 'x'), entry('a', 'y')) });
  const second = commit(root, 'longer');
  assert.equal(baseline.baseCommit(root), first);
  const found = [entry('a', 'x'), entry('a', 'y')];
  const branch = await heard(() => baseline.verdict('gate', root, 'b.json', found));
  assert.equal(branch.code, 1);
  assert.match(branch.said, /refused, added to b\.json, which only shrinks: a: y/);
  git(root, 'update-ref', 'refs/remotes/origin/main', second);
  assert.equal(baseline.baseCommit(root), first);
  assert.equal((await heard(() => baseline.verdict('gate', root, 'b.json', found, { grown: false }))).code, 0);
  assert.equal(baseline.entriesBefore(root, 'new.json'), null, 'a first baseline is seeded');
  // CI's clone has no common history with main: its tip is the base.
  git(root, 'checkout', '-q', '--orphan', 'alone');
  commit(root, 'alone');
  assert.equal(baseline.baseCommit(root), second);
});

const HEAD = 'a'.repeat(40);
const LIVE = 'b'.repeat(40);
/** Replays the answers of git, curl and gh; what is not named answers well. */
function replay(changed = {}) {
  const good = { fetch: {}, 'rev-parse': { stdout: `${HEAD}\n` }, 'origin/main': {}, [LIVE]: {},
    curl: { stdout: JSON.stringify({ built_at: 'x', commit: LIVE }) }, runs: { stdout: '7\n' }, jobs: { stdout: 'success\n' }, ...changed };
  return (argv) => {
    const [program, verb] = argv;
    const key = { git: verb === 'merge-base' ? argv.at(-1) : verb, curl: 'curl', gh: argv[2].endsWith('/jobs') ? 'jobs' : 'runs' }[program];
    return { status: 0, stdout: '', ...good[key] };
  };
}

test('done: only a commit that is merged, served and verified passes', () => {
  const asked = (changed) => { const { code, line } = done.judge(replay(changed), 'HEAD'); return `${code} ${line}`; };
  assert.equal(asked(), '0 done: aaaaaaaa is on main, served by bbbbbbbb and verified there');
  assert.equal(asked({ 'origin/main': { status: 1 } }), '10 FAIL not yet: aaaaaaaa is not on origin/main');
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

test('done: the program answers with the exit code finish reads', async () => {
  assert.equal(done.shell(['git', 'rev-parse', '--show-toplevel']).status, 0);
  assert.deepEqual(done.shell(['no-such-program']), { status: null, stdout: '' });
  const no = await heard(() => done.main([], replay({ 'origin/main': { status: 1 } })));
  assert.deepEqual(no, { code: 10, said: 'FAIL not yet: aaaaaaaa is not on origin/main' });
  // Without a network and a remote nothing can be read, which is 12 and never 0.
  const root = folder({});
  cpSync(join(ROOT, 'scripts/gates'), join(root, 'scripts/gates'), { recursive: true });
  git(root, 'init', '-q', '-b', 'main');
  const run = spawnSync(process.execPath, ['scripts/gates/done.mjs'], { cwd: root, encoding: 'utf8' });
  assert.deepEqual([run.status, run.stdout], [12, 'could not tell: git could not fetch origin/main\n']);
});

const OLD = 'c'.repeat(40);
/** Production serves `there`, GitHub's active deployment is `active`; `status` is what git says of two commits. */
const world = ({ there = LIVE, active = LIVE, status = 0, gh = 0 }) => ([program, verb]) => ({
  git: { status: verb === 'fetch' ? 0 : status, stdout: '' }, gh: { status: gh, stdout: `${active}\n` },
  curl: { status: 0, stdout: JSON.stringify({ commit: there }) } })[program];

test('served: only a descendant of the live commit is published', async () => {
  const asked = (facts, env = {}) => heard(() => served.main(['may-publish'], { GITHUB_SHA: HEAD, ...env }, world(facts)));
  assert.deepEqual(await asked({}), { code: 0, said: `served: ${HEAD} may be published` });
  const refused = async (facts, why) => { const { code, said } = await asked(facts); assert.equal(code, 1); assert.match(said, why); };
  await refused({ status: 1 }, /does not descend from it.*replaces=b{40}/);
  await refused({ status: 128 }, /unknown in this history/);
  await refused({ there: '' }, /does not say which commit.*replaces=unknown/);
  await refused({ gh: 1 }, /did not say which deployment is active/);
  // The site can lag behind the deployment, so either one is enough to refuse.
  const lagging = (argv) => (argv[0] === 'git' ? { status: argv[3] === LIVE ? 1 : 0, stdout: '' } : world({ there: OLD })(argv));
  assert.match(served.older(lagging, HEAD), /^b{40} is live/);
  // A person can name what is live, and nothing else.
  assert.equal((await asked({ status: 1 }, { REPLACES: LIVE })).code, 0);
  assert.equal((await asked({ status: 1 }, { REPLACES: OLD })).code, 1);
});

test('served: production is waited for until it contains the commit', async () => {
  const wait = { seconds: 0.05, pause: 0.02 };
  const asked = (facts) => heard(() => served.main(['holds'], { GITHUB_SHA: HEAD }, world(facts), wait));
  assert.deepEqual(await asked({}), { code: 0, said: LIVE });
  assert.deepEqual(await asked({ status: 1 }), { code: 1, said: `served: refused, production does not serve ${HEAD}` });
  await assert.rejects(served.main(['else'], { GITHUB_SHA: HEAD }), /may-publish or holds/);
  await assert.rejects(served.main(['holds'], {}), /names no commit/);
  assert.equal(served.shell(['git', '--version']).status, 0);
  assert.equal(served.shell(['no-such-program']).stdout, '');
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
  assert.deepEqual(await get('/weapon/'), [200, html, 'home']);
  assert.deepEqual(await get('/weapon/a?q=1'), [301, '/weapon/a/?q=1', '']);
  assert.deepEqual(await get('/weapon/x.bin'), [200, 'application/octet-stream', 'x']);
  assert.deepEqual(await get('/weapon/none'), [404, html, 'none']);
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
const SITE = { 'index.html': 'href="/weapon/topics/scan/"', 'cs/index.html': 'href="/weapon/cs/topics/scan/"', 'topics/scan/index.html': page,
  'cs/topics/scan/index.html': page, 'sitemap.xml': '/weapon/topics/scan/< /weapon/cs/topics/scan/<' };
const FILES = { 'README.md': 'Run `weapon scan`.', '.ai/repo/rules/project/scoped.v1.md': 'rule', 'lib.rs': '#[cfg(test)]' };
const TESTS = 'everywhere("scan" get("/jobs/1") operate(';
function matrix(texts, { files = FILES, site = SITE, tests = TESTS, has = HAS } = {}) {
  const features = Object.entries(texts).map(([id, text]) => existence.feature(id, text));
  const { findings, matrix: table } = existence.judge(features, has, { file: (f) => files[f] ?? '', site: (f) => site[f] ?? '', tests });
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
  assert.deepEqual(without({ tests: 'everywhere("scan" operate(' }), ['scan.tested: no test uses /jobs/{id}']);
  assert.deepEqual(without({ files: { ...FILES, 'README.md': '<!-- derived:surfaces -->`weapon scan`<!-- /derived -->' } }), ['scan.documented: README.md does not say how it is reached']);
  assert.deepEqual(without({ files: { 'README.md': FILES['README.md'] } }), ['scan.enforced: no rule project.scoped']);
  assert.deepEqual(without({ site: { ...SITE, 'cs/topics/scan/index.html': '<section data-lab="x">' } }), ['scan.explained: cs/topics/scan does not say how it is reached']);
  assert.deepEqual(without({ site: { ...SITE, 'index.html': '' } }), ['scan.landing: en landing does not link to it']);
  assert.deepEqual(without({ site: { ...SITE, 'topics/scan/index.html': '`scan`' } }), ['scan.lab: topics/scan has nothing to try']);
  assert.deepEqual(without({ site: { ...SITE, 'sitemap.xml': '' } }), ['scan.production: topics/scan is not in the sitemap production is checked by']);
  const bare = matrix({ scan: SCAN, bare: '- Source: lib.rs, old.rs' }, {}).said;
  assert.deepEqual(matrix({ scan: SCAN }, { has: { ...HAS, webmcp: [] } }).said, ['scan.webmcp: none of its tools is offered to the agent of a browser (WebMCP)']);
  assert.equal(bare.length, 12);
  assert.ok(bare.includes('bare.tested: no test uses old.rs') && bare.includes('bare.documented: no document') && bare.includes('bare.enforced: no project rule'));
});

test('existence: a reason answers a gap, and only a gap', () => {
  const reason = `${SCAN.replace('- Tools: weapon_scan\n', '')}- mcp: not applicable, no agent scans\n- webmcp: not applicable, no page either\n`;
  const { said, table } = matrix({ scan: reason }, { has: { ...HAS, mcp: [], webmcp: [] } });
  assert.deepEqual(said, []);
  assert.match(table, /yes \| yes \| n\/a \| yes \| n\/a \| yes/);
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
    'scripts/gates/existence-baseline.json': list(), 'crates/a/src/lib.rs': `"scan"\n#[cfg(test)]\n${TESTS}`, 'crates/a/benches/b.rs': '',
    'crates/a/tests/t.rs': '', 'tests/a.mjs': '', 'demo/tests/a.sh': '' });
  assert.throws(() => existence.main([], root, HAS), /site\/public is not built/);
  write(root, site);
  git(root, 'init', '-q', '-b', 'main');
  git(root, 'update-ref', 'refs/remotes/origin/main', commit(root, 'one'));
  commit(root, 'two');
  assert.match((await heard(() => existence.main([], root, HAS))).said, /registry\.matrix: .*README\.md is stale/);
  assert.equal((await heard(() => existence.main(['--write'], root, HAS))).code, 0);
  assert.match(readFileSync(join(root, readme), 'utf8'), /\[Scan\][\s\S]*<!-- \/matrix -->\ny\n$/);
  assert.equal((await heard(() => existence.main([], root, HAS))).code, 0);
  const grown = await heard(() => existence.main([], root, { ...HAS, command: ['scan', 'arsenal'] }));
  assert.equal(grown.code, 1);
  assert.match(grown.said, /refused, not listed: registry\.command: no feature names arsenal/);
});

const CI = ['.ai/repo/ci', '.ai/repo/policy.yaml', '.github', '.githooks'];
/** The gate on this repository's own files, with one of them changed. */
function changed(file, from, to) {
  const root = folder({});
  for (const path of CI) cpSync(join(ROOT, path), join(root, path), { recursive: true });
  const text = readFileSync(join(root, file), 'utf8');
  assert.ok(text.includes(from), `${file} holds ${from}`);
  writeFileSync(join(root, file), text.replace(from, () => to));
  return heard(() => ci.main(root));
}

test('ci model: this repository agrees with itself', async () => {
  assert.equal((await heard(() => ci.main())).code, 0);
  assert.match((await heard(() => ci.main(TMP))).said, /gates\.yaml is missing/);
});

test('ci model: each way out is refused', async () => {
  const [model, policy, action, flow, hook] = ['.ai/repo/ci/gates.yaml', '.ai/repo/policy.yaml', '.github/actions/site/action.yml', '.github/workflows/ci.yml', '.githooks/pre-push'];
  const audited = '      run: node scripts/gates/site-audit.mjs\n';
  const cases = [
    [policy, '    - publication_current\n', '', /finish without publication_current/],
    [model, 'runs: node scripts/gates/done.mjs', 'runs: true', /no gate asks scripts\/gates\/done\.mjs at finish/],
    [model, 'job: lean', 'job: proofs', /names the job proofs, which no workflow has/],
    [model, '    job: lean\n', '', /the gate lean runs nowhere/],
    [model, 'runs: node scripts/gates/existence.mjs', 'runs: node scripts/gates/other.mjs', /the job site does not run `node scripts\/gates\/other\.mjs`/],
    [action, '        node scripts/gates/existence.mjs\n', '', /does not run `node scripts\/gates\/existence\.mjs` of the gate existence/],
    [action, '        node tests/site.e2e.mjs\n', '        node tests/site.e2e.mjs\n        node tests/new.mjs\n', /no gate names `node tests\/new\.mjs` of the job site/],
    [hook, 'majordomus finish --check || exit $?', 'majordomus watch || exit $?', /no gate names `majordomus watch` of the hook pre-push/],
    [action, audited, '      run: "true"\n', /the job site does not audit the build/],
    [action, audited, `      continue-on-error: true\n${audited}`, /the audit in the job site may be skipped/],
    [flow, '        run: node scripts/gates/site-audit.mjs https://korczis.github.io/weapon/\n', '        run: "true"\n', /the job verify does not audit production/],
    [flow, '      - name: Audit production\n', '      - name: Audit production\n        if: false\n', /the audit in the job verify may be skipped/],
  ];
  for (const [file, from, to, why] of cases) {
    const { code, said } = await changed(file, from, to);
    assert.equal(code, 1, `${why}`);
    assert.match(said, why);
  }
});
