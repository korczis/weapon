// The constructed company of the paper services/due-diligence: which entries may be relied on, and
// between which bounds the share of a person then lies. Calculated in exact fractions and compared
// with the paper. Usage: node docs/experiments/service-due-diligence/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'services/due-diligence');

const gcd = (a, b) => (b ? gcd(b, a % b) : a < 0n ? -a : a);
const f = (n, d = 1n) => {
  const g = gcd(BigInt(n), BigInt(d)) * (BigInt(d) < 0n ? -1n : 1n);
  return { n: BigInt(n) / g, d: BigInt(d) / g };
};
const add = (a, b) => f(a.n * b.d + b.n * a.d, a.d * b.d);
const sub = (a, b) => f(a.n * b.d - b.n * a.d, a.d * b.d);
const mul = (a, b) => f(a.n * b.n, a.d * b.d);
const div = (a, b) => f(a.n * b.d, a.d * b.n);
const compare = (a, b) => Number(sub(a, b).n > 0n) - Number(sub(a, b).n < 0n);
const percent = (a, digits = 1) => (Number(a.n) * 100 / Number(a.d)).toFixed(digits);
const cs = (text) => text.replaceAll('.', ',');

const LIFE = 12;
const LINE = f(25, 100);
const FIRMS = ['T', 'H', 'K'];
// Holder, firm, share in percent, documents, origin, whether the origin is the company itself, and how
// many months before the decision the oldest day lies for which the origin speaks.
const REGISTER = ['register', 'rejstřík'];
const entries = [
  ['H', 'T', 50, 3, REGISTER, false, 1],
  ['K', 'T', 30, 3, REGISTER, false, 1],
  ['M', 'T', 20, 3, REGISTER, false, 1],
  ['N', 'H', 50, 2, REGISTER, false, 3],
  ['K', 'H', 50, 2, REGISTER, false, 3],
  ['H', 'K', 25, 2, ['filed accounts', 'uložená závěrka'], false, 20],
  ['M', 'K', 75, 4, ['the company', 'sama firma'], true, 2],
].map(([holder, firm, share, documents, origin, own, age]) => (
  { holder, firm, share, documents, origin, own, age }));

/** The entries a reading relies on. */
const kept = ({ age, origin, life = LIFE }, list = entries) => list
  .filter((e) => !(origin && e.own) && !(age && e.age > life));

/** The share of a person in T, when what no entry covers belongs to nobody or to that person. */
function solve(list, person, everything) {
  const share = (holder, firm) => list.filter((e) => e.holder === holder && e.firm === firm)
    .reduce((sum, e) => add(sum, f(e.share, 100)), f(0));
  const m = FIRMS.map((i) => {
    const known = list.filter((e) => e.firm === i).reduce((sum, e) => add(sum, f(e.share, 100)), f(0));
    const rest = everything ? sub(f(1), known) : f(0);
    return [...FIRMS.map((j) => sub(f(i === j ? 1 : 0), share(j, i))), add(share(person, i), rest)];
  });
  FIRMS.forEach((_, at) => {
    const pivot = m[at][at];
    m[at] = m[at].map((x) => div(x, pivot));
    m.forEach((line, r) => {
      if (r !== at) m[r] = line.map((x, k) => sub(x, mul(line[at], m[at][k])));
    });
  });
  return m[0][FIRMS.length];
}
const bounds = (list, person) => [false, true].map((everything) => solve(list, person, everything));
/** `strict` asks for more than the line, otherwise the line itself is enough. */
const verdict = ([low, high], strict) => {
  const over = (x) => compare(x, LINE) > (strict ? 0 : -1);
  return over(low) ? 'over' : over(high) ? 'open' : 'not over';
};
const CZECH = { over: 'nad', open: 'otevřené', 'not over': 'není nad' };
const told = ([low, high]) => (compare(low, high) ? [`${percent(low)} to ${percent(high)} %`, `${percent(low)} až ${percent(high)} %`]
  : [`${percent(low)} %`, `${percent(low)} %`]);

// The entries, and what each rule does with them.
for (const e of entries) {
  const why = e.own ? ['out: one origin, the company', 'vyřazený: jediný původ, firma']
    : e.age > LIFE ? ['out: too old', 'vyřazený: příliš starý'] : ['kept', 'platí'];
  const cells = (lang) => `| ${e.share} % | ${e.documents} | ${e.origin[lang]} | ${e.age} | ${why[lang]} |`;
  both(`${e.holder} in ${e.firm}`, `| ${e.holder} in ${e.firm} ${cells(0)}`, `| ${e.holder} v ${e.firm} ${cells(1)}`);
}
for (const firm of FIRMS) {
  const all = entries.filter((e) => e.firm === firm).reduce((sum, e) => sum + e.share, 0);
  same(`the entries of ${firm} cover it`, all === 100, all);
}
const documents = entries.reduce((sum, e) => sum + e.documents, 0);
both('documents', `${documents} documents`, `${documents} dokumentů`);
same('the most documents stand behind the statement of the company',
  entries.every((e) => e.own || e.documents < 4), 4);

// The four readings.
const readings = [
  ['Everything that is said', 'Všechno, co se říká', {}],
  ['Origins judged, age ignored', 'Posouzen původ, stáří ne', { origin: true }],
  ['Age judged, origins ignored', 'Posouzeno stáří, původ ne', { age: true }],
  ['Both judged', 'Posouzeno obojí', { age: true, origin: true }],
];
const row = (label, english, czech, list) => {
  const [m, n] = ['M', 'N'].map((p) => bounds(list, p));
  const cells = (lang) => {
    const word = (b, strict) => (lang ? CZECH[verdict(b, strict)] : verdict(b, strict));
    const text = `| ${told(m)[lang]} | ${word(m, true)} | ${told(n)[lang]} | ${word(n, true)} | ${word(n, false)} |`;
    return lang ? cs(text) : text;
  };
  same(`${label}: M gets one verdict from both lines`, verdict(m, true) === verdict(m, false), verdict(m, true));
  both(label, `| ${english} ${cells(0)}`, `| ${czech} ${cells(1)}`);
};
for (const [en, czech, rules] of readings) row(en, en, czech, kept(rules));
const everything = bounds(entries, 'M');
same('all shares are assigned when all is believed',
  compare(add(everything[0], bounds(entries, 'N')[0]), f(1)) === 0, percent(everything[0]));

const unnamed = percent(bounds(kept({ age: true, origin: true }), 'nobody named')[1]);
both('what somebody nobody named may hold', `up to ${unnamed} %`, `až ${cs(unnamed)} %`);

// What one more document would change.
const believed = kept({ age: true, origin: true });
const entry = (holder, firm, share) => ({ holder, firm, share });
const answers = [
  ['A list confirms both entries of K', 'Seznam potvrdí oba údaje o K', [entry('H', 'K', 25), entry('M', 'K', 75)]],
  ['A list shows M as the only holder of K', 'Seznam uvede jako jediného vlastníka K osobu M', [entry('M', 'K', 100)]],
  ['Only the share of H in K is confirmed', 'Potvrdí se jen podíl H v K', [entry('H', 'K', 25)]],
  ['Only the share of M in K is confirmed', 'Potvrdí se jen podíl M v K', [entry('M', 'K', 75)]],
];
for (const [en, czech, more] of answers) row(en, en, czech, [...believed, ...more]);

// The limit of age is a decision: from which one on is the entry of H in K kept?
const strictly = (life) => verdict(bounds(kept({ age: true, origin: true, life }), 'N'), true);
const first = Array.from({ length: 60 }, (_, at) => at + 1).find((life) => strictly(life) === 'over');
both('the limit that turns the verdict', `${first} months`, `${first} měsíců`);
both('the limit used', `${LIFE} months`, `${LIFE} měsíců`);
both('a limit of two years', 'with 24 months', 's 24 měsíci');
same('and with 24 months it stands', strictly(24) === 'over', strictly(24));
const old = entries.find((e) => e.age > LIFE).age;
for (const years of [2, 5, 10]) {
  const still = `${(Math.exp(-old / (12 * years)) * 100).toFixed(0)} %`;
  both(`unchanged at one change in ${years} years`, still, still);
}
both('the rates', 'two, five or ten years', 'dva roky, za pět nebo za deset let');

// What the rules cannot see: N sold the share in H after the day of the register extract.
const sold = [...entries.filter((e) => !(e.holder === 'N')), entry('X', 'H', 50)];
const truth = solve(sold, 'N', false);
const said = bounds(believed, 'N');
same('the true share lies outside the bounds', compare(truth, said[0]) < 0, `${percent(truth)} < ${percent(said[0])}`);
both('the true share after the sale', `share of N is ${percent(truth, 0)} %`, `podíl osoby N je ${percent(truth, 0)} %`);
both('the line', `${percent(LINE, 0)} % or more`, `${percent(LINE, 0)} % a víc`);

finish();
