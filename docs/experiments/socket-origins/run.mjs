// Who gets through to the script socket of `weapon serve`, asked with real handshakes: pages that name their
// origin as a browser would, one that reaches the server under a foreign name, and a client that names none.
// Then what such a client may do without the local token and with it.
// Usage: node docs/experiments/socket-origins/run.mjs <weapon binary>
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary>');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const LISTED = 'https://listed.example';

const dir = realpathSync(mkdtempSync(join(tmpdir(), 'socket-origins-')));
const port = await new Promise((done) => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const { port: free } = server.address();
    server.close(() => done(free));
  });
});
writeFileSync(join(dir, 'weapon.toml'), [
  `root = "${dir}"`, `bind = "127.0.0.1:${port}"`, `audit_log = "${join(dir, 'audit.jsonl')}"`,
  'local_token = "a local token for this experiment"', `live_origins = ["${LISTED}"]`,
].join('\n'));
const server = spawn(weapon, ['--config', join(dir, 'weapon.toml'), 'serve'], { cwd: dir, stdio: 'ignore' });

/** The status of one handshake: 101 opens the socket. */
const handshake = (headers) => new Promise((done, failed) => {
  const asked = request({ host: '127.0.0.1', port, path: '/live', headers: {
    Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'dGhlIHNhbXBsZSBub25jZQ==', ...headers,
  } });
  asked.on('upgrade', (answer, socket) => { socket.destroy(); done(answer.statusCode); });
  asked.on('response', (answer) => { answer.resume(); done(answer.statusCode); });
  asked.on('error', failed);
  asked.end();
});
/** The type of the last answer to one request over a socket that names no page. */
const say = (frame) => new Promise((done, failed) => {
  const socket = new WebSocket(`ws://127.0.0.1:${port}/live`);
  socket.onerror = () => failed(new Error('the socket failed'));
  socket.onopen = () => socket.send(JSON.stringify({ id: 1, ...frame }));
  socket.onmessage = ({ data }) => {
    const told = JSON.parse(data);
    if (told.id === 1 && ['diagnostics', 'result', 'refused', 'error'].includes(told.type)) { socket.close(); done(told.type); }
  };
});

try {
  for (let tries = 0; ; tries++) {
    try { await handshake({}); break; } catch (e) { if (tries > 200) throw e; await wait(50); }
  }
  const own = `127.0.0.1:${port}`;
  const rebound = `rebound.example:${port}`;
  const result = {
    'own page': await handshake({ Host: own, Origin: `http://${own}` }),
    'foreign page': await handshake({ Host: own, Origin: 'https://foreign.example' }),
    'foreign name for this machine': await handshake({ Host: rebound, Origin: `http://${rebound}` }),
    'listed page': await handshake({ Host: own, Origin: LISTED }),
    'another page of the listed host': await handshake({ Host: own, Origin: LISTED, Referer: `${LISTED}/another` }),
    'no origin': await handshake({ Host: own }),
    'check without the token': await say({ type: 'check', script: '40 + 2' }),
    'run without the token': await say({ type: 'run', script: '40 + 2' }),
    'run with the token': await say({ type: 'run', script: '40 + 2', local: 'a local token for this experiment' }),
  };
  for (const [name, row] of Object.entries(result)) console.log(name.padEnd(32), row);
  const same = isDeepStrictEqual(result, PUBLISHED);
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  server.kill();
  await new Promise((done) => { server.exitCode === null && server.signalCode === null ? server.once('exit', done) : done(); });
  rmSync(dir, { recursive: true, force: true });
}
