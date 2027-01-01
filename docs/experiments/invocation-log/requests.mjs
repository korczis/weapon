// Which MCP requests leave a line in the audit log and which of those a second one with their end, what
// happens when the log cannot be written, what a hash chain over the recorded lines detects, and what
// weapon's own check of its log says of the same changes.
// Exits 1 when a result differs from the published one.
// Usage: node requests.mjs <weapon binary>
import { deepStrictEqual } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

if (!process.argv[2]) throw new Error('usage: node requests.mjs <weapon binary>');
const weapon = resolve(process.argv[2]);
const dir = mkdtempSync(join(tmpdir(), 'invocation-log-'));
const ok = 'local-root-just-ok';
const REQUESTS = [
  ['discover', 'weapon_discover', {}],
  ['list', 'weapon_list', {}],
  ['describe', 'weapon_describe', { id: ok }],
  ['invoke, succeeds', 'weapon_invoke', { id: ok }],
  ['invoke, fails', 'weapon_invoke', { id: 'local-root-just-fail' }],
  ['invoke, does not exist', 'weapon_invoke', { id: 'nope' }],
  ['script that invokes', 'weapon_rhai', { script: `invoke("${ok}")` }],
  ['script that logs', 'weapon_rhai', { script: 'log("x")' }],
  ['command, right token', 'weapon_exec', { command: 'true', token: 'exec-token-of-thirty-two-letters' }],
  ['command, wrong token', 'weapon_exec', { command: 'true', token: 'x' }],
  ['script command, right token', 'weapon_rhai', { script: 'sh("true")', token: 'exec-token-of-thirty-two-letters' }],
  ['script command, wrong token', 'weapon_rhai', { script: 'sh("true")', token: 'x' }],
  ['script, syntax error', 'weapon_rhai', { script: 'let =' }],
  ['call, unknown server', 'weapon_call', { remote: 'r', tool: 't', args: {} }],
  ['scan, incomplete', 'weapon_scan', { remote: 'r', action: {}, plan: true }],
];

const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const refused = (rows) => rows.flatMap((r, i) => (r.error ? [i] : []));

const lines = (file) => {
  try {
    return readFileSync(file, 'utf8').split('\n').filter(Boolean);
  } catch {
    return [];
  }
};

/** The line that says how something ended. */
const isEnd = (line) => JSON.parse(line).of !== undefined;

/** Send every request in one session; tell whether each was refused and how many lines it left. */
async function session(log) {
  const config = join(dir, 'weapon.toml');
  writeFileSync(config, [
    `root = ${JSON.stringify(join(dir, 'ws'))}`, `audit_log = ${JSON.stringify(log)}`,
    'exec_token = "exec-token-of-thirty-two-letters"', '[modes]', 'introspect = true', 'orchestrate = true', 'exec = true', '',
  ].join('\n'));
  const server = spawn(weapon, ['--config', config, 'mcp'], { stdio: ['pipe', 'pipe', 'ignore'] });
  const answers = createInterface({ input: server.stdout })[Symbol.asyncIterator]();
  const rows = [];
  try {
    for (const [i, [request, name, args]] of REQUESTS.entries()) {
      const before = lines(log).length;
      const message = { jsonrpc: '2.0', id: i, method: 'tools/call', params: { name, arguments: args } };
      server.stdin.write(`${JSON.stringify(message)}\n`);
      const answer = JSON.parse((await answers.next()).value);
      const left = lines(log).slice(before);
      const ends = left.filter(isEnd).length;
      rows.push({ request, error: answer.result?.isError ?? true, lines: left.length - ends, ends });
    }
  } finally {
    server.kill();
  }
  return rows;
}

const sha = (text) => createHash('sha256').update(text).digest('hex');
const chain = (records) => {
  let last = '';
  return records.map((record) => ({ record, hash: (last = sha(last + record)) }));
};
/** The first link that does not fit, counted from 1, or 0. */
const broken = (links) => chain(links.map((l) => l.record)).findIndex((l, i) => l.hash !== links[i].hash) + 1;

try {
  mkdirSync(join(dir, 'ws'));
  writeFileSync(join(dir, 'ws', 'justfile'), 'ok:\n\ttrue\nfail:\n\tfalse\n');
  const log = join(dir, 'audit.jsonl');
  console.log('Log can be written');
  const written = await session(log);
  console.table(written);
  deepStrictEqual(written.map((r) => r.lines), PUBLISHED.lines);
  deepStrictEqual(written.map((r) => r.ends), PUBLISHED.ends);
  deepStrictEqual(refused(written), PUBLISHED.refused);
  const leave = written.filter((r) => r.lines > 0).length;
  deepStrictEqual([written.length, leave, written.length - leave],
    [PUBLISHED.requests, PUBLISHED.leave_a_line, PUBLISHED.leave_none]);
  console.log('Log cannot be written (its path is a directory)');
  const deaf = await session(join(dir, 'ws'));
  console.table(deaf);
  deepStrictEqual(refused(deaf), PUBLISHED.refused_without_a_log);

  // The lines that say what was asked. The ends came later than the paper.
  const links = chain(lines(log).filter((line) => !isEnd(line)));
  const end = links.at(-1).hash;
  const altered = {
    'one record changed': links.map((l, i) => (i === 2 ? { ...l, record: l.record.replace('nope', 'ok') } : l)),
    'one record removed': links.filter((_, i) => i !== 2),
    'two records swapped': links.with(2, links[3]).with(3, links[2]),
    'cut after the fifth': links.slice(0, 5),
    'removed, chain recomputed': chain(links.filter((_, i) => i !== 2).map((l) => l.record)),
  };
  console.log(`Hash chain over the ${links.length} records`);
  const told = Object.entries(altered).map(([alteration, l]) => ({
    alteration,
    'chain breaks at record': broken(l) || 'nowhere',
    'last hash and count kept elsewhere': l.length === links.length && l.at(-1).hash === end ? 'match' : 'differ',
  }));
  console.table(told);
  deepStrictEqual(told.map((r) => Object.values(r).slice(1)), PUBLISHED.chain);

  // The same changes to the whole file, put to `weapon audit` with the hash of its last line.
  const own = lines(log);
  const config = join(dir, 'weapon.toml');
  writeFileSync(config, `root = ${JSON.stringify(join(dir, 'ws'))}\naudit_log = ${JSON.stringify(log)}\n`);
  const noted = sha(`${own.at(-1)}\n`);
  /** The lines without the third, each with a new number and hash, as anybody can write them. */
  const anew = [];
  for (const line of own.filter((_, i) => i !== 2)) {
    const entry = JSON.parse(line);
    entry.n = anew.length + 1;
    entry.prev = anew.length ? sha(`${anew.at(-1)}\n`) : null;
    anew.push(JSON.stringify(entry));
  }
  const files = {
    'nothing changed': own,
    'one record changed': own.map((l, i) => (i === 2 ? l.replace('fail', 'ok') : l)),
    'one record removed': own.filter((_, i) => i !== 2),
    'two records swapped': own.with(2, own[3]).with(3, own[2]),
    'cut after the fifth': own.slice(0, 5),
    'removed, chain recomputed': anew,
  };
  console.log(`weapon audit over the ${own.length} lines`);
  const checked = Object.entries(files).map(([alteration, l]) => {
    writeFileSync(log, `${l.join('\n')}\n`);
    const run = spawnSync(weapon, ['--config', config, 'audit', '--hash', noted], { encoding: 'utf8' });
    const { breaks: { first }, noted: { from } } = JSON.parse(run.stdout);
    const at = first.map(({ line }) => line).join(', ') || 'nowhere';
    return { alteration, 'chain breaks at line': at, 'noted hash holds from line': from ?? 'nowhere', exit: run.status };
  });
  console.table(checked);
  deepStrictEqual(checked.map((r) => Object.values(r).slice(1)), PUBLISHED.own_chain);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
