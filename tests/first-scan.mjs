// "The first scan, step by step" of docs/federation.md, as a reader does it: the two example files are
// copied, what the text tells to write into them is written, and its commands run as they stand, in a
// shell, against the stand-in of the scanner.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { promisify } from 'node:util';
import { open, scanner } from './scanner.mjs';
import { PROGRAM } from './weapon-server.mjs';

const ROOT = join(import.meta.dirname, '..');
const read = (file) => readFileSync(join(ROOT, file), 'utf8');
/** Change one line of an example; one that is not there any more is a fault. */
function set(text, line, now) {
  assert.equal(text.split(line).length, 2, `the example holds "${line}" once`);
  return text.replace(line, () => now);
}

export async function firstScan() {
  const guide = read('docs/federation.md').split('## The first scan, step by step')[1].split('\n## ')[0];
  const commands = guide.match(/^ +weapon .+$/gm).map((line) => line.trim());
  assert.equal(commands.length, 7, commands.join('\n'));
  const dir = mkdtempSync(join(tmpdir(), 'weapon-first-'));
  // A clone holds this folder, which the example names, even before its submodules are fetched.
  mkdirSync(join(dir, 'external/masscan'), { recursive: true });
  const scan = await scanner();
  try {
    const wanted = ['engagement = "engagement.toml"', 'allow = ["masscan_scan_start", "masscan_jobs_cancel"]'];
    for (const line of wanted) assert.ok(guide.includes(`\`${line}\``), `the guide says ${line}`);
    let config = set(read('weapon.example.toml'), 'http://127.0.0.1:8642/mcp', scan.url);
    config = set(config, '\nallow = []\n', `\n${wanted[1]}\n`);
    const write = (text) => writeFileSync(join(dir, 'weapon.toml'), text);
    // The end of the example is a day that passes; the guide tells the reader to write their own.
    const [end] = read('engagement.example.toml').match(/expires = "[^"]+"/);
    writeFileSync(join(dir, 'engagement.toml'), set(read('engagement.example.toml'), end, 'expires = "2999-01-01T00:00:00Z"'));
    const env = { ...process.env, PATH: `${dirname(PROGRAM)}${delimiter}${process.env.PATH}`, WEAPON_CONFIG: join(dir, 'weapon.toml'), WEAPON_ROOT: dir, RUST_LOG: 'warn' };
    const sh = async (line) => (await promisify(execFile)('sh', ['-c', line], { cwd: dir, env })).stdout;
    const [approve, engagement, plan, start, events, records, compare] = commands;

    // Without an engagement the plan is refused too.
    write(config);
    await assert.rejects(sh(plan), /engagement/);
    let agreed = set(config, '\nengagement = ""\n', `\n${wanted[0]}\n`);
    write(agreed);
    assert.equal(JSON.parse(await sh(engagement)).state, 'valid');
    // Nor does anything run that the operator has not approved.
    await assert.rejects(sh(plan), /not approved yet/);
    const lines = await sh(approve);
    assert.equal(scan.jobs.length, 0, 'printing the lines starts nothing');
    const scanner = '\n[federation.scan]\n';
    agreed = set(agreed, scanner, `\n${lines}${scanner}`);
    write(agreed);
    const planned = JSON.parse(await sh(plan));
    // 192.0.2.1 is excluded in the example, and the scanner has to be told.
    assert.deepEqual(planned.ranges, ['192.0.2.0', '192.0.2.2-192.0.2.15']);
    assert.equal(scan.jobs.length, 0, 'a plan starts nothing');

    const run = async (port) => {
      const { id } = JSON.parse(await sh(start));
      const [job] = scan.jobs;
      assert.equal(job.view.id, id, 'the third command answers the id');
      scan.tell(job, [open('192.0.2.7', port)]);
      scan.end(job);
      return id;
    };
    const first = await run(80);
    const told = (await sh(events.replace('<job>', first))).trim().split('\n').map((line) => JSON.parse(line));
    assert.ok(told.some((one) => one.data.ip === '192.0.2.7' && one.data.port === 80), JSON.stringify(told));
    assert.equal(JSON.parse(await sh(records.replace('<job>', first))).records.length, 1);
    const second = await run(443);
    const changed = JSON.parse(await sh(compare.replace('<earlier job>', first).replace('<later job>', second)));
    assert.deepEqual([changed.opened.map((one) => one.port), changed.closed.map((one) => one.port)], [[443], [80]]);

    // Without `allow` weapon still plans, and starts nothing.
    write(set(agreed, `\n${wanted[1]}\n`, '\nallow = []\n'));
    await sh(plan);
    await assert.rejects(sh(start), /allow/);
    assert.equal(scan.jobs.length, 2);
  } finally {
    scan.close();
    rmSync(dir, { recursive: true, force: true });
  }
}
