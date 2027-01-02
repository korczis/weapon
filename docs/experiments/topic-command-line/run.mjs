// Which setting wins when a configuration file, the environment and an option disagree, and what a script
// that starts weapon gets back: the exit code, standard output and standard error of one case after another.
// Usage: node docs/experiments/topic-command-line/run.mjs <weapon binary> [--write]
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary> [--write]');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const published = new URL('published.json', import.meta.url);
const dir = realpathSync(mkdtempSync(join(tmpdir(), 'command-line-')));
const bare = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_')));

const run = (args, env = {}) => {
  const ended = spawnSync(weapon, args, { cwd: dir, env: { ...bare, ...env }, encoding: 'utf8', timeout: 30000 });
  if (ended.error) throw ended.error;
  return ended;
};
const file = (name, text) => {
  const path = join(dir, name);
  mkdirSync(join(path, '..'), { recursive: true });
  writeFileSync(path, text);
  return path;
};
/** A configuration, with its log in the folder of this experiment. */
const config = (name, text) => file(`${name}.toml`, `audit_log = "${join(dir, 'audit.jsonl')}"\n${text}`);
const names = (ended) => ended.stdout.split('\n').filter(Boolean).map((line) => line.trim().split(/\s+/).at(-1)).sort();

/** Every way to set or leave out the sources of one setting, and which of them was followed. */
function root() {
  const all = {};
  for (const source of ['file', 'variable', 'option']) file(`${source}/justfile`, `from-${source}:\n\t@true\n`);
  for (let set = 1; set < 8; set++) {
    const has = { file: set & 1, variable: set & 2, option: set & 4 };
    const args = ['--config', config('root', has.file ? `root = "${join(dir, 'file')}"\n` : '')];
    if (has.option) args.push('--root', join(dir, 'option'));
    const [won] = names(run([...args, 'list'], has.variable ? { WEAPON_ROOT: join(dir, 'variable') } : {}));
    all[Object.keys(has).filter((source) => has[source]).join(' + ')] = won.replace('from-', '');
  }
  return all;
}

/** A switch is on or off for each value in the file and each in the environment. */
function toggle(mode, variable) {
  const all = {};
  // Without a token of its own the gate exec stays closed whatever the switch says.
  const empty = `root = "${join(dir, 'empty')}"\nexec_token = "a-token-for-this-experiment-only-0"\n`;
  mkdirSync(join(dir, 'empty'), { recursive: true });
  for (const [inFile, text] of [['left out', ''], ['false', `[modes]\n${mode} = false\n`], ['true', `[modes]\n${mode} = true\n`]]) {
    for (const value of ['unset', '0', '1']) {
      const told = run(['--config', config(mode, empty + text), 'summary'], value === 'unset' ? {} : { [variable]: value });
      all[`${inFile}, ${value}`] = JSON.parse(told.stdout).modes[mode] ? 'on' : 'off';
    }
  }
  return all;
}

/** What came over a stream: nothing, one JSON value, or words. */
const kind = (text) => {
  if (text === '') return 'nothing';
  try { JSON.parse(text); return 'JSON'; } catch { return 'text'; }
};
const row = ({ status, signal, stdout, stderr }) => ({ code: status ?? signal, out: kind(stdout), err: kind(stderr) });

const TREE = `
fine:
	@echo done
one:
	@exit 1
two:
	@exit 2
three:
	@echo broken >&2; exit 3
killed:
	@kill -9 $PPID
high:
	@git push
`;

/** The same command, whose reader has gone before the answer comes. */
const unread = (args) => new Promise((done, failed) => {
  const child = spawn(weapon, args, { cwd: dir, env: bare, stdio: ['ignore', 'pipe', 'pipe'] });
  child.stdout.destroy();
  let stderr = '';
  child.stderr.setEncoding('utf8').on('data', (text) => { stderr += text; });
  child.on('error', failed).on('close', (status, signal) => done({ status, signal, stdout: '', stderr }));
});

async function answers() {
  file('tree/justfile', TREE);
  const args = ['--config', config('tree', `root = "${join(dir, 'tree')}"\n`)];
  const id = Object.fromEntries(JSON.parse(run([...args, 'discover']).stdout).map((c) => [c.name, c.id]));
  const ask = (...more) => row(run([...args, ...more]));
  return {
    'the list': ask('discover'),
    'a recipe that succeeds': ask('invoke', id.fine),
    'a recipe that ends with 1': ask('invoke', id.one),
    'a recipe that ends with 2': ask('invoke', id.two),
    'a recipe that ends with 3': ask('invoke', id.three),
    'a recipe that a signal ends': ask('invoke', id.killed),
    'a recipe that weapon refuses': ask('invoke', id.high),
    'an unknown recipe': ask('invoke', 'nobody'),
    'an option that is none': ask('invoke', '--nonsense'),
    'a variable that cannot be read': row(run([...args, 'discover'], { WEAPON_ELEVATED: 'TRUE' })),
    'a configuration that is not there': row(run(['--config', join(dir, 'none.toml'), 'discover'])),
    'the list, and nobody reads it': row(await unread([...args, 'discover'])),
    'a recipe that ends with 3, and nobody reads it': row(await unread([...args, 'invoke', id.three])),
  };
}

try {
  const result = {
    root: root(),
    elevated: toggle('elevated', 'WEAPON_ELEVATED'),
    exec: toggle('exec', 'WEAPON_EXEC'),
    answers: await answers(),
  };
  console.log(JSON.stringify(result, null, 2));
  if (process.argv[3] === '--write') writeFileSync(published, `${JSON.stringify(result, null, 2)}\n`);
  const same = isDeepStrictEqual(result, JSON.parse(readFileSync(published, 'utf8')));
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}
