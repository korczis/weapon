// What `just` and weapon each name when a justfile takes in another file, measured with both programs on a
// small tree, and whether the definition hash of the listed recipe notices a change of the imported file.
// Usage: node docs/experiments/imported-recipes/run.mjs <weapon binary>
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary>');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));

const root = realpathSync(mkdtempSync(join(tmpdir(), 'imported-recipes-')));
try {
  writeFileSync(join(root, 'justfile'), "import 'more.just'\n\nown:\n\techo own\n");
  const more = (text) => writeFileSync(join(root, 'more.just'), `taken:\n\techo ${text}\n`);
  more('one');
  const just = execFileSync('just', ['--justfile', join(root, 'justfile'), '--summary'], { encoding: 'utf8' });
  const manifest = () => JSON.parse(execFileSync(weapon, ['--root', root, 'manifest'], { cwd: root, encoding: 'utf8' }));
  const before = manifest();
  more('two');
  const after = manifest();
  const hash = ({ capabilities }) => capabilities[0].sha256;
  const result = {
    just: just.trim().split(/\s+/).sort(),
    weapon: before.capabilities.map((c) => c.id),
    notices: hash(before) !== hash(after),
  };
  console.log(`${execFileSync('just', ['--version'], { encoding: 'utf8' }).trim()}: ${JSON.stringify(result)}`);
  const same = isDeepStrictEqual(result, PUBLISHED);
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(root, { recursive: true, force: true });
}
