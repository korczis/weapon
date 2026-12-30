// The console over a recorded scan, for the site's page about it (site/i18n/topics/scan-console.toml):
// a real `weapon serve` in front of the real masscand runs `offline` scans, which send nothing, and
// what it answers is kept in site/scan-recording.json. site/static/assets/console-lab.js plays it to the
// console's own script. `--check` asks again and refuses the recording when an answer has another form.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { start } from './scanner-real.mjs';
import { grant, joined, weapon } from './weapon-server.mjs';

const FILE = new URL('../site/scan-recording.json', import.meta.url);
const ENDS = '2999-01-01T00:00:00Z';
const OVER = ['followed', 'error', 'refused'];
const jobs = { remote: 'masscan' };

/** Every page of events up to its cursor, with the time it came. A page without news is left out. */
function follow(socket, job, after, until) {
  const begun = performance.now();
  const pages = [];
  let page = [];
  let cursor = after;
  return new Promise((done) => {
    socket.onmessage = ({ data }) => {
      const { id, ...frame } = JSON.parse(data);
      page.push(frame);
      if (frame.type === 'at' && page.length === 1 && frame.cursor === cursor) page = [];
      if (!page.length || ![...OVER, 'at'].includes(frame.type)) return;
      cursor = frame.cursor;
      pages.push({ ms: Math.round(performance.now() - begun), cursor, frames: page });
      page = [];
      if (OVER.includes(frame.type) || until?.(pages.at(-1))) done(pages);
    };
    socket.send(JSON.stringify({ id: 1, type: 'follow', local: 'local', remote: 'masscan', job, after }));
  });
}

/**
 * One session on a scanner of its own: a scan that is already over, then the reader's, which
 * `finish` brings to its end. Gives the answers, what `finish` gave, and the two jobs.
 */
async function session(end, finish) {
  const real = await start();
  const server = await weapon({ local: 'local', config(dir) {
    const file = join(dir, 'engagement.toml');
    writeFileSync(file, grant(ENDS));
    return `engagement = '${file}'\n${joined('masscan', real.url, ['masscan_scan_start', 'masscan_jobs_cancel'])}`;
  } });
  const answers = [];
  /** Ask, and keep the answer for the time of the job it belongs to; for any time without one. */
  async function keep(when, name, input) {
    const headers = { 'content-type': 'application/json', authorization: 'Bearer local' };
    const answer = await fetch(`${server.url}${name}`, { method: 'POST', headers, body: JSON.stringify(input) });
    const told = await answer.json();
    answers.push({ ...(when && { when }), name, input, status: answer.status, told });
    return told;
  }
  try {
    const socket = new WebSocket(`${server.url.replace('http', 'ws')}live`);
    const hello = await new Promise((done) => { socket.onmessage = ({ data }) => done(JSON.parse(data)); });
    // The form begins with the example of the schema; here it begins with the scan that was recorded.
    const scan = hello.operations.find((one) => one.name === 'scan').input;
    const example = { ...scan.examples[0], ...jobs, action: { ...scan.examples[0].action, offline: true } };
    scan.examples = [example];
    const wanted = (more, plan) => ({ ...example, action: { ...example.action, ...more }, plan });
    await keep(null, 'engagement', {});
    await keep(null, 'scan', wanted({}, true));
    // Two scans that leave the engagement: another network and another port.
    await keep(null, 'scan', wanted({ targets: ['198.51.100.0/28'] }, true));
    await keep(null, 'scan', wanted({ ports: '80,8080' }, true));
    const earlier = (await keep('never', 'scan', wanted({ ports: '22,80,443' }, false))).id;
    await follow(socket, earlier, 0);
    await keep('none', 'jobs', jobs);
    await keep(null, 'records', { ...jobs, job: earlier, offset: 0 });
    await keep(null, 'compare', { ...jobs, before: earlier, after: earlier });
    const { id: job } = await keep('idle', 'scan', wanted({}, false));
    const look = async (when) => {
      await keep(when, 'records', { ...jobs, job, offset: 0 });
      for (const [before, after] of [[earlier, job], [job, earlier], [job, job]]) await keep(when, 'compare', { ...jobs, before, after });
      return (await keep(when, 'jobs', jobs)).jobs;
    };
    const told = await finish({ socket, job, look, keep });
    const known = await look(end);
    socket.close();
    return { hello, told, answers: answers.filter(({ when }) => when !== 'never'), jobs: [job, earlier].map((id) => known.find((one) => one.id === id)) };
  } finally {
    server.end();
    real.end();
  }
}

const whole = await session('succeeded', async ({ socket, job, look }) => {
  const run = follow(socket, job, 0);
  await look('running');
  return { run: await run };
});
// The same again: left for a while, followed again from there, and then stopped.
const short = await session('cancelled', async ({ socket, job, keep }) => {
  const seen = await follow(socket, job, 0, ({ frames }) => frames.some((one) => one.data?.percent === 100));
  const left = new Promise((done) => {
    socket.onmessage = ({ data }) => {
      const { id, ...frame } = JSON.parse(data);
      if (frame.type === 'followed') done(frame);
    };
  });
  socket.send(JSON.stringify({ id: 1, type: 'unfollow' }));
  const unfollowed = await left;
  const stopped = follow(socket, job, seen.at(-1).cursor);
  await keep('running', 'stop', { ...jobs, job });
  return { unfollowed, stopped: await stopped };
});
// To the reader both sessions are one, in which the job is stopped or not: the second one takes
// over the ids and the times of the first.
let ending = JSON.stringify({ ...short.told, answers: short.answers.filter(({ when, name }) => when === 'cancelled' || name === 'stop') });
short.jobs.forEach(({ id, created }, i) => {
  ending = ending.replaceAll(id, whole.jobs[i].id).replaceAll(created, whole.jobs[i].created);
});
const { answers, unfollowed, stopped } = JSON.parse(ending);
const { type, version, introspect, operations, scanners } = whole.hello;
const out = { hello: { type, version, introspect, operations, scanners }, answers: [...whole.answers, ...answers], ...whole.told, unfollowed, stopped };

/** The form of a value: its fields and their kinds, whatever stands in them. */
function form(value) {
  if (Array.isArray(value)) return [...new Set(value.map((one) => JSON.stringify(form(one))))].sort();
  if (value === null || typeof value !== 'object') return typeof value;
  return Object.fromEntries(Object.keys(value).sort().map((key) => [key, form(value[key])]));
}
/** What must stay: the operations word for word, and of an answer its status and its form. */
const forms = ({ hello, answers, run, unfollowed, stopped }) => ({
  hello: JSON.stringify([hello.operations, hello.scanners]),
  ...Object.fromEntries(answers.map(({ when, name, status, told }, i) => [`${i} ${name}`, JSON.stringify([when, status, form(told)])])),
  events: JSON.stringify(form([...run, ...stopped].flatMap(({ frames }) => frames).concat(unfollowed))),
});

if (process.argv.includes('--check')) {
  const [kept, now] = [forms(JSON.parse(readFileSync(FILE, 'utf8'))), forms(out)];
  const other = Object.keys({ ...kept, ...now }).filter((name) => kept[name] !== now[name]);
  for (const name of other) console.error(`${name}\n  kept ${kept[name]}\n  now  ${now[name]}`);
  if (other.length) throw new Error(`the recorded console answers in another form: ${other.join(', ')}; run node tests/console-record.mjs`);
  console.log(`console recording: ${out.answers.length} answers and ${out.run.length + out.stopped.length} pages of events have the form of the real ones`);
} else {
  writeFileSync(FILE, `${JSON.stringify(out, null, 1)}\n`);
}
