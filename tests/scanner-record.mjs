// What the real masscand answers, kept in tests/scanner.json for the stand-in of the browser
// tests (tests/scanner.mjs). `--check` asks again and refuses the record when the form of an
// answer has changed: invented answers once hid faults that only the real program showed.
import { readFileSync, writeFileSync } from 'node:fs';
import { banner, open, start, table } from './scanner-real.mjs';
import { covered } from './scanner.mjs';

const FILE = new URL('scanner.json', import.meta.url);
const at = table();
const names = at.arguments;
const asked = (targets, more = {}) => ({ [names.targets]: [targets], [names.ports]: '22,80', [names.rate]: 100, ...more });
const pointer = (value, place) => place.split('/').slice(1).reduce((v, key) => v?.[key], value);

const real = await start();
const out = {};
try {
  const listed = await real.ask('tools/list', {});
  // The tools of the table, one that scans at once and one that changes something.
  const wanted = JSON.stringify(at) + 'masscan_scan_run masscan_jobs_delete';
  // The scanner's own examples name a private network; what is published here names a documentation one.
  const example = (text) => text.replaceAll('10.0.0.', '198.51.100.');
  out.tools = JSON.parse(example(JSON.stringify(listed.tools.filter((tool) => wanted.includes(tool.name)))));
  const keep = async (name, tool, args) => {
    out[name] = await real.call(tool, args);
    return out[name].structuredContent;
  };
  await keep('plan', at.plan, asked('192.0.2.0/30'));
  await keep('refused', at.plan, asked('198.51.100.0/30'));
  // The stand-in counts out the addresses itself; here it has to come to what the scanner says.
  for (const [targets, exclude] of [
    [['192.0.2.0/28'], ['192.0.2.1']], [['192.0.2.0/30'], ['192.0.2.0/31']], [['192.0.2.5'], ['192.0.2.5']],
    [['192.0.2.0/30'], ['192.0.2.1-192.0.2.2']], [['192.0.2.8', '192.0.2.0/29', '192.0.2.4-192.0.2.12'], ['192.0.2.7-192.0.2.8', '192.0.2.250']],
  ]) {
    const told = (await real.call(at.plan, { [names.targets]: targets, [names.exclude]: exclude, [names.ports]: '80', [names.rate]: 100 })).structuredContent;
    const [theirs, ours] = [pointer(told, at.answer.ranges), covered(targets, exclude)].map((all) => JSON.stringify(all));
    if (theirs !== ours) throw new Error(`${targets} without ${exclude}: the scanner says ${theirs}, the stand-in ${ours}`);
  }
  real.finds([open('192.0.2.1', 22), open('192.0.2.1', 80), banner('192.0.2.1', 80, 'http', 'fixture'), {}]);
  real.hold(true);
  const job = pointer(await keep('start', at.start, asked('192.0.2.0/30', { [names.key]: 'k-1', [names.seconds]: 30 })), at.job);
  const { events } = at;
  const page = (after, limit) => ({ [events.job]: job, [events.after]: after, [events.limit]: limit, [events.wait]: 1000 });
  for (let after = 0, tries = 0; tries < 20; tries++) {
    const told = (await real.call(events.tool, page(after, 100))).structuredContent;
    after = pointer(told, events.cursor);
    if (JSON.stringify(told).includes('fixture')) break;
  }
  await keep('running', at.records.job_tool, { [at.records.job]: job });
  await keep('cancel', at.cancel, { [at.cancel_job]: job });
  for (let state = 'running'; events.jobs.open.includes(state);) state = pointer((await real.call(at.records.job_tool, { [at.records.job]: job })).structuredContent, at.records.state);
  await keep('events', events.tool, page(0, 100));
  await keep('jobs', events.jobs.tool, { [events.jobs.limit]: 10 });
  await keep('job', at.records.job_tool, { [at.records.job]: job });
  await keep('records', at.records.tool, { [at.records.job]: job, [at.records.offset]: 0, [at.records.limit]: 2 });
  await keep('unknown', at.records.job_tool, { [at.records.job]: '20260101000000-000000000000' });
} finally {
  real.end();
}

/** The form of a value: its fields and their kinds, whatever stands in them. */
function form(value) {
  if (Array.isArray(value)) return [...new Set(value.map((one) => JSON.stringify(form(one))))].sort();
  if (value === null || typeof value !== 'object') return typeof value;
  return Object.fromEntries(Object.keys(value).sort().map((key) => [key, form(value[key])]));
}
/** The tools as they are; of an answer what the server says in fields, not its text for people. */
const forms = (all) => Object.fromEntries(Object.entries(all).map(([name, one]) => [name, JSON.stringify(name === 'tools' ? one : { error: !!one.isError, told: form(one.structuredContent) })]));

if (process.argv.includes('--check')) {
  const [kept, now] = [forms(JSON.parse(readFileSync(FILE, 'utf8'))), forms(out)];
  const other = Object.keys({ ...kept, ...now }).filter((name) => kept[name] !== now[name]);
  for (const name of other) console.error(`${name}\n  kept ${kept[name]}\n  now  ${now[name]}`);
  if (other.length) throw new Error(`the scanner answers in another form: ${other.join(', ')}; run node tests/scanner-record.mjs`);
  console.log(`scanner record: ${Object.keys(out).length} answers have the form of the real scanner's`);
} else {
  const lines = Object.entries(out).map(([name, one]) => ` ${JSON.stringify(name)}: ${JSON.stringify(one)}`);
  writeFileSync(FILE, `{\n${lines.join(',\n')}\n}\n`);
}
