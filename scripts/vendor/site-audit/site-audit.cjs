#!/usr/bin/env node
'use strict';
/*
 * site-audit.cjs: an objective, build-agnostic audit of any public static site in a real browser.
 *
 *   node site-audit.cjs <base-url> [--site-url <production-url>] [--denylist <file>] [--axe [path]]
 *     [--node-modules <dir>] [--require-functions <list>] [--fn-query <text>] [--exclude <paths>]
 *     [--repo <checkout>] [--out <prefix>] [--json <file>] [--txt <file>] [--max-pages N]
 *     [--type-sample N] [--layout-sample N] [--budget s] [--timeout ms] [--concurrency N]
 *     [--strict-tap] [--playwright <dir>] [--chromium <executable>] [--quiet]
 *
 * It crawls every internal page reachable by links from <base-url> (never a typed list), then
 * prints one line per check: PASS, FAIL, SKIP (cannot be judged, with the reason), INFO
 * (informational, never fails) or ERROR (the audit itself broke; counts as a failure).
 * Evidence lines are indented by four spaces under their check.
 *
 * Exit: 0 every non-informational check passed (SKIP and INFO allowed); 1 any FAIL or ERROR, or
 * the --budget cut the audit short; 2 a usage or environment error (bad flags, base URL
 * unreachable, playwright-core or axe-core missing, no browser).
 * See README.md and SKILL.md next to this file.
 */
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { execFileSync } = require('node:child_process');

const VERSION = '2.1.3';
const HOME = os.homedir();
const CLI = require.main === module;
const DEFAULT_NODE_MODULES = path.join(__dirname, '../../../node_modules');
const HARD_PAGE_CAP = 400;
const MAX_LINK_CHECKS = 2000;
// Optional checks of named in-page functions (--require-functions). Off by default: they are
// one site's features, not part of the generic bar.
const FUNCTIONS = {
  'know-search': 'fn.know-search',
  heatmap: 'fn.heatmap',
  ask: 'fn.ask',
};
const WIDTHS = [320, 390, 768, 1024, 1280];
const MOBILE_WIDTHS = [320, 390];
const TAP_WIDTH = 390;
const DESKTOP_WIDTH = 1280;
const AXE_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const UA = 'site-audit/1.0';
const MAX_EVIDENCE = 12;
const MAX_RESOURCE_FETCHES = 3000;

const CATEGORIES = [
  ['seo', 'SEO per page'],
  ['site', 'Site files'],
  ['links', 'Links'],
  ['responsive', 'Mobile-first and responsive'],
  ['flowbite', 'Flowbite Pro and modern UI'],
  ['alpine', 'Alpine.js'],
  ['a11y', 'Accessibility (axe-core AA)'],
  ['runtime', 'Runtime'],
  ['fn', 'Required functions (--require-functions)'],
  ['nda', 'NDA'],
];

// ---------------------------------------------------------------------------------------------
// Arguments

function usage(msg) {
  // Loaded as a module (the self-test's unit cases): a usage error is an exception, not an exit.
  if (!CLI) throw Object.assign(new Error(msg || 'usage'), { code: 'USAGE' });
  const text = fs.readFileSync(__filename, 'utf8').split('\n').slice(2, 21).join('\n');
  if (msg) process.stderr.write(`site-audit: ${msg}\n\n`);
  process.stderr.write(text.replace(/^ \*\/?/gm, '') + '\n');
  process.exit(msg ? 2 : 0);
}

/** An environment error: a clear message and exit 2 (an exception when loaded as a module). */
function envFail(msg) {
  if (!CLI) throw Object.assign(new Error(msg), { code: 'ENV' });
  process.stderr.write(`site-audit: ${msg}\n`);
  process.exit(2);
}

function withSlash(u) {
  let x;
  try {
    x = new URL(u);
  } catch {
    usage(`not an absolute URL: ${u}`);
  }
  if (!/^https?:$/.test(x.protocol)) usage(`not an http(s) URL: ${u}`);
  x.hash = '';
  x.search = '';
  x.pathname = x.pathname.replace(/\/index\.html?$/i, '/');
  const last = x.pathname.split('/').pop();
  if (!x.pathname.endsWith('/') && !last.includes('.')) x.pathname += '/';
  return x.href;
}

function parseArgs(argv, env = process.env) {
  const o = {
    nodeModules: env.SITE_AUDIT_NODE_MODULES || DEFAULT_NODE_MODULES,
    maxPages: HARD_PAGE_CAP,
    typeSample: 25,
    timeout: 30000,
    concurrency: 4,
    layoutSample: 40,
    strictTap: false,
    quiet: false,
    axe: false,
    requireFunctions: [],
    fnQuery: 'receptionist',
    exclude: [],
  };
  const pos = [];
  const int = (v, flag) => {
    const n = Number.parseInt(v, 10);
    if (!Number.isFinite(n) || n < 1 || String(n) !== String(v).trim()) {
      usage(`${flag} needs a positive integer`);
    }
    return n;
  };
  const list = (v) => v.split(',').map((s) => s.trim()).filter(Boolean);
  const excludes = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const val = () => {
      const v = argv[++i];
      if (v === undefined) usage(`${a} needs a value`);
      return v;
    };
    switch (a) {
      case '--site-url': o.siteUrl = val(); break;
      case '--denylist': o.denylist = val(); break;
      case '--axe': {
        // A switch with an optional path: the next argument is the path unless it is a flag or URL.
        o.axe = true;
        const next = argv[i + 1];
        if (next !== undefined && !next.startsWith('-') && !/^https?:\/\//i.test(next)) {
          o.axePath = next;
          i++;
        }
        break;
      }
      case '--node-modules': o.nodeModules = val(); break;
      case '--require-functions': {
        const names = list(val());
        const all = Object.keys(FUNCTIONS);
        const bad = names.filter((n) => n !== 'all' && !all.includes(n));
        if (bad.length) {
          usage(`--require-functions: unknown ${bad.join(', ')}; known: ${all.join(', ')}, all`);
        }
        o.requireFunctions = names.includes('all') ? all : [...new Set(names)];
        break;
      }
      case '--fn-query': o.fnQuery = val(); break;
      case '--exclude': excludes.push(...list(val())); break;
      case '--repo': o.repo = val(); break;
      case '--out': o.out = val(); break;
      case '--json': o.json = val(); break;
      case '--txt': o.txt = val(); break;
      case '--max-pages': o.maxPages = Math.min(HARD_PAGE_CAP, int(val(), a)); break;
      case '--type-sample': o.typeSample = int(val(), a); break;
      case '--budget': o.budget = int(val(), a); break;
      case '--timeout': o.timeout = int(val(), a); break;
      case '--concurrency': o.concurrency = int(val(), a); break;
      case '--layout-sample': o.layoutSample = int(val(), a); break;
      case '--playwright': o.playwright = val(); break;
      case '--chromium': o.chromium = val(); break;
      case '--strict-tap': o.strictTap = true; break;
      case '--quiet': o.quiet = true; break;
      case '-h': case '--help': usage(); break;
      default:
        if (a.startsWith('-')) usage(`unknown flag ${a}`);
        pos.push(a);
    }
  }
  if (pos.length !== 1) usage('give exactly one base URL');
  o.base = withSlash(pos[0]);
  o.siteUrl = withSlash(o.siteUrl || o.base);
  o.nodeModules = path.resolve(o.nodeModules);
  o.playwright = o.playwright || env.PLAYWRIGHT_CORE || path.join(o.nodeModules, 'playwright-core');
  // An excluded prefix is another site under this origin (a project site under a user site):
  // its pages are not crawled and its links count as external.
  o.exclude = excludes.map((e) => withSlash(new URL(e, o.base).href))
    .filter((e) => e !== o.base);
  if (o.out) {
    o.json = o.json || `${o.out}.json`;
    o.txt = o.txt || `${o.out}.txt`;
  }
  return o;
}

/** playwright-core from --playwright, $PLAYWRIGHT_CORE or <node-modules>/playwright-core. */
function loadPlaywright(o) {
  let pkg;
  try {
    pkg = require(path.join(o.playwright, 'package.json'));
  } catch {
    envFail(`playwright-core is missing: no package at ${o.playwright}. Install it there `
      + `(yarn add -D playwright-core && npx playwright-core install chromium-headless-shell), or `
      + 'point --node-modules <dir> / --playwright <dir> / $SITE_AUDIT_NODE_MODULES at a '
      + 'node_modules that has it.');
  }
  try {
    return { pw: require(o.playwright), version: pkg.version };
  } catch (e) {
    return envFail(`cannot load playwright-core from ${o.playwright}: ${e.message}`);
  }
}

// ---------------------------------------------------------------------------------------------
// Small helpers

const log = (A, msg) => { if (!A.o.quiet) process.stderr.write(`[site-audit] ${msg}\n`); };

function withTimeout(promise, ms, label) {
  let timer;
  const guard = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`timeout after ${ms} ms: ${label}`)), ms);
  });
  return Promise.race([promise, guard]).finally(() => clearTimeout(timer));
}

async function pool(items, n, fn) {
  const out = new Array(items.length);
  let next = 0;
  const run = async () => {
    while (next < items.length) {
      const i = next++;
      out[i] = await fn(items[i], i);
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(n, items.length)) }, run));
  return out;
}

function keyOf(u) {
  const x = new URL(u);
  x.hash = '';
  x.search = '';
  x.pathname = x.pathname.replace(/\/index\.html?$/i, '/');
  return x.href;
}

const isHttp = (u) => /^https?:\/\//i.test(u || '');
/**
 * A link into a hash router (#/route, #!route) or to state kept in the hash (#key=value): a
 * client-side route or state, not an id fragment.
 */
const isHashRoute = (u) => /#(?:[/!]|[^#]*=)/.test(u || '');
const isHtml = (ct) => /text\/html|application\/xhtml/i.test(ct || '');
const isText = (ct) => /^text\/|json|xml|javascript|svg/i.test(ct || '');
const clip = (s, n = 160) => {
  const t = String(s).replace(/\s+/g, ' ').trim();
  return t.length > n ? `${t.slice(0, n - 1)}…` : t;
};

function capList(list, n = MAX_EVIDENCE) {
  if (list.length <= n) return list;
  return [...list.slice(0, n), `... and ${list.length - n} more`];
}

// The home of the page's language on a multilingual site: a page under <base>/<lang>/ whose
// html[lang] primary subtag is that segment has <base>/<lang>/ as its home (a localized home
// counts like the root). Null when the page is not under such a prefix. Pure, unit-tested; the
// page gets it through __siteAudit, injected into the same init script as saHelpers.
function languageHome(base, href, lang) {
  const code = String(lang || '').toLowerCase().split('-')[0];
  if (!/^[a-z]{2,3}$/.test(code)) return null;
  let b;
  let u;
  try {
    b = new URL(base);
    u = new URL(href);
  } catch {
    return null;
  }
  const root = b.pathname.endsWith('/') ? b.pathname : `${b.pathname}/`;
  if (u.origin !== b.origin || !u.pathname.startsWith(root)) return null;
  const seg = u.pathname.slice(root.length).split('/')[0].toLowerCase();
  return seg === code ? `${b.origin}${root}${seg}/` : null;
}

// Both spellings of a localized home: `/cs/` and `/cs` name one page (a server that serves a
// language's home without the trailing slash links it that way). With `siteUrl`, the same home there
// too: a build audited on loopback may link its production address, as the root's home does.
function languageHomes(base, href, lang, siteUrl) {
  const home = languageHome(base, href, lang);
  if (!home) return [];
  const root = (u) => (u.endsWith('/') ? u : `${u}/`);
  const all = [home];
  if (siteUrl && root(siteUrl) !== root(base)) all.push(root(siteUrl) + home.slice(root(base).length));
  return all.flatMap((h) => [h, h.slice(0, -1)]);
}

// The helpers every page of every context gets before its own scripts run.
function saHelpers() {
  const describe = (el) => {
    if (!el || !el.tagName) return String(el);
    let s = el.tagName.toLowerCase();
    if (el.id) s += `#${el.id}`;
    const cls = typeof el.className === 'string'
      ? el.className.trim().split(/\s+/).filter(Boolean).slice(0, 3) : [];
    if (cls.length) s += `.${cls.join('.')}`;
    const t = (el.getAttribute('aria-label') || el.textContent || el.getAttribute('value') || '')
      .replace(/\s+/g, ' ').trim().slice(0, 40);
    if (t) s += ` "${t}"`;
    return s;
  };
  const visible = (el) => {
    if (!el || !el.getBoundingClientRect) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) return false;
    // Off-canvas (a drawer moved out by a transform) is not visible; below the fold still is.
    if (r.right <= 0 || r.left >= document.documentElement.clientWidth) return false;
    let shown;
    if (el.checkVisibility) {
      shown = el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
    } else {
      const cs = getComputedStyle(el);
      shown = cs.display !== 'none' && cs.visibility !== 'hidden' && cs.opacity !== '0';
    }
    if (!shown) return false;
    // Clipped to nothing (sr-only, visually-hidden) is not visible, on it or on an ancestor.
    for (let a = el; a && a !== document.body; a = a.parentElement) {
      const c = getComputedStyle(a);
      const none = /^rect\(0(px)?,? 0(px)?,? 0(px)?,? 0(px)?\)$/;
      if (none.test(c.clip) || c.clipPath === 'inset(50%)') {
        return false;
      }
    }
    return true;
  };
  const norm = (h) => {
    try {
      const x = new URL(h, location.href);
      x.hash = '';
      x.search = '';
      x.pathname = x.pathname.replace(/\/index\.html?$/i, '/');
      return x.href;
    } catch {
      return null;
    }
  };
  const topNavScope = () => {
    const sel = 'header, nav, [role="navigation"], [role="banner"]';
    const navs = [...document.querySelectorAll(sel)]
      .filter((n) => n.getBoundingClientRect().top + window.scrollY < 200);
    if (!navs.length) return null;
    return navs[0].closest('header') || navs[0];
  };
  const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  Object.defineProperty(window, '__siteAudit', {
    value: { describe, visible, norm, topNavScope, frames, languageHome, languageHomes },
    configurable: true,
  });
}

// ---------------------------------------------------------------------------------------------
// In-page fact collectors (run in the browser; no closures over Node scope)

function staticFacts({ html, url }) {
  const doc = new DOMParser().parseFromString(html || '', 'text/html');
  const baseEl = doc.querySelector('base[href]');
  let baseHref = url;
  try {
    if (baseEl) baseHref = new URL(baseEl.getAttribute('href'), url).href;
  } catch { /* keep url */ }
  const abs = (h) => {
    try {
      return new URL(h, baseHref).href;
    } catch {
      return null;
    }
  };
  const metas = (sel) => [...doc.querySelectorAll(sel)].map((m) => m.getAttribute('content') ?? '');
  const prop = (p) => {
    const v = metas(`meta[property="${p}" i]`);
    return v.length ? v : metas(`meta[name="${p}" i]`);
  };
  const jsonld = [...doc.querySelectorAll('script[type="application/ld+json" i]')].map((s) => {
    try {
      return { ok: true, data: JSON.parse(s.textContent) };
    } catch (e) {
      return { ok: false, error: String(e.message).slice(0, 200) };
    }
  });
  return {
    lang: doc.documentElement.getAttribute('lang'),
    titles: [...doc.querySelectorAll('head > title')].map((t) => t.textContent.trim()),
    h1: [...doc.querySelectorAll('h1')].map((h) => h.textContent.replace(/\s+/g, ' ').trim()
      .slice(0, 80)),
    descriptions: metas('meta[name="description" i]'),
    canonical: [...doc.querySelectorAll('link[rel~="canonical" i]')]
      .map((l) => ({ raw: l.getAttribute('href'), abs: abs(l.getAttribute('href')) })),
    og: {
      title: prop('og:title'),
      description: prop('og:description'),
      image: prop('og:image').map((v) => ({ raw: v, abs: abs(v) })),
      url: prop('og:url').map((v) => ({ raw: v, abs: abs(v) })),
      type: prop('og:type'),
    },
    twitterCard: [...metas('meta[name="twitter:card" i]'),
      ...metas('meta[property="twitter:card" i]')],
    jsonld,
    robots: metas('meta[name="robots" i], meta[name="googlebot" i]'),
    viewport: metas('meta[name="viewport" i]'),
    links: [...doc.querySelectorAll('a[href], area[href]')]
      .map((a) => ({ href: abs(a.getAttribute('href')), raw: a.getAttribute('href') }))
      .filter((l) => l.href),
    ids: [...doc.querySelectorAll('[id]')].map((e) => e.id)
      .concat([...doc.querySelectorAll('a[name]')].map((a) => a.getAttribute('name'))),
  };
}

function renderedFacts({ base, siteUrl }) {
  const S = window.__siteAudit;
  const homes = new Set([S.norm(base), S.norm(siteUrl)]);
  S.languageHomes(base, location.href, document.documentElement.lang, siteUrl)
    .forEach((h) => homes.add(S.norm(h)));
  // An SVG <a> has an SVGAnimatedString href, not a string: resolve its attribute instead.
  const hrefOf = (a) => {
    if (typeof a.href === 'string') return a.href;
    try {
      return new URL(a.getAttribute('href'), document.baseURI).href;
    } catch {
      return null;
    }
  };
  const links = [...document.querySelectorAll('a[href], area[href]')]
    .map((a) => ({ href: hrefOf(a), raw: a.getAttribute('href') })).filter((l) => l.href);
  const ids = [...document.querySelectorAll('[id]')].map((e) => e.id)
    .concat([...document.querySelectorAll('a[name]')].map((a) => a.getAttribute('name')));
  const classes = new Set();
  for (const el of document.querySelectorAll('[class]')) {
    for (const c of el.classList) classes.add(c);
  }
  const TOKEN = new RegExp('^(?:[\\w-]+:)*(bg-neutral-(?:primary|secondary|tertiary|quaternary)'
    + '[\\w-]*|text-heading|text-body(?:-subtle)?|rounded-base|border-default[\\w-]*|'
    + 'bg-brand[\\w-]*|text-fg-[\\w-]+)$');
  const tokensUsed = [...classes].filter((c) => TOKEN.test(c));
  const legacyGray = [...classes]
    .filter((c) => /^(?:[\w-]+:)*(bg|text|border)-gray-\d{2,3}$/.test(c)).length;
  let selectors = '';
  const unreadableSheets = [];
  const walk = (rules) => {
    for (const r of rules) {
      if (r.selectorText) selectors += `${r.selectorText}\n`;
      if (r.cssRules) walk(r.cssRules);
    }
  };
  for (const s of document.styleSheets) {
    try {
      walk(s.cssRules);
    } catch {
      unreadableSheets.push(s.href);
    }
  }
  const tokensDefined = tokensUsed.filter((c) => selectors.includes(`.${CSS.escape(c)}`));
  const flowbite = {
    js: typeof window.initFlowbite === 'function' || typeof window.Flowbite !== 'undefined'
      || typeof window.FlowbiteInstances !== 'undefined',
    scripts: [...document.scripts].map((s) => s.src).filter((s) => /flowbite/i.test(s)),
    dataAttrs: !!document.querySelector('[data-drawer-toggle],[data-dropdown-toggle],'
      + '[data-modal-toggle],[data-modal-target],[data-collapse-toggle],[data-tooltip-target],'
      + '[data-tabs-toggle],[data-accordion]'),
  };
  const alpine = {
    defined: typeof window.Alpine !== 'undefined',
    version: (window.Alpine && window.Alpine.version) || null,
    xData: document.querySelectorAll('[x-data]').length,
  };
  const scope = S.topNavScope();
  let navbar = null;
  if (scope) {
    const as = [...scope.querySelectorAll('a[href]')];
    const pos = (el) => getComputedStyle(el).position;
    const nav = scope.matches('nav') ? scope : scope.querySelector('nav');
    navbar = {
      el: S.describe(scope),
      hasNav: !!nav,
      links: as.length,
      homeLink: as.some((a) => homes.has(S.norm(a.href))),
      lists: [...scope.querySelectorAll('ul,ol')]
        .filter((l) => l.querySelectorAll('a[href]').length >= 2).length,
      pinned: ['fixed', 'sticky'].includes(pos(scope)) || (!!nav && ['fixed', 'sticky']
        .includes(pos(nav))),
    };
    // The Flowbite Pro admin shell keeps the navigation in a sidebar outside the navbar, opened
    // by the navbar's button: the links of the menus it controls count as the navbar's.
    const ids = [...scope.querySelectorAll('[aria-controls], [data-drawer-target], '
      + '[data-drawer-toggle], [data-collapse-toggle]')].map((b) => b.getAttribute('aria-controls')
      || b.getAttribute('data-drawer-target') || b.getAttribute('data-drawer-toggle')
      || b.getAttribute('data-collapse-toggle'));
    const menus = [...new Set(ids.map((id) => id && document.getElementById(id)))]
      .filter((t) => t && !scope.contains(t));
    navbar.menuLists = menus.reduce((a, t) => a + [...t.querySelectorAll('ul,ol')]
      .filter((l) => l.querySelectorAll('a[href]').length >= 2).length, 0);
    navbar.menuLinks = menus.reduce((a, t) => a + t.querySelectorAll('a[href]').length, 0);
  }
  const footerEl = document.querySelector('footer, [role="contentinfo"]');
  let footer = null;
  if (footerEl) {
    const cols = [...footerEl.querySelectorAll('ul,ol')]
      .filter((l) => l.querySelectorAll('a[href]').length >= 2);
    const lefts = new Set(cols.filter(S.visible)
      .map((l) => Math.round(l.getBoundingClientRect().left)));
    footer = {
      links: footerEl.querySelectorAll('a[href]').length,
      columns: cols.length,
      sideBySide: lefts.size,
      headings: footerEl.querySelectorAll('h2,h3,h4,h5,h6').length,
    };
  }
  let askForm = false;
  for (const f of document.querySelectorAll('form')) {
    const i = f.querySelector('input[type="search"], input[type="text"], input:not([type]), '
      + 'textarea');
    if (!i) continue;
    const sec = f.closest('section, article, main');
    const h = sec && sec.querySelector('h1,h2,h3');
    const label = [i.getAttribute('aria-label'), i.getAttribute('placeholder'),
      i.labels && i.labels[0] && i.labels[0].textContent, f.getAttribute('aria-label'), f.id,
      f.getAttribute('name'), h && h.textContent].join(' ');
    if (/\bask\b|question|otázk|zeptej/i.test(label)) askForm = true;
  }
  return {
    links,
    ids,
    h1: document.querySelectorAll('h1').length,
    title: document.title,
    text: document.body ? document.body.innerText.slice(0, 200000) : '',
    tokensUsed,
    tokensDefined,
    legacyGray,
    unreadableSheets,
    flowbite,
    alpine,
    navbar,
    footer,
    askForm,
    sigTools: !!(window.sigTools && typeof window.sigTools.call === 'function'),
    echartsHint: typeof window.echarts !== 'undefined' || !!document.querySelector(
      '[_echarts_instance_], [id*="heatmap" i], [class*="heatmap" i], [id*="matrix" i], '
      + '[data-chart]'),
    htmlDark: document.documentElement.classList.contains('dark'),
  };
}

function layoutFacts({ mobile, tap, strict }) {
  const S = window.__siteAudit;
  const de = document.documentElement;
  const clientWidth = de.clientWidth;
  const scrollWidth = Math.max(de.scrollWidth, document.body ? document.body.scrollWidth : 0);
  const overflow = scrollWidth - clientWidth;
  let wide = [];
  if (overflow > 1 && document.body) {
    // A fixed element (an off-canvas drawer) does not scroll the document: never the culprit.
    const fixed = (el) => {
      for (let a = el; a && a !== document.body; a = a.parentElement) {
        if (getComputedStyle(a).position === 'fixed') return true;
      }
      return false;
    };
    for (const el of document.body.querySelectorAll('*')) {
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.right > clientWidth + 1 && !fixed(el)) {
        wide.push({ el: S.describe(el), right: Math.round(r.right), kids: el.children.length });
      }
    }
    wide.sort((a, b) => b.right - a.right || a.kids - b.kids);
    wide = wide.slice(0, 4).map((w) => `${w.el} right=${w.right}`);
  }
  const out = { clientWidth, scrollWidth, overflow, wide };
  if (mobile) {
    const body = parseFloat(getComputedStyle(document.body).fontSize);
    const bySize = new Map();
    let total = 0;
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const t = n.nodeValue.trim();
      if (!t) continue;
      const el = n.parentElement;
      if (!el || el.closest('script,style,noscript,svg,code,pre,textarea')) continue;
      if (!S.visible(el)) continue;
      const size = Math.round(parseFloat(getComputedStyle(el).fontSize) * 10) / 10;
      bySize.set(size, (bySize.get(size) || 0) + t.length);
      total += t.length;
    }
    let dominant = null;
    let max = -1;
    for (const [k, v] of bySize) {
      if (v > max) {
        max = v;
        dominant = k;
      }
    }
    let small = 0;
    for (const [k, v] of bySize) if (k < 16) small += v;
    out.font = { body, dominant, smallShare: total ? Math.round((small / total) * 1000) / 10 : 0 };
  }
  if (tap) {
    const res = { checked: 0, offenders: [], inline: [] };
    const blockOf = (el) => {
      let p = el.parentElement;
      while (p && getComputedStyle(p).display.startsWith('inline')) p = p.parentElement;
      return p;
    };
    const sel = 'a[href], button, input:not([type="hidden"])';
    for (const el of document.querySelectorAll(sel)) {
      if (!S.visible(el)) continue;
      let r = el.getBoundingClientRect();
      if (r.right <= 0 || r.left >= clientWidth) continue;
      if (el.tagName === 'INPUT' && /^(checkbox|radio)$/i.test(el.type)) {
        const l = el.closest('label') || (el.labels && el.labels[0]);
        if (l) {
          const lr = l.getBoundingClientRect();
          r = { width: Math.max(r.width, lr.width), height: Math.max(r.height, lr.height) };
        }
      }
      res.checked++;
      if (r.width >= 43.5 && r.height >= 43.5) continue;
      const item = `${S.describe(el)} ${Math.round(r.width)}x${Math.round(r.height)}`;
      if (!strict && el.tagName === 'A' && getComputedStyle(el).display === 'inline') {
        const b = blockOf(el);
        const bt = b ? b.textContent.replace(/\s+/g, ' ').trim().length : 0;
        const lt = el.textContent.replace(/\s+/g, ' ').trim().length;
        if (bt > lt + 3) {
          res.inline.push(item);
          continue;
        }
      }
      res.offenders.push(item);
    }
    out.tap = res;
  }
  return out;
}

function findMenu({ preferVisible }) {
  const S = window.__siteAudit;
  document.querySelectorAll('[data-site-audit-menu]')
    .forEach((e) => e.removeAttribute('data-site-audit-menu'));
  const scope = S.topNavScope();
  if (!scope) return { found: false, reason: 'no header/nav within 200 px of the top' };
  const name = (b) => [b.getAttribute('aria-label'), b.textContent, b.getAttribute('title'), b.id,
    b.getAttribute('aria-controls'), b.getAttribute('data-collapse-toggle')].join(' ');
  const score = (b) => (b.hasAttribute('data-collapse-toggle') || b.hasAttribute('data-drawer-toggle')
    ? 4 : 0) + (/menu|navigation|nabídk|navigac/i.test(name(b)) ? 2 : 0)
    + (b.hasAttribute('aria-controls') ? 1 : 0);
  const cands = [...scope.querySelectorAll('button, [role="button"]')].filter((b) =>
    !b.hasAttribute('aria-pressed') && !/theme|dark|light|color-mode|motiv/i.test(name(b))
    && (score(b) > 0 || b.hasAttribute('aria-expanded')))
    .map((b, i) => ({ b, s: score(b), i })).sort((x, y) => y.s - x.s || x.i - y.i).map((x) => x.b);
  const links = [...scope.querySelectorAll('a[href]')].filter(S.visible).length;
  const btn = (preferVisible && cands.find(S.visible)) || cands[0];
  if (!btn) return { found: false, reason: 'no menu button in the top navbar', links };
  btn.setAttribute('data-site-audit-menu', '');
  const tid = btn.getAttribute('aria-controls') || btn.getAttribute('data-collapse-toggle')
    || btn.getAttribute('data-drawer-target') || btn.getAttribute('data-drawer-toggle');
  const target = tid ? document.getElementById(tid) : null;
  return {
    found: true,
    button: S.describe(btn),
    buttonVisible: S.visible(btn),
    targetId: target ? tid : null,
    targetVisible: target ? S.visible(target) : null,
    expanded: btn.getAttribute('aria-expanded'),
    links,
  };
}

/** The control that closes an open menu: a close button or backdrop, marked for a click. */
function markMenuClose({ targetId }) {
  const S = window.__siteAudit;
  document.querySelectorAll('[data-site-audit-menu-close]')
    .forEach((e) => e.removeAttribute('data-site-audit-menu-close'));
  const hide = '[data-drawer-hide], [data-drawer-close], [data-dismiss-target], '
    + '[data-collapse-hide], [data-modal-hide]';
  const backdrop = '[drawer-backdrop], [modal-backdrop], [class*="backdrop" i]';
  const closeName = /\bclose\b|zavř|zavrit|^\s*[×✕✖]\s*$/i;
  const named = (b) => b.matches('button, [role="button"]') && closeName
    .test([b.getAttribute('aria-label'), b.getAttribute('title'), b.textContent].join(' '));
  const menu = targetId && document.getElementById(targetId);
  const inMenu = menu ? [...menu.querySelectorAll(`${hide}, button, [role="button"]`)] : [];
  const all = [...inMenu, ...document.querySelectorAll(`${hide}, button, [role="button"]`),
    ...document.querySelectorAll(backdrop)];
  const el = all.find((b) => !b.hasAttribute('data-site-audit-menu') && S.visible(b)
    && (b.matches(hide) || b.matches(backdrop) || named(b)));
  if (!el) return null;
  el.setAttribute('data-site-audit-menu-close', '');
  return S.describe(el);
}

function menuOpen({ targetId, before }) {
  const S = window.__siteAudit;
  if (targetId) {
    const t = document.getElementById(targetId);
    return !!t && S.visible(t);
  }
  const scope = S.topNavScope();
  return !!scope && [...scope.querySelectorAll('a[href]')].filter(S.visible).length > before;
}

function findThemeToggle() {
  const S = window.__siteAudit;
  document.querySelectorAll('[data-site-audit-theme]')
    .forEach((e) => e.removeAttribute('data-site-audit-theme'));
  const name = (b) => [b.id, b.getAttribute('aria-label'), b.getAttribute('title'), b.textContent,
    b.getAttribute('data-theme-toggle') !== null ? 'theme' : '',
    b.getAttribute('x-on:click'), b.getAttribute('@click')].join(' ');
  const cands = [...document.querySelectorAll('button, [role="switch"], [role="button"], '
    + 'input[type="checkbox"]')].filter((b) => /theme|dark|light|color-mode|tmav|světl/i
    .test(name(b)));
  const btn = cands.find(S.visible);
  if (!btn) return { found: false, candidates: cands.length };
  btn.setAttribute('data-site-audit-theme', '');
  return { found: true, el: S.describe(btn) };
}

/** Marks every option-like element visible before the theme control is clicked. */
function markThemeShown() {
  const S = window.__siteAudit;
  const roles = '[role="menuitemradio"], [role="menuitem"], [role="option"], [role="radio"], '
    + 'button, a, input[type="radio"]';
  document.querySelectorAll('[data-site-audit-pre]').forEach((e) => e.removeAttribute(
    'data-site-audit-pre'));
  document.querySelectorAll(roles).forEach((e) => {
    if (S.visible(e)) e.setAttribute('data-site-audit-pre', '');
  });
}

/** The option for the target scheme ("dark" or "light") that a theme menu showed, marked. */
function markThemeOption(target) {
  const S = window.__siteAudit;
  document.querySelectorAll('[data-site-audit-theme-option]')
    .forEach((e) => e.removeAttribute('data-site-audit-theme-option'));
  const re = target === 'dark' ? /\bdark\b|tmav/i : /\blight\b|světl|svetl/i;
  const name = (b) => [b.getAttribute('data-theme-choice'), b.getAttribute('data-theme'),
    b.getAttribute('data-theme-value'), b.getAttribute('value'), b.getAttribute('aria-label'),
    b.textContent].join(' ');
  const roles = '[role="menuitemradio"], [role="menuitem"], [role="option"], [role="radio"], '
    + 'button, a, input[type="radio"]';
  const opt = [...document.querySelectorAll(roles)].find((b) => !b.hasAttribute(
    'data-site-audit-theme') && !b.hasAttribute('data-site-audit-pre') && S.visible(b)
    && re.test(name(b)) && !/system|auto/i.test(name(b)));
  if (!opt) return null;
  opt.setAttribute('data-site-audit-theme-option', '');
  return S.describe(opt);
}

function heatmapState() {
  const S = window.__siteAudit;
  const out = { echartsGlobal: typeof window.echarts !== 'undefined', instances: 0, heatmaps: [] };
  const els = [...document.querySelectorAll('[_echarts_instance_]')];
  out.instances = els.length;
  for (const el of els) {
    let verified = null;
    if (out.echartsGlobal) {
      try {
        const inst = window.echarts.getInstanceByDom(el);
        const opt = inst && inst.getOption();
        verified = !!(opt && (opt.series || []).some((s) => s.type === 'heatmap'));
      } catch {
        verified = null;
      }
    }
    if (verified === false) continue;
    const canvas = el.querySelector('canvas');
    const svg = el.querySelector('svg');
    let w = 0;
    let h = 0;
    let painted = 0;
    const renderer = canvas ? 'canvas' : svg ? 'svg' : 'none';
    if (canvas) {
      w = canvas.width;
      h = canvas.height;
      try {
        const ctx = canvas.getContext('2d');
        if (ctx && w && h) {
          const d = ctx.getImageData(0, 0, w, h).data;
          for (let i = 3; i < d.length; i += 4 * 97) if (d[i] > 0) painted++;
        } else if (w && h) {
          painted = -1;
        }
      } catch {
        painted = -1;
      }
    } else if (svg) {
      const r = svg.getBoundingClientRect();
      w = Math.round(r.width);
      h = Math.round(r.height);
      painted = svg.querySelectorAll('path,rect').length;
    }
    if (!out.heatmaps.length) el.setAttribute('data-site-audit-heatmap', '');
    out.heatmaps.push({ el: S.describe(el), verified, renderer, width: w, height: h, painted });
  }
  out.ok = out.heatmaps.some((m) => m.width > 0 && m.height > 0 && m.painted !== 0);
  return out;
}

function markAskForm() {
  const S = window.__siteAudit;
  for (const f of document.querySelectorAll('form')) {
    const i = f.querySelector('input[type="search"], input[type="text"], input:not([type]), '
      + 'textarea');
    if (!i) continue;
    const sec = f.closest('section, article, main');
    const h = sec && sec.querySelector('h1,h2,h3');
    const label = [i.getAttribute('aria-label'), i.getAttribute('placeholder'),
      i.labels && i.labels[0] && i.labels[0].textContent, f.getAttribute('aria-label'), f.id,
      f.getAttribute('name'), h && h.textContent].join(' ');
    if (!/\bask\b|question|otázk|zeptej/i.test(label)) continue;
    i.setAttribute('data-site-audit-ask', '');
    return { found: true, form: S.describe(f), input: S.describe(i) };
  }
  return { found: false };
}

function fileLinks() {
  const out = [];
  for (const a of document.querySelectorAll('a[href]')) {
    try {
      const u = new URL(a.href);
      if (!/^https?:$/.test(u.protocol)) continue;
      if (/\/(blob|raw|tree)\/[^/]+\/./.test(u.pathname) || /\/[^/]+\.[a-z0-9]{1,8}$/i
        .test(u.pathname)) out.push(a.href);
    } catch { /* skip */ }
  }
  return out;
}

const LCP_INIT = () => {
  window.__siteAuditLcp = null;
  try {
    new PerformanceObserver((list) => {
      const e = list.getEntries().at(-1);
      if (!e) return;
      const el = e.element;
      window.__siteAuditLcp = {
        ms: Math.round(e.startTime),
        size: e.size,
        url: e.url || null,
        element: el ? `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ''}` : null,
      };
    }).observe({ type: 'largest-contentful-paint', buffered: true });
  } catch { /* unsupported */ }
};

// ---------------------------------------------------------------------------------------------
// The audit

class Audit {
  constructor(o) {
    this.o = o;
    this.base = o.base;
    this.siteUrl = o.siteUrl;
    const b = new URL(o.base);
    this.origin = b.origin;
    this.basePath = b.pathname;
    this.siteOrigin = new URL(o.siteUrl).origin;
    this.fetchCache = new Map();
    this.pages = new Map(); // final key -> page record
    this.resources = new Map(); // key -> fetch summary (non-page internal URLs)
    this.edges = []; // {from, href, raw}
    this.overCap = new Set();
    this.crawlErrors = [];
    this.checks = [];
    this.order = 0;
    this.notes = [];
    this.started = Date.now();
    // --budget: the crawl stops taking new pages at 40 % of it; a check group that would start
    // after it is a SKIP, and the run exits 1 as incomplete.
    this.deadline = o.budget ? this.started + o.budget * 1000 : Infinity;
    this.crawlDeadline = o.budget ? this.started + o.budget * 400 : Infinity;
    this.budgetCut = [];
  }

  overBudget() {
    return Date.now() > this.deadline;
  }

  get capped() {
    return this.overCap.size > 0;
  }

  toAudit(u) {
    return typeof u === 'string' && u.startsWith(this.siteUrl)
      ? this.base + u.slice(this.siteUrl.length) : u;
  }

  toSite(u) {
    return typeof u === 'string' && u.startsWith(this.base)
      ? this.siteUrl + u.slice(this.base.length) : u;
  }

  internal(u) {
    try {
      const x = new URL(u);
      if (!/^https?:$/.test(x.protocol) || x.origin !== this.origin
        || !x.pathname.startsWith(this.basePath)) return false;
      const k = keyOf(x.href);
      return !this.o.exclude.some((e) => k === e || k.startsWith(e) || `${k}/` === e);
    } catch {
      return false;
    }
  }

  rel(u) {
    const k = keyOf(u);
    return k.startsWith(this.base) ? `/${k.slice(this.base.length)}` : k;
  }

  pageType(key) {
    const segs = key.slice(this.base.length).split('/').filter(Boolean)
      .map((s) => s.replace(/\.html?$/i, ''));
    if (!segs.length) return '/';
    if (segs.length === 1) return segs[0];
    return `${segs.slice(0, -1).join('/')}/*`;
  }

  async get(url, { body = true } = {}) {
    const k = `${body ? 'GET' : 'HEAD'} ${url}`;
    if (!this.fetchCache.has(k)) {
      // One retry after 1 s for a 5xx or a network error: a host's transient 503 is not a
      // broken link. The answer of the retry stands.
      this.fetchCache.set(k, this.fetchNow(url, body).then(async (r) => {
        if (r.status !== 0 && r.status < 500) return r;
        await new Promise((res) => setTimeout(res, 1000));
        const again = await this.fetchNow(url, body);
        return { ...again, retried: `first answer ${r.status || r.error}` };
      }));
    }
    return this.fetchCache.get(k);
  }

  async fetchNow(url, wantBody) {
    try {
      const res = await fetch(url, {
        redirect: 'follow',
        signal: AbortSignal.timeout(this.o.timeout),
        headers: { 'user-agent': UA, accept: '*/*' },
      });
      const ct = res.headers.get('content-type') || '';
      const headers = Object.fromEntries(res.headers);
      let text = null;
      let bytes = 0;
      if (wantBody) {
        const buf = Buffer.from(await res.arrayBuffer());
        bytes = buf.length;
        if (isText(ct)) text = buf.toString('utf8');
      } else {
        await res.body?.cancel();
      }
      return { url, finalUrl: res.url, status: res.status, redirected: res.redirected,
        contentType: ct, headers, bytes, text };
    } catch (e) {
      return { url, finalUrl: url, status: 0, error: clip(e.cause?.message || e.message, 200),
        contentType: '', headers: {}, bytes: 0, text: null };
    }
  }

  add(id, category, title, status, summary, evidence = [], details) {
    this.checks.push({ id, category, title, status, summary, evidence: capList(evidence),
      evidenceTotal: evidence.length, details });
  }

  get landing() {
    return this.pages.get(keyOf(this.base));
  }

  get pageList() {
    return [...this.pages.values()].sort((a, b) => a.order - b.order);
  }

  /** The landing plus the first crawled page of every other page type. */
  get reps() {
    const seen = new Set();
    const out = [];
    for (const p of this.pageList) {
      if (seen.has(p.type)) continue;
      seen.add(p.type);
      out.push(p);
      if (out.length >= this.o.typeSample) break;
    }
    return out;
  }

  async newContext(extra = {}) {
    const ctx = await this.browser.newContext({
      viewport: { width: DESKTOP_WIDTH, height: 800 },
      colorScheme: 'light',
      serviceWorkers: 'block',
      locale: 'en-US',
      ...extra,
    });
    ctx.setDefaultTimeout(this.o.timeout);
    ctx.setDefaultNavigationTimeout(this.o.timeout);
    await ctx.addInitScript({ content: `const languageHome = ${languageHome};\nconst languageHomes = ${languageHomes};\n(${saHelpers})();` });
    return ctx;
  }

  async settle(page) {
    await page.waitForLoadState('load', { timeout: this.o.timeout }).catch(() => {});
    await page.waitForLoadState('networkidle', { timeout: Math.min(this.o.timeout, 10000) })
      .catch(() => {});
    await page.evaluate(() => (document.fonts ? document.fonts.ready.then(() => true) : true))
      .catch(() => {});
  }

  async open(ctx, url) {
    const page = await ctx.newPage();
    await page.goto(url, { waitUntil: 'load', timeout: this.o.timeout });
    await this.settle(page);
    return page;
  }
}

// ---------------------------------------------------------------------------------------------
// Crawl

async function crawl(A) {
  const ctx = await A.newContext();
  const parser = await ctx.newPage();
  const queue = [A.base];
  const queued = new Set([keyOf(A.base)]);
  const claimed = new Set();
  let active = 0;
  let fetches = 0;
  let waiters = [];
  const wakeAll = () => {
    const w = waiters;
    waiters = [];
    w.forEach((r) => r());
  };

  const enqueue = (href) => {
    const k = keyOf(href);
    if (queued.has(k)) return;
    if (fetches + queue.length >= MAX_RESOURCE_FETCHES) {
      A.overCap.add(k);
      return;
    }
    queued.add(k);
    queue.push(k);
  };

  const visit = async (url, page, setSink) => {
    const key = keyOf(url);
    // Over the page cap a page-like URL is not fetched at all (links.resolve still checks it);
    // other files are, since their status and text are judged.
    if (claimed.size >= A.o.maxPages && /(?:^|\/)(?:[^/.]*|[^/]*\.html?)$/i
      .test(new URL(key).pathname)) {
      A.overCap.add(key);
      return;
    }
    fetches++;
    const res = await A.get(url);
    if (res.status !== 200 || !isHtml(res.contentType)) {
      A.resources.set(key, { url, status: res.status, finalUrl: res.finalUrl,
        contentType: res.contentType, bytes: res.bytes, error: res.error,
        text: res.text && res.text.length < 2e6 ? res.text : null });
      return;
    }
    const finalKey = keyOf(res.finalUrl || url);
    if (!A.internal(finalKey)) {
      A.resources.set(key, { url, status: res.status, finalUrl: res.finalUrl,
        contentType: res.contentType, note: 'redirects outside the site' });
      return;
    }
    if (claimed.has(finalKey)) return;
    if (claimed.size >= A.o.maxPages) {
      A.overCap.add(finalKey);
      return;
    }
    claimed.add(finalKey);
    const errors = [];
    setSink(errors);
    try {
      await page.goto(res.finalUrl || url, { waitUntil: 'load', timeout: A.o.timeout });
    } catch (e) {
      errors.push(`navigation: ${clip(e.message, 200)}`);
    }
    await A.settle(page);
    const rendered = await page.evaluate(renderedFacts, { base: A.base, siteUrl: A.siteUrl });
    const stat = await parser.evaluate(staticFacts, { html: res.text, url: res.finalUrl || url });
    setSink(null);
    A.pages.set(finalKey, {
      key: finalKey,
      url: res.finalUrl || url,
      type: A.pageType(finalKey),
      status: res.status,
      xRobots: res.headers['x-robots-tag'] || null,
      bytes: res.bytes,
      html: res.text,
      static: stat,
      rendered,
      consoleErrors: errors,
      order: A.order++,
    });
    const seen = new Set();
    for (const l of [...stat.links, ...rendered.links]) {
      const href = A.toAudit(l.href);
      if (!isHttp(href) || seen.has(href)) continue;
      seen.add(href);
      A.edges.push({ from: finalKey, href, raw: l.raw });
      if (A.internal(href)) enqueue(href);
    }
  };

  const newWorkerPage = async () => {
    const page = await ctx.newPage();
    const state = { sink: null };
    page.on('console', (m) => {
      if (m.type() === 'error' && state.sink) state.sink.push(clip(m.text(), 300));
    });
    page.on('pageerror', (e) => { if (state.sink) state.sink.push(`pageerror: ${clip(e.message, 300)}`); });
    return { page, state };
  };

  const worker = async () => {
    let w = await newWorkerPage();
    for (;;) {
      if (!queue.length) {
        if (!active) break;
        await new Promise((r) => waiters.push(r));
        continue;
      }
      const url = queue.shift();
      if (A.pages.size && Date.now() > A.crawlDeadline) {
        A.overCap.add(url);
        A.crawlTimeCut = true;
        continue;
      }
      active++;
      try {
        await withTimeout(visit(url, w.page, (s) => { w.state.sink = s; }),
          A.o.timeout * 2 + 15000, `visit ${url}`);
      } catch (e) {
        A.crawlErrors.push({ url, error: clip(e.message, 300) });
        await w.page.close().catch(() => {});
        w = await newWorkerPage();
      } finally {
        active--;
        wakeAll();
      }
    }
    await w.page.close().catch(() => {});
  };

  await Promise.all(Array.from({ length: A.o.concurrency }, worker));
  await ctx.close();
  if (A.crawlTimeCut) A.budgetCut.push('crawl (stopped at 40 % of --budget)');
  log(A, `crawl: ${A.pages.size} page(s), ${A.resources.size} other internal URL(s), `
    + `${A.overCap.size} over the cap, ${A.crawlErrors.length} error(s)`);
}

// ---------------------------------------------------------------------------------------------
// Checks: SEO

function ldNodes(data) {
  const out = [];
  const visit = (x) => {
    if (Array.isArray(x)) x.forEach(visit);
    else if (x && typeof x === 'object') {
      out.push(x);
      for (const v of Object.values(x)) if (v && typeof v === 'object') visit(v);
    }
  };
  visit(data);
  return out;
}

const hasType = (n, t) => [].concat(n['@type'] || []).includes(t);

function perPage(A, id, cat, title, list, fn, passText) {
  const fails = [];
  for (const p of list) {
    const r = fn(p);
    if (r) fails.push(`${A.rel(p.key)}: ${r}`);
  }
  const n = list.length;
  if (!n) {
    A.add(id, cat, title, 'SKIP', 'no page to judge', []);
    return;
  }
  A.add(id, cat, title, fails.length ? 'FAIL' : 'PASS',
    fails.length ? `${fails.length}/${n} page(s) fail` : `${n}/${n} page(s): ${passText}`, fails);
}

function checkSeo(A) {
  const pages = A.pageList;
  perPage(A, 'seo.h1', 'seo', 'exactly one <h1>', pages, (p) => {
    const n = p.static.h1.length;
    if (n === 1) return null;
    return `${n} <h1> in the served HTML${n ? ` (${p.static.h1.map((h) => `"${h}"`).join(', ')})`
      : ''}${p.rendered.h1 !== n ? `; ${p.rendered.h1} after scripts` : ''}`;
  }, 'one <h1> each');
  perPage(A, 'seo.title', 'seo', '<title> of 10-65 characters', pages, (p) => {
    const t = p.static.titles;
    if (t.length !== 1) return `${t.length} <title> elements`;
    const n = [...t[0]].length;
    return n >= 10 && n <= 65 ? null : `${n} chars: "${clip(t[0], 90)}"`;
  }, 'titles within 10-65 chars');
  perPage(A, 'seo.description', 'seo', 'meta description of 50-170 characters', pages, (p) => {
    const d = p.static.descriptions;
    if (d.length !== 1) return `${d.length} meta descriptions`;
    const n = [...d[0].trim()].length;
    return n >= 50 && n <= 170 ? null : `${n} chars: "${clip(d[0], 70)}"`;
  }, 'descriptions within 50-170 chars');
  perPage(A, 'seo.canonical', 'seo', 'rel=canonical, absolute and same-origin', pages, (p) => {
    const c = p.static.canonical;
    if (c.length !== 1) return `${c.length} rel=canonical links`;
    if (!isHttp(c[0].raw)) return `not absolute: "${clip(c[0].raw, 80)}"`;
    if (new URL(c[0].raw).origin !== A.siteOrigin) return `other origin: ${c[0].raw}`;
    return null;
  }, 'absolute same-origin canonical');
  perPage(A, 'seo.og-tags', 'seo', 'og:title, og:description, og:image, og:url, twitter:card',
    pages, (p) => {
      const og = p.static.og;
      const miss = [];
      if (!og.title.some((v) => v.trim())) miss.push('og:title');
      if (!og.description.some((v) => v.trim())) miss.push('og:description');
      if (!og.image.length) miss.push('og:image');
      else if (!isHttp(og.image[0].raw)) miss.push(`og:image not absolute ("${og.image[0].raw}")`);
      if (!og.url.length) miss.push('og:url');
      else if (!isHttp(og.url[0].raw)) miss.push(`og:url not absolute ("${og.url[0].raw}")`);
      if (!p.static.twitterCard.some((v) => v.trim())) miss.push('twitter:card');
      return miss.length ? `missing ${miss.join(', ')}` : null;
    }, 'all five present');
  perPage(A, 'seo.jsonld', 'seo', 'JSON-LD that parses, with @context and @type', pages, (p) => {
    const blocks = p.static.jsonld;
    if (!blocks.length) return 'no <script type="application/ld+json">';
    const bad = blocks.filter((b) => !b.ok);
    if (bad.length) return `${bad.length} block(s) do not parse: ${bad[0].error}`;
    const tops = blocks.flatMap((b) => [].concat(b.data));
    if (!tops.some((t) => t && t['@context'])) return 'no @context';
    if (!blocks.some((b) => ldNodes(b.data).some((n) => n['@type']))) return 'no @type';
    return null;
  }, 'valid JSON-LD');
  const nonRoot = pages.filter((p) => p.key !== keyOf(A.base));
  if (!nonRoot.length) {
    A.add('seo.breadcrumb', 'seo', 'BreadcrumbList on every non-root page', 'SKIP',
      'no non-root page was reachable by links (see site.entity-pages)');
  } else {
    perPage(A, 'seo.breadcrumb', 'seo', 'BreadcrumbList on every non-root page', nonRoot, (p) => {
      const ok = p.static.jsonld.filter((b) => b.ok).some((b) => ldNodes(b.data).some((n) =>
        hasType(n, 'BreadcrumbList') && Array.isArray(n.itemListElement)
        && n.itemListElement.length > 0));
      return ok ? null : 'no BreadcrumbList with itemListElement';
    }, 'BreadcrumbList present');
  }
  perPage(A, 'seo.lang', 'seo', '<html lang>', pages,
    (p) => (p.static.lang && p.static.lang.trim() ? null : 'no lang attribute'), 'lang set');
  perPage(A, 'seo.noindex', 'seo', 'no noindex outside the 404 page', pages, (p) => {
    const r = [...p.static.robots, p.xRobots].filter(Boolean).join(', ');
    return /noindex|none/i.test(r) ? `robots "${clip(r, 80)}"` : null;
  }, 'indexable');
}

async function checkOgImages(A) {
  const urls = new Map();
  for (const p of A.pageList) {
    const img = p.static.og.image[0];
    if (!img || !img.abs) continue;
    const u = A.toAudit(img.abs);
    if (!urls.has(u)) urls.set(u, []);
    urls.get(u).push(A.rel(p.key));
  }
  const withImg = A.pageList.filter((p) => p.static.og.image.length).length;
  if (!urls.size) {
    A.add('seo.og-image', 'seo', 'og:image fetchable (200, image/*)', 'FAIL',
      `0/${A.pages.size} page(s) declare og:image`, []);
    return;
  }
  const results = await pool([...urls.keys()], 6, (u) => A.get(u));
  const fails = [];
  results.forEach((r) => {
    if (r.status !== 200 || !/^image\//i.test(r.contentType)) {
      fails.push(`${r.url}: HTTP ${r.status} ${r.contentType || r.error || ''} (used by `
        + `${urls.get(r.url).slice(0, 3).join(', ')})`);
    }
  });
  const missing = A.pages.size - withImg;
  if (missing) fails.unshift(`${missing} page(s) declare no og:image`);
  A.add('seo.og-image', 'seo', 'og:image fetchable (200, image/*)', fails.length ? 'FAIL' : 'PASS',
    fails.length ? `${fails.length} problem(s) over ${urls.size} image(s)`
      : `${urls.size} image(s) serve 200 image/*`, fails,
    { images: results.map((r) => ({ url: r.url, status: r.status, type: r.contentType,
      bytes: r.bytes })) });
}

// ---------------------------------------------------------------------------------------------
// Checks: site files

async function parseXml(A, xml) {
  const ctx = await A.newContext();
  const page = await ctx.newPage();
  try {
    return await page.evaluate((src) => {
      const d = new DOMParser().parseFromString(src, 'application/xml');
      const err = d.querySelector('parsererror');
      if (err) return { ok: false, error: err.textContent.slice(0, 200) };
      const root = d.documentElement.localName;
      const locs = [...d.getElementsByTagNameNS('*', 'loc')].map((l) => l.textContent.trim());
      return { ok: true, root, ns: d.documentElement.namespaceURI, locs };
    }, xml);
  } finally {
    await ctx.close();
  }
}

async function checkSite(A) {
  const pages = A.pageList;
  // sitemap.xml
  const smUrl = `${A.base}sitemap.xml`;
  const sm = await A.get(smUrl);
  A.sitemap = { url: smUrl, status: sm.status, locs: null };
  const smEv = [];
  let smOk = false;
  if (sm.status !== 200) {
    smEv.push(`${smUrl}: HTTP ${sm.status}${sm.error ? ` (${sm.error})` : ''}`);
  } else {
    const x = await parseXml(A, sm.text || '');
    if (!x.ok) smEv.push(`does not parse: ${clip(x.error, 120)}`);
    else {
      let locs = x.locs;
      if (x.root === 'sitemapindex') {
        locs = [];
        for (const child of x.locs) {
          const c = await A.get(A.toAudit(child));
          if (c.status !== 200) {
            smEv.push(`child sitemap ${child}: HTTP ${c.status}`);
            continue;
          }
          const cx = await parseXml(A, c.text || '');
          if (!cx.ok) smEv.push(`child sitemap ${child} does not parse`);
          else locs.push(...cx.locs);
        }
      } else if (x.root !== 'urlset') {
        smEv.push(`root element <${x.root}>, expected <urlset> or <sitemapindex>`);
      }
      A.sitemap.locs = locs;
      const foreign = locs.filter((l) => !isHttp(l) || new URL(l).origin !== A.siteOrigin);
      foreign.forEach((l) => smEv.push(`not absolute on ${A.siteOrigin}: ${l}`));
      const listed = new Set(locs.filter(isHttp).map((l) => keyOf(A.toAudit(l))));
      const crawled = new Set(pages.map((p) => p.key));
      for (const k of crawled) if (!listed.has(k)) smEv.push(`crawled page missing: ${A.rel(k)}`);
      // A capped crawl cannot tell an uncrawled page from a dead entry: those are not judged.
      let unjudged = 0;
      for (const k of listed) {
        if (crawled.has(k)) continue;
        if (A.capped || !A.internal(k)) unjudged++;
        else smEv.push(`listed but not a crawled page: ${A.rel(k)}`);
      }
      if (unjudged) {
        A.sitemap.note = `${unjudged} listed URL(s) beyond the crawl (cap ${A.o.maxPages} pages`
          + `${A.crawlTimeCut ? ' or the time budget' : ''}, or --exclude) not judged`;
      }
      smOk = !smEv.length;
      if (smOk) A.sitemap.ok = true;
    }
  }
  const smNote = A.sitemap.note ? `; ${A.sitemap.note}` : '';
  A.add('site.sitemap', 'site', 'sitemap.xml parses and lists exactly the crawled pages',
    smOk ? 'PASS' : 'FAIL', smOk ? `${A.sitemap.locs.length} URL(s), every crawled page listed`
      + `${smNote || ', all crawled'}` : `${smEv.length} problem(s)${smNote}`, smEv);

  // robots.txt
  const rb = await A.get(`${A.base}robots.txt`);
  const rbEv = [];
  if (rb.status !== 200) rbEv.push(`${A.base}robots.txt: HTTP ${rb.status}`);
  else if (isHtml(rb.contentType)) rbEv.push(`served as ${rb.contentType}, not text`);
  else {
    const refs = [...(rb.text || '').matchAll(/^\s*sitemap\s*:\s*(\S+)/gim)].map((m) => m[1]);
    if (!refs.length) rbEv.push('no "Sitemap:" line');
    else if (!refs.some((r) => keyOf(A.toAudit(r)) === keyOf(smUrl))) {
      rbEv.push(`Sitemap: ${refs.join(', ')} does not name ${A.toSite(smUrl)}`);
    }
  }
  // A project site (base path below /) is crawled under the origin's robots.txt, which this build
  // does not own: reported, never failed.
  let originNote;
  if (A.basePath !== '/') {
    const orb = await A.get(`${A.origin}/robots.txt`);
    const refs = orb.status === 200 ? [...(orb.text || '').matchAll(/^\s*sitemap\s*:\s*(\S+)/gim)]
      .map((m) => m[1]) : [];
    const names = refs.some((r) => keyOf(A.toAudit(r)) === keyOf(smUrl));
    originNote = `note: crawlers read ${A.origin}/robots.txt for this project site (HTTP `
      + `${orb.status}); it names ${refs.length ? refs.join(', ') : 'no sitemap'}`
      + `${names ? '' : `, not ${A.toSite(smUrl)}`} (not judged: the origin is another build)`;
  }
  A.add('site.robots', 'site', 'robots.txt references the sitemap', rbEv.length ? 'FAIL' : 'PASS',
    rbEv.length ? rbEv[0] : 'Sitemap: line names sitemap.xml',
    originNote ? [...rbEv, originNote] : rbEv, originNote ? { origin: originNote } : undefined);

  // 404
  const probe = `${A.base}__site-audit-missing-${Date.now().toString(36)}/`;
  const nf = await A.get(probe);
  const nfEv = [];
  const linksHome = async (html, url) => {
    if (!html) return false;
    const ctx = await A.newContext();
    const page = await ctx.newPage();
    try {
      const s = await page.evaluate(staticFacts, { html, url });
      return s.links.some((l) => [keyOf(A.base), keyOf(A.siteUrl)].includes(keyOf(A.toAudit(l.href))))
        && { h1: s.h1.length, title: s.titles[0] || '' };
    } finally {
      await ctx.close();
    }
  };
  let nfStatus = 'FAIL';
  let nfSummary;
  if (nf.status !== 404) {
    nfEv.push(`a missing path answered HTTP ${nf.status}, not 404 (${probe})`);
    nfSummary = nfEv[0];
  } else {
    const custom = await linksHome(nf.text, probe);
    if (custom) {
      nfStatus = 'PASS';
      nfSummary = `a missing path answers 404 with the site's own page ("${clip(custom.title, 60)}")`;
    } else {
      const f = await A.get(`${A.base}404.html`);
      const own = f.status === 200 && await linksHome(f.text, `${A.base}404.html`);
      if (own) {
        nfStatus = 'PASS';
        nfSummary = 'a missing path answers 404; this server does not serve 404.html for it, '
          + 'but 404.html exists and links home';
      } else {
        nfSummary = 'a missing path answers 404 with a page that does not link back to the site '
          + `(not the site's own 404 page); ${A.base}404.html: HTTP ${f.status}`;
        nfEv.push(nfSummary);
      }
    }
  }
  A.add('site.404', 'site', 'a 404 page exists and answers 404', nfStatus, nfSummary, nfEv);

  // llms.txt
  const ll = await A.get(`${A.base}llms.txt`);
  const llOk = ll.status === 200 && !isHtml(ll.contentType) && (ll.text || '').trim().length > 0;
  A.add('site.llms', 'site', 'llms.txt exists', llOk ? 'PASS' : 'FAIL',
    llOk ? `${ll.bytes} bytes, ${ll.contentType}` : `HTTP ${ll.status} ${ll.contentType}`, []);

  // Every entity has its own page (owner rule): more than the landing is reachable.
  const types = [...new Set(pages.map((p) => p.type))];
  const entOk = pages.length >= 2 && types.length >= 2;
  const entEv = [];
  if (!entOk) {
    entEv.push('the owner\'s rule "every entity has its own page" needs a route per entity; only '
      + `${pages.length} page(s) of ${types.length} type(s) are reachable by links`);
    const routes = [...new Set(A.edges.filter((e) => A.internal(e.href) && isHashRoute(e.href))
      .map((e) => e.href))];
    if (routes.length) {
      entEv.push(`${routes.length} hash-route link(s), e.g. "${clip(routes[0].slice(routes[0]
        .indexOf('#')), 60)}": client-side routes are not pages a crawler can index`);
    }
  }
  A.add('site.entity-pages', 'site', 'entities have their own pages (more than the landing)',
    entOk ? 'PASS' : 'FAIL',
    `${pages.length} HTML page(s) of ${types.length} type(s) reachable by links: ${types.join(', ')}`,
    entEv);
}

// ---------------------------------------------------------------------------------------------
// Checks: links

async function checkLinks(A) {
  const internal = A.edges.filter((e) => A.internal(e.href));
  const targets = new Map();
  for (const e of internal) {
    const k = keyOf(e.href);
    if (!targets.has(k)) targets.set(k, []);
    targets.get(k).push(e);
  }
  const status = new Map();
  for (const [k] of targets) {
    if (A.pages.has(k)) status.set(k, 200);
    else if (A.resources.has(k)) status.set(k, A.resources.get(k).status);
  }
  const unknownAll = [...targets.keys()].filter((k) => !status.has(k));
  const unknown = unknownAll.slice(0, MAX_LINK_CHECKS);
  const fetched = await pool(unknown, 8, (k) => A.get(k, { body: false }));
  fetched.forEach((r, i) => status.set(unknown[i], r.status));
  const unchecked = unknownAll.length - unknown.length;
  const broken = [];
  for (const [k, es] of targets) {
    if (!status.has(k)) continue;
    const s = status.get(k);
    if (s !== 200) {
      broken.push(`${A.rel(k)} HTTP ${s} (from ${[...new Set(es.map((e) => A.rel(e.from)))]
        .slice(0, 3).join(', ')}; href "${clip(es[0].raw, 60)}")`);
    }
  }
  const more = unchecked ? `; ${unchecked} more target(s) over ${MAX_LINK_CHECKS} fetches not `
    + 'checked' : '';
  A.add('links.resolve', 'links', 'every internal link answers 200', broken.length ? 'FAIL' : 'PASS',
    broken.length ? `${broken.length}/${targets.size - unchecked} internal target(s) broken${more}`
      : `${targets.size - unchecked} internal target(s), all 200${more}`, broken);

  // Fragments: the target page must have the id; "#" alone is a dead link. A hash route or hash
  // state (#/..., #!..., #key=value) is client-side, not an id: it is counted apart, and
  // site.entity-pages judges whether the entities behind it also have pages.
  const fragFails = [];
  let fragCount = 0;
  const hashRoutes = new Set();
  for (const e of internal) {
    const raw = e.raw || '';
    const hashAt = e.href.indexOf('#');
    if (hashAt < 0) continue;
    let frag = e.href.slice(hashAt + 1);
    try {
      frag = decodeURIComponent(frag);
    } catch { /* keep it encoded */ }
    if (isHashRoute(e.href)) {
      hashRoutes.add(e.href);
      continue;
    }
    fragCount++;
    if (!frag) {
      fragFails.push(`${A.rel(e.from)}: href "${clip(raw, 40)}" points nowhere`);
      continue;
    }
    if (frag === 'top') continue;
    const target = A.pages.get(keyOf(e.href));
    if (!target) continue; // a broken page is counted by links.resolve
    const ids = new Set([...target.static.ids, ...target.rendered.ids]);
    if (!ids.has(frag)) fragFails.push(`${A.rel(e.from)}: "${clip(raw, 60)}" has no target id`);
  }
  const routes = hashRoutes.size ? `; ${hashRoutes.size} hash-route link(s) (#/..., #!..., `
    + '#key=value) are client-side routes or state, not judged here (see site.entity-pages)' : '';
  A.add('links.fragments', 'links', 'every #fragment link has a target', fragFails.length ? 'FAIL'
    : 'PASS', fragFails.length ? `${fragFails.length}/${fragCount} fragment link(s) dangle${routes}`
    : `${fragCount} fragment link(s), all resolve${routes}`, fragFails);

  // Orphans: every sitemap URL is reachable by links.
  if (!A.sitemap || !A.sitemap.locs) {
    A.add('links.orphans', 'links', 'no orphan pages (every sitemap URL is linked)', 'SKIP',
      'no parseable sitemap.xml to compare (see site.sitemap)');
  } else if (A.capped) {
    A.add('links.orphans', 'links', 'no orphan pages (every sitemap URL is linked)', 'SKIP',
      `the crawl stopped at ${A.pages.size} page(s) (${A.overCap.size} URL(s) over the cap); an `
        + 'unreached sitemap URL may be linked from an uncrawled page, so orphans are not judged');
  } else {
    const orphans = [];
    const extra = A.sitemap.locs.filter(isHttp).map((l) => keyOf(A.toAudit(l)))
      .filter((k) => !A.pages.has(k) && A.internal(k));
    const rs = await pool(extra, 8, (k) => A.get(k, { body: false }));
    rs.forEach((r, i) => {
      if (r.status === 200) orphans.push(`${A.rel(extra[i])} is in the sitemap, not linked`);
    });
    A.add('links.orphans', 'links', 'no orphan pages (every sitemap URL is linked)',
      orphans.length ? 'FAIL' : 'PASS', orphans.length ? `${orphans.length} orphan page(s)`
        : `${A.sitemap.locs.length} sitemap URL(s), all reachable by links`, orphans);
  }
}

// ---------------------------------------------------------------------------------------------
// Checks: responsive

async function checkResponsive(A) {
  const reps = A.reps;
  const sample = [...reps];
  for (const p of A.pageList) {
    if (sample.length >= A.o.layoutSample) break;
    if (!sample.includes(p)) sample.push(p);
  }
  perPage(A, 'responsive.viewport-meta', 'responsive', 'meta viewport width=device-width',
    A.pageList, (p) => {
      const v = p.static.viewport;
      if (!v.length) return 'no <meta name="viewport">';
      return /width\s*=\s*device-width/i.test(v[0]) ? null : `content "${v[0]}"`;
    }, 'width=device-width');

  const tasks = [];
  for (const w of WIDTHS) for (const p of sample) tasks.push({ w, p });
  const ctxs = new Map();
  for (const w of WIDTHS) {
    ctxs.set(w, await A.newContext({ viewport: { width: w, height: 800 }, isMobile: w <= 768,
      hasTouch: w <= 1024, deviceScaleFactor: 1 }));
  }
  const results = await pool(tasks, A.o.concurrency, async ({ w, p }) => {
    if (A.overBudget()) return { w, p, skipped: true };
    let page;
    try {
      return await withTimeout((async () => {
        page = await A.open(ctxs.get(w), p.url);
        const facts = await page.evaluate(layoutFacts, { mobile: MOBILE_WIDTHS.includes(w),
          tap: w === TAP_WIDTH, strict: A.o.strictTap });
        let menu = null;
        if ((MOBILE_WIDTHS.includes(w) || w === DESKTOP_WIDTH) && reps.includes(p)) {
          menu = await menuBehaviour(A, page, w);
        }
        return { w, p, facts, menu };
      })(), A.o.timeout * 3, `layout ${w}px ${p.url}`);
    } catch (e) {
      return { w, p, error: clip(e.message, 200) };
    } finally {
      if (page) await page.close().catch(() => {});
    }
  });
  for (const c of ctxs.values()) await c.close();

  const errs = results.filter((r) => r.error).map((r) => `${r.w}px ${A.rel(r.p.key)}: ${r.error}`);
  const ok = results.filter((r) => !r.error && !r.skipped);
  const skipped = results.filter((r) => r.skipped).length;
  if (skipped) {
    A.budgetCut.push(`responsive: ${skipped}/${results.length} page-width combination(s) not `
      + 'measured (time budget)');
  }
  // no horizontal scroll
  const hs = ok.filter((r) => r.facts.overflow > 1 || r.facts.clientWidth !== r.w).map((r) =>
    `${r.w}px ${A.rel(r.p.key)}: ${r.facts.clientWidth !== r.w ? `layout viewport is `
      + `${r.facts.clientWidth}px, not ${r.w}px (no usable meta viewport)` : `scrollWidth `
      + `${r.facts.scrollWidth} > clientWidth ${r.facts.clientWidth}`}`
    + `${r.facts.wide.length ? `; widest: ${[...new Set(r.facts.wide)].slice(0, 2).join(' | ')}`
      : ''}`);
  A.add('responsive.no-hscroll', 'responsive', `no horizontal scroll at ${WIDTHS.join('/')} px`,
    hs.length || errs.length ? 'FAIL' : ok.length ? 'PASS' : 'SKIP',
    hs.length ? `${hs.length}/${ok.length} page-width combination(s) scroll sideways`
      : `${ok.length} page-width combination(s) over ${sample.length} page(s), none scroll`,
    [...hs, ...errs], { widths: WIDTHS, pages: sample.map((p) => A.rel(p.key)) });

  // tap targets at 390
  const tapRes = ok.filter((r) => r.w === TAP_WIDTH);
  const tapOff = [];
  let checked = 0;
  let inline = 0;
  for (const r of tapRes) {
    checked += r.facts.tap.checked;
    inline += r.facts.tap.inline.length;
    r.facts.tap.offenders.forEach((o) => tapOff.push(`${A.rel(r.p.key)}: ${o}`));
  }
  A.add('responsive.tap-targets', 'responsive', `tap targets >= 44x44 CSS px at ${TAP_WIDTH} px`,
    tapOff.length || (!tapRes.length && !skipped) ? 'FAIL' : tapRes.length ? 'PASS' : 'SKIP',
    `${tapOff.length} offender(s) of ${checked} visible a/button/input on ${tapRes.length} page(s)`
      + (A.o.strictTap ? '' : `; ${inline} inline text link(s) exempt (WCAG 2.5.5 inline exception, `
        + '--strict-tap counts them)'), tapOff,
    { inlineExempt: tapRes.flatMap((r) => r.facts.tap.inline.map((x) => `${A.rel(r.p.key)}: ${x}`))
      .slice(0, 50) });

  // base font size on mobile
  const fontRes = ok.filter((r) => MOBILE_WIDTHS.includes(r.w));
  const fontFails = fontRes.filter((r) => smallText(r.facts.font))
    .map((r) => `${r.w}px ${A.rel(r.p.key)}: body ${r.facts.font.body}px, dominant text `
      + `${r.facts.font.dominant === null ? 'none (no visible text)'
        : `${r.facts.font.dominant}px`}, ${r.facts.font.smallShare}% of text under 16px`);
  const fs0 = fontRes[0] && fontRes[0].facts.font;
  A.add('responsive.font-size', 'responsive', 'base font size >= 16 px on mobile',
    fontFails.length || (!fontRes.length && !skipped) ? 'FAIL' : fontRes.length ? 'PASS' : 'SKIP',
    fontFails.length ? `${fontFails.length}/${fontRes.length} page-width combination(s) below 16px`
      : `body and dominant text >= 16px (landing: body ${fs0 && fs0.body}px, dominant `
        + `${fs0 && fs0.dominant}px, ${fs0 && fs0.smallShare}% under 16px)`, fontFails);

  // navbar collapses under md
  const navRes = ok.filter((r) => r.menu);
  const navFails = navRes.filter((r) => !r.menu.ok)
    .map((r) => `${r.w}px ${A.rel(r.p.key)}: ${r.menu.reason}`);
  A.add('responsive.nav-collapse', 'responsive',
    'navbar collapses into a menu button under md; it opens and closes',
    navFails.length || (!navRes.length && !skipped) ? 'FAIL' : navRes.length ? 'PASS' : 'SKIP',
    navFails.length ? `${navFails.length}/${navRes.length} check(s) fail`
      : `${navRes.length} check(s) at ${[...MOBILE_WIDTHS, DESKTOP_WIDTH].join('/')} px pass `
        + `(${navRes[0] && navRes[0].menu.button})`, navFails,
    { runs: navRes.map((r) => ({ width: r.w, page: A.rel(r.p.key), ...r.menu })) });
}

/** Mobile text too small: the body size, and the dominant visible size when there is text. */
function smallText(font) {
  return font.body < 16 || (font.dominant !== null && font.dominant < 16);
}

async function menuBehaviour(A, page, w) {
  const m = await page.evaluate(findMenu, { preferVisible: w !== DESKTOP_WIDTH });
  if (w === DESKTOP_WIDTH) {
    if (!m.found) return { ok: m.links >= 2, reason: `no menu button; ${m.links} visible nav link(s)` };
    if (m.buttonVisible) return { ok: false, reason: `menu button ${m.button} still shown at ${w}px`, button: m.button };
    // The desktop shows the navigation: the menu itself, or an inline nav of >= 2 links.
    if (m.targetId && !m.targetVisible && m.links < 2) {
      return { ok: false, reason: `menu #${m.targetId} hidden at ${w}px and ${m.links} visible `
        + 'nav link(s)' };
    }
    return { ok: true, reason: m.targetId && !m.targetVisible ? `button hidden, ${m.links} inline `
      + 'nav links shown' : 'menu expanded, button hidden', button: m.button };
  }
  if (!m.found) return { ok: false, reason: m.reason };
  if (!m.buttonVisible) return { ok: false, reason: `menu button ${m.button} is not visible`, button: m.button };
  if (m.targetId && m.targetVisible) return { ok: false, reason: `menu #${m.targetId} is open before any click`, button: m.button };
  const btn = page.locator('[data-site-audit-menu]');
  const arg = { targetId: m.targetId, before: m.links };
  try {
    await btn.click({ timeout: 5000 });
    await page.waitForFunction(menuOpen, arg, { timeout: 4000 });
  } catch (e) {
    return { ok: false, reason: `menu did not open on click (${clip(e.message, 80)})`, button: m.button };
  }
  const expanded = await btn.getAttribute('aria-expanded');
  const closed = (timeout) => page.waitForFunction((a) => {
    const S = window.__siteAudit;
    if (a.targetId) {
      const t = document.getElementById(a.targetId);
      return !t || !S.visible(t);
    }
    const scope = S.topNavScope();
    return !scope || [...scope.querySelectorAll('a[href]')].filter(S.visible).length <= a.before;
  }, arg, { timeout }).then(() => true).catch(() => false);
  const click = (loc) => loc.click({ timeout: 2500 }).then(() => true).catch(() => false);
  // A second click on the button closes it; an open drawer may cover its own button, and then
  // its close control (or backdrop), or Escape, does.
  let via = null;
  if (await click(btn) && await closed(4000)) via = 'a second click';
  if (!via) {
    const c = await page.evaluate(markMenuClose, { targetId: m.targetId });
    if (c && await click(page.locator('[data-site-audit-menu-close]')) && await closed(4000)) {
      via = `its close control ${c}`;
    }
  }
  if (!via) {
    await page.keyboard.press('Escape');
    if (await closed(2000)) via = 'Escape';
  }
  if (!via) {
    return { ok: false, reason: 'menu did not close: not by a second click on its button, a '
      + 'close control or Escape', button: m.button };
  }
  return { ok: true, reason: `opens and closes (closed by ${via})`, button: m.button,
    ariaExpandedWhenOpen: expanded };
}

// ---------------------------------------------------------------------------------------------
// Checks: Flowbite Pro and modern UI

function checkFlowbite(A) {
  const pages = A.pageList;
  perPage(A, 'flowbite.js', 'flowbite', 'Flowbite JS loaded', pages, (p) => {
    const f = p.rendered.flowbite;
    return f.js ? null : `no window.initFlowbite/Flowbite/FlowbiteInstances (scripts: `
      + `${f.scripts.length ? f.scripts.join(', ') : 'none named flowbite'})`;
  }, 'Flowbite JS present');
  const used = new Set();
  const defined = new Set();
  let gray = 0;
  for (const p of pages) {
    p.rendered.tokensUsed.forEach((t) => used.add(t));
    p.rendered.tokensDefined.forEach((t) => defined.add(t));
    gray = Math.max(gray, p.rendered.legacyGray);
  }
  const noTok = pages.filter((p) => !p.rendered.tokensDefined.length).map((p) =>
    `${A.rel(p.key)}: ${p.rendered.tokensUsed.length ? `classes ${p.rendered.tokensUsed.slice(0, 4)
      .join(' ')} used but not defined in any stylesheet` : 'no v4 semantic token class'}; `
      + `${p.rendered.legacyGray} legacy gray-* classes`);
  A.add('flowbite.v4-tokens', 'flowbite',
    'Flowbite v4 semantic tokens used and defined (bg-neutral-primary*, text-heading, ...)',
    noTok.length ? 'FAIL' : 'PASS', noTok.length ? `${noTok.length}/${pages.length} page(s) lack `
      + 'v4 tokens' : `${defined.size} token class(es) used and defined: ${[...defined].slice(0, 8)
      .join(' ')}`, noTok, { used: [...used], defined: [...defined], maxLegacyGray: gray });
  perPage(A, 'flowbite.navbar', 'flowbite',
    'navbar (top nav, home link, a link list in it or in the menu its button controls)',
    pages, (p) => {
      const n = p.rendered.navbar;
      if (!n) return 'no header/nav at the top';
      const miss = [];
      const links = n.links + (n.menuLinks || 0);
      if (!n.hasNav) miss.push('no <nav>');
      if (!n.homeLink) miss.push('no link to the home page');
      if (n.lists < 1 && !n.menuLists) {
        miss.push('no list of >= 2 links in the navbar or in a menu its button controls');
      }
      if (links < 3) miss.push(`${links} link(s)`);
      return miss.length ? miss.join(', ') : null;
    }, 'navbar with home link and menu');
  perPage(A, 'flowbite.footer', 'flowbite', 'footer with multiple link columns', pages, (p) => {
    const f = p.rendered.footer;
    if (!f) return 'no <footer>';
    if (f.columns < 2 || f.sideBySide < 2) {
      return `${f.columns} link list(s) of >= 2 links, ${f.sideBySide} side by side at `
        + `${DESKTOP_WIDTH}px, ${f.headings} heading(s), ${f.links} link(s)`;
    }
    return null;
  }, '>= 2 link columns');
}

function checkVerifyMjs(A) {
  const id = 'flowbite.verify-mjs';
  const title = 'flowbite-pro verify.mjs S0-S5 on the source checkout (--repo)';
  const script = path.join(HOME, '.claude/skills/flowbite-pro/verify.mjs');
  if (!A.o.repo) {
    A.add(id, 'flowbite', title, 'SKIP', 'no --repo <checkout> given; this signal reads source files');
    return;
  }
  if (!fs.existsSync(script)) {
    A.add(id, 'flowbite', title, 'SKIP', `${script} not found`);
    return;
  }
  let out;
  try {
    out = execFileSync(process.execPath, [script, A.o.repo, '--json'],
      { encoding: 'utf8', timeout: 180000, stdio: ['ignore', 'pipe', 'pipe'] });
  } catch (e) {
    out = e.stdout;
    if (!out) {
      A.add(id, 'flowbite', title, 'ERROR', `verify.mjs failed: ${clip(e.message, 200)}`);
      return;
    }
  }
  const r = JSON.parse(out)[0];
  const ev = [...(r.findings || []).map((f) => `${f.signal} ${f.path}: ${f.evidence}`),
    ...(r.policyErrors || []).map((e) => `policy: ${JSON.stringify(e)}`)];
  (r.exempted || []).forEach((f) => ev.push(`exempted ${f.signal} ${f.path}: ${f.because || ''}`));
  A.add(id, 'flowbite', title, r.ok ? 'PASS' : 'FAIL',
    r.ok ? `clean (${(r.layouts || []).length} layout(s))` : `${(r.findings || []).length} finding(s)`
      + ` in ${A.o.repo}`, ev, { repo: A.o.repo, s0: r.s0, layouts: r.layouts });
}

// ---------------------------------------------------------------------------------------------
// Checks: Alpine.js

async function checkAlpine(A) {
  const ctx = await A.newContext();
  try {
    const fails = [];
    const seen = [];
    for (const p of A.reps) {
      if (A.overBudget() && seen.length + fails.length) {
        A.budgetCut.push(`alpine.present: stopped after ${seen.length + fails.length}/`
          + `${A.reps.length} page type(s) (time budget)`);
        break;
      }
      const page = await A.open(ctx, p.url);
      const st = await page.waitForFunction(() => (typeof window.Alpine !== 'undefined'
        && document.querySelector('[x-data]') ? { v: window.Alpine.version || '?',
        n: document.querySelectorAll('[x-data]').length } : false), null, { timeout: 3000 })
        .then((h) => h.jsonValue()).catch(() => null);
      if (!st) {
        const f = await page.evaluate(() => ({ a: typeof window.Alpine !== 'undefined',
          n: document.querySelectorAll('[x-data]').length }));
        fails.push(`${A.rel(p.key)}: window.Alpine ${f.a ? 'defined' : 'undefined'}, ${f.n} [x-data]`);
      } else seen.push(`${A.rel(p.key)}: Alpine ${st.v}, ${st.n} [x-data]`);
      await page.close();
    }
    A.add('alpine.present', 'alpine', 'window.Alpine defined and >= 1 [x-data]',
      fails.length ? 'FAIL' : 'PASS', fails.length ? `${fails.length}/${A.reps.length} page type(s) `
        + 'without Alpine' : seen.join('; '), fails);
  } finally {
    await ctx.close();
  }

  // Theme toggle: switches html.dark both ways, each state survives a reload (localStorage).
  const tctx = await A.newContext({ colorScheme: 'light' });
  const ev = [];
  let status = 'FAIL';
  let summary;
  try {
    const page = await A.open(tctx, A.base);
    const dark = () => page.evaluate(() => document.documentElement.classList.contains('dark'));
    const store = () => page.evaluate(() => JSON.stringify(Object.entries(localStorage)));
    const t = await page.evaluate(findThemeToggle);
    if (!t.found) {
      summary = `no visible theme toggle at ${DESKTOP_WIDTH}px`;
    } else {
      const s0 = await dark();
      const ls0 = await store();
      let via = 'toggle';
      const flipped = (from, timeout) => page.waitForFunction((f) => document.documentElement
        .classList.contains('dark') !== f, from, { timeout }).then(() => true);
      // A toggle flips html.dark itself; a theme menu (Light / Dark / System) opens, and the
      // option naming the other scheme that appeared with it is clicked; a cycling control
      // (System -> Light -> Dark) is clicked again, up to three times.
      const flip = async (from) => {
        for (let n = 1; n <= 3; n++) {
          await page.evaluate(markThemeShown);
          await page.locator('[data-site-audit-theme]').click({ timeout: 5000 });
          if (await flipped(from, 1500).catch(() => false)) {
            if (n > 1) via = `${n} clicks`;
            return;
          }
          const opt = await page.evaluate(markThemeOption, from ? 'light' : 'dark');
          if (opt) {
            via = `menu (${opt})`;
            await page.locator('[data-site-audit-theme-option]').click({ timeout: 5000 });
            await flipped(from, 4000);
            return;
          }
        }
        throw new Error(`html.dark did not switch within 3 clicks and no ${from ? 'light' : 'dark'}`
          + ' option appeared');
      };
      const reload = async () => {
        await page.reload({ waitUntil: 'load' });
        await A.settle(page);
        await page.evaluate(findThemeToggle);
      };
      try {
        await flip(s0);
        const s1 = await dark();
        const ls1 = await store();
        await reload();
        const s1r = await dark();
        await flip(s1r);
        const s2 = await dark();
        await reload();
        const s2r = await dark();
        if (ls1 === ls0) ev.push('localStorage did not change on toggle');
        if (s1r !== s1) ev.push(`html.dark=${s1} after the toggle, ${s1r} after a reload`);
        if (s2r !== s2) ev.push(`html.dark=${s2} after the second toggle, ${s2r} after a reload`);
        status = ev.length ? 'FAIL' : 'PASS';
        summary = ev.length ? ev[0] : `${t.el} via ${via}: html.dark ${s0} -> ${s1} -> ${s2}, `
          + 'each kept across a reload via localStorage';
      } catch (e) {
        summary = `${t.el}: html.dark did not switch (${clip(e.message, 110)})`;
      }
    }
  } catch (e) {
    status = 'ERROR';
    summary = clip(e.message, 200);
  } finally {
    await tctx.close();
  }
  A.add('alpine.theme-toggle', 'alpine', 'theme toggle switches html.dark and persists',
    status, summary, ev.length ? ev : status === 'PASS' ? [] : [summary]);
}

// ---------------------------------------------------------------------------------------------
// Checks: accessibility

/** axe-core from --axe <dir|axe.min.js>, else <node-modules>/axe-core; null when absent. */
function resolveAxe(o) {
  const c = o.axePath || path.join(o.nodeModules, 'axe-core');
  const file = /\.js$/i.test(c) ? c : path.join(c, 'axe.min.js');
  if (!fs.existsSync(file)) return { file: null, tried: file };
  let version = '?';
  try {
    version = JSON.parse(fs.readFileSync(path.join(path.dirname(file), 'package.json'))).version;
  } catch { /* keep ? */ }
  return { file, version };
}

/** --axe was asked for: axe-core must exist, or the run stops with exit 2 before any work. */
function requireAxe(o) {
  if (!o.axe) return null;
  const axe = resolveAxe(o);
  if (!axe.file) {
    envFail(`axe-core is missing: ${axe.tried} does not exist. Install it (yarn add -D axe-core) `
      + 'in that node_modules, point --node-modules <dir> or $SITE_AUDIT_NODE_MODULES at one that '
      + 'has it, pass --axe <dir|axe.min.js>, or drop --axe.');
  }
  return axe;
}

async function checkA11y(A) {
  const axe = A.axe;
  if (!axe) {
    const why = 'not requested; pass --axe to run axe-core';
    A.add('a11y.axe-light', 'a11y', 'axe-core WCAG 2.2 AA, light mode', 'SKIP', why);
    A.add('a11y.axe-dark', 'a11y', 'axe-core WCAG 2.2 AA, dark mode', 'SKIP', why);
    return;
  }
  const src = fs.readFileSync(axe.file, 'utf8');
  for (const mode of ['light', 'dark']) {
    const ctx = await A.newContext({ colorScheme: mode, bypassCSP: true });
    const ev = [];
    const runs = [];
    let forced = 0;
    try {
      for (const p of A.reps) {
        if (A.overBudget()) {
          A.budgetCut.push(`a11y.axe-${mode}: stopped after ${runs.length}/${A.reps.length} `
            + 'page type(s) (time budget)');
          break;
        }
        const page = await A.open(ctx, p.url);
        const f = await page.evaluate((m) => {
          const h = document.documentElement;
          const was = h.classList.contains('dark');
          if (m === 'dark' && !was) h.classList.add('dark');
          if (m === 'light' && was) h.classList.remove('dark');
          return (m === 'dark') !== was;
        }, mode);
        if (f) forced++;
        await page.evaluate(() => window.__siteAudit.frames());
        await page.addScriptTag({ content: src });
        const v =await page.evaluate(async (tags) => {
          const r = await window.axe.run(document, { runOnly: { type: 'tag', values: tags },
            resultTypes: ['violations'] });
          return r.violations.map((x) => ({ id: x.id, impact: x.impact, nodes: x.nodes.length,
            targets: x.nodes.slice(0, 3).map((n) => n.target.join(' ')) }));
        }, AXE_TAGS);
        runs.push({ page: A.rel(p.key), violations: v });
        v.forEach((x) => ev.push(`${A.rel(p.key)}: ${x.id} (${x.impact}, ${x.nodes} node(s)) `
          + `${x.targets.slice(0, 2).join(' | ')}`));
        await page.close();
      }
      const n = runs.reduce((a, r) => a + r.violations.length, 0);
      A.add(`a11y.axe-${mode}`, 'a11y', `axe-core WCAG 2.2 AA, ${mode} mode`,
        n ? 'FAIL' : runs.length ? 'PASS' : 'SKIP',
        `${n} violation rule(s) on ${runs.length} page type(s); axe ${axe.version}`
          + (forced ? `; html.dark ${mode === 'dark' ? 'added' : 'removed'} by the audit on `
            + `${forced} page(s) (no prefers-color-scheme default)` : ''), ev, { runs });
    } catch (e) {
      A.add(`a11y.axe-${mode}`, 'a11y', `axe-core WCAG 2.2 AA, ${mode} mode`, 'ERROR',
        clip(e.message, 200), ev);
    } finally {
      await ctx.close();
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Checks: runtime

async function checkRuntime(A) {
  const errs = [];
  for (const p of A.pageList) p.consoleErrors.forEach((e) => errs.push(`${A.rel(p.key)}: ${e}`));
  A.crawlErrors.forEach((e) => errs.push(`${A.rel(e.url)}: crawl: ${e.error}`));
  A.add('runtime.console', 'runtime', 'no console errors on any page', errs.length ? 'FAIL' : 'PASS',
    errs.length ? `${errs.length} error(s) on ${new Set(errs.map((e) => e.split(':')[0])).size} `
      + 'page(s)' : `${A.pages.size} page(s), no console error`, errs);

  const ctx = await A.newContext();
  try {
    const page = await ctx.newPage();
    const sizes = [];
    page.on('requestfinished', (req) => sizes.push(req.sizes().then((s) => ({
      url: req.url(), type: req.resourceType(), bytes: s.responseBodySize + s.responseHeadersSize,
    })).catch(() => null)));
    await page.addInitScript(LCP_INIT);
    await page.goto(A.base, { waitUntil: 'load' });
    await A.settle(page);
    const lcp = await page.waitForFunction(() => window.__siteAuditLcp, null, { timeout: 10000 })
      .then((h) => h.jsonValue()).catch(() => null);
    const list = (await Promise.all(sizes)).filter(Boolean);
    const total = list.reduce((a, r) => a + r.bytes, 0);
    const byType = {};
    list.forEach((r) => { byType[r.type] = (byType[r.type] || 0) + r.bytes; });
    const top = [...list].sort((a, b) => b.bytes - a.bytes).slice(0, 5)
      .map((r) => `${(r.bytes / 1024).toFixed(1)} KiB ${r.type} ${A.rel(r.url)}`);
    A.add('runtime.transfer', 'runtime', 'landing transfer size (informational)', 'INFO',
      `${(total / 1024).toFixed(1)} KiB over ${list.length} request(s), cold cache, after network `
        + `idle; by type: ${Object.entries(byType).map(([k, v]) => `${k} ${(v / 1024).toFixed(0)}`)
          .join(', ')} KiB`, top, { total, requests: list.length, byType });
    A.add('runtime.lcp', 'runtime', 'landing LCP (informational, headless)', 'INFO',
      lcp ? `${lcp.ms} ms, element ${lcp.element}${lcp.url ? ` (${A.rel(lcp.url)})` : ''}`
        : 'no largest-contentful-paint entry', [], lcp || undefined);
  } finally {
    await ctx.close();
  }
}

// ---------------------------------------------------------------------------------------------
// Checks: functions to keep

function candidates(A, pred) {
  const land = A.landing;
  const rest = A.pageList.filter((p) => p !== land && pred(p));
  return [land, ...rest].filter(Boolean).slice(0, 10);
}

async function checkFunctions(A) {
  const want = (name) => A.o.requireFunctions.includes(name);
  const q = A.o.fnQuery;
  const ctx = await A.newContext();
  try {
    // know_search through window.sigTools (a site's MCP-style tool bridge)
    if (want('know-search')) {
      const id = 'fn.know-search';
      const title = `window.sigTools.call('know_search', {query:'${q}', limit:3}) has hits`;
      let done = false;
      const ev = [];
      for (const p of candidates(A, (q) => q.rendered.sigTools)) {
        const page = await A.open(ctx, p.url);
        try {
          await page.waitForFunction(() => window.sigTools && typeof window.sigTools.call
            === 'function', null, { timeout: 15000 });
        } catch {
          ev.push(`${A.rel(p.key)}: no window.sigTools.call`);
          await page.close();
          continue;
        }
        const r = await page.evaluate(async (query) => {
          try {
            return { ok: true, v: await window.sigTools.call('know_search',
              { query, limit: 3 }) };
          } catch (e) {
            return { ok: false, error: String(e && e.message) };
          }
        }, q);
        await page.close();
        if (!r.ok) {
          ev.push(`${A.rel(p.key)}: threw ${clip(r.error, 120)}`);
          continue;
        }
        let hits = r.v && r.v.structuredContent && r.v.structuredContent.hits;
        if (!hits) {
          try {
            hits = JSON.parse(r.v.content[0].text).hits;
          } catch { /* none */ }
        }
        if (r.v && !r.v.isError && Array.isArray(hits) && hits.length) {
          A.add(id, 'fn', title, 'PASS', `${A.rel(p.key)}: ${hits.length} hit(s), first `
            + `${hits[0].path || hits[0].title || JSON.stringify(hits[0]).slice(0, 60)}`);
          done = true;
          break;
        }
        ev.push(`${A.rel(p.key)}: answered ${clip(JSON.stringify(r.v), 160)}`);
      }
      if (!done) A.add(id, 'fn', title, 'FAIL', ev[0] || 'no page answers', ev);
    }

    // ECharts heatmap
    if (want('heatmap')) {
      const id = 'fn.heatmap';
      const title = 'the ECharts heatmap renders a non-blank canvas';
      let done = false;
      const ev = [];
      for (const p of candidates(A, (q) => q.rendered.echartsHint)) {
        const page = await A.open(ctx, p.url);
        let st = await page.evaluate(heatmapState);
        if (!st.ok) {
          // Walk the page one viewport at a time so charts that initialise when visible do so.
          const height = await page.evaluate(() => document.documentElement.scrollHeight);
          for (let y = 0; !st.heatmaps.length && y < height; y += 600) {
            await page.evaluate((top) => window.scrollTo(0, top), y);
            await page.evaluate(() => window.__siteAudit.frames());
            st = await page.evaluate(heatmapState);
          }
          // Bring the heatmap (or the likeliest chart box) into view, then wait for its paint.
          await page.evaluate(() => {
            const el = document.querySelector('[data-site-audit-heatmap]')
              || document.querySelector('[_echarts_instance_]') || document.querySelector(
                '[id*="heatmap" i], [class*="heatmap" i], [id*="matrix" i], [data-chart]');
            if (el) el.scrollIntoView({ block: 'center' });
          });
          await page.waitForFunction(`(${heatmapState})().ok`, null,
            { timeout: 10000, polling: 'raf' }).catch(() => {});
          st = await page.evaluate(heatmapState);
        }
        await page.close();
        const m = st.heatmaps.find((x) => x.width > 0 && x.height > 0 && x.painted !== 0);
        if (m) {
          A.add(id, 'fn', title, 'PASS', `${A.rel(p.key)}: ${m.el} ${m.renderer} ${m.width}x`
            + `${m.height}, ${m.painted < 0 ? 'pixels unreadable' : `${m.painted} painted samples`}`
            + `${m.verified ? ', series type heatmap verified' : ', series type not verifiable'}`);
          done = true;
          break;
        }
        ev.push(`${A.rel(p.key)}: ${st.instances} ECharts instance(s), `
          + `${st.heatmaps.length} heatmap(s)${st.heatmaps.length ? ` (${JSON.stringify(st.heatmaps[0])})` : ''}`
          + `${st.echartsGlobal ? '' : ', no window.echarts'}`);
      }
      if (!done) A.add(id, 'fn', title, 'FAIL', ev[0] || 'no page with ECharts', ev);
    }

    // An Ask form (an input labelled ask or question) answering with links to files
    if (want('ask')) {
      const id = 'fn.ask';
      const title = 'the Ask form answers with links to files';
      let done = false;
      const ev = [];
      for (const p of candidates(A, (q) => q.rendered.askForm)) {
        const page = await A.open(ctx, p.url);
        const f = await page.evaluate(markAskForm);
        if (!f.found) {
          ev.push(`${A.rel(p.key)}: no form labelled ask/question`);
          await page.close();
          continue;
        }
        const input = page.locator('[data-site-audit-ask]');
        try {
          await page.waitForFunction(() => {
            const i = document.querySelector('[data-site-audit-ask]');
            const b = i && i.form && i.form.querySelector('button[type="submit"], button:not([type]),'
              + ' input[type="submit"]');
            return i && !i.disabled && !i.readOnly && (!b || !b.disabled);
          }, null, { timeout: 15000 });
          const before = await page.evaluate(fileLinks);
          await input.fill(q);
          await input.press('Enter');
          const diff = (b) => {
            const left = new Map();
            b.forEach((h) => left.set(h, (left.get(h) || 0) + 1));
            const now = [];
            for (const a of document.querySelectorAll('a[href]')) {
              let u;
              try { u = new URL(a.href); } catch { continue; }
              if (!/^https?:$/.test(u.protocol)) continue;
              if (!(/\/(blob|raw|tree)\/[^/]+\/./.test(u.pathname)
                || /\/[^/]+\.[a-z0-9]{1,8}$/i.test(u.pathname))) continue;
              const n = left.get(a.href) || 0;
              if (n) left.set(a.href, n - 1);
              else now.push(a.href);
            }
            return now.length ? now.slice(0, 5) : false;
          };
          let got = null;
          const deadline = Date.now() + 20000;
          while (!got && Date.now() < deadline) {
            try {
              got = await page.waitForFunction(diff, before,
                { timeout: Math.max(1000, deadline - Date.now()), polling: 'raf' })
                .then((h) => h.jsonValue());
            } catch (e) {
              if (/destroyed|navigat/i.test(e.message)) {
                await A.settle(page);
                continue;
              }
              break;
            }
          }
          if (got && got.length) {
            A.add(id, 'fn', title, 'PASS', `${A.rel(p.key)}: "${q}" answered with `
              + `${got.length}+ new file link(s), e.g. ${got[0]}`, got);
            done = true;
          } else {
            ev.push(`${A.rel(p.key)}: ${f.form}: no new link to a file within 20 s of submitting`);
          }
        } catch (e) {
          ev.push(`${A.rel(p.key)}: ${clip(e.message, 160)}`);
        }
        await page.close();
        if (done) break;
      }
      if (!done) A.add(id, 'fn', title, 'FAIL', ev[0] || 'no Ask form on any page', ev);
    }
  } finally {
    await ctx.close();
  }
}

// ---------------------------------------------------------------------------------------------
// Checks: NDA

function checkNda(A) {
  const id = 'nda.denylist';
  const title = 'no page contains a denylisted word';
  if (!A.o.denylist) {
    A.add(id, 'nda', title, 'SKIP', 'no --denylist <file> given; the audit never creates one');
    return;
  }
  // Diacritics are folded on both sides, so "Zorblax" also matches "Zörblax" (as the owner's
  // hub scanner does).
  const fold = (t) => t.normalize('NFD').replace(/\p{M}/gu, '');
  let words;
  try {
    words = fs.readFileSync(A.o.denylist, 'utf8').split(/\r?\n/)
      .map((l, i) => ({ w: fold(l.replace(/#.*/, '').trim()).toLowerCase(), line: i + 1 }))
      .filter((x) => x.w);
  } catch (e) {
    A.add(id, 'nda', title, 'ERROR', `cannot read the denylist: ${clip(e.message, 120)}`);
    return;
  }
  const split = (t) => t.replace(/([a-zà-ɏ])([A-Z])/g, '$1 $2').toLowerCase()
    .split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const docs = [];
  for (const p of A.pageList) docs.push({ where: A.rel(p.key), text: `${p.html || ''}\n${p.rendered.text}` });
  for (const [k, r] of A.resources) if (r.text) docs.push({ where: A.rel(k), text: r.text });
  if (A.sitemap && A.sitemap.locs) docs.push({ where: '/sitemap.xml', text: A.sitemap.locs.join('\n') });
  const hits = [];
  for (const d of docs) {
    const folded = fold(d.text);
    const lower = folded.toLowerCase();
    const tokens = new Set(split(folded));
    for (const { w, line } of words) {
      const found = w.length >= 6 ? lower.includes(w) : tokens.has(w) || (/[^\p{L}\p{N}]/u.test(w)
        && lower.includes(w));
      if (!found) continue;
      // Whether it stands as a word or only inside longer words tells a leak from a likely
      // false positive, without printing the word.
      const esc = w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      const whole = tokens.has(w) || new RegExp(`(?<![\\p{L}\\p{N}])${esc}(?![\\p{L}\\p{N}])`, 'u')
        .test(lower);
      const n = lower.split(w).length - 1;
      hits.push(`${d.where}: denylist line ${line} (${w.length} chars, ${whole ? 'as a whole word'
        : 'only inside longer words'}, ${n} occurrence(s))`);
    }
  }
  A.add(id, 'nda', title, hits.length ? 'FAIL' : 'PASS',
    hits.length ? `${hits.length} hit(s); words are named by denylist line only, never printed`
      : `${words.length} word(s) over ${docs.length} document(s), no hit`, hits);
}

// ---------------------------------------------------------------------------------------------
// Report

function render(A, meta) {
  const L = [];
  L.push(`site-audit ${VERSION}  base ${A.base}${A.siteUrl !== A.base ? `  site-url ${A.siteUrl}`
    : ''}`);
  L.push(`pages ${A.pages.size} (types: ${[...new Set(A.pageList.map((p) => p.type))].join(', ')})`
    + `  other internal URLs ${A.resources.size}  over cap ${A.overCap.size}  started `
    + `${meta.startedAt}  ${meta.seconds}s  chromium ${meta.chromium}`);
  if (A.o.exclude.length) L.push(`excluded (other sites): ${A.o.exclude.join(' ')}`);
  if (A.budgetCut.length) {
    L.push(`INCOMPLETE (--budget ${A.o.budget} s): ${A.budgetCut.join('; ')}`);
  }
  L.push('');
  const order = CATEGORIES.map(([c]) => c);
  const sorted = [...A.checks].sort((a, b) => order.indexOf(a.category) - order.indexOf(b.category));
  for (const c of sorted) {
    L.push(`${c.status.padEnd(5)} ${c.id.padEnd(24)} ${c.title}: ${c.summary}`);
    if (c.status !== 'PASS') for (const e of c.evidence) L.push(`    ${e}`);
  }
  L.push('');
  const s = meta.summary;
  L.push(`SUMMARY ${s.checks} checks: ${s.PASS} PASS, ${s.FAIL} FAIL, ${s.ERROR} ERROR, `
    + `${s.SKIP} SKIP, ${s.INFO} INFO; exit ${meta.exit}`);
  for (const [c, name] of CATEGORIES) {
    const b = s.byCategory[c];
    if (!b) continue;
    L.push(`  ${c.padEnd(11)} ${String(b.PASS).padStart(2)} pass ${String(b.FAIL + b.ERROR)
      .padStart(2)} fail ${String(b.SKIP).padStart(2)} skip ${String(b.INFO).padStart(2)} info   `
      + `${name}`);
  }
  return `${L.join('\n')}\n`;
}

function summarize(A) {
  const s = { checks: A.checks.length, PASS: 0, FAIL: 0, ERROR: 0, SKIP: 0, INFO: 0, byCategory: {} };
  for (const c of A.checks) {
    s[c.status]++;
    const b = s.byCategory[c.category] ||= { PASS: 0, FAIL: 0, ERROR: 0, SKIP: 0, INFO: 0 };
    b[c.status]++;
  }
  return s;
}

const GROUP_IDS = {
  seo: ['seo.h1', 'seo.title', 'seo.description', 'seo.canonical', 'seo.og-tags', 'seo.jsonld',
    'seo.breadcrumb', 'seo.lang', 'seo.noindex'],
  og: ['seo.og-image'],
  site: ['site.sitemap', 'site.robots', 'site.404', 'site.llms', 'site.entity-pages'],
  links: ['links.resolve', 'links.fragments', 'links.orphans'],
  responsive: ['responsive.viewport-meta', 'responsive.no-hscroll', 'responsive.tap-targets',
    'responsive.font-size', 'responsive.nav-collapse'],
  flowbite: ['flowbite.js', 'flowbite.v4-tokens', 'flowbite.navbar', 'flowbite.footer'],
  verify: ['flowbite.verify-mjs'],
  alpine: ['alpine.present', 'alpine.theme-toggle'],
  a11y: ['a11y.axe-light', 'a11y.axe-dark'],
  runtime: ['runtime.console', 'runtime.transfer', 'runtime.lcp'],
  fn: Object.values(FUNCTIONS),
  nda: ['nda.denylist'],
};
// Groups that only read facts the crawl already holds: they run even past --budget.
const OFFLINE_GROUPS = new Set(['seo', 'flowbite', 'verify', 'nda']);

async function group(A, name, fn) {
  const ids = name === 'fn' ? A.o.requireFunctions.map((f) => FUNCTIONS[f]) : GROUP_IDS[name];
  if (!ids.length) return;
  if (!OFFLINE_GROUPS.has(name) && A.overBudget()) {
    A.budgetCut.push(`${name}: not run (time budget)`);
    for (const id of ids) {
      A.add(id, id.split('.')[0], id, 'SKIP', `the --budget of ${A.o.budget} s ran out before `
        + 'this check started');
    }
    return;
  }
  log(A, `checks: ${name}`);
  try {
    await fn();
  } catch (e) {
    const have = new Set(A.checks.map((c) => c.id));
    for (const id of ids) {
      if (!have.has(id)) {
        A.add(id, id.split('.')[0], id, 'ERROR', `audit error: ${clip(e.stack || e.message, 300)}`);
      }
    }
  }
}

let ACTIVE = null;

/** SIGTERM/SIGINT (a fleet runner's timeout): close Chromium so no browser outlives the run. */
function onSignal(sig) {
  process.stderr.write(`site-audit: ${sig}; closing the browser\n`);
  const close = ACTIVE && ACTIVE.browser ? ACTIVE.browser.close() : Promise.resolve();
  withTimeout(close, 5000, 'browser close').catch(() => {}).finally(() => process.exit(2));
}

async function main() {
  const o = parseArgs(process.argv.slice(2));
  const { pw, version: playwrightVersion } = loadPlaywright(o);
  const A = new Audit(o);
  A.axe = requireAxe(o);
  ACTIVE = A;
  process.once('SIGTERM', onSignal);
  process.once('SIGINT', onSignal);
  const started = new Date(A.started);
  const pre = await A.get(o.base);
  if (pre.status !== 200 || !isHtml(pre.contentType)) {
    process.stderr.write(`site-audit: ${o.base} answered HTTP ${pre.status} ${pre.contentType}`
      + `${pre.error ? ` (${pre.error})` : ''}; nothing to audit\n`);
    process.exit(2);
  }
  try {
    A.browser = await pw.chromium.launch({ headless: true, executablePath: o.chromium });
  } catch (e) {
    process.stderr.write(`site-audit: cannot launch Chromium: ${e.message}\n`);
    process.exit(2);
  }
  try {
    await crawl(A);
    if (!A.landing) throw new Error(`the landing ${o.base} was not crawled`);
    await group(A, 'seo', () => checkSeo(A));
    await group(A, 'og', () => checkOgImages(A));
    await group(A, 'site', () => checkSite(A));
    await group(A, 'links', () => checkLinks(A));
    await group(A, 'responsive', () => checkResponsive(A));
    await group(A, 'flowbite', () => checkFlowbite(A));
    await group(A, 'verify', () => checkVerifyMjs(A));
    await group(A, 'alpine', () => checkAlpine(A));
    await group(A, 'a11y', () => checkA11y(A));
    await group(A, 'runtime', () => checkRuntime(A));
    await group(A, 'fn', () => checkFunctions(A));
    await group(A, 'nda', () => checkNda(A));
  } finally {
    A.chromium = A.browser.version();
    await A.browser.close();
  }
  const summary = summarize(A);
  summary.incomplete = A.budgetCut.length > 0;
  summary.budgetCut = A.budgetCut;
  const exit = summary.FAIL + summary.ERROR > 0 || summary.incomplete ? 1 : 0;
  const meta = {
    tool: 'site-audit',
    version: VERSION,
    startedAt: started.toISOString(),
    finishedAt: new Date().toISOString(),
    seconds: Math.round((Date.now() - started.getTime()) / 100) / 10,
    base: A.base,
    siteUrl: A.siteUrl,
    chromium: A.chromium,
    playwright: playwrightVersion,
    node: process.version,
    axe: A.axe && A.axe.file ? { file: A.axe.file, version: A.axe.version } : null,
    options: { maxPages: o.maxPages, typeSample: o.typeSample, timeout: o.timeout,
      concurrency: o.concurrency, layoutSample: o.layoutSample, strictTap: o.strictTap,
      widths: WIDTHS, denylist: !!o.denylist, repo: o.repo || null, budget: o.budget || null,
      requireFunctions: o.requireFunctions, exclude: o.exclude, nodeModules: o.nodeModules },
    capped: A.capped,
    summary,
    exit,
  };
  const text = render(A, meta);
  process.stdout.write(text);
  const order = CATEGORIES.map(([c]) => c);
  const json = {
    ...meta,
    checks: [...A.checks].sort((a, b) => order.indexOf(a.category) - order.indexOf(b.category)),
    pages: A.pageList.map((p) => ({
      url: p.url,
      path: A.rel(p.key),
      type: p.type,
      bytes: p.bytes,
      title: p.static.titles[0] || null,
      h1: p.static.h1,
      description: p.static.descriptions[0] || null,
      canonical: p.static.canonical.map((c) => c.raw),
      og: { title: p.static.og.title[0] || null, image: (p.static.og.image[0] || {}).raw || null,
        url: (p.static.og.url[0] || {}).raw || null },
      twitterCard: p.static.twitterCard[0] || null,
      jsonldTypes: p.static.jsonld.filter((b) => b.ok)
        .flatMap((b) => ldNodes(b.data).map((n) => n['@type']).filter(Boolean)),
      lang: p.static.lang,
      consoleErrors: p.consoleErrors,
      flowbiteJs: p.rendered.flowbite.js,
      alpine: p.rendered.alpine,
      tokens: p.rendered.tokensDefined,
      navbar: p.rendered.navbar,
      footer: p.rendered.footer,
      links: A.edges.filter((e) => e.from === p.key).length,
    })),
    resources: [...A.resources.entries()].map(([k, r]) => ({ path: A.rel(k), status: r.status,
      contentType: r.contentType, bytes: r.bytes, error: r.error })),
    overCap: [...A.overCap].map((k) => A.rel(k)),
    crawlErrors: A.crawlErrors,
  };
  if (o.json) fs.writeFileSync(o.json, `${JSON.stringify(json, null, 2)}\n`);
  if (o.txt) fs.writeFileSync(o.txt, text);
  process.exit(exit);
}

if (CLI) {
  main().catch((e) => {
    process.stderr.write(`site-audit: ${e.stack || e.message}\n`);
    process.exit(2);
  });
} else {
  module.exports = { VERSION, FUNCTIONS, DEFAULT_NODE_MODULES, parseArgs, withSlash, keyOf, Audit,
    resolveAxe, requireAxe, loadPlaywright, smallText, isHashRoute, languageHome, languageHomes };
}
