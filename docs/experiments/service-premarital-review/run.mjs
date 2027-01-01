// The constructed couple of premarital-review, calculated again and compared with the paper.
// Usage: node docs/experiments/service-premarital-review/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'services/premarital-review');
const number = (value) => value.toLocaleString('en-US');
const cs = (text) => text.replaceAll('.', ';').replaceAll(',', ' ').replaceAll(';', ',');

// A debt from before the wedding, what the two put aside in a year, and how much an unpaid debt grows.
const [DEBT, SAVED, GROWTH] = [900_000, 240_000, 0.1];
const reach = (years, grows) => Math.min(DEBT * (1 + (grows ? GROWTH * years : 0)), SAVED * years / 2);
for (const years of [1, 3, 5, 10]) {
  const row = `| ${[years, ...[SAVED * years, reach(years, false), reach(years, true), 0].map(number)].join(' | ')} |`;
  both(`after ${years} years`, row, cs(row));
}
both('the debt', `CZK ${number(DEBT)}`, `${cs(number(DEBT))} Kč`);
both('put aside in a year', `CZK ${number(SAVED)}`, `${cs(number(SAVED))} Kč`);
both('reached in the first year', `CZK ${number(reach(1))}`, `${cs(number(reach(1)))} Kč`);
both('the whole debt is reached', `${DEBT / (SAVED / 2)} years`, `${cs(String(DEBT / (SAVED / 2)))} roku`);
both('the growth', `${GROWTH * 100} % of the original sum`, `${GROWTH * 100} % původní částky`);
both('a growing debt after 10 years', `CZK ${number(reach(10, true))}`, `${cs(number(reach(10, true)))} Kč`);
same('that is half of all they have', reach(10, true) === SAVED * 10 / 2, number(SAVED * 10 / 2));

// How likely a debt is that no source shows, from the share q of people who have one and what each source would show.
const [OPEN, CREDIT, ACCOUNTS] = [0.25, 0.7, 0.6];
const left = (q, sources) => {
  const missed = sources.reduce((all, c) => all * (1 - c), q);
  return missed / (1 - q + missed);
};
const percent = (p) => `${(p * 100).toFixed(1)} %`;
const rows = [
  ['nothing', 'ničeho', []],
  ['public registers', 'veřejných rejstříků', [OPEN]],
  ['and accounts, credit registers silent', 'a účtů, úvěrové registry mlčí', [OPEN, 0, ACCOUNTS]],
  ['public and credit registers', 'veřejných i úvěrových registrů', [OPEN, CREDIT]],
  ['all three', 'všech tří', [OPEN, CREDIT, ACCOUNTS]],
];
for (const [en, czech, sources] of rows) {
  const cells = [0.1, 0.3].map((q) => percent(left(q, sources))).join(' | ');
  both(`empty: ${en}`, `| ${en} | ${cells} |`, `| ${czech} | ${cs(cells)} |`);
}
both('the public registers alone', `from 10 % to ${percent(left(0.1, [OPEN]))}`, `z 10 % na ${cs(percent(left(0.1, [OPEN])))}`);
both('what the sources would show', `show ${OPEN * 100} % of such debts, the credit registers that answer only the person ${CREDIT * 100} %, and the statements of accounts ${ACCOUNTS * 100} %`,
  `ukázaly ${OPEN * 100} % takových dluhů, úvěrové registry, které odpoví jen dotyčnému, ${CREDIT * 100} % a výpisy z účtů ${ACCOUNTS * 100} %`);
both('with three in ten', `leave ${percent(left(0.3, [OPEN]))} and all sources ${percent(left(0.3, [OPEN, CREDIT, ACCOUNTS]))}`,
  `nechají veřejné rejstříky ${cs(percent(left(0.3, [OPEN])))} a všechny zdroje ${cs(percent(left(0.3, [OPEN, CREDIT, ACCOUNTS])))}`);
both('when the accounts add nothing', `${percent(left(0.1, [OPEN, CREDIT]))} is the honest number`, `poctivé číslo je ${cs(percent(left(0.1, [OPEN, CREDIT])))}`);
same('a source that sees nothing changes nothing', left(0.1, [0, 0, 0]) === 0.1 / (1 - 0.1 + 0.1), percent(left(0.1, [0])));

finish();
