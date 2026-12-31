// Twenty generated labs and four seeded changes: which artifacts agree after normalization.
// Usage: node docs/experiments/reproduce-finding/run.mjs <path to the weapon binary>
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <path to the weapon binary>');
  process.exit(2);
}
const weapon = path.resolve(process.argv[2]);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'reproduce-finding-')));
const env = Object.fromEntries(
  Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_')),
);
const PUBLISHED = JSON.parse(fs.readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const LABS = PUBLISHED.labs;

const run = (command, args, { cwd, mayFail = false } = {}) => {
  const result = spawnSync(command, args, { cwd, env, encoding: 'utf8', timeout: 20000 });
  if (result.error || (result.status !== 0 && !mayFail)) {
    throw new Error(`${path.basename(command)} failed: ${result.error ?? result.stderr}`);
  }
  return result.stdout;
};

const hash = (text) => createHash('sha256').update(text).digest('hex');

const labFiles = (lab) => fs.readdirSync(lab, { recursive: true })
  .filter((name) => !name.startsWith('.weapon') && fs.statSync(path.join(lab, name)).isFile())
  .sort()
  .map((name) => `${name} ${hash(fs.readFileSync(path.join(lab, name)))}`)
  .join('\n');

const observe = (name, change = () => {}) => {
  const lab = path.join(tmp, name);
  run('bash', [path.join(repo, 'demo/gen-lab.sh'), lab]);
  change(lab);
  const files = labFiles(lab);
  const call = (args, mayFail) => run(weapon, ['--root', lab, ...args], { cwd: lab, mayFail });
  const pipeline = (file) => call(['rhai', path.join(repo, 'demo/pipelines', file)], true);
  const catalog = call(['discover']);
  const output = pipeline('recon.rhai') + pipeline('pivot-map.rhai');
  const result = call(['invoke', 'local-deploy-just-prod'], true);
  const log = fs.readFileSync(path.join(lab, '.weapon/audit.jsonl'), 'utf8');
  return {
    raw: { files, catalog, log, output, result },
    normalized: {
      files,
      catalog: catalog.replaceAll(lab, 'LAB'),
      // The time, the duration and, because of them, the hash of the line before.
      log: log.replace(/"(ts|prev|of|salt)":"[^"]*"/g, '"$1":"T"').replace(/"ms":\d+/g, '"ms":D'),
      output,
      result: result.replace(/"duration_ms": \d+/, '"duration_ms": D'),
    },
  };
};

const edit = (from, to) => (lab) => {
  const file = path.join(lab, 'deploy/justfile');
  const text = fs.readFileSync(file, 'utf8');
  if (!text.includes(from)) throw new Error(`the lab no longer contains: ${from}`);
  fs.writeFileSync(file, text.replace(from, to));
};
const addScript = (name) => (lab) => {
  const file = path.join(lab, name);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, 'echo "[lab] another script"\n');
};

let differences = 0;
const report = (label, observed, expected) => {
  const same = observed === expected;
  differences += same ? 0 : 1;
  console.log(`${same ? 'same  ' : 'DIFFER'} ${label.padEnd(24)} ${observed}`);
};

try {
  const labs = Array.from({ length: LABS }, (_, index) => observe(`lab-${index + 1}`));
  const distinct = (form, artifact) => new Set(labs.map((lab) => lab[form][artifact])).size;
  console.log(`Distinct files among ${LABS} labs`);
  for (const [artifact, [raw, normalized]] of Object.entries(PUBLISHED.distinct)) {
    const counts = ['raw', 'normalized'].map((form) => distinct(form, artifact));
    report(artifact, `raw ${counts[0]}, normalized ${counts[1]}`, `raw ${raw}, normalized ${normalized}`);
  }
  report('result', `normalized ${distinct('normalized', 'result')}`, `normalized ${PUBLISHED.result}`);
  const groups = distinct('raw', 'result');
  console.log(`       result                   raw ${groups} (timing, not compared)`);

  const [first, second] = labs.map((lab) => lab.raw.catalog.trimEnd().split('\n'));
  const changed = first.filter((line, index) => line !== second[index]).length;
  report('lines in a catalog pair', `${changed} of ${first.length} differ`,
    `${PUBLISHED.lines_differ} of ${PUBLISHED.lines} differ`);

  console.log('Seeded changes against an unchanged lab: catalog, log, files');
  const base = labs[0].normalized;
  const seeds = [
    ['script added', addScript('scripts/extra.sh')],
    ['same name found earlier', addScript('aaa/scripts/ssh-pivot.sh')],
    ['recipe renamed', edit('\nprod:', '\nproduction:')],
    ['recipe body edited', edit('would deploy build to prod', 'other action on prod')],
  ];
  seeds.forEach(([label, change], index) => {
    const seeded = observe(`seed-${index + 1}`, change).normalized;
    const verdicts = ['catalog', 'log', 'files']
      .map((artifact) => (seeded[artifact] === base[artifact] ? 'equal' : 'differs'));
    report(label, verdicts.join(', '), PUBLISHED.seeds[label]);
  });
  console.log(
    differences ? `${differences} result(s) differ from the paper` : 'equal to the paper',
  );
  process.exitCode = differences ? 1 : 0;
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
