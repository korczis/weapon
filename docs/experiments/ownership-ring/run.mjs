// The constructed company of operation-paper-trail, calculated in exact fractions and compared with
// the paper. Usage: node docs/experiments/ownership-ring/run.mjs
import { example } from '../calculated.shared.mjs';

const { same, both: row, finish, text } = example(import.meta.url, 'operation-paper-trail');

const gcd = (a, b) => (b ? gcd(b, a % b) : a < 0n ? -a : a);
const f = (n, d = 1n) => {
  const g = gcd(BigInt(n), BigInt(d)) * (BigInt(d) < 0n ? -1n : 1n);
  return { n: BigInt(n) / g, d: BigInt(d) / g };
};
const add = (a, b) => f(a.n * b.d + b.n * a.d, a.d * b.d);
const mul = (a, b) => f(a.n * b.n, a.d * b.d);
const sub = (a, b) => add(a, f(-b.n, b.d));
const div = (a, b) => f(a.n * b.d, a.d * b.n);
const sum = (list) => list.reduce(add, f(0));
const over = (a, b) => sub(a, b).n > 0n;
const percent = (a, digits) => (Number(a.n) * 100 / Number(a.d)).toFixed(digits);
const holders = (table) => Object.fromEntries(Object.entries(table)
  .map(([firm, held]) => [firm, Object.fromEntries(
    Object.entries(held).map(([who, share]) => [who, f(share, 100)]))]));

const firms = ['A', 'B', 'C'];
const nobody = f(0);
const structure = (pInC) => holders({
  A: { P: 20, B: 50, C: 30 }, B: { P: 10, R: 30, C: 60 }, C: { P: pInC, B: 100 - pInC },
});

/** Effective shares of one person: every firm is one equation, solved together. */
function effective(held, person) {
  const m = firms.map((i) => [
    ...firms.map((j) => sub(f(i === j ? 1 : 0), held[i][j] ?? nobody)), held[i][person] ?? nobody]);
  firms.forEach((_, at) => {
    const pivot = m[at][at];
    m[at] = m[at].map((x) => div(x, pivot));
    m.forEach((line, r) => {
      if (r !== at) m[r] = line.map((x, k) => sub(x, mul(line[at], m[at][k])));
    });
  });
  return m[0][firms.length];
}
/** Chains multiplied and added, each firm passed once. */
const chains = (held, firm, person, seen = []) => sum(Object.entries(held[firm]).map(([who, share]) => {
  if (who === person) return share;
  if (!held[who] || seen.includes(who)) return nobody;
  return mul(share, chains(held, who, person, [...seen, firm]));
}));
/** Votes in A: whoever has over half of the votes of a firm decides for it. */
function votes(held, person) {
  const mine = new Set([person]);
  const count = (firm) => sum(Object.entries(held[firm]).filter(([w]) => mine.has(w)).map(([, s]) => s));
  for (let before = 0; before !== mine.size;) {
    before = mine.size;
    firms.filter((firm) => over(count(firm), f(1, 2))).forEach((firm) => mine.add(firm));
  }
  return { share: count('A'), firms: [...mine].slice(1).sort().join('') };
}

const cs = (text) => text.replaceAll('.', ',');

const held = structure(55);
const people = ['P', 'R'];
for (const [firm, table] of Object.entries(held)) {
  for (const [who, share] of Object.entries(table)) {
    const part = `${percent(share, 0)} %`;
    // The caption of the figure names every holder once: "P holds 20 % of A, 10 % of B".
    const names = (verb, of) => new RegExp(`${who} ${verb} [^;.]*?${part} ${of} ${firm}\\b`).test(text);
    same(`${who} in ${firm}`, names('holds', 'of') && names('má', 'v'), part);
    row(`the share of ${who} in ${firm}`, part, part);
  }
}
for (const who of people) {
  const direct = percent(held.A[who] ?? nobody, 1);
  const cells = `| ${direct} % | ${percent(chains(held, 'A', who), 2)} % `
    + `| ${percent(effective(held, who), 1)} % | ${percent(votes(held, who).share, 0)} % |`;
  row(`person ${who}`, `Person ${who} ${cells}`, `Osoba ${who} ${cs(cells)}`);
  const { n, d } = effective(held, who);
  row(`the exact share of ${who}`, `${n}/${d}`, `${n}/${d}`);
}
const firmsPart = `${percent(add(held.A.B, held.A.C), 1)} %`;
row('companies B and C, directly', `Companies B and C | ${firmsPart}`, `Firmy B a C | ${cs(firmsPart)}`);
same('everything is assigned', percent(sum(people.map((w) => effective(held, w))), 2) === '100.00', '100 %');
const lost = percent(sub(f(1), sum(people.map((w) => chains(held, 'A', w)))), 2);
row('assigned to nobody by the chains', `${lost} %`, `${cs(lost)} %`);
row('the same, shorter', `${Number(lost)} %`, `${cs(String(Number(lost)))} %`);
same('P decides for all three firms', votes(held, 'P').firms === 'ABC', votes(held, 'P').firms);
const line = f(25, 100);
row('the statutory line', `${percent(line, 0)} % line`, `${percent(line, 0)} %`);
row('the votes that P and C have in B', '70 %', '70 %');
same('70 % is their sum', percent(add(held.B.P, held.B.C), 0) === '70', '70 %');
same('R is over 25 % only in the full solution', over(effective(held, 'R'), line)
  && !over(chains(held, 'A', 'R'), line), percent(effective(held, 'R'), 1));
const less = structure(50);
const shifted = percent(effective(less, 'P'), 1);
row('P with 50 % of C', `${shifted} %`, `${cs(shifted)} %`);
same('and P decides for no firm then', votes(less, 'P').firms === '', votes(less, 'P').firms || 'none');

// Per claim: the origin of each document for it and against it, and how many are primary records.
const claims = [
  ['P, B and C', ['register', 'register', 'register'], 0, 1, 'verified', 'ověřeno'],
  ['B and C', ['company', 'company'], 1, 0, 'contradicted', 'v rozporu'],
  ['Revenue', ['company', 'company', 'company'], 0, 0, 'self-reported', 'tvrdí firma'],
  ['insolvent', ['company', 'company'], 1, 0, 'contradicted', 'v rozporu'],
  ['customer', ['paper one', 'paper two'], 0, 0, 'corroborated', 'potvrzeno nezávisle'],
  ['accounts', [], 0, 0, 'searched, not found', 'hledáno, nenalezeno'],
  ['officer', ['register', 'insolvency'], 0, 2, 'verified', 'ověřeno'],
];
const origins = (list) => new Set(list).size;
const state = ([, list, against, primary]) => {
  if (against) return 'v rozporu';
  if (primary) return 'ověřeno';
  if (!list.length) return 'hledáno, nenalezeno';
  return origins(list.filter((o) => o !== 'company')) > 1 ? 'potvrzeno nezávisle' : 'tvrdí firma';
};
claims.forEach((claim) => {
  const [name, list, against, , en, czech] = claim;
  const cells = `| ${list.length} | ${origins(list)} | ${against} |`;
  row(`claim: ${name}`, `${cells} ${en} |`, `${cells} ${czech} |`);
  same(`the state of: ${name}`, state(claim) === czech, state(claim));
});
const documents = claims.reduce((n, [, list, against]) => n + list.length + against, 0);
const counted = claims.filter(([, list]) => list.length > 1);
const kept = counted.filter((c) => ['ověřeno', 'potvrzeno nezávisle'].includes(state(c)));
row('documents', `${documents} documents`, `${documents} dokumentů`);
same('16 documents, 6 pass a count, 3 hold', [documents, counted.length, kept.length].join() === '16,6,3',
  [documents, counted.length, kept.length]);

finish();
