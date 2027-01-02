// Whether the OpenAPI document of `weapon serve` says what the running server does: every operation of the
// document is asked rightly and wrongly, and each status is looked up among the answers the document lists.
// Usage: node docs/experiments/topic-http-openapi/run.mjs <weapon binary> [--write]
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary> [--write]');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const published = new URL('published.json', import.meta.url);
const TOKEN = 'a local token for this experiment';
const METHODS = ['get', 'put', 'post', 'delete', 'patch'];

const dir = realpathSync(mkdtempSync(join(tmpdir(), 'http-openapi-')));
const port = await new Promise((done) => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const { port: free } = server.address();
    server.close(() => done(free));
  });
});
mkdirSync(join(dir, 'nothing'));
writeFileSync(join(dir, 'justfile'), 'test:\n\t@true\n');
writeFileSync(join(dir, 'weapon.toml'), [
  `root = "${dir}"`, `bind = "127.0.0.1:${port}"`, `audit_log = "${join(dir, 'audit.jsonl')}"`, `local_token = "${TOKEN}"`,
].join('\n'));
// It finds no program to start, so no question leaves this machine.
const env = { ...Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_'))), PATH: join(dir, 'nothing') };
const server = spawn(weapon, ['--config', join(dir, 'weapon.toml'), 'serve'], { cwd: dir, env, stdio: 'ignore' });

/** One request: its status, and whether its answer says why in the field `error`. */
const ask = ({ method, path, headers = {}, body }) => new Promise((done, failed) => {
  const asked = request({ host: '127.0.0.1', port, method: method.toUpperCase(), path, agent: false, headers: {
    authorization: `Bearer ${TOKEN}`, ...(body === undefined ? {} : { 'content-type': 'application/json' }), ...headers,
  } });
  asked.on('upgrade', (answer, socket) => { socket.destroy(); done({ status: answer.statusCode, why: false }); });
  asked.on('response', (answer) => {
    let text = '';
    answer.setEncoding('utf8').on('data', (more) => { text += more; }).on('end', () => {
      let why = false;
      try { why = typeof JSON.parse(text).error === 'string'; } catch { /* A page or a bare word. */ }
      done({ status: answer.statusCode, why });
    });
  });
  asked.on('error', failed).end(body);
});

/** The plainest value a schema takes. */
const value = (schema) => {
  if ('example' in schema) return schema.example;
  if (schema.enum) return schema.enum[0];
  const types = { string: 'x', integer: schema.minimum ?? 1, number: 1, boolean: false, array: [] };
  return types[schema.type] ?? Object.fromEntries((schema.required ?? []).map((key) => [key, value(schema.properties[key])]));
};
/** A value of another type than the schema names, or nothing where it names none. */
const other = ({ type }) => (type === undefined ? undefined : type === 'object' || type === 'array' ? 7 : {});

try {
  for (let tries = 0; ; tries++) {
    try { await ask({ method: 'get', path: '/healthz' }); break; } catch (e) { if (tries > 400) throw e; await wait(50); }
  }
  const document = await fetch(`http://127.0.0.1:${port}/openapi.json`).then((answer) => answer.json());
  const beside = (await fetch(`http://127.0.0.1:${port}/`).then((answer) => answer.json())).endpoints;
  const operations = Object.entries(document.paths).flatMap(([path, row]) => Object.entries(row).map(([method, words]) => ({ path, method, words })));

  const tally = {};
  /** Ask one thing and note it under its kind. */
  const note = async (kind, { path, method, words }, how) => {
    const { status, why } = await ask({ method, path: path.replace('{id}', 'nobody'), ...how });
    const at = tally[kind] ??= { asked: 0, listed: 0, reasons: 0, statuses: [] };
    at.asked++;
    at.listed += words.responses[status] ? 1 : 0;
    at.reasons += why ? 1 : 0;
    if (!at.statuses.includes(status)) at.statuses = [...at.statuses, status].sort();
    return status;
  };

  for (const one of operations) {
    const content = one.words.requestBody?.content['application/json'];
    const schema = content?.schema;
    const right = content && (content.example ?? value(schema));
    const body = right && JSON.stringify(right);
    const live = one.path === '/live';
    const upgrade = { Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'dGhlIHNhbXBsZSBub25jZQ==' };
    await note('as the document says', one, { body, headers: live ? upgrade : {} });
    if (one.method === 'post') await note('without the token', one, { body, headers: { authorization: '' } });
    await note('from a page of another origin', one, { body, headers: { ...(live ? upgrade : {}), origin: 'https://foreign.example' } });
    await note('with an unknown name in the address', { ...one, path: `${one.path}?nonsense=1` }, { body, headers: live ? upgrade : {} });
    const wrong = METHODS.find((method) => !document.paths[one.path][method]);
    await note('with another method', { ...one, method: wrong }, {});
    if (!schema) continue;
    await note('with a body that is no JSON', one, { body: 'no json' });
    await note('with a body of another type', one, { body, headers: { 'content-type': 'text/plain' } });
    await note('with an unknown name in the body', one, { body: JSON.stringify({ ...right, nonsense: 1 }) });
    for (const key of schema.required ?? []) {
      const { [key]: left, ...rest } = right;
      await note('without a required name', one, { body: JSON.stringify(rest) });
    }
    for (const [key, says] of Object.entries(schema.properties ?? {})) {
      const bad = other(says);
      if (bad !== undefined) await note('with a value of another type', one, { body: JSON.stringify({ ...right, [key]: bad }) });
    }
  }
  const answers = operations.map(({ words }) => words.responses[200]).filter(Boolean);
  const result = {
    operations: operations.length,
    asked: Object.values(tally).reduce((sum, { asked }) => sum + asked, 0),
    requests: tally,
    answers: { told: answers.length, with_a_schema: answers.filter((a) => a.content?.['application/json']?.schema).length },
    beside: beside.filter((path) => !document.paths[path]),
  };
  console.log(JSON.stringify(result, null, 2));
  if (process.argv[3] === '--write') writeFileSync(published, `${JSON.stringify(result, null, 2)}\n`);
  const same = isDeepStrictEqual(result, JSON.parse(readFileSync(published, 'utf8')));
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  server.kill();
  await new Promise((done) => { server.exitCode === null && server.signalCode === null ? server.once('exit', done) : done(); });
  rmSync(dir, { recursive: true, force: true });
}
