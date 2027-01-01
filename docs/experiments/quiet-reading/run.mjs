#!/usr/bin/env node
// Footprint of weapon on a tree of files, and a library planted in that tree. See README.md.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';
import { build } from '../host-inventory/tree.shared.mjs';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary>');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const HERE = dirname(fileURLToPath(import.meta.url));
const MAC = process.platform === 'darwin';
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
/** A reported line, `name: a=1 b=no`, as a name and its values. */
const values = (line) => {
  const [name, rest] = line.split(': ');
  const told = [...rest.matchAll(/([a-z][a-z ]*)=(\w+)/g)];
  return [name, Object.fromEntries(told.map(([, key, value]) => [key, /^\d+$/.test(value) ? Number(value) : value]))];
};

const temp = realpathSync(mkdtempSync(join(tmpdir(), 'quiet-reading-')));
const root = join(temp, 'lab');
const marker = join(temp, 'marker');
const env = { ...process.env, MARKER: marker };

const entries = () => ['.', ...readdirSync(root, { recursive: true })].sort();
const ran = () => (existsSync(marker) ? 'yes' : 'no');
const hash = (path) => (statSync(path).isFile() ? createHash('sha256').update(readFileSync(path)).digest('hex') : '');
const hashes = () => new Map(entries().map((entry) => [entry, hash(join(root, entry))]));
const stats = () => new Map(entries().map((entry) => [entry, statSync(join(root, entry), { bigint: true })]));

/** Runs an action and reports how many entries it changed, by attribute. */
async function footprint(action) {
  const content = hashes();
  // Access times go to the past, so that a file system that updates them lazily updates them now.
  for (const entry of entries()) utimesSync(join(root, entry), new Date('2020-01-01'), statSync(join(root, entry)).mtime);
  const before = stats();
  const result = await action();
  const after = stats();
  const contentAfter = hashes();
  const changed = (attribute) => [...before].filter(([entry, stat]) => stat[attribute] !== after.get(entry)?.[attribute]);
  const read = changed('atimeNs').map(([entry]) => entry);
  console.log(`  access time changed: ${read.join(', ')}`);
  const edited = [...content].filter(([entry, digest]) => digest !== contentAfter.get(entry)).length;
  return `entries=${before.size} content=${edited} size=${changed('size').length} mtime=${changed('mtimeNs').length} `
    + `ctime=${changed('ctimeNs').length} atime=${read.length} ${result}`;
}

function configure(name, settings = '') {
  const path = join(temp, `${name}.toml`);
  writeFileSync(path, `root = ${JSON.stringify(root)}\n${settings}`);
  return path;
}
function discover(config, prefix = []) {
  const [program, ...args] = [...prefix, weapon, '--config', config, 'discover'];
  const run = spawnSync(program, args, { cwd: temp, env, encoding: 'utf8' });
  if (run.status !== 0) throw new Error(`discover failed: ${run.stderr}`);
  return { records: JSON.parse(run.stdout).length, warnings: run.stderr + run.stdout };
}
const freePort = () => new Promise((done) => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});

async function serve() {
  const port = await freePort();
  const child = spawn(weapon, ['--config', configure('serve', `bind = "127.0.0.1:${port}"\nlocal_token = "local"\n`), 'serve'], { cwd: temp, env, stdio: 'ignore' });
  const ended = new Promise((done) => { child.once('exit', done); });
  try {
    const url = `http://127.0.0.1:${port}`;
    let answer;
    for (let i = 0; i < 100 && !answer; i++) {
      answer = await fetch(`${url}/capabilities`).catch(() => new Promise((done) => { setTimeout(done, 50); }));
    }
    if (!answer) throw new Error('serve did not answer');
    const body = await answer.json();
    const records = (Array.isArray(body) ? body : body.capabilities).length;
    const exec = await fetch(`${url}/exec`, {
      method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer local' }, body: JSON.stringify({ command: 'true' }),
    });
    const refused = exec.status === 403 && /disabled/.test(await exec.text());
    const sockets = execFileSync('lsof', ['-nP', '-a', '-p', String(child.pid), '-iTCP', '-sTCP:LISTEN', '-Fn'], { encoding: 'utf8' })
      .split('\n').filter((line) => line.startsWith('n')).length;
    return `records=${records} sockets=${sockets} exec=${refused ? 'refused' : 'ALLOWED'}`;
  } finally {
    child.kill();
    await ended;
  }
}

try {
  build(root);
  const plain = configure('plain');
  const lines = [];
  const report = (line) => { lines.push(line); console.log(line); };

  report(`discover: ${await footprint(() => `records=${discover(plain).records}`)}`);
  report(`serve: ${await footprint(serve)}`);

  const plugins = join(root, '.weapon/plugins');
  mkdirSync(plugins);
  const library = join(plugins, `planted.${MAC ? 'dylib' : 'so'}`);
  execFileSync('cc', [MAC ? '-dynamiclib' : '-shared', '-fPIC', '-o', library, join(HERE, 'planted.c')]);
  report(`planted library: ${await footprint(() => {
    discover(plain);
    return `ran=${ran()}`;
  })}`);
  // The same folder again, now because the configuration names it.
  const named = (folder) => configure('named', `plugins_dir = ${JSON.stringify(folder)}\n`);
  const inside = /lies inside/.test(discover(named(plugins)).warnings) ? 'yes' : 'no';
  report(`planted folder named in the configuration: refused=${inside} ran=${ran()}`);
  // In a folder of the operator it is listed as one that has no description, and still nothing opens it.
  const own = join(temp, 'own');
  mkdirSync(own);
  copyFileSync(library, join(own, basename(library)));
  const listed = /plugin-[a-z0-9-]*describe/.test(discover(named(own)).warnings) ? 'yes' : 'no';
  report(`library in the operator's own folder: listed=${listed} ran=${ran()}`);
  rmSync(plugins, { recursive: true });

  if (MAC) {
    const deny = (what) => ['sandbox-exec', '-p', `(version 1)(allow default)${what.map((w) => `(deny ${w})`).join('')}`];
    const { records } = discover(plain, deny(['network*', 'file-write*', 'process-fork']));
    const [program, ...args] = [...deny(['network*']), weapon, '--config', configure('offline', `bind = "127.0.0.1:${await freePort()}"\n`), 'serve'];
    const run = spawnSync(program, args, { cwd: temp, env, timeout: 5000 });
    report(`sandbox: discover records=${records}, serve starts=${run.status === 1 ? 'no' : 'yes'}`);
  } else {
    console.log('sandbox: skipped, it needs sandbox-exec of macOS');
  }

  const { sandbox, ...anywhere } = PUBLISHED;
  const same = isDeepStrictEqual(Object.fromEntries(lines.map(values)), MAC ? PUBLISHED : anywhere);
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(temp, { recursive: true, force: true });
}
