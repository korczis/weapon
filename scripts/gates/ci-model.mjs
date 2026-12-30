// .ai/repo/ci/gates.yaml says what CI and the hooks run, and Majordomus plans by it. This compares
// it with the workflows, the hooks and the policy.
//
// Refused: a gate whose command its job or hook does not run; a check in a workflow or a hook that
// no gate names; a step or a job with a gate that may be skipped or ignored, or that runs anything
// else beside it; a hosted job that names /usr/local; a job that compares with main in a shallow
// clone; a policy that lets a task finish without the publication gate; a site that is not audited
// before the deploy or on production after it. The order of the jobs is held by
// crates/weapon/tests/rules.rs, which also looks at the step that runs this gate.
//
//   node scripts/gates/ci-model.mjs     exit 0 they agree, 1 refused

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = join(import.meta.dirname, '../..');
const MODEL = '.ai/repo/ci/gates.yaml';
/** What counts as a check in a workflow. The rest of a step installs or shows something. */
const CHECK = /^(bash scripts\/|node (scripts|tests)\/|node --test|cargo (fmt|clippy|bench|test)|lake build)/;
const PREPARES = /^bash scripts\/site-deps\.sh/;
const AUDITS = { site: ['node scripts/gates/site-audit.mjs', 'the build'], verify: ['node scripts/gates/production.mjs', 'production'] };
/** These ask git what was before, so their job needs the whole history. */
const COMPARES = /^node scripts\/gates\/(existence|site-audit|served|production)\.mjs/;

const indent = (line) => line.search(/\S/);
const plain = (line) => line.trim() && !line.trim().startsWith('#');

/** The blocks of a YAML text at one depth: the first line's key or id, and the lines below it. */
export function blocks(text, start) {
  const out = [];
  for (const line of text.split('\n').filter(plain)) {
    const key = start.exec(line)?.[1];
    if (key) out.push({ key, lines: [line], depth: indent(line) });
    else if (out.length && indent(line) > out.at(-1).depth) out.at(-1).lines.push(line);
    else if (out.length) out.push({ key: null, lines: [], depth: -1 });
  }
  return out.filter((b) => b.key);
}

/** The gates of the model: id, job, stages, whether it is asked at finish, and its commands. */
export function gates(text) {
  return blocks(text, /^ {2}- id: (\S+)$/).filter((b) => b.lines.some((l) => /^ {4}runs: /.test(l))).map(({ key, lines }) => {
    const field = (name) => lines.map((l) => new RegExp(`^ {4}${name}: (.+)$`).exec(l)?.[1]).find(Boolean) ?? '';
    const runs = field('runs').split(' && ').filter((c) => !c.startsWith('cd '));
    return { id: key, job: field('job'), stages: field('stage').match(/[a-z-]+/g) ?? [], finish: field('at-finish') === 'true', runs };
  });
}

/** The jobs of a workflow. A step that uses an action of this repository brings the action's steps. */
export function jobs(text, action) {
  return blocks(text.split(/^jobs:$/m)[1], /^ {2}([a-z][\w-]*):$/).map(({ key, lines }) => {
    const out = [];
    let brought = [];
    for (const line of [...lines, '      - end:']) {
      if (/^ {6}- /.test(line)) out.push(...brought.splice(0));
      out.push(line);
      const own = /uses: \.\/(\S+)/.exec(line);
      if (own) brought = action(own[1]);
    }
    return { id: key, lines: out.slice(0, -1) };
  });
}

/** The commands of a hook, one for each line. */
const commands = (lines) => lines.map((l) => l.trim().replace(/ \|\| exit \$\?$/, ''));

/** The steps of a job: their keys, and the commands of `run`, one for each line. */
export function steps(lines) {
  const out = [];
  for (const line of lines.slice(lines.findIndex((l) => /^ +steps:$/.test(l)) + 1)) {
    const [, dash, key, value] = /^ {4,8}(- )?([a-z-]+):(?: (.*))?$/.exec(line) ?? [];
    if (dash) out.push({ keys: {}, run: [], depth: indent(line) + 2 });
    const step = out.at(-1);
    if (key && (dash || indent(line) === step.depth)) {
      Object.assign(step, { last: key, keys: { ...step.keys, [key]: value ?? '' } });
      if (key === 'run' && !/^[|>]/.test(value)) step.run.push(value);
    } else if (step?.last === 'run' && indent(line) > step.depth) step.run.push(line.trim());
  }
  return out;
}

/** The ways around the gates of one job. */
function ways(job, gate) {
  const refused = [];
  const head = job.lines.slice(0, job.lines.findIndex((l) => /^ {4}steps:$/.test(l)));
  const off = /^ {4}(if|continue-on-error):/;
  // The deploy runs on main only; crates/weapon/tests/rules.rs holds its condition.
  if (job.id !== 'deploy' && head.some((l) => off.test(l))) refused.push(`the job ${job.id} may be skipped or ignored`);
  for (const { keys, run } of job.steps.filter((s) => s.run.some(gate) || s.keys.uses?.startsWith('./'))) {
    const which = `the step "${keys.name ?? keys.uses ?? run[0]}" of the job ${job.id}`;
    if ('if' in keys || 'continue-on-error' in keys) refused.push(`${which} may be skipped or ignored`);
    for (const line of run.filter((l) => !gate(l) && !PREPARES.test(l))) refused.push(`${which} does more than its gates: \`${line}\``);
  }
  // `shell: bash` is bash -e for GitHub, and a shell of one's own has to say it.
  const shells = job.lines.map((l) => /^\s+shell: (.+)$/.exec(l)?.[1]).filter(Boolean);
  if (shells.some((s) => s !== 'bash' && !s.endsWith(' -eo pipefail {0}'))) refused.push(`the job ${job.id} has a shell that goes on after an error`);
  if (!head.some((l) => /runs-on:.*self-hosted/.test(l)) && job.lines.some((l) => l.includes('/usr/local'))) {
    refused.push(`the job ${job.id} names /usr/local, and a hosted machine has no such programs`);
  }
  if (job.runs.some((c) => COMPARES.test(c)) && !job.lines.some((l) => l.trim() === 'fetch-depth: 0')) {
    refused.push(`the job ${job.id} compares with main and does not fetch the whole history`);
  }
  return refused;
}

export function judge({ model, workflows, hooks, policy }) {
  const refused = [];
  const all = gates(model);
  const every = Object.values(workflows).flat().map((job) => {
    const own = steps(job.lines);
    return { ...job, steps: own, runs: own.flatMap((s) => s.run) };
  });
  for (const gate of all.filter((g) => !g.finish)) {
    const job = every.find((j) => j.id === gate.job);
    if (gate.job && !job) refused.push(`the gate ${gate.id} names the job ${gate.job}, which no workflow has`);
    const places = [...(job ? [[`the job ${job.id}`, job.runs]] : []), ...gate.stages.map((s) => [`the hook ${s}`, commands(hooks[s] ?? [])])];
    if (!places.length) refused.push(`the gate ${gate.id} runs nowhere: no job and no stage`);
    for (const [place, lines] of places) {
      for (const c of gate.runs.filter((r) => !lines.includes(r))) refused.push(`${place} does not run \`${c}\` of the gate ${gate.id}`);
    }
  }
  const known = (command, where) => all.some((g) => where(g) && g.runs.includes(command));
  for (const job of every) {
    const checks = job.runs.filter((c) => CHECK.test(c) && !PREPARES.test(c));
    for (const c of checks.filter((k) => !known(k, () => true))) refused.push(`no gate names \`${c}\` of the job ${job.id}`);
  }
  for (const [stage, lines] of Object.entries(hooks)) {
    const checks = lines.filter((l) => l.endsWith('|| exit $?'));
    for (const c of commands(checks).filter((k) => !known(k, (g) => g.stages.includes(stage)))) refused.push(`no gate names \`${c}\` of the hook ${stage}`);
  }
  const required = blocks(policy, /^ {2}(finish_requires):$/)[0]?.lines ?? [];
  if (!required.some((l) => l.trim() === '- publication_current')) refused.push('the policy lets a task finish without publication_current');
  if (!all.some((g) => g.finish && g.runs.includes('node scripts/gates/done.mjs'))) refused.push('no gate asks scripts/gates/done.mjs at finish');

  for (const [id, [audit, what]] of Object.entries(AUDITS)) {
    if (!every.some((j) => j.id === id && j.runs.includes(audit))) refused.push(`the job ${id} does not audit ${what}`);
  }
  const gate = (command) => known(command, () => true);
  for (const job of every.filter((j) => j.runs.some(gate))) refused.push(...ways(job, gate));
  return refused;
}

export function main(root = ROOT) {
  const text = (file) => readFileSync(join(root, file), 'utf8');
  const action = (folder) => text(join(folder, 'action.yml')).split('\n').filter(plain);
  const workflow = (name) => jobs(text(`.github/workflows/${name}.yml`), action);
  const hook = (name) => [name, text(`.githooks/${name}`).split('\n')];
  const refused = existsSync(join(root, MODEL)) ? judge({
    model: text(MODEL),
    workflows: Object.fromEntries(readdirSync(join(root, '.github/workflows')).map((f) => [f.replace('.yml', ''), workflow(f.replace('.yml', ''))])),
    hooks: Object.fromEntries(readdirSync(join(root, '.githooks')).map(hook)),
    policy: text('.ai/repo/policy.yaml'),
  }) : [`${MODEL} is missing`];
  for (const why of refused) console.error(`ci-model: refused, ${why}`);
  console.log(refused.length ? `ci-model: FAIL, ${refused.length} refused` : 'ci-model: OK, the model names what CI and the hooks run');
  return refused.length ? 1 : 0;
}

if (process.argv[1]?.endsWith('/ci-model.mjs')) process.exitCode = main();
