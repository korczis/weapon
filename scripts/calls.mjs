// The landing shows how to run each capability without any script in the page, so the sampler of the
// pages (site/static/assets/shared.js) writes the calls into the data the templates read.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = join(import.meta.dirname, '..');
globalThis.window = globalThis;
await import('../site/static/assets/shared.js');

for (const lang of ['en', 'cs']) {
  const file = join(ROOT, `site/data/${lang}.json`);
  const data = JSON.parse(readFileSync(file, 'utf8'));
  for (const one of data.items) one.calls = globalThis.weaponShared.invocation(one.id, [], data.server);
  writeFileSync(file, JSON.stringify(data, null, 2));
}
