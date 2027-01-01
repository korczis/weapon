// The constructed records of the paper applications/osint-due-diligence: is the officer of one entry the
// person of another record? Weighs each feature as the paper says and compares every result with both
// languages. Usage: node docs/experiments/application-osint-due-diligence/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'applications/osint-due-diligence');

const POOL = 8_000_000;
const SAME = 0.99;
// How often a feature agrees when both records mean one person (`m`), and in which share of all people it
// agrees by chance (one in `rare`).
const FEATURES = {
  name: { m: 0.95, rare: 2_000 },
  born: { m: 0.98, rare: 20_000 },
  town: { m: 0.8, rare: 100 },
  address: { m: 0.8, rare: 100_000 },
};
const RARE_NAME = { m: 0.95, rare: 200_000 };

/** By what factor a reply of a source changes the odds. Silence and a blank field change nothing. */
const factor = ({ m, rare }, reply) => ({
  yes: m * rare,
  no: (1 - m) / (1 - 1 / rare),
  silent: 1,
})[reply];
const odds = (factors, pool = POOL) => factors.reduce((all, x) => all * x, 1) / (pool - 1);
const chance = (o) => o / (1 + o);
const verdict = (p) => (p >= SAME ? 'same' : p <= 1 - SAME ? 'no link' : 'open');
const CZECH = { same: 'tatáž osoba', 'no link': 'bez spojitosti', open: 'otevřené' };

const cs = (text) => text.replaceAll('.', ',');
const percent = (p) => (p * 100).toFixed(p < 0.01 ? 2 : 1);
const thousands = (n, gap) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, gap);
const en = (n) => thousands(n, ',');
const cz = (n) => thousands(n, ' ');
const bits = (x) => Math.log2(x).toFixed(1).replace('-', '−');

// What each feature weighs.
const words = {
  name: ['Name, a common one', 'Jméno, časté'],
  born: ['Date of birth', 'Datum narození'],
  town: ['Town', 'Obec'],
  address: ['Earlier address', 'Dřívější adresa'],
};
for (const [key, [e, c]] of Object.entries(words)) {
  const { m, rare } = FEATURES[key];
  const [yes, no] = ['yes', 'no'].map((reply) => bits(factor(FEATURES[key], reply)));
  const often = `${Math.round(m * 100)} %`;
  both(`weight of ${key}`, `| ${e} | 1 in ${en(rare)} | ${often} | +${yes} | ${no} |`,
    `| ${c} | 1 ${String(rare).startsWith('1') ? 'ze' : 'z'} ${cz(rare)} | ${often} | +${cs(yes)} | ${cs(no)} |`);
}
both('the days of birth', `20,000 days, about ${(FEATURES.born.rare / 365.25).toFixed(0)} years`,
  `20 000 dní, tedy asi na ${(FEATURES.born.rare / 365.25).toFixed(0)} let`);
both('the pool', `${en(POOL)} people`, `${cz(POOL)} lidí`);
both('what the pool takes off', `${bits(POOL - 1)} bits`, `${cs(bits(POOL - 1))} bitu`);
both('the limits', `${SAME * 100} %`, `${SAME * 100} %`);
both('and the lower one', '1 % or less', 'nejvýš 1 %');
both('a source that shows three entries of ten', `${bits(1 - 0.3)} bits`, `${cs(bits(1 - 0.3))} bitu`);

// The name, the pool, and how many other people fit.
const { name, born, town, address } = FEATURES;
for (const [label, e, c, who] of [['common', 'Common', 'Časté', name], ['rare', 'Rare', 'Vzácné', RARE_NAME]]) {
  for (const pool of [POOL, 500_000]) {
    const others = pool / who.rare;
    const left = String(Number((others / born.rare).toFixed(6)));
    const p = chance(odds([factor(who, 'yes'), factor(born, 'yes')], pool));
    const count = others < 10 ? String(others) : en(others);
    const cells = [en(who.rare), en(pool), count, left, percent(p)];
    const czech = [cz(who.rare), cz(pool), others < 10 ? cs(count) : cz(others), cs(left), cs(percent(p))];
    both(`${label} name, ${pool}`,
      `| ${e}, 1 in ${cells[0]} | ${cells[1]} | ${cells[2]} | ${cells[3]} | ${cells[4]} % |`,
      `| ${c}, 1 z ${czech[0]} | ${czech[1]} | ${czech[2]} | ${czech[3]} | ${czech[4]} % |`);
  }
}
const largest = Math.floor(factor(name, 'yes') * factor(born, 'yes') * (1 - SAME) / SAME) + 1;
const inPool = (pool) => chance(odds([factor(name, 'yes'), factor(born, 'yes')], pool));
same('the largest pool that accepts record 1', inPool(largest) >= SAME && inPool(largest + 1) < SAME, largest);
both('the largest pool', `${en(largest)} people`, `${cz(largest)} lidí`);

// Three records, each read in three ways. `pages` says on how many pages a feature stands, `copied`
// that its value came from the entry it is compared with.
const records = [
  { e: 'Debtor in an insolvency file', c: 'Dlužník v insolvenčním spisu',
    has: { name: { pages: 3 }, born: { pages: 3 }, town: { pages: 1, copied: true } } },
  { e: 'Officer of firm B', c: 'Jednatel firmy B',
    has: { name: { pages: 1 }, born: { pages: 1 }, town: { pages: 1 } } },
  { e: 'Holder of a domain', c: 'Držitel domény', has: { name: { pages: 3 } } },
];
const read = ({ has }, how, more = []) => {
  const factors = Object.entries(has).flatMap(([key, { pages, copied }]) => {
    if (how === 'independent' && copied) return [];
    return Array(how === 'pages' ? pages : 1).fill(factor(FEATURES[key], 'yes'));
  });
  return chance(odds([...factors, ...more]));
};
records.forEach((record, at) => {
  const cells = ['pages', 'once', 'independent'].map((how) => percent(read(record, how)));
  const told = verdict(read(record, 'independent'));
  both(`record ${at + 1}, read three ways`, `| ${at + 1}. ${record.e} | ${cells.join(' % | ')} % | ${told} |`,
    `| ${at + 1}. ${record.c} | ${cs(cells.join(' % | '))} % | ${CZECH[told]} |`);
  const asked = ['silent', 'yes', 'no'].map((reply) => read(record, 'independent', [factor(address, reply)]));
  const row = (lang) => asked.map((p) => {
    const text = `${percent(p)} %, ${verdict(p)}`;
    return lang ? `${cs(percent(p))} %, ${CZECH[verdict(p)]}` : text;
  }).join(' | ');
  both(`record ${at + 1}, the silent source`, `| ${at + 1}. ${record.e} | ${row(0)} |`, `| ${at + 1}. ${record.c} | ${row(1)} |`);
});
same('every page counted makes all three one person',
  records.every((r) => verdict(read(r, 'pages')) === 'same'), 3);

// Where the rule is wrong: a father and a son with one rare name at one address, and no date of birth.
const believed = [factor(RARE_NAME, 'yes'), factor(address, 'yes')];
const said = chance(odds(believed));
same('the rule accepts the relative', verdict(said) === 'same', percent(said));
both('what the rule says of the relative', `${percent(said)} %`, `${cs(percent(said))} %`);
// One other person certainly fits both features; the entry's own person fits them with m · m.
const fair = chance(RARE_NAME.m * address.m / 1);
both('with the relative counted', `${percent(fair)} %`, `${cs(percent(fair))} %`);
const apart = chance(odds([...believed, factor(born, 'no')]));
same('a date that differs stops the acceptance', verdict(apart) === 'open', percent(apart));
both('with a date that differs', `${percent(apart)} %`, `${cs(percent(apart))} %`);
both('the rare name alone', `${POOL / RARE_NAME.rare} other people`, `${POOL / RARE_NAME.rare} dalších lidí`);

finish();
