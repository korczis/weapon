// The constructed example of the topic scan-flows, calculated again and compared with the paper: when a flow of
// two steps is done, compared with the same two scans one after the other at the whole rate.
// Usage: node docs/experiments/topic-scan-flows/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/scan-flows');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');
const [RATE, MOST, SLICE] = [100, 256, 60];
/** How many ports each step asks of one address. */
const PORTS = [3, 1000];

/** Where the hosts stand: spread evenly over the range. */
const places = (addresses, hosts) => Array.from({ length: hosts }, (_, i) => ((i + 0.5) * addresses) / hosts);

/** Both scans by hand: the second begins when the first is over, and each has the whole rate. */
const row = (addresses, hosts, { until = Infinity, wait = 0 } = {}) => {
  const all = (addresses * PORTS[0]) / RATE + wait;
  const ends = places(addresses, hosts).map((_, i) => all + ((i + 1) * PORTS[1]) / RATE);
  return { first: ends[0], done: ends.at(-1), looked: ends.filter((t) => t <= until).length };
};

/** A minute of work, or all that waits when less than that would be left: `slice` in steps.rs. */
const slice = (waiting, ports, rate) => {
  const minute = Math.max(1, Math.ceil((rate * SLICE) / ports));
  return Math.floor(waiting / 2) < minute ? waiting : minute;
};

/** The rate of a job that starts, 0 when it has to wait: `lent` in steps.rs. */
const lent = (steps) => {
  const share = Math.floor(RATE / steps.length);
  const free = RATE - steps.reduce((sum, { rate }) => sum + rate, 0);
  const could = steps.filter(({ rate, waits }) => !rate && waits).length;
  return free < share ? 0 : Math.max(share, free - share * (could - 1));
};

/** A flow as flow.rs runs it. After its last probe a job of the first step goes on for `wait` seconds. */
const flow = (addresses, hosts, { until = Infinity, wait = 0 } = {}) => {
  const stand = places(addresses, hosts);
  const jobs = [null, null];
  const [finds, ends] = [[], []];
  let [now, given, taken, done, most, count] = [0, 0, 0, 0, 0, 0];
  for (;;) {
    for (const n of [0, 1]) if (jobs[n]?.end <= now) [done, jobs[n]] = [Math.max(done, jobs[n].end), null];
    const waiting = () => [addresses - given, finds.filter((t) => t <= now).length - taken];
    // A later step starts before an earlier one.
    for (const n of [1, 0]) {
      const steps = waiting().map((left, i) => ({ rate: jobs[i]?.rate ?? 0, waits: left > 0 }));
      const rate = steps[n].waits && !jobs[n] ? lent(steps) : 0;
      if (!rate) continue;
      const left = waiting()[n];
      const alone = n === 1 && !jobs[0] && !steps[0].waits;
      let size = alone ? left : slice(left, PORTS[n], rate);
      if (n === 1) size = Math.min(size, MOST, Math.floor((rate * (until - now)) / PORTS[1]));
      if (size < 1) continue;
      const each = PORTS[n] / rate;
      if (n === 0) {
        finds.push(...stand.filter((at) => at >= given && at < given + size).map((at) => now + (at - given) * each));
        given += size;
      } else {
        for (let i = 1; i <= size; i += 1) ends.push(now + i * each);
        taken += size;
      }
      jobs[n] = { rate, end: now + size * each + (n === 0 ? wait : 0) };
      count += 1;
      most = Math.max(most, jobs.reduce((sum, job) => sum + (job?.rate ?? 0), 0));
    }
    const next = [...jobs.filter(Boolean).map((job) => job.end), ...finds.slice(taken).filter((t) => t > now)];
    if (!next.length || Math.min(...next) > until) break;
    now = Math.min(...next);
  }
  return { first: ends[0], done, looked: ends.length, most, count };
};

const s = (t) => grouped(Math.round(t));
const WAIT = 10;
for (const [en, cs, addresses, hosts] of [
  ['few hosts in a wide range', 'málo strojů v širokém rozsahu', 65_536, 16],
  ['as much to find as to look at', 'stejně práce s hledáním i s pohledem', 65_536, 196],
  ['many hosts in a small range', 'hodně strojů v malém rozsahu', 1024, 64],
]) {
  for (const wait of [0, WAIT]) {
    const [a, b] = [row(addresses, hosts, { wait }), flow(addresses, hosts, { wait })];
    const line = `${grouped(addresses)} | ${hosts} | ${wait} s | ${s(a.first)} s | ${s(b.first)} s | ${s(a.done)} s | ${s(b.done)} s |`;
    both(wait ? '  the same with the wait' : en, `| ${en} | ${line}`, `| ${cs} | ${spaced(line)}`);
    same('  every host is looked at', b.looked === hosts, `${b.count} jobs`);
    same('  the jobs never have more than the rate', b.most === RATE, `${b.most} a second`);
    same('  the flow is not done sooner', b.done >= a.done - 1e-6, `${s(b.done - a.done)} s later`);
    same('  and tells its first host no later', b.first <= a.first + 1e-6, `${s(a.first / b.first)} times`);
  }
}

// Until a step without work lent its share, each had half the rate from the beginning to the end.
const before = (addresses, hosts) => 2 * Math.max(addresses * PORTS[0], hosts * PORTS[1]) / RATE;
both('the first row before steps lent', `this row took ${s(before(65_536, 16))} seconds`,
  `trval tenhle řádek ${spaced(s(before(65_536, 16)))} sekund`);

// The same with a time limit of ten minutes.
const LIMIT = { until: 600 };
const [hand, chained] = [row(1024, 64, LIMIT), flow(1024, 64, LIMIT)];
same('in ten minutes as many as by hand', hand.looked === chained.looked, `${hand.looked} and ${chained.looked}`);
both('in ten minutes', `${hand.looked} of the 64 hosts either way`, `${hand.looked} ze 64 strojů v obou případech`);

finish();
