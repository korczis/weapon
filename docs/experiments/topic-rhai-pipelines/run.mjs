// The constructed example of the topic rhai-pipelines, calculated again and compared with the paper: how long
// after its time bound a script ends when it starts one program after another and the last one is waited for,
// counted exactly second by second and compared with the equation for a long run.
// Usage: node docs/experiments/topic-rhai-pipelines/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/rhai-pipelines');
const BOUND = 3600;
const grouped = (n) => Math.round(n).toLocaleString('en-US');
const spaced = (n) => grouped(n).replace(',', ' ');

/** Each mix is a list of programs: how long one takes in seconds, and how often it is the next one. */
const MIXES = [
  ['all alike', 'všechny stejné', [[7, 1]]],
  ['all alike, longer', 'všechny stejné, delší', [[61, 1]]],
  ['one in 20 is long', 'jeden z 20 je dlouhý', [[7, 0.95], [613, 0.05]]],
  ['one in 100 is very long', 'jeden ze 100 je velmi dlouhý', [[7, 0.99], [3613, 0.01]]],
];
const mean = (mix, of = (d) => d) => mix.reduce((sum, [d, p]) => sum + of(d) * p, 0);
/** The mean over every course: a new program starts as long as the bound is not reached. */
function late(mix, bound) {
  const after = [];
  for (let left = 1; left <= bound; left++) {
    after[left] = mean(mix, (d) => (d >= left ? d - left : after[left - d]));
  }
  return after[bound];
}
const equation = (mix) => mean(mix, (d) => d * d) / (2 * mean(mix));

both('the bound', `a bound of ${grouped(BOUND)} seconds`, `mez ${spaced(BOUND)} sekund`);
for (const [en, cs, mix] of MIXES) {
  const row = [mean(mix), late(mix, BOUND), equation(mix), Math.max(...mix.map(([d]) => d)) - 1];
  both(en, `| ${en} | ${row.map(grouped).join(' | ')} |`, `| ${cs} | ${row.map(spaced).join(' | ')} |`);
}
// The equation forgets the beginning. Over many bounds the exact count comes to the same, but for the half
// second by which whole seconds differ from time that flows.
const mix = MIXES[2][2];
const far = Array.from({ length: 1000 }, (_, i) => late(mix, 20000 + i)).reduce((a, b) => a + b) / 1000;
same('the equation is the count far from the beginning', Math.abs(far - (equation(mix) - 0.5)) < 0.5, far.toFixed(2));
finish();
