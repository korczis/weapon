// Refuses a model in Lean that shares no cases with the Rust code, and cases that no Rust test
// takes.
//
// Every model in lean/Weapon shares cases with the code. lean/Check.lean writes tests/proof-cases.json:
// the answers of the models, and under `unasked` each definition that no question reaches.
//
// Refused: a definition that is unasked and not agreed in proofs-baseline.json, which only shrinks; a
// question whose cases no Rust test takes. That a test compares the answers is not seen here: the
// reviewer reads it. Whether the file is what the models answer is asked by scripts/lean.sh.
//
//   node scripts/gates/proofs.mjs

import { resolve } from 'node:path';
import { verdict } from './baseline.mjs';
import { sources } from './sources.mjs';

const BASELINE = 'scripts/gates/proofs-baseline.json';
const CASES = 'tests/proof-cases.json';

export function main(root = resolve(import.meta.dirname, '../..')) {
  const { files, text, code } = sources(root);
  const { about, unasked, ...questions } = JSON.parse(text(CASES));
  // The Rust sources that read the cases: a file that only speaks of them asks nothing.
  const readers = files().filter((f) => f.startsWith('crates/') && f.endsWith('.rs')).map(code).filter((t) => t.includes(CASES));
  const taken = (name) => readers.some((t) => t.includes(`asked("${name}"`) || t.includes(`all["${name}"]`));
  const findings = [
    ...unasked.map((check) => ({ check, finding: 'no question of lean/Check.lean reaches it' })),
    ...Object.keys(questions).filter((name) => !taken(name)).map((check) => ({ check, finding: `no Rust test takes its cases from ${CASES}` })),
  ];
  console.log(`proofs: ${Object.keys(questions).length} questions, ${Object.values(questions).flat().length} cases; ${about}`);
  return verdict('proofs', root, BASELINE, findings);
}

if (process.argv[1]?.endsWith('/proofs.mjs')) process.exitCode = main();
