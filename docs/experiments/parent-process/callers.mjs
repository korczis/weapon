// Who is the parent of `just` when one recipe is started in fifteen ways, and what three rules say.
// Exits 1 when a parent, a terminal or a verdict differs from the published one.
// Usage: node callers.mjs <weapon binary>
import { deepStrictEqual } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

if (!process.argv[2]) throw new Error('usage: node callers.mjs <weapon binary>');
if (process.platform !== 'darwin') throw new Error('written for macOS: script(1) takes other arguments elsewhere');
const weapon = resolve(process.argv[2]);
const STARTS = 20;
/** The names in demo/detect/weapon-lotl.bt. */
const LISTED = ['weapon', 'node', 'python3', 'sh'];
/** Its table holds the parent and whether it had a terminal, in the order of the conditions below. */
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const dir = mkdtempSync(join(tmpdir(), 'parent-process-'));
const out = join(dir, 'starts.txt');
const file = (name, text) => writeFileSync(join(dir, name), text);

const freePort = () => new Promise((done) => {
  const probe = createServer().listen(0, '127.0.0.1', () => {
    const { port } = probe.address();
    probe.close(() => done(port));
  });
});
/** Run a command to its end in a session of its own, so without a terminal. */
const run = (command, args) => new Promise((done, fail) => {
  const child = spawn(command, args, { cwd: dir, detached: true, stdio: 'ignore' });
  child.on('error', fail).on('exit', done);
});
const background = (...command) => () => run(command[0], command.slice(1));
const terminal = (...command) => () => run('script', ['-q', '/dev/null', ...command]);

let server;
try {
  const address = `127.0.0.1:${await freePort()}`;
  mkdirSync(join(dir, 'ws'));
  file('ws/justfile', [
    'probe:',
    `\t@p=$(ps -o ppid= -p $PPID); echo "$(basename $(ps -o comm= -p $p)) $(ps -o tty= -p $PPID)" >> '${out}'`, '',
  ].join('\n'));
  file('Makefile', 'probe:\n\t@just -f ws/justfile probe\n');
  file('hook.sh', '#!/bin/sh\njust -f ws/justfile probe\necho done\n');
  chmodSync(join(dir, 'hook.sh'), 0o755);
  file('direct.mjs', "import { spawnSync } from 'node:child_process';\nspawnSync('just', ['-f', 'ws/justfile', 'probe']);\n");
  file('shell.mjs', "import { execSync } from 'node:child_process';\nexecSync('just -f ws/justfile probe; true');\n");
  file('probe.rhai', 'invoke("local-root-just-probe")');
  file('weapon.toml', `root = "ws"\naudit_log = "audit.jsonl"\nbind = "${address}"\nlocal_token = "local"\n[modes]\nelevated = true\n`);
  const own = [weapon, '--config', 'weapon.toml'];
  const typed = 'just -f ws/justfile probe; true';

  const mcp = () => new Promise((done, fail) => {
    const child = spawn(own[0], [...own.slice(1), 'mcp'], { cwd: dir, detached: true, stdio: ['pipe', 'pipe', 'ignore'] });
    child.on('error', fail).on('exit', done);
    child.stdout.once('data', () => child.kill());
    const params = { name: 'weapon_invoke', arguments: { id: 'local-root-just-probe' } };
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params })}\n`);
  });
  server = spawn(own[0], [...own.slice(1), 'serve'], { cwd: dir, detached: true, stdio: 'ignore' });
  const up = () => fetch(`http://${address}/healthz`).then((r) => r.ok, () => false);
  for (let i = 0; !(await up()); i += 1) {
    if (i === 100) throw new Error('the server did not start');
    await new Promise((go) => setTimeout(go, 50));
  }
  const http = () => fetch(`http://${address}/invoke`, {
    method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer local' }, body: '{"id":"local-root-just-probe"}',
  }).then((r) => r.text());

  const conditions = [
    ['zsh', terminal('zsh', '-fc', typed)],
    ['bash', terminal('bash', '-c', typed)],
    ['zsh in the background', background('zsh', '-fc', typed)],
    ['make', terminal('make', 'probe')],
    ['make in the background', background('make', 'probe')],
    ['hook script', terminal('./hook.sh')],
    ['hook script in the background', background('./hook.sh')],
    ['node', terminal('node', 'direct.mjs')],
    ['node through a shell', terminal('node', 'shell.mjs')],
    ['node in the background', background('node', 'direct.mjs')],
    ['weapon invoke', terminal(...own, 'invoke', 'local-root-just-probe')],
    ['weapon rhai', terminal(...own, 'rhai', 'probe.rhai')],
    ['weapon rhai in the background', background(...own, 'rhai', 'probe.rhai')],
    ['weapon mcp', mcp],
    ['weapon serve', http],
  ];
  const table = [];
  for (const [condition, start] of conditions) {
    rmSync(out, { force: true });
    for (let i = 0; i < STARTS; i += 1) await start();
    const seen = existsSync(out) ? readFileSync(out, 'utf8').trim().split('\n') : [];
    const kinds = new Set(seen.map((l) => l.trim().replace(/ ttys\d+$/, ' tty')));
    if (seen.length !== STARTS || kinds.size !== 1) {
      throw new Error(`${condition}: ${seen.length} starts, ${[...kinds].join(' / ')}`);
    }
    const [parent, tty] = [...kinds][0].split(' ');
    const listed = LISTED.includes(parent);
    const none = tty !== 'tty';
    const say = (alert) => (alert ? 'alert' : 'quiet');
    table.push({
      condition, starts: seen.length, parent, terminal: none ? 'no' : 'yes',
      'listed name': say(listed), 'no terminal': say(none), both: say(listed && none),
    });
  }
  console.table(table);
  const viaWeapon = table.filter((r) => r.parent === 'weapon');
  const others = table.filter((r) => r.parent !== 'weapon');
  const alerts = (rule) => ({ weapon: viaWeapon.filter((r) => r[rule] === 'alert').length,
    ordinary: others.filter((r) => r[rule] === 'alert').length });
  deepStrictEqual({ starts: STARTS, conditions: table.length, through_weapon: viaWeapon.length, ordinary: others.length,
    listed: alerts('listed name'), no_terminal: alerts('no terminal'), both: alerts('both'),
    table: table.map((r) => `${r.parent} ${r.terminal}`) }, PUBLISHED);
  console.log(spawnSync('just', ['--version'], { encoding: 'utf8' }).stdout.trim());
} finally {
  server?.kill();
  rmSync(dir, { recursive: true, force: true });
}
