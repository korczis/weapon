// The browser suite on the build in site/public, served under its production address by the
// browser itself, so the tested bytes are the deployed ones. Refuses any request to another
// host and any line of app.js, graph.js, labs.js or editor.js that no test ran. The editor also
// talks to a real `weapon serve` (target/debug).

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { chromium } from 'playwright-core';
import { launch, suite } from './site-suite.mjs';

const BASE = 'https://korczis.github.io/weapon/';
const PUBLIC = join(import.meta.dirname, '../site/public');
const LOCAL = 'e2elocal';
const SHOTS = process.env.SHOTS || '';
const TYPES = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript',
  '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png' };

/** A real `weapon serve` over a small workspace, on a port of its own, that allows the site. */
async function serve() {
  const root = mkdtempSync(join(tmpdir(), 'weapon-e2e-'));
  mkdirSync(join(root, 'scripts'));
  writeFileSync(join(root, 'scripts/say.sh'), 'echo "said $1"\n');
  const target = process.env.CARGO_TARGET_DIR || join(import.meta.dirname, '../target');
  const child = spawn(join(target, 'debug/weapon'), ['--root', root, 'serve'], { cwd: root,
    env: { ...process.env, WEAPON_BIND: '127.0.0.1:0', WEAPON_LOCAL_TOKEN: LOCAL, WEAPON_LIVE_ORIGINS: new URL(BASE).origin }, stdio: ['ignore', 'pipe', 'inherit'] });
  const url = await new Promise((done, fail) => {
    child.on('error', fail);
    child.on('exit', () => fail(new Error('weapon serve ended')));
    child.stdout.on('data', (text) => { const at = /http:\/\/[\d.:]+/.exec(text); if (at) done(`${at[0]}/`); });
  });
  return { url, end: () => { child.kill(); rmSync(root, { recursive: true, force: true }); } };
}

const server = await serve();

async function prepare(context, errors) {
  await context.route('**/*', (route) => {
    const url = route.request().url();
    if (url.startsWith(server.url)) return route.continue();
    if (!url.startsWith(BASE)) {
      errors.push(`request to another host: ${url}`);
      return route.abort();
    }
    let file = join(PUBLIC, decodeURIComponent(url.slice(BASE.length).split(/[?#]/)[0]));
    if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
    const found = existsSync(file);
    if (!found) file = join(PUBLIC, '404.html');
    return route.fulfill({ status: found ? 200 : 404, contentType: TYPES[extname(file)], body: readFileSync(file) });
  });
}

/** The lines of a script that ran in no load: a byte counts when any load ran it. */
function missed(coverage, name) {
  const loads = coverage.filter((c) => new URL(c.url).pathname.endsWith(`/${name}`));
  const { source } = loads[0];
  // The editor is served by the site and by the program; counts of two texts cannot be joined.
  if (loads.some((c) => c.source !== source)) throw new Error(`${name} is served in two versions: build the site and weapon again`);
  const ran = new Uint8Array(source.length);
  for (const load of loads) {
    const now = new Uint8Array(source.length);
    const ranges = load.functions.flatMap((f) => f.ranges);
    ranges.sort((a, b) => (b.endOffset - b.startOffset) - (a.endOffset - a.startOffset));
    for (const r of ranges) now.fill(r.count > 0 ? 1 : 0, r.startOffset, r.endOffset);
    now.forEach((n, i) => { ran[i] |= n; });
  }
  let at = 0;
  return source.split('\n').flatMap((line, i) => {
    const from = at;
    at += line.length + 1;
    const lost = [...line].some((c, j) => !ran[from + j] && /[^\s{}();,]/.test(c));
    return lost ? [`${name}:${i + 1}: ${line.trim()}`] : [];
  });
}

if (SHOTS) mkdirSync(SHOTS, { recursive: true });
const browser = await launch(chromium);
// `node tests/site.e2e.mjs "cs labs"` runs one part while writing; only the whole judges coverage.
const only = process.argv.slice(2);
const coverage = [];
try {
  await suite(browser, { base: BASE, prepare, coverage, shots: SHOTS, only, live: server.url, local: LOCAL });
  const lines = only.length ? [] : ['app.js', 'graph.js', 'labs.js', 'editor.js'].flatMap((name) => missed(coverage, name));
  if (lines.length) throw new Error(`${lines.length} line(s) no test ran:\n  ${lines.join('\n  ')}`);
  console.log(only.length ? 'site e2e: the chosen parts pass' : 'site e2e: OK, both languages, every line of app.js, graph.js, labs.js and editor.js ran');
} catch (e) {
  console.error(`site e2e: ${e.message}`);
  process.exitCode = 1;
} finally {
  await browser.close();
  server.end();
}
