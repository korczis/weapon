// Writes how to run each capability from the shell, over MCP and over HTTP into the data of the
// landing, with the code the other pages use.
//
// The pages show how to run each capability and how to call each operation without any script in the
// page, so the sampler of the pages (site/static/assets/shared.js) writes the calls into the data the
// templates read.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = join(import.meta.dirname, '..');
globalThis.window = globalThis;
await import('../site/static/assets/shared.js');

/** One operation of the API as a program sends it and, where there is a tool, as an agent does. */
function example({ method, path, inputs, tool, example: body }, server) {
  const agent = (mcp) => tool && { mcp: JSON.stringify(mcp) };
  if (method === 'GET') {
    const given = inputs.filter((one) => one.example !== null);
    const at = given.filter((one) => one.place === 'path').reduce((text, one) => text.replace(`{${one.name}}`, one.example), path);
    const query = given.filter((one) => one.place === 'query').map((one) => `?${one.name}=${one.example}`);
    const { mcp } = globalThis.weaponShared.calls(path.slice(1), tool, {}, server);
    return { http: `curl '${server}${at}${query.join('')}'`, ...agent(mcp) };
  }
  const secret = inputs.some((one) => one.place === 'header') ? '  -H "x-weapon-token: $WEAPON_EXEC_TOKEN" \\\n' : '';
  const { http, mcp } = globalThis.weaponShared.calls(path.slice(1), tool, body ?? {}, server, secret);
  return { http, ...agent(mcp) };
}

for (const lang of ['en', 'cs']) {
  const file = join(ROOT, `site/data/${lang}.json`);
  const data = JSON.parse(readFileSync(file, 'utf8'));
  for (const one of data.items) {
    one.calls = globalThis.weaponShared.invocation(one.id, [], data.server);
    one.calls_blocks = { http: { lang: 'sh', code: one.calls.http }, mcp: { lang: 'json', code: one.calls.mcp } };
  }
  for (const op of data.api.ops.filter((one) => one.how === 'call')) {
    // Blocks of the component Code: a language and a text.
    const { http, mcp } = example(op, data.server);
    op.calls = { http: { lang: 'sh', code: http }, ...(mcp && { mcp: { lang: 'json', code: mcp } }) };
  }
  writeFileSync(file, JSON.stringify(data, null, 2));
}
