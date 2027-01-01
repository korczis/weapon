// The constructed example of the topic read-only-discovery, calculated again and compared with the paper: how
// many capabilities a list loses when folders in different places have one name, for names that are equally
// common and for names of which few are common, and the equation against a count over all possible trees.
// Usage: node docs/experiments/topic-read-only-discovery/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/read-only-discovery');
const en = (x) => x.toFixed(1);
const cs = (x) => en(x).replace('.', ',');

/** The chance of each of `m` names: all alike, or the i-th one i times rarer than the first. */
const alike = (m) => Array(m).fill(1 / m);
const uneven = (m) => {
  const weights = Array.from({ length: m }, (_, i) => 1 / (i + 1));
  const sum = weights.reduce((a, b) => a + b);
  return weights.map((w) => w / sum);
};
/** Of `n` folders with the same recipe in each, how many entries of the list are lost on average. */
const lost = (n, chances) => n - chances.reduce((kept, p) => kept + 1 - (1 - p) ** n, 0);

// The equation against every way to name a few folders.
function counted(n, chances) {
  let sum = 0;
  const go = (left, seen, chance) => {
    if (!left) { sum += chance * (n - seen.size); return; }
    chances.forEach((p, name) => go(left - 1, new Set(seen).add(name), chance * p));
  };
  go(n, new Set(), 1);
  return sum;
}
const near = (n, chances) => Math.abs(lost(n, chances) - counted(n, chances)) < 1e-12;
same('the equation is the count over all trees',
  [alike, uneven].every((of) => [[2, 3], [4, 3], [5, 4], [6, 5]].every(([n, m]) => near(n, of(m)))), 'four sizes, both sorts of names');

const ROWS = [[5, 100], [20, 100], [100, 100], [5, 1000], [20, 1000], [100, 1000]];
for (const [n, m] of ROWS) {
  const [a, b] = [alike(m), uneven(m)].map((chances) => lost(n, chances));
  const place = (k) => k.toLocaleString('en-US');
  both(`${n} folders, ${m} names`, `| ${n} | ${place(m)} | ${en(a)} | ${en(b)} |`,
    `| ${n} | ${place(m).replace(',', ' ')} | ${cs(a)} | ${cs(b)} |`);
}
const [few, many] = [lost(20, alike(100)), lost(20, uneven(100))];
both('the sentence under the table', `${en(few)} entries of twenty are lost, and ${en(many)} with uneven names`,
  `se ztratí z dvaceti položek ${cs(few)}, u nerovnoměrných jmen ${cs(many)}`);
both('a hundred folders', `loses ${en(lost(100, uneven(1000)))} of them`, `jich ztratí ${cs(lost(100, uneven(1000)))}`);

finish();
