// The constructed example of the service supplier-vetting, calculated again and compared with the paper:
// what four checks of one statement are worth, three scored suppliers and a repeated reading.
// Usage: node docs/experiments/service-supplier-vetting/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish, text } = example(import.meta.url, 'services/supplier-vetting');
const cs = (t) => t.replace('.', ',');
const units = (v) => Math.abs(v).toFixed(2);

// 1. The value of a check: how much the lowest expected cost falls when its result is seen first.
const FALSE = 0.1; // the chance that the statement is false
const SAFEGUARD = { cost: 12, left: 0.2 };
const ordinary = { loss: 100, leave: 20 };
const replaced = { loss: 8, leave: 2 };
const alone = { loss: 100, leave: 1000 };
/** The lowest cost of an action, weighted by the chances of "false" and "true" that are left. */
const lowest = (bad, good, { loss, leave }, safeguard = true) => Math.min(
  bad * loss,
  (bad + good) * leave,
  ...(safeguard ? [(bad + good) * SAFEGUARD.cost + bad * SAFEGUARD.left * loss] : []),
);
/** A check warns with the chance `hit` when the statement is false, and `slip` when it is true. */
const value = (checks, at, chance = FALSE, safeguard = true) => {
  let after = 0;
  for (let results = 0; results < 2 ** checks.length; results += 1) {
    let [bad, good] = [chance, 1 - chance];
    checks.forEach(({ hit, slip }, i) => {
      const warns = results >> i & 1;
      bad *= warns ? hit : 1 - hit;
      good *= warns ? slip : 1 - slip;
    });
    after += lowest(bad, good, at, safeguard);
  }
  return lowest(chance, 1 - chance, at, safeguard) - after;
};
const seal = { en: 'Seal issued on request', cs: 'Pečeť vydávaná na požádání', hit: 0.1, slip: 0.4, cost: 0.1 };
const answer = { en: 'Answer in the questionnaire', cs: 'Odpověď v dotazníku', hit: 0.1, slip: 0.05, cost: 0.2 };
const certificate = { en: 'Certificate, scope read', cs: 'Certifikát, přečtený rozsah', hit: 0.5, slip: 0.1, cost: 1 };
const restore = { en: 'Restore before a witness', cs: 'Obnova před svědkem', hit: 0.9, slip: 0.05, cost: 3 };
const checks = [seal, answer, certificate, restore];
for (const c of checks) {
  const share = [c.hit, c.slip].map((v) => `${Math.round(v * 100)} %`);
  const cells = [...share, String(c.cost), ...[ordinary, replaced, alone].map((at) => units(value([c], at)))].join(' | ');
  both(c.en, `| ${c.en} | ${cells} |`, `| ${c.cs} | ${cells.replaceAll('.', ',')} |`);
  same('  no check pays where replacing is easy', value([c], replaced) < c.cost, units(value([c], replaced)));
  same('  nor is one worth anything without a way out', Math.abs(value([c], alone, FALSE, false)) < 1e-9, '0');
}
both('the assumed chance', 'a chance of 10 % that this is false', 'pravděpodobností 10 % to není pravda');
both('costs, ordinary', 'costs 100 units and going elsewhere costs 20', 'tvrzení 100 jednotek a odchod jinam 20');
both('costs, safeguard', 'costs 12 units and leaves a fifth', 'stojí 12 jednotek a ponechá pětinu');
both('costs, replaced', 'costs 8 units and leaving costs 2', 'tvrzení 8 jednotek a odchod 2');
both('costs, alone', 'leaving costs 1,000 units', 'odchod 1 000 jednotek');
const [withSeal, without] = [FALSE * (1 - seal.hit), (1 - FALSE) * (1 - seal.slip)];
const sealed = (withSeal * 100 / (withSeal + without)).toFixed(1);
both('false, given the seal', `is ${sealed} %, higher`, `je pravděpodobnost nepravdivého tvrzení ${cs(sealed)} %, tedy vyšší`);
const v = (list, at = ordinary, chance = FALSE) => units(value(list, at, chance));
both('the answer', `worth ${v([answer])} units and costs ${answer.cost}`, `hodnotu ${cs(v([answer]))} jednotky a stojí ${cs(String(answer.cost))}`);
both('the certificate', `${v([certificate])} units for ${certificate.cost}.`, `${cs(v([certificate]))} jednotky za ${certificate.cost}.`);
both('the restore', `${v([restore])} units for ${restore.cost}.`, `${cs(v([restore]))} jednotky za ${restore.cost}.`);
both('certificate and restore', `Together they are worth ${v([certificate, restore])} units`, `Dohromady mají hodnotu ${cs(v([certificate, restore]))} jednotky`);
const added = units(value([certificate], ordinary) + value([restore], ordinary));
const certain = String(Math.round(value([{ hit: 1, slip: 0 }], ordinary)));
both('added up, and certainty', `add up to ${added}, more than certainty itself, which is worth ${certain}.`, `hodnot je ${cs(added)}, víc než úplná jistota, která má hodnotu ${certain}.`);
same('the restore is worth more than the other three', value([restore], ordinary) > value([seal, answer, certificate], ordinary), v([seal, answer, certificate]));
both('without a safeguard', 'then worth 0, because', 'kontrola hodnotu 0, protože');
both('with a safeguard', `restore is worth ${v([restore], alone)}.`, `obnova hodnotu ${cs(v([restore], alone))}.`);
const pays = Array.from({ length: 99 }, (_, i) => i + 1).filter((p) => value([restore], ordinary, p / 100) > restore.cost);
same('  without a gap', pays.at(-1) - pays[0] + 1 === pays.length, `${pays.length} steps`);
both('the restore pays', `between ${pays[0]} and ${pays.at(-1)} %`, `mezi ${pays[0]} a ${pays.at(-1)} %`);
both('at one per cent', `At 1 % it is worth ${v([restore], ordinary, 0.01)} units`, `Při 1 % má hodnotu ${cs(v([restore], ordinary, 0.01))} jednotky`);

// 2. Three suppliers: the weighted sum beside the must-pass list.
const criteria = [
  ['Quality of service', 'Kvalita služby', 30, 95, 75, 80],
  ['Price', 'Cena', 25, 90, 70, 85],
  ['Financial health', 'Finanční zdraví', 20, 90, 75, 70],
  ['Security practice', 'Bezpečnostní praxe', 15, 90, 70, 75],
  ['Recovery', 'Obnova', 10, 0, 80, 65],
];
const conditions = [
  ['restore witnessed', 'obnova před svědkem', 'no', 'yes', 'yes'],
  ['owner established', 'zjištěný vlastník', 'yes', 'yes', 'unknown'],
];
const czech = { no: 'ne', yes: 'ano', unknown: 'nevíme' };
const weights = criteria.map((c) => c[2]);
const total = (w, who) => criteria.reduce((sum, c, i) => sum + w[i] * c[3 + who], 0) / w.reduce((a, b) => a + b);
const sums = (w) => [0, 1, 2].map((who) => total(w, who));
const first = (list) => list.indexOf(Math.max(...list));
for (const [en, own, w, ...points] of criteria) both(en, `| ${en} | ${w} % | ${points.join(' | ')} |`, `| ${own} | ${w} % | ${points.join(' | ')} |`);
const [a, b, c] = sums(weights).map((s) => s.toFixed(1));
both('weighted sums', `| **Weighted sum** | | ${a} | ${b} | ${c} |`, `| **Vážený součet** | | ${[a, b, c].map(cs).join(' | ')} |`);
for (const [en, own, ...values] of conditions) {
  same(en, text.includes(`| Must pass: ${en} | | ${values.join(' | ')} |`)
    && text.includes(`| Nezbytné: ${own} | | ${values.map((x) => czech[x]).join(' | ')} |`), values.join(', '));
}
const results = [0, 1, 2].map((who) => conditions.map((x) => x[2 + who]))
  .map((x) => (x.includes('no') ? 'do not sign' : x.includes('unknown') ? 'ask first' : 'may be signed'));
same('the results of the list', text.includes(`| **Result** | | ${results.join(' | ')} |`), results.join(', '));
both('the highest sum fails', `Supplier A leads with ${a} points`, `Dodavatel A vede s ${cs(a)} bodu`);
same('A has the highest sum and fails', first(sums(weights)) === 0 && results[0] === 'do not sign', a);
same('C, once answered, is ahead of B', Number(c) > Number(b), `${c} > ${b}`);
const light = weights.at(-1);
both('what the missing recovery costs', `costs at most ${light} points`, `stojí nejvýš ${light} bodů`);
both('the threshold a sum would need', `above ${100 - light} points`, `nad ${100 - light} bodů`);
same('nobody gets there', Math.max(...sums(weights)) < 100 - light, a);
const equal = sums(weights.map(() => 1)).map((s) => s.toFixed(1));
both('equal weights', `C has ${equal[2]} points, B ${equal[1]} and A ${equal[0]}`, `C má ${cs(equal[2])} bodu, B ${cs(equal[1])} a A ${cs(equal[0])}`);
const ahead = [0, 0, 0];
for (let mask = 0; mask < 2 ** weights.length; mask += 1) {
  const list = sums(weights.map((w, i) => (mask >> i & 1 ? w * 2 : w / 2)));
  same('  one leader', list.filter((s) => s === Math.max(...list)).length === 1, 'ABC'[first(list)]);
  ahead[first(list)] += 1;
}
both('weights halved or doubled', `there are ${2 ** weights.length} combinations. A leads in ${ahead[0]} of them, C in ${ahead[2]} and B in ${ahead[1]}.`,
  `vznikne ${2 ** weights.length} kombinací. A vede ve ${ahead[0]} z nich, C ve ${ahead[2]} a B ve ${ahead[1]}.`);
both('the scale', 'from 0 to 100, times', 'od 0 do 100, vynásobené');

// 3. The second reading: only what changed and what did not answer is told.
const readings = [
  ['Registered owner', 'Zapsaný vlastník', 'person P', 'person Q'],
  ['Insolvency register', 'Insolvenční rejstřík', 'nothing found', 'nothing found'],
  ['Sanctions list', 'Seznam sankcí', 'nothing found', 'nothing found'],
  ['Accounts filed', 'Podané závěrky', 'yes', 'no answer'],
  ['Restore before a witness', 'Obnova před svědkem', 'yes', 'yes'],
  ['Return of data in the contract', 'Vrácení dat ve smlouvě', 'yes', 'yes'],
  ['Holder of the domain', 'Držitel domény', 'supplier B', 'supplier B'],
  ['Open ports of 192.0.2.10', 'Otevřené porty 192.0.2.10', '80, 443', '443'],
];
const words = { 'person P': 'osoba P', 'person Q': 'osoba Q', 'nothing found': 'nic nenalezeno', yes: 'ano',
  'no answer': 'bez odpovědi', 'supplier B': 'dodavatel B', changed: 'změna', unanswered: 'nezodpovězeno' };
const inCzech = (x) => words[x] ?? x;
const told = readings.map(([, , before, after]) =>
  (after === 'no answer' ? 'unanswered' : after === before ? '–' : 'changed'));
readings.forEach(([en, own, ...pair], i) => same(en, text.includes(`| ${en} | ${pair.join(' | ')} | ${told[i]} |`)
  && text.includes(`| ${own} | ${[...pair, told[i]].map(inCzech).join(' | ')} |`), told[i]));
const count = (what) => told.filter((t) => t === what).length;
same('eight checks: two changed, one unanswered, five the same',
  [told.length, count('changed'), count('unanswered'), count('–')].join() === '8,2,1,5', told.join(' '));
same('the first reading and the report give the second', readings.every(([, , before, after], i) =>
  (told[i] === '–' ? before : after) === after), 'all');

// Where it fails: a slow decline, compared with the reading before and with the one at the signature.
const health = [75, 71, 67, 63, 59];
const LEAST = 5;
same('the decline starts at the points of B', health[0] === criteria[2][4], health[0]);
both('the decline', `from ${health[0]} points to ${health.slice(1, -1).join(', ')} and ${health.at(-1)}`, `ze ${health[0]} bodů na ${health.slice(1, -1).join(', ')} a ${health.at(-1)}`);
both('what is reported', `at least ${LEAST} points`, `aspoň o ${LEAST} bodů`);
const steps = health.slice(1).map((h, i) => health[i] - h);
same('no step is reported', steps.every((s) => s < LEAST), steps.join());
both('one step', `each step is ${steps[0]} points`, `je každý krok ${steps[0]} body`);
const seen = health.findIndex((h) => health[0] - h >= LEAST);
same('against the signature the second step is', seen === 2, seen);
both('the fall it shows', `a fall of ${health[0] - health[seen]} points`, `pokles o ${health[0] - health[seen]} bodů`);

finish();
