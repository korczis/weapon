// The constructed year of releases of applications/control-assurance-review: what a sample of the
// recorded ones allows to say, which selection meets which fault, and what two snapshots miss.
// Usage: node docs/experiments/application-control-assurance-review/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'applications/control-assurance-review');
const cs = (text) => text.replaceAll('.', ',');
const percent = (part, of = 1) => `${((100 * part) / of).toFixed(1)} %`;

// The truth of the year. A place in the list is the number of the release; each month has thirty.
const recorded = 360;
const unrecorded = 40;
const all = recorded + unrecorded;
const month = recorded / 12;
const inRow = Array.from({ length: 12 }, (_, i) => 6 * month + 1 + i);
const monthEnds = Array.from({ length: 12 }, (_, i) => (i + 1) * month);
const sample = 60;

/** The chance that a random sample of n from a list of N with D deviations holds none, or i of them. */
const logs = [0];
for (let i = 1; i <= recorded; i += 1) logs[i] = logs[i - 1] + Math.log(i);
const choose = (n, k) => (k < 0 || k > n ? -Infinity : logs[n] - logs[k] - logs[n - k]);
const chance = (N, D, n, i) => Math.exp(choose(D, i) + choose(N - D, n - i) - choose(N, n));
const atMost = (N, D, n, k) => Array.from({ length: k + 1 }, (_, i) => chance(N, D, n, i)).reduce((a, b) => a + b);

/** The most deviations in the list under which k or fewer in the sample are not rarer than one in twenty. */
const most = (N, n, k) => {
  let D = k;
  while (D < N && atMost(N, D + 1, n, k) >= 0.05) D += 1;
  return D;
};

both('the releases', `${all} releases, of which ${recorded} are in the log of the release tool`,
  `${all} vydání a ${recorded} z nich je v logu nástroje pro vydávání`);
both('the rest', `The other ${unrecorded} went out`, `Zbylých ${unrecorded} vyšlo`);

const row = (en, czech, n, k, bound) => both(`${en}, ${k} found`,
  `| ${en} | ${n} | ${k} | ${percent(bound, recorded)} | ${percent(bound + unrecorded, all)} |`,
  `| ${czech} | ${n} | ${k} | ${cs(percent(bound, recorded))} | ${cs(percent(bound + unrecorded, all))} |`);
row('Random sample', 'Náhodný vzorek', 25, 0, most(recorded, 25, 0));
row('Random sample, the one drawn', 'Náhodný vzorek, ten vylosovaný', sample, 0, most(recorded, sample, 0));
row('Random sample', 'Náhodný vzorek', sample, 1, most(recorded, sample, 1));
row('Every recorded release', 'Všechna zapsaná vydání', recorded, inRow.length, inRow.length);
const bound = most(recorded, sample, 0);
both('the bound of the sample', `at most ${bound} of the ${recorded}`, `nejvýš ${bound} z ${recorded}`);
same('the bound holds for the recorded ones', bound >= inRow.length && bound / recorded < 0.05, bound);
both('the tolerable rate, a choice', 'which is below the tolerable rate of 5 %', 'což je pod přípustnou mírou 5 %');
both('the confidence', 'at 95 % confidence for the samples', 'u vzorků se spolehlivostí 95 %');
same('one more would be too rare', atMost(recorded, bound + 1, sample, 0) < 0.05, atMost(recorded, bound + 1, sample, 0).toFixed(4));
const truth = percent(inRow.length + unrecorded, all);
both('the truth of all', `${inRow.length + unrecorded} of ${all}, or ${truth}`, `${inRow.length + unrecorded} ze ${all}, tedy ${cs(truth)}`);
const luck = atMost(recorded, inRow.length, sample, 0);
both('the sample was lucky', `in ${percent(luck)} of such samples`, `v ${cs(percent(luck))} takových vzorků`);

// The chance that a selection holds at least one deviation, for two patterns of twelve.
const random = (at) => 1 - atMost(recorded, at.length, sample, 0);
const monthly = (at) => 1 - monthEnds.map((end) => at.filter((p) => p > end - month && p <= end).length)
  .reduce((none, D) => none * atMost(month, D, sample / 12, 0), 1);
const step = recorded / sample;
const everySixth = (at) => Array.from({ length: step }, (_, s) => at.some((p) => p % step === s)).filter(Boolean).length / step;
const newest = (at) => Number(at.some((p) => p > recorded - sample));
for (const [en, czech, design] of [
  ['Random from the whole list', 'Náhodně z celého seznamu', random],
  ['Five at random from each month', 'Pět náhodně z každého měsíce', monthly],
  ['Every sixth, from a random start', 'Každé šesté od náhodného začátku', everySixth],
  ['The last sixty', 'Posledních šedesát', newest],
]) {
  const cells = [inRow, monthEnds].map((at) => percent(design(at)));
  both(en, `| ${en} | ${cells.join(' | ')} |`, `| ${czech} | ${cells.map(cs).join(' | ')} |`);
}

// A fault of so many days is missed when it lies wholly between two snapshots.
const days = 14;
const missed = (between) => `${Math.round(100 * Math.max(0, 1 - days / between))} %`;
both('snapshots', `A fault of ${days} days is missed by yearly snapshots in ${missed(365)} of its possible positions, by quarterly ones in ${missed(91)} and by monthly ones in ${missed(30)}`,
  `Poruchu dlouhou ${days} dní minou roční snímky v ${missed(365)} možných poloh, čtvrtletní v ${missed(91)} a měsíční v ${missed(30)}`);
same('weekly ones miss none', missed(7) === '0 %', missed(7));

finish();
