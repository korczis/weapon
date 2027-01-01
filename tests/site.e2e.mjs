// The browser suite on the build in site/public, served under its production address by the
// browser itself, so the tested bytes are the deployed ones. Refuses any request to another
// host and any line of a script in SCRIPTS that no test ran. The editor and the console also
// talk to a real `weapon serve` (target/debug).

import { existsSync, mkdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join } from 'node:path';
import { chromium } from 'playwright-core';
import { launch, suite } from './site-suite.mjs';
import { weapon } from './weapon-server.mjs';
import { SITE as BASE } from '../scripts/gates/address.mjs';

const PUBLIC = join(import.meta.dirname, '../site/public');
const LOCAL = 'e2elocal';
const SCRIPTS = ['parts.js', 'shared.js', 'app.js', 'graph.js', 'labs.js', 'live.js', 'editor.js', 'console.js', 'desk.js', 'console-lab.js', 'webmcp.js'];
const SHOTS = process.env.SHOTS || '';
const TYPES = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript',
  '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png' };

// A real `weapon serve` that allows the site. The console starts its own, with scanners.
const server = await weapon({ local: LOCAL, origins: new URL(BASE).origin });

async function prepare(context, errors) {
  await context.route('**/*', (route) => {
    const url = route.request().url();
    if (url.startsWith('http://127.0.0.1:')) return route.continue(); // a `weapon serve` of the tests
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
  const all = coverage.filter((c) => new URL(c.url).pathname.endsWith(`/${name}`));
  // Playwright keeps no text of a script when the browser does not hand it over. Such a load is left
  // out with its counts, so a line can only look less covered, never more.
  const loads = all.filter((c) => c.source);
  const without = `${all.length - loads.length} of ${all.length} loads of ${name} came without its text`;
  if (!loads.length) throw new Error(without);
  if (loads.length < all.length) console.log(`  note  ${without} and are not counted`);
  const [source, ...others] = new Set(loads.map((c) => c.source));
  // The editor is served by the site and by the program; counts of two texts cannot be joined.
  if (others.length) throw new Error(`${name} is served in ${others.length + 1} versions: build the site and weapon again`);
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
  await suite(browser, { base: BASE, prepare, coverage, shots: SHOTS, only, live: server.url, local: LOCAL, console: true });
  const lines = only.length ? [] : SCRIPTS.flatMap((name) => missed(coverage, name));
  if (lines.length) throw new Error(`${lines.length} line(s) no test ran:\n  ${lines.join('\n  ')}`);
  console.log(only.length ? 'site e2e: the chosen parts pass' : 'site e2e: OK, both languages, every line of ' + SCRIPTS.join(', ') + ' ran');
} catch (e) {
  console.error(`site e2e: ${e.message}`);
  process.exitCode = 1;
} finally {
  await browser.close();
  server.end();
}
