// Is this work done? `majordomus finish --outcome completed` asks it (the gate `done` of
// .ai/repo/ci/gates.yaml, rule fleet.done-means-deployed-and-verified). Three facts have to hold:
//   merged    the commit is on origin/main
//   served    the build production serves (data/build.json) contains it
//   verified  the job "Verify production" passed on that build
// A later deploy that contains the commit counts too.
//
//   node scripts/gates/done.mjs [commit]     exit 0 done, 10 not yet, 12 could not tell

import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

const ROOT = join(import.meta.dirname, '../..');
const SITE = 'https://korczis.github.io/weapon/data/build.json';
const REPO = 'repos/korczis/weapon/actions';
const JOB = 'Verify production';

/** `run(argv)` answers { status, stdout }. Every fact goes through it, so a test can replay them. */
export function judge(run, commit) {
  // `finish` prints the first line that starts with FAIL.
  const notYet = (why) => ({ code: 10, line: `FAIL not yet: ${why}` });
  const unknown = (why) => ({ code: 12, line: `could not tell: ${why}` });
  const lines = (answer) => answer.stdout.split('\n').filter(Boolean);
  const short = (sha) => sha.slice(0, 8);
  const contains = (older, newer) => run(['git', 'merge-base', '--is-ancestor', older, newer]).status;

  if (run(['git', 'fetch', '--quiet', 'origin', 'main']).status !== 0) return unknown('git could not fetch origin/main');
  const named = run(['git', 'rev-parse', '--verify', `${commit}^{commit}`]);
  if (named.status !== 0) return unknown(`${commit} is no commit here`);
  const sha = named.stdout.trim();
  const merged = contains(sha, 'origin/main');
  if (merged === 1) return notYet(`${short(sha)} is not on origin/main`);
  if (merged !== 0) return unknown(`git could not compare ${short(sha)} with origin/main`);

  const page = run(['curl', '-fsS', '-m', '30', `${SITE}?nocache=${Date.now()}`]);
  const served = page.status === 0 && /"commit":\s*"([0-9a-f]{40})"/.exec(page.stdout)?.[1];
  if (!served) return unknown('data/build.json of production names no commit');
  const holds = contains(sha, served);
  if (holds === 1) return notYet(`production serves ${short(served)}, which does not contain ${short(sha)}`);
  if (holds !== 0) return unknown(`production serves ${short(served)}, which is unknown here`);

  const runs = run(['gh', 'api', `${REPO}/workflows/pages.yml/runs?head_sha=${served}`, '--jq', '.workflow_runs[].id']);
  if (runs.status !== 0) return unknown('GitHub did not list the deploys');
  const results = [];
  for (const id of lines(runs)) {
    const jobs = run(['gh', 'api', `${REPO}/runs/${id}/jobs`, '--jq', `.jobs[] | select(.name == "${JOB}") | .conclusion // .status`]);
    if (jobs.status !== 0) return unknown(`GitHub did not list the jobs of run ${id}`);
    results.push(...lines(jobs));
  }
  if (!results.includes('success')) return notYet(`${JOB} of ${short(served)} is ${results.join(', ') || 'missing'}`);
  return { code: 0, line: `done: ${short(sha)} is on main, served by ${short(served)} and verified there` };
}

export const shell = ([program, ...args]) => {
  const { status, stdout } = spawnSync(program, args, { cwd: ROOT, encoding: 'utf8' });
  return { status, stdout: stdout ?? '' };
};

export function main([commit = 'HEAD'], run = shell) {
  const { code, line } = judge(run, commit);
  console.log(line);
  return code;
}

if (process.argv[1]?.endsWith('/done.mjs')) process.exitCode = main(process.argv.slice(2));
