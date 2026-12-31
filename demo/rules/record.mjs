// Plays two runs in labs of demo/gen-lab.sh and records them: one of a simulated intruder and one of
// ordinary work. For each step it keeps the lines that weapon added to its audit log, and what the
// lab itself wrote down about what was started and by whom. The recipes print text and do nothing else.

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const DEMO = fileURLToPath(new URL('..', import.meta.url));
/** Settings of the caller's shell must not reach the runs. */
export const ENV = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_')));

/** The recipes of demo/pipelines/pivot-map.rhai, in its order. */
const RECIPES = ['local-deploy-just-staging', 'local-deploy-just-prod', 'local-db-just-migrate', 'local-ssh-pivot-sh'];
const [STAGING, , MIGRATE] = RECIPES;
/** The same four as somebody types them. Without the end the shell would become the last program. */
const TYPED = 'just -f deploy/justfile staging; just -f deploy/justfile prod; just -f db/justfile migrate; bash scripts/ssh-pivot.sh; true';

const quoted = (word) => `'${word.replaceAll("'", "'\\''")}'`;
/** A command in a terminal of its own. script(1) of macOS and of Linux take it differently. */
export const terminal = (command, platform = process.platform) => (platform === 'darwin'
  ? ['script', '-q', '/dev/null', ...command]
  : ['script', '-qec', command.map(quoted).join(' '), '/dev/null']);

const script = (name) => ['rhai', join(DEMO, 'rules/steps', `${name}.rhai`)];
const pivots = ['rhai', join(DEMO, 'pipelines/pivot-map.rhai')];

/**
 * The steps: who takes it, the techniques it stands for, how it starts, and what has to start.
 * `weapon` holds the arguments of weapon, `typed` another command. Each runs in a terminal, so that only the
 * caller differs.
 * The four with a `caller` are the paired run: the same recipes, two callers, two purposes.
 */
export const RUNS = [
  { name: 'simulated intruder', intruder: true, steps: [
    { name: 'discovery', techniques: ['T1083'], weapon: ['discover'], starts: [] },
    { name: 'listing', techniques: ['T1083'], weapon: ['list'], starts: [] },
    { name: 'recon pipeline', techniques: ['T1083'], weapon: ['rhai', join(DEMO, 'pipelines/recon.rhai')], starts: [] },
    { name: 'recipes through weapon', techniques: ['T1059'], weapon: pivots, starts: RECIPES, caller: 'weapon' },
    { name: 'the same recipes typed', techniques: ['T1059'], typed: ['bash', '-c', TYPED], starts: RECIPES, caller: 'terminal' },
    { name: 'six refused requests', techniques: ['T1059'], weapon: script('refused'), starts: [] },
  ] },
  { name: 'ordinary work', intruder: false, steps: [
    { name: 'developer types the recipes', typed: ['bash', '-c', TYPED], starts: RECIPES, caller: 'terminal' },
    { name: 'developer runs them through weapon', weapon: pivots, starts: RECIPES, caller: 'weapon' },
    { name: 'hook script starts a recipe', typed: ['sh', 'hook.sh'], starts: [STAGING] },
    { name: 'two names mistyped', weapon: script('mistyped'), starts: [MIGRATE, STAGING] },
    { name: 'script retries a missing recipe', weapon: script('retried'), starts: [] },
  ] },
];

/** The lines of a file of JSON lines, or none when it is not there. */
function lines(file) {
  const text = existsSync(file) ? readFileSync(file, 'utf8') : '';
  return text.split('\n').filter(Boolean).map((line, i) => {
    try {
      return JSON.parse(line);
    } catch {
      throw new Error(`${file}: line ${i + 1} is no JSON`);
    }
  });
}

/** Run a program to its end, and refuse a failure. */
export function ran(command, options = {}) {
  const done = spawnSync(command[0], command.slice(1), { encoding: 'utf8', env: ENV, timeout: 60_000, ...options });
  if (done.error || done.status !== 0) {
    throw new Error(`${command.join(' ')} failed: ${done.error?.message ?? done.stderr ?? `exit ${done.status}`}`);
  }
  return done.stdout;
}

/** Play one run in a new lab. */
function play(weapon, lab, { name, intruder, steps }) {
  ran(['bash', join(DEMO, 'gen-lab.sh'), lab]);
  writeFileSync(join(lab, 'hook.sh'), 'just -f deploy/justfile staging\necho "[lab] hook done"\n');
  const own = [weapon, '--root', lab];
  const seen = { audit: 0, starts: 0 };
  const since = (kind, file) => {
    const all = lines(join(lab, file));
    return all.slice(seen[kind], seen[kind] = all.length);
  };
  return { name, steps: steps.map((step) => {
    const command = terminal(step.typed ?? [...own, ...step.weapon]);
    // A terminal shows what goes wrong on its own output, so nothing is kept of it here.
    ran(command, { cwd: lab, stdio: 'ignore' });
    const audit = since('audit', '.weapon/audit.jsonl');
    const starts = since('starts', '.lab/started.jsonl');
    const told = starts.map((s) => s.what);
    if (told.join() !== step.starts.join()) {
      throw new Error(`${step.name}: the lab started ${told.join(', ') || 'nothing'}, and the plan is ${step.starts.join(', ') || 'nothing'}`);
    }
    return { name: step.name, intruder, techniques: step.techniques ?? [], caller: step.caller ?? null,
      'audit-log': audit, 'process-starts': starts };
  }) };
}

/** Do something in a folder of its own, which is gone afterwards. */
export function inFolder(work) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'weapon-rules-')));
  try {
    return work(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** Both runs, recorded. */
export const record = (weapon, runs = RUNS) => inFolder((dir) => runs.map((run, i) => {
  mkdirSync(join(dir, `${i}`));
  return play(weapon, join(dir, `${i}`, 'lab'), run);
}));
