// The constructed example of the topic bounded-automation, calculated again and compared with the paper: how
// many firings one event causes when every limit of the reactor holds, by how long a firing takes.
// Usage: node docs/experiments/topic-bounded-automation/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/bounded-automation');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');
const [DEPTH, LIMIT, WINDOW, EMITS, MOST] = [4, 60, 60_000, 20, 500];

/** The rule of guard.rs for the rate: the firings of the last window, and whether one more may run. */
const guard = (limit, window) => {
  const recent = [];
  return (now) => {
    while (recent.length && now >= recent[0] + window) recent.shift();
    if (recent.length >= limit) return false;
    recent.push(now);
    return true;
  };
};
const vectors = JSON.parse(fs.readFileSync(new URL('../../../tests/lab-vectors.json', import.meta.url), 'utf8')).guard;
same('the rule is the one of the shared vectors', vectors.every(({ in: i, out }) => {
  const admit = guard(i.limit, i.window);
  return out.every((runs, n) => admit(n * i.every) === runs);
}), `${vectors.length} vectors`);

/**
 * One event given to one handler that takes every event and emits `emits` more, each firing `ms` long, until
 * `most` were made or refused. The queue is first in, first out, so it is a queue of whole depths; a refused
 * event takes no time.
 */
const cause = (emits, ms, { limit = LIMIT, most = Infinity } = {}) => {
  const admit = guard(limit, WINDOW);
  let [waiting, now, runs, refused, deep, left] = [1, 0, 0, 0, 0, 0];
  for (let depth = 0; waiting > 0; depth += 1) {
    if (depth > DEPTH) {
      deep = waiting;
      break;
    }
    let next = 0;
    for (; waiting > 0; waiting -= 1) {
      if (runs + refused === most) {
        left = waiting + next;
        return { runs, refused, deep, left, seconds: now / 1000 };
      }
      if (admit(now)) {
        [runs, now, next] = [runs + 1, now + ms, next + emits];
      } else refused += 1;
    }
    waiting = next;
  }
  return { runs, refused, deep, left, seconds: now / 1000 };
};

// 1. Depth alone: the sum of the powers.
const sum = (k) => Array.from({ length: DEPTH + 1 }, (_, d) => k ** d).reduce((a, b) => a + b);
for (const k of [1, 2, 5, 20]) {
  same(`${k} emitted, by the sum and by the queue`, cause(k, WINDOW).runs === sum(k), grouped(sum(k)));
  both(`${k} emitted`, `| ${k} | ${grouped(sum(k))} |`, `| ${k} | ${spaced(grouped(sum(k)))} |`);
}

// 2. Depth and rate together, then with the count, by how long a firing takes.
const lasts = (s) => {
  if (s < 60) return [`${s} s`, `${s} s`];
  const [part, unit] = s < 3600 ? [60, 'min'] : [3600, 'h'];
  if (s < 86400 * 3) return [`${(s / part).toFixed(1)} ${unit}`, `${(s / part).toFixed(1).replace('.', ',')} ${unit}`];
  return [`${Math.round(s / 86400)} days`, `${Math.round(s / 86400)} dní`];
};
for (const [ms, en, cs] of [[0, 'no time', 'nic'], [500, '0.5 s', '0,5 s'], [1000, '1 s', '1 s'], [10_000, '10 s', '10 s'], [120_000, '120 s', '120 s']]) {
  const c = cause(EMITS, ms, { most: MOST });
  const [long, dlouho] = lasts(c.seconds);
  const [without, bez] = lasts(cause(EMITS, ms).seconds);
  const row = [c.runs, c.refused, c.left].map(grouped);
  both(`a firing takes ${en}`, `| ${en} | ${row.join(' | ')} | ${long} | ${without} |`, `| ${cs} | ${row.map(spaced).join(' | ')} | ${dlouho} | ${bez} |`);
  // The theorem cascade_counted: the first event and all that were caused are made, refused or left out.
  same(`nothing is lost, ${en}`, 1 + EMITS * c.runs === c.runs + c.refused + c.left && c.deep === 0, grouped(1 + EMITS * c.runs));
}
const slow = cause(EMITS, 1000, { most: MOST });
both('without the count', `${grouped(cause(EMITS, 1000).runs)} firings`, `${spaced(grouped(cause(EMITS, 1000).runs))} spuštění`);
both('two full rounds fit', `1 + ${EMITS} + ${EMITS ** 2} = ${1 + EMITS + EMITS ** 2} firings`, `1 + ${EMITS} + ${EMITS ** 2} = ${1 + EMITS + EMITS ** 2} spuštění`);
same('and so they are not cut', 1 + EMITS + EMITS ** 2 <= MOST, `${MOST}`);
both('lines of the log', `${slow.runs + slow.refused + 1} lines`, `${slow.runs + slow.refused + 1} řádků`);
const [longest, nejdel] = lasts(cause(EMITS, 120_000, { most: MOST }).seconds);
both('the longest', `still take ${longest}ours`, `pořád ${nejdel}odiny`);
both('calls of tools', `${grouped(slow.runs * 20)} calls`, `${spaced(grouped(slow.runs * 20))} volání`);

// 3. The time above which the rate refuses nothing: the window divided by the limit.
for (const [limit, seconds] of [[60, 1], [5, 12]]) {
  const edge = WINDOW / limit;
  same(`limit ${limit}: nothing is refused from ${edge} ms on`, edge === seconds * 1000
    && cause(5, edge, { limit }).refused === 0 && cause(5, edge - 1, { limit }).refused > 0, `${seconds} s`);
}
both('a smaller limit', 'a limit of 5 a minute moves that edge to 12 seconds', 's mezí 5 za minutu se ta hranice posune na 12 sekund');

finish();
