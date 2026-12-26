// Derive what `weapon serve` embeds for /editor and what the site's editor loads:
// CodeMirror as one file, the words of site/i18n with the examples of examples/pipelines, and
// the styles. The result in crates/weapon/assets is committed, so the crate builds without
// Node; `--check` refuses it when it is not what the sources give.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { buildSync } from 'esbuild';

const ROOT = join(import.meta.dirname, '..');
const OWN = join(ROOT, 'crates/weapon/assets');
const check = process.argv.includes('--check');
const to = check ? mkdtempSync(join(tmpdir(), 'weapon-editor-')) : OWN;

buildSync({
  entryPoints: [join(ROOT, 'site/editor/codemirror.mjs')], outfile: join(to, 'codemirror.js'),
  bundle: true, minify: true, format: 'iife', target: 'es2022', legalComments: 'none', logLevel: 'warning',
  banner: { js: '/*! CodeMirror 6, MIT licence, Marijn Haverbeke and others, https://codemirror.net */' },
});
const words = (lang) => JSON.parse(readFileSync(join(ROOT, `site/data/${lang}.json`), 'utf8')).labs.editor;
const from = join(ROOT, 'examples/pipelines');
const examples = readdirSync(from).sort().map((name) => ({ name, script: readFileSync(join(from, name), 'utf8') }));
writeFileSync(join(to, 'editor-data.json'), `${JSON.stringify({ en: words('en'), cs: words('cs'), examples }, null, 1)}\n`);
execFileSync(join(ROOT, 'node_modules/.bin/tailwindcss'),
  ['--input', join(ROOT, 'styles/editor.css'), '--output', join(to, 'editor.css'), '--minify'], { stdio: ['ignore', 'ignore', 'inherit'] });

if (check) {
  const stale = readdirSync(to).filter((f) => !readFileSync(join(to, f)).equals(readFileSync(join(OWN, f))));
  rmSync(to, { recursive: true });
  if (stale.length) {
    console.error(`editor-build: stale in crates/weapon/assets: ${stale.join(', ')}; run node scripts/editor-build.mjs`);
    process.exit(1);
  }
}
mkdirSync(join(ROOT, 'site/static/assets/vendor'), { recursive: true });
copyFileSync(join(OWN, 'codemirror.js'), join(ROOT, 'site/static/assets/vendor/codemirror.js'));
copyFileSync(join(OWN, 'editor-data.json'), join(ROOT, 'site/data/editor.json'));
