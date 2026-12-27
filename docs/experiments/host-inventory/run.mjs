#!/usr/bin/env node
// Recall of weapon's discovery on a host with a known answer. See README.md.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative, resolve } from 'node:path';
import { build, ENTRY_POINTS, RECIPE_FOLDERS } from './tree.mjs';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary>');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const PUBLISHED = 'present=24 weapon=13 false=0 depth6=14 second=10 both=6 union=17 estimate=21.0 error=3.3';

const temp = realpathSync(mkdtempSync(join(tmpdir(), 'host-inventory-')));
try {
  const root = join(temp, 'lab');
  build(root);
  const discover = (settings) => {
    const config = join(temp, 'weapon.toml');
    writeFileSync(config, `root = ${JSON.stringify(root)}\nplugins_dir = ${JSON.stringify(join(temp, 'none'))}\n${settings}`);
    const output = execFileSync(weapon, ['--config', config, 'discover'], { cwd: temp, encoding: 'utf8' });
    return new Set(JSON.parse(output).map((c) => `${relative(root, c.source)}#${c.name}`));
  };
  const first = discover('');
  const deeper = discover('max_depth = 6\n');
  const second = new Set(RECIPE_FOLDERS.flatMap((folder) => {
    const names = execFileSync('just', ['--justfile', join(root, folder, 'justfile'), '--summary'], { encoding: 'utf8' });
    return names.trim().split(/\s+/).map((name) => `${join(folder, 'justfile')}#${name}`);
  }));

  const truth = new Set(Object.values(ENTRY_POINTS).flat());
  const hits = (names, list) => names.filter((name) => list.has(name)).length;
  console.log('group | present | weapon | second list');
  for (const [group, names] of Object.entries(ENTRY_POINTS)) {
    console.log(`${group} | ${names.length} | ${hits(names, first)} | ${hits(names, second)}`);
  }
  console.log(`missed by weapon: ${[...truth].filter((name) => !first.has(name)).join(', ')}`);

  // Chapman's estimate and its standard error.
  const [a, b, m] = [first.size, second.size, hits([...second], first)];
  const estimate = ((a + 1) * (b + 1)) / (m + 1) - 1;
  const error = Math.sqrt(((a + 1) * (b + 1) * (a - m) * (b - m)) / ((m + 1) ** 2 * (m + 2)));
  const result = `present=${truth.size} weapon=${hits([...truth], first)} false=${a - hits([...first], truth)} `
    + `depth6=${hits([...truth], deeper)} second=${b} both=${m} union=${new Set([...first, ...second]).size} `
    + `estimate=${estimate.toFixed(1)} error=${error.toFixed(1)}`;
  console.log(result);
  console.log(result === PUBLISHED ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = result === PUBLISHED ? 0 : 1;
} finally {
  rmSync(temp, { recursive: true, force: true });
}
