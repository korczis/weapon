// What a gate tolerates today, and why that list can only shrink. The site audit and the existence
// matrix judge with it. A baseline is `{ "description", "entries": [{ check, finding, reason,
// issue }] }`; `finding` is exactly what the gate prints.
//
// Refused: a finding that is not listed; an entry that no longer fails; an entry the base commit
// did not have; an entry without a reason or an issue, or listed twice.

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const FIELDS = ['check', 'finding', 'reason', 'issue'];
const show = (e) => `${e.check}: ${e.finding}`;
const git = (root, ...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
const tried = (call) => { try { return call(); } catch { return null; } };

/** The entries of a baseline's text; throws on one that is malformed. */
export function entriesOf(text, file) {
  const { entries } = JSON.parse(text);
  if (!Array.isArray(entries)) throw new Error(`${file} has no list of entries`);
  const seen = new Set();
  for (const e of entries) {
    const lacks = FIELDS.filter((f) => typeof e[f] !== 'string' || !e[f].trim());
    if (lacks.length) throw new Error(`${file}: an entry lacks ${lacks.join(', ')}: ${JSON.stringify(e)}`);
    if (seen.has(show(e))) throw new Error(`${file}: listed twice: ${show(e)}`);
    seen.add(show(e));
  }
  return entries;
}

/**
 * The commit a change is measured from: where it left origin/main, or its tip in CI's shallow
 * clone; on main itself, the commit before. Null when this clone has neither.
 */
export function baseCommit(root) {
  const head = git(root, 'rev-parse', 'HEAD');
  const main = tried(() => git(root, 'rev-parse', '--verify', 'origin/main^{commit}'));
  const base = main && (tried(() => git(root, 'merge-base', 'HEAD', 'origin/main')) || main);
  return base === head ? tried(() => git(root, 'rev-parse', '--verify', 'HEAD^1^{commit}')) : base;
}

/** The entries at the base commit, or null where the file did not exist: this change seeds it. */
export function entriesBefore(root, file) {
  const base = baseCommit(root);
  if (!base) throw new Error('no base commit to compare the baseline with: git fetch --depth=2 origin +refs/heads/main:refs/remotes/origin/main');
  const text = tried(() => git(root, 'show', `${base}:${file}`));
  return text === null ? null : entriesOf(text, file);
}

/** Every reason to refuse, given what a run found. `before` null: growth is not judged. */
export function refusals({ findings, entries, before, file }) {
  const has = (list, one) => list.some((e) => show(e) === show(one));
  return [
    ...findings.filter((f) => !has(entries, f)).map((f) => `not listed: ${show(f)}`),
    ...entries.filter((e) => !has(findings, e)).map((e) => `no longer fails, take it out of ${file}: ${show(e)}`),
    ...(before ? entries.filter((e) => !has(before, e)).map((e) => `added to ${file}, which only shrinks: ${show(e)}`) : []),
  ];
}

/** Judge the findings against the baseline in the tree, print the verdict, answer the exit code. */
export function verdict(name, root, file, findings, { grown = true } = {}) {
  const entries = entriesOf(readFileSync(join(root, file), 'utf8'), file);
  const refused = refusals({ findings, entries, before: grown ? entriesBefore(root, file) : null, file });
  for (const why of refused) console.error(`${name}: refused, ${why}`);
  console.log(`${name}: ${refused.length ? `FAIL, ${refused.length} refused` : 'OK'}, ${entries.length} tolerated in ${file}`);
  return refused.length ? 1 : 0;
}
