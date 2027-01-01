// Checks the domain, then runs the browser suite and the audit on the live site, from the tree it
// was built from. If a newer site went live meanwhile, it starts again.
//
// The check of production after a deploy (the job "Verify production"): wait until the live site
// contains the commit of this run (GITHUB_SHA), take the tree it was built from, and run the browser
// suite and the site audit of that tree on the live address, after the check of the domain (domain.mjs).
//
//   node scripts/gates/production.mjs     exit 0 passed, 1 refused; needs the whole history
//
// The next merge can go live while this runs, and then half of what was read is of another site. A
// failure therefore counts only when the live commit is still the one that was judged; otherwise the
// check starts again on the new one, until the time is over.

import { spawnSync } from 'node:child_process';
import { holds, shell } from './served.mjs';
import { SITE } from './address.mjs';

/** No round begins after this; the job's limit leaves room for the last one. */
const SECONDS = 2400;
/** How long the pages themselves may stay behind data/build.json, which the CDN keeps apart. */
const PAGES = 600;

/** Start a program with its output in the log, and answer its exit code. */
export const start = ([program, ...args], env = {}) => spawnSync(program, args, { stdio: 'inherit', env: { ...process.env, ...env } }).status;

export async function main(env = process.env, { run = shell, act = start, seconds = SECONDS, pause = 15, looks = 8 } = {}) {
  const commit = env.GITHUB_SHA;
  if (!commit) throw new Error('GITHUB_SHA names no commit');
  const refuse = (why) => { console.error(`production: refused, ${why}`); return 1; };
  const end = Date.now() + seconds * 1000;
  const left = () => Math.max(0, Math.round((end - Date.now()) / 1000));
  let there = await holds(run, commit, { seconds: Math.min(1800, left()), pause });
  if (!there) return refuse(`production does not serve ${commit}`);
  for (;;) {
    console.log(`production: judging ${there}`);
    const ready = act(['git', 'checkout', '-q', '--detach', there]) === 0 && act(['bash', 'scripts/site-deps.sh', '--browser']) === 0;
    // Each is asked, also after another refused: a fault of the domain must not hide one of the pages.
    const passed = ready && [
      [['node', 'scripts/gates/domain.mjs']],
      [['node', 'scripts/verify-production.mjs'], { SERVED: there, WAIT_SECONDS: String(Math.min(PAGES, left())) }],
      [['node', 'scripts/gates/site-audit.mjs', SITE]],
    ].map(([command, set]) => act(command, set) === 0);
    if (passed && passed.every(Boolean)) return 0;
    // The pages can change some seconds before data/build.json does.
    const next = await holds(run, commit, { seconds: looks * pause, pause, except: there });
    if (!next) return refuse(`${there} is served and did not pass`);
    if (!left()) return refuse(`${there} did not pass, ${next} is live now, and the time is over`);
    there = next;
  }
}

if (process.argv[1]?.endsWith('/production.mjs')) process.exitCode = await main();
