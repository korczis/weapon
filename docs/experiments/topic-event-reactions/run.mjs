// The constructed example of the topic event-reactions, calculated again and compared with the paper: how often a
// handler that should run once per key does run, when reports repeat and when they come fast.
// Usage: node docs/experiments/topic-event-reactions/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/event-reactions');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');
const [KEYS, WINDOW] = [10_000, 60_000];

/** One handler: the rules of guard.rs for its keys and its rate, and the key of reactor.rs. */
const handler = ({ once = [], limit = 60 }) => {
  let recent = [];
  const seen = new Set();
  return (data, now) => {
    const has = (f) => data !== null && typeof data === 'object' && !Array.isArray(data) && Object.hasOwn(data, f);
    const key = once.length && once.every(has) ? JSON.stringify(once.map((f) => data[f])) : null;
    if (key && seen.has(key)) return 'duplicate';
    recent = recent.filter((t) => now < t + WINDOW);
    if (recent.length >= limit) return 'rate_limited';
    recent.push(now);
    if (key) {
      seen.add(key); // A set keeps the order of its keys, so its first one is the oldest.
      if (seen.size > KEYS) seen.delete(seen.values().next().value);
    }
    return 'run';
  };
};
const vectors = JSON.parse(fs.readFileSync(new URL('../../../tests/lab-vectors.json', import.meta.url), 'utf8')).reactions;
same('the rule is the one of the shared vectors', vectors.every(({ in: i, out }) => {
  const admit = handler({ once: i.once.split(',').map((f) => f.trim()).filter(Boolean), limit: Math.min(i.limit, 60) });
  const fits = (name) => (i.pattern.endsWith('*') ? name.startsWith(i.pattern.slice(0, -1)) : name === i.pattern);
  return i.events.split('\n').every((line, n) => {
    const at = line.indexOf(' ');
    const [name, data] = at < 0 ? [line, '{}'] : [line.slice(0, at), line.slice(at + 1)];
    return (fits(name) ? admit(JSON.parse(data), 0) : 'ignored') === out[n];
  });
}), `${vectors.length} vectors`);

const port = (n) => ({ ip: `host ${Math.floor(n / 4)}`, port: n % 4 });
const count = (admit, all) => {
  const told = { run: 0, duplicate: 0, rate_limited: 0 };
  all.forEach(([data, now]) => { told[admit(data, now)] += 1; });
  return told;
};

// 1. Every port is reported twice, slowly enough for the rate: one round after the other.
for (const ports of [1000, 10_000, 10_001, 20_000]) {
  const all = Array.from({ length: 2 * ports }, (_, n) => [port(n % ports), n * 1001]);
  const told = count(handler({ once: ['ip', 'port'] }), all);
  const row = `| ${[2 * ports, ports, told.run].map(grouped).join(' | ')} |`;
  both(`${grouped(ports)} ports, twice`, row, spaced(row));
}

// 2. Every port is reported once, 300 of them, evenly over some minutes; the handler allows `limit` a minute.
for (const [minutes, limit] of [[1, 5], [1, 60], [10, 5], [10, 60], [60, 5]]) {
  const all = Array.from({ length: 300 }, (_, n) => [port(n), Math.floor((n * minutes * WINDOW) / 300)]);
  const told = count(handler({ once: ['ip', 'port'], limit }), all);
  const row = `| ${minutes} min | ${limit} | ${told.run} | ${told.rate_limited} |`;
  both(`300 ports in ${minutes} min at ${limit}`, row, row);
}

// 3. A field that no event has: no event is then the duplicate of another, and the rate still holds.
const misspelt = (limit) => count(handler({ once: ['ip', 'prot'], limit }), Array.from({ length: 4 }, (_, n) => [{ ip: 'one host', port: n }, 0]));
same('a misspelt field hides no port', misspelt(60).run === 4, '4 of 4');
same('the rate holds for them', misspelt(3).run === 3 && misspelt(3).rate_limited === 1, '3 of 4');
both('the same port as a number and as a text', 'the number `443` and the text `"443"` are two keys', 'číslo `443` a text `"443"` jsou dva klíče');
same('two keys', count(handler({ once: ['port'] }), [[{ port: 443 }, 0], [{ port: '443' }, 0]]).run === 2, '2 firings');

finish();
