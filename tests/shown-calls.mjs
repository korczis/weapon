// The calls that the landing and the calls lab show are run as they stand, against a weapon started the
// way a reader starts it: in the folder, without a configuration and without a token of one's own. The
// folder holds a script under the name of each script of this repository, which only prints its
// arguments, so nothing of the repository runs.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { serving, PROGRAM, run } from './weapon-server.mjs';

const PRINTS = { sh: 'printf "%s\\n" "$@"\n', mjs: "console.log(process.argv.slice(2).join('\\n'));\n" };
/** What a shell, a clap option and JSON each take for their own. */
const ARGS = ['--release', "it's", '$HOME', '"x"', '-v'];

export async function shownCalls(browser, l, env, open) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang }, env);
  const { page } = view;
  await view.visit(l.prefix);
  const shown = await page.$$eval('#registry [data-entry]', (all) => all.map((entry) => ({
    id: entry.dataset.entry, file: entry.dataset.file, calls: Object.fromEntries([...entry.querySelectorAll('[data-call]')].map((one) => [one.dataset.call, one.textContent])) })));
  const mine = shown.filter(({ file }) => /^scripts\/.+\.(sh|mjs)$/.test(file)).map((one) => ({ ...one, says: [''] }));
  assert.ok(mine.length > 10, `only ${mine.length} scripts on the landing`);

  await view.visit(`${l.prefix}topics/capability-contract/`);
  const [{ id }] = mine;
  await page.locator('#lab-id').selectOption(id);
  await page.locator('#lab-args').fill(ARGS.join('  '));
  const lab = async (surface) => page.locator(`#lab [data-call=${surface}]`).textContent();
  await page.waitForFunction((last) => document.querySelector('#lab [data-call=mcp]').textContent.includes(last), '"-v"');
  mine.push({ id, says: ARGS, calls: { cli: await lab('cli'), mcp: await lab('mcp'), http: await lab('http') } });
  // The page names the usual address; the server of this test has a free port.
  const usual = `${await page.locator('script[data-server]').getAttribute('data-server')}/`;
  // Every example of the reference of the API, with the recipe that its names are taken from.
  await view.visit(`${l.prefix}api/`);
  const examples = await page.$$eval('[data-op]', (all) => all.map((row) => ({ path: row.dataset.op,
    http: row.querySelector('[data-example=http] pre')?.textContent, mcp: row.querySelector('[data-example=mcp] pre')?.textContent })));
  await view.close(`${l.lang} shown calls`);

  const dir = mkdtempSync(join(tmpdir(), 'weapon-shown-'));
  let server;
  try {
    for (const { file } of mine.filter((one) => one.file)) {
      mkdirSync(join(dir, dirname(file)), { recursive: true });
      writeFileSync(join(dir, file), PRINTS[file.split('.').pop()]);
    }
    writeFileSync(join(dir, 'justfile'), 'test:\n    @echo tested\n');
    const { WEAPON_LOCAL_TOKEN, WEAPON_CONFIG, ...rest } = process.env;
    const options = { cwd: dir, env: { ...rest, PATH: `${dirname(PROGRAM)}${delimiter}${rest.PATH}`, WEAPON_ROOT: '.', RUST_LOG: 'warn' } };
    server = await serving([], { ...options, env: { ...options.env, WEAPON_BIND: '127.0.0.1:0' } });
    const said = (text) => JSON.parse(text).stdout?.trimEnd().split('\n');
    for (const { id, says, calls } of mine) {
      assert.deepEqual(Object.keys(calls), ['cli', 'mcp', 'http'], id);
      const cli = await run('bash', ['-c', calls.cli], options);
      assert.deepEqual(said(cli), says, `${calls.cli}\n${cli}`);
      const mcp = JSON.parse(await run('weapon', ['mcp'], { ...options, input: `${calls.mcp}\n` }));
      assert.deepEqual(said(mcp.result.content[0].text), says, calls.mcp);
      assert.ok(usual.startsWith('http') && calls.http.includes(usual), calls.http);
      const http = await run('bash', ['-c', calls.http.replace(usual, server.url)], options);
      assert.deepEqual(said(http), says, `${calls.http}\n${http}`);
    }
    // Each is understood: the server knows the caller, the route and every field. What it then refuses
    // is a server or a mode that this folder does not have.
    const foreign = /unknown field|missing field|invalid type|not an object|unknown operation/;
    const ran = [];
    const refused = new Map();
    for (const { path, http, mcp } of examples.filter((one) => one.http)) {
      const command = http.replace(usual, server.url).replace(/^curl /, "curl -s -w '\\n%{http_code}' ");
      const [, body, code] = /^([^]*)\n(\d+)$/.exec((await run('bash', ['-c', command], options)).trim());
      assert.ok(!['401', '404', '405', '422'].includes(code) && !foreign.test(body), `${path}: ${code} ${body}`);
      if (mcp) {
        const { result, error } = JSON.parse(await run('weapon', ['mcp'], { ...options, input: `${mcp}\n` }));
        assert.ok(!error && !foreign.test(result.content[0].text), `${path}: ${JSON.stringify(error ?? result)}`);
      }
      if (code === '200') ran.push(path);
      else refused.set(path, `${code} ${body.slice(0, 300)}`);
    }
    assert.ok(examples.length > 20 && ran.length > 3, `only ${ran} of ${examples.length} answered`);
    // These need nothing but the folder, and just for its recipe.
    for (const path of ['/invoke', '/rhai', '/capabilities/{id}']) assert.ok(ran.includes(path), `${path}: ${refused.get(path) ?? 'has no example'}`);
  } finally {
    server?.child.kill();
    rmSync(dir, { recursive: true, force: true });
  }
}
