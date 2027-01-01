// Refuses to publish over a newer or an unknown live site, waits for an older deploy, and waits
// until production holds a commit.
//
// What production serves, against the commit of this run (GITHUB_SHA). The deploy and the check of
// production ask it; both need the whole history.
//
//   node scripts/gates/served.mjs may-publish   exit 0 when the commit may replace what is live
//   node scripts/gates/served.mjs holds         wait for a site that contains the commit, print which
//
// An old run that is started again must not replace a newer site. So the deploy stops when the live
// commit, or one that is being deployed, is newer, beside this one or unknown here, and when nobody
// can say what is live. For an older deploy that is still going on it waits. Only a person goes past
// a refusal: the workflow is started by hand with `replaces`, which REPLACES holds, naming each
// commit that may go. The refusal prints the list; `unknown` stands for a site that names no commit,
// `none` for a list of GitHub without an active deployment.

import { spawnSync } from 'node:child_process';
import { REPOSITORY, SITE } from './address.mjs';

const BUILD = `${SITE}data/build.json`;
const [OWNER, NAME] = REPOSITORY.split('/');
const QUERY = `{repository(owner:"${OWNER}",name:"${NAME}"){deployments(environments:["github-pages"],last:100){nodes{commitOid state}}}}`;
const EACH = '.data.repository.deployments.nodes[] | .state + " " + .commitOid';
/** A deployment that may still go live. GitHub opens it when the job begins, before its first step. */
const COMING = ['WAITING', 'QUEUED', 'PENDING', 'IN_PROGRESS'];
const sleep = (seconds) => new Promise((done) => { setTimeout(done, seconds * 1000); });

/** `run(argv)` answers { status, stdout }. Every fact goes through it, so a test can replay them. */
export const shell = ([program, ...args]) => {
  const { status, stdout } = spawnSync(program, args, { encoding: 'utf8' });
  return { status, stdout: stdout ?? '' };
};

const contains = (run, older, newer) => run(['git', 'merge-base', '--is-ancestor', older, newer]).status;
// A deploy later than this checkout has commits that are not here yet.
const renew = (run) => run(['git', 'fetch', '--quiet', 'origin', 'main']);

/** The commit the live site was built from, or `unknown`. */
export function live(run) {
  const page = run(['curl', '-fsS', '-m', '30', `${BUILD}?nocache=${Date.now()}`]);
  return (page.status === 0 && /"commit":\s*"([0-9a-f]{40})"/.exec(page.stdout)?.[1]) || 'unknown';
}

/** Who stands against publishing the commit now: { name, why, wait }. Null when GitHub gave no list. */
function against(run, commit) {
  renew(run);
  const listed = run(['gh', 'api', 'graphql', '-f', `query=${QUERY}`, '--jq', EACH]);
  if (listed.status !== 0) return null;
  const all = listed.stdout.split('\n').filter(Boolean).map((line) => line.split(' '));
  const of = (...states) => all.filter(([state]) => states.includes(state)).map(([, there]) => there);
  const active = of('ACTIVE');
  // The site is cached for some minutes, and the deployment is known at once: both have to be older.
  const now = [...new Set([live(run), ...(active.length ? active : ['none'])])].map((name) => {
    if (name === 'unknown') return { name, why: 'production does not say which commit it serves' };
    if (name === 'none') return { name, why: 'GitHub names no active deployment' };
    const status = contains(run, name, commit);
    if (status === 1) return { name, why: `${name} is live, and ${commit} does not descend from it` };
    return { name, why: status === 0 ? '' : `${name} is live and unknown in this history, so it may have been rewritten` };
  });
  // The job of this run has a deployment of its own.
  const coming = [...new Set(of(...COMING))].filter((name) => name !== commit).map((name) => {
    if (contains(run, commit, name) === 0) return { name, why: `${name} is newer and is being deployed` };
    const wait = contains(run, name, commit) === 0;
    return { name, wait, why: wait ? `${name} is older and still being deployed` : `${name} is being deployed, and ${commit} does not descend from it` };
  });
  return [...now, ...coming].filter((one) => one.why);
}

/** Why the commit must not be published, or an empty text. */
export async function older(run, commit, replaces = '', { seconds = 600, pause = 15 } = {}) {
  const named = replaces.split(/[\s,]+/);
  for (const end = Date.now() + seconds * 1000; ;) {
    const all = against(run, commit);
    if (!all) return 'GitHub did not list its deployments';
    const left = all.filter((one) => !named.includes(one.name));
    if (!left.length) return '';
    if (left.some((one) => !one.wait) || Date.now() >= end) {
      const names = [...new Set(all.map((one) => one.name))];
      return `${left.map((one) => one.why).join('; ')}. To replace it, start the workflow by hand on main with replaces=${names.join(',')}`;
    }
    await sleep(pause);
  }
}

/** The live commit, once it contains this one and is not `except`; empty when the time is over. */
export async function holds(run, commit, { seconds = 1800, pause = 15, except = '' } = {}) {
  for (const end = Date.now() + seconds * 1000; ;) {
    renew(run);
    const there = live(run);
    if (there !== 'unknown' && there !== except && contains(run, commit, there) === 0) return there;
    if (Date.now() >= end) return '';
    await sleep(pause);
  }
}

export async function main([what], env = process.env, run = shell, wait = {}) {
  const commit = env.GITHUB_SHA;
  if (!commit) throw new Error('GITHUB_SHA names no commit');
  const refuse = (why) => { console.error(`served: refused, ${why}`); return 1; };
  if (what === 'may-publish') {
    const why = await older(run, commit, env.REPLACES, wait);
    if (why) return refuse(why);
    console.log(`served: ${commit} may be published`);
    return 0;
  }
  if (what !== 'holds') throw new Error('say may-publish or holds');
  const there = await holds(run, commit, wait);
  if (!there) return refuse(`production does not serve ${commit}`);
  console.log(there);
  return 0;
}

if (process.argv[1]?.endsWith('/served.mjs')) process.exitCode = await main(process.argv.slice(2));
