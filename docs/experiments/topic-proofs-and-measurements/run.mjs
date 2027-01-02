// Which faults in the guard of reactions are noticed by what the theorems state, by the cases that the model in
// Lean answered, and by the unit tests. Each fault is planted alone in a copy of crates/weapon-core/src/guard.rs,
// which `rustc` builds with all three judges. The checkout is only read.
// Usage: node docs/experiments/topic-proofs-and-measurements/run.mjs [--write], in a checkout of the repository
import { execFile } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual, promisify } from 'node:util';

const WORKERS = 4;
const root = fileURLToPath(new URL('../../../', import.meta.url));
const published = new URL('published.json', import.meta.url);
const run = promisify(execFile);
const source = readFileSync(join(root, 'crates/weapon-core/src/guard.rs'), 'utf8');

const DEEP = 'if depth > self.max_depth {';
const KNOWN = 'if key.as_ref().is_some_and(|k| self.seen.contains(k)) {';
const KEPT = 'self.recent.retain(|t| now_ms < t.saturating_add(window));';
const FULL = 'if self.recent.len() >= self.limit {';
// What the fault does to the guard, its name, the original text and the faulty one.
const FAULTS = [
  ['lets too much through', 'the depth is not asked', DEEP, 'if false {'],
  ['lets too much through', 'one level deeper', DEEP, 'if depth > self.max_depth + 1 {'],
  ['lets too much through', 'the limit is not asked', FULL, 'if false {'],
  ['lets too much through', 'one firing more', FULL, 'if self.recent.len() > self.limit {'],
  ['lets too much through', 'the window is forgotten', KEPT, 'self.recent.clear();'],
  ['lets too much through', 'a firing is not written down', 'self.recent.push_back(now_ms);', ''],
  ['refuses too much', 'nothing runs at all', DEEP, 'if true {'],
  ['refuses too much', 'one level less', DEEP, 'if depth >= self.max_depth {'],
  ['refuses too much', 'one firing less', FULL, 'if self.recent.len() + 1 >= self.limit {'],
  ['refuses too much', 'the window lasts a moment longer', KEPT, 'self.recent.retain(|t| now_ms <= t.saturating_add(window));'],
  ['refuses too much', 'a refused firing counts as well', FULL, 'if self.recent.len() >= self.limit {\n            self.recent.push_back(now_ms);'],
  ['is outside the model', 'a key runs twice', KNOWN, 'if false {'],
  ['is outside the model', 'the newest key is forgotten', 'self.order.pop_front()', 'self.order.pop_back()'],
  ['is outside the model', 'no key is ever forgotten', 'if self.order.len() > KEYS {', 'if false {'],
  ['is outside the model', 'the refusal names another reason', 'return Verdict::TooDeep;', 'return Verdict::RateLimited;'],
  ['is outside the model', 'the time wraps at its end', 't.saturating_add(window)', 't.wrapping_add(window)'],
];

/** The cases of tests/proof-cases.json as constants of the judges. */
function constants() {
  const all = JSON.parse(readFileSync(join(root, 'tests/proof-cases.json'), 'utf8'));
  const list = (rows) => `&[${rows.join(', ')}]`;
  const pairs = (rows) => list(rows.map(([a, b]) => `(${a}, ${b})`));
  return [
    `const GUARD: &[(usize, u64, u64, &[bool])] = ${list(all.guard.map((c) => `(${c.in.limit}, ${c.in.window}, ${c.in.every}, ${list(c.out)})`))};`,
    `const DEPTH: &[(u32, u32, bool)] = ${list(all.depth.map((c) => `(${c.in.most}, ${c.in.depth}, ${c.out})`))};`,
    `const FIRINGS: &[(u32, usize, u64, &[(u32, u64)], &[u64], usize)] = ${list(all.firings.map((c) => `(${c.in.most}, ${c.in.limit}, ${c.in.window}, ${pairs(c.in.events)}, ${list(c.out.log)}, ${c.out.inside})`))};`,
    `const CHAIN: &[(u32, u64, u32)] = ${list(all.chain.map((c) => `(${c.in.most}, ${c.in.tries}, ${c.out})`))};`,
  ].join('\n');
}

const [code, tests] = source.split('#[cfg(test)]\nmod tests {\n');
// The copy has no libraries: how a verdict is written as JSON goes, and so do the tests that read the cases,
// whose place the judge `shared_cases` takes.
const plain = code.replace('PartialEq, Eq, serde::Serialize)]\n#[serde(rename_all = "snake_case")]', 'PartialEq, Eq)]').replace(/^\/\/!.*$/gm, '');
const units = tests.split(/\n(?=    (?:\/\/\/.*\n    )*#\[test\])/).filter((test) => !test.includes('serde_json')).join('\n');
const unitNames = [...units.matchAll(/fn (\w+)\(\)/g)].map(([, name]) => name);
if (plain.includes('serde') || unitNames.length === 0) throw new Error('guard.rs is not written as this script expects');
const judge = readFileSync(new URL('judge.rs', import.meta.url), 'utf8').replace(/^\/\/!.*$/gm, '').replace('use super::*;', `use super::*;\n${constants()}`);
const file = (text) => `#![allow(dead_code)]\n${text}\n#[cfg(test)]\nmod judge {\n${judge}\n}\n#[cfg(test)]\nmod tests {\n${units.trimEnd().replace(/\}$/, '')}\n}\n`;

const dir = mkdtempSync(join(tmpdir(), 'planted-'));
/** Which judges refuse this text of the guard. */
async function refused(name, text) {
  const [from, program] = [join(dir, `${name}.rs`), join(dir, name)];
  writeFileSync(from, file(text));
  await run('rustc', ['--edition', '2021', '--test', '-C', 'opt-level=1', '-C', 'debug-assertions=on', '-o', program, from], { cwd: dir, maxBuffer: 1 << 24 });
  const { stdout } = await run(program, [], { maxBuffer: 1 << 24 }).catch((ended) => ended);
  const failed = new Set([...stdout.matchAll(/^test (\S+) \.\.\. FAILED$/gm)].map(([, test]) => test));
  if (!/^test result:/m.test(stdout)) throw new Error(`${name}: the judges did not end`);
  return { statements: failed.has('judge::statements'), cases: failed.has('judge::shared_cases'), units: unitNames.some((test) => failed.has(`tests::${test}`)) };
}

try {
  const clean = await refused('clean', plain);
  if (Object.values(clean).some(Boolean)) throw new Error(`the guard as it is was refused: ${JSON.stringify(clean)}`);
  const rows = [];
  const todo = [...FAULTS.entries()];
  await Promise.all(Array.from({ length: WORKERS }, async () => {
    for (let next = todo.shift(); next; next = todo.shift()) {
      const [i, [kind, name, original, faulty]] = next;
      if (plain.split(original).length !== 2) throw new Error(`${name}: the text to change is not there once`);
      rows[i] = { kind, name, ...await refused(`fault${i}`, plain.replace(original, () => faulty)) };
    }
  }));
  const count = (test) => rows.filter(test).length;
  const kinds = Object.fromEntries([...new Set(rows.map((r) => r.kind))].map((kind) => {
    const of = (test) => count((r) => r.kind === kind && test(r));
    return [kind, { faults: of(() => true), statements: of((r) => r.statements), cases: of((r) => r.cases), units: of((r) => r.units), none: of((r) => !r.statements && !r.cases && !r.units) }];
  }));
  const result = {
    faults: rows.length, unit_tests: unitNames.length,
    statements: count((r) => r.statements), cases: count((r) => r.cases), units: count((r) => r.units),
    none: count((r) => !r.statements && !r.cases && !r.units), kinds,
    each: Object.fromEntries(rows.map(({ name, statements, cases, units: unit }) => [name, { statements, cases, units: unit }])),
  };
  console.log(JSON.stringify(result, null, 2));
  if (process.argv.includes('--write')) writeFileSync(published, `${JSON.stringify(result, null, 2)}\n`);
  const same = isDeepStrictEqual(result, JSON.parse(readFileSync(published, 'utf8')));
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}
