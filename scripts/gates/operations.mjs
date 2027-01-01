// Lists the tests, the benchmark and the theorems of every operation, and refuses an empty place
// without a written reason.
//
// What holds each operation: the tests that ask for it by command, HTTP, MCP and Rhai, its benchmark and its
// theorems (rule project.every-operation-is-held). The operations and their commands are those that the
// program writes into docs/federation.md, the tests are found in the sources, the benchmark by its name
// `operation_<name>_<what it works on>`, and the theorems are named in operations.json beside this file.
//
// Refused: an empty cell without a reason in operations.json, in English and Czech; a reason where something
// stands, or where main had something; a theorem that lean/theorems.txt does not hold; an operation that the
// program does not have; a stale table. It needs no build, so the pre-commit hook runs it too.
//
// A test counts for a door when its own body asks for the operation there; one that asks through a function of
// its file without naming the operation is not seen. Whether the test, the benchmark or the theorem says what
// matters about the operation is for the reviewer.
//
//   node scripts/gates/operations.mjs [--write]
//     --write renews the table in .ai/repo/features/README.md and site/operations.json, which the site reads

import { writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileBefore } from './baseline.mjs';
import { used } from './existence.mjs';
import { sources } from './sources.mjs';

export const LIST = 'scripts/gates/operations.json';
const TABLE = '.ai/repo/features/README.md';
const DATA = 'site/operations.json';
const REGISTRY = 'docs/federation.md';
const MARKS = ['<!-- operations -->', '<!-- /operations -->'];
const DOORS = ['command', 'http', 'mcp', 'rhai'];
/** What an operation has beside its tests, and the word for it where it is missing. */
const CELLS = [...DOORS, 'benchmark', 'theorems'];
const LANGUAGES = ['en', 'cs'];

/** The operations of the program, each with the words of its command, from the list that the program writes. */
export function operations(text) {
  const list = text.split('<!-- derived:operations -->')[1]?.split('<!-- /derived -->')[0] ?? '';
  const all = [...list.matchAll(/^\|.*?\| `weapon ([a-z -]*[a-z])\b.*?\| `weapon_(\w+)` \|/gm)];
  return all.map(([, command, name]) => ({ name, command }));
}

/** The functions of a Rust file that are tests, each with its code. rustfmt puts the last brace under `fn`. */
export function testBodies(file, code, bare) {
  const [lines, plain] = [code.split('\n'), bare.split('\n')];
  const from = file.includes('/src/') ? plain.findIndex((l) => l.trim() === '#[cfg(test)]') : 0;
  return plain.flatMap((line, at) => {
    const [, indent, name] = /^(\s*)(?:pub(?:\([^)]*\))? )?(?:async )?fn (\w+)/.exec(line) ?? [];
    if (from < 0 || at < from || !name) return [];
    let top = at;
    while (/^\s*#\[/.test(plain[top - 1] ?? '')) top -= 1;
    const marks = plain.slice(top, at).join(' ');
    if (!/#\[(?:\w+::)*test\s*[\](]/.test(marks)) return [];
    const end = plain.findIndex((l, i) => i >= at && l === `${indent}}`);
    return [{ file, name, neighbours: /\bignore\b/.test(marks), body: lines.slice(at, end + 1).join('\n') }];
  });
}

/** Does this code ask for the operation at this door? The helpers of the tests count beside the plain calls. */
export function asks(door, { name, command }, body) {
  if (new RegExp(`everywhere\\(\\s*"${name}"`).test(body)) return true;
  const verb = /^case (.+)$/.exec(command)?.[1];
  const forms = {
    // `.case(&["open", …])`, `.case(ANN, &["show", …])`, and the whole command in one list.
    command: verb ? `\\bcase\\((?:\\w+,\\s*)?&\\[\\s*"${verb}"|"case",\\s*"${verb}"` : null,
    http: `\\b(?:http|post)\\(\\s*"/?${name}"`,
    mcp: `\\b(?:mcp|call_tool)\\([^;"]*"(?:weapon_)?${name}"`,
    rhai: `\\boperate\\(\\\\?"${name}\\\\?"|\\b(?:script|rhai)\\([^;"]*"${name}"`,
  };
  const names = { command, http: `/${name}`, mcp: `weapon_${name}` };
  const plain = door !== 'rhai' && !(door === 'command' && verb) && used(door, names[door], body);
  return plain || (forms[door] !== null && new RegExp(forms[door]).test(body));
}

/** What stands for each operation, before anybody says why something is missing. */
export function held(all, { tests, benches, theorems }, said) {
  return all.map((one) => {
    const mine = (bench) => {
      const owners = all.filter((o) => bench.name.startsWith(`operation_${o.name}_`));
      return owners.sort((a, b) => b.name.length - a.name.length)[0]?.name === one.name;
    };
    const doors = DOORS.map((door) => [door, tests.filter((t) => asks(door, one, t.body))
      // First those that run on every machine.
      .sort((a, b) => a.neighbours - b.neighbours).map(({ file, name, neighbours }) => ({ file, name, neighbours }))]);
    const named = said.operations[one.name]?.theorems ?? [];
    return { ...one, ...Object.fromEntries(doors), benchmark: benches.filter(mine), theorems: named.filter((t) => theorems.includes(t)) };
  });
}

/** Every refusal, and the reasons that stand for an empty cell. */
export function judge(rows, said, theorems, before = []) {
  const found = [];
  const reasons = {};
  const was = (name, cell) => before.find((o) => o.name === name)?.[cell]?.length > 0;
  for (const name of Object.keys(said.operations)) if (!rows.some((r) => r.name === name)) found.push(`${name}: the program has no such operation`);
  for (const t of [...said.every, ...rows.flatMap((r) => said.operations[r.name]?.theorems ?? [])]) if (!theorems.includes(t)) found.push(`${t}: lean/theorems.txt has no such theorem`);
  for (const row of rows) {
    const given = said.operations[row.name]?.reasons ?? {};
    for (const cell of Object.keys(given).filter((c) => !CELLS.includes(c))) found.push(`${row.name}.${cell}: no such cell`);
    for (const cell of CELLS) {
      const at = `${row.name}.${cell}`;
      const why = given[cell];
      if (!why && !row[cell].length) found.push(`${at}: nothing holds it, and ${LIST} says no reason`);
      if (!why) continue;
      if (row[cell].length) found.push(`${at}: something holds it, and ${LIST} gives a reason why not`);
      else if (was(row.name, cell)) found.push(`${at}: main has something there, and a reason does not replace it`);
      for (const lang of LANGUAGES) if (!why[lang]?.trim()) found.push(`${at}: the reason is not there in ${lang}`);
      reasons[at] = why;
    }
  }
  return { found, reasons };
}

/** The table as Markdown: how many tests ask at each door, the benchmark, the theorems, and why one is missing. */
export function table(rows, reasons) {
  const cell = (row, name, show) => (row[name].length ? show(row[name]) : `none: ${reasons[`${row.name}.${name}`]?.en ?? 'no reason'}`);
  const count = (tests) => {
    const near = tests.filter((t) => t.neighbours).length;
    return near === tests.length ? `${near} with the neighbours` : String(tests.length);
  };
  const code = (names) => names.map((n) => `\`${n}\``).join(', ');
  const lines = rows.map((row) => `| \`${row.name}\` | ${[...DOORS.map((door) => cell(row, door, count)),
    cell(row, 'benchmark', (all) => code(all.map((b) => b.name))), cell(row, 'theorems', code)].join(' | ')} |`);
  return [`| Operation | ${DOORS.join(' | ')} | benchmark | theorems |`, `|${' --- |'.repeat(CELLS.length + 1)}`, ...lines].join('\n');
}

export function main(options, root = resolve(import.meta.dirname, '../..')) {
  const { files, text, code, bare } = sources(root);
  const rust = files().filter((f) => f.startsWith('crates/') && f.endsWith('.rs'));
  const benched = (file) => [...code(file).matchAll(/bench_function\(\s*"(\w+)"/g)].map(([, name]) => ({ file, name }));
  const theorems = [...text('lean/theorems.txt').matchAll(/^(Weapon\.[\w.]+):/gm)].map((m) => m[1]);
  const said = JSON.parse(text(LIST));
  const all = operations(text(REGISTRY));
  if (!all.length) throw new Error(`${REGISTRY} lists no operation: bash scripts/docs.sh --write`);
  const rows = held(all, {
    tests: rust.filter((f) => !f.includes('/benches/')).flatMap((f) => testBodies(f, code(f), bare(f))),
    benches: rust.filter((f) => f.includes('/benches/')).flatMap(benched),
    theorems,
  }, said);
  const before = JSON.parse(fileBefore(root, DATA) ?? '{"operations":[],"reasons":{}}');
  const { found, reasons } = judge(rows, said, theorems, before.operations);
  const fresh = Object.keys(reasons).filter((at) => !(at in before.reasons));
  const counted = CELLS.map((cell) => `${cell} ${rows.filter((r) => r[cell].length).length}`).join(', ');
  console.log(`operations: ${rows.length}, of them with ${counted}; ${Object.keys(reasons).length} reasons`);
  if (fresh.length) console.log(`operations: reasons that main does not have, for the reviewer: ${fresh.join(', ')}`);
  const [head, rest = ''] = text(TABLE).split(MARKS[0]);
  const renewed = {
    [TABLE]: `${head}${MARKS[0]}\n${table(rows, reasons)}\n${MARKS[1]}${rest.split(MARKS[1])[1] ?? ''}`,
    [DATA]: `${JSON.stringify({ every: said.every, operations: rows, reasons }, null, 1)}\n`,
  };
  for (const [file, now] of Object.entries(renewed)) {
    if (options.includes('--write')) writeFileSync(join(root, file), now);
    else if (now !== text(file)) found.push(`${file} is stale: node scripts/gates/operations.mjs --write`);
  }
  for (const why of found) console.error(`operations: refused, ${why}`);
  console.log(`operations: ${found.length ? `FAIL, ${found.length} refused` : 'OK'}`);
  return found.length ? 1 : 0;
}

if (process.argv[1]?.endsWith('/operations.mjs')) process.exitCode = main(process.argv.slice(2));
