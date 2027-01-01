// Five kinds of drift behind an unchanged pipeline, and which of four signals notices each.
// Usage: node docs/experiments/pipeline-drift/run.mjs <path to the weapon binary>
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
const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '../../..');
const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'pipeline-drift-')));
const env = Object.fromEntries(
  Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_')),
);

const run = (command, args, cwd) => {
  const result = spawnSync(command, args, { cwd, env, encoding: 'utf8', timeout: 20000 });
  if (result.error || result.status === null) {
    throw new Error(`${path.basename(command)} failed: ${result.error ?? result.signal}`);
  }
  return result;
};
const must = (result) => {
  if (result.status !== 0) throw new Error(result.stderr);
  return result.stdout;
};

const sourceHash = (lab) => fs.readdirSync(lab, { recursive: true })
  .filter((name) => /(^|\/)(justfile|scripts\/[^/]+)$/.test(name) && !name.startsWith('.weapon'))
  .sort()
  .map((name) => {
    const body = fs.readFileSync(path.join(lab, name));
    return `${name} ${createHash('sha256').update(body).digest('hex')}`;
  })
  .join('\n');

const observe = (name, change = () => {}) => {
  const lab = path.join(tmp, name);
  must(run('bash', [path.join(repo, 'demo/gen-lab.sh'), lab]));
  change(lab);
  const call = (...args) => run(weapon, ['--root', lab, ...args], lab);
  const files = sourceHash(lab);
  const catalog = must(call('discover')).replaceAll(lab, 'LAB');
  const message = call('rhai', path.join(repo, 'demo/pipelines/pivot-map.rhai')).stdout;
  const log = fs.readFileSync(path.join(lab, '.weapon/audit.jsonl'), 'utf8')
    .replace(/"(ts|prev|of|salt)":"[^"]*"/g, '"$1":"T"').replace(/"ms":\d+/g, '"ms":D');
  // What was asked, as the paper compared it. The lines with an end came later.
  const asked = log.split('\n').filter((line) => !line.includes('"of":')).join('\n');
  const { status } = call('rhai', path.join(here, 'strict.rhai'));
  const strict = status === 0 ? 'completed' : 'stopped';
  return { message, log: asked, catalog, files, strict, ends: log };
};

const edit = (from, to) => (lab) => {
  const file = path.join(lab, 'deploy/justfile');
  const text = fs.readFileSync(file, 'utf8');
  if (!from.test(text)) throw new Error(`the lab no longer matches: ${from}`);
  fs.writeFileSync(file, text.replace(from, to));
};
const addScript = (name) => (lab) => {
  const file = path.join(lab, name);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, 'echo "[lab] another script"\n');
};

const PUBLISHED = JSON.parse(fs.readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const signals = ['message', 'log', 'catalog', 'files'];
const drifts = [
  ['recipe body edited', edit(/would deploy build to prod/, 'other action on prod')],
  ['recipe fails with code 3', edit(/@echo "\[lab\] would deploy build to prod.*/, '@exit 3')],
  ['recipe renamed', edit(/^prod:/m, 'production:')],
  ['same name found first', addScript('aaa/scripts/ssh-pivot.sh')],
  ['unrelated script added', addScript('scripts/extra.sh')],
];

let differences = 0;
const report = (label, observed, expected) => {
  const same = observed === expected;
  differences += same ? 0 : 1;
  console.log(`${same ? 'same  ' : 'DIFFER'} ${label.padEnd(26)} ${observed}`);
};

try {
  console.log(`Signal differs from the unchanged run: ${signals.join(', ')} | strict pipeline`);
  const base = observe('base');
  report('unchanged', `${base.message.includes('pivot-map complete')} | ${base.strict}`,
    'true | completed');
  const noticed = signals.map(() => 0);
  const byEnds = [];
  drifts.forEach(([label, change], index) => {
    const drifted = observe(`drift-${index + 1}`, change);
    const verdicts = signals.map((signal, column) => {
      const differs = drifted[signal] !== base[signal];
      noticed[column] += differs ? 1 : 0;
      return differs ? 'yes' : 'no';
    });
    if (drifted.ends !== base.ends) byEnds.push(label);
    report(label, `${verdicts.join(' ')} | ${drifted.strict}`, PUBLISHED.drifts[label]);
  });
  report(`noticed, of ${drifts.length}`, noticed.join(' '), PUBLISHED.noticed.join(' '));
  report('log with ends', byEnds.join(', '), PUBLISHED.log_with_ends.join(', '));
  report('drifts tried', String(drifts.length), String(PUBLISHED.count));
  console.log(
    differences ? `${differences} result(s) differ from the paper` : 'equal to the paper',
  );
  process.exitCode = differences ? 1 : 0;
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
