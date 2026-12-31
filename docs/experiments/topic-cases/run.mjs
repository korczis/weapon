// The constructed example of the topic cases, calculated again and compared with the paper: what silent
// sources do to the words "no record", one case at two reports, five changes of its journal and a shared name.
// Usage: node docs/experiments/topic-cases/run.mjs [--write]
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish, text } = example(import.meta.url, 'topics/cases');
const cs = (t) => t.replaceAll('.', ',');
const percent = (v, digits = 1) => (v * 100).toFixed(digits);

// 1. What the report may say of three sources, each in one of the five states of the lab.
const WHOLE = { found: true, nothing_found: true, partial: false, unavailable: false, denied: false };
const together = (runs) => {
  if (runs.length === 0) return 'not_verified_live';
  if (runs.length === 1) return runs[0];
  if (runs.some((r) => !WHOLE[r])) return 'partial';
  return runs.includes('found') ? 'found' : 'nothing_found';
};
const states = Object.keys(WHOLE);
const all = states.flatMap((a) => states.flatMap((b) => states.map((c) => [a, b, c])));
const whole = all.filter((runs) => together(runs) !== 'partial');
const unseen = all.filter((runs) => !runs.includes('found'));
const none = unseen.filter((runs) => together(runs) === 'nothing_found');
both('combinations', `${all.length} combinations`, `${all.length} kombinací`);
both('whole', `Only ${whole.length} of them are whole`, `Úplných je z nich jen ${whole.length}`);
both('no record seen', `In ${unseen.length} combinations no source reports a record`, `V ${unseen.length} kombinacích žádný zdroj nehlásí nález`);
same('one of them may be told as nothing', none.length === 1, none.length);

// 2. The share of wrong sentences "no record". A source holds one with the chance h and is silent with q.
const wrong = (h, q, n) => 1 - ((1 - h) / (1 - h * (1 - q))) ** n;
/** The same when one gateway silences all of them at once. */
const wrongAtOnce = (h, q, n) => {
  const clean = (1 - h) ** n;
  return q * (1 - clean) / (q + (1 - q) * clean);
};
const gap = (q, n) => 1 - (1 - q) ** n;
/** The same share, added up over every combination of the states of n sources. */
const counted = (h, q, n) => {
  let [told, false_] = [0, 0];
  for (let i = 0; i < 4 ** n; i += 1) {
    let [chance, holds, seen] = [1, false, false];
    for (let k = 0, rest = i; k < n; k += 1, rest = Math.floor(rest / 4)) {
      const [has, silent] = [rest % 2 === 1, rest % 4 > 1];
      chance *= (has ? h : 1 - h) * (silent ? q : 1 - q);
      holds ||= has;
      seen ||= has && !silent;
    }
    if (!seen) [told, false_] = [told + chance, false_ + (holds ? chance : 0)];
  }
  return false_ / told;
};
const H = 0.05;
same('the equation is the sum over all states', [1, 3, 6].every((n) => Math.abs(counted(H, 0.1, n) - wrong(H, 0.1, n)) < 1e-12), 'n = 1, 3, 6');
both('the assumed record', 'holds a record with a chance of 5 %', 'má záznam s pravděpodobností 5 %');
for (const q of [0.02, 0.1, 0.3]) {
  for (const n of [1, 3, 12]) {
    const cells = [percent(q, 0), percent(gap(q, n)), percent(wrong(H, q, n)), percent(wrongAtOnce(H, q, n))].map((v) => `${v} %`).join(' | ');
    both(`${n} sources, silent ${percent(q, 0)} %`, `| ${n} | ${cells} |`, `| ${n} | ${cs(cells)} |`);
  }
}
const [one, dozen] = [1, 12].map((n) => percent(wrong(H, 0.1, n)));
both('it grows', `from ${one} to ${dozen} %`, `z ${cs(one)} na ${cs(dozen)} %`);
const atOnce = percent(wrongAtOnce(H, 0.1, 12));
both('at once', `from ${dozen} to ${atOnce} %`, `z ${cs(dozen)} na ${cs(atOnce)} %`);
both('the price', `${percent(gap(0.1, 12))} % of the answers`, `${cs(percent(gap(0.1, 12)))} % odpovědí`);
both('asked again', `to ${percent(gap(0.1 ** 2, 12))} %`, `na ${cs(percent(gap(0.1 ** 2, 12)))} %`);
const [rare, common] = [0.01, 0.2].map((h) => percent(wrong(h, 0.1, 12)));
both('rarer and commoner records', `At a chance of 1 % it is ${rare} %, at 20 % it is ${common} %`, `Při pravděpodobnosti 1 % vychází ${cs(rare)} %, při 20 % už ${cs(common)} %`);
both('a source that misses', `With a miss in 2 % of cases and 12 sources, ${percent(wrong(H, 0.02, 12))} %`, `Když zdroj přehlédne záznam ve 2 % případů a zdrojů je 12, je chybných ${cs(percent(wrong(H, 0.02, 12)))} %`);

// 3. One case, as its journal grows. The ways of a review are those of a statement.
const LEADS = { draft: ['confirmed', 'undecided', 'rejected'], undecided: ['confirmed', 'rejected'], confirmed: [], rejected: [] };
const said = [
  ['opened', { question: 'May Example Ltd sign with Sample Ltd?', synthetic: true }],
  ['artifact', { id: 'a1', name: 'register.txt' }],
  ['artifact', { id: 'a2', name: 'insolvency-not-available.html' }],
  ['artifact', { id: 'a3', name: 'contract.txt' }],
  ['item', { id: 'c1', kind: 'claim', supports: ['a1#L2'] }],
  ['review', { item: 'c1', to: 'confirmed' }],
  ['item', { id: 'e1', kind: 'entity', supports: ['a3#L1'] }],
  ['item', { id: 'e2', kind: 'entity', supports: ['a1#L4'] }],
  ['item', { id: 'r1', kind: 'relation', basis: 'name', supports: ['a1#L4'] }],
  ['review', { item: 'r1', to: 'undecided' }],
  ['item', { id: 'd1', kind: 'decision', result: 'cannot_decide', supports: ['a2#L1'] }],
  ['review', { item: 'd1', to: 'confirmed' }],
  ['item', { id: 'u1', kind: 'question' }],
  // The first report is written here.
  ['artifact', { id: 'a4', name: 'insolvency-answer.txt' }],
  ['artifact', { id: 'a5', name: 'register-newer.txt' }],
  ['artifact', { id: 'a6', name: 'dates-of-birth.txt' }],
  ['item', { id: 'c2', kind: 'claim', replaces: 'c1', supports: ['a5#L2'] }],
  ['review', { item: 'c2', to: 'confirmed' }],
  ['review', { item: 'r1', to: 'rejected' }],
  ['review', { item: 'u1', to: 'rejected' }],
  ['item', { id: 'd2', kind: 'decision', result: 'decided', replaces: 'd1', supports: ['a5#L2'] }],
  ['review', { item: 'd2', to: 'confirmed' }],
];
const FIRST = said.findLastIndex(([, of]) => of.id === 'u1') + 1;
const LAST = said.length;
/** The statements after so many lines, each with its state and what replaced it. */
const stand = (count) => {
  const items = new Map();
  for (const [what, of] of said.slice(0, count)) {
    if (what === 'item') {
      items.set(of.id, { ...of, state: 'draft' });
      if (of.replaces) items.get(of.replaces).by = of.id;
    } else if (what === 'review') {
      const one = items.get(of.item);
      if (one.by || !LEADS[one.state].includes(of.to)) throw new Error(`${of.item}: ${one.state} to ${of.to}`);
      one.state = of.to;
    }
  }
  return items;
};
const ending = (items) => {
  const standing = [...items.values()].filter((i) => !i.by && i.state !== 'rejected');
  const says = (result) => standing.some((i) => i.kind === 'decision' && i.result === result && i.state === 'confirmed');
  const asks = standing.some((i) => i.kind === 'question');
  if (says('cannot_decide')) return says('decided') || !asks ? 'open' : 'cannot be decided';
  return says('decided') ? 'answered' : 'open';
};
const reports = [FIRST, LAST].map(stand);
const cell = (items, id) => {
  const one = items.get(id);
  if (!one) return '–';
  return one.by ? `replaced by ${one.by}` : { undecided: 'cannot be decided', draft: 'not reviewed' }[one.state] ?? one.state;
};
const CZECH = { confirmed: 'potvrzeno', rejected: 'odmítnuto', 'cannot be decided': 'nelze rozhodnout', 'not reviewed': 'bez revize',
  answered: 'zodpovězeno', open: 'otevřeno', '–': '–', 'replaced by c2': 'nahradil ho c2', 'replaced by d2': 'nahradil ho d2' };
const row = (id, pair) => {
  const line = (words) => text.split('\n').some((l) => l.startsWith(`| ${id} | `) && l.endsWith(` | ${words.join(' | ')} |`));
  same(`${id} at both reports`, line(pair) && line(pair.map((w) => CZECH[w])), pair.join(', '));
};
for (const id of ['c1', 'c2', 'r1', 'u1', 'd1', 'd2']) row(id, reports.map((items) => cell(items, id)));
const ends = reports.map(ending);
same('the end of the case', text.includes(`| **End** | | | ${ends.join(' | ')} |`) && text.includes(`| **Konec** | | | ${ends.map((e) => CZECH[e]).join(' | ')} |`), ends.join(', '));

// 4. The journal of that case. The rule of the hash is compared with a journal that weapon wrote.
const hash = (line) => createHash('sha256').update(`${line}\n`).digest('hex');
const form = new URL('../../../crates/weapon-cases/tests/form-1/', import.meta.url);
const kept = fs.readFileSync(new URL('journal.jsonl', form), 'utf8').trimEnd().split('\n');
same('the head is the hash of the last line', hash(kept.at(-1)) === fs.readFileSync(new URL('head', form), 'utf8').trim(), `${kept.length} lines of weapon`);
const chained = (entries) => {
  const lines = [];
  for (const [what, of] of entries) {
    lines.push(JSON.stringify({ n: lines.length + 1, version: 1, prev: lines.length ? hash(lines.at(-1)) : 'start', at: '2026-12-31T00:00:00Z', caller: 'cli', entry: { what, of } }));
  }
  return lines;
};
const follows = (lines) => lines.every((line, i) => {
  const { n, prev } = JSON.parse(line);
  return n === i + 1 && prev === (i ? hash(lines[i - 1]) : 'start');
});
same('weapon wrote a chain by this rule', follows(kept), 'yes');
const journal = chained(said);
const noted = [FIRST, LAST].map((n) => ({ n, hash: hash(journal[n - 1]) }));
const edited = (at, to) => journal.map((line, i) => (i === at - 1 ? line.replace('confirmed', to) : line));
const changes = [
  ['Nothing', 'Nic', journal],
  ['Line 6 rewritten', 'Přepsaný řádek 6', edited(6, 'rejected')],
  ['Line 6 taken out', 'Vyjmutý řádek 6', journal.filter((_, i) => i !== 5)],
  ['Every line from 6 on written anew', 'Znovu zapsané všechny řádky od 6 dál', chained(said.map((e, i) => (i === 5 ? ['review', { item: 'c1', to: 'rejected' }] : e)))],
  [`Line ${LAST}, the last, rewritten`, `Přepsaný řádek ${LAST}, poslední`, edited(LAST, 'undecided')],
  [`Lines ${LAST - 1} and ${LAST} cut off`, `Uříznuté řádky ${LAST - 1} a ${LAST}`, journal.slice(0, -2)],
];
const shows = { true: ['shows', 'pozná se'], false: ['stays hidden', 'nepozná se'] };
for (const [en, own, lines] of changes) {
  const reading = !follows(lines);
  const seen = [reading, ...noted.map(({ n, hash: h }) => reading || !lines[n - 1] || hash(lines[n - 1]) !== h)];
  if (lines === journal) {
    same('nothing changed, nothing shows', !seen.includes(true), 'no');
    continue;
  }
  const cells = [0, 1].map((i) => seen.map((s) => shows[s][i]).join(' | '));
  both(en, `| ${en} | ${cells[0]} |`, `| ${own} | ${cells[1]} |`);
}
both('where the reports stand', `after line ${FIRST}, the second after line ${LAST}`, `po řádku ${FIRST}, druhá po řádku ${LAST}`);

// 5. A shared name: one person who is in the register, and the others who only have the same name.
const single = (others, chance) => (1 - (1 - chance) ** (others + 1)) / ((others + 1) * chance);
const OTHERS = 50_000;
const NAME = 1 / 10_000;
both('the register', '50,000 other people', '50 000 dalších lidí');
both('the name', 'one in 10,000', 'jeden z 10 000');
both('namesakes', `${OTHERS * NAME} namesakes`, `${OTHERS * NAME} jmenovců`);
both('the name alone', `${percent(single(OTHERS, NAME))} %`, `${cs(percent(single(OTHERS, NAME)))} %`);
both('with the day of birth', `one in 20,000, it rises to ${percent(single(OTHERS, NAME / 20_000), 2)} %`, `jeden z 20 000, vzroste na ${cs(percent(single(OTHERS, NAME / 20_000), 2))} %`);

finish();
