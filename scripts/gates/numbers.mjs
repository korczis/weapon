// Refuses a new number in a published text that no measurement, program or cited work holds. Older
// ones stand in a list that only shrinks.
//
// Every number a published text states has somebody who holds it. A number is written in digits and
// followed by a unit or a word it counts. It is held when
//
//   - a sentence of docs/claims.toml fills it in from its source (crates/weapon/tests/claims.rs),
//   - it stands in a list that the program writes (scripts/gates/generated.json),
//   - the same sentence cites the work it is from, `[@key]`,
//   - a calculation of docs/experiments lists it for that text in its numbers.json, which CI
//     calculates again (scripts/experiments.sh) and refuses when it differs, or
//   - numbers-baseline.json lists it. That list only shrinks, and holds each number once per file.
//
// Read are README.md, docs without the decision records, and the texts of the site in both languages.
// A Czech document has the numbers of its English: translations.mjs compares them.
// Not found: the section or article of a law, which is an address; a number in words, one without a word after it, one in code marks, a year, a date and a
// version. A number beside a citation is taken for the cited work's own.
//
//   node scripts/gates/numbers.mjs [--list]     prints what no source holds, by file

import { resolve } from 'node:path';
import { entriesBefore, entriesOf, refusals, SEEDS } from './baseline.mjs';
import { sources } from './sources.mjs';

const CLAIMS = 'docs/claims.toml';
const BASELINE = 'scripts/gates/numbers-baseline.json';
const READ = /^README\.md$|^docs\/.*\.md$|^site\/i18n\/.*\.toml$/;
const LEFT = /^docs\/adr\/|\.cs\.md$|^site\/i18n\/references\.toml$/;
// Two numbers with a dash or a slash between them count one noun, and marks may stand around either.
const NUMBER = /(?<![\p{L}\d.,:/#@^_-])((?:\d+(?:[.,]\d+)?[-–/])?(?:\d{1,3}(?:[,\u00a0\u202f ]\d{3})+|\d+))([.,]\d+)?(?![\d.]*\d)[*_"”“]*[\s\u00a0-]?[*_"'`„“”]*(%|\p{L}+)/gu;
const NO_NOUN = new Set(`and or of to in on at is are was were be by for from with without the a an that than then when where which who it its as if but not only
  after before over under between because so while here there has have had can may must did does do
  a i o u v z s k ve ze se ke na do od po za při pro nad pod před přes bez mezi je jsou byl byla bylo byly aby že když kde kdy jen ale nebo než jak tedy protože
  january february march april may june july august september october november december
  ledna února března dubna května června července srpna září října listopadu prosince`.split(/\s+/));

/** The claims: each file with the sentences that name facts. A `[[list]]` holds names and no number. */
export function claims(toml) {
  const all = new Map();
  let file;
  const entries = toml.split(/^(?=\[\[)/m).filter((e) => !e.startsWith('[[list]]'));
  for (const line of entries.join('').split('\n').filter((l) => !l.startsWith('#'))) {
    const strings = [...line.matchAll(/"(?:[^"\\]|\\.)*"/g)].map(([s]) => JSON.parse(s));
    if (line.startsWith('file = ')) [file] = strings;
    else if (file) all.set(file, [...(all.get(file) ?? []), ...strings]);
  }
  return all;
}

/** The address of a provision: `§§ 172, 173 and 189`, `Article 6`, `čl. 6 odst. 1`. */
const PROVISION = /(?:§§?|(?<!\p{L})(?:Articles?|čl\.|člán(?:ek|ku|ky)))\s*\d+[a-z]?(?:\(\d+\))*(?:(?:,| and| a| až| to| odst\.| písm\.)\s*\d+[a-z]?\b(?:\(\d+\))*)*/gu;

/** The numbers that the calculations of the papers hold, by the text they are for. */
export function calculated(lists) {
  const all = new Map();
  for (const { text, numbers } of lists) all.set(text, new Set([...(all.get(text) ?? []), ...numbers.map(Number)]));
  return all;
}

const literal = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const plain = (text) => text.replace(/\*\*/g, '').replace(/\s+/g, ' ');

/** The text with each number that a claim fills in taken out, and no other number of its sentence. */
function unclaimed(text, sentences) {
  let left = text;
  for (const sentence of sentences) {
    const [first, ...rest] = plain(sentence).split(/\{[^}]*\}/).map(literal);
    const spot = new RegExp(`(${first})${rest.map((after) => `(?:\\d[\\d.,\\u00a0 ]*\\d|\\d|\\p{L}+)(${after})`).join('')}`, 'giu');
    left = left.replace(spot, (...hit) => hit.slice(1, rest.length + 2).join('§'));
  }
  return left;
}

/** The numbers of a text that nothing holds, each once, as `41 alerts`. */
export function loose(text, file, sentences = [], results = new Set()) {
  const bare = text
    .replace(/<!-- ([a-z][\w-]*)(?::[\w-]+)? -->[\s\S]*?<!-- \/\1 -->/g, '\n\n')
    .replace(/^```[\s\S]*?^```$/gm, '')
    .replace(/^(?:(?:sources|links|code|id|href|date) = |\w+ = [\d[]).*$/gm, (line) => (file.endsWith('.toml') ? '' : line))
    // The mark of the English that a Czech text was made from is no number of the text.
    .replace(/, of = "[0-9a-f]{8}"/g, '')
    .replace(/\\n/g, '\n')
    .replace(PROVISION, '§')
    .replace(/\\"/g, '"')
    .replace(/&(?:nbsp|thinsp|ensp|emsp|#160|#8239);/g, '\u00a0')
    .replace(/\[([^\]]*)\]\(test:[^)]*\)/g, '$1')
    // A paragraph becomes one line; a row, an item, a heading and a key keep their own.
    .replace(/\n(?=[^\n|#\-\d\w])|\n(?=[\p{L}\d][^\n=]*$)(?!\d+\. )/gmu, ' ');
  const read = unclaimed(bare.split('\n').map(plain).join('\n'), sentences).replace(/\]\([^)\s]*\)/g, ']')
    // Code is no text, but the first word of a name in code marks can be what a number counts.
    .replace(/`([^`\n]*)`/g, (_, own) => `\`${/\d/.test(own) ? '' : /\p{L}+/u.exec(own)?.[0] ?? ''}\``);
  const found = new Set();
  for (const sentence of read.split(/(?<=[.!?])\s+(?=\p{Lu})|\n/u).filter((s) => !s.includes('[@'))) {
    for (const [, whole, part = '', word] of sentence.matchAll(NUMBER)) {
      const year = !part && /^(?:\d+\/)?(?:19|20)\d\d$/.test(whole);
      const value = Number(whole.replace(/[,\u00a0\u202f ]/g, '') + part.replace(',', '.'));
      if (!year && !results.has(value) && !NO_NOUN.has(word.toLowerCase())) found.add(`${whole}${part} ${word}`);
    }
  }
  return [...found];
}

/** A baseline lists the numbers of one file in one entry, parted by `; `. */
const single = (entries) => entries?.flatMap((e) => e.finding.split('; ').map((finding) => ({ ...e, finding }))) ?? null;

export function main(options, root = resolve(import.meta.dirname, '../..')) {
  const { files: listed, text } = sources(root);
  const files = listed().filter((f) => READ.test(f) && !LEFT.test(f));
  const held = claims(text(CLAIMS));
  const lists = listed().filter((f) => /^docs\/experiments\/[^/]+\/numbers\.json$/.test(f));
  const results = calculated(lists.map((file) => JSON.parse(text(file))));
  const all = files.map((file) => [file, loose(text(file), file, held.get(file), results.get(file))]).filter(([, found]) => found.length);
  if (options.includes('--list')) {
    for (const [file, found] of all) console.log(`${file}: ${found.join('; ')}`);
    return 0;
  }
  const findings = all.flatMap(([check, found]) => found.map((finding) => ({ check, finding })));
  const entries = single(entriesOf(text(BASELINE), BASELINE));
  const refused = refusals({ findings, entries, before: single(entriesBefore(root, BASELINE)), file: BASELINE, seed: SEEDS[BASELINE] });
  for (const why of refused) console.error(`numbers: refused, ${why}`);
  console.log(`numbers: ${refused.length ? `FAIL, ${refused.length} refused` : 'OK'}, ${files.length} texts, ${entries.length} tolerated in ${BASELINE}`);
  return refused.length ? 1 : 0;
}

if (process.argv[1]?.endsWith('/numbers.mjs')) process.exitCode = main(process.argv.slice(2));
