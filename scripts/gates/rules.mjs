// Every blocking project rule names what holds it, and every gate the rule it is for. A rule ends its
// section "Verification" with one block:
//
//   ```json
//   { "gates": ["coverage"], "tests": ["crates/weapon/tests/rules.rs::nothing_private_is_published"] }
//   ```
//
// `gates` are ids of .ai/repo/ci/gates.yaml. A test is a file, or a file and a name that stands in it.
// Every rule counts. One that does not bind, because it is not active or not blocking, has to stand in
// rules-baseline.json with the reason, so a demotion is seen; a class or status nobody knows is refused.
// Refused: a rule without the block, a gate or a test that is gone, a test that none of the rule's gates
// runs, a gate that no rule names and rules-baseline.json does not excuse, a stale table in the README
// of the rules. Which files a gate runs is followed from its command through the scripts it names.
// Whether a test can fail when the rule is broken is not seen here: the reviewer reads it.
//
//   node scripts/gates/rules.mjs [--write]     renews the table

import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, normalize, resolve } from 'node:path';
import { verdict } from './baseline.mjs';
import { gates } from './ci-model.mjs';

const RULES = '.ai/repo/rules/project';
const README = `${RULES}/README.md`;
const BASELINE = 'scripts/gates/rules-baseline.json';
const MARKS = ['<!-- held-by -->', '<!-- /held-by -->'];
const FIELD = /^[a-z_]+: *(.*)$/;
/** What the front matter of a rule may say of itself. */
const KNOWN = { status: ['active', 'deprecated'], class: ['blocking', 'advisory'] };

/** A rule: its front matter, and the block that says what holds it. */
export function rule(file, text) {
  const head = Object.fromEntries((text.split('---\n')[1] ?? '').split('\n').filter((l) => FIELD.test(l)).map((l) => [l.split(':')[0], FIELD.exec(l)[1]]));
  const after = text.split('\n# Verification\n')[1] ?? '';
  const blocks = [...after.matchAll(/```json\n([\s\S]*?)```/g)].map(([, json]) => JSON.parse(json));
  return { file, id: head.id ?? file, title: head.title, status: head.status, class: head.class, binds: head.status === 'active' && head.class === 'blocking', held: blocks.length === 1 ? blocks[0] : null };
}

/** Which tracked files each gate runs: those its command names, and those they name in turn. */
export function runs(command, tracked, text) {
  const found = new Set();
  const follow = (from, whole) => {
    // A comment names files it does not run.
    const words = whole.split('\n').filter((l) => !/^\s*(?:#|\/\/|\*|\/\*)/.test(l)).join('\n');
    const named = [...words.matchAll(/[\w./*-]+\.(?:mjs|sh|cjs)\b/g)].map(([path]) => path);
    const near = named.flatMap((path) => [normalize(path.replace(/^\/+/, '')), normalize(join(dirname(from), path))]);
    const rust = [];
    if (/cargo (?:llvm-cov|test)[^\n]* --workspace/.test(words)) rust.push('#rust');
    if (/cargo test[^#]*?--ignored/.test(words)) rust.push('#ignored');
    for (const word of rust) found.add(word);
    const shaped = (path) => new RegExp(`^${path.replace(/[.]/g, '\\.').replace(/\*/g, '[^/]*')}$`);
    const there = near.flatMap((path) => (path.includes('*') ? [...tracked].filter((f) => shaped(path).test(f)) : [path]));
    for (const file of there.filter((f) => tracked.has(f) && !found.has(f))) {
      found.add(file);
      follow(file, text(file));
    }
  };
  follow('', command);
  return found;
}

/** Why a test is held by none of these gates, or nothing. */
function unheld(test, sets, tracked, text) {
  const [file, name] = test.split('::');
  if (!tracked.has(file)) return `names ${file}, which is not there`;
  const whole = text(file);
  if (name && !new RegExp(`\\b${name}\\b`).test(whole)) return `names ${name}, which ${file} does not hold`;
  const ignored = name && new RegExp(`#\\[ignore[^\\]]*\\]\\s*(?:async )?fn ${name}\\b`).test(whole);
  const need = file.endsWith('.rs') ? (ignored ? '#ignored' : '#rust') : file;
  return sets.some((set) => set.has(need)) ? '' : `names ${test}, which none of its gates runs`;
}

export function judge({ rules, model, tracked, text }) {
  const all = new Map(model.map((g) => [g.id, runs(g.runs.join('\n'), tracked, text)]));
  const findings = [];
  const say = (check, finding) => findings.push({ check, finding });
  const binding = rules.filter((r) => r.binds);
  for (const r of rules.filter((r) => !r.binds)) {
    const odd = Object.keys(KNOWN).filter((key) => !KNOWN[key].includes(r[key]));
    for (const key of odd) say(r.id, `has the ${key} ${r[key]}, which is none of ${KNOWN[key].join(', ')}`);
    if (!odd.length) say(r.id, `binds nobody: its status is ${r.status} and its class ${r.class}`);
  }
  for (const { id, held } of binding) {
    if (!held?.gates?.length || !held.tests?.length) {
      say(id, 'does not say which gates and tests hold it');
      continue;
    }
    for (const gate of held.gates.filter((g) => !all.has(g))) say(id, `names the gate ${gate}, which gates.yaml does not have`);
    const sets = held.gates.map((g) => all.get(g)).filter(Boolean);
    for (const why of held.tests.map((t) => unheld(t, sets, tracked, text)).filter(Boolean)) say(id, why);
  }
  const named = (gate) => binding.filter((r) => r.held?.gates?.includes(gate));
  for (const id of all.keys()) if (!named(id).length) say(id, 'no project rule names this gate');
  const link = (r) => `[${r.title}](${r.file})`;
  const table = [
    '| Rule | Gates | Tests |', '| --- | --- | --- |',
    ...binding.map((r) => `| ${link(r)} | ${(r.held?.gates ?? []).join(', ')} | ${(r.held?.tests ?? []).map((t) => `\`${t.replace(/^.*\//, '')}\``).join(', ')} |`), '',
    '| Gate | What it holds | Rules |', '| --- | --- | --- |',
    ...model.map((g) => `| ${g.id} | ${g.summary} | ${named(g.id).map(link).join(', ') || 'none'} |`),
  ].join('\n');
  return { findings, table };
}

export function main(options, root = resolve(import.meta.dirname, '../..')) {
  const list = execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 26 }).split('\n');
  const tracked = new Set(list);
  const text = (file) => readFileSync(join(root, file), 'utf8');
  const files = list.filter((f) => f.startsWith(`${RULES}/`) && f.endsWith('.md') && f !== README).sort();
  const rules = files.map((f) => rule(f.slice(RULES.length + 1), text(f)));
  const { findings, table } = judge({ rules, model: gates(text('.ai/repo/ci/gates.yaml')), tracked, text });
  const [before, rest] = text(README).split(MARKS[0]);
  const renewed = `${before}${MARKS[0]}\n${table}\n${MARKS[1]}${rest.split(MARKS[1])[1]}`;
  if (options.includes('--write')) writeFileSync(join(root, README), renewed);
  else if (renewed !== text(README)) findings.push({ check: 'rules.table', finding: `${README} is stale: node scripts/gates/rules.mjs --write` });
  return verdict('rules', root, BASELINE, findings);
}

if (process.argv[1]?.endsWith('/rules.mjs')) process.exitCode = main(process.argv.slice(2));
