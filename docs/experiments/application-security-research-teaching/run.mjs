// The constructed example of the application security-research-teaching, calculated again and compared with
// the paper: who passes a course by copying, and what four sets of tests notice in a small gate.
// Usage: node docs/experiments/application-security-research-teaching/run.mjs [--write]
import { example } from '../calculated.shared.mjs';
import { all, correct, faults, noticed, passes, sets } from './gate.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'applications/security-research-teaching');
const cs = (t) => String(t).replace(/(\d)\.(?=\d)/g, '$1,');
/** The same phrase in both languages, with numbers written as each language writes them. */
const told = (label, en, own) => both(label, en, cs(own));
const percent = (v) => `${(v * 100).toFixed(v > 0 && v < 0.001 ? 2 : 1)} %`;

// 1. The chance of passing without the skill.
const [TASKS, PASS, GUESS, OTHERS, ABLE] = [5, 4, 0.1, 3, 0.9];
const choose = (n, k) => (k ? (choose(n, k - 1) * (n - k + 1)) / k : 1);
const pass = (r) => Array.from({ length: TASKS - PASS + 1 }, (_, i) => PASS + i)
  .reduce((sum, j) => sum + choose(TASKS, j) * r ** j * (1 - r) ** (TASKS - j), 0);
const met = (k) => 1 - (1 - 1 / k) ** OTHERS;
const oneLab = (c) => c + (1 - c) * pass(GUESS);
const eachTask = (c) => pass(GUESS + (1 - GUESS) * c);
told('the course', `has ${TASKS} tasks and passes a student with ${PASS}. A guess succeeds with a chance of ${GUESS * 100} %.`,
  `Má ${TASKS} úloh a projde, kdo splní ${PASS}. Odhad se povede s pravděpodobností ${GUESS * 100} %.`);
told('who is copied', `the finished work of ${OTHERS} others`, `hotovou práci ${OTHERS} jiných`);
for (const k of [1, 2, 4, 8, 24]) {
  const cells = [met(k), oneLab(met(k)), eachTask(met(k))].map(percent).join(' | ');
  told(`${k} variants`, `| ${k} | ${cells} |`, `| ${k} | ${cells} |`);
}
const alone = percent(pass(GUESS));
same('  without copying both designs are guessing', oneLab(0) === pass(GUESS) && Math.abs(eachTask(0) - pass(GUESS)) < 1e-12, alone);
told('a lab of one\'s own', `none twice | 0 % | ${alone} | ${alone} |`, `žádná dvakrát | 0 % | ${alone} | ${alone} |`);
const [two, four, many] = [2, 4, 24].map((k) => [oneLab(met(k)), eachTask(met(k))].map(percent));
told('four variants', `passes with a chance of ${four[0]}. Drawing a new variant for each task lowers this to ${four[1]}.`,
  `projde s pravděpodobností ${four[0]}. Nová varianta pro každou úlohu to sníží na ${four[1]}.`);
told('  in the abstract', `with a chance of ${four[0]} when four variants of the lab circulate and each student keeps one for the whole module, and with ${alone}`,
  `s pravděpodobností ${four[0]}, když kolují čtyři varianty laboratoře a každý má jednu na celý modul, a s pravděpodobností ${alone}`);
told('  at the end', `let ${four[0]} of the copying`, `pořád ${four[0]} opisujících`);
told('24 variants', `With 24 variants the two designs give ${many[0]} and ${many[1]}.`, `Při 24 variantách dávají obě uspořádání ${many[0]} a ${many[1]}.`);
told('two variants', `${two[0]} against ${two[1]}`, `${two[0]} proti ${two[1]}`);
same('  the order turns round only there', [2, 3, 4, 8, 24].filter((k) => eachTask(met(k)) > oneLab(met(k))).join() === '2', 'k = 2');
told('only guessing', `and ${alone} pass.`, `a projde ${alone}.`);
const able = pass(ABLE);
told('a capable student', `with a chance of ${ABLE * 100} % passes with a chance of ${percent(able)}. The rule fails ${percent(1 - able)}`,
  `s pravděpodobností ${ABLE * 100} %, projde s pravděpodobností ${percent(able)}. Pravidlo vyřadí ${percent(1 - able)}`);
told('an agent', `solves ${ABLE * 100} % of them`, `jich vyřeší ${ABLE * 100} %`);
told('  passes alike', `The agent passes with ${percent(able)}`, `Agent projde s pravděpodobností ${percent(able)}`);
const watched = [0.9, 0.2];
told('a watched change', `with a chance of ${watched[0] * 100} % and the other with ${watched[1] * 100} %. Then ${percent(able * watched[0])} of the capable pass and ${percent(able * watched[1])} of the others`,
  `s pravděpodobností ${watched[0] * 100} % a ten druhý s ${watched[1] * 100} %. Potom projde ${percent(able * watched[0])} schopných a ${percent(able * watched[1])} ostatních`);

// 2. The small gate, its planted faults and four sets of tests.
const planted = Object.keys(faults).length;
same('the correct gate answers every request as the rule', passes(correct, all), `${all.length} requests`);
told('the gate', `It knows 16 addresses`, `Zná 16 adres`);
told('planted', `plants ${planted} faults`, `nasadí ${planted} chyb`);
const rows = [
  ['Addresses far away', 'Vzdálené adresy', sets.far],
  ['Expects a refusal always', 'Čeká vždy odmítnutí', sets.refuse],
  ['At the edges', 'Na okrajích', sets.edges],
  ['Every request', 'Každý požadavek', sets.all],
];
for (const [en, own, tests] of rows) {
  const good = passes(correct, tests);
  told(en, `| ${en} | ${tests.length} | ${good ? 'yes' : 'no'} | ${noticed(tests)} |`, `| ${own} | ${tests.length} | ${good ? 'ano' : 'ne'} | ${noticed(tests)} |`);
}
told('far away, in the text', `notices ${noticed(sets.far)} of the ${planted}`, `všimne si ${noticed(sets.far)} z ${planted} chyb`);
told('always a refusal', `each of ${sets.refuse.length} requests`, `každého ze ${sets.refuse.length} požadavků`);
told('  as many as the best', `It notices ${noticed(sets.refuse)} faults, as many as the best`, `Všimne si ${noticed(sets.refuse)} chyb, stejně jako nejlepší`);
same('  some of these requests are permitted', sets.refuse.some(([r]) => correct(r)), sets.refuse.filter(([r]) => correct(r)).length);
told('at the edges', `has ${sets.edges.length} tests, placed at the edges, and notices ${noticed(sets.edges)}`, `má ${sets.edges.length} testů umístěných na okrajích a všimne si ${noticed(sets.edges)} chyb`);
told('every request', `all ${all.length} requests that the small world allows and also stops at ${noticed(all)}`, `všech ${all.length} požadavků, které malý svět připouští, a zastaví se také na ${noticed(all)}`);
same('the one that stays is the changed order', passes(faults['exclusion asked before the ends'], all), 'no answer differs');
told('the impossible mark', `demands ${planted} of ${planted}`, `chce ${planted} z ${planted}`);

finish();
