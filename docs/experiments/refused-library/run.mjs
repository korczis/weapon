// When the code of a native plugin runs, measured with a library that leaves a mark when it is opened: for the
// list, for a call without elevated mode, and for three calls in elevated mode, two of which weapon refuses.
// Usage: node docs/experiments/refused-library/run.mjs <weapon binary>
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary>');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const source = fileURLToPath(new URL('library.c', import.meta.url));

const dir = realpathSync(mkdtempSync(join(tmpdir(), 'refused-library-')));
const [root, plugins, mark, program] = ['tree', 'plugins', 'library-ran', 'program-ran'].map((n) => join(dir, n));
try {
  mkdirSync(root);
  mkdirSync(plugins);
  writeFileSync(join(dir, 'weapon.toml'), `plugins_dir = "${plugins}"\n`);
  const library = join(plugins, 'libp.so');
  const build = (version) => execFileSync('cc', [
    '-shared', '-fPIC', `-DMARK="${mark}"`, `-DPROGRAM="${program}"`, `-DVERSION=${version}`, '-o', library, source,
  ]);
  const describe = (file) => writeFileSync(`${library}.json`, JSON.stringify({
    name: 'p', capabilities: [{ id: 'say', name: 'say', program: 'touch', args: [file] }],
  }));
  /** What ran during one command, and whether weapon took the command for a success. */
  const during = (args, elevated = false) => {
    for (const file of [mark, program]) rmSync(file, { force: true });
    const env = { ...process.env, WEAPON_CONFIG: join(dir, 'weapon.toml'), WEAPON_ELEVATED: elevated ? '1' : '0' };
    const ended = spawnSync(weapon, ['--root', root, ...args], { cwd: dir, env, encoding: 'utf8' });
    return { accepted: ended.status === 0, library: existsSync(mark), program: existsSync(program) };
  };
  const call = ['invoke', 'plugin-p-say'];

  build(1);
  describe(program);
  const result = { list: during(['discover']), closed: during(call), same: during(call, true) };
  describe('/another/file');
  result.another = during(call, true);
  describe(program);
  build(7);
  result.version = during(call, true);

  for (const [name, row] of Object.entries(result)) console.log(name.padEnd(8), JSON.stringify(row));
  const same = isDeepStrictEqual(result, PUBLISHED);
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}
