// The constructed example of the topic evidence-export, calculated again and compared with the paper: what
// seven changes of one export show to three recipients, with real hashes and signatures; how many lines stand
// unprotected between two signatures; and what a second witness adds.
// Usage: node docs/experiments/topic-evidence-export/run.mjs [--write]
import { createHash, generateKeyPairSync, sign, verify } from 'node:crypto';
import { example } from '../calculated.shared.mjs';

const { same, both, finish, text } = example(import.meta.url, 'topics/evidence-export');
const cs = (t) => t.replaceAll('.', ',');
const percent = (v, digits = 1) => (v * 100).toFixed(digits);
const hash = (words) => createHash('sha256').update(words).digest('hex');

// 1. A journal of 20 lines about three originals, and a witness who signed after lines 12 and 20.
const LINES = 20;
const EARLY = 12;
const originals = { a1: 'whois: an answer', a2: 'a contract', a3: 'a letter' };
const entry = (n) => (n <= 3 ? { id: `a${n}`, sha256: hash(originals[`a${n}`]) } : { said: `statement ${n}` });
const chained = (entries) => {
  const lines = [];
  for (const one of entries) lines.push(`${JSON.stringify({ n: lines.length + 1, prev: lines.length ? hash(lines.at(-1)) : 'start', entry: one })}\n`);
  return lines;
};
const entries = Array.from({ length: LINES }, (_, i) => entry(i + 1));
const journal = chained(entries);
const witness = generateKeyPairSync('ed25519');
const statement = (lines, n) => {
  const words = JSON.stringify({ lines: n, head: hash(lines[n - 1]) });
  return { words, signature: sign(null, words, witness.privateKey) };
};
const whole = () => ({ lines: [...journal], objects: { ...originals }, leftOut: [], signed: [statement(journal, EARLY), statement(journal, LINES)] });

/** What a recipient finds. `head` came another way, and `key` as well. */
const read = ({ lines, objects, leftOut, signed }, { head, key }) => {
  let broken = false;
  let confirmed = 0;
  lines.forEach((line, i) => {
    const { n, prev, entry: one } = JSON.parse(line);
    if (n !== i + 1 || prev !== (i ? hash(lines[i - 1]) : 'start')) broken = true;
    if (one.sha256 && !leftOut.includes(one.id) && hash(objects[one.id] ?? '') !== one.sha256) broken = true;
  });
  if (head && hash(lines.at(-1)) !== head) broken = true;
  if (head) confirmed = lines.length;
  if (key) {
    for (const { words, signature } of signed) {
      const told = JSON.parse(words);
      if (!verify(null, words, key, signature)) broken = true;
      else if (!lines[told.lines - 1] || hash(lines[told.lines - 1]) !== told.head) broken = true;
      else confirmed = Math.max(confirmed, told.lines);
    }
  }
  if (broken) return 'broken';
  return leftOut.length || confirmed < lines.length || !confirmed ? 'cannot tell' : 'holds';
};
const edit = (change) => {
  const one = whole();
  change(one);
  return one;
};
const anew = (from) => chained(entries.map((e, i) => (i + 1 === from ? { said: 'another' } : e)));
const forger = generateKeyPairSync('ed25519');
const forged = (lines, n) => {
  const words = JSON.stringify({ lines: n, head: hash(lines[n - 1]) });
  return { words, signature: sign(null, words, forger.privateKey) };
};
const changes = [
  ['Nothing', 'Nic', whole()],
  ['One original', 'Jeden originál', edit((e) => { e.objects.a2 = 'another contract'; })],
  ['One line', 'Jeden řádek', edit((e) => { e.lines[7] = e.lines[7].replace('statement 8', 'another'); })],
  ['Line 8 and all after it, chained anew', 'Řádek 8 a vše po něm, znovu zřetězené', edit((e) => { e.lines = anew(8); })],
  ['The same, without the signatures', 'Totéž, bez podpisů', edit((e) => { e.lines = anew(8); e.signed = []; })],
  ['The same, signed with another key', 'Totéž, podepsané jiným klíčem', edit((e) => { e.lines = anew(8); e.signed = [forged(e.lines, LINES)]; })],
  ['Line 15 and all after it, only the first signature kept', 'Řádek 15 a vše po něm, zbyl jen první podpis', edit((e) => { e.lines = anew(15); e.signed.pop(); })],
  ['One original left out and named', 'Jeden originál vynechaný a uvedený', edit((e) => { delete e.objects.a3; e.leftOut = ['a3']; })],
];
const CZECH = { holds: 'platí', 'cannot tell': 'nelze poznat', broken: 'porušeno' };
const recipients = [{}, { head: hash(journal.at(-1)) }, { key: witness.publicKey }];
for (const [en, own, one] of changes) {
  const told = recipients.map((r) => read(one, r));
  both(en, `| ${en} | ${told.join(' | ')} |`, `| ${own} | ${told.map((t) => CZECH[t]).join(' | ')} |`);
}
both('where the witness signed', `after lines ${EARLY} and ${LINES}`, `po řádcích ${EARLY} a ${LINES}`);
same('nobody without a reference reads that it holds', changes.every(([, , one]) => read(one, {}) !== 'holds'), 'all');

// 2. The lines after the last signature. A witness signs every k-th line; somebody looks after any line.
const open = (k) => Array.from({ length: k }, (_, i) => i);
for (const k of [1, 5, 20]) {
  const all = open(k);
  const mean = all.reduce((a, b) => a + b, 0) / k;
  same(`every ${k} lines`, mean === (k - 1) / 2, mean);
  both(`a signature every ${k} lines`, `| ${k} | ${mean} | ${k - 1} |`, `| ${k} | ${cs(String(mean))} | ${k - 1} |`);
}

// 3. m witnesses of whom each would sign anything with the chance p, alone or all together with the share b.
const P = 0.1;
const alone = (m) => P ** m;
const shared = (m, b) => b * P + (1 - b) * P ** m;
for (const m of [1, 2, 3]) {
  const cells = [alone(m), shared(m, 0.1), shared(m, 0.5)].map((v) => `${percent(v, 2)} %`).join(' | ');
  both(`${m} witnesses`, `| ${m} | ${cells} |`, `| ${m} | ${cs(cells)} |`);
}
both('the assumed witness', 'with a chance of 10 %', 's pravděpodobností 10 %');
const [free, tied] = [percent(alone(3), 2), percent(shared(3, 0.1), 2)];
both('a common cause', `from ${free} to ${tied} %`, `z ${cs(free)} na ${cs(tied)} %`);
const times = Math.round(shared(3, 0.1) / alone(3));
both('how many times', `${times} times`, `${times}krát`);
/** The share of signatures in which every witness signs anything, counted from a fixed sequence of draws. */
const drawn = (m, b, rounds) => {
  let state = 1;
  const draw = () => { state = (state * 48271) % 2147483647; return state / 2147483647; };
  let bad = 0;
  for (let i = 0; i < rounds; i += 1) {
    if (draw() < b) bad += draw() < P ? 1 : 0;
    else bad += Array.from({ length: m }, draw).every((d) => d < P) ? 1 : 0;
  }
  return bad / rounds;
};
same('draws agree with the equation', Math.abs(drawn(2, 0.5, 400_000) - shared(2, 0.5)) < 0.002, percent(drawn(2, 0.5, 400_000), 2));
if (!text) throw new Error('no paper');

finish();
