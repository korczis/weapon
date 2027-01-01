// The two constructed rounds of applications/purple-team-exercise: where twelve agreed steps are lost
// between action and reader, how long reading took, and what a detector that sees nothing is credited with.
// Usage: node docs/experiments/application-purple-team-exercise/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'applications/purple-team-exercise');
const cs = (text) => String(text).replaceAll('.', ',');
const percent = (share) => `${(100 * share).toFixed(1)} %`;

// One step is what each round saw of it: 0 not recorded, 1 recorded, 2 alerted, 3 read, and after how
// many minutes. The watch ends after two hours; a step that was not read by then stays open.
const limit = 30;
const watch = 120;
const none = { state: 0 };
const logged = { state: 1 };
const alerted = { state: 2 };
const read = (at) => ({ state: 3, at });
const steps = [
  [read(4), read(3)], [read(6), read(5)], [read(9), read(8)], [read(12), read(11)], [read(19), read(18)],
  [alerted, read(26)], [logged, read(41)], [logged, read(55)], [logged, read(70)],
  [logged, logged], [none, logged], [none, none],
];
const round = (n) => {
  const seen = steps.map((s) => s[n]);
  const times = seen.filter((s) => s.state === 3).map((s) => s.at).sort((a, b) => a - b);
  const reached = (state) => seen.filter((s) => s.state >= state).length;
  return {
    performed: seen.length, recorded: reached(1), alerted: reached(2), read: times.length, times,
    within: times.filter((t) => t <= limit).length,
    mean: times.reduce((a, b) => a + b) / times.length,
    half: times[seen.length / 2 - 1],
  };
};
const [first, second] = [round(0), round(1)];
const row = (en, czech, key, show = (x) => [x, x]) => {
  const cells = [first, second].map((r) => show(typeof key === 'function' ? key(r) : r[key]));
  both(en, `| ${en} | ${cells.map((c) => c[0]).join(' | ')} |`, `| ${czech} | ${cells.map((c) => c[1]).join(' | ')} |`);
};
row('Steps performed', 'Provedené kroky', 'performed');
row('Recorded by a sensor', 'Zapsané senzorem', 'recorded');
row('Alert raised', 'Vyvolaly poplach', 'alerted');
row(`Alert read within ${watch} minutes`, `Poplach přečtený do ${watch} minut`, 'read');
row(`Alert read within ${limit} minutes`, `Poplach přečtený do ${limit} minut`, 'within');
row(`Share of steps read within ${limit} minutes`, `Podíl kroků přečtených do ${limit} minut`,
  (r) => r.within / r.performed, (x) => [percent(x), cs(percent(x))]);
row('Mean time to reading, over the alerts that were read', 'Průměrná doba do přečtení, jen u přečtených poplachů',
  'mean', (x) => [`${x.toFixed(1)} min`, `${cs(x.toFixed(1))} min`]);
row('Time by which half of all steps were read', 'Doba, do které byla přečtená polovina všech kroků',
  'half', (x) => (x ? [`${x} min`, `${x} min`] : ['not reached', 'nedosažena']));
for (const r of [first, second]) {
  const product = (r.recorded / r.performed) * (r.alerted / r.recorded) * (r.within / r.alerted);
  same('the three shares multiply to the whole', Math.abs(product - r.within / r.performed) < 1e-12, percent(product));
}
same('no step was read later than before', steps.every(([a, b]) => a.state < 3 || b.at < a.at), 'five earlier, four new');
same('losses of the first round: 2, 4, 1', [12 - first.recorded, first.recorded - first.alerted, first.alerted - first.within].join() === '2,4,1', 'by stage');
same('losses of the second round: 1, 2, 3', [12 - second.recorded, second.recorded - second.alerted, second.alerted - second.within].join() === '1,2,3', 'by stage');

/** The chance of so many changes all in one direction if either direction were equally likely, both sides. */
const oneWay = (m) => Math.min(1, 2 * 0.5 ** m);
const gained = second.read - first.read;
same('four steps gained, none lost', gained === 4 && second.within - first.within === 1, gained);
both('four are not enough', `a probability of ${oneWay(gained).toFixed(3)}`, `pravděpodobnost ${cs(oneWay(gained).toFixed(3))}`);
both('six would be', `it is ${oneWay(6).toFixed(3)}`, `je to ${cs(oneWay(6).toFixed(3))}`);
same('five would not', oneWay(5) > 0.05 && oneWay(6) < 0.05, oneWay(5));

/** The interval of Wilson for k of n, at 95 %. */
const wilson = (k, n, z = 1.959964) => {
  const [p, d] = [k / n, 1 + z ** 2 / n];
  const half = z * Math.sqrt((p * (1 - p)) / n + z ** 2 / (4 * n * n));
  return [p + z ** 2 / (2 * n) - half, p + z ** 2 / (2 * n) + half].map((x) => Math.round((100 * x) / d));
};
const repeats = 5;
const [few, many] = [wilson(first.within, 12), wilson(first.within * repeats, 12 * repeats)];
both('twelve steps', `${first.within} of 12 gives an interval from ${few[0]} to ${few[1]} %`, `${first.within} z 12 dává interval od ${few[0]} do ${few[1]} %`);
both('sixty runs', `${first.within * repeats} of ${12 * repeats} and an interval from ${many[0]} to ${many[1]} %`,
  `${first.within * repeats} z ${12 * repeats} a interval od ${many[0]} do ${many[1]} %`);

// Unrelated alerts that arrive evenly, and how many steps they would be taken for.
const hosts = 20;
const programs = 10;
const rate = 3;
both('the background', `${rate} unrelated alerts an hour on ${hosts} machines`, `${rate} nesouvisející poplachy za hodinu na ${hosts} strojích`);
for (const [en, czech, fits] of [
  ['Time alone', 'Jen čas', rate],
  ['Time and machine', 'Čas a stroj', rate / hosts],
  ['Time, machine and program', 'Čas, stroj a program', rate / hosts / programs],
]) {
  const chance = 1 - Math.exp((-fits * limit) / 60);
  const cells = [fits, percent(chance), (12 * chance).toFixed(1)];
  both(en, `| ${en} | ${cells.join(' | ')} |`, `| ${czech} | ${cells.map(cs).join(' | ')} |`);
}
const short = 1 - Math.exp((-rate * 5) / 60);
both('a shorter window', `a window of 5 minutes still credits ${(12 * short).toFixed(1)} steps`, `okno 5 minut připíše pořád ${cs((12 * short).toFixed(1))} kroku`);

finish();
