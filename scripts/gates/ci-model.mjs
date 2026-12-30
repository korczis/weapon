// .ai/repo/ci/gates.yaml says what CI and the hooks run, and Majordomus plans by it. This compares
// it with the workflows, the hooks and the policy.
//
// What a workflow and a hook may hold is listed below, line by line, and everything else is refused:
// two reviews switched a gate off with a new spelling each time a list said what is forbidden. A new
// setup line, action, variable or workflow is added to its list here, where a reviewer sees it.
//
// Also refused: a gate whose command its job or hook does not run; a gate beside another command; a
// job that compares with main in a shallow clone; a policy that lets a task finish without the
// publication gate; a site that is not audited before the deploy or on production after it. The order
// of the jobs is held by crates/weapon/tests/rules.rs, which also looks at the step that runs this.
//
//   node scripts/gates/ci-model.mjs     exit 0 they agree, 1 refused

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = join(import.meta.dirname, '../..');
const MODEL = '.ai/repo/ci/gates.yaml';
const WORKFLOWS = ['ci.yml'];
/** The variables a workflow or a step may set, each with its value. */
const ENV = [
  'CARGO_TERM_COLOR: always',
  'RUSTC_WRAPPER: ""',
  'CARGO_REGISTRIES_CRATES_IO_PROTOCOL: sparse',
  "BEFORE: ${{ github.event_name == 'push' && github.event.before || '' }}",
  'SHOTS: ${{ runner.temp }}/shots',
  'GH_TOKEN: ${{ github.token }}',
  'REPLACES: ${{ inputs.replaces }}',
];
/**
 * GitHub runs `bash` as bash -e -o pipefail; the second is the runner of our own. The others keep what
 * the tests of a job said: scripts/evidence.sh stops at an error by itself.
 */
const SHELLS = ['shell: bash', 'shell: /usr/local/bin/bash --noprofile --norc -eo pipefail {0}',
  ...['rust', 'neighbours', 'lean', 'demo', 'build', 'gates', 'browser'].map((job) => `shell: bash scripts/evidence.sh ${job} -eo pipefail {0}`),
  'shell: /usr/local/bin/bash scripts/evidence.sh experiments -eo pipefail {0}'];
const RUNNERS = ['runs-on: ubuntu-latest', 'runs-on: [self-hosted, weapon]'];
/** The only job that writes, and what. */
const DEPLOY = ['permissions:', 'contents: read', 'deployments: read', 'pages: write', 'id-token: write',
  'environment:', 'name: github-pages', 'url: ${{ steps.deployment.outputs.page_url }}'];
/** The actions, and what `with` may say where it decides what is judged or published. */
const ACTIONS = {
  'actions/checkout@v4': ['fetch-depth: 0'],
  'actions/setup-node@v4': null,
  'actions/upload-artifact@v4': null,
  'actions/download-artifact@v4': ['pattern: evidence-*', 'path: evidence', 'merge-multiple: true'],
  'actions/upload-pages-artifact@v3': ['path: site/public'],
  'actions/deploy-pages@v4': [],
  'Swatinem/rust-cache@v2': null,
  'taiki-e/install-action@cargo-llvm-cov': [],
  'taiki-e/install-action@just': [],
  './.github/actions/site': [],
};
/** When a step that only keeps a file may be left out. */
const WHEN = ["if: github.ref == 'refs/heads/main'", 'if: ${{ !cancelled() }}'];
/** The lines that install, fetch or show something, in steps without a gate. */
const SETUP = [
  'rustup toolchain install',
  'cargo --version && rustc --version && cargo clippy --version',
  'cargo build --locked -p weapon',
  'git submodule update --init --depth 1 external/masscan external/waveglass external/algoglyph',
  'rustup toolchain install stable --profile minimal --target wasm32-unknown-unknown',
  'sudo apt-get update -qq && sudo apt-get install -y -qq --no-install-recommends libpcap-dev',
  'curl -fsSL https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh \\',
  '-o elan-init.sh',
  'sh elan-init.sh -y --default-toolchain none',
  'echo "$HOME/.elan/bin" >> "$GITHUB_PATH"',
  'TC="$HOME/.rustup/toolchains/1.90.0-x86_64-apple-darwin/bin"',
  'test -x "$TC/cargo" || { echo "toolchain 1.90.0 not installed at $TC"; exit 1; }',
  'test -x /usr/local/bin/node || { echo "no Homebrew node"; exit 1; }',
  '{ echo /usr/local/bin; echo "$TC"; } >> "$GITHUB_PATH"',
  'just --version && cargo fetch --locked && cargo build -p weapon',
];
/** May stand beside a gate in its step. */
const PREPARES = ['bash scripts/site-deps.sh --browser'];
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
    return { id: key, summary: field('summary'), job: field('job'), stages: field('stage').match(/[a-z-]+/g) ?? [], finish: field('at-finish') === 'true', runs };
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
      if (own) brought = action(own[1]).slice(action(own[1]).indexOf('  steps:') + 1);
    }
    return { id: key, lines: out.slice(0, -1) };
  });
}

/**
 * The steps of a job: their keys, the commands of `run`, one for each line, and the lines that
 * stand below another key. A line that is no plain key where one belongs is `odd`.
 */
export function steps(lines) {
  const out = [];
  for (const line of lines.slice(lines.findIndex((l) => /^ {4}steps:$/.test(l)) + 1)) {
    const dash = /^ {4}(?: {2})?- /.test(line);
    if (dash) out.push({ keys: {}, run: [], below: [], odd: [], depth: indent(line) + 2 });
    const step = out.at(-1);
    const text = line.trim().replace(/^- /, '');
    if (dash || indent(line) <= step.depth) {
      const [, key, value] = /^([a-z-]+):(?: (.*))?$/.exec(text) ?? [];
      // Of two values for one key, the first is named: this reading would only see the second.
      if (key && key in step.keys) step.odd.push(`${key}: ${step.keys[key]}`);
      if (key) Object.assign(step.keys, { [key]: value ?? '' });
      else step.odd.push(text);
      step.last = key;
      if (key === 'run' && value !== '|') step.run.push(value ?? '');
    } else if (step.last === 'run') step.run.push(text);
    else step.below.push([step.last, text]);
  }
  return out;
}

/** The lines of a step that no list above holds. */
function strange({ keys, below, odd }) {
  const uses = ACTIONS[keys.uses];
  const known = {
    name: () => true, id: () => true, with: (v) => !v, env: (v) => !v, run: (v) => v === '|' || !/^[|>&*!]/.test(v),
    uses: () => uses !== undefined, shell: (v) => SHELLS.includes(`shell: ${v}`), 'working-directory': (v) => v === 'lean',
    if: (v) => !('run' in keys) && WHEN.includes(`if: ${v}`),
  };
  const under = { with: (l) => !uses || uses.includes(l), env: (l) => ENV.includes(l) };
  return [...odd, ...Object.entries(keys).filter(([k, v]) => !known[k]?.(v)).map(([k, v]) => `${k}: ${v}`.trim()),
    ...below.filter(([key, line]) => !under[key]?.(line)).map(([, line]) => line)];
}

/** What stands around the gates of one job and does not belong there. */
function ways(job, gate) {
  const refused = [];
  const head = job.lines.slice(1, job.lines.findIndex((l) => /^ {4}steps:$/.test(l))).map((l) => l.trim());
  // The deploy runs on main only; crates/weapon/tests/rules.rs holds its condition.
  if (job.id !== 'deploy' && head.some((l) => /^(if|continue-on-error):/.test(l))) refused.push(`the job ${job.id} may be skipped or ignored`);
  const fits = (l) => /^(name|needs|timeout-minutes): [^|>]/.test(l) || [...RUNNERS, ...SHELLS, 'defaults:', 'run:'].includes(l)
    || (job.id === 'deploy' && (l.startsWith('if: ') || DEPLOY.includes(l)));
  for (const line of [...head.filter((l) => !fits(l)), ...job.steps.flatMap(strange)]) refused.push(`the job ${job.id} has a line nobody agreed to: \`${line}\``);
  for (const { keys, run } of job.steps) {
    for (const line of run.filter((l) => !gate(l) && ![...SETUP, ...PREPARES].includes(l))) refused.push(`no gate names \`${line}\` of the job ${job.id}`);
    if (!run.some(gate) && !keys.uses?.startsWith('./')) continue;
    const which = `the step "${keys.name ?? keys.uses ?? run[0]}" of the job ${job.id}`;
    if ('if' in keys || 'continue-on-error' in keys) refused.push(`${which} may be skipped or ignored`);
    for (const line of run.filter((l) => !gate(l) && !PREPARES.includes(l))) refused.push(`${which} does more than its gates: \`${line}\``);
  }
  if (!head.includes(RUNNERS[1]) && job.lines.some((l) => l.includes('/usr/local'))) {
    refused.push(`the job ${job.id} names /usr/local, and a hosted machine has no such programs`);
  }
  if (job.runs.some((c) => COMPARES.test(c)) && !job.lines.some((l) => l.trim() === 'fetch-depth: 0')) {
    refused.push(`the job ${job.id} compares with main and does not fetch the whole history`);
  }
  return refused;
}

/** What a workflow says outside its jobs. Its events and its group are held by rules.rs. */
function outside(name, text) {
  const lines = text.split('\n').filter(plain);
  const top = blocks(text, /^([a-z]+):/);
  const body = (key) => top.filter((b) => b.key === key).flatMap((b) => b.lines.slice(1)).map((l) => l.trim());
  const own = /^(name: .+|(on|permissions|concurrency|env|defaults|jobs):)$/;
  const odd = [...lines.filter((l) => indent(l) === 0 && !own.test(l)), ...body('env').filter((l) => !ENV.includes(l)),
    ...body('permissions').filter((l) => l !== 'contents: read'), ...body('defaults').filter((l) => !['run:', ...SHELLS].includes(l))];
  return [...odd.map((l) => `the workflow ${name} has a line nobody agreed to: \`${l}\``),
    ...(body('permissions').length ? [] : [`the workflow ${name} does not say that it only reads`])];
}

/** The text of a hook, whole: what it needs, and its gates in the order of the model. */
const hookOf = (stage, all) => [
  '#!/usr/bin/env bash',
  'set -euo pipefail',
  `command -v majordomus >/dev/null 2>&1 || { echo "${stage}: majordomus is required (https://majordomus.dev)" >&2; exit 1; }`,
  ...all.filter((g) => g.stages.includes(stage)).flatMap((g) => g.runs).map((command) => `${command} || exit $?`),
];

export function judge({ model, workflows, texts, hooks, policy }) {
  const refused = [];
  const all = gates(model);
  const every = Object.values(workflows).flat().map((job) => {
    const own = steps(job.lines);
    return { ...job, steps: own, runs: own.flatMap((s) => s.run) };
  });
  for (const gate of all.filter((g) => !g.finish)) {
    const job = every.find((j) => j.id === gate.job);
    if (gate.job && !job) refused.push(`the gate ${gate.id} names the job ${gate.job}, which no workflow has`);
    if (!job && !gate.stages.length) refused.push(`the gate ${gate.id} runs nowhere: no job and no stage`);
    for (const c of gate.runs.filter((r) => job && !job.runs.includes(r))) refused.push(`the job ${job.id} does not run \`${c}\` of the gate ${gate.id}`);
  }
  const stages = new Set(all.flatMap((g) => g.stages));
  for (const stage of stages) {
    const hook = hooks[stage];
    if (!hook) {
      refused.push(`the hook ${stage} is missing`);
      continue;
    }
    if (!hook.runs) refused.push(`git does not run the hook ${stage}: chmod +x`);
    const lines = hook.lines.filter((l, i) => i === 0 || plain(l));
    const wanted = hookOf(stage, all);
    const at = Array.from({ length: Math.max(lines.length, wanted.length) }).findIndex((_, i) => lines[i] !== wanted[i]);
    if (at >= 0) refused.push(`the hook ${stage} is not what its gates make of it, at \`${lines[at] ?? wanted[at]}\``);
  }
  for (const stage of Object.keys(hooks).filter((h) => !stages.has(h))) refused.push(`no gate names the hook ${stage}`);
  const required = blocks(policy, /^ {2}(finish_requires):$/)[0]?.lines ?? [];
  if (!required.some((l) => l.trim() === '- publication_current')) refused.push('the policy lets a task finish without publication_current');
  if (!all.some((g) => g.finish && g.runs.includes('node scripts/gates/done.mjs'))) refused.push('no gate asks scripts/gates/done.mjs at finish');

  for (const [id, [audit, what]] of Object.entries(AUDITS)) {
    if (!every.some((j) => j.id === id && j.runs.includes(audit))) refused.push(`the job ${id} does not audit ${what}`);
  }
  for (const [name, text] of Object.entries(texts)) {
    if (!WORKFLOWS.includes(name)) refused.push(`.github/workflows/${name} is no workflow of this repository`);
    refused.push(...outside(name.replace(/\.ya?ml$/, ''), text));
  }
  const gate = (command) => all.some((g) => g.runs.includes(command));
  for (const job of every) refused.push(...ways(job, gate));
  return refused;
}

export function main(root = ROOT) {
  if (!existsSync(join(root, MODEL))) {
    console.error(`ci-model: refused, ${MODEL} is missing`);
    return 1;
  }
  const text = (file) => readFileSync(join(root, file), 'utf8');
  const action = (folder) => text(join(folder, 'action.yml')).split('\n').filter(plain);
  const texts = Object.fromEntries(readdirSync(join(root, '.github/workflows')).map((name) => [name, text(`.github/workflows/${name}`)]));
  const hook = (name) => [name, { lines: text(`.githooks/${name}`).split('\n'), runs: (statSync(join(root, '.githooks', name)).mode & 0o111) !== 0 }];
  const refused = judge({
    model: text(MODEL),
    texts,
    workflows: Object.fromEntries(Object.entries(texts).map(([name, whole]) => [name, jobs(whole, action)])),
    hooks: Object.fromEntries(readdirSync(join(root, '.githooks')).map(hook)),
    policy: text('.ai/repo/policy.yaml'),
  });
  for (const why of refused) console.error(`ci-model: refused, ${why}`);
  console.log(refused.length ? `ci-model: FAIL, ${refused.length} refused` : 'ci-model: OK, the model names what CI and the hooks run');
  return refused.length ? 1 : 0;
}

if (process.argv[1]?.endsWith('/ci-model.mjs')) process.exitCode = main();
