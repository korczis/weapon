// The real masscand over a program that finds what it is told to, for tests that need records:
// masscan itself understands every scan and runs the offline ones, and only a scan that would
// transmit is played, so nothing reaches a network.
import { spawn } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { held } from './held.mjs';

/** `federation/masscan.toml`: tables of names, numbers and lists, which JSON reads as well. */
export const TABLE = readFileSync(new URL('../federation/masscan.toml', import.meta.url), 'utf8');
export function table() {
  const all = {};
  let into = all;
  for (const line of TABLE.split('\n')) {
    const [, head] = /^\[([\w.]+)\]$/.exec(line) || [];
    if (head) into = head.split('.').reduce((at, key) => (at[key] ??= {}), all);
    const [, key, value] = /^(\w+) = (.+)$/.exec(line) || [];
    if (key) into[key] = JSON.parse(value);
  }
  return all;
}

const free = () => new Promise((done) => {
  const probe = createServer().listen(0, '127.0.0.1', () => {
    const { port } = probe.address();
    probe.close(() => done(port));
  });
});

/** One line as masscan prints it (`out-ndjson.c`); masscand makes a record of it. */
export const open = (ip, port) => ({ ip, port, proto: 'tcp', rec_type: 'status', data: { status: 'open', reason: 'syn-ack', ttl: 64 } });
export const banner = (ip, port, service, text) => ({ ip, port, proto: 'tcp', rec_type: 'banner', data: { service_name: service, banner: text } });

export async function start(program = process.env.WEAPON_MASSCAND) {
  if (!program) throw new Error('WEAPON_MASSCAND names no program; run scripts/neighbours.sh');
  const dir = mkdtempSync(join(tmpdir(), 'weapon-scanner-'));
  mkdirSync(join(dir, 'state'));
  const played = join(dir, 'masscan');
  writeFileSync(played, `#!/bin/sh
# A scan is the one call that begins with -c and does not end with --echo.
for last; do :; done
PATH="${dirname(program)}:$PATH"
case "$1:$last" in -c:--echo*) exec masscan "$@";; -c:*) ;; *) exec masscan "$@";; esac
grep -q '^offline' "$2" && exec masscan "$@"
trap 'exit 1' INT TERM
echo '{"state":"running","rate":{"pps":100.0},"progress":{"found":0,"syn":{"sent":4,"total":8}}}' >&2
cat "${dir}/found"
while [ -e "${dir}/hold" ]; do sleep 0.1; done
echo '{"state":"waiting","rate":{"pps":0.0},"progress":{"found":3,"syn":{"sent":8,"total":8}}}' >&2
`);
  chmodSync(played, 0o755);
  const hold = (on) => (on ? writeFileSync(join(dir, 'hold'), '') : rmSync(join(dir, 'hold'), { force: true }));
  const port = await free();
  const child = held(spawn(program, ['--mcp', `--listen=127.0.0.1:${port}`, '--state-dir', join(dir, 'state'), '--allow', '192.0.2.0/24', '--masscan', played], { stdio: ['ignore', 'ignore', 'pipe'] }), () => hold(false));
  let said = '';
  child.stderr.on('data', (text) => { said += text; });
  const url = `http://127.0.0.1:${port}/mcp`;
  let session;
  let id = 0;
  async function ask(method, params) {
    id += 1;
    const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream', ...(session ? { 'mcp-session-id': session } : {}) };
    const answer = await fetch(url, { method: 'POST', headers, body: JSON.stringify({ jsonrpc: '2.0', id, method, params }) });
    session = answer.headers.get('mcp-session-id') || session;
    const text = await answer.text();
    const told = JSON.parse(text.startsWith('{') ? text : text.split('\n').filter((l) => l.startsWith('data: {')).pop().slice(6));
    if (told.error) throw new Error(told.error.message);
    return told.result;
  }
  const hello = { protocolVersion: '2025-03-26', capabilities: {}, clientInfo: { name: 'weapon-tests', version: '0' } };
  for (let tries = 0; ; tries++) {
    try { await ask('initialize', hello); break; } catch (e) {
      if (tries > 100 || child.exitCode !== null) throw new Error(`the scanner does not answer: ${e.message}\n${said}`);
      await new Promise((done) => { setTimeout(done, 100); });
    }
  }
  return {
    url,
    ask,
    call: (name, args) => ask('tools/call', { name, arguments: args }),
    finds: (lines) => writeFileSync(join(dir, 'found'), lines.map((line) => `${JSON.stringify({ timestamp: '1700000000', ...line })}\n`).join('')),
    hold,
    end() {
      child.kill();
      rmSync(dir, { recursive: true, force: true });
    },
  };
}
