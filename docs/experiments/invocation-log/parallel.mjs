// What parallel HTTP calls do to the audit log: 2,000 calls at each level of concurrency.
// Each call leaves two records, its start and its end. Exits 1 when a record is missing or shares a line. The order of the times depends on the machine
// and is only shown.
// Usage: node parallel.mjs <weapon binary>
import { strictEqual } from 'node:assert';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

if (!process.argv[2]) throw new Error('usage: node parallel.mjs <weapon binary>');
const weapon = resolve(process.argv[2]);
const RUNS = 10;
const CALLS = 200;
/** `before_the_fix` is an older build, three repetitions added up. It is shown, never compared. */
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const dir = mkdtempSync(join(tmpdir(), 'parallel-log-'));
const log = join(dir, 'audit.jsonl');

const freePort = () => new Promise((done) => {
  const probe = createServer().listen(0, '127.0.0.1', () => {
    const { port } = probe.address();
    probe.close(() => done(port));
  });
});
const whole = (line) => {
  try {
    return Boolean(JSON.parse(line).ts);
  } catch {
    return false;
  }
};

let server;
try {
  mkdirSync(join(dir, 'ws'));
  writeFileSync(join(dir, 'ws', 'justfile'), 'ok:\n\ttrue\n');
  const address = `127.0.0.1:${await freePort()}`;
  const config = join(dir, 'weapon.toml');
  writeFileSync(config, [
    `root = ${JSON.stringify(join(dir, 'ws'))}`, `audit_log = ${JSON.stringify(log)}`,
    `bind = "${address}"`, 'local_token = "local"', '',
  ].join('\n'));
  server = spawn(weapon, ['--config', config, 'serve'], { stdio: 'ignore' });
  const up = () => fetch(`http://${address}/healthz`).then((r) => r.ok, () => false);
  for (let i = 0; !(await up()); i += 1) {
    if (i === 100) throw new Error('the server did not start');
    await new Promise((go) => setTimeout(go, 50));
  }
  const call = async () => {
    const answer = await fetch(`http://${address}/invoke`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', authorization: 'Bearer local' },
      body: JSON.stringify({ id: 'local-root-just-ok' }),
    });
    await answer.text();
    if (!answer.ok) throw new Error(`a call was answered ${answer.status}`);
  };

  const table = [];
  for (const clients of [1, 4, 8, 16]) {
    const row = { clients, calls: RUNS * CALLS, records: 0, alone: 0, shared: 0, 'times out of order': 0 };
    for (let run = 0; run < RUNS; run += 1) {
      rmSync(log, { force: true });
      let left = CALLS;
      await Promise.all(Array.from({ length: clients }, async () => {
        while (left > 0) {
          left -= 1;
          await call();
        }
      }));
      const text = readFileSync(log, 'utf8');
      // Every record in file order, whether or not it has a line of its own.
      const times = [...text.matchAll(/"ts":"([^"]+)"\}/g)].map((m) => m[1]);
      const alone = text.split('\n').filter(whole).length;
      row.records += times.length;
      row.alone += alone;
      row.shared += times.length - alone;
      row['times out of order'] += times.filter((t, i) => i > 0 && t < times[i - 1]).length;
    }
    table.push(row);
  }
  console.table(table);
  console.log('Published for the build from before the fix');
  console.table(PUBLISHED.before_the_fix);
  strictEqual(RUNS * CALLS, PUBLISHED.calls);
  for (const row of table) {
    strictEqual(row.records, 2 * row.calls, `records at ${row.clients} clients`);
    strictEqual(row.shared, 0, `records sharing a line at ${row.clients} clients`);
  }
} finally {
  server?.kill();
  rmSync(dir, { recursive: true, force: true });
}
