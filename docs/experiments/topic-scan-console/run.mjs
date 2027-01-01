// The constructed example of the topic scan-console, calculated again and compared with the paper: whether a reader
// who follows a scan can miss a finding and not be told. Every short history is tried, and none is sampled.
// Usage: node docs/experiments/topic-scan-console/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/scan-console');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');

/** One page as a scanner gives it that keeps its last `keeps` events: what was forgotten is told as a number. */
const page = (log, cursor, most, keeps = Infinity) => {
  const first = Math.min(Math.max(cursor, log.length - keeps), Math.max(cursor, log.length));
  const events = log.slice(first, first + most);
  return { events, missed: first - cursor, cursor: first + events.length };
};

// 0. The rule is the one of the shared cases, which Lean and the Rust tests answer as well.
const cases = JSON.parse(fs.readFileSync(new URL('../../../tests/proof-cases.json', import.meta.url), 'utf8')).follow;
same('the rule is the one of the shared cases', cases.every(({ in: i, out }) => {
  const log = Array.from({ length: i.log }, (_, n) => n);
  let cursor = i.cursor;
  const kept = [];
  for (const most of i.pages) {
    const told = page(log, cursor, most);
    kept.push(...told.events);
    cursor = told.cursor;
  }
  return cursor === out.cursor && JSON.stringify(kept) === JSON.stringify(out.kept);
}), `${cases.length} cases`);

// 1. A socket that is lost at any page, and a scanner that forgets: every schedule of a short log.
let [schedules, wrong] = [0, 0];
const KEEPS = 3;
const walk = (length, cursor, kept, missed, steps) => {
  const log = Array.from({ length }, (_, n) => n);
  if (!steps) {
    schedules += 1;
    const last = page(log, cursor, Infinity, KEEPS);
    const all = [...kept, ...last.events];
    const once = new Set(all).size === all.length && all.every((n, i) => !i || all[i - 1] < n);
    if (!once || all.length + missed + last.missed !== length) wrong += 1;
    return;
  }
  for (let grown = 0; grown <= 4; grown += 1) {
    const now = Array.from({ length: length + grown }, (_, n) => n);
    walk(now.length, cursor, kept, missed, steps - 1); // The page was cut, so nothing of it is kept.
    const told = page(now, cursor, 2, KEEPS);
    walk(now.length, told.cursor, [...kept, ...told.events], missed + told.missed, steps - 1);
  }
};
walk(0, 0, [], 0, 6);
both('schedules of a lost socket', `${grouped(schedules)} schedules`, `${spaced(grouped(schedules))} průběhů`);
same('each event is heard once or counted as forgotten', wrong === 0, `${wrong} wrong`);

// 2. The scanner is started again and goes on with the same job in a new log. `r` is a record, `p` is progress.
// The judgement is the one of `end` in jobs.rs. `from` is the cursor with which the last follow began.
const words = (most) => {
  const all = [''];
  for (let i = 0; i < all.length; i += 1) if (all[i].length < most) all.push(`${all[i]}r`, `${all[i]}p`);
  return all;
};
const count = (text) => [...text].filter((c) => c === 'r').length;
const tally = { fresh: { missed: 0, silent: 0 }, resumed: { missed: 0, silent: 0 }, counted: { missed: 0, silent: 0 } };
let shorter = 0;
for (const old of words(4)) {
  for (const anew of words(5)) {
    for (let from = 0; from <= old.length; from += 1) {
      const cursor = old.length;
      const missed = count(anew.slice(0, cursor)); // Numbered below the cursor, so never asked for.
      if (!missed) continue;
      const after = anew.slice(cursor);
      // What stands before `from`: the reader's own count, or every event where it says nothing.
      const few = (before) => before + count(old.slice(from)) + count(after) < count(old) + count(anew);
      const gone = !after && anew.length < cursor;
      const told = few(from) || gone;
      const kind = tally[from ? 'resumed' : 'fresh'];
      kind.missed += 1;
      kind.silent += Number(!told);
      if (from) {
        tally.counted.missed += 1;
        tally.counted.silent += Number(!few(count(old.slice(0, from))) && !gone);
      }
      shorter += Number(!told && anew.length < cursor);
    }
  }
}
const { fresh, resumed, counted } = tally;
both('followed in one piece, then a restart', `| ${grouped(fresh.missed)} | ${grouped(fresh.silent)} |`, `| ${spaced(grouped(fresh.missed))} | ${grouped(fresh.silent)} |`);
both('followed again from a cursor, then a restart', `alone | ${grouped(resumed.missed)} | ${grouped(resumed.silent)} |`, `kurzorem | ${spaced(grouped(resumed.missed))} | ${spaced(grouped(resumed.silent))} |`);
both('the same with the count of the reader', `its count | ${grouped(counted.missed)} | ${grouped(counted.silent)} |`, `svým počtem | ${spaced(grouped(counted.missed))} | ${grouped(counted.silent)} |`);
same('a new log that ends before the cursor is always told', shorter === 0, `${shorter} silent`);

// 3. How much a scanner that keeps 10,000 events has forgotten after a while without a reader.
for (const rate of [10, 100, 1000]) {
  const cells = [10, 60, 600].map((away) => Math.max(0, rate * away - 10_000));
  const row = `| ${[rate, ...cells].map(grouped).join(' | ')} |`;
  both(`${rate} events a second`, row, spaced(row));
}

finish();
