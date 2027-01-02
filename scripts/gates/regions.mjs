// Refuses a piece of code inside a covered line that no test ran, unless a list that only shrinks
// says why.
//
// A line counts as run when any part of it ran. This gate looks at the parts (rule
// project.every-region-is-told): the compiler divides each function into regions, and the report of
// the coverage says which of them never ran in any copy of the function.
//
// There are two kinds in regions.json beside this file. The arms of `?` hand an error on as it came, and
// one reason stands for all of them; they are counted by file. Any other region is named by its file and
// its line, with a reason of its own.
//
// Refused: a region that is not listed; more arms in a file than are listed; more arms or more lines
// altogether than the base commit lists; an entry without a reason, or whose line the file does not hold
// any more. An entry whose region ran this time is told and not refused, since some run on one machine only.
//
//   cargo llvm-cov report --json --output-path target/regions.json
//   node scripts/gates/regions.mjs target/regions.json [--write]
//     --write lowers the numbers of the arms and takes out the lines that ran

import { readFileSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { fileBefore } from './baseline.mjs';
import { sources } from './sources.mjs';

export const LIST = 'scripts/gates/regions.json';
const ARM = '?';
const total = (arms) => Object.values(arms).reduce((sum, n) => sum + n, 0);
const same = (a) => (b) => a.file === b.file && a.line === b.line;

/** The line at which the tests of a file begin, or none. */
function testsFrom(lines) {
  const at = lines.findIndex((line, i) => line === '#[cfg(test)]' && /^(pub(\([^)]*\))? )?mod \w+ \{/.test(lines[i + 1] ?? ''));
  return at < 0 ? Infinity : at + 1;
}

/** The files that are nothing but a module of tests, as their neighbours declare them. */
export function onlyTests(files, text) {
  return files.flatMap((file) => [...text(file).matchAll(/^#\[cfg\(test\)\]\n(?:pub(?:\([^)]*\))? )?mod (\w+);/gm)]
    .map(([, name]) => `${file.slice(0, file.lastIndexOf('/'))}/${name}.rs`));
}

/** Every region of the product that ran in no copy of its function: the arms of `?` by file, and the other lines. */
export function unrun(report, root, text, skipped) {
  const ran = new Map();
  for (const { functions } of report.data) {
    for (const { filenames, regions } of functions) {
      for (const [line, column, last, end, count, file, , kind] of regions) {
        if (kind !== 0) continue; // a gap, a skipped part or what a macro became
        const key = [relative(root, filenames[file]), line, column, last, end].join('|');
        ran.set(key, (ran.get(key) ?? 0) + count);
      }
    }
  }
  const [arms, lines, known] = [{}, [], new Map()];
  for (const [key, count] of ran) {
    const [file, line, column, last, end] = key.split('|').map((part, i) => (i ? Number(part) : part));
    if (count || !/^crates\/[^/]+\/src\//.test(file) || skipped.includes(file)) continue;
    if (!known.has(file)) known.set(file, text(file).split('\n'));
    const all = known.get(file);
    if (line >= testsFrom(all)) continue;
    const held = Buffer.from(all[line - 1]);
    const part = held.subarray(column - 1, last === line ? end - 1 : held.length).toString();
    const one = { file, line: all[line - 1].trim(), at: line };
    if (part === ARM) arms[file] = (arms[file] ?? 0) + 1;
    else if (!lines.some(same(one))) lines.push(one);
  }
  return { arms, lines };
}

/** Every reason to refuse what never ran, and what the list could give up. */
export function judge(now, said, before, text) {
  const [found, spare] = [[], []];
  for (const [file, n] of Object.entries(now.arms)) {
    const listed = said.arms[file] ?? 0;
    if (n > listed) found.push(`${file}: ${n} arms of \`?\` ran in no test, and ${listed} are listed`);
  }
  for (const [file, n] of Object.entries(said.arms)) {
    if (n > (now.arms[file] ?? 0)) spare.push(`${file}: ${now.arms[file] ?? 0} arms of \`?\` instead of ${n}`);
  }
  for (const one of now.lines) if (!said.lines.some(same(one))) found.push(`${one.file}:${one.at}: a part of it ran in no test: ${one.line}`);
  for (const one of said.lines) {
    const at = `${one.file}: ${one.line}`;
    if (!one.reason?.trim()) found.push(`${at}: no reason`);
    if (!(text(one.file) ?? '').split('\n').some((line) => line.trim() === one.line)) found.push(`${at}: the file does not hold this line any more`);
    else if (!now.lines.some(same(one))) spare.push(at);
  }
  if (!said.reason?.trim()) found.push('the arms of `?` have no reason');
  if (before) {
    for (const [what, a, b] of [['arms of `?`', total(said.arms), total(before.arms)], ['lines', said.lines.length, before.lines.length]]) {
      if (a > b) found.push(`${LIST} lists ${a} ${what}, and the base commit ${b}: it only shrinks`);
    }
  }
  return { found, spare };
}

export function main([report, ...options], root = resolve(import.meta.dirname, '../..')) {
  // A line is read without its comment, which may change while the code stays.
  const { files, text, code } = sources(root);
  const all = files();
  const read = (file) => (all.includes(file) ? code(file) : null);
  const said = JSON.parse(text(LIST));
  const now = unrun(JSON.parse(readFileSync(report, 'utf8')), root, code, onlyTests(all.filter((f) => /^crates\/[^/]+\/src\/.*\.rs$/.test(f)), code));
  const was = fileBefore(root, LIST);
  const { found, spare } = judge(now, said, was && JSON.parse(was), read);
  if (options.includes('--write')) {
    const arms = Object.entries(said.arms).map(([file, n]) => [file, Math.min(n, now.arms[file] ?? 0)]).filter(([, n]) => n);
    const lines = said.lines.filter((one) => now.lines.some(same(one)));
    writeFileSync(join(root, LIST), `${JSON.stringify({ ...said, arms: Object.fromEntries(arms.sort()), lines }, null, 1)}\n`);
  } else for (const one of spare) console.log(`regions: ran this time and can leave the list: ${one}`);
  for (const why of found) console.error(`regions: refused, ${why}`);
  console.log(`regions: ${found.length ? `FAIL, ${found.length} refused` : 'OK'}; ${total(now.arms)} arms of \`?\` and ${now.lines.length} other lines ran in no test`);
  return found.length ? 1 : 0;
}

if (process.argv[1]?.endsWith('/regions.mjs')) process.exitCode = main(process.argv.slice(2));
