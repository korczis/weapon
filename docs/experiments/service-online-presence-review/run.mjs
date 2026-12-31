// The constructed footprint and the constructed namesakes of online-presence-review, calculated again and
// compared with the paper.
// Usage: node docs/experiments/service-online-presence-review/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'services/online-presence-review');
const N = 8_000_000;
const TARGET = 20;
// One person in so many has the attribute. In the second reading the club is more popular in the town: one in 50 there.
const RARITY = { town: 80, year: 50, club: 250, dog: 400, occupation: 100 };
const CLUB_IN_TOWN = 50;
const PAGES = {
  A: ['town', 'year'],
  B: ['town', 'club'],
  C: ['town', 'dog'],
  D: ['town', 'occupation'],
  E: ['occupation', 'club'],
};
const COPY = ['town', 'club'];

/** How many people of the population fit what is left when the pages of `removed` are gone. */
const fit = (removed, { local = false, copy = false } = {}) => {
  const left = Object.keys(PAGES).filter((p) => !removed.includes(p)).flatMap((p) => PAGES[p]);
  const shown = new Set([...left, ...(copy ? COPY : [])]);
  const rarity = [...shown].reduce((all, a) => all * RARITY[a], 1);
  const together = local && shown.has('club') && shown.has('town');
  return N / (together ? rarity / RARITY.club * CLUB_IN_TOWN : rarity);
};
const round = (value, digits) => Number(value.toPrecision(digits)).toLocaleString('en-US', { maximumFractionDigits: 4 });
const cs = (text) => text.replaceAll('.', ';').replaceAll(',', ' ').replaceAll(';', ',');
const people = (value) => round(value, 3);

const plans = [
  ['none', 'nic', ''], ['C', 'C', 'C'], ['A, C', 'A, C', 'AC'],
  ['A, C, D (own accounts)', 'A, C, D (vlastní účty)', 'ACD'],
  ['B, C, E', 'B, C, E', 'BCE'], ['A, B, C, E', 'A, B, C, E', 'ABCE'],
];
for (const [en, czech, set] of plans) {
  const cells = [fit(set), fit(set, { local: true }), fit(set, { copy: true })].map(people);
  both(`removed: ${en}`, `| ${en} | ${set.length} | ${cells.join(' | ')} |`,
    `| ${czech} | ${set.length} | ${cells.map(cs).join(' | ')} |`);
}

const sets = Array.from({ length: 32 }, (_, mask) => Object.keys(PAGES).filter((_p, i) => mask >> i & 1).join(''));
const enough = (options) => sets.filter((s) => fit(s, options) >= TARGET);
const least = (options) => {
  const found = enough(options);
  const size = Math.min(...found.map((s) => s.length));
  return found.filter((s) => s.length === size).join(' ');
};
same('the smallest plan that is enough', least({}) === 'BCE', least({}));
same('when the club is local', least({ local: true }) === 'AC', least({ local: true }));
same('with a copy nobody saw', least({ copy: true }) === 'ACDE', `"${least({ copy: true })}"`);
const step = (from) => 'ABCDE'.split('').filter((p) => !from.includes(p)).map((p) => [p, fit(from + p) / fit(from)]);
const helps = (from) => step(from).filter(([, gain]) => gain > 1.000001).sort((a, b) => b[1] - a[1]);
same('one at a time, C is first and then A', helps('').map(([p]) => p).join('') === 'CA' && helps('C')[0][0] === 'A', helps('').map((h) => h.join(' ')));
same('after both no single page helps', helps('AC').length === 0, helps('AC').length);
both('gain of C and of A', `times ${Math.round(fit('C') / fit(''))}, and page A, times ${Math.round(fit('A') / fit(''))}`,
  `${Math.round(fit('C') / fit(''))}krát, a stránka A, ${Math.round(fit('A') / fit(''))}krát`);
both('the population', `${N.toLocaleString('en-US')} adults`, `${cs(N.toLocaleString('en-US'))} dospělých`);
both('the target', `at least ${TARGET} people`, `nejméně ${TARGET} lidí`);
const shares = [RARITY.town, RARITY.year, RARITY.club, RARITY.dog, RARITY.occupation];
both('the shares', `one adult in ${shares[0]} lives in the town, one in ${shares[1]} was born in the year, one in ${shares[2]} belongs to the club, one in ${shares[3]} keeps the breed of dog and one in ${shares[4]} has the occupation`,
  `ve městě žije jeden dospělý z ${shares[0]}, v daném roce se narodil jeden z ${shares[1]}, do klubu patří jeden z ${shares[2]}, psa toho plemene má jeden ze ${shares[3]} a povolání jeden ze ${shares[4]}`);
both('the club in the town', `one in ${CLUB_IN_TOWN} of the town's adults`, `jeden z ${CLUB_IN_TOWN} dospělých ve městě`);
same('the club has room in the town', N / RARITY.club > N / RARITY.town / CLUB_IN_TOWN, N / RARITY.town / CLUB_IN_TOWN);

// A profile under a name that n people bear, and the share f of the namesakes who fit its other features.
const right = (n, f) => 1 / (1 + (n - 1) * f);
const percent = (p) => `${(p * 100).toFixed(1)} %`;
const [COMMON, RARE] = [60, 3];
const features = [['the name alone', 'jen jméno', 1], ['and the region', 'a kraj', 10],
  ['and the decade of birth', 'a desetiletí narození', 5], ['and the occupation', 'a povolání', 20]];
let f = 1;
for (const [en, czech, rarity] of features) {
  f /= rarity;
  const others = ((COMMON - 1) * f).toFixed(2);
  const cells = [others, percent(right(COMMON, f)), percent(right(RARE, f))];
  both(`agrees: ${en}`, `| ${en} | ${cells.join(' | ')} |`, `| ${czech} | ${cells.map(cs).join(' | ')} |`);
}
both('the bearers', `borne by ${COMMON} people`, `které nosí ${COMMON} lidí`);
both('the rare name', `borne by ${RARE} people`, `které nosí ${RARE} lidé`);
both('the features', `one namesake in ${features[1][2]} lives in the region, one in ${features[2][2]} was born in the decade and one in ${features[3][2]} has the occupation`,
  `v kraji žije jeden jmenovec z ${features[1][2]}, v daném desetiletí se narodil jeden z ${features[2][2]} a povolání má jeden z ${features[3][2]}`);
const region = right(COMMON, 1 / 10);
both('wrong with the region', `wrong in ${percent(1 - region)} of such cases`, `v ${cs(percent(1 - region))} takových případů se splete`);
const decade = 1 / 50;
both('twice the namesakes', `from ${percent(right(COMMON, decade))} to ${percent(right(2 * COMMON, decade))}`,
  `ze ${cs(percent(right(COMMON, decade)))} na ${cs(percent(right(2 * COMMON, decade)))}`);

finish();
