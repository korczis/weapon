// What production serves, against the commit of this run (GITHUB_SHA). The deploy and the check of
// production ask it; both need the whole history.
//
//   node scripts/gates/served.mjs may-publish   exit 0 when the commit descends from the live one
//   node scripts/gates/served.mjs holds         wait for a site that contains the commit, print which
//
// An old run that is started again must not replace a newer site, so a live commit that is newer,
// beside this one, unknown here or unreadable stops the deploy. Only a person can go past it: the
// workflow is started by hand with `replaces` naming what is live, which REPLACES holds.

import { spawnSync } from 'node:child_process';

const SITE = 'https://korczis.github.io/weapon/data/build.json';
const QUERY = '{repository(owner:"korczis",name:"weapon"){deployments(environments:["github-pages"],last:20){nodes{commitOid state}}}}';
const ACTIVE = '.data.repository.deployments.nodes[] | select(.state == "ACTIVE") | .commitOid';

/** `run(argv)` answers { status, stdout }. Every fact goes through it, so a test can replay them. */
export const shell = ([program, ...args]) => {
  const { status, stdout } = spawnSync(program, args, { encoding: 'utf8' });
  return { status, stdout: stdout ?? '' };
};

const contains = (run, older, newer) => run(['git', 'merge-base', '--is-ancestor', older, newer]).status;

/** The commit the live site was built from, or `unknown`. */
export function live(run) {
  const page = run(['curl', '-fsS', '-m', '30', `${SITE}?nocache=${Date.now()}`]);
  return (page.status === 0 && /"commit":\s*"([0-9a-f]{40})"/.exec(page.stdout)?.[1]) || 'unknown';
}

/** Why the commit must not be published, or an empty text. */
export function older(run, commit, replaces) {
  const listed = run(['gh', 'api', 'graphql', '-f', `query=${QUERY}`, '--jq', ACTIVE]);
  if (listed.status !== 0) return 'GitHub did not say which deployment is active';
  // The site is cached for some minutes, and the deployment is known at once: both have to be older.
  for (const there of new Set([live(run), ...listed.stdout.split('\n').filter(Boolean)])) {
    if (there === replaces) continue;
    const by = `To replace it, start the workflow by hand on main with replaces=${there}`;
    if (there === 'unknown') return `production does not say which commit it serves. ${by}`;
    const status = contains(run, there, commit);
    if (status === 1) return `${there} is live, and ${commit} does not descend from it. ${by}`;
    if (status !== 0) return `${there} is live and unknown in this history, so it may have been rewritten. ${by}`;
  }
  return '';
}

/** The live commit, once it contains this one; empty when the time is over. */
export async function holds(run, commit, { seconds = Number(process.env.WAIT_SECONDS || 1800), pause = 15 } = {}) {
  for (const end = Date.now() + seconds * 1000; ;) {
    // A deploy later than this checkout has commits that are not here yet.
    run(['git', 'fetch', '--quiet', 'origin', 'main']);
    const there = live(run);
    if (there !== 'unknown' && contains(run, commit, there) === 0) return there;
    if (Date.now() >= end) return '';
    await new Promise((done) => { setTimeout(done, pause * 1000); });
  }
}

export async function main([what], env = process.env, run = shell, wait = {}) {
  const commit = env.GITHUB_SHA;
  if (!commit) throw new Error('GITHUB_SHA names no commit');
  const refuse = (why) => { console.error(`served: refused, ${why}`); return 1; };
  if (what === 'may-publish') {
    const why = older(run, commit, env.REPLACES);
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
