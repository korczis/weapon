// The constructed example of the topic weak-evidence, calculated again and compared with the paper: how often a
// stranger's device falls into the window, what a join is then worth, and that the score sees none of it.
// Usage: node docs/experiments/topic-weak-evidence/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/weak-evidence');
const comma = (t) => t.replaceAll('.', ',');
const percent = (p) => `${(p * 100).toFixed(1)} %`;
const CAP = 25;

/** The score of correlation.rs for one maker, or null when nothing joins the two. */
const score = (gap, window, model) => {
  const base = model ? CAP : Math.floor(CAP / 2);
  return gap > window ? null : base - Math.floor((gap * base) / Math.max(window, 1));
};
const vectors = JSON.parse(fs.readFileSync(new URL('../../../tests/lab-vectors.json', import.meta.url), 'utf8')).correlate;
const scored = vectors.filter((v) => typeof v.out === 'number');
same('the score is the one of the shared vectors', scored.length > 0 && scored.every(({ in: i, out }) =>
  score(i.gap, i.window, i.radio_model !== '' && i.radio_model === i.network_model) === out), `${scored.length} vectors`);

// 1. The chance that one of the unrelated devices of the maker is heard within the window on either side.
const chance = (perHour, window) => 1 - Math.exp((-2 * window * perHour) / 3600);
// What a join is worth: a prior that the two belong together, and the chance to hear the right device then.
const [PRIOR, HEARD] = [0.1, 0.9];
const worth = (perHour, window) => {
  const by = chance(perHour, window);
  const joined = HEARD + (1 - HEARD) * by;
  return (PRIOR * joined) / (PRIOR * joined + (1 - PRIOR) * by);
};
const WINDOW = 30;
for (const [n, en, cs] of [[1, 'once an hour', 'jednou za hodinu'], [10, '10 times an hour', '10krát za hodinu'], [60, '60 times an hour', '60krát za hodinu'], [600, '600 times an hour', '600krát za hodinu']]) {
  const row = `${percent(chance(n, WINDOW))} | ${percent(worth(n, WINDOW))} | ${score(6, WINDOW, true)} |`;
  both(`strangers heard ${en}`, `| ${en} | ${row}`, `| ${cs} | ${comma(row)}`);
}

// 2. The same pair, six seconds apart, asked with other windows.
for (const window of [6, 10, 30, 120, 600]) {
  const row = `${score(6, window, true)} | ${percent(chance(10, window))} | ${percent(worth(10, window))} |`;
  both(`a window of ${window} s`, `| ${window} s | ${row}`, `| ${window} s | ${comma(row)}`);
}

// 3. The equation against a fixed sequence of draws: strangers at random times and one scan.
let state = 20270101;
const draw = () => { state = (Math.imul(state, 1664525) + 1013904223) >>> 0; return state / 2 ** 32; };
const DAYS = 40000;
let hit = 0;
for (let day = 0; day < DAYS; day += 1) {
  let t = 0;
  while (t <= 2 * WINDOW) {
    t += (-Math.log(1 - draw()) * 3600) / 10;
    if (t <= 2 * WINDOW) { hit += 1; break; }
  }
}
same('the equation against a sequence of draws', Math.abs(hit / DAYS - chance(10, WINDOW)) < 0.01, `${percent(hit / DAYS)} and ${percent(chance(10, WINDOW))}`);
both('the assumed prior', 'in 10 % of the cases', 'v 10 % případů');
both('heard when it belongs', 'in 90 % of them', 'v 90 % z nich');

finish();
