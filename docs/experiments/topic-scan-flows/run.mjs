// The constructed example of the topic scan-flows, calculated again and compared with the paper: when a flow of
// two steps is done, compared with the same two scans one after the other at the whole rate.
// Usage: node docs/experiments/topic-scan-flows/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/scan-flows');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');
const [RATE, MOST, FIRST, SECOND] = [100, 256, 3, 1000];

/** The times at which the first step finds its hosts, spread evenly over its run. */
const finds = (addresses, hosts, rate) => {
  const all = (addresses * FIRST) / rate;
  return { all, at: Array.from({ length: hosts }, (_, i) => ((i + 0.5) * all) / hosts) };
};

/** Both scans by hand: the second begins when the first is over, and each has the whole rate. */
const row = (addresses, hosts, until = Infinity) => {
  const { all, at } = finds(addresses, hosts, RATE);
  const ends = at.filter((t) => t <= until).map((_, i) => all + ((i + 1) * SECOND) / RATE);
  return { first: ends[0], done: ends.at(-1), looked: ends.filter((t) => t <= until).length };
};

/** A flow: half the rate for each step. When the second is idle it takes the hosts that wait, as in flow.rs. */
const flow = (addresses, hosts, until = Infinity) => {
  const half = RATE / 2;
  const { all, at } = finds(addresses, hosts, half);
  const ends = [];
  let [now, taken, jobs] = [0, 0, 0];
  while (taken < hosts) {
    now = Math.max(now, at[taken]);
    const waiting = at.filter((t) => t <= now).length - taken;
    const batch = Math.min(waiting, MOST, Math.floor((half * (until - now)) / SECOND));
    if (batch < 1) break;
    for (let n = 0; n < batch; n += 1) ends.push((now += SECOND / half));
    [taken, jobs] = [taken + batch, jobs + 1];
  }
  return { first: ends[0], done: Math.max(all, ends.at(-1)), looked: ends.length, jobs };
};

const s = (t) => grouped(Math.round(t));
for (const [en, cs, addresses, hosts] of [
  ['few hosts in a wide range', 'málo strojů v širokém rozsahu', 65_536, 16],
  ['as much to find as to look at', 'stejně práce s hledáním i s pohledem', 65_536, 196],
  ['many hosts in a small range', 'hodně strojů v malém rozsahu', 1024, 64],
]) {
  const [a, b] = [row(addresses, hosts), flow(addresses, hosts)];
  const line = `${grouped(addresses)} | ${hosts} | ${s(a.first)} s | ${s(b.first)} s | ${s(a.done)} s | ${s(b.done)} s |`;
  both(en, `| ${en} | ${line}`, `| ${cs} | ${spaced(line)}`);
  same('  the flow is not done sooner', b.done >= a.done, `${b.jobs} jobs`);
  same('  and tells its first host sooner', b.first < a.first, `${s(a.first / b.first)} times`);
}

// The same with a time limit of ten minutes.
const LIMIT = 600;
const [hand, chained] = [row(1024, 64, LIMIT), flow(1024, 64, LIMIT)];
both('in ten minutes', `${hand.looked} of the 64 hosts one after the other and ${chained.looked} in a flow`,
  `${hand.looked} ze 64 strojů postupně a ${chained.looked} ve flow`);

// The bound: twice the longer part is never less than both together.
let worst = true;
for (let a = 0; a <= 50; a += 1) for (let b = 0; b <= 50; b += 1) worst &&= 2 * Math.max(a, b) >= a + b;
same('2 max(A, B) is never below A + B', worst, '51 times 51 pairs');

finish();
