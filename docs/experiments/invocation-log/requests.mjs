// Which MCP requests leave a line in the audit log, what happens when the log cannot be written,
// and what a hash chain over the recorded lines would detect.
// Exits 1 when a result differs from the published one.
// Usage: node requests.mjs <weapon binary>
import { deepStrictEqual } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

if (!process.argv[2]) throw new Error('usage: node requests.mjs <weapon binary>');
const weapon = resolve(process.argv[2]);
const dir = mkdtempSync(join(tmpdir(), 'invocation-log-'));
const ok = 'local-ws-just-ok';
const REQUESTS = [
  ['discover', 'weapon_discover', {}],
  ['list', 'weapon_list', {}],
  ['describe', 'weapon_describe', { id: ok }],
  ['invoke, succeeds', 'weapon_invoke', { id: ok }],
  ['invoke, fails', 'weapon_invoke', { id: 'local-ws-just-fail' }],
  ['invoke, does not exist', 'weapon_invoke', { id: 'nope' }],
  ['script that invokes', 'weapon_rhai', { script: `invoke("${ok}")` }],
  ['script that logs', 'weapon_rhai', { script: 'log("x")' }],
  ['command, right token', 'weapon_exec', { command: 'true', token: 't' }],
  ['command, wrong token', 'weapon_exec', { command: 'true', token: 'x' }],
  ['script command, right token', 'weapon_rhai', { script: 'sh("true")', token: 't' }],
  ['script command, wrong token', 'weapon_rhai', { script: 'sh("true")', token: 'x' }],
  ['script, syntax error', 'weapon_rhai', { script: 'let =' }],
  ['call, unknown server', 'weapon_call', { remote: 'r', tool: 't', args: {} }],
  ['scan, incomplete', 'weapon_scan', { remote: 'r', action: {}, plan: true }],
];

/** Published: lines per request, requests refused with a writable log and with an unwritable one. */
const LINES = [0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0];
const REFUSED = [5, 9, 11, 12, 13, 14];
const REFUSED_DEAF = [3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14];
const CHAIN = [[3, 'match'], [3, 'differ'], [3, 'match'], ['nowhere', 'differ'], ['nowhere', 'differ']];
const refused = (rows) => rows.flatMap((r, i) => (r.error ? [i] : []));

const lines = (file) => {
  try {
    return readFileSync(file, 'utf8').split('\n').filter(Boolean);
  } catch {
    return [];
  }
};

/** Send every request in one session; tell whether each was refused and how many lines it left. */
async function session(log) {
  const config = join(dir, 'weapon.toml');
  writeFileSync(config, [
    `root = ${JSON.stringify(join(dir, 'ws'))}`, `audit_log = ${JSON.stringify(log)}`,
    'exec_token = "t"', '[modes]', 'introspect = true', 'orchestrate = true', 'exec = true', '',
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
      rows.push({ request, error: answer.result?.isError ?? true, lines: lines(log).length - before });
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
  deepStrictEqual(written.map((r) => r.lines), LINES);
  deepStrictEqual(refused(written), REFUSED);
  console.log('Log cannot be written (its path is a directory)');
  const deaf = await session(join(dir, 'ws'));
  console.table(deaf);
  deepStrictEqual(refused(deaf), REFUSED_DEAF);

  const links = chain(lines(log));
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
  deepStrictEqual(told.map((r) => Object.values(r).slice(1)), CHAIN);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
