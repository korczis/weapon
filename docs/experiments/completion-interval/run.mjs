// The constructed project of operation-second-opinion, calculated again and compared with the paper.
// Usage: node docs/experiments/completion-interval/run.mjs
import { example } from '../calculated.shared.mjs';

const { same, both: row, finish } = example(import.meta.url, 'operation-second-opinion');
const CLAIM = 82;
const THRESHOLD = 60;
// Weight, steps, then passed and failed steps after each pass.
const items = [
  ['Sign-in and roles', 'Přihlášení a role', 10, 5, [0, 0], [5, 0], [5, 0]],
  ['Order entry', 'Zadávání objednávek', 20, 8, [0, 1], [6, 2], [6, 2]],
  ['Invoices', 'Faktury', 15, 6, [0, 0], [3, 1], [3, 1]],
  ['Data import', 'Import dat', 10, 4, [0, 2], [1, 3], [2, 2]],
  ['Reports', 'Přehledy', 10, 5, [0, 5], [0, 5], [0, 5]],
  ['Payments', 'Platby', 15, 4, [0, 1], [0, 1], [1, 3]],
  ['Administration', 'Administrace', 10, 5, [0, 0], [3, 0], [3, 0]],
  ['Deployment and recovery', 'Nasazení a obnova', 10, 4, [0, 1], [0, 2], [0, 2]],
].map(([en, cs, weight, steps, ...passes]) => ({ en, cs, weight, steps, passes }));

const share = (item, pass) => {
  const [passed, failed] = item.passes[pass];
  return [passed / item.steps, (item.steps - failed) / item.steps];
};
const interval = (list, pass, weights = list.map((i) => i.weight)) => {
  const total = weights.reduce((sum, w) => sum + w, 0);
  return [0, 1].map((side) => list
    .reduce((sum, item, at) => sum + weights[at] * share(item, pass)[side], 0) * 100 / total);
};
/** The highest upper bound when each weight may be halved or doubled on its own. */
const worst = (pass) => Math.max(...Array.from({ length: 2 ** items.length }, (_, mask) =>
  interval(items, pass, items.map((i, at) => (mask >> at & 1 ? i.weight * 2 : i.weight / 2)))[1]));

const cs = (text) => text.replace('.', ',');

for (const item of items) {
  const [passed, failed] = item.passes[2];
  const points = share(item, 2).map((s) => (s * item.weight).toFixed(2));
  const cells = `| ${item.weight} | ${passed} / ${failed} / ${item.steps - passed - failed} |`;
  row(item.en, `| ${item.en} ${cells} ${points.join(' | ')} |`,
    `| ${item.cs} ${cells} ${points.map(cs).join(' | ')} |`);
}
for (const pass of [0, 1, 2]) {
  const [low, high] = interval(items, pass).map((v) => v.toFixed(2));
  const [passed, failed] = [0, 1].map((k) => items.reduce((sum, i) => sum + i.passes[pass][k], 0));
  const steps = items.reduce((sum, i) => sum + i.steps, 0);
  const counts = `| ${passed} / ${failed} / ${steps - passed - failed} |`;
  const top = worst(pass);
  row(`pass ${pass + 1}`, `${counts} ${low} to ${high} % | ${top.toFixed(1)} % |`,
    `${counts} ${cs(low)} až ${cs(high)} % | ${cs(top.toFixed(1))} % |`);
  same(`pass ${pass + 1} refutes the claim`, high < CLAIM, `${high} < ${CLAIM}`);
  same(`pass ${pass + 1}, for every weight`, (top < CLAIM) === (pass > 0), top.toFixed(2));
}
const [low, high] = interval(items, 2);
const open = items.flatMap((i) => Array(i.steps - i.passes[2][0] - i.passes[2][1])
  .fill(i.weight / i.steps));
const lightest = Math.min(...open);
same('one more failed step refutes the threshold', high - lightest < THRESHOLD, high - lightest);
row('the bound after that step', (high - lightest).toFixed(2), cs((high - lightest).toFixed(2)));
const reduced = items.filter((i) => !['Reports', 'Payments'].includes(i.en));
const part = interval(reduced, 2);
const weight = reduced.reduce((sum, i) => sum + i.weight, 0);
row('the reduced scope', `${part[0].toFixed(1)} to ${part[1].toFixed(1)} %`,
  `${cs(part[0].toFixed(1))} až ${cs(part[1].toFixed(1))} %`);
same('one passed step is enough there', part[0] + lightest * 100 / weight > THRESHOLD, part[0]);
const outside = items.filter((i) => share(i, 2)[0] < share(i, 1)[0] || share(i, 2)[1] > share(i, 1)[1]);
same('the correction shows in the row alone', outside.map((i) => i.en).join() === 'Data import'
  && low >= interval(items, 1)[0] && high <= interval(items, 1)[1], outside.map((i) => i.en));
row('the claim', `claims ${CLAIM} %`, `tvrdí ${CLAIM} %`);
row('the threshold', `${THRESHOLD} %`, `${THRESHOLD} %`);
const steps = items.reduce((sum, i) => sum + i.steps, 0);
row('steps', `${steps} acceptance`, `${steps} akceptačních`);
const unknown = open.reduce((sum, points) => sum + points, 0);
row('points of the unverified steps', `${unknown} points`, `${unknown} bodů`);
const [before, after] = [1, 2].map((pass) => share(items[3], pass)[0] * items[3].weight);
row('the corrected row', `${before} points to ${after}`, `${cs(String(before))} bodu na ${after}`);

finish();
