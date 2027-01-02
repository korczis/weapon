// What a strict client of MCP gets from `weapon mcp`: one line after another is written to the process, right
// ones and broken ones, and each answer is judged by the rules of JSON-RPC 2.0 and of the protocol.
// Usage: node docs/experiments/topic-mcp-server/run.mjs <weapon binary> [--write]
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary> [--write]');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const published = new URL('published.json', import.meta.url);
const dir = realpathSync(mkdtempSync(join(tmpdir(), 'mcp-server-')));
mkdirSync(join(dir, 'nothing'));
writeFileSync(join(dir, 'justfile'), 'fine:\n\t@echo done\nbad:\n\t@exit 3\nhigh:\n\t@git push\n');
writeFileSync(join(dir, 'weapon.toml'), `root = "${dir}"\naudit_log = "${join(dir, 'audit.jsonl')}"\n`);
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_')));

/** A process of its own, asked line by line. */
function client() {
  const child = spawn(weapon, ['--config', join(dir, 'weapon.toml'), 'mcp'], { cwd: dir, env, stdio: ['pipe', 'pipe', 'ignore'] });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const ended = new Promise((done) => { child.once('exit', (code) => done(code)); });
  child.stdin.on('error', () => {});
  return { child, lines, ended, say: (bytes) => child.stdin.write(Buffer.concat([Buffer.from(bytes), Buffer.from('\n')])) };
}
const PROBE = 'probe';
/** What comes back for one line. A ping follows it, and its answer shows that nothing more will come. */
async function answer(line, id) {
  const one = client();
  one.say(line);
  const answers = [];
  // A line without an id of its own is answered before the next one is read, if at all.
  const waited = id !== undefined && id !== null;
  one.say(JSON.stringify({ jsonrpc: '2.0', id: PROBE, method: 'ping' }));
  let probed = false;
  // A call runs by itself, so its answer may come after that of the ping.
  while (!probed || (waited && !answers.length)) {
    const { value, done } = await one.lines.next();
    if (done) break;
    const told = JSON.parse(value);
    if (told.id === PROBE) probed = true; else answers.push(told);
  }
  one.child.stdin.end();
  const code = await one.ended;
  return { answers, alive: probed, code };
}
/** How a strict client reads it. */
function judged({ answers, alive }, id) {
  if (!alive) return 'the server ends';
  if (!answers.length) return 'silence';
  const [told] = answers;
  const whole = answers.length === 1 && told.jsonrpc === '2.0' && ('result' in told) !== ('error' in told);
  if (!whole || !isDeepStrictEqual(told.id, id ?? null)) return 'no valid answer';
  if (told.error) return `error ${told.error.code}`;
  return told.result.isError === true ? 'tool error' : 'result';
}

const request = (id, method, params) => JSON.stringify({ jsonrpc: '2.0', id, method, params });
const call = (id, name, args) => request(id, 'tools/call', { name, arguments: args });
// What is sent, the line, and the id a strict client waits for; without one it waits for none of its own.
const LINES = {
  'the tools are asked for': [request(1, 'tools/list'), 1],
  'a tool that succeeds': [call(2, 'weapon_summary', {}), 2],
  'a recipe that fails': [(ids) => call(3, 'weapon_invoke', { id: ids.bad }), 3],
  'a recipe marked high': [(ids) => call(4, 'weapon_invoke', { id: ids.high }), 4],
  'an unknown capability': [call(5, 'weapon_describe', { id: 'nobody' }), 5],
  'a misspelt argument': [call(6, 'weapon_list', { kinds: 'script' }), 6],
  'an unknown tool': [call(7, 'nmap', {}), 7],
  'a misspelt name in the call': [request(8, 'tools/call', { name: 'weapon_summary', argument: {} }), 8],
  'an unknown method': [request(9, 'resources/list'), 9],
  'a request without a method': ['{"jsonrpc":"2.0","id":10}', 10],
  'a request without the version of JSON-RPC': ['{"id":11,"method":"ping"}', 11],
  'a request before the greeting': [request(12, 'ping'), 12],
  'a notification': ['{"jsonrpc":"2.0","method":"notifications/initialized"}'],
  'half a message': ['{"jsonrpc":"2.0","id":13,', null],
  'a line that is not in UTF-8': [Buffer.from([0x7b, 0x22, 0xff, 0xfe, 0x22, 0x7d]), null],
  'a number in place of a message': ['42', null],
  'two requests in one list': [`[${request(14, 'ping')},${request(15, 'ping')}]`, null],
};

try {
  const first = await answer(request(0, 'initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'strict', version: '0' } }), 0);
  const list = await answer(call(0, 'weapon_list', {}), 0);
  const ids = Object.fromEntries(JSON.parse(list.answers[0].result.content[0].text).map((c) => [c.name, c.id]));
  const answers = {};
  for (const [what, [line, id]] of Object.entries(LINES)) {
    answers[what] = judged(await answer(typeof line === 'function' ? line(ids) : line, id), id);
  }
  // The result of a recipe that failed is no tool error, and holds its exit code.
  const failed = await answer(call(1, 'weapon_invoke', { id: ids.bad }), 1);
  const result = {
    asked_version: '2025-06-18',
    answered_version: first.answers[0].result.protocolVersion,
    messages: Object.keys(LINES).length,
    answers,
    exit_of_the_failed_recipe: JSON.parse(failed.answers[0].result.content[0].text).exit,
  };
  console.log(JSON.stringify(result, null, 2));
  if (process.argv[3] === '--write') writeFileSync(published, `${JSON.stringify(result, null, 2)}\n`);
  const same = isDeepStrictEqual(result, JSON.parse(readFileSync(published, 'utf8')));
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}
