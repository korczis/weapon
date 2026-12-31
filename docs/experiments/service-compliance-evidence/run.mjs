// The constructed file of services/compliance-evidence, calculated and compared with the paper:
// verdicts per requirement, what the undecided ones leave open, when to capture around a deadline,
// and which alterations of a record show. Usage: node docs/experiments/service-compliance-evidence/run.mjs
import { createHash } from 'node:crypto';
import { example } from '../calculated.shared.mjs';

const { same, both: row, finish } = example(import.meta.url, 'services/compliance-evidence');
const comma = (text) => text.replaceAll('.', ',');
const at = (hours, minutes = 0) => hours * 60 + minutes;
const clock = (t) => `${Math.floor(t / 60)} h${t % 60 ? ` ${t % 60} min` : ''}`;
const [MET, NOT, OPEN] = ['met', 'not met', 'not established'];
const CZECH = { [MET]: 'splněno', [NOT]: 'nesplněno', [OPEN]: 'neprokázáno' };

// 1. The verdicts. Each kind of requirement has its own rule; times are minutes after the notice.
const DEADLINE = at(72);
const rules = {
  /** Must not appear in places that are listed: one find refutes, all read without a find confirm. */
  listed: ({ places, read, found }) => (found ? NOT : read === places ? MET : OPEN),
  /** Must not appear anywhere: one find refutes, nothing confirms. */
  anywhere: ({ found }) => (found ? NOT : OPEN),
  /** Must stand on a named page. */
  present: ({ loaded, there }) => (!loaded ? OPEN : there ? MET : NOT),
  /** Must be gone by the deadline; `up` is the last time it was seen, `gone` the first it was not. */
  deadline: ({ up = -Infinity, gone = Infinity, error }) =>
    (gone + error <= DEADLINE ? MET : up - error > DEADLINE ? NOT : OPEN),
};
const file = [
  ['R1', 'listed', { places: 40, read: 40, found: 1 }],
  ['R2', 'listed', { places: 2, read: 1, found: 0 }, { places: 2, read: 2, found: 0 }],
  ['R3', 'anywhere', { found: 0 }],
  ['R4', 'present', { loaded: true, there: true }],
  ['R5', 'present', { loaded: true, there: false }],
  ['R6', 'present', { loaded: false }, { loaded: true, there: true }],
  ['R7', 'deadline', { up: at(48), gone: at(96), error: 15 }],
  ['R8', 'deadline', { up: at(80), error: 15 }],
  ['R9', 'deadline', { gone: at(71, 54), error: 15 }, { gone: at(71, 54), error: 3 }],
  ['R10', 'listed', { places: 6, read: 6, found: 0 }],
].map(([id, kind, first, second = first]) => ({ id, kind, facts: [first, second], verdicts: [first, second].map(rules[kind]) }));

for (const { id, verdicts } of file) {
  const [a, b] = verdicts;
  const cells = (name) => new RegExp(`^\\| ${id} \\|.*\\| ${name(a)} \\| ${name(b)} \\|$`, 'm');
  const { text } = example(import.meta.url, 'services/compliance-evidence');
  same(`${id} in both languages`, cells((v) => v).test(text) && cells((v) => CZECH[v]).test(text), `${a}, ${b}`);
}
const [one, two, , , , , seven, eight, nine, ten] = file.map((r) => r.facts);
row('the deadline', `${DEADLINE / 60} hours`, `${DEADLINE / 60} hodin`);
row('R1', `${one[0].places} listed pages`, `${one[0].places} vyjmenovaných stránek`);
row('R2', `${two[0].read} of ${two[0].places} catalogues`, `${two[0].read} ze ${two[0].places} katalogů`);
row('R7', `up at ${clock(seven[0].up)}, gone at ${clock(seven[0].gone)}`, `ve ${clock(seven[0].up)} ještě ano, v ${clock(seven[0].gone)} už ne`);
row('R8', `up at ${clock(eight[0].up)}`, `v ${clock(eight[0].up)} ještě ano`);
row('R9', `gone at ${clock(nine[0].gone)}, clock error ${nine[0].error} min, later ${nine[1].error} min`,
  `v ${clock(nine[0].gone)} už ne, chyba hodin ${nine[0].error} min, později ${nine[1].error} min`);
row('R9, the latest moment at first', clock(nine[0].gone + nine[0].error), clock(nine[0].gone + nine[0].error));
row('R9, the latest moment later', clock(nine[1].gone + nine[1].error), clock(nine[1].gone + nine[1].error));
row('R10', `${ten[0].places} listed pages`, `${ten[0].places} vyjmenovaných stránek`);

// 2. What the undecided requirements leave open.
const percent = (a, b) => `${Number((100 * a / b).toFixed(1))} %`;
const pass = [0, 1].map((p) => {
  const count = (verdict, list = file) => list.filter((r) => r.verdicts[p] === verdict).length;
  const [m, f, u, n] = [count(MET), count(NOT), count(OPEN), file.length];
  const late = file.filter((r) => r.kind === 'deadline');
  return {
    m, f, u, n,
    dropped: percent(m, m + f), failed: percent(m, n), kept: percent(m + u, n),
    late: [count(NOT, late), count(NOT, late) + count(OPEN, late)],
  };
});
const cells = (pick) => `| ${pass.map(pick).join(' | ')} |`;
const reading = (en, cs, pick, pickCs = pick) => row(en, `| ${en} ${cells(pick)}`, `| ${cs} ${comma(cells(pickCs))}`);
reading('Met / not met / not established', 'Splněno / nesplněno / neprokázáno', (p) => `${p.m} / ${p.f} / ${p.u}`);
reading('Share met, undecided ones left out', 'Podíl splněných, nerozhodnuté vynechané', (p) => p.dropped);
reading('Share met, undecided ones taken for failures', 'Podíl splněných, nerozhodnuté jako nesplněné', (p) => p.failed);
reading('Share met, undecided ones taken for met', 'Podíl splněných, nerozhodnuté jako splněné', (p) => p.kept);
reading('Bounds by the equation', 'Meze podle rovnice', (p) => `${p.failed} to ${p.kept}`, (p) => `${p.failed} až ${p.kept}`);
reading('Missed deadlines, of three', 'Zmeškané lhůty, ze tří', (p) => `${p.late[0]} to ${p.late[1]}`, (p) => `${p.late[0]} až ${p.late[1]}`);
same('a breach is established in both passes', pass.every((p) => p.f > 0), pass.map((p) => p.f).join());
const better = pass[1];
row('R3 as a closed list, all read', `${100 * (better.m + 1) / better.n} to ${percent(better.m + better.u, better.n)}`,
  `${100 * (better.m + 1) / better.n} až ${percent(better.m + better.u, better.n)}`);

// 3. Captures around a deadline: for each minute at which the content may go, can it be decided?
const WINDOW = at(96);
const undecided = (captures, error) => {
  let open = 0;
  for (let removed = 1; removed <= WINDOW; removed += 1) {
    const up = Math.max(...captures.filter((t) => t < removed));
    const gone = Math.min(...captures.filter((t) => t >= removed));
    const verdict = rules.deadline({ up, gone, error });
    if (verdict === OPEN) open += 1;
    else if ((verdict === MET) !== (removed <= DEADLINE)) throw new Error(`wrong verdict at ${removed}`);
  }
  return open;
};
const daily = [0, 24, 48, 72, 96].map((h) => at(h));
const before = DEADLINE - 15;
const after = DEADLINE + 16;
const span = (t) => (t < 60 ? `${t} min` : clock(t));
for (const [en, cs, captures, error] of [
  ['Every 24 h', 'Každých 24 h', daily, 0],
  ['Every 24 h', 'Každých 24 h', daily, 15],
  ['Every 24 h, shifted by 12 h', 'Každých 24 h, s posunem o 12 h', daily.map((t) => t + at(12)).concat(0), 15],
  [`Every 24 h, and at ${clock(before)} and ${clock(after)}`, `Každých 24 h a k tomu v ${clock(before)} a v ${clock(after)}`, [...daily, before, after], 15],
]) {
  const rest = `| ${error} min | ${span(undecided(captures, error))} |`;
  row(`${en}, error ${error}`, `| ${en} ${rest}`, `| ${cs} ${rest}`);
}
row('the window', `first ${WINDOW / 60} hours`, `prvních ${WINDOW / 60} hodin`);

// 4. A record of twelve entries, chained as the log of weapon is: a number and the hash of the entry before.
const hash = (entry) => createHash('sha256').update(JSON.stringify(entry)).digest('hex');
const chain = (texts) => texts.reduce((log, text) => [...log, { n: log.length + 1, prev: log.length ? hash(log.at(-1)) : null, text }], []);
const whole = (log) => log.every((e, i) => e.n === i + 1 && e.prev === (i ? hash(log[i - 1]) : null));
const texts = Array.from({ length: 12 }, (_, i) => `capture ${i + 1}`);
const log = chain(texts);
const noted = hash(log[8]);
const all = log.map(hash);
const swap = (list, i, value) => list.map((x, k) => (k === i ? value : x));
const holds = (altered, hashes) => whole(altered) && hashes.every((h) => altered.some((e) => hash(e) === h));
const alterations = [
  ['One entry changed', 'Změněná položka', swap(log, 3, { ...log[3], text: 'other' })],
  ['One entry removed', 'Odstraněná položka', log.filter((_, i) => i !== 4)],
  ['One entry inserted', 'Vložená položka', [...log.slice(0, 6), { ...log[6], text: 'other' }, ...log.slice(6)]],
  ['Fourth entry changed, chain computed again', 'Čtvrtá položka změněná, řetěz spočítaný znovu', chain(swap(texts, 3, 'other'))],
  ['Eleventh entry changed, chain computed again', 'Jedenáctá položka změněná, řetěz spočítaný znovu', chain(swap(texts, 10, 'other'))],
  ['Last two entries cut off', 'Uříznuté poslední dvě položky', log.slice(0, 10)],
];
const tally = [0, 0, 0];
for (const [en, cs, altered] of alterations) {
  const shown = [[], [noted], all].map((hashes) => !holds(altered, hashes));
  shown.forEach((s, i) => { tally[i] += s; });
  row(en, `| ${en} | ${shown.map((s) => (s ? 'shown' : 'hidden')).join(' | ')} |`,
    `| ${cs} | ${shown.map((s) => (s ? 'pozná se' : 'nepozná se')).join(' | ')} |`);
}
// What was false when it was written is hashed and noted as faithfully as the truth.
const lie = chain(swap(texts, 3, 'false from the start'));
const quiet = [[], [hash(lie[8])], lie.map(hash)].every((hashes) => holds(lie, hashes));
row('False entry', `| Entry false when it was written | ${Array(3).fill(quiet ? 'hidden' : 'shown').join(' | ')} |`,
  `| Položka nepravdivá už při zápisu | ${Array(3).fill(quiet ? 'nepozná se' : 'pozná se').join(' | ')} |`);
same('of seven alterations: three, four, six', [alterations.length + 1, ...tally].join() === '7,3,4,6', tally.join());

finish();
