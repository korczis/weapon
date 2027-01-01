// `weapon serve` for the browser tests, on a port of its own over a small workspace.
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { text } from 'node:stream/consumers';
import { held } from './held.mjs';
import { TABLE } from './scanner-real.mjs';

const ROOT = join(import.meta.dirname, '..');
export const PROGRAM = join(process.env.CARGO_TARGET_DIR || join(ROOT, 'target'), 'debug/weapon');
const SCAN = `[federation.scan]\n${TABLE.replace(/^\[([\w.]+)\]$/gm, '[federation.scan.$1]')}`;

/** An engagement for the addresses the documents use; `until` is its end. */
export const grant = (until) => `reference = 'letter 7'\ntargets = ['192.0.2.0/24']\nexclude = ['192.0.2.250']\nports = '22,80,443'\nrate = 100\nseconds = 60\nexpires = '${until}'\n`;

/** One scanner of the configuration. */
export const joined = (name, url, allow) => `[[federation]]\nname = '${name}'\nurl = '${url}'\nnew_tools = 'run'\nallow = ${JSON.stringify(allow)}\n${SCAN}`;

/** A library that gives one answer to every question, as a WebAssembly module. */
export function library(dir, answer) {
  const leb = (n) => (n < 128 ? [n] : [(n & 127) | 128, ...leb(n >> 7)]);
  const text = (s) => [...leb(s.length), ...Buffer.from(s)];
  const list = (id, items) => { const inner = [...leb(items.length), ...items.flat()]; return [id, ...leb(inner.length), ...inner]; };
  const code = (body) => [...leb(body.length + 2), 0, ...body, 0x0b];
  const said = Buffer.from(JSON.stringify(answer));
  const size = Buffer.alloc(4);
  size.writeUInt32LE(said.length);
  const module = Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
    ...list(1, [[0x60, 1, 0x7f, 1, 0x7f], [0x60, 2, 0x7f, 0x7f, 0], [0x60, 2, 0x7f, 0x7f, 1, 0x7f]]),
    ...list(3, [[0], [1], [2]]), ...list(5, [[0, 1]]),
    ...list(7, [[...text('memory'), 2, 0], [...text('alloc'), 0, 0], [...text('free'), 0, 1], [...text('ask'), 0, 2]]),
    ...list(10, [code([0x41, 0x80, 0x20]), code([]), code([0x41, 0])]), // alloc answers 4096, ask answers 0
    ...list(11, [[0, 0x41, 0, 0x0b, ...leb(said.length + 4), ...size, ...said]])]);
  const path = join(dir, 'groups.wasm');
  writeFileSync(path, module);
  const sha256 = createHash('sha256').update(module).digest('hex');
  return `[[library]]\nname = 'groups'\npath = '${path}'\nsha256 = '${sha256}'\nentry = 'ask'\nalloc = 'alloc'\nfree = 'free'\n`
    + "[groups]\nlibrary = 'groups'\ncapability = 'components'\nmost_vertices = 400\nmost_edges = 4000\n";
}

/** What a program prints for this input. The tests' own servers answer meanwhile. */
export async function run(program, args, { input = '', ...options } = {}) {
  const child = held(spawn(program, args, { ...options, stdio: ['pipe', 'pipe', 'ignore'] }));
  // A program may end without reading its input; its answer and its exit code judge it, not the pipe.
  child.stdin.on('error', (e) => { if (e.code !== 'EPIPE') throw e; });
  child.stdin.end(input);
  return text(child.stdout);
}

/** A `weapon serve` that listens, and its address. */
export async function serving(args, options) {
  const child = held(spawn(PROGRAM, [...args, 'serve'], { ...options, stdio: ['ignore', 'pipe', 'inherit'] }));
  const url = await new Promise((done, fail) => {
    child.on('error', fail);
    child.on('exit', () => fail(new Error('weapon serve ended')));
    child.stdout.on('data', (text) => { const at = /http:\/\/[\d.:]+/.exec(text); if (at) done(`${at[0]}/`); });
  });
  return { child, url };
}

/** Start one. `config(dir)` gives the text of its configuration. */
export async function weapon({ local, origins = '', config = () => '', introspect = true, orchestrate = true }) {
  const dir = mkdtempSync(join(tmpdir(), 'weapon-e2e-'));
  mkdirSync(join(dir, 'scripts'));
  writeFileSync(join(dir, 'scripts/say.sh'), 'echo "said $1"\n');
  const file = join(dir, 'weapon.toml');
  writeFileSync(file, `audit_log = '${join(dir, 'audit.jsonl')}'\n${config(dir)}\n[modes]\nintrospect = ${introspect}\norchestrate = ${orchestrate}\n`);
  let child;
  async function start(bind) {
    const now = await serving(['--config', file, '--root', dir], { cwd: dir,
      env: { ...process.env, WEAPON_BIND: bind, WEAPON_LOCAL_TOKEN: local, RUST_LOG: 'warn', WEAPON_LIVE_ORIGINS: origins } });
    child = now.child;
    return now.url;
  }
  const url = await start('127.0.0.1:0');
  return {
    url,
    dir,
    /** The answer of `weapon mcp` under the same configuration to one request. */
    async mcp(request) {
      return JSON.parse(await run(PROGRAM, ['--config', file, '--root', dir, 'mcp'], { cwd: dir, input: `${JSON.stringify(request)}\n` })).result;
    },
    /** The server dies and comes back under the same address, as after a crash. */
    async restart() {
      const over = new Promise((done) => { child.on('exit', done); });
      child.kill('SIGKILL');
      await over;
      await start(new URL(url).host);
    },
    /** The folder goes after the server: until its end it may write there, and a folder that fills is not removed. */
    end() {
      const clean = () => rmSync(dir, { recursive: true, force: true });
      if (child.exitCode !== null || child.signalCode) return clean();
      child.once('exit', clean);
      return child.kill();
    },
  };
}
