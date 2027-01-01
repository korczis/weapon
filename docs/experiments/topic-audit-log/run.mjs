// The constructed example of the topic audit-log, calculated again and compared with the paper: what eight
// changes of one log show to three readers, with real hashes. The rules are those of chain.rs.
// Usage: node docs/experiments/topic-audit-log/run.mjs [--write]
import { createHash } from 'node:crypto';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/audit-log');
const hash = (words) => createHash('sha256').update(words).digest('hex');
const [LINES, SIGNED] = [20, 15];

/** Lines that carry a number and the hash of the line before them, written after those of `log`. */
const write = (log, texts) => {
  const lines = [...log];
  for (const said of texts) {
    lines.push(`${JSON.stringify({ n: lines.length + 1, prev: lines.length ? hash(lines.at(-1)) : undefined, said })}\n`);
  }
  return lines;
};
const texts = Array.from({ length: LINES }, (_, i) => `what happened ${i + 1}`);
const log = write([], texts);
const whole = (lines) => lines.every((line, i) => {
  const { n, prev } = JSON.parse(line);
  return n === i + 1 && prev === (i ? hash(lines[i - 1]) : undefined);
});
const noted = hash(log.at(-1));
const signed = { lines: SIGNED, head: hash(log[SIGNED - 1]), name: hash(log[0]) };

// What three readers find: the chain alone; with the hash of the last line, kept elsewhere; with what a
// witness signed after line 15.
const readers = [
  (lines) => !whole(lines),
  (lines) => !whole(lines) || !lines.some((line) => hash(line) === noted),
  (lines) => !whole(lines) || (lines.length > 0 && hash(lines[0]) === signed.name
    && (lines.length < signed.lines || hash(lines[signed.lines - 1]) !== signed.head)),
];
const other = (at) => texts.map((t, i) => (i === at - 1 ? 'something else' : t));
const swap = (at, line) => log.map((l, i) => (i === at - 1 ? line : l));
const anew = (at) => write(log.slice(0, at - 1), other(at).slice(at - 1));
const edited = (at) => swap(at, log[at - 1].replace('what happened', 'something else'));
same('the log that nobody touched', readers.every((found) => !found(log)), `${LINES} lines`);
for (const [en, cs, lines] of [
  ['line 5 changed', 'změněný řádek 5', edited(5)],
  ['line 5 removed', 'vymazaný řádek 5', log.filter((_, i) => i !== 4)],
  ['a line put in after line 5', 'řádek vložený za řádek 5', [...log.slice(0, 5), write(log.slice(0, 5), ['put in']).at(-1), ...log.slice(5)]],
  ['the last line changed', 'změněný poslední řádek', edited(LINES)],
  ['the last 3 lines cut off', 'uříznuté poslední 3 řádky', log.slice(0, -3)],
  ['the last 8 lines cut off', 'uříznutých posledních 8 řádků', log.slice(0, -8)],
  ['line 5 changed and all after it written anew', 'změněný řádek 5 a vše za ním zapsané znovu', anew(5)],
  ['line 18 changed and all after it written anew', 'změněný řádek 18 a vše za ním zapsané znovu', anew(18)],
  ['everything written anew from line 1', 'vše zapsané znovu od řádku 1', anew(1)],
]) {
  const found = readers.map((r) => r(lines));
  both(en, `| ${en} | ${found.map((f) => (f ? 'shows' : '**hidden**')).join(' | ')} |`,
    `| ${cs} | ${found.map((f) => (f ? 'pozná se' : '**skryté**')).join(' | ')} |`);
}
both('the log of the example', `${LINES} lines`, `${LINES} řádků`);
both('the witness of the example', `after line ${SIGNED}`, `po řádku ${SIGNED}`);

finish();
