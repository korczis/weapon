// Every model in lean/Weapon shares cases with the code. lean/Check.lean writes tests/proof-cases.json:
// the answers of the models, and under `unasked` each definition that no question reaches.
//
// Refused: a definition that is unasked and not agreed in proofs-baseline.json, which only shrinks; a
// question whose cases no Rust test takes. That a test compares the answers is not seen here: the
// reviewer reads it. Whether the file is what the models answer is asked by scripts/lean.sh.
//
//   node scripts/gates/proofs.mjs

import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { verdict } from './baseline.mjs';

const BASELINE = 'scripts/gates/proofs-baseline.json';
const CASES = 'tests/proof-cases.json';

/** The Rust sources that read the cases. */
const readers = (root) => readdirSync(join(root, 'crates'), { recursive: true, encoding: 'utf8' })
  .filter((f) => f.endsWith('.rs'))
  .map((f) => readFileSync(join(root, 'crates', f), 'utf8'))
  .filter((text) => text.includes(CASES));

export function main(root = resolve(import.meta.dirname, '../..')) {
  const { about, unasked, ...questions } = JSON.parse(readFileSync(join(root, CASES), 'utf8'));
  const code = readers(root);
  const taken = (name) => code.some((text) => text.includes(`asked("${name}"`) || text.includes(`all["${name}"]`));
  const findings = [
    ...unasked.map((check) => ({ check, finding: 'no question of lean/Check.lean reaches it' })),
    ...Object.keys(questions).filter((name) => !taken(name)).map((check) => ({ check, finding: `no Rust test takes its cases from ${CASES}` })),
  ];
  console.log(`proofs: ${Object.keys(questions).length} questions, ${Object.values(questions).flat().length} cases; ${about}`);
  return verdict('proofs', root, BASELINE, findings);
}

if (process.argv[1]?.endsWith('/proofs.mjs')) process.exitCode = main();
