// Keeps the lists of tolerated faults honest: an entry needs a reason and an issue, and the list
// may only shrink.
//
// What a gate tolerates today, and why that list can only shrink. The site audit and the existence
// matrix judge with it. A baseline is `{ "description", "entries": [{ check, finding, reason,
// issue }] }`; `finding` is exactly what the gate prints.
//
// Refused: a finding that is not listed; an entry that no longer fails; an entry the base commit
// did not have; an entry without a reason or an issue, or listed twice; a baseline under a name that
// SEEDS does not hold.

import { execFileSync } from 'node:child_process';
import { sources } from './sources.mjs';

const FIELDS = ['check', 'finding', 'reason', 'issue'];
/** Every baseline there is, with the entries it may hold where the base commit has none of it yet. */
export const SEEDS = { 'scripts/gates/existence-baseline.json': 19, 'scripts/gates/numbers-baseline.json': 436, 'scripts/gates/papers-baseline.json': 259, 'scripts/gates/proofs-baseline.json': 2, 'scripts/gates/rules-baseline.json': 5, 'scripts/gates/site-audit-baseline.json': 0, 'scripts/gates/translations-baseline.json': 7, 'scripts/gates/uses-baseline.json': 10 };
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
 * The commit a change is measured from: where it left origin/main. On main itself it is the commit
 * before the push (`before`, which CI names), or without one the commit before this. Nothing is
 * guessed: in a shallow clone git takes another commit for the base, and grown and shrunk change places.
 */
export function baseCommit(root, before = process.env.BEFORE) {
  if (git(root, 'rev-parse', '--is-shallow-repository') === 'true') {
    throw new Error('the baseline needs the whole history: fetch-depth: 0 in the checkout, or git fetch --unshallow');
  }
  const base = tried(() => git(root, 'merge-base', 'HEAD', 'origin/main'));
  const onMain = base === git(root, 'rev-parse', 'HEAD');
  const wanted = onMain ? before || 'HEAD^1' : base;
  const found = wanted && tried(() => git(root, 'rev-parse', '--verify', `${wanted}^{commit}`));
  if (!found && onMain && before) throw new Error(`${before}, which main was before the push, is not here: start the workflow by hand`);
  if (!found) throw new Error('no base commit to compare the baseline with: git fetch origin main');
  return found;
}

/** A file at the base commit, or null where it did not exist. */
export function fileBefore(root, file, before) {
  const base = baseCommit(root, before);
  return tried(() => git(root, 'show', `${base}:${file}`));
}

/** The entries at the base commit, or null where the file did not exist. */
export function entriesBefore(root, file, before) {
  const text = fileBefore(root, file, before);
  return text === null ? null : entriesOf(text, file);
}

/** Every reason to refuse, given what a run found. `before` null: growth is not judged. */
export function refusals({ findings, entries, before, file, seed = Infinity }) {
  const has = (list, one) => list.some((e) => show(e) === show(one));
  return [
    ...findings.filter((f) => !has(entries, f)).map((f) => `not listed: ${show(f)}`),
    ...entries.filter((e) => !has(findings, e)).map((e) => `no longer fails, take it out of ${file}: ${show(e)}`),
    ...(before ? entries.filter((e) => !has(before, e)).map((e) => `added to ${file}, which only shrinks: ${show(e)}`) : []),
    ...(!before && entries.length > seed ? [`${file} holds ${entries.length} at its first commit, more than the ${seed} agreed in scripts/gates/baseline.mjs`] : []),
  ];
}

/** Judge the findings against the baseline in the tree, print the verdict, answer the exit code. */
export function verdict(name, root, file, findings, { grown = true, before } = {}) {
  if (!(file in SEEDS)) throw new Error(`${file} is no baseline of this repository`);
  const entries = entriesOf(sources(root).text(file), file);
  const refused = refusals({ findings, entries, before: grown ? entriesBefore(root, file, before) : null, file, seed: grown ? SEEDS[file] : Infinity });
  for (const why of refused) console.error(`${name}: refused, ${why}`);
  console.log(`${name}: ${refused.length ? `FAIL, ${refused.length} refused` : 'OK'}, ${entries.length} tolerated in ${file}`);
  return refused.length ? 1 : 0;
}
