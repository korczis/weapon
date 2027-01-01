// The constructed example of the topic purple-team-detection, calculated again and compared with the paper: what a
// reader of alerts gets from one rule, from a better one, and from two signals that must both agree.
// Usage: node docs/experiments/topic-purple-team-detection/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/purple-team-detection');
const root = new URL('../../../', import.meta.url);

// 0. The names of the lab are those of the probe.
const probe = fs.readFileSync(new URL('demo/detect/weapon-lotl.bt', root), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
const names = [...probe.matchAll(/\$p == "([^"]+)"/g)].map(([, name]) => name);
const lab = JSON.parse(fs.readFileSync(new URL('tests/lab-vectors.json', root), 'utf8')).detect;
same('the lab has the names of the probe', JSON.stringify(names) === JSON.stringify(lab), names.join(', '));

const [STARTS, ATTACKS] = [2000, 0.0005];
/** Alerts a day, the share of them that is real, and how many are read for one that is. */
const day = (caught, mistaken, attacks = ATTACKS) => {
  const [real, empty] = [STARTS * attacks * caught, STARTS * (1 - attacks) * mistaken];
  return { alerts: real + empty, share: real / (real + empty), read: (real + empty) / real };
};
/** Two figures that count, and never an exponent. */
const short = (n) => (n >= 100 ? String(Math.round(n)) : String(Number(n.toPrecision(2))));
const cs = (text) => text.replaceAll('.', ',');
const cells = ({ alerts, share, read }) => `${short(alerts)} | ${short(share * 100)} % | ${short(read)} |`;

// 1. One rule, and what becomes of it when one number changes.
for (const [name, jmeno, caught, mistaken, attacks] of [
  ['the rule of the lab', 'pravidlo z laboratoře', 0.9, 0.02, ATTACKS],
  ['it misses no attack', 'nemine žádný útok', 1, 0.02, ATTACKS],
  ['it catches only half', 'zachytí jen polovinu', 0.5, 0.02, ATTACKS],
  ['a twentieth of the false alarms', 'dvacetina planých poplachů', 0.9, 0.001, ATTACKS],
  ['ten times as many attacks', 'desetkrát víc útoků', 0.9, 0.02, 0.005],
]) {
  const said = `| ${short(caught * 100)} % | ${short(mistaken * 100)} % | ${short(attacks * 10_000)} | ${cells(day(caught, mistaken, attacks))}`;
  both(name, `| ${name} ${said}`, `| ${jmeno} ${cs(said)}`);
}

// 2. The most false alarms a rule may raise if half of its alerts are to be real.
const most = (ATTACKS * 0.9) / (1 - ATTACKS);
both('half of the alerts are real', `${short(most * 100)} % of the normal starts`, `${cs(short(most * 100))} % běžných spuštění`);
same('  the formula gives one half there', Math.abs(day(0.9, most).share - 0.5) < 1e-12, short(day(0.9, most).alerts));

// 3. Two such signals that must both agree. `along` is the share of the first one's false alarms at which the second
// is wrong too; 2 % is what two signals do that have nothing to do with each other. Attacks: 90 % of 90 %.
for (const along of [0.02, 0.1, 0.5, 1]) {
  const said = `| ${short(along * 100)} % | ${cells(day(0.81, 0.02 * along))}`;
  both(`both agree, ${along} of the false alarms shared`, said, cs(said));
}

// 4. One intrusion is more than one start: the chance that a rule sees at least one of them.
const once = (caught, starts) => short((1 - (1 - caught) ** starts) * 100);
both('a modest rule and ten starts', `${once(0.3, 10)} % of intrusions with ten starts`, `${once(0.3, 10)} % průniků o deseti spuštěních`);

finish();
