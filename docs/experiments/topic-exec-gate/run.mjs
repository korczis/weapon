// The constructed example of the topic exec-gate, calculated again and compared with the paper: which states
// of the gate each way to a shell opens, and how far guessing gets against tokens of different kinds.
// Usage: node docs/experiments/topic-exec-gate/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/exec-gate');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');

// 1. Every state of the flag, the configured token and the token shown, and the rule each way asks.
const states = [false, true].flatMap((on) => [false, true].flatMap((set) =>
  ['missing', 'wrong', 'right'].map((shown) => ({ on, set, shown }))));
const proven = (s) => s.on && s.set;
const knows = (s) => proven(s) && s.shown === 'right';
const open = (rule) => states.filter(rule).length;
const vectors = JSON.parse(fs.readFileSync(new URL('../../../tests/lab-vectors.json', import.meta.url), 'utf8')).doors;
same('the rule is the one of the shared vectors', vectors.every(({ in: i, out }) => {
  const s = { on: i.on, set: i.set, shown: i.sent ? 'right' : 'missing' };
  return knows(s) === out.exec && knows(s) === out.sh;
}), `${vectors.length} vectors`);
both('states', `${states.length} states`, `${states.length} stavů`);
for (const [en, cs, rule] of [
  ['`exec` over HTTP or MCP', '`exec` přes HTTP nebo MCP', knows],
  ['`sh()` in a script sent to a server', '`sh()` ve skriptu poslaném serveru', knows],
  ['a word of a recipe that is no plain one, through a server', 'jiné než prosté slovo pro recept, přes server', knows],
  ['`sh()` and such a word in your own terminal', '`sh()` a takové slovo ve vašem terminálu', proven],
  ['`sh()` through a server before F2 was fixed', '`sh()` přes server před opravou F2', proven],
]) {
  both(en, `| ${en} | ${rule === knows ? 'yes' : 'no'} | ${open(rule)} |`, `| ${cs} | ${rule === knows ? 'ano' : 'ne'} | ${open(rule)} |`);
}

// 2. Guessing. A token of L signs drawn evenly from an alphabet of A, and a guesser who never repeats one.
// The bounds are read from the source, so that the paper speaks of the real ones.
const source = (file, name) => Number(fs.readFileSync(new URL(`../../../crates/weapon-core/src/${file}`, import.meta.url), 'utf8')
  .match(new RegExp(`const ${name}: \\w+ = ([\\d_]+);`))[1].replaceAll('_', ''));
const [WRONG, WINDOW, SHORTEST] = [source('secret.rs', 'WRONG'), source('secret.rs', 'WINDOW_MS') / 1000, source('config.rs', 'SHORTEST')];
const [PER_SECOND, DAYS] = [100, 30];
const limited = (WRONG * 86400 * DAYS) / WINDOW;
both('the limited guesser', `${grouped(limited)} in the same ${DAYS} days`, `za stejných ${DAYS} dní ${spaced(grouped(limited))} pokusů`);
both('the shortest token', `Below [${SHORTEST} characters`, `Pod [${SHORTEST} znaků`);
both('its bits', `${SHORTEST} hexadecimal digits hold ${SHORTEST * 4}`, `${SHORTEST} šestnáctkových číslic jich má ${SHORTEST * 4}`);
const tries = PER_SECOND * 86400 * DAYS;
both('the assumed guesser', `${PER_SECOND} guesses a second for ${DAYS} days, which makes ${grouped(tries)} guesses`,
  `${PER_SECOND} pokusů za sekundu po ${DAYS} dní, tedy ${spaced(grouped(tries))} pokusů`);
/** A share in percent: all, a readable number, or that it is below a millionth of one. */
const share = (n, all) => {
  const p = Math.min(1, n / all) * 100;
  if (p >= 100) return '100 %';
  return p < 1e-6 ? 'below 10⁻⁶ %' : `${p.toFixed(Math.max(0, 1 - Math.floor(Math.log10(p))))} %`;
};
const czech = (t) => t.replace('below', 'pod').replace('.', ',');
for (const [en, cs, letters, length] of [
  ['4 digits', '4 číslice', 10, 4],
  ['8 digits', '8 číslic', 10, 8],
  ['8 small letters', '8 malých písmen', 26, 8],
  ['8 letters and digits', '8 písmen a číslic', 62, 8],
  ['32 hexadecimal digits', '32 šestnáctkových číslic', 16, 32],
  ['64 hexadecimal digits', '64 šestnáctkových číslic', 16, 64],
]) {
  const all = letters ** length;
  const [much, little] = [share(tries, all), share(limited, all)];
  both(en, `| ${en} | ${much} | ${little} |`, `| ${cs} | ${czech(much)} | ${czech(little)} |`);
}

// 3. What a comparison that stops at the first difference gives to somebody who reads its time without error.
both('sign by sign', `at most ${16 * 64} guesses`, `nejvýš ${spaced(grouped(16 * 64)).replace('1 024', '1024')} pokusů`);

finish();
