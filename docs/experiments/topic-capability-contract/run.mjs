// The constructed example of the topic capability-contract, calculated again and compared with the paper: in
// how many of the combinations of ten facts a call begins, what each of the seven checks alone keeps out, and
// in how many places the checks stand.
// Usage: node docs/experiments/topic-capability-contract/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish, text } = example(import.meta.url, 'topics/capability-contract');
const cs = (n) => String(n).replace(/\B(?=(\d{3})+$)/g, ' ');
const en = (n) => n.toLocaleString('en-US');

// What is there when somebody asks for a capability that is listed and can be run.
const FACTS = {
  orchestrate: [true, false],
  log: [true, false],
  expect: ['none', 'same', 'other'],
  closed: [false, true],
  high: [false, true],
  elevated: [false, true],
  form: ['recipe', 'program', 'saved script'],
  words: ['none', 'plain', 'not plain', 'too many'],
  shell: [false, true],
};
// The checks as `judge` in registry.rs and the surfaces in front of it make them: true lets the call on.
const SURFACE = {
  orchestrate: (c) => c.orchestrate,
  log: (c) => c.log,
};
const REGISTRY = {
  expect: (c) => c.expect !== 'other',
  closed: (c) => !c.closed,
  danger: (c) => !c.high || c.elevated,
  // A program takes any number of arguments, a saved script none, and a recipe those of its head.
  count: (c) => c.form === 'program' || c.words === 'none' || (c.form === 'recipe' && c.words !== 'too many'),
  plain: (c) => c.form !== 'recipe' || c.words !== 'not plain' || c.shell,
};
const CHECKS = { ...SURFACE, ...REGISTRY };

const all = Object.entries(FACTS).reduce(
  (sets, [name, values]) => sets.flatMap((set) => values.map((value) => ({ ...set, [name]: value }))), [{}]);
/** How many calls begin when some checks are forgotten. */
const begun = (without = []) => all.filter((c) =>
  Object.entries(CHECKS).every(([name, lets]) => without.includes(name) || lets(c)));
const whole = begun().length;

both('combinations', `${en(all.length)} combinations`, `${cs(all.length)} kombinací`);
both('calls that begin', `begins in ${whole} of them`, `začne v ${whole} z nich`);

const ROWS = [
  ['orchestrate', 'Orchestration is on', 'Řízení schopností je zapnuté', 'surface'],
  ['log', 'The line of the log is written', 'Řádek logu je zapsaný', 'surface'],
  ['expect', 'The definition is the expected one', 'Definice je ta očekávaná', 'registry'],
  ['closed', 'No joined server owns it', 'Nepatří připojenému serveru', 'registry'],
  ['danger', 'It is not high, or elevated mode is on', 'Nemá `high`, nebo je zapnutý režim elevated', 'registry'],
  ['count', 'It takes that many arguments', 'Tolik argumentů bere', 'registry'],
  ['plain', 'A recipe gets plain words', 'Recept dostane prostá slova', 'registry'],
];
const HOLDER = { surface: 'rozhraní', registry: 'registr' };
for (const [name, own, czech, holder] of ROWS) {
  const more = begun([name]).length - whole;
  both(own, `| ${own} | ${holder} | ${more} |`, `| ${czech} | ${HOLDER[holder]} | ${more} |`);
}
same('no check follows from the others', ROWS.every(([name]) => begun([name]).length > whole), 'all');

// A new surface that forgets both of its checks: what the registry holds, it holds all the same.
const blind = begun(Object.keys(SURFACE));
both('a surface that forgets both', `${blind.length} combinations instead of ${whole}`, `${blind.length} kombinacích místo ${whole}`);
same('and breaks no check of the registry', blind.every((c) => Object.values(REGISTRY).every((lets) => lets(c))), blind.length);

// The places where a check stands: three callers of the registry.
const CALLERS = 3;
const each = Object.keys(CHECKS).length * CALLERS;
const split = Object.keys(SURFACE).length * CALLERS + Object.keys(REGISTRY).length;
both('places of the checks', `${split} places instead of ${each}`, `${split} místech místo ${each}`);
if (!text) throw new Error('no paper');

finish();
