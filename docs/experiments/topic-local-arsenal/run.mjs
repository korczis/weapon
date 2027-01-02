// The constructed example of the topic local-arsenal, calculated again and compared with the paper: how many
// opening packets of TCP leave per second when a program counts connections and the system repeats the first
// packet of each that gets no answer. Every packet is counted in a minute of a long run, and the count is
// compared with the equation.
// Usage: node docs/experiments/topic-local-arsenal/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/local-arsenal');
const RATE = 100;
const MINUTE = 60;
/** The program gives up on a connection after so many seconds. */
const HELD = [0.5, 1.5, 4, 8];
/** So many of ten ports give no answer. */
const SILENT = [0, 5, 9, 10];

/** When the system repeats: after one second, and each further wait is twice the last one. */
function repeats(held) {
  const times = [];
  for (let wait = 1, at = 1; at <= held; wait *= 2, at += wait) times.push(at);
  return times;
}

/** The packets of one minute, far enough from the beginning that the oldest connections are over. */
function counted(held, silent) {
  const from = 20;
  let packets = 0;
  for (let i = 0; i < (from + MINUTE) * RATE; i++) {
    const start = i / RATE;
    const sent = [start, ...(i % 10 < silent ? repeats(held).map((after) => start + after) : [])];
    packets += sent.filter((at) => at >= from && at < from + MINUTE).length;
  }
  return packets / MINUTE;
}
const equation = (held, silent) => RATE * (1 + (silent / 10) * Math.floor(Math.log2(held + 1)));

both('the rate', `a rate of ${RATE} connections per second`, `rychlostí ${RATE} spojení za sekundu`);
for (const held of HELD) {
  const row = SILENT.map((silent) => {
    const exact = counted(held, silent);
    same(`held ${held} s, ${silent} of ten silent`, Math.abs(exact - equation(held, silent)) < 1e-9, exact);
    return Math.round(exact);
  });
  both(`held ${held} s`, `| ${held} | ${row.join(' | ')} |`, `| ${String(held).replace('.', ',')} | ${row.join(' | ')} |`);
}
finish();
