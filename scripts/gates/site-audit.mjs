// Runs the vendored site audit in a real browser, on the built site or on production, against a
// shrinking baseline.
//
// The owner's site audit (scripts/vendor/site-audit) in a real browser, judged against a baseline
// that only shrinks (rule fleet.public-surfaces-stay-modern).
//
//   node scripts/gates/site-audit.mjs          site/public, served as GitHub Pages serves it
//   node scripts/gates/site-audit.mjs <url>    a served site: production, after a deploy
//
// Every page is read for titles, structure, links and errors; the layout, the tap targets and axe
// are judged on a page of every type. Exit 0 passed, 1 refused, 2 the audit could not run.

import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join } from 'node:path';
import { chromium } from 'playwright-core';
import { verdict } from './baseline.mjs';
import { SITE } from './address.mjs';

const ROOT = join(import.meta.dirname, '../..');
const PATH = new URL(SITE).pathname;
const BASELINE = 'scripts/gates/site-audit-baseline.json';
const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const SAMPLES = ['--type-sample', '40', '--layout-sample', '21', '--budget', '600'];
const TYPES = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript',
  '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2',
  '.txt': 'text/plain; charset=utf-8', '.xml': 'application/xml' };

/** The built site as Pages serves it: a slash added to a folder, 404.html for the rest. */
export function serve(folder) {
  const server = createServer((ask, answer) => {
    const { pathname, search } = new URL(ask.url, SITE);
    let file = join(folder, decodeURIComponent(pathname.slice(PATH.length)));
    if (existsSync(file) && statSync(file).isDirectory()) {
      if (!pathname.endsWith('/')) return answer.writeHead(301, { location: `${pathname}/${search}` }).end();
      file = join(file, 'index.html');
    }
    const found = pathname.startsWith(PATH) && existsSync(file);
    if (!found) file = join(folder, '404.html');
    return answer.writeHead(found ? 200 : 404, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
  });
  return new Promise((done) => { server.listen(0, '127.0.0.1', () => done(server)); });
}

/** What failed, a finding for each line of evidence; also a run that was cut short. */
export function findings({ checks, summary }) {
  const failed = checks.filter((c) => c.status === 'FAIL' || c.status === 'ERROR');
  const each = (c) => (c.evidence?.length ? c.evidence : [c.summary]).map((finding) => ({ check: c.id, finding }));
  const cut = summary.incomplete ? [{ check: 'audit.whole', finding: 'the audit ran out of time' }] : [];
  return [...failed.flatMap(each), ...cut];
}

/** The vendored program is the recorded one. */
export function vendored(folder) {
  const sum = createHash('sha256').update(readFileSync(join(folder, 'site-audit.cjs'))).digest('hex');
  return readFileSync(join(folder, 'VERSION'), 'utf8').trimEnd().endsWith(`\nsha256: ${sum}`);
}

/** The flag that names the installed Chrome, where Playwright has no browser for this system. */
export async function browser(launch = () => chromium.launch()) {
  try {
    await (await launch()).close();
    return [];
  } catch {
    return ['--chromium', CHROME];
  }
}

export async function main([url], { root = ROOT, audit = join(root, 'scripts/vendor/site-audit') } = {}) {
  const say = (why) => { console.error(`site-audit: ${why}`); return 2; };
  if (!vendored(audit)) return say('scripts/vendor/site-audit/site-audit.cjs is not the file VERSION records');
  const folder = join(root, 'site/public');
  if (!url && !existsSync(join(folder, 'index.html'))) return say('site/public is not built: just site');
  const out = join(root, 'target/site-audit');
  mkdirSync(join(root, 'target'), { recursive: true });
  rmSync(`${out}.json`, { force: true });
  const server = url ? null : await serve(folder);
  const base = url ?? `http://127.0.0.1:${server.address().port}${PATH}`;
  const chrome = await browser();
  const args = [join(audit, 'site-audit.cjs'), base, '--site-url', SITE, '--axe', '--out', out, ...SAMPLES,
    ...chrome, '--node-modules', join(ROOT, 'node_modules')];
  const code = await new Promise((done) => { spawn(process.execPath, args, { stdio: 'inherit' }).on('close', done); });
  server?.close();
  if (!existsSync(`${out}.json`)) return say(`the audit did not finish, exit ${code}`);
  const report = JSON.parse(readFileSync(`${out}.json`, 'utf8'));
  // Production is judged after the change: whether the baseline grew was judged before the deploy.
  return verdict('site-audit', root, BASELINE, findings(report), { grown: !url });
}

if (process.argv[1]?.endsWith('/site-audit.mjs')) process.exitCode = await main(process.argv.slice(2));
