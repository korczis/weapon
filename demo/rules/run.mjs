// Plays the two runs of record.mjs, evaluates the detections of demo/detect over them and prints
// what each rule saw, missed and reported without need, and which steps no rule covers.
// Usage: node demo/rules/run.mjs <weapon binary> [--at-least N] [--among N]
//   --at-least   how many refused requests raise the alarm of refused-calls
//   --among      of how many last requests of the same caller

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { DETECT, detections } from './detections.mjs';
import { inFolder, ran, record } from './record.mjs';

/** Set together with the steps, before the first run, and left as it was when it raised a false alarm. */
export const REFUSALS = { at_least: 3, among: 10 };
/** The thresholds tried beside it: one more than the simulated intruder's refused requests. */
const TRIED = [1, 2, 3, 4, 5, 6, 7];

/** The names of callers that the probe for Linux reports. */
export function listed(probe = readFileSync(join(DETECT, 'weapon-lotl.bt'), 'utf8')) {
  const names = [...probe.matchAll(/\$p == "([^"]+)"/g)].map(([, name]) => name);
  if (!names.length) throw new Error('demo/detect/weapon-lotl.bt lists no name any more');
  return names;
}

/** Have weapon run the rules over recorded runs: for each rule a row for each step. */
export function evaluate(weapon, rules, runs) {
  const files = new Set(rules.map((rule) => rule.file));
  const text = [...files].map((file) => readFileSync(join(DETECT, file), 'utf8'));
  text.push(readFileSync(new URL('evaluate.rhai', import.meta.url), 'utf8'));
  return inFolder((dir) => {
    mkdirSync(join(dir, 'scripts'));
    writeFileSync(join(dir, 'scripts/recording.sh'), 'cat "$(dirname "$0")/../recording.json"\n');
    writeFileSync(join(dir, 'recording.json'), JSON.stringify({ rules, runs }));
    writeFileSync(join(dir, 'evaluate.rhai'), text.join('\n'));
    return JSON.parse(ran([weapon, '--root', dir, 'rhai', 'evaluate.rhai'], { cwd: dir })).answer;
  });
}

/** The rows of one rule in numbers. */
export function counted(rows) {
  const steps = (verdict) => rows.filter((row) => row.verdict === verdict).length;
  return { seen: steps('seen'), missed: steps('missed'), 'not covered': steps('not covered'),
    'false alarm': steps('false alarm'), quiet: steps('quiet') };
}

/** Play, evaluate and put together what is worth comparing. */
export function results(weapon, refusals = REFUSALS, runs = record(weapon)) {
  const all = detections();
  const inputs = { 'parent-name': { names: listed() }, 'refused-calls': refusals };
  const rules = all.filter((d) => d.rule).map(({ name, file, reads, techniques, rule }) => (
    { name, file, reads: reads[0], techniques, function: rule, input: inputs[name] }));
  const refused = rules.find((rule) => rule.name === 'refused-calls');
  const tried = TRIED.map((at_least) => ({ ...refused, input: { ...refusals, at_least } }));
  const answer = evaluate(weapon, [...rules, ...tried], runs);
  const steps = runs.flatMap((run) => run.steps);
  const verdicts = Object.fromEntries(rules.map((rule, i) => [rule.name, answer[i].map((row) => row.verdict)]));
  const of = (step) => Object.values(verdicts).map((list) => list[steps.indexOf(step)]);
  const hostile = steps.filter((step) => step.intruder);
  return {
    refusals,
    steps: steps.map((step) => step.name),
    verdicts,
    counts: Object.fromEntries(rules.map((rule, i) => [rule.name, counted(answer[i])])),
    uncovered: hostile.filter((s) => of(s).every((v) => v === 'not covered')).map((s) => s.name),
    unseen: hostile.filter((s) => of(s).includes('missed') && !of(s).includes('seen')).map((s) => s.name),
    thresholds: tried.map((rule, i) => {
      const { seen, 'false alarm': alarms } = counted(answer[rules.length + i]);
      return { at_least: rule.input.at_least, seen, false_alarms: alarms };
    }),
    pair: steps.filter((step) => step.caller).map((step) => ({
      caller: step.caller, purpose: step.intruder ? 'simulated intruder' : 'ordinary work',
      starts: step['process-starts'].length,
      parents: [...new Set(step['process-starts'].map((s) => s.parent))],
      verdict: verdicts['parent-name'][steps.indexOf(step)],
    })),
    not_evaluated: all.filter((d) => !d.rule).map((d) => d.name),
  };
}

const table = (head, rows) => {
  const wide = head.map((_, i) => Math.max(...[head, ...rows].map((row) => `${row[i]}`.length)));
  return [head, ...rows].map((row) => `  ${row.map((cell, i) => `${cell}`.padEnd(wide[i])).join('  ')}`.trimEnd()).join('\n');
};

/** The results as a reader gets them. */
export function told(r) {
  const names = Object.keys(r.verdicts);
  const { at_least, among } = r.refusals;
  return [
    `Each rule and step (refused-calls: at least ${at_least} of the last ${among} requests of a caller)`,
    table(['step', ...names], r.steps.map((step, i) => [step, ...names.map((name) => r.verdicts[name][i])])),
    '', 'Steps in numbers',
    table(['rule', ...Object.keys(r.counts[names[0]])], names.map((name) => [name, ...Object.values(r.counts[name])])),
    '', `Gaps, steps of the simulated intruder that no rule covers: ${r.uncovered.join(', ') || 'none'}`,
    `Covered, and no rule saw it: ${r.unseen.join(', ') || 'none'}`,
    `Not evaluated here, so nothing is known of them: ${r.not_evaluated.join(', ')}`,
    '', 'refused-calls with other thresholds, in steps',
    table(['at least', 'seen', 'false alarms'], r.thresholds.map((t) => [t.at_least, t.seen, t.false_alarms])),
    '', 'The paired run: the same recipes each time, and what parent-name says',
    table(['caller', 'purpose', 'parent', 'verdict'], r.pair.map((p) => [p.caller, p.purpose, p.parents.join(' '), p.verdict])),
    '', 'A synthetic lab, and rules by the authors of the steps. The numbers are of these steps and no rates.',
  ].join('\n');
}

/** The command line. */
export function main(args) {
  const { values, positionals } = parseArgs({ args, allowPositionals: true,
    options: { 'at-least': { type: 'string' }, among: { type: 'string' } } });
  if (positionals.length !== 1) throw new Error('usage: node demo/rules/run.mjs <weapon binary> [--at-least N] [--among N]');
  const number = (name, usual) => {
    const given = values[name] ?? `${usual}`;
    if (!/^[1-9]\d{0,3}$/.test(given)) throw new Error(`--${name} takes a whole number from 1 to 9999, not \`${given}\``);
    return Number(given);
  };
  const refusals = { at_least: number('at-least', REFUSALS.at_least), among: number('among', REFUSALS.among) };
  if (refusals.at_least > refusals.among) throw new Error('--at-least is more than --among, so no alarm could ever be raised');
  return told(results(resolve(positionals[0]), refusals));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    console.log(main(process.argv.slice(2)));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
