#!/usr/bin/env node
/*
 * Generate one page per capability (the owner's "every entity has its own page"
 * law) from site/data/capabilities.json, plus an index and a complete sitemap.
 * Derived, never hand-typed; every page carries the same Flowbite-Pro chrome as
 * the landing (collapsing navbar, sitemap footer, Flowbite JS, Alpine theme),
 * canonical, OG/Twitter and JSON-LD with a BreadcrumbList, and links back.
 * Run locally via `just site` (the self-hosted runner cannot run node); the
 * compiled output under site/c and the sitemap are committed.
 */
import { readFileSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));
const SITE = ROOT + '/site';
const BASE = 'https://korczis.github.io/weapon';
const KIND_LABELS = {
  just_recipe: 'just recipe', cargo_bin: 'cargo binary', script: 'script',
  mcp_server: 'MCP server', rhai_pipeline: 'Rhai pipeline', plugin: 'native plugin', exec: 'exec',
};

const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const slugify = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 60) || 'capability';

const caps = JSON.parse(readFileSync(SITE + '/data/capabilities.json', 'utf8'));
const seen = new Set();
for (const c of caps) {
  let s = slugify(c.id || c.name || 'capability');
  while (seen.has(s)) s += '-x';
  seen.add(s);
  c._slug = s;
  c._kind = KIND_LABELS[c.kind] || c.kind;
  // Always 50..170 chars, derived and stable.
  c._desc = `${c.name || c.id} — a ${c._kind} capability weapon discovered in this workspace, re-exposed over MCP, OpenAPI/Swagger and the CLI.`.slice(0, 168);
}

// Shared chrome (every generated page lives under /c/, so assets/home use ../).
const NAVBAR = `
  <nav class="fixed top-0 z-40 w-full border-b border-default bg-neutral-primary/90 backdrop-blur">
    <div class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2 px-4 py-2.5">
      <a href="../index.html" class="flex min-h-11 items-center gap-2.5" aria-label="weapon home">
        <span class="inline-flex h-9 w-9 items-center justify-center rounded-base bg-brand text-white"><svg class="h-5 w-5" viewBox="0 0 32 32" fill="none" aria-hidden="true"><path d="M8 9l4 14 4-10 4 10 4-14" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
        <span class="text-lg font-semibold text-heading">weapon</span>
      </a>
      <div class="flex items-center gap-1 lg:order-2">
        <button type="button" @click="toggle()" aria-label="Toggle dark mode" class="inline-flex h-11 w-11 items-center justify-center rounded-base text-body-subtle hover:bg-neutral-secondary hover:text-heading focus:outline-none focus:ring-4 focus:ring-brand-subtle">
          <svg x-show="!dark" class="h-5 w-5" fill="currentColor" viewBox="0 0 20 20" aria-hidden="true"><path d="M10 2a1 1 0 011 1v1a1 1 0 11-2 0V3a1 1 0 011-1zm4 8a4 4 0 11-8 0 4 4 0 018 0zm-.464 4.95l.707.707a1 1 0 001.414-1.414l-.707-.707a1 1 0 00-1.414 1.414zm2.12-10.607a1 1 0 010 1.414l-.706.707a1 1 0 11-1.414-1.414l.707-.707a1 1 0 011.414 0zM17 11a1 1 0 100-2h-1a1 1 0 100 2h1zm-7 4a1 1 0 011 1v1a1 1 0 11-2 0v-1a1 1 0 011-1zM5.05 6.464A1 1 0 106.465 5.05l-.708-.707a1 1 0 00-1.414 1.414l.707.707zm1.414 8.486l-.707.707a1 1 0 01-1.414-1.414l.707-.707a1 1 0 011.414 1.414zM4 11a1 1 0 100-2H3a1 1 0 000 2h1z"/></svg>
          <svg x-show="dark" x-cloak class="h-5 w-5" fill="currentColor" viewBox="0 0 20 20" aria-hidden="true"><path d="M17.293 13.293A8 8 0 016.707 2.707a8.001 8.001 0 1010.586 10.586z"/></svg>
        </button>
        <a href="https://github.com/korczis/weapon" class="inline-flex h-11 items-center gap-2 rounded-base bg-brand px-4 text-base font-medium text-white hover:bg-brand-strong focus:outline-none focus:ring-4 focus:ring-brand-subtle">
          <svg class="h-4 w-4" fill="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2a10 10 0 00-3.16 19.49c.5.09.68-.22.68-.48l-.01-1.7c-2.78.6-3.37-1.34-3.37-1.34-.46-1.16-1.11-1.47-1.11-1.47-.9-.62.07-.6.07-.6 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.09.63-1.34-2.22-.25-4.55-1.11-4.55-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.65 0 0 .84-.27 2.75 1.02a9.6 9.6 0 015 0c1.91-1.29 2.75-1.02 2.75-1.02.55 1.38.2 2.4.1 2.65.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.68-4.57 4.93.36.31.68.92.68 1.85l-.01 2.75c0 .27.18.58.69.48A10 10 0 0012 2z"/></svg>
          <span class="hidden sm:inline">GitHub</span>
        </a>
        <button type="button" data-collapse-toggle="navbar-menu" aria-controls="navbar-menu" aria-expanded="false" aria-label="Open main menu" class="inline-flex h-11 w-11 items-center justify-center rounded-base text-body-subtle hover:bg-neutral-secondary focus:outline-none focus:ring-4 focus:ring-brand-subtle lg:hidden">
          <svg class="h-5 w-5" fill="currentColor" viewBox="0 0 20 20" aria-hidden="true"><path fill-rule="evenodd" d="M3 5h14a1 1 0 010 2H3a1 1 0 110-2zm0 4h14a1 1 0 010 2H3a1 1 0 110-2zm0 4h14a1 1 0 010 2H3a1 1 0 010-2z" clip-rule="evenodd"/></svg>
        </button>
      </div>
      <div id="navbar-menu" class="hidden w-full lg:order-1 lg:flex lg:w-auto">
        <ul class="mt-3 flex flex-col gap-1 lg:mt-0 lg:flex-row lg:gap-1">
          <li><a href="../index.html#surfaces" class="block rounded-base px-3 py-3 min-h-11 flex items-center text-base font-medium text-body hover:bg-neutral-secondary hover:text-heading">Surfaces</a></li>
          <li><a href="index.html" class="block rounded-base px-3 py-3 min-h-11 flex items-center text-base font-medium text-body hover:bg-neutral-secondary hover:text-heading">Capabilities</a></li>
          <li><a href="../index.html#extend" class="block rounded-base px-3 py-3 min-h-11 flex items-center text-base font-medium text-body hover:bg-neutral-secondary hover:text-heading">Extend</a></li>
          <li><a href="../index.html#architecture" class="block rounded-base px-3 py-3 min-h-11 flex items-center text-base font-medium text-body hover:bg-neutral-secondary hover:text-heading">Architecture</a></li>
          <li><a href="https://github.com/korczis/weapon/wiki" class="block rounded-base px-3 py-3 min-h-11 flex items-center text-base font-medium text-body hover:bg-neutral-secondary hover:text-heading">Wiki</a></li>
        </ul>
      </div>
    </div>
  </nav>`;

const FOOTER = `
  <footer class="mt-20 border-t border-default bg-neutral-primary">
    <div class="mx-auto grid max-w-6xl gap-8 px-4 py-12 sm:grid-cols-2 lg:grid-cols-4">
      <div>
        <div class="flex items-center gap-2"><span class="inline-flex h-8 w-8 items-center justify-center rounded-base bg-brand text-white"><svg class="h-4 w-4" viewBox="0 0 32 32" fill="none" aria-hidden="true"><path d="M8 9l4 14 4-10 4 10 4-14" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span class="text-base font-semibold text-heading">weapon</span></div>
        <p class="mt-3 text-base text-body-subtle">A CEH &amp; purple-team toolkit for authorized dev workspaces, over MCP &amp; Swagger. For authorized targets only.</p>
      </div>
      <div>
        <h2 class="mb-3 text-base font-semibold uppercase tracking-wide text-heading">Project</h2>
        <ul class="space-y-2 text-base">
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="https://github.com/korczis/weapon">Source</a></li>
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="https://github.com/korczis/weapon/wiki">Wiki</a></li>
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="../index.html">Home</a></li>
        </ul>
      </div>
      <div>
        <h2 class="mb-3 text-base font-semibold uppercase tracking-wide text-heading">Docs</h2>
        <ul class="space-y-2 text-base">
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="https://github.com/korczis/weapon/blob/main/PAPER.md">Paper</a></li>
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="https://github.com/korczis/weapon/blob/main/TALK.md">Talk</a></li>
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="https://github.com/korczis/weapon/tree/main/demo">Demo</a></li>
        </ul>
      </div>
      <div>
        <h2 class="mb-3 text-base font-semibold uppercase tracking-wide text-heading">Capabilities</h2>
        <ul class="space-y-2 text-base">
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="index.html">All capabilities</a></li>
          <li><a class="flex min-h-11 items-center text-body hover:text-fg-brand hover:underline" href="../index.html#capabilities">Dashboard</a></li>
        </ul>
      </div>
    </div>
  </footer>
  <script defer src="../assets/vendor/flowbite.min.js"></script>
  <script defer src="../assets/alpine.min.js"></script>`;

function page(title, desc, canonical, crumbs, bodyHtml) {
  const breadcrumb = {
    '@context': 'https://schema.org', '@type': 'BreadcrumbList',
    itemListElement: crumbs.map((c, i) => ({ '@type': 'ListItem', position: i + 1, name: c.name, item: c.url })),
  };
  return `<!DOCTYPE html>
<html lang="en" x-data="{ dark: (localStorage.getItem('color-theme') ? localStorage.getItem('color-theme')==='dark' : matchMedia('(prefers-color-scheme: dark)').matches), toggle() { this.dark = !this.dark; try { localStorage.setItem('color-theme', this.dark ? 'dark' : 'light'); } catch(e){} } }" :class="{ 'dark': dark }">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${esc(title)}</title>
  <meta name="description" content="${esc(desc)}" />
  <link rel="canonical" href="${canonical}" />
  <meta name="robots" content="index, follow" />
  <meta property="og:type" content="website" />
  <meta property="og:site_name" content="weapon" />
  <meta property="og:title" content="${esc(title)}" />
  <meta property="og:description" content="${esc(desc)}" />
  <meta property="og:url" content="${canonical}" />
  <meta property="og:image" content="${BASE}/assets/og.png" />
  <meta property="og:image:width" content="1200" />
  <meta property="og:image:height" content="630" />
  <meta name="twitter:card" content="summary_large_image" />
  <meta name="twitter:title" content="${esc(title)}" />
  <meta name="twitter:description" content="${esc(desc)}" />
  <meta name="twitter:image" content="${BASE}/assets/og.png" />
  <meta name="theme-color" content="#1a56db" />
  <link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='7' fill='%231a56db'/%3E%3Cpath d='M8 9l4 14 4-10 4 10 4-14' fill='none' stroke='white' stroke-width='2.4' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E" />
  <script type="application/ld+json">${JSON.stringify(breadcrumb)}</script>
  <link rel="stylesheet" href="../assets/app.css" />
  <script>(function(){try{var s=localStorage.getItem('color-theme');var d=s?s==='dark':matchMedia('(prefers-color-scheme: dark)').matches;if(d)document.documentElement.classList.add('dark');}catch(e){}})();</script>
</head>
<body class="bg-neutral-primary-soft text-body antialiased">
  <a href="#main" class="sr-only focus:not-sr-only focus:absolute focus:z-50 focus:m-3 focus:rounded-base focus:bg-brand focus:px-4 focus:py-2 focus:text-white">Skip to content</a>
${NAVBAR}
  <main id="main" class="mx-auto max-w-4xl px-4 pt-24">
    <nav aria-label="Breadcrumb" class="mb-6 text-base text-body-subtle">
      ${crumbs.map((c, i) => i < crumbs.length - 1 ? `<a class="hover:text-fg-brand hover:underline" href="${c.rel}">${esc(c.name)}</a> <span class="px-1">/</span> ` : `<span class="text-heading">${esc(c.name)}</span>`).join('')}
    </nav>
${bodyHtml}
  </main>
${FOOTER}
</body>
</html>`;
}

rmSync(SITE + '/c', { recursive: true, force: true });
mkdirSync(SITE + '/c', { recursive: true });

for (const c of caps) {
  const title = `${c.name || c.id} — ${c._kind} — weapon`;
  const canonical = `${BASE}/c/${c._slug}.html`;
  const crumbs = [
    { name: 'weapon', url: BASE + '/', rel: '../index.html' },
    { name: 'Capabilities', url: BASE + '/c/', rel: 'index.html' },
    { name: c.name || c.id, url: canonical, rel: canonical },
  ];
  const rows = [['Kind', c._kind], ['Module', c.module || '—'], ['Danger', c.danger || 'Low'], ['Identifier', c.id || '—']];
  const inv = c.invocation ? `<h2 class="mt-8 text-lg font-semibold text-heading">Invocation</h2>
    <pre class="mt-3 overflow-x-auto rounded-base border border-default bg-neutral-secondary p-4 text-base text-body"><code>${esc(c.invocation.program || '')} ${esc((c.invocation.args || []).join(' '))}</code></pre>` : '';
  const body = `
    <h1 class="text-3xl font-extrabold tracking-tight text-heading">${esc(c.name || c.id)}</h1>
    <p class="mt-2 inline-flex items-center rounded-base border border-default bg-neutral-secondary px-3 py-1 text-base text-heading">${esc(c._kind)}</p>
    <p class="mt-5 text-base text-body">${esc(c._desc)}</p>
    <dl class="mt-8 grid gap-4 sm:grid-cols-2">
      ${rows.map(([k, v]) => `<div class="rounded-base border border-default bg-neutral-primary p-4"><dt class="text-base text-body-subtle">${esc(k)}</dt><dd class="mt-1 text-base font-medium text-heading">${esc(v)}</dd></div>`).join('')}
    </dl>
    ${inv}
    <p class="mt-10"><a class="inline-flex min-h-11 items-center font-medium text-fg-brand hover:underline" href="index.html">← All capabilities</a></p>`;
  writeFileSync(SITE + '/c/' + c._slug + '.html', page(title, c._desc, canonical, crumbs, body));
}

// capabilities index
const idxDesc = 'Every capability weapon discovered in this repository, each on its own derived page: just recipes, cargo binaries, scripts and federated MCP servers.';
const idxBody = `
    <h1 class="text-3xl font-extrabold tracking-tight text-heading">All capabilities</h1>
    <p class="mt-2 text-base text-body">Every capability weapon discovered in this repository, each on its own page — derived, never hand-typed.</p>
    <ul class="mt-6 grid gap-3 sm:grid-cols-2">
      ${caps.map((c) => `<li><a class="flex min-h-11 items-center justify-between gap-3 rounded-base border border-default bg-neutral-primary p-4 hover:border-fg-brand" href="${c._slug}.html"><span class="text-base font-medium text-heading">${esc(c.name || c.id)}</span><span class="text-base text-body-subtle">${esc(c._kind)}</span></a></li>`).join('')}
    </ul>
    <p class="mt-10"><a class="inline-flex min-h-11 items-center font-medium text-fg-brand hover:underline" href="../index.html">← Home</a></p>`;
writeFileSync(SITE + '/c/index.html', page('Capabilities — weapon', idxDesc, BASE + '/c/index.html',
  [{ name: 'weapon', url: BASE + '/', rel: '../index.html' }, { name: 'Capabilities', url: BASE + '/c/', rel: 'index.html' }], idxBody));

// Graph projections for the landing, rendered by Cytoscape laid out by ELK
// ("network live" style). Everything here is derived: the capability graph from
// the discovered registry, the ecosystem from weapon.site.toml's federation
// entries plus the project's stated offensive/defensive kit. Each node that has
// a page carries its href, so a tap opens it. No private hosts (loopback only).

// 1. Capability graph: a legible overview — the workspace at the root, one node
//    per kind labelled with its count. The individual capabilities already have
//    their own /c pages (a 20+ leaf hairball is unreadable in a small card), so
//    every node here links to the capability index.
const KIND_ORDER = ['just_recipe', 'cargo_bin', 'script', 'rhai_pipeline', 'plugin', 'mcp_server', 'exec'];
const kindsPresent = [...new Set(caps.map((c) => c.kind))]
  .sort((a, b) => KIND_ORDER.indexOf(a) - KIND_ORDER.indexOf(b));
const capNodes = [{ id: 'root', label: 'workspace', role: 'core', href: 'c/index.html' }];
const capEdges = [];
for (const k of kindsPresent) {
  const n = caps.filter((c) => c.kind === k).length;
  capNodes.push({ id: 'kind:' + k, label: (KIND_LABELS[k] || k) + ' · ' + n, role: 'kind', href: 'c/index.html' });
  capEdges.push({ source: 'root', target: 'kind:' + k, kind: 'kind' });
}
const capabilityGraph = { nodes: capNodes, edges: capEdges };

// 2. Ecosystem / federation graph.
let fedPeers = [];
try {
  const toml = readFileSync(ROOT + '/site/weapon.site.toml', 'utf8');
  const names = [...toml.matchAll(/\[\[federation\]\][\s\S]*?name\s*=\s*"([^"]+)"/g)].map((m) => m[1]);
  fedPeers = [...new Set(names)];
} catch { fedPeers = []; }
const PEER_HREF = {
  masscan: 'https://github.com/korczis/masscan',
  algoglyph: 'https://github.com/korczis/algoglyph',
  waveglass: 'https://github.com/korczis/waveglass',
  majordomus: 'https://github.com/korczis/prismatic-majordomus',
};
const ecoNodes = [
  { id: 'weapon', label: 'weapon', role: 'core', href: 'c/index.html' },
  { id: 'masscan', label: 'masscan recon', role: 'offense', href: PEER_HREF.masscan },
  { id: 'osint', label: 'OSINT toolchain', role: 'offense' },
  { id: 'ceh', label: 'CEH defensive catalog', role: 'defense', href: 'https://korczis.github.io/weapon-ceh-site/' },
];
const ecoEdges = ecoNodes.filter((n) => n.role !== 'core')
  .map((n) => ({ source: 'weapon', target: n.id, kind: n.role }));
for (const name of fedPeers) {
  const id = slugify(name);
  if (ecoNodes.some((n) => n.id === id)) continue;
  ecoNodes.push({ id, label: name, role: 'peer', href: PEER_HREF[id] || PEER_HREF[name] });
  ecoEdges.push({ source: 'weapon', target: id, kind: 'peer' });
}
const ecosystemGraph = { nodes: ecoNodes, edges: ecoEdges };

writeFileSync(SITE + '/data/graph.json',
  JSON.stringify({ capability: capabilityGraph, ecosystem: ecosystemGraph }, null, 2) + '\n');
// Kept for backward compatibility with any external consumer of the old shape.
writeFileSync(SITE + '/data/ecosystem.json', JSON.stringify({ nodes: ecoNodes, edges: ecoEdges }, null, 2) + '\n');

// complete sitemap: landing, capabilities index, every capability page
const today = new Date().toISOString().slice(0, 10);
const urls = [BASE + '/', BASE + '/c/index.html', ...caps.map((c) => `${BASE}/c/${c._slug}.html`)];
writeFileSync(SITE + '/sitemap.xml',
  `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n` +
  urls.map((u) => `  <url><loc>${u}</loc><lastmod>${today}</lastmod></url>`).join('\n') + `\n</urlset>\n`);

console.log(`generated ${caps.length} capability pages + index + sitemap (${urls.length} urls)`);
