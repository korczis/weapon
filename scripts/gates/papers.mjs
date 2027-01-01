// Refuses an article that is no whole paper in both languages, or that leads to no document, test,
// theorem, benchmark, experiment or API operation and gives no reason.
//
// Every article at the bar of a paper (rule project.every-article-is-a-paper). The bar itself is code of
// the site: crates/weapon-site/src/paper.rs says what an article lacks, in both languages, and
// `weapon-site data` refuses a use case or a service below it. This gate asks for all four families.
//
// Refused: an article that is no paper, and one that leads to no document, test, theorem, benchmark,
// experiment or operation of the API without saying why, unless the baseline, which only shrinks,
// lists it with its issue.
//
//   node scripts/gates/papers.mjs

import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { verdict } from './baseline.mjs';

const ROOT = join(import.meta.dirname, '../..');
const BASELINE = 'scripts/gates/papers-baseline.json';

/** What the site's own program says every article lacks. */
export function lacking(root, site = join(root, 'site')) {
  const said = spawnSync('cargo', ['run', '--quiet', '--locked', '-p', 'weapon-site', '--', 'papers', site], { cwd: root, encoding: 'utf8' });
  if (said.status !== 0) throw new Error(`weapon-site papers did not answer:\n${said.stderr}`);
  return JSON.parse(said.stdout);
}

export function main(root = ROOT, found = lacking(root)) {
  return verdict('papers', root, BASELINE, found);
}

if (process.argv[1] === import.meta.filename) process.exitCode = main();
