// Refuses a capability that no test, gate, hook or workflow runs, unless a list that only shrinks
// says why.
//
// What holds each capability of this repository (rule project.a-capability-shows-what-holds-it). The
// site's own program reads it from the files that name it: crates/weapon-site/src/uses.rs.
//
// Refused: a capability that no test, gate, hook or workflow runs, by itself or through another one,
// unless the baseline, which only shrinks, says why. The page of the capability shows that reason.
//
//   node scripts/gates/uses.mjs

import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { verdict } from './baseline.mjs';

const ROOT = join(import.meta.dirname, '../..');
const BASELINE = 'scripts/gates/uses-baseline.json';

/** What a program of this repository answers. */
function asked(root, ...args) {
  const said = spawnSync('cargo', ['run', '--quiet', '--locked', '-p', ...args], { cwd: root, encoding: 'utf8' });
  if (said.status !== 0) throw new Error(`${args.join(' ')} did not answer:\n${said.stderr}`);
  return said.stdout;
}

/** The capabilities that only a hand runs. */
export function alone(root, site = join(root, 'site')) {
  const dir = mkdtempSync(join(tmpdir(), 'weapon-uses-'));
  try {
    const found = join(dir, 'capabilities.json');
    writeFileSync(found, asked(root, 'weapon', '--', '--config', 'site/weapon.site.toml', '--root', '.', 'discover'));
    return JSON.parse(asked(root, 'weapon-site', '--', 'uses', found, site));
  } finally {
    rmSync(dir, { recursive: true });
  }
}

export function main(root = ROOT, found = alone(root)) {
  return verdict('uses', root, BASELINE, found);
}

if (process.argv[1] === import.meta.filename) process.exitCode = main();
