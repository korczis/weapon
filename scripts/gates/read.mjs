// The other gates compare names, lists and numbers. Whether a sentence is true, only a reader can
// tell. docs/readings.json holds each reading: when, of which version, by whom, how many sentences were
// wrong and what of it is still open. For the newest one it holds a hash of every text as it was read.
//
// Refused: no reading; one without a field, out of order or in the future; the newest older than
// DAYS; an earlier one that was changed or taken out; a version without a reading; and, in the change
// that sets a new version, a text that is not as it was read. Between two versions a changed text is
// only counted. A list that a program writes into a text is left out of its hash.
//
// Not seen: whether the reader was independent and read with care. The record says who it was.
//
//   node scripts/gates/read.mjs [--list]                            judges; names the texts that changed
//   node scripts/gates/read.mjs --record READER WRONG [OPEN …]      adds the reading of today

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileBefore } from './baseline.mjs';

/** The owner's decision of 2026-12-30 is a reading before each release; the age is a proposal. */
const DAYS = 30;
const LIST = 'docs/readings.json';
const READ = ['README.md', 'PAPER.md', 'TALK.md', 'docs/*.md', 'demo/*.md', '*.example.toml', 'site/i18n/*.toml'];
const LEFT = /^docs\/adr\//; // a decision record keeps its history
const DERIVED = /(<!-- (?:derived:)?(\S+) -->)[\s\S]*?(<!-- \/(?:derived|\2) -->)/g;

const day = (time) => new Date(time).toISOString().slice(0, 10);
const versionOf = (toml) => toml.match(/^version = "(.+)"$/m)?.[1];

/** Every text a reader meets, with the hash of what a person wrote in it. */
export function texts(root) {
  const files = execFileSync('git', ['ls-files', '-z', ...READ], { cwd: root, encoding: 'utf8' }).split('\0');
  const hash = (file) => createHash('sha256').update(readFileSync(join(root, file), 'utf8').replace(DERIVED, '$1$3')).digest('hex').slice(0, 16);
  return Object.fromEntries(files.filter((f) => f && !LEFT.test(f)).map((f) => [f, hash(f)]));
}

/** What is wrong with one reading by itself. */
function faults({ date, version, reader, wrong, open }, today) {
  if (!/^\d{4}-\d\d-\d\d$/.test(date) || Number.isNaN(Date.parse(date))) return [`a reading has no date: ${date}`];
  return [
    ...(date > today ? [`the reading of ${date} is in the future`] : []),
    ...(typeof version === 'string' && version && typeof reader === 'string' && reader.trim() ? [] : [`the reading of ${date} does not say of which version or by whom`]),
    ...(Number.isInteger(wrong) && wrong >= 0 && Array.isArray(open) ? [] : [`the reading of ${date} does not say how many sentences were wrong and what is open`]),
  ];
}

/** Every reason to refuse. `before` holds the readings and the version of the base commit. */
export function refusals({ readings, read, now, version, before, today }) {
  const newest = readings.at(-1);
  if (!newest) return [`${LIST} holds no reading`];
  const wrong = readings.flatMap((r) => faults(r, today));
  if (wrong.length) return wrong;
  const age = (Date.parse(today) - Date.parse(newest.date)) / 86_400_000;
  const changed = Object.keys({ ...read, ...now }).filter((f) => read[f] !== now[f]);
  return [
    ...readings.filter((r, i) => i && r.date < readings[i - 1].date).map((r) => `the reading of ${r.date} stands after a later one`),
    ...before.readings.filter((r, i) => JSON.stringify(r) !== JSON.stringify(readings[i])).map((r) => `the reading of ${r.date} was changed or taken out`),
    ...(age > DAYS ? [`the last reading is ${age} days old, and ${DAYS} are the most`] : []),
    ...(newest.version === version ? [] : [`nobody has read the texts for version ${version}; the last reading was of ${newest.version}`]),
    ...(before.version === version ? [] : changed.map((f) => `version ${version} is new, and ${f} is not as it was read on ${newest.date}`)),
  ];
}

export function main(options = [], root = resolve(import.meta.dirname, '../..'), today = day(Date.now())) {
  const file = join(root, LIST);
  const list = JSON.parse(readFileSync(file, 'utf8'));
  const version = versionOf(readFileSync(join(root, 'Cargo.toml'), 'utf8'));
  const now = texts(root);
  if (options[0] === '--record') {
    const [, reader, wrong, ...open] = options;
    const reading = { date: today, version, reader, wrong: Number(wrong ?? NaN), open };
    const why = faults(reading, today);
    for (const one of why) console.error(`read: refused, ${one}`);
    if (why.length) return 1;
    writeFileSync(file, `${JSON.stringify({ ...list, readings: [...list.readings, reading], texts: now }, null, 2)}\n`);
    console.log(`read: ${Object.keys(now).length} texts of version ${version} are read, as of ${today}`);
    return 0;
  }
  const before = {
    readings: JSON.parse(fileBefore(root, LIST) ?? '{"readings":[]}').readings,
    version: versionOf(fileBefore(root, 'Cargo.toml') ?? ''),
  };
  const refused = refusals({ readings: list.readings, read: list.texts, now, version, before, today });
  for (const why of refused) console.error(`read: refused, ${why}`);
  const changed = Object.keys(now).filter((f) => list.texts[f] !== now[f]);
  if (options.includes('--list')) changed.forEach((f) => console.log(f));
  console.log(`read: ${refused.length ? `FAIL, ${refused.length} refused` : 'OK'}, ${Object.keys(now).length} texts, ${changed.length} changed or new since the last reading`);
  return refused.length ? 1 : 0;
}

if (process.argv[1]?.endsWith('/read.mjs')) process.exitCode = main(process.argv.slice(2));
