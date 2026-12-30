// The features of .ai/repo/features against every surface (rule
// fleet.capability-exists-on-every-surface). What weapon has is asked of the program: its commands,
// its OpenAPI document, its MCP tools and its Rhai functions. What a reader sees is read from the
// built site. A feature's "Made of" list only says which of those belong to it.
//
// Refused: an entry point no feature names, a name the program does not have, and a feature that is
// missing from a surface, unless its file says why the surface does not apply or the baseline,
// which only shrinks, lists the gap with its issue.
//
//   node scripts/gates/existence.mjs [--write]   needs target/debug/weapon and site/public (just site)
//     --write renews the matrix in .ai/repo/features/README.md

import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { verdict } from './baseline.mjs';

const ROOT = join(import.meta.dirname, '../..');
const FEATURES = '.ai/repo/features';
const BASELINE = 'scripts/gates/existence-baseline.json';
const MARKS = ['<!-- matrix -->', '<!-- /matrix -->'];
/** The entry points, by the surface they belong to and the word a feature lists them under. */
const KINDS = { command: 'Commands', http: 'Routes', mcp: 'Tools', rhai: 'Functions' };
/** `webmcp` has no list of its own: a feature is there when one of its tools is offered to a page. */
const COLUMNS = [...Object.keys(KINDS), 'webmcp', 'tested', 'documented', 'enforced', 'explained', 'landing', 'lab', 'production'];

/** What the program says it has. */
export function program(root) {
  const weapon = (args, input = '') => {
    const target = process.env.CARGO_TARGET_DIR || join(root, 'target');
    const all = ['--config', 'site/weapon.site.toml', '--root', '.', ...args];
    const { status, stdout } = spawnSync(join(target, 'debug/weapon'), all, { cwd: root, encoding: 'utf8', input });
    if (status !== 0) throw new Error(`weapon ${args.join(' ')} did not answer: cargo build -p weapon`);
    return stdout;
  };
  const ask = (id, method, params = {}) => JSON.stringify({ jsonrpc: '2.0', id, method, params });
  const asked = [ask(1, 'tools/list'), ask(2, 'tools/call', { name: 'weapon_rhai_functions', arguments: {} })];
  const answers = weapon(['mcp'], `${asked.join('\n')}\n`).split('\n').filter((l) => l.startsWith('{')).map((l) => JSON.parse(l).result);
  const listed = weapon(['--help']).split('Commands:')[1].split('Options:')[0];
  return {
    command: [...listed.matchAll(/^ {2}([a-z]\S*)/gm)].map((m) => m[1]).filter((c) => c !== 'help'),
    http: Object.keys(JSON.parse(weapon(['openapi'])).paths),
    mcp: answers[0].tools.map((t) => t.name),
    webmcp: answers[0].tools.filter((t) => t._meta?.['weapon/operation']).map((t) => t.name),
    rhai: JSON.parse(answers[1].content[0].text).map((f) => f.name),
  };
}

/** One feature file: what it is made of, its documents and rules, and the reasons it gives. */
export function feature(id, text) {
  const listed = (pattern) => (pattern.exec(text)?.[1] ?? '').split(',').map((w) => w.trim()).filter(Boolean);
  const parts = Object.fromEntries(Object.entries(KINDS).map(([kind, word]) => [kind, listed(new RegExp(`^- ${word}: (.+)$`, 'm'))]));
  const reasons = Object.fromEntries([...text.matchAll(/^- ([a-z]+): not applicable, (.+)$/gm)].map((m) => [m[1], m[2]]));
  const strange = Object.keys(reasons).filter((column) => !COLUMNS.includes(column));
  if (strange.length) throw new Error(`${FEATURES}/${id}.md: no such surface: ${strange.join(', ')}`);
  return { id, parts, reasons, topic: listed(/^- Topic: (.+)$/m)[0], sources: listed(/^- Source: (.+)$/m),
    docs: listed(/^docs: \[(.*)\]$/m), rules: listed(/^rules: \[(.*)\]$/m), title: /^short_title: (.+)$/m.exec(text)?.[1] ?? id };
}

/** The tests of the repository in one text: Rust tests, unit tests inside the sources, scripts. */
function tests(root) {
  const under = (folder, end) => readdirSync(join(root, folder), { recursive: true }).filter((f) => f.endsWith(end)).map((f) => join(folder, f)).sort();
  const sources = under('crates', '.rs').filter((f) => !f.includes('/benches/'));
  const own = (file) => {
    const text = readFileSync(join(root, file), 'utf8');
    return file.includes('/src/') ? text.split('#[cfg(test)]').slice(1).join('\n') : text;
  };
  return [...sources, ...under('tests', '.mjs'), ...under('demo/tests', '.sh')].map(own).join('\n');
}

/** Does a test use this entry point? `everywhere` puts one question through all four surfaces. */
export function used(kind, name, text) {
  const word = kind === 'http' ? name.slice(1) : name.replace('weapon_', '');
  const path = word.replace(/\{.*\}/, '[^"`]+');
  const forms = {
    command: `"${name}"|\\$BIN[^\\n]*\\s${name}\\b`,
    http: `["\`}]/${path}["\`?]`,
    mcp: `"${name}"`,
    rhai: `\\b${name}\\(`,
  };
  return new RegExp(`${forms[kind]}|everywhere\\(\\s*"${path}"`).test(text);
}

/** Does a page or a document say how the feature is reached: the whole call, or the name in code marks? */
export function said({ parts, sources }, text) {
  const calls = { command: (n) => `weapon ${n}`, http: (n) => n, mcp: (n) => n, rhai: (n) => `${n}(` };
  const forms = Object.entries(parts).flatMap(([kind, names]) => names.flatMap((n) => [calls[kind](n), `\`${n}\``, `<code>${n}</code>`]));
  return [...forms, ...sources].some((form) => text.includes(form));
}

/** For one feature, what is missing on each surface; an empty text where nothing is. */
export function row(one, has, seen) {
  const first = (checks) => checks.find(Boolean) || '';
  const page = (lang) => seen.site(`${lang}topics/${one.topic}/index.html`);
  const both = (check) => first(['', 'cs/'].map(check));
  const cells = Object.fromEntries(Object.keys(KINDS).map((kind) => [kind, one.parts[kind].length ? '' : `no entry point on this surface (${KINDS[kind]})`]));
  const untested = [...Object.entries(one.parts).flatMap(([kind, names]) => names.filter((n) => !used(kind, n, seen.tests))),
    ...one.sources.filter((file) => !seen.file(file).includes('#[cfg(test)]'))];
  cells.webmcp = one.parts.mcp.some((name) => has.webmcp.includes(name)) ? '' : 'none of its tools is offered to the agent of a browser (WebMCP)';
  cells.tested = untested.length ? `no test uses ${untested.join(', ')}` : '';
  // A list the program writes names everything, so it proves nothing about a document.
  const written = (file) => seen.file(file).replace(/<!-- derived:[\s\S]*?<!-- \/derived -->/g, '');
  cells.documented = one.docs.length ? first(one.docs.map((d) => !said(one, written(d)) && `${d} does not say how it is reached`)) : 'no document';
  cells.enforced = one.rules.length ? first(one.rules.map((r) => !seen.file(`.ai/repo/rules/project/${r.replace('project.', '')}.v1.md`) && `no rule ${r}`)) : 'no project rule';
  cells.explained = both((lang) => !said(one, page(lang)) && `${lang}topics/${one.topic ?? ''} does not say how it is reached`);
  cells.landing = both((lang) => !seen.site(`${lang}index.html`).includes(`/${lang}topics/${one.topic}/"`) && `${lang || 'en'} landing does not link to it`);
  cells.lab = both((lang) => !page(lang).includes('data-lab=') && `${lang}topics/${one.topic ?? ''} has nothing to try`);
  // The audit of production opens every page of the sitemap, after each deploy.
  cells.production = both((lang) => !seen.site('sitemap.xml').includes(`/${lang}topics/${one.topic}/<`) && `${lang}topics/${one.topic ?? ''} is not in the sitemap production is checked by`);
  return cells;
}

/** Every finding, and the matrix as Markdown. */
export function judge(features, has, seen) {
  const findings = [];
  const exempt = [];
  const add = (check, finding) => findings.push({ check, finding });
  for (const kind of Object.keys(KINDS)) {
    const names = has[kind];
    for (const name of names) {
      if (!features.some((f) => f.parts[kind].includes(name))) add(`registry.${kind}`, `no feature names ${name}`);
    }
    for (const f of features) {
      for (const name of f.parts[kind].filter((n) => !names.includes(n))) add(`${f.id}.${kind}`, `the program has no ${name}`);
    }
  }
  const lines = features.map((f) => {
    const cells = row(f, has, seen);
    const marks = COLUMNS.map((column) => {
      const reason = f.reasons[column];
      if (reason && !cells[column]) add(`${f.id}.${column}`, `is there, and the file says it does not apply: ${reason}`);
      if (!reason && cells[column]) add(`${f.id}.${column}`, cells[column]);
      if (!cells[column]) return 'yes';
      if (reason) exempt.push(`${f.id}.${column}`);
      return reason ? 'n/a' : 'gap';
    });
    return `| [${f.title}](${f.id}.md) | ${marks.join(' | ')} |`;
  });
  const head = `| Feature | ${COLUMNS.join(' | ')} |\n|${' --- |'.repeat(COLUMNS.length + 1)}`;
  return { findings, exempt, matrix: [head, ...lines].join('\n') };
}

export function main(options, root = ROOT, has = program(root)) {
  const text = (file) => (existsSync(join(root, file)) ? readFileSync(join(root, file), 'utf8') : '');
  if (!text('site/public/sitemap.xml')) throw new Error('site/public is not built: just site');
  const files = readdirSync(join(root, FEATURES)).filter((f) => f.endsWith('.md') && f !== 'README.md').sort();
  const features = files.map((f) => feature(f.replace('.md', ''), text(join(FEATURES, f))));
  const { findings, exempt, matrix } = judge(features, has, { file: text, site: (f) => text(join('site/public', f)), tests: tests(root) });
  // No count holds these back: whoever reads a run or a review does.
  console.log(`existence: ${exempt.length} surfaces do not apply, as the features' files say: ${exempt.join(', ')}`);
  const readme = join(FEATURES, 'README.md');
  const [before, rest] = text(readme).split(MARKS[0]);
  const renewed = `${before}${MARKS[0]}\n${matrix}\n${MARKS[1]}${rest.split(MARKS[1])[1]}`;
  if (options.includes('--write')) writeFileSync(join(root, readme), renewed);
  else if (renewed !== text(readme)) findings.push({ check: 'registry.matrix', finding: `${readme} is stale: node scripts/gates/existence.mjs --write` });
  return verdict('existence', root, BASELINE, findings);
}

if (process.argv[1]?.endsWith('/existence.mjs')) process.exitCode = main(process.argv.slice(2));
