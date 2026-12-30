// .ai/repo/ci/gates.yaml says what CI and the hooks run, and Majordomus plans by it. This compares
// it with the workflows, the hooks and the policy.
//
// Refused: a gate whose command its job or hook does not run; a check in a workflow or a hook that
// no gate names; a policy that lets a task finish without the publication gate; a deploy that does
// not wait for the audit of its build, or is not audited afterwards; an audit that may be skipped.
//
//   node scripts/gates/ci-model.mjs     exit 0 they agree, 1 refused

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = join(import.meta.dirname, '../..');
const MODEL = '.ai/repo/ci/gates.yaml';
/** What counts as a check in a workflow. The rest of a step installs or shows something. */
const CHECK = /^(bash scripts\/|node (scripts|tests)\/|node --test|cargo (fmt|clippy|bench|test)|lake build)/;
const PREPARES = /^bash scripts\/site-deps\.sh/;
const AUDIT = 'node scripts/gates/site-audit.mjs';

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
  return blocks(text.split(/^jobs:$/m)[1], /^ {2}([a-z][\w-]*):$/).map(({ key, lines }) => ({
    id: key,
    lines: lines.flatMap((l) => { const own = /uses: \.\/(\S+)/.exec(l); return own ? [l, ...action(own[1])] : [l]; }),
  }));
}

/** The commands of some lines, one for each line of a `run:`. */
const commands = (lines) => lines.map((l) => l.trim().replace(/^(- )?run: /, '').replace(/ \|\| exit \$\?$/, ''));

export function judge({ model, workflows, hooks, policy }) {
  const refused = [];
  const all = gates(model);
  const every = Object.values(workflows).flat();
  for (const gate of all.filter((g) => !g.finish)) {
    const job = every.find((j) => j.id === gate.job);
    if (gate.job && !job) refused.push(`the gate ${gate.id} names the job ${gate.job}, which no workflow has`);
    const places = [...(job ? [[`the job ${job.id}`, job.lines]] : []), ...gate.stages.map((s) => [`the hook ${s}`, hooks[s] ?? []])];
    if (!places.length) refused.push(`the gate ${gate.id} runs nowhere: no job and no stage`);
    for (const [place, lines] of places) {
      for (const c of gate.runs.filter((r) => !commands(lines).includes(r))) refused.push(`${place} does not run \`${c}\` of the gate ${gate.id}`);
    }
  }
  const known = (command, where) => all.some((g) => where(g) && g.runs.includes(command));
  for (const job of every) {
    const checks = commands(job.lines).filter((c) => CHECK.test(c) && !PREPARES.test(c));
    // The deploy builds the site with the same action as the job of a pull request.
    for (const c of checks.filter((k) => !known(k, () => true))) refused.push(`no gate names \`${c}\` of the job ${job.id}`);
  }
  for (const [stage, lines] of Object.entries(hooks)) {
    const checks = lines.filter((l) => l.endsWith('|| exit $?'));
    for (const c of commands(checks).filter((k) => !known(k, (g) => g.stages.includes(stage)))) refused.push(`no gate names \`${c}\` of the hook ${stage}`);
  }
  const required = blocks(policy, /^ {2}(finish_requires):$/)[0]?.lines ?? [];
  if (!required.some((l) => l.trim() === '- publication_current')) refused.push('the policy lets a task finish without publication_current');
  if (!all.some((g) => g.finish && g.runs.includes('node scripts/gates/done.mjs'))) refused.push('no gate asks scripts/gates/done.mjs at finish');

  const page = (id) => workflows.pages.find((j) => j.id === id)?.lines ?? [];
  const needs = (id, other) => page(id).some((l) => l.trim() === `needs: ${other}`);
  const audits = (lines) => commands(lines).some((c) => c.startsWith(AUDIT));
  if (!audits(page('build')) || !needs('deploy', 'build')) refused.push('the deploy does not wait for the audit of its build');
  if (!audits(page('verify')) || !needs('verify', 'deploy')) refused.push('production is not audited after the deploy');
  for (const job of every.filter((j) => audits(j.lines))) {
    const steps = job.lines.join('\n').split(/\n\s*- (?=name:|uses:|run:)/);
    const loose = steps.filter((s) => s.includes(AUDIT) && /^\s*(if|continue-on-error):/m.test(s));
    if (loose.length) refused.push(`the audit in the job ${job.id} may be skipped or ignored`);
  }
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
