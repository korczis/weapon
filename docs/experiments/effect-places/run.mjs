// Where the Rust code of weapon starts a process, opens a connection or leaves the checked part of the language,
// read from the source, and which crate takes which other one. Nothing is built or run.
// Usage: node docs/experiments/effect-places/run.mjs [--write], in a checkout of the repository
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const published = new URL('published.json', import.meta.url);
const crates = readdirSync(join(root, 'crates')).sort();

/** The code that ships: without the tests at the end of a file, without comments and without texts. */
const shipped = (text) => text
  .split(/^#\[cfg\(test\)\]\n(?:pub(?:\(crate\))? )?mod /m)[0]
  .replace(/'(?:\\.|[^'\\])'/g, "''")
  .replace(/"(?:\\.|[^"\\])*"/gs, '""')
  .replace(/\/\/.*$/gm, '');

const EFFECTS = {
  process: /\bCommand::new\(/,
  connection: /\b(?:TcpStream::connect|TcpListener::bind|ureq::)/,
  unsafe: /\bunsafe\s*\{/,
};

const found = Object.fromEntries(Object.keys(EFFECTS).map((effect) => [effect, []]));
for (const crate of crates) {
  const src = join(root, 'crates', crate, 'src');
  for (const name of readdirSync(src, { recursive: true }).map(String).filter((n) => n.endsWith('.rs')).sort()) {
    const code = shipped(readFileSync(join(src, name), 'utf8'));
    for (const [effect, sign] of Object.entries(EFFECTS)) {
      if (sign.test(code)) found[effect].push(relative(root, join(src, name)).split(sep).join('/'));
    }
  }
}
const takes = Object.fromEntries(crates.map((crate) => {
  const toml = readFileSync(join(root, 'crates', crate, 'Cargo.toml'), 'utf8');
  const own = toml.split(/^\[/m).find((part) => part.startsWith('dependencies]')) ?? '';
  return [crate, [...own.matchAll(/^(weapon[a-z-]*)/gm)].map(([, name]) => name).sort()];
}));
const result = { ...found, takes };

console.log(JSON.stringify(result, null, 2));
if (process.argv[2] === '--write') writeFileSync(published, `${JSON.stringify(result, null, 2)}\n`);
const same = isDeepStrictEqual(result, JSON.parse(readFileSync(published, 'utf8')));
console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
process.exitCode = same ? 0 : 1;
