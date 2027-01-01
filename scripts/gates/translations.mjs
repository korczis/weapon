// Refuses a Czech document whose English has changed since, or that lacks a name, a number or a
// command of it.
//
// A document has a Czech twin beside it, `docs/a.cs.md` for `docs/a.md`, and the twin says what the
// English says today. Its first line holds the mark of the English it was made from. What a program can
// compare in two languages is compared: the levels of the headings, the names in code marks, the
// numbers, and the blocks of code without their comments. Links and commands of a Czech document are
// judged with all the others, by scripts/docs.sh.
//
// Refused: a twin of an English that has changed since; one that leaves out or adds one of those; one
// without its English; two that do not link to each other; and a document without a twin, unless
// translations-baseline.json, which only shrinks, lists it.
// Not read: the decision records, .ai and what Majordomus writes at the root; they are for those who
// change weapon and stay in English. What a program writes into a document is left out on both sides.
// Not seen: whether the Czech is right. A reviewer reads it.
//
//   node scripts/gates/translations.mjs [--made docs/a.cs.md …]
//     --made writes the mark of today's English into a twin. Read both first.

import { createHash } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { verdict } from './baseline.mjs';
import { sources } from './sources.mjs';

const BASELINE = 'scripts/gates/translations-baseline.json';
const LEFT = /^(?:\.ai|external|docs\/adr)\/|^(?:AGENTS|CLAUDE|GEMINI)\.md$/;
const MARK = /^<!-- of: ([0-9a-f]{8}) -->\n/;
const WRITTEN = /(<!-- ([a-z][\w-]*)(?::[\w-]+)? -->)[\s\S]*?(<!-- \/\2 -->)/g;
// Indented too, as in a list.
const BLOCK = /^ *```[\s\S]*?^ *```$/gm;

export const englishOf = (czech) => czech.replace(/\.cs\.md$/, '.md');
export const czechOf = (english) => english.replace(/\.md$/, '.cs.md');
const own = (text) => text.replace(MARK, '').replace(WRITTEN, '$1$3');
export const mark = (english) => createHash('sha256').update(own(english)).digest('hex').slice(0, 8);

/** What has to be the same in both languages, each part as a list. */
export function parts(text) {
  const whole = own(text);
  const prose = whole.replace(BLOCK, '').replace(/<!--[\s\S]*?-->/g, '');
  const names = [...prose.matchAll(/`([^`]+)`/g)].map(([, name]) => name.replace(/\s+/g, ' '));
  // 1,000 and 1 000 are one number, and so are 2.5 and 2,5.
  const bare = prose.replace(/`[^`]+`/g, ' ').replace(/\]\([^)]*\)/g, ']')
    .replace(/(?<=\d)[,\u00a0\u202f ](?=\d{3}(?!\d))/g, '').replace(/(?<=\d),(?=\d)/g, '.');
  return {
    heading: [...prose.matchAll(/^(#+) /gm)].map(([, level]) => level),
    name: [...new Set(names)].sort(),
    number: [...new Set(bare.match(/\d+(?:\.\d+)*/g))].sort(),
    // The words of a drawing are those of its language.
    block: (whole.match(BLOCK) ?? []).map((b) => (/^ *```mermaid/.test(b) ? b.replace(/"[^"]*"/g, '""') : b).replace(/(^|\s)#(?!\{).*$/gm, '').replace(/\s+/g, ' ')),
  };
}

const file = (path) => path.split('/').at(-1);

/** Why a twin is refused. */
export function faults(english, czech, texts) {
  const [en, cs] = [texts(english), texts(czech)];
  if (!en) return [`its English, ${english}, is not there`];
  const of = mark(en);
  const [left, right] = [parts(en), parts(cs)];
  const differ = Object.keys(left).flatMap((kind) => {
    if (['heading', 'block'].includes(kind)) return left[kind].join('\n') === right[kind].join('\n') ? [] : [`the ${kind}s are not those of the English`];
    return [...left[kind].filter((one) => !right[kind].includes(one)).map((one) => `lacks the ${kind} ${one}`),
      ...right[kind].filter((one) => !left[kind].includes(one)).map((one) => `the English has no ${kind} ${one}`)];
  });
  return [
    ...(MARK.exec(cs)?.[1] === of ? [] : [`not made from today's English: read both, then node scripts/gates/translations.mjs --made ${czech}`]),
    ...differ,
    ...(en.includes(`](${file(czech)})`) && cs.includes(`](${file(english)})`) ? [] : ['the two do not link to each other']),
  ];
}

export function main(options = [], root = resolve(import.meta.dirname, '../..')) {
  const { files, has, text } = sources(root);
  if (options[0] === '--made') {
    for (const czech of options.slice(1)) {
      if (!czech.endsWith('.cs.md') || !has(czech) || !has(englishOf(czech))) throw new Error(`${czech} is no Czech document beside its English`);
      writeFileSync(join(root, czech), `<!-- of: ${mark(text(englishOf(czech)))} -->\n${text(czech).replace(MARK, '')}`);
    }
    return 0;
  }
  const documents = files().filter((f) => f.endsWith('.md') && !LEFT.test(f));
  const czech = documents.filter((f) => f.endsWith('.cs.md'));
  const alone = documents.filter((f) => !f.endsWith('.cs.md') && !has(czechOf(f)));
  const findings = [
    ...czech.flatMap((check) => faults(englishOf(check), check, text).map((finding) => ({ check, finding }))),
    ...alone.map((check) => ({ check, finding: 'has no Czech twin' })),
  ];
  return verdict('translations', root, BASELINE, findings);
}

if (process.argv[1]?.endsWith('/translations.mjs')) process.exitCode = main(process.argv.slice(2));
