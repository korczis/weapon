// What the calculated examples of the papers share: compare each number with both languages of the
// paper, and keep the list of numbers that scripts/gates/numbers.mjs lets the paper state.
// Usage: node docs/experiments/calculated.shared.mjs [--write]     calculates every example again
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export function example(meta, paper) {
  const here = path.dirname(fileURLToPath(meta));
  // A paper is a use case unless its family is named: `services/due-diligence`.
  const file = `site/i18n/${paper.includes('/') ? paper : `use-cases/${paper}`}.toml`;
  const text = fs.readFileSync(path.join(here, '../../..', file), 'utf8').replaceAll('\u00a0', ' ');
  const numbers = new Set();
  let failed = 0;
  const same = (label, ok, observed) => {
    failed += ok ? 0 : 1;
    console.log(`${ok ? 'same  ' : 'DIFFER'} ${label.padEnd(44)} ${observed}`);
  };
  /** Both languages print it; the numbers in it are held by this calculation from now on. */
  const both = (label, en, cs) => {
    same(label, text.includes(en) && text.includes(cs), en);
    for (const [n] of en.matchAll(/\d+(?:,\d{3})*(?:\.\d+)?/g)) numbers.add(n.replaceAll(',', ''));
  };
  const finish = () => {
    const list = path.join(here, 'numbers.json');
    const held = `${JSON.stringify({ text: file, numbers: [...numbers].sort((a, b) => a - b) }, null, 2)}\n`;
    if (process.argv.includes('--write')) fs.writeFileSync(list, held);
    same('numbers.json is what was calculated', fs.readFileSync(list, 'utf8') === held, `${numbers.size} numbers`);
    console.log(failed ? `${failed} result(s) differ from the paper` : 'equal to the paper');
    process.exitCode = failed ? 1 : 0;
  };
  return { same, both, finish, text };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = path.dirname(process.argv[1]);
  for (const name of fs.readdirSync(root).filter((n) => fs.existsSync(path.join(root, n, 'numbers.json')))) {
    const { status } = spawnSync(process.execPath, [path.join(root, name, 'run.mjs'), ...process.argv.slice(2)], { stdio: 'inherit' });
    if (status !== 0) process.exitCode = 1;
  }
}
