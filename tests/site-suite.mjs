// What a reader of the site must be able to do, in Czech and in English, in a real browser.
// `site.e2e.mjs` runs it on the build under its production address, `verify-production.mjs`
// on production itself.

import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { patient } from './ask.mjs';
import { consoles } from './console-suite.mjs';
import { readers } from './reader-suite.mjs';
import { firstScan } from './first-scan.mjs';
import { shownCalls } from './shown-calls.mjs';

const AXE = createRequire(import.meta.url).resolve('axe-core/axe.min.js');
const SEARCHES = JSON.parse(readFileSync(new URL('searches.json', import.meta.url), 'utf8'));
const VECTORS = JSON.parse(readFileSync(new URL('lab-vectors.json', import.meta.url), 'utf8'));
const SECTIONS = ['top', 'services', 'use-cases', 'tools', 'yours', 'registry', 'surfaces', 'gate', 'routes', 'papers', 'faq', 'start'];
export const PHONE = { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
export const LANGS = [
  { lang: 'en', other: 'cs', prefix: '', otherPrefix: 'cs/', query: 'coverage', gate: 'closed commands' },
  { lang: 'cs', other: 'en', prefix: 'cs/', otherPrefix: '', query: 'vyjimky', gate: 'zavrene prikazy' },
];

/** What a browser does that lets no page store anything: even asking for the storage throws. */
export const NO_STORAGE = () => ['localStorage', 'sessionStorage'].forEach((name) => Object.defineProperty(window, name, {
  get() { throw new DOMException(`${name} is denied for this document`, 'SecurityError'); } }));

/** A page that remembers every error, and `visit`, which keeps coverage across loads. */
export async function open(browser, options, env) {
  const context = await browser.newContext(options);
  const errors = [];
  if (env.prepare) await env.prepare(context, errors);
  const page = await context.newPage();
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(e.message));
  const keep = async () => env.coverage?.push(...await page.coverage.stopJSCoverage());
  const start = () => env.coverage && page.coverage.startJSCoverage({ reportAnonymousScripts: false });
  /** A document's counts are lost when it goes, so they are kept before anything that loads another. */
  const leave = async () => { await keep(); await start(); };
  await start();
  return {
    context,
    page,
    keep,
    leave,
    async visit(path) {
      await leave();
      const before = errors.length;
      const answer = await patient(path, () => {
        errors.length = before; // the browser tells the fault of a try that is made again
        return page.goto(env.base + path, { waitUntil: 'load' });
      });
      assert.ok(answer === null || answer.ok(), `${path}: HTTP ${answer?.status()}`);
      await page.waitForFunction(() => window.Alpine?.version && window.FlowbiteInstances);
    },
    /** The editor's page of a local server: no Alpine there. */
    async visitOwn(url) {
      await leave();
      await page.goto(url, { waitUntil: 'load' });
    },
    async close(what, expected) {
      await keep();
      await context.close();
      assert.deepEqual(errors.filter((text) => !expected?.test(text)), [], `${what}: errors in the console`);
    },
  };
}

// Alpine draws after the event, so what an action changes is awaited, never read at once.
/** How long something may take to appear. Only a failing test waits so long. */
export const WAIT = 20_000;
const shown = (locator) => locator.waitFor({ timeout: WAIT });
const gone = (locator) => locator.waitFor({ state: 'hidden', timeout: WAIT });
/** Wait until `holds`: the address changes before the rows are drawn, all of them in one go. */
async function settled(page, holds) {
  for (let i = 0; i < 50 && !await holds(); i++) await page.waitForTimeout(100);
}
async function count(rows, wanted) {
  for (let i = 0; i < 50 && await rows.count() !== wanted; i++) await rows.page().waitForTimeout(100);
  assert.equal(await rows.count(), wanted);
}

export const overflow = (page) => page.evaluate(() =>
  document.documentElement.scrollWidth - document.documentElement.clientWidth);

/** An open menu covers what lies under it: axe does not see a ground that is missing. */
async function solid(menu, what) {
  const ground = await menu.evaluate((box) => getComputedStyle(box).backgroundColor);
  assert.match(ground, /^(rgb|oklch|lab|oklab)\([^/]*$/, `${what}: the page shows through, ${ground}`);
}

/** Every drawn sigil stands out from its box, 3:1 as WCAG asks of a graphic: axe reads no SVG. */
async function sigils(page, what) {
  const faint = await page.$$eval('.case-art', (all) => {
    const pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    const light = (colors) => {
      pen.clearRect(0, 0, 1, 1);
      for (const c of colors) { pen.fillStyle = c; pen.fillRect(0, 0, 1, 1); }
      const [r, g, b] = [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3).map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    return all.map((box) => {
      const under = [box.closest('.case'), box].map((e) => getComputedStyle(e).backgroundColor);
      const [a, b] = [light(under), light([...under, getComputedStyle(box.querySelector('svg')).fill])].sort((x, y) => y - x);
      return (a + 0.05) / (b + 0.05);
    }).filter((ratio) => ratio < 3);
  });
  assert.deepEqual(faint, [], `${what}: a sigil fades into its card`);
}

export async function accessible(page, what) {
  // A font that arrives can cut a block of code, and the page then makes that block reachable by the
  // keyboard. One that stays out of reach is named by axe below.
  const settled = () => document.fonts.status === 'loaded' && [...document.querySelectorAll('.code pre:not(.wrapped)')]
    .every((box) => box.scrollWidth <= box.clientWidth || box.tabIndex === 0);
  await page.waitForFunction(settled, null, { timeout: 5000 }).catch(() => {});
  await page.evaluate(readFileSync(AXE, 'utf8')); // not a script tag: a page's own policy may forbid one
  const found = await page.evaluate(async () => (await window.axe.run(document, {
    runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'],
  })).violations.map((v) => `${v.id}: ${v.nodes.slice(0, 3).map((n) => n.target).join(' | ')}`));
  assert.deepEqual(found, [], `${what}: axe`);
}

async function drawn(page) {
  const id = 'tools-graph';
  await page.locator(`#${id}`).scrollIntoViewIfNeeded();
  await page.waitForFunction((at) => document.getElementById(at)._cy?.nodes().length > 1, id);
  const cut = await page.evaluate((at) => {
    const cy = document.getElementById(at)._cy;
    return cy.nodes().filter((n) => {
      const b = n.renderedBoundingBox();
      return b.x1 < -1 || b.y1 < -1 || b.x2 > cy.width() + 1 || b.y2 > cy.height() + 1;
    }).map((n) => n.id());
  }, id);
  assert.deepEqual(cut, [], `#${id}: nodes outside the frame`);
}

/** The register on the landing: filter it, choose an entry, come back to it by its address. */
async function register(view, l) {
  const { page } = view;
  const rows = page.locator('#registry [data-pick]:visible');
  const entry = page.locator('#registry [data-entry]:visible');
  const all = await rows.count();
  await page.locator('#registry-kind').selectOption('script');
  const scripts = await page.locator('#registry li[data-kind-id=script]').count();
  assert.ok(scripts > 0 && scripts < all);
  await count(rows, scripts);
  const found = await page.locator('#registry').evaluate((el, { text, cases }) => {
    const list = window.Alpine.$data(el);
    const row = el.querySelector('li[data-text]').cloneNode();
    Object.assign(list, { kind: '' });
    row.dataset.text = text;
    return cases.map(({ query }) => { list.q = query; return { query, found: list.shows(row) }; });
  }, SEARCHES);
  assert.deepEqual(found, SEARCHES.cases);
  await page.locator('#registry-filter').fill('zzzz');
  await shown(page.locator('#registry p[role=status]'));
  await page.locator('#registry-kind').selectOption('');
  await page.locator('#registry-filter').fill('coverage.sh');
  await count(rows, 1);
  const id = await rows.getAttribute('data-pick');
  await rows.click();
  await shown(page.locator(`[data-entry="${id}"]`));
  assert.equal(await entry.count(), 1);
  assert.equal(await rows.getAttribute('aria-current'), 'true');
  assert.match(await entry.innerText(), new RegExp(`weapon invoke ${id}[^]*weapon_invoke[^]*Bearer [^]*/invoke`));
  // The chosen entry is a filled row in heavier type, and never a frame.
  const look = await rows.evaluate((row) => {
    const s = getComputedStyle(row);
    return { fill: s.backgroundColor, weight: Number(s.fontWeight), frame: s.borderWidth + s.boxShadow };
  });
  assert.ok(look.fill !== 'rgba(0, 0, 0, 0)' && look.weight >= 600, JSON.stringify(look));
  assert.equal(look.frame, '0pxnone');
  await view.visit(`${l.prefix}?cap=${id}`);
  await shown(page.locator(`[data-entry="${id}"]`));
}

/** Whether an address of the site names a page with that section. */
const sectionOf = (page, href) => page.evaluate(async (at) => {
  const [path, id] = at.split('#');
  const text = await (await fetch(path)).text();
  return !!id && !!new DOMParser().parseFromString(text, 'text/html').getElementById(id);
}, href);

/** The landing on a desktop: every component does what it says. */
async function landing(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: `${l.other}-XX`,
    permissions: ['clipboard-read', 'clipboard-write'], reducedMotion: 'reduce', colorScheme: 'light' }, env);
  const { page } = view;
  await view.visit(l.prefix);
  assert.equal(await page.getAttribute('html', 'lang'), l.lang);
  for (const id of SECTIONS) assert.equal(await page.locator(`section#${id}, div#${id}`).count(), 1, `#${id}`);

  // Who we are and what we take on come first: rule project.home-page-speaks-for-the-cell.
  const order = await page.locator('main section[id]').evaluateAll((all) => all.map((one) => one.id));
  assert.deepEqual(order.slice(0, 3), ['top', 'use-cases', 'services'], 'the home page starts with something else');

  // The reader's language is offered, never forced; a dismissal is remembered.
  const hint = page.locator('[data-language-hint]');
  await shown(hint);
  await hint.getByRole('button').click();
  await gone(hint);

  await drawn(page);
  await accessible(page, `${l.lang} landing, light`);
  await page.locator('[data-theme-toggle]').click();
  assert.ok(await page.evaluate(() => document.documentElement.classList.contains('dark')));
  await page.waitForTimeout(400);
  await accessible(page, `${l.lang} landing, dark`);
  if (env.shots) await page.screenshot({ path: join(env.shots, `landing-${l.lang}-desktop-dark.png`), fullPage: true });
  await page.locator('[data-theme-toggle]').click();
  await page.waitForTimeout(400);
  if (env.shots) await page.screenshot({ path: join(env.shots, `landing-${l.lang}-desktop.png`), fullPage: true });

  // The promise about a scan leads to what it does not cover, and to a section that is there.
  const beside = await page.locator('#surfaces a[href$="#beside"]').getAttribute('href');
  assert.ok(await sectionOf(page, beside), `the promise leads to no section: ${beside}`);
  // Every mark beside an entry of the lists is explained under them: a category or state in the list
  // of marks, a shade by its own panel.
  const marks = await page.evaluate(() => {
    const text = (selector) => [...document.querySelectorAll(`#use-cases ${selector}`)].map((one) => one.textContent.trim());
    return { used: [...new Set(text('a .mark'))], told: text('[data-means] dt'), shades: text('.panel > :first-child').map((one) => one.split(' ')[0]) };
  });
  assert.ok(marks.used.length > 4, JSON.stringify(marks));
  assert.deepEqual(marks.used.filter((one) => !marks.told.includes(one) && !marks.shades.includes(one)), [], 'marks nobody explains');
  assert.deepEqual(marks.told.filter((one) => !marks.used.includes(one)), [], 'marks explained and not used');

  // Tabs, copy, accordion.
  await page.locator('#tab-mcp').click();
  await shown(page.locator('#panel-mcp'));
  await gone(page.locator('#panel-cli'));
  // The note stays for two seconds, so it is awaited from before the click.
  const noted = page.waitForFunction(() => document.querySelector('#panel-mcp [data-said=copied]').checkVisibility());
  await page.locator('#panel-mcp [data-copy]').click();
  await noted;
  assert.match(await page.evaluate(() => navigator.clipboard.readText()), /weapon_call/);
  await page.locator('#panel-mcp [data-said=copied]').waitFor({ state: 'hidden' });
  await page.locator('#q-2 button').click();
  await shown(page.locator('#a-2'));

  // The gate answers as the server does.
  const answer = page.locator('[data-gate-answer]');
  const says = (code) => answer.locator('span:visible', { hasText: new RegExp(`^\\s*${code}`) }).waitFor({ timeout: WAIT });
  const steps = async (...wanted) => assert.deepEqual(await page.locator('#gate [data-step]')
    .evaluateAll((all) => all.map((one) => one.dataset.step)), wanted);
  await says('403');
  await steps('fails', 'waits', 'waits');
  await page.locator('#gate label').first().click();
  await says('403');
  await steps('holds', 'fails', 'waits');
  await page.locator('#gate-token').fill('secret');
  await says('403');
  await steps('holds', 'holds', 'fails');
  await gone(page.locator('[data-gate-record]'));
  await page.locator('#gate-sent').fill('secret');
  await says('200');
  await steps('holds', 'holds', 'holds');
  await shown(page.locator('[data-gate-record]'));
  // The same cases the server answers, tests/lab-vectors.json.
  const doors = await page.locator('#gate [x-data=gate]').evaluate((el, cases) => {
    const gate = window.Alpine.$data(el);
    return cases.map(({ in: { on, set, sent } }) => {
      Object.assign(gate, { on, token: set ? 't' : '', sent: sent ? 't' : '' });
      return gate.answer === 'ok';
    });
  }, VECTORS.doors);
  assert.deepEqual(doors, VECTORS.doors.map((one) => one.out.exec), 'the gate and the server differ');
  await register(view, l);

  // Mega menu, then search by keyboard, diacritics or not. From the bare address: with a query in
  // it, the hit on this page would load the document again and its coverage would be lost.
  await view.visit(l.prefix);
  await page.locator('#mega-button').click();
  await shown(page.locator('#mega-menu a').first());
  await solid(page.locator('#mega-menu'), 'mega menu');
  await page.keyboard.press('Escape');
  await page.keyboard.press('k');
  await page.keyboard.press('Control+k');
  const input = page.locator('#search-input');
  await input.fill('zzzz');
  await page.locator('#search-modal p[role=status]').waitFor();
  await input.press('ArrowDown');
  await input.press('Enter');
  await input.fill(l.query);
  await shown(page.locator('#search-results [role=option]').first());
  // A hit proves the index is loaded: from here on, coming back to the field loads nothing.
  await input.blur();
  await input.focus();
  await accessible(page, `${l.lang} search`);
  assert.equal(await page.evaluate(() => performance.getEntriesByType('resource')
    .filter((one) => one.name.includes('/data/search.')).length), 1, 'the search index is loaded once');
  // A section of this page: the document stays, and with it the coverage.
  await input.fill(l.gate);
  await input.press('ArrowDown');
  await input.press('ArrowUp');
  await input.press('Enter');
  await page.waitForURL(/#gate$/);
  await gone(page.locator('#search-modal'));

  // A graph flips, fills the screen and gives it back. The frame changes before the graph is drawn
  // again, so each step awaits the drawing: its direction, or the height only a small one is given.
  await drawn(page);
  const figure = page.locator('figure', { has: page.locator('#tools-graph') });
  for (const axis of ['y', 'x']) {
    await figure.locator('[data-flip]').click();
    await page.waitForFunction((to) => document.getElementById('tools-graph')._cy.edges()
      .every((e) => e.target().position(to) > e.source().position(to)), axis);
  }
  const width = () => page.evaluate(() => document.getElementById('tools-graph').clientWidth);
  const before = await width();
  await figure.locator('[data-maximize]').click();
  await page.waitForFunction((was) => {
    const box = document.getElementById('tools-graph');
    return box.clientWidth > was && !box.style.height;
  }, before);
  await page.keyboard.press('Escape');
  await page.waitForFunction((was) => {
    const box = document.getElementById('tools-graph');
    return box.clientWidth === was && box.style.height;
  }, before);
  await page.keyboard.press('Escape');
  await view.close(`${l.lang} landing`);
}

/** Where the graph of the landing stands. */
const at = (page) => page.evaluate(() => {
  const cy = document.getElementById('tools-graph')._cy;
  return { zoom: cy.zoom(), ...cy.pan(), scroll: scrollY };
});
/** Waits until the graph stands otherwise than `was`, and tells where. */
async function moved(page, was) {
  await page.waitForFunction((old) => {
    const cy = document.getElementById('tools-graph')._cy;
    return cy.zoom() !== old.zoom || cy.pan().x !== old.x || cy.pan().y !== old.y;
  }, was);
  return at(page);
}
/** Where a node is on the screen: one with a page of its own, or the free corner of the box, below the
    bar of the page, which can lie over a tall one. */
const spot = (page, name) => page.evaluate((what) => {
  const box = document.getElementById('tools-graph');
  const rect = box.getBoundingClientRect();
  if (what === 'corner') {
    const x = rect.left + 4;
    let y = rect.top + 4;
    while (!box.contains(document.elementFromPoint(x, y))) if ((y += 4) > rect.bottom) throw new Error('something lies over the whole graph');
    return { x, y };
  }
  const node = box._cy.nodes().filter((n) => n.data('href')).first();
  const { x, y } = node.renderedPosition();
  return { x: rect.left + x, y: rect.top + y };
}, name);
/** A picture, kept where the run asks for them. It is always taken: one of a figure taller than the window
    changes what the browser says of its pointer, and a run without pictures would not see that. */
const shot = (env, target, name) => target.screenshot(env.shots ? { path: join(env.shots, `${name}.png`) } : {});

/** Every graph is moved by buttons, by keys while it has the focus, and by the wheel with Ctrl; the
    page keeps its plain wheel, its keys and its Tab; and the drawing follows the size of its box. */
async function graphs(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce', colorScheme: 'light' }, env);
  const { page } = view;
  await view.visit(l.prefix);
  const box = page.locator('#tools-graph');
  const figure = page.locator('figure', { has: box });
  const button = (name) => figure.locator(`[data-act=${name}]`);
  assert.ok(await button('in').isDisabled(), 'a button works on a graph that is not there');
  await page.evaluate(() => window.Alpine.$data(document.getElementById('tools-graph')).resized()); // nothing drawn, nothing done
  await drawn(page);
  await page.waitForFunction(() => !document.querySelector('[data-act=in]').disabled);
  const home = await at(page);
  // The legend shows each kind as the drawing draws it.
  const kinds = await figure.evaluate((el) => {
    const edges = el.querySelector('#tools-graph')._cy.edges();
    return [...el.querySelectorAll('.edge')].map((line) => {
      const kind = [...line.classList].map((name) => name.replace(/^edge-?/, '')).find(Boolean) || '';
      const own = edges.filter((e) => (e.data('kind') || 'default') === (kind || 'default'));
      const look = getComputedStyle(line);
      return [kind, `${look.borderTopStyle} ${Math.floor(parseFloat(look.borderTopWidth))}`, ...new Set(own.map((e) => `${e.style('line-style')} ${Math.floor(parseFloat(e.style('width')))}`))];
    });
  });
  assert.ok(kinds.length > 4, JSON.stringify(kinds));
  assert.equal(new Set(kinds.map(([, legend]) => legend)).size, kinds.length, `two kinds of line differ by colour alone: ${JSON.stringify(kinds)}`);
  // The drawing, the menu and the text name the same projects.
  const named = await page.evaluate(() => {
    const items = [...document.querySelectorAll('#tools h3 .mark')].map((one) => one.textContent.trim());
    const nodes = document.getElementById('tools-graph')._cy.nodes().map((n) => n.data('label'));
    const menu = document.querySelector('#mega-menu a[href$="#tools"]').textContent;
    return { items, lost: items.filter((name) => !nodes.includes(name) || !menu.includes(name)) };
  });
  assert.ok(named.items.length > 5 && !named.lost.length, JSON.stringify(named));
  for (const [kind, legend, ...drawnAs] of kinds) assert.deepEqual(drawnAs, [legend], `the edge ${kind}`);

  for (const name of ['out', 'in', 'fit']) {
    const { width, height } = await button(name).boundingBox();
    assert.ok(width >= 44 && height >= 44, `${name}: a target of ${width} x ${height}`);
    assert.ok((await button(name).getAttribute('aria-label')).length > 5, `${name}: no name`);
  }
  await button('in').click();
  const near = await moved(page, home);
  assert.ok(near.zoom > home.zoom, 'the button does not zoom in');
  await button('out').click();
  const far = await moved(page, near);
  assert.ok(Math.abs(far.zoom - home.zoom) < 1e-6, 'zooming out does not undo zooming in');
  await button('in').click();
  await button('fit').click();
  assert.deepEqual(await at(page), { ...home, scroll: near.scroll }, 'fit does not bring the whole graph back');

  // The keys work while the graph has the focus, which is seen, and never hold Tab or the browser's own.
  await figure.locator('[data-maximize]').focus();
  await page.keyboard.press('+');
  assert.equal((await at(page)).zoom, home.zoom, 'a key moves a graph without the focus');
  await page.keyboard.press('Tab');
  const focused = await box.evaluate((el) => ({ has: document.activeElement === el, ring: getComputedStyle(el).outlineStyle }));
  assert.deepEqual(focused, { has: true, ring: 'solid' });
  await shot(env, figure, `graph-${l.lang}-focus`);
  let last = await at(page);
  for (const [key, right] of [
    ['+', (a, b) => b.zoom > a.zoom], ['-', (a, b) => b.zoom < a.zoom], ['=', (a, b) => b.zoom > a.zoom],
    ['ArrowRight', (a, b) => b.x < a.x && b.y === a.y], ['ArrowLeft', (a, b) => b.x > a.x && b.y === a.y],
    ['ArrowDown', (a, b) => b.y < a.y && b.x === a.x], ['ArrowUp', (a, b) => b.y > a.y && b.x === a.x],
    ['0', (a, b) => b.zoom === home.zoom && b.x === home.x && b.y === home.y],
  ]) {
    await page.keyboard.press(key);
    const now = await moved(page, last);
    assert.ok(right(last, now) && now.scroll === last.scroll, `${key}: ${JSON.stringify([last, now])}`);
    last = now;
  }
  const kept = await box.evaluate((el) => [{ key: '+', ctrlKey: true }, { key: '-', metaKey: true }, { key: 'ArrowLeft', altKey: true }, { key: 'a' }]
    .map((init) => el.dispatchEvent(new KeyboardEvent('keydown', { ...init, bubbles: true, cancelable: true }))));
  assert.deepEqual(kept, [true, true, true, true], 'the graph takes a key of the browser');
  await page.keyboard.press('Tab');
  assert.ok(await figure.locator('summary').evaluate((el) => document.activeElement === el), 'Tab is held in the graph');

  // A plain wheel is the page's and says how to zoom; with Ctrl it is the graph's.
  const corner = await spot(page, 'corner');
  await page.mouse.move(corner.x, corner.y);
  await page.mouse.wheel(0, 40);
  await shown(figure.locator('[data-hint]'));
  await shot(env, figure, `graph-${l.lang}-hint`);
  await page.waitForFunction((y) => scrollY > y, last.scroll);
  assert.equal((await at(page)).zoom, home.zoom, 'a plain wheel zooms');
  await gone(figure.locator('[data-hint]'));
  await box.scrollIntoViewIfNeeded();
  const over = await box.boundingBox();
  await page.mouse.move(over.x + 40, over.y + 40);
  last = await at(page);
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -40);
  let now = await moved(page, last);
  assert.ok(now.zoom > last.zoom && now.scroll === last.scroll && !await figure.locator('[data-hint]').isVisible(), 'Ctrl and the wheel do not zoom');
  await page.mouse.wheel(0, 40);
  now = await moved(page, now);
  await page.keyboard.up('Control');

  // A click gives the graph the focus, a click on a node lights its links, leaving it does not.
  await page.mouse.click(over.x + 4, over.y + 4);
  assert.ok(await box.evaluate((el) => document.activeElement === el), 'a click does not focus the graph');
  await page.keyboard.press('0');
  await moved(page, now);
  const dimmed = () => page.evaluate(() => document.getElementById('tools-graph')._cy.elements('.dim').length);
  const node = await spot(page, 'node');
  await page.mouse.move(node.x, node.y);
  assert.ok(await dimmed() > 0, 'a node under the pointer lights nothing');
  await page.mouse.move(over.x + 4, over.y + 4);
  assert.equal(await dimmed(), 0);
  // A node without a page only lights up; one with a page opens it, here a section of this one.
  await page.evaluate(() => {
    const first = document.getElementById('tools-graph')._cy.nodes().filter((n) => n.data('href')).first();
    window.sectioned = (to) => { first.data('href', to); }; // the node itself is far too large to answer with
    window.sectioned('');
  });
  await page.mouse.click(node.x, node.y);
  assert.ok(await dimmed() > 0 && page.url() === env.base + l.prefix, 'a node without a page opened one');
  await page.evaluate(() => window.sectioned('#tools'));
  await page.mouse.click(node.x, node.y);
  await page.waitForURL(/#tools$/);

  // Another width is another layout, made once; what the reader did in between is not fought over.
  await page.evaluate(() => {
    const { render } = window.weaponGraph;
    window.drawings = [];
    window.weaponGraph.render = (...all) => {
      if (all[2].id === 'tools-graph') window.drawings.push(all[2].clientWidth);
      return render(...all);
    };
  });
  const drawings = () => page.evaluate(() => window.drawings);
  await page.setViewportSize({ width: 900, height: 900 });
  await page.waitForFunction(() => window.drawings.length);
  await page.waitForTimeout(700);
  assert.deepEqual(await drawings(), [await box.evaluate((el) => el.clientWidth)], 'one new width is not one drawing');
  await drawn(page);
  await figure.locator('[data-maximize]').click();
  await page.waitForTimeout(700);
  assert.equal((await drawings()).length, 2, 'filling the screen is not one drawing');
  await drawn(page);

  // In the full screen another height only fits again, unless the reader has moved the graph.
  let whole = await at(page);
  await page.setViewportSize({ width: 900, height: 700 });
  whole = await moved(page, whole);
  await drawn(page);
  await button('in').click();
  const chosen = await moved(page, whole);
  await page.setViewportSize({ width: 900, height: 800 });
  await page.waitForTimeout(700);
  assert.deepEqual(await at(page), chosen, 'another height undid what the reader chose');
  assert.equal((await drawings()).length, 2, 'another height is another layout');
  await box.focus();
  await page.keyboard.press('0');
  await moved(page, chosen);
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.getElementById('tools-graph').style.height);
  assert.ok(await overflow(page) <= 0, 'the page scrolls sideways');

  // Without a layout the text stands in, the buttons rest and a print goes on; the next drawing is whole.
  const failed = await page.evaluate(async () => {
    const graph = window.Alpine.$data(document.getElementById('tools-graph'));
    const { ELK } = window;
    window.ELK = class { layout() { return Promise.reject(new Error('no layout')); } };
    await graph.picture();
    const text = document.getElementById('tools-graph').textContent;
    window.weaponGraph.act(document.getElementById('tools-graph'), 'in');
    window.ELK = ELK;
    const was = graph.drawn;
    await graph.draw();
    return { text, was, now: graph.drawn };
  });
  assert.ok(failed.text.includes(' → ') && !failed.was && failed.now, JSON.stringify(failed));

  // A click on a node opens its page.
  await drawn(page);
  const target = await spot(page, 'node');
  await view.leave();
  await page.mouse.click(target.x, target.y);
  await page.waitForURL((url) => url.pathname !== new URL(env.base + l.prefix).pathname);
  await view.close(`${l.lang} graphs`);
}

/** A graph whose library does not come says so, and that it stands below as text. It is drawn when the
    reader asks again, and a paper is printed without it. */
async function undrawn(browser, l, env) {
  for (const viewport of [{ width: 1280, height: 900 }, PHONE.viewport]) {
    const view = await open(browser, { viewport, locale: l.lang, reducedMotion: 'reduce', colorScheme: 'light' }, env);
    const { page } = view;
    let broken = true;
    await page.route('**/vendor/elk.bundled.js*', (route) => (broken ? route.abort() : route.fallback()));
    await view.visit(l.prefix);
    const figure = page.locator('figure', { has: page.locator('#tools-graph') });
    const words = JSON.parse(await page.locator('[data-graph-words]').textContent());
    await figure.scrollIntoViewIfNeeded();
    await shown(figure.locator('[data-missing]'));
    assert.equal(await figure.locator('[data-missing] [role=status]').textContent(), `${words.missing} ${words.instead}`);
    assert.ok(await page.locator('#tools-graph').isHidden(), 'the box still promises a drawing');
    assert.ok(await figure.locator('details li').count() > 1, 'there is no text below');
    assert.ok(await overflow(page) <= 0);
    if (env.shots) await figure.screenshot({ path: join(env.shots, `undrawn-site-${l.lang}-${viewport.width}.png`) });
    broken = false;
    await figure.locator('[data-again]').click();
    await drawn(page);
    await gone(figure.locator('[data-missing]'));
    broken = true;
    await view.visit(`${l.prefix}use-cases/`);
    await view.visit(await page.locator('main a.case').first().evaluate((a, base) => a.href.slice(base.length), env.base));
    await page.evaluate(() => { window.print = () => { window.printed = true; }; });
    await page.locator('[data-print]').click();
    await page.waitForFunction(() => window.printed, null, { timeout: WAIT });
    await view.close(`${l.lang} undrawn`, /Failed to load resource/);
  }
}

/** The editor and the console of a topic whose script does not come: the page says so where they would
    stand, the editor is a plain box meanwhile, and each comes when the reader asks again. */
async function unloaded(browser, l, env) {
  for (const viewport of [{ width: 1280, height: 900 }, PHONE.viewport]) {
    const view = await open(browser, { viewport, locale: l.lang, reducedMotion: 'reduce', colorScheme: 'light' }, env);
    const { page } = view;
    const lab = page.locator('#lab');
    const missing = lab.locator('[data-missing]').first();
    const again = lab.locator('[data-again]').first();
    let broken = true;
    const barred = (route) => (broken ? route.abort() : route.fallback());
    await page.route('**/vendor/codemirror.js*', barred);
    await page.route('**/vendor/console.js*', barred);
    const told = async (words) => {
      await shown(missing);
      assert.equal(await missing.locator('[role=status]').textContent(), words.missing);
      assert.ok(await overflow(page) <= 0);
      await accessible(page, `${l.lang} ${page.url()} without its script`);
      if (env.shots) await lab.screenshot({ path: join(env.shots, `unloaded-${new URL(page.url()).pathname.split('/').at(-2)}-${l.lang}-${viewport.width}.png`) });
    };
    const data = async () => JSON.parse(await page.locator('[data-page-data]').textContent());
    await view.visit(`${l.prefix}topics/rhai-editor/`);
    await lab.scrollIntoViewIfNeeded();
    const { words } = await data();
    await told(words);
    await page.getByLabel(words.editing, { exact: true }).fill('let here = 1;');
    broken = false;
    await again.click();
    await lab.locator('.cm-line', { hasText: 'let here = 1;' }).waitFor({ timeout: WAIT });
    await gone(missing);
    broken = true;
    await view.visit(`${l.prefix}topics/scan-console/`);
    await told(await data());
    assert.ok(await lab.locator('[data-cut]').isDisabled(), 'there is no connection to cut');
    broken = false;
    await again.focus();
    await page.keyboard.press('Enter');
    await lab.locator('[data-said=engagement][data-kind=valid]').waitFor({ timeout: WAIT });
    await gone(missing);
    assert.ok(await lab.locator('[data-local]').evaluate((el) => el === document.activeElement), 'the keyboard lost its place');
    assert.ok(await lab.locator('[data-cut]').isEnabled());
    await view.close(`${l.lang} unloaded`, /Failed to load resource/);
  }
}

/** The graph under a finger: one scrolls the page wherever it starts, two zoom, and in the full
    screen, where nothing scrolls, one moves the graph. A swipe that starts on a node opens nothing. */
async function fingers(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce', colorScheme: 'light' }, env);
  const { page } = view;
  await view.visit(l.prefix);
  await drawn(page);
  await page.waitForFunction(() => !document.querySelector('[data-act=in]').disabled);
  const box = page.locator('#tools-graph');
  const figure = page.locator('figure', { has: box });
  const cdp = await view.context.newCDPSession(page);
  const send = (type, points) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
  const drag = async (from, to) => {
    await send('touchStart', from);
    for (let i = 1; i <= 8; i += 1) {
      await send('touchMove', from.map(([x, y], n) => [x + ((to[n][0] - x) * i) / 8, y + ((to[n][1] - y) * i) / 8]));
      await page.waitForTimeout(16);
    }
    await send('touchEnd', []);
  };
  await box.evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const home = await at(page);
  const node = await spot(page, 'node');
  await drag([[node.x, node.y]], [[node.x, node.y - 150]]);
  await page.waitForFunction((was) => scrollY > was + 50, home.scroll);
  const after = await at(page);
  assert.deepEqual([after.zoom, after.x, after.y], [home.zoom, home.x, home.y], 'one finger moved the graph');
  assert.equal(page.url(), env.base + l.prefix, 'a swipe opened a page');
  // The page glides on; a touch then stops it, and is not the graph's.
  await page.evaluate(() => new Promise((done) => {
    let last = scrollY;
    let still = 0;
    const look = () => { still = scrollY === last ? still + 1 : 0; last = scrollY; if (still > 20) done(); else requestAnimationFrame(look); };
    look();
  }));

  // Chrome reports a finger only once it has gone some way; Safari reports the first small move, and
  // gives up the scroll when something holds it.
  const held = await page.evaluate(() => {
    const box = document.getElementById('tools-graph');
    const target = box.querySelector('canvas');
    const rect = target.getBoundingClientRect();
    const { x, y } = box._cy.nodes().first().renderedPosition();
    const send = (type, by) => {
      const touches = by === null ? [] : [new Touch({ identifier: 1, target, clientX: rect.left + x, clientY: rect.top + y + by })];
      const event = new TouchEvent(type, { touches, bubbles: true, cancelable: true });
      target.dispatchEvent(event);
      return event.defaultPrevented;
    };
    send('touchstart', 0);
    const small = send('touchmove', 3);
    send('touchcancel', null);
    return small;
  });
  assert.equal(held, false, 'the graph holds the page still under a finger');

  const pinch = async () => {
    const { x, y, width, height } = await box.boundingBox();
    const [cx, cy] = [x + width / 2, y + height / 2];
    await drag([[cx, cy - 20], [cx, cy + 20]], [[cx, cy - 110], [cx, cy + 110]]);
  };
  await box.evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const before = await at(page);
  await pinch();
  assert.ok((await moved(page, before)).zoom > before.zoom, 'two fingers do not zoom');
  await figure.locator('[data-act=fit]').tap();
  await page.waitForFunction((zoom) => document.getElementById('tools-graph')._cy.zoom() === zoom, home.zoom);
  assert.ok(await overflow(page) <= 0, 'the graph scrolls the page sideways');
  await shot(env, figure, `graph-${l.lang}-phone`);
  // Every flip turns the drawing on the screen, the first one too, whichever way it chose by itself.
  const flip = async () => {
    const was = await page.evaluate(() => document.getElementById('tools-graph')._dir);
    await figure.locator('[data-flip]').click();
    await page.waitForFunction((was) => {
      const box = document.getElementById('tools-graph');
      const axis = was === 'DOWN' ? 'x' : 'y';
      return box._dir !== was && box._cy.edges().every((e) => e.target().position(axis) > e.source().position(axis));
    }, was);
  };
  // A chain is always drawn top to bottom on a phone; what the page shows depends on its data.
  const draw = (chain) => page.evaluate(async (chain) => {
    const box = document.getElementById('tools-graph');
    const graph = window.Alpine.$data(box);
    window.wholeGraph ??= graph.data;
    const nodes = window.wholeGraph.nodes.slice(0, 5);
    const edges = nodes.slice(1).map((n, i) => ({ kind: 'default', source: nodes[i].id, target: n.id }));
    graph.data = chain ? { ...window.wholeGraph, nodes, edges } : window.wholeGraph;
    graph.dir = '';
    await graph.draw();
    return box._dir;
  }, chain);
  assert.equal(await draw(true), 'DOWN', 'a chain is not drawn top to bottom on a phone');
  await flip();
  await draw(false);
  await flip();
  await flip();

  await figure.locator('[data-maximize]').tap();
  await page.waitForFunction(() => document.getElementById('tools-graph')._full);
  await shot(env, page, `graph-${l.lang}-phone-full`);
  const full = await at(page);
  const middle = await box.boundingBox();
  await drag([[middle.x + 5, middle.y + 5]], [[middle.x + 65, middle.y + 85]]);
  const panned = await moved(page, full);
  assert.ok(panned.zoom === full.zoom && panned.x > full.x && panned.y > full.y, 'one finger does not move the graph in the full screen');
  await figure.locator('[data-maximize]').tap();
  await page.waitForFunction(() => !document.getElementById('tools-graph')._full);

  // The first tap lights the links of a node, a tap beside it puts them out, the second opens it.
  await box.evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const tap = async (name) => { const { x, y } = await spot(page, name); await page.touchscreen.tap(x, y); };
  const lit = (yes) => page.waitForFunction((want) => (document.getElementById('tools-graph')._cy.elements('.dim').length > 0) === want, yes);
  // A mouse that rests on the node has lit it already, and the first tap still opens nothing.
  const rest = await spot(page, 'node');
  await page.mouse.move(rest.x - 300, rest.y);
  await page.mouse.move(rest.x + 2, rest.y + 2, { steps: 5 });
  await lit(true);
  await tap('node');
  await page.waitForTimeout(300);
  assert.equal(page.url(), env.base + l.prefix, 'the first tap opened a page');
  await lit(true);
  await tap('corner');
  await lit(false);
  await tap('node');
  await lit(true);
  await view.leave();
  await tap('node');
  await page.waitForURL((url) => url.href !== env.base + l.prefix);
  await view.close(`${l.lang} fingers`);
}

/** The models of the labs answer as the Rust code does: the same cases, tests/lab-vectors.json. */
async function models(page) {
  const wrong = await page.evaluate((all) => {
    const labs = window.weaponLabs;
    const facts = (reply) => reply && {
      id: reply.id,
      code: reply.error?.code,
      version: reply.result?.protocolVersion,
      failed: reply.result?.isError,
      tools: reply.result?.tools?.map((t) => t.name),
    };
    const answer = {
      recipes: (x) => labs.recipes(x).map((r) => r.name.toLowerCase().replaceAll('_', '-')),
      permission: labs.permission,
      rpc: (x) => facts(labs.rpc(x)),
      scope: (x) => labs.scope({ rate_max: 1000, rate: 100, time_max: 600, time: 60, ...x }),
      correlate: labs.correlate,
      flow: (x) => labs.flow(x).map((e) => (e.verdict === 'job' ? e.text : e.verdict)),
      guard: labs.guard,
      reactions: (x) => labs.reactions(x).map((e) => e.verdict),
      audit: labs.audit,
      doors: labs.doors,
      lookup: labs.lookup,
      plugin: labs.plugin,
      library: labs.library,
      cases: labs.together,
      export: labs.received,
    };
    const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
    const out = [];
    for (const [name, ask] of Object.entries(answer)) {
      for (const c of all[name]) {
        const wanted = name === 'rpc' && c.out ? facts({
          id: c.out.id,
          error: { code: c.out.code },
          result: { protocolVersion: c.out.version, isError: c.out.failed, tools: c.out.tools?.map((t) => ({ name: t })) },
        }) : c.out;
        if (!same(ask(c.in), wanted)) out.push(`${name} ${JSON.stringify(c.in)}: ${JSON.stringify(ask(c.in))}`);
      }
    }
    for (const parent of all.detect) if (!labs.detect(parent)) out.push(`detect ${parent}`);
    if (labs.detect('zsh')) out.push('detect zsh');
    return out;
  }, VECTORS);
  assert.deepEqual(wrong, [], 'a lab answers unlike the Rust code');
}

/** Every tile leads to a topic, every topic is a whole paper, and every lab does what it says. */
async function topics(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(l.prefix);
  const bare = await page.$$eval('[data-tile]', (all) => all.filter((t) => !t.querySelector('a.stretched')).length);
  assert.equal(bare, 0, 'tiles without a link');
  const tiles = await page.$$eval('a.stretched', (all) => all.map((a) => a.pathname));
  assert.ok(tiles.length > 3, `only ${tiles.length} tiles`);
  const papers = await page.$$eval('[data-paper]', (all) => all.map((a) => a.pathname));
  // The whole box of a tile is the target, not only its title.
  const tile = page.locator('#yours [data-tile]').first();
  await tile.scrollIntoViewIfNeeded();
  const box = await tile.boundingBox();
  const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y).closest('a')?.pathname, [box.x + 12, box.y + box.height - 12]);
  assert.equal(hit, tiles[0]);

  await view.visit(`${l.prefix}topics/`);
  const list = await page.$$eval('main ul a', (all) => all.map((a) => a.href));
  for (const path of [...tiles, ...papers]) assert.ok(list.some((h) => h.endsWith(path)), `${path} is not in the list`);
  assert.equal(new Set(papers).size, list.length, 'the landing names every paper');
  await accessible(page, `${l.lang} topics`);
  for (const url of list) {
    await view.visit(url.slice(env.base.length));
    const facts = await page.evaluate(() => ({
      words: document.querySelector('article').innerText.split(/\s+/).length,
      sections: document.querySelectorAll('article .prose').length,
      article: JSON.parse(document.querySelector('script[type="application/ld+json"]').textContent)['@graph'].some((g) => g['@type'] === 'TechArticle'),
      marks: /\[@|\]\((topic|src):/.test(document.body.innerText),
    }));
    assert.ok(facts.words > 300 && facts.sections >= 4 && facts.article && !facts.marks, `${url}: ${JSON.stringify(facts)}`);
    await accessible(page, url);
  }
  if (env.shots) await page.screenshot({ path: join(env.shots, `topic-${l.lang}-desktop.png`), fullPage: true });
  await view.close(`${l.lang} topics`);
}

/** The use-case and application cards: a Flowbite-Pro advanced card in the one look — a derived
    sigil, a band-coloured rule (white / grey / the one red for dark) and a meta footer, in both
    languages, at desktop and phone. The three bands are all present among the use cases. */
async function cases(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  let shown = 0;
  for (const [group, least] of [['use-cases', 12], ['applications', 5]]) {
    await view.visit(`${l.prefix}${group}/`);
    const cards = await page.$$eval('main ul li a.case', (all) =>
      all.map((a) => ({
        band: a.dataset.band,
        sigil: !!a.querySelector('.case-art svg rect'),
        title: a.querySelector('.text-heading')?.textContent?.trim() || '',
        footer: !!a.querySelector('.border-default'),
        href: a.getAttribute('href'),
      })));
    assert.ok(cards.length >= least, `${group}: only ${cards.length} cards`);
    for (const c of cards) {
      assert.ok(['white', 'grey', 'dark'].includes(c.band), `${c.href}: band is ${c.band}`);
      assert.ok(c.sigil, `${c.href}: no derived sigil`);
      assert.ok(c.title.length > 0, `${c.href}: no title`);
      assert.ok(c.footer, `${c.href}: no meta footer`);
    }
    await accessible(page, `${l.lang} ${group}`);
    if (env.shots) await page.screenshot({ path: join(env.shots, `${group}-${l.lang}-desktop.png`), fullPage: true });
    shown += cards.length;
  }
  // Every band is represented among the use cases — white, grey and dark all appear.
  await view.visit(`${l.prefix}use-cases/`);
  const present = await page.$$eval('main ul li a.case', (all) =>
    [...new Set(all.map((a) => a.dataset.band))]);
  for (const b of ['white', 'grey', 'dark']) assert.ok(present.includes(b), `use cases miss band ${b}`);
  // The cards read on a phone too: the grid is one column and each card still fits.
  const phone = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce' }, env);
  await phone.visit(`${l.prefix}use-cases/`);
  const narrow = await phone.page.$$eval('main ul li a.case', (all) => all.every((a) => a.getBoundingClientRect().width <= 390));
  assert.ok(narrow, 'a card overflows the phone viewport');
  if (env.shots) await phone.page.screenshot({ path: join(env.shots, `use-cases-${l.lang}-phone.png`), fullPage: true });
  await phone.close(`${l.lang} cases phone`);
  await view.close(`${l.lang} cases`);
  return shown;
}

/** The page of the rules: every rule has gates and tests, and a test with a row on the site leads to it. */
async function rules(browser, l, env) {
  const view = await open(browser, { viewport: { width: 390, height: 844 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}rules/`);
  const all = await page.$$eval('[data-rule]', (items) => items.map((one) => [...one.querySelectorAll('ul')].map((ul) => ul.children.length)));
  assert.ok(all.length > 10 && all.flat().every((n) => n > 0), `rules: ${JSON.stringify(all)}`);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false, 'rules: the page scrolls sideways');
  const marks = await page.$$eval('[data-rule] :is(p, li)', (all) => [all.filter((one) => one.textContent.includes('`')).length, document.querySelectorAll('[data-rule] p code').length]);
  assert.ok(marks[0] === 0 && marks[1] > 0, `rules: ${marks} code marks shown as they are written, and drawn`);
  await accessible(page, `${l.lang} rules`);
  const row = page.locator('[data-rule] a[href*="/tests/"]').first();
  const name = new URL(await row.getAttribute('href'), env.base).hash.slice(1);
  await row.click();
  await page.waitForURL(/\/tests\//);
  assert.ok(await page.evaluate((id) => !!document.getElementById(id), name), `rules: no row ${name}`);
  await view.close(`${l.lang} rules`);
}

/** What holds each operation: every one of the API has a row, and no cell of it is empty. A test, a benchmark and a theorem lead to their rows. */
async function held(browser, l, env) {
  const view = await open(browser, { viewport: { width: 390, height: 844 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}tests/`);
  const rows = await page.$$eval('[data-operations] [data-operation]', (all) => all.map((row) => [row.dataset.operation, ...[...row.cells].map((c) => c.textContent.trim())]));
  // Asked by the page itself: a request of Playwright's own goes past the build to the live site.
  const api = await page.evaluate(async (url) => (await fetch(url)).json(), `${env.base}openapi.json`);
  const named = api['x-mcp-tools'].filter((tool) => rows.some(([name]) => tool === `weapon_${name}`));
  assert.ok(rows.length > 30 && named.length === rows.length, `held: ${rows.length} rows, ${named.length} of them in the API`);
  assert.deepEqual(rows.filter((row) => row.length !== 8 || row.some((cell) => !cell)), [], 'held: an empty cell');
  // Each service names the operations it cannot do without, each of them one of the rows above, and its case.
  const rests = await page.$$eval('[data-service]', (all) => all.map((el) => ({ id: el.dataset.service, ends: [...el.querySelectorAll('dd')].map((d) => d.textContent.trim()), needs: [...el.querySelectorAll('dd')[0].querySelectorAll('a > span:first-child')].map((a) => a.textContent) })));
  const listed = await page.evaluate(async (url) => (await fetch(url)).json(), `${env.base}data/services.json`);
  assert.deepEqual(rests.map((s) => s.id), listed.rows.map((s) => s.id));
  for (const s of rests) assert.ok(s.needs.length > 5 && s.needs.every((n) => rows.some(([name]) => name === n)) && s.ends.every(Boolean), `held: ${s.id}`);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false, 'held: the page scrolls sideways');
  await accessible(page, `${l.lang} held`);
  // A link to a part of the page opens there: the table below it keeps the rest of the address.
  await view.visit(`${l.prefix}api/`);
  await view.visit(`${l.prefix}tests/#services`);
  await settled(page, () => page.evaluate(() => Math.abs(document.getElementById('services').getBoundingClientRect().top) < innerHeight / 2));
  assert.deepEqual(await page.evaluate(() => [location.hash, Math.abs(document.getElementById('services').getBoundingClientRect().top) < innerHeight / 2]), ['#services', true]);
  for (const suite of ['weapon', 'benchmarks', 'proofs']) {
    const link = page.locator(`[data-operations] a[href*="/tests/${suite}/"]`).first();
    const to = new URL(await link.getAttribute('href'), env.base);
    await link.click();
    await page.waitForURL((url) => url.pathname === to.pathname);
    assert.ok(await page.evaluate((id) => !!document.getElementById(id), decodeURIComponent(to.hash.slice(1))), `held: no row ${to.hash}`);
    await page.goBack();
  }
  await view.close(`${l.lang} held`);
}

/** The API reference: every OpenAPI operation is a row with a stable anchor, the navbar links to
    the page, and the raw openapi.json is served at the site root. Both languages, desktop + phone. */
async function apiPage(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}api/`);
  const ops = await page.$$eval('main ul li[id]', (all) =>
    all.map((li) => ({
      anchor: li.id,
      method: li.querySelector('.method')?.textContent?.trim() || '',
      path: li.querySelector('[data-path]')?.textContent?.trim() || '',
    })));
  assert.ok(ops.length >= 1, 'api: no operation rows');
  for (const op of ops) {
    assert.ok(op.anchor.length > 0, 'api: an operation has no anchor');
    assert.ok(op.method.length > 0, `api: ${op.anchor} has no method`);
    assert.ok(op.path.startsWith('/'), `api: ${op.anchor} path is "${op.path}"`);
  }
  // The navbar links to the API page.
  const linked = await page.$$eval('header nav a', (as) =>
    as.some((a) => (a.getAttribute('href') || '').replace(/#.*/, '').endsWith('api/')));
  assert.ok(linked, 'the navbar does not link to the API');
  // The raw OpenAPI document is served at the site root and is a valid spec. Fetch it from the
  // page so the suite's route interception serves the built file (page.request would bypass it).
  const spec = await page.evaluate(async (u) => {
    const r = await fetch(u);
    return r.ok ? await r.json() : null;
  }, `${env.base}openapi.json`);
  assert.ok(spec && spec.paths && Object.keys(spec.paths).length > 0, 'openapi.json not served or has no paths');
  // Every row is in the language of the page. The English of a path is the document's, so that the
  // Czech beside it in site.toml is read again when that changes.
  const told = Object.fromEntries(await page.$$eval('main ul li[id]', (all) => all.map((li) => [li.dataset.op, li.querySelector('[data-about]').textContent.trim()])));
  const summary = (path) => Object.values(spec.paths[path])[0].summary.replaceAll('`', '');
  // The page says how to call: what needs the token, every input the document names, and an example.
  const rows = Object.fromEntries(await page.$$eval('[data-op]', (all) => all.map((li) => [li.dataset.op, {
    token: !!li.querySelector('[data-token]'), http: li.querySelector('[data-example=http] pre')?.textContent, mcp: li.querySelector('[data-example=mcp] pre')?.textContent,
    inputs: [...li.querySelectorAll('[data-input]')].map((one) => one.dataset.input), words: [...li.querySelectorAll('[data-input] + dd')].every((one) => one.firstChild.textContent.trim().length > 5) }])));
  const names = (schema, under = '') => Object.entries(schema?.properties ?? {}).flatMap(([key, one]) => (one.properties ? names(one, `${under}${key}.`) : [under + key]));
  for (const [path, how] of Object.entries(spec.paths)) {
    const [method, op] = Object.entries(how)[0];
    const row = rows[path];
    assert.equal(row.token, !!op.security, `${path}: the token`);
    const wanted = [...(op.parameters ?? []).map((one) => one.name), ...names(op.requestBody?.content['application/json'].schema)];
    assert.deepEqual([row.inputs, row.words], [wanted, true], `${path}: its inputs`);
    assert.equal(!!row.http, !op['x-page'] && !op['x-requests'], `${path}: an example`);
    if (method === 'post') assert.match(row.http, /authorization: Bearer/);
    assert.equal(!!row.mcp, spec['x-mcp-tools'].includes(`weapon_${path.slice(1).replaceAll('/', '_')}`), `${path}: its tool`);
  }
  for (const href of await page.$$eval('#call li a', (all) => all.map((a) => a.getAttribute('href')))) assert.ok(await sectionOf(page, href), href);
  await page.locator('[data-op="/scan"] summary').click();
  await shown(page.locator('[data-op="/scan"] [data-example=http] pre'));
  if (l.lang === 'en') assert.deepEqual(told, Object.fromEntries(Object.keys(told).map((path) => [path, summary(path)])));
  else assert.deepEqual(Object.keys(told).filter((path) => told[path] === summary(path)), [], 'an operation without Czech words');
  await accessible(page, `${l.lang} api`);
  if (env.shots) await page.screenshot({ path: join(env.shots, `api-${l.lang}-desktop.png`), fullPage: true });
  // The rows read on a phone too.
  const phone = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce' }, env);
  await phone.visit(`${l.prefix}api/`);
  const fits = await phone.page.$$eval('main ul li[id]', (all) =>
    all.every((li) => li.getBoundingClientRect().width <= 390));
  assert.ok(fits, 'an API row overflows the phone viewport');
  const widths = (at) => at.$$eval('main .method', (all) => [...new Set(all.map((m) => Math.round(m.getBoundingClientRect().width)))]);
  for (const at of [page, phone.page]) {
    const found = await widths(at);
    assert.ok(found.length === 1 && found[0] < 100, `api: method badges are ${found} px wide`);
  }
  await phone.page.locator('[data-op="/scan"] summary').click();
  assert.ok(await overflow(phone.page) <= 0, 'an open row scrolls the page sideways');
  if (env.shots) await phone.page.screenshot({ path: join(env.shots, `api-${l.lang}-phone.png`), fullPage: true });
  await phone.close(`${l.lang} api phone`);
  await view.close(`${l.lang} api`);
  return ops.length;
}

/** A click that lands while the graph is being laid out: the figure gives the screen back and is asked
    to fill it again. The first drawing takes two layouts and the second one, so without an order the
    first would end last and leave a small graph in the full frame. Nothing is delayed. */
async function overtaken(page) {
  const { layouts, full, height } = await page.evaluate(async () => {
    const button = document.querySelector('.figure [data-maximize]');
    const { ELK, weaponGraph } = window;
    const { render } = weaponGraph;
    let asked = 0;
    window.ELK = class extends ELK {
      layout(graph) {
        asked += 1;
        if (asked === 1) button.click();
        return super.layout(graph);
      }
    };
    await new Promise((done) => {
      let ended = 0;
      weaponGraph.render = async (...all) => {
        await render(...all);
        ended += 1;
        if (ended === 2) done();
      };
      button.click();
    });
    Object.assign(window, { ELK });
    Object.assign(weaponGraph, { render });
    return { layouts: asked, full: button.getAttribute('aria-pressed'),
      height: document.querySelector('.figure [x-ref="box"]').style.height };
  });
  assert.equal(layouts, 3, 'the two drawings no longer differ in length, so this proves nothing');
  assert.deepEqual({ full, height }, { full: 'true', height: '' }, 'an overtaken drawing replaced the newer one');
}

/** A drawing that fails takes only itself down: the next one is drawn. */
async function recovers(page) {
  const drawn = await page.evaluate(async () => {
    const graph = window.Alpine.$data(document.querySelector('.figure [x-ref="box"]'));
    const { weaponGraph } = window;
    const { render } = weaponGraph;
    weaponGraph.render = () => Promise.reject(new Error('a failed drawing'));
    const failed = await graph.draw().then(() => false, () => true);
    Object.assign(weaponGraph, { render });
    return { failed, next: await graph.draw().then(() => true, () => false) };
  });
  assert.deepEqual(drawn, { failed: true, next: true }, 'one failed drawing stops all later ones');
}

/** The registers of the review before marriage: all there without a script, filtered by who answers, drawn in
    their order, and what a silent one takes with it. */
async function registers(browser, l, env) {
  const path = `${l.prefix}services/premarital-review/`;
  const size = { viewport: { width: 390, height: 844 }, locale: l.lang, reducedMotion: 'reduce' };
  const view = await open(browser, size, env);
  const { page } = view;
  await view.visit(path);
  const entries = page.locator('#registers [data-register]');
  const visible = () => entries.evaluateAll((all) => all.filter((el) => el.offsetParent).map((el) => el.dataset.access));
  // The address changes before the entries are drawn, so each is awaited before it is judged.
  const showing = async (wanted) => {
    await settled(page, async () => isDeepStrictEqual([...new Set(await visible())], wanted));
    assert.deepEqual([...new Set(await visible())], wanted);
  };
  const whole = async () => {
    await settled(page, async () => (await visible()).length === all);
    assert.equal((await visible()).length, all);
  };
  const all = await entries.count();
  assert.ok(all >= 20 && (await visible()).length === all, `${path}: ${all} registers`);
  const lacking = await entries.evaluateAll((every) => every.filter((el) => el.querySelectorAll('dd').length < 3).map((el) => el.id));
  assert.deepEqual(lacking, [], 'a register does not say what it shows and what it leaves out');
  const quiet = () => page.waitForFunction(() => document.querySelector('[data-silence]').className.includes('success'));
  await quiet();
  await page.locator('#register-access').selectOption('shown');
  await page.waitForFunction(() => new URLSearchParams(location.search).get('access') === 'shown');
  await showing(['shown']);
  assert.equal((await visible()).length, 1);
  // Without an identity nothing that is asked by a name can be asked.
  const lost = async () => (await page.locator('[data-lost]').textContent()).split(', ');
  await page.locator('#register-silent').selectOption('population');
  await page.waitForFunction(() => document.querySelector('[data-silence]').className.includes('danger'));
  const named = (id) => page.locator(`#register-${id}`).getAttribute('data-name');
  await settled(page, async () => (await lost()).includes(await named('insolvency')));
  const many = await lost();
  for (const id of ['insolvency', 'companies', 'vat', 'courts']) assert.ok(many.includes(await named(id)), `${id}: ${many}`);
  assert.ok(!many.includes(await named('vehicles')) && !many.includes(await named('population')), String(many));
  await page.locator('#register-silent').selectOption('vehicles');
  await page.waitForFunction(() => { const el = document.querySelector('[data-lost]'); return el.textContent === el.dataset.none; });
  // The address holds both choices, and one that does not exist is none.
  await view.visit(`${path}?access=person&silent=companies`);
  await showing(['person']);
  await settled(page, async () => (await lost()).includes(await named('owners')));
  assert.ok((await lost()).includes(await named('owners')));
  // A link to a hidden entry shows it again.
  await page.locator('#register-owners a[href="#register-companies"]').click();
  await page.waitForFunction(() => !new URLSearchParams(location.search).has('access'));
  await whole();
  await page.locator('#register-silent').selectOption('');
  await page.waitForFunction(() => !new URLSearchParams(location.search).has('silent'));
  await view.visit(`${path}?access=nobody&silent=nothing`);
  await whole();
  await quiet();
  // The drawing holds every register.
  await page.locator('#registers .figure [x-ref="box"]').scrollIntoViewIfNeeded();
  await page.waitForFunction((n) => document.querySelector('#registers .figure [x-ref="box"]')._cy?.nodes().length === n, all);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'the registers are wider than a phone');
  await accessible(page, `${path}, its registers`);
  await view.close(`${l.lang} registers`);
  const plain = await browser.newContext({ ...size, javaScriptEnabled: false });
  await env.prepare?.(plain, []);
  const still = await plain.newPage();
  await still.goto(env.base + path);
  assert.equal(await still.locator('#registers [data-register]:visible').count(), all);
  assert.ok(await still.locator('#register-silent').isHidden());
  await plain.close();
}

/** Every use case and every service is a whole paper: numbered parts, floats and references that lead somewhere, its
    figures drawn; and one click prints it, in the light theme, with every figure as a picture. */
async function papers(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, colorScheme: 'dark', reducedMotion: 'reduce' }, env);
  const { page } = view;
  const list = [];
  for (const family of ['use-cases/', 'services/']) {
    await view.visit(`${l.prefix}${family}`);
    list.push(...await page.$$eval('main ul li a.case', (all) => all.map((a) => a.href)));
  }
  for (const url of list) {
    const service = url.includes('/services/');
    await view.visit(url.slice(env.base.length));
    const facts = await page.evaluate(() => {
      const paper = document.querySelector('.paper');
      const parts = [...paper.querySelectorAll('h2')].map((h) => /^(\d+)\. /.exec(h.textContent)?.[1]).filter(Boolean).map(Number);
      return {
        gap: parts.findIndex((n, i) => n !== i + 1),
        parts: parts.length,
        lost: [...paper.querySelectorAll('a[href^="#"]')].filter((a) => !document.getElementById(a.hash.slice(1))).map((a) => a.hash),
        marks: /\[@|\[(fig|tab|eq):|\]\((topic|src|test|op):/.test(paper.innerText),
        kinds: [...paper.querySelectorAll('[data-connections] [data-kind]')].filter((k) => k.querySelector('a, p')).length,
        refs: paper.querySelectorAll('#references li').length,
        tables: paper.querySelectorAll('.paper-table table').length,
        figures: paper.querySelectorAll('.figure').length,
        scholarly: JSON.parse(document.querySelector('script[type="application/ld+json"]').textContent)['@graph'].some((g) => g['@type'] === 'ScholarlyArticle'),
      };
    });
    assert.ok(facts.gap === -1 && facts.parts >= 8 && !facts.lost.length && !facts.marks && facts.refs >= 8
      && facts.tables >= 2 && facts.figures >= 1 && facts.scholarly && (!service || facts.kinds === 6), `${url}: ${JSON.stringify(facts)}`);
    await accessible(page, url);
  }
  // The figure fills the screen and gives it back on Escape.
  await page.locator('.figure [x-ref="box"]').first().scrollIntoViewIfNeeded();
  await page.waitForFunction(() => document.querySelector('.figure [x-ref="box"]').style.height);
  await page.locator('[data-maximize]').first().click();
  await page.waitForFunction(() => document.querySelector('.figure [data-maximize]').getAttribute('aria-pressed') === 'true');
  await page.waitForFunction(() => document.querySelector('.figure [x-ref="box"]').getBoundingClientRect().height > innerHeight / 2);
  await page.waitForFunction(() => !document.querySelector('.figure [x-ref="box"]').style.height);
  await overtaken(page);
  await recovers(page);
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.querySelector('.figure [data-maximize]').getAttribute('aria-pressed') === 'false');
  // Print the last one from the dark theme.
  await page.evaluate(() => {
    window.print = () => {
      window.printed = { dark: document.documentElement.classList.contains('dark'),
        figures: document.querySelectorAll('.figure').length,
        drawn: [...document.querySelectorAll('.figure .drawn')].filter((i) => i.naturalWidth > 100 && i.alt).length };
    };
  });
  for (let i = 0; i < 2; i += 1) {
    await page.click('[data-print]');
    await page.waitForFunction(() => window.printed);
    const printed = await page.evaluate(() => { const p = window.printed; window.printed = null; return p; });
    assert.ok(!printed.dark && printed.drawn === printed.figures, JSON.stringify(printed));
    await page.waitForFunction(() => document.documentElement.classList.contains('dark'));
  }
  await page.emulateMedia({ media: 'print' });
  // The offer of the other language, shown to a reader of that language, stays off the paper.
  await page.evaluate(() => { document.querySelector('[data-offer]').style.display = ''; });
  assert.ok(await page.locator('.figure .drawn').first().isVisible(), 'the print lacks its figure');
  assert.ok(!(await page.locator('[data-print]').isVisible()) && !(await page.locator('nav').first().isVisible()) && !(await page.locator('[data-offer]').isVisible()), 'the print shows controls');
  await page.emulateMedia({ media: 'screen' });
  if (env.shots) await page.screenshot({ path: join(env.shots, `paper-${l.lang}-desktop.png`), fullPage: true });
  await view.close(`${l.lang} papers`);
  return list.length;
}

/** What every kind of article shares: on a phone its contents stand before its first section and
    lead there, the pages related to it lead back, and both ways to print it give a light page. */
async function articles(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang, colorScheme: 'dark', reducedMotion: 'reduce' }, env);
  const { page } = view;
  for (const at of ['topics/exec-gate/', 'use-cases/scope-gated-recon/', 'applications/detection-engineering-lab/', 'services/external-attack-surface/']) {
    await view.visit(l.prefix + at);
    const ahead = page.locator('[data-ahead]');
    const top = async (what) => (await what.first().boundingBox()).y;
    assert.ok(await top(ahead) < await top(page.locator('article section')), `${at}: the contents come late`);
    assert.ok((await ahead.boundingBox()).height < 60, `${at}: the closed contents push the text away`);
    assert.ok(!(await page.locator('aside #toc').isVisible()), `${at}: the contents stand there twice`);
    await ahead.locator('summary').click();
    if (env.shots) await page.screenshot({ path: join(env.shots, `article-${at.split('/')[0]}-${l.lang}-phone.png`) });
    const last = ahead.locator('a').last();
    assert.ok((await last.boundingBox()).height >= 44, `${at}: a small target`);
    const hash = await last.getAttribute('href');
    await last.click();
    await shown(page.locator(`${hash}:target`));
    assert.ok(await page.locator('aside nav[aria-labelledby] a[href^="/"]').count() > 2, `${at}: no related page`);
    await accessible(page, at);
    // The browser's own menu gives a page no time to draw: light ink at once, and each figure that
    // has no picture as its text. After it the screen is as it was.
    const inked = await page.evaluate(() => {
      const dark = () => document.documentElement.classList.contains('dark');
      dispatchEvent(new Event('beforeprint'));
      const during = { dark: dark(), told: [...document.querySelectorAll('article .figure')].every((f) => f.querySelector('.drawn') || f.querySelector('details[data-printed][open]')) };
      dispatchEvent(new Event('afterprint'));
      return { ...during, after: dark() };
    });
    assert.deepEqual(inked, { dark: false, told: true, after: true }, at);
    await page.evaluate(() => { window.print = () => { window.printed = !document.documentElement.classList.contains('dark'); }; });
    await page.locator('[data-print]').click();
    await page.waitForFunction(() => window.printed === true);
  }
  await view.close(`${l.lang} articles`);
}

/** A paper prints although the library of its figures does not come: the reader's theme returns, and
    the next print asks for the library again. */
async function printing(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, colorScheme: 'dark', reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}use-cases/`);
  const url = await page.locator('main ul li a.case').first().evaluate((a) => a.href);
  const library = '**/vendor/elk.bundled.js*';
  await page.route(library, (route) => route.abort());
  await view.visit(url.slice(env.base.length));
  await page.evaluate(() => {
    window.print = () => { window.printed = { dark: document.documentElement.classList.contains('dark'), drawn: document.querySelectorAll('.figure .drawn').length }; };
  });
  const print = async () => {
    await page.click('[data-print]');
    await page.waitForFunction(() => window.printed, null, { timeout: WAIT });
    await page.waitForFunction(() => document.documentElement.classList.contains('dark'), null, { timeout: WAIT });
    return page.evaluate(() => { const p = window.printed; window.printed = null; return p; });
  };
  assert.deepEqual(await print(), { dark: false, drawn: 0 }, 'without the library');
  await page.unroute(library);
  assert.deepEqual(await print(), { dark: false, drawn: await page.locator('.figure').count() }, 'the library is not asked for again');
  await view.close(`${l.lang} printing`, /ERR_FAILED|did not load/);
}

/** What a reader of the other language is offered: a notice, not an error, so nothing in it is red,
    and every word of it is in the language it offers. */
async function offer(browser, l, env) {
  for (const width of [390, 1280]) {
    for (const colorScheme of ['light', 'dark']) {
      const what = `${l.lang} offer, ${width} px, ${colorScheme}`;
      const view = await open(browser, { viewport: { width, height: 844 }, locale: l.other, colorScheme, reducedMotion: 'reduce' }, env);
      const { page } = view;
      await view.visit(l.prefix);
      const hint = page.locator('[data-language-hint]');
      await shown(hint);
      const { colours, langs, small } = await hint.evaluate((box) => {
        const pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
        const grey = (colour) => {
          pen.clearRect(0, 0, 1, 1);
          pen.fillStyle = colour;
          pen.fillRect(0, 0, 1, 1);
          const rgb = [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3);
          return Math.max(...rgb) - Math.min(...rgb) < 16;
        };
        const parts = [box, ...box.querySelectorAll('*')];
        const looks = parts.flatMap((el) => { const s = getComputedStyle(el); return [s.color, s.backgroundColor, s.borderTopColor]; });
        return { colours: looks.filter((c) => !grey(c)), langs: [...new Set(parts.map((el) => el.closest('[lang]').lang))],
          small: [...box.querySelectorAll('a, button')].filter((el) => el.getBoundingClientRect().height < 44).length };
      });
      assert.deepEqual({ colours, langs, small }, { colours: [], langs: [l.other], small: 0 }, what);
      assert.equal(await hint.getByRole('button').innerText(), { en: 'Dismiss', cs: 'Zavřít' }[l.other], what);
      assert.ok(await overflow(page) <= 0, what);
      await accessible(page, what);
      if (env.shots) await page.screenshot({ path: join(env.shots, `offer-${l.lang}-${width}-${colorScheme}.png`) });
      await view.close(what);
    }
  }
}

/** The contact of a service: its link writes to the address it shows, with the page as subject. */
async function contact(page, subject) {
  const link = page.locator('#contact a[href^="mailto:"]');
  const to = new URL(await link.getAttribute('href'));
  assert.equal(to.pathname, (await link.innerText()).trim(), 'the link writes elsewhere than it shows');
  assert.equal(to.searchParams.get('subject'), subject, 'the subject is not the page');
  assert.ok((await link.boundingBox()).height >= 44, 'the contact is a small target');
  return to.pathname;
}

/** The dropdowns of the navbar: each opens by mouse and by keyboard, fits the screen, names every
    page of its family and leads there; a service's page is whole and leads back from its method. */
async function menus(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1024, height: 768 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(l.prefix);
  assert.ok(await overflow(page) <= 0, 'the navbar is wider than a small desktop');
  const ids = await page.$$eval('nav [data-menu]', (all) => all.map((m) => m.dataset.menu));
  assert.ok(ids.includes('services'), `menus: ${ids}`);
  for (const id of ids) {
    await view.visit(l.prefix);
    const button = page.locator(`#${id}-button`);
    const menu = page.locator(`#${id}-menu`);
    await gone(menu);
    await button.click();
    await shown(menu);
    const box = await menu.boundingBox();
    assert.ok(box.x >= 0 && box.x + box.width <= 1024 && box.y + box.height <= 768, `${id}: ${JSON.stringify(box)}`);
    await solid(menu, id);
    assert.equal(await button.getAttribute('aria-expanded'), 'true', `${id}: open, and does not say so`);
    await accessible(page, `${l.lang} menu ${id}`);
    if (env.shots) await page.screenshot({ path: join(env.shots, `menu-${id}-${l.lang}-desktop.png`) });
    await button.click();
    await gone(menu);
    assert.equal(await button.getAttribute('aria-expanded'), 'false', `${id}: closed, and does not say so`);
    await button.focus();
    await page.keyboard.press('Enter');
    await shown(menu);
    await page.keyboard.press('Tab');
    assert.ok(await page.evaluate((at) => document.getElementById(at).contains(document.activeElement), `${id}-menu`), `${id}: Tab leaves the menu`);
    await page.keyboard.press('Escape');
    await gone(menu);
    assert.equal(await page.evaluate(() => document.activeElement.id), `${id}-button`, `${id}: Escape loses the focus`);
    await page.keyboard.press('Escape');
    await page.keyboard.press('Enter');
    await shown(menu);
    await menu.locator('a').last().focus();
    await page.keyboard.press('Tab');
    await gone(menu);
    await button.click();
    await shown(menu);
    const items = await menu.locator('li a').evaluateAll((all) => all.map((a) => a.href));
    await view.leave();
    await menu.locator('a').last().click();
    await page.waitForURL(`${env.base}${l.prefix}${id}/`);
    await page.waitForFunction(() => window.Alpine?.version);
    const cards = await page.$$eval('main ul li a.case', (all) => all.map((a) => a.href));
    assert.deepEqual(items, cards, `${id}: the menu and the list differ`);
  }
  await view.visit(`${l.prefix}services/`);
  assert.equal(await page.locator('#terms dt').count(), 4);
  assert.equal(await page.locator('#steps li').count(), 6);
  // The questions are those of the services in the list above, each with what its paper leads to.
  const asked = await page.$$eval('[data-questions] dt a', (all) => all.map((a) => a.href.split('#')[0]));
  assert.deepEqual(asked, await page.$$eval('main ul li a.case', (all) => all.map((a) => a.href)));
  assert.equal(await page.locator('[data-questions] [data-kind]').count(), asked.length * 6, 'a service lacks a kind of connection');
  assert.equal(await page.locator('[data-questions] a[href$="#connections"]').count(), asked.length);
  const mailbox = await contact(page, await page.locator('h1').innerText());
  await accessible(page, `${l.lang} services`);
  for (const list of ['services', 'use-cases', 'applications']) {
    await view.visit(`${l.prefix}${list}/`);
    await sigils(page, `${l.lang} ${list}`);
    await page.locator('[data-theme-toggle]').click();
    await sigils(page, `${l.lang} ${list} in the other theme`);
    await page.locator('[data-theme-toggle]').click();
  }
  await view.visit(`${l.prefix}services/`);
  if (env.shots) await page.screenshot({ path: join(env.shots, `services-${l.lang}-desktop.png`), fullPage: true });
  for (const url of await page.$$eval('main ul li a.case', (all) => all.map((a) => a.href))) {
    await view.visit(url.slice(env.base.length));
    for (const part of ['context', 'supplies', 'deliverable', 'basis', 'does-not-fit']) {
      assert.ok((await page.locator(`#${part} .prose`).innerText()).length > 40, `${url}#${part}`);
    }
    assert.equal(await contact(page, await page.locator('h1').innerText()), mailbox, `${url}: another address`);
    assert.ok(!/\[@|\]\((topic|src):/.test(await page.locator('main').innerText()), `${url}: a raw mark`);
    await accessible(page, url);
    if (env.shots) await page.screenshot({ path: join(env.shots, `service-${url.split('/').at(-2)}-${l.lang}-desktop.png`), fullPage: true });
    // The method's page names the service back.
    await view.visit((await page.locator('aside nav[aria-labelledby=draws-on-out-applications] a').first().getAttribute('href')).slice(new URL(env.base).pathname.length));
    assert.ok((await page.$$eval('aside nav[aria-labelledby=draws-on-in-services] a', (all) => all.map((a) => a.href))).includes(url), `${url}: no way back`);
  }
  await view.close(`${l.lang} menus`);

  // On a phone the dropdown opens inside the collapsed menu and stays on the screen.
  const phone = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce' }, env);
  await phone.visit(l.prefix);
  await phone.page.locator('[data-collapse-toggle]').click();
  await phone.page.locator('#services-button').click();
  const menu = phone.page.locator('#services-menu');
  await shown(menu);
  const box = await menu.boundingBox();
  assert.ok(box.x >= 0 && box.x + box.width <= 390, JSON.stringify(box));
  assert.ok(await overflow(phone.page) <= 0, 'the open menu scrolls the page sideways');
  if (env.shots) await phone.page.screenshot({ path: join(env.shots, `menu-services-${l.lang}-phone.png`) });
  await menu.locator('li a').first().click();
  await phone.page.waitForURL(/\/services\/[a-z-]+\/$/);
  await phone.page.waitForFunction(() => window.Alpine?.version);
  await contact(phone.page, await phone.page.locator('h1').innerText());
  assert.ok(await overflow(phone.page) <= 0, 'the service scrolls sideways');
  if (env.shots) {
    await phone.page.locator('#contact').scrollIntoViewIfNeeded();
    await phone.page.screenshot({ path: join(env.shots, `contact-${l.lang}-phone.png`) });
  }
  await phone.close(`${l.lang} menus phone`);
}

/** Every lab does what it says. The list of topics says where each one is. */
async function labs(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}topics/`);
  const listed = await page.$$eval('[data-has-lab]', (all) => all.map((a) => [a.dataset.hasLab, a.href]));
  // A lab may stand on two pages; the later one is the page about the lab's own subject.
  const at = new Map(listed.map(([name, url]) => [name, url.slice(env.base.length)]));
  assert.deepEqual([...at.keys()].filter((name) => name !== 'gate').sort(), Object.keys(LABS).sort(), 'labs without a test');
  await view.visit(at.get('scope'));
  await models(page);
  for (const [name, use] of Object.entries(LABS)) {
    await view.visit(at.get(name));
    await use(page, view, at.get(name));
    if (env.shots) await page.locator('#lab').screenshot({ path: join(env.shots, `lab-${name}-${l.lang}.png`) });
  }
  await view.close(`${l.lang} labs`);
}

/** The console's page on a phone, by the keyboard alone. */
async function rehearsal(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}topics/scan-console/`);
  const { sent, at, wait, said, words } = recorded(page);
  const say = await words();
  await said('engagement', 'valid');
  /** Tab until the focus is there: what the keyboard does not reach, this does not find. */
  const reach = async (selector) => {
    for (let i = 0; i < 80; i++) {
      if (await page.evaluate((wanted) => document.activeElement.matches(wanted), selector)) return;
      await page.keyboard.press('Tab');
    }
    throw new Error(`the keyboard does not reach ${selector}`);
  };
  await page.locator('[data-cut]').focus();
  await reach('[data-new] [data-act=plan]');
  await page.keyboard.press('Enter');
  await wait('[data-new] [data-fact=transmits]', say.no);
  await reach('[data-act=start]');
  await page.keyboard.press('Enter');
  // It is drawn once the scan runs. Who goes on before that passes the place where it will be.
  await page.locator('[data-act=stop]').waitFor();
  await reach('[data-act=stop]');
  await page.keyboard.press('Enter');
  // The question stands on the harmless answer; the other one is a step back.
  assert.ok(await page.evaluate(() => document.activeElement.matches('[data-act=stop-no]')));
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Enter');
  await wait('[data-end]', say.ends.cancelled);
  assert.equal(await overflow(page), 0, 'the page scrolls sideways');
  const small = await page.$$eval('#lab :is(button, input:not([type=checkbox]), select, textarea)', (all) => all.filter((el) => el.offsetParent && el.getBoundingClientRect().height < 44).map((el) => el.outerHTML.slice(0, 90)));
  assert.deepEqual(small, [], 'too small for a finger');
  await accessible(page, `${l.lang} console lab, phone`);
  assert.deepEqual(sent, [], 'the lab sends nothing');
  if (env.shots) await page.locator('#lab').screenshot({ path: join(env.shots, `lab-recorded-${l.lang}-phone.png`) });
  await view.close(`${l.lang} rehearsal`);
}

const says = (page, selector, wanted) => page.waitForFunction(
  ([at, text]) => document.querySelector(at)?.innerText.replace(/[\s\u00a0]/g, '').includes(text),
  [selector, wanted.replace(/\s/g, '')], { timeout: WAIT });
const green = (page, at) => page.waitForFunction((s) => document.querySelector(s).className.includes('success'), at, { timeout: WAIT });
const red = (page, at) => page.waitForFunction((s) => document.querySelector(s).className.includes('danger'), at, { timeout: WAIT });

const shows = (page, kind) => page.waitForSelector(`[data-state=${kind}]`, { timeout: WAIT });
const printed = (page, kind, text) => page.locator(`[data-line=${kind}]`, { hasText: text }).first().waitFor({ timeout: WAIT });
async function write(page, script) {
  await page.evaluate((insert) => {
    const { editor } = document.querySelector('[data-rhai-editor]');
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert }, selection: { anchor: insert.length } });
    editor.focus();
  }, script);
}

/** Every kind of token, a nested comment and code inside a text included. */
async function tokens(page) {
  await write(page, '/* a /* b */ c */ let x = 0x1f; // end\nif true { f(`n ${#{a: {1}}} m`, "s\\"", \'c\') }\n`two\nlines`\n/* open\nstill */ y');
  const seen = await page.$$eval('.cm-line span[class^=tok]', (all) => all.map((s) => [s.className, s.textContent]));
  for (const wanted of [['tok-comment', '/* a /* b */ c */'], ['tok-keyword', 'let'], ['tok-variableName', 'x'],
    ['tok-number', '0x1f'], ['tok-comment', '// end'], ['tok-atom', 'true'], ['tok-macroName', 'f'], ['tok-string', '`n ${'],
    ['tok-number', '1'], ['tok-string', ' m`'], ['tok-string', '"s\\""'], ['tok-string', "'c'"], ['tok-string', 'lines`'],
    ['tok-comment', 'still */'], ['tok-variableName', 'y']]) {
    assert.ok(seen.some(([c, t]) => c === wanted[0] && t === wanted[1]), `no ${wanted} in ${JSON.stringify(seen)}`);
  }
}

/** Text that is saved nowhere is replaced only when the reader says so, and an example has no name. */
async function replacing(page, own) {
  const pick = page.locator('[data-pick]');
  const name = page.locator('[data-name]');
  const question = page.locator('[data-question]');
  const script = () => page.evaluate(() => document.querySelector('[data-rhai-editor]').editor.state.doc.toString());
  const holds = (text) => page.waitForFunction((wanted) => document.querySelector('[data-rhai-editor]').editor.state.doc.toString().includes(wanted), text, { timeout: WAIT });
  // The text was saved as `own`: an example replaces it at once and takes that name away from Save.
  await name.fill(own);
  await pick.selectOption('example:count.rhai');
  await holds('count');
  assert.ok(await question.isHidden());
  assert.equal(await name.inputValue(), 'scratch.rhai');
  await name.fill('mine.rhai');
  await pick.selectOption('example:careful.rhai');
  assert.equal(await name.inputValue(), 'mine.rhai', 'a name of the reader stays');

  // Unsaved text, with the keyboard alone: the safe answer has the focus, Escape gives it too.
  await write(page, 'only here');
  await pick.selectOption(`file:${own}`);
  await question.waitFor({ timeout: WAIT });
  assert.ok((await question.textContent()).includes(own));
  assert.equal(await page.evaluate(() => document.activeElement.dataset.act), 'keep');
  await accessible(page, 'the question before replacing');
  await page.keyboard.press('Enter');
  assert.ok(await question.isHidden());
  assert.equal(await page.evaluate(() => document.activeElement.className.includes('cm-content')), true);
  await pick.selectOption('example:count.rhai');
  await question.waitFor();
  await page.keyboard.press('x');
  await page.keyboard.press('Escape');
  assert.ok(await question.isHidden());
  assert.equal(await page.evaluate(() => document.activeElement.dataset.pick), '');
  assert.equal(await script(), 'only here');
  assert.equal(await name.inputValue(), 'mine.rhai');
  await pick.selectOption(`file:${own}`);
  await question.waitFor();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Enter');
  await holds('6 * 7');
  assert.equal(await script(), '6 * 7');
  assert.equal(await name.inputValue(), own);

  // With the mouse; and a file that cannot be opened leaves the text alone.
  await write(page, 'only here');
  await pick.selectOption('example:count.rhai');
  await question.locator('[data-act=replace]').click();
  await holds('count');
  const errors = await page.locator('[data-line=error]').count();
  await pick.evaluate((el) => {
    el.append(new Option('gone', 'file:gone.rhai'));
    el.value = 'file:gone.rhai';
    el.dispatchEvent(new Event('change'));
  });
  await page.waitForFunction((n) => document.querySelectorAll('[data-line=error]').length === n + 1, errors, { timeout: WAIT });
  await holds('count');
}

/** The editor and a real `weapon serve` on this machine: its own page, then the site's. */
async function live(browser, l, env) {
  if (!env.live) return;
  const view = await open(browser, { viewport: { width: 1280, height: 1000 }, locale: l.lang, colorScheme: l.lang === 'cs' ? 'dark' : 'light' }, env);
  const { page } = view;
  const act = (name) => page.locator(`[data-act=${name}]`);
  // Without the server's token nothing runs and nothing is saved, and the reader is told why.
  await view.visitOwn(`${env.live}editor?lang=${l.lang}`);
  await shows(page, 'on');
  for (const name of ['run', 'save']) {
    await act(name).click();
    await printed(page, 'error', 'local token');
    await shows(page, 'on');
  }
  // The address `weapon serve` prints carries it; the tab keeps it and the address does not.
  await view.visitOwn('about:blank');
  await view.visitOwn(`${env.live}editor?lang=${l.lang}#local=${env.local}`);
  await shows(page, 'on');
  assert.equal(new URL(page.url()).hash, '');
  await view.visitOwn(page.url());
  await shows(page, 'on');
  assert.equal(await page.locator('[data-local]').inputValue(), env.local);
  assert.equal(await page.getAttribute('html', 'lang'), l.lang);
  await tokens(page);
  await accessible(page, `${l.lang} /editor`);

  // A fault is marked where it is while the reader types, and goes when it is mended.
  await write(page, 'let a = 1;\nlet = 2;');
  await page.waitForSelector('.cm-lintRange-error', { timeout: WAIT });
  // So is one written while there was no connection, once there is.
  await write(page, 'let a = 1;');
  await page.waitForSelector('.cm-lintRange-error', { state: 'detached', timeout: WAIT });
  await act('connect').click();
  await shows(page, 'off');
  await write(page, 'let = 2;');
  await page.waitForTimeout(600); // past the delay of a check: nobody is there to answer it
  assert.equal(await page.locator('.cm-lintRange-error').count(), 0);
  await act('connect').click();
  await page.waitForSelector('.cm-lintRange-error', { timeout: WAIT });
  await write(page, 'let a = 1;\na + 41');
  await page.waitForSelector('.cm-lintRange-error', { state: 'detached', timeout: WAIT });
  await page.keyboard.press('ControlOrMeta+Enter');
  await printed(page, 'result', '= 42');

  // Completion knows the functions, and inside invoke("…") the capabilities of this workspace.
  await write(page, '');
  await page.keyboard.type('inv');
  await page.locator('.cm-tooltip-autocomplete li', { hasText: 'invoke' }).first().waitFor();
  await write(page, '');
  await page.keyboard.type('print(invoke("say');
  await page.locator('.cm-tooltip-autocomplete li', { hasText: 'local-say-sh' }).first().waitFor();
  await page.waitForTimeout(150); // CodeMirror ignores a key right after the list opens
  await page.keyboard.press('Enter');
  await act('run').click();
  await printed(page, 'call', 'local-say-sh');
  await printed(page, 'done', 'exit 0');
  await printed(page, 'print', 'said');
  if (env.shots) await page.screenshot({ path: join(env.shots, `editor-${l.lang}-desktop.png`) });

  // A fault of the run moves the cursor to its line; a flood keeps the last lines.
  await write(page, 'log("n");\n\nnope()');
  await act('run').click();
  await printed(page, 'log', 'n');
  await printed(page, 'error', 'nope');
  assert.equal(await page.evaluate(() => {
    const { state } = document.querySelector('[data-rhai-editor]').editor;
    return state.doc.lineAt(state.selection.main.head).number;
  }), 3);
  await write(page, 'for i in 0..700 { print(i) }\nloop {}');
  await act('run').click();
  await shows(page, 'running');
  await printed(page, 'print', '699');
  assert.equal(await page.locator('[data-line]').count(), 500);
  await page.keyboard.press('ControlOrMeta+s');
  await printed(page, 'log', 'scratch.rhai');
  await act('stop').click();
  await printed(page, 'error', 'terminated');
  await shows(page, 'on');

  // Saved scripts are listed and opened; a name that leaves the folder is refused.
  await write(page, '6 * 7');
  await page.locator('[data-name]').fill(`answer-${l.lang}.rhai`);
  await act('save').click();
  await printed(page, 'log', `answer-${l.lang}.rhai`);
  await page.locator('[data-name]').fill('../x.rhai');
  await act('save').click();
  await printed(page, 'error', '.rhai');
  // The connection ends before the answer: the reader is told, nothing waits for ever.
  await page.evaluate(() => ['save', 'connect'].forEach((name) => document.querySelector(`[data-act=${name}]`).click()));
  await shows(page, 'off');
  await printed(page, 'error', await page.evaluate(() => JSON.parse(document.querySelector('[data-page-data]').textContent).words.connection.closed));
  await act('connect').click();
  await shows(page, 'on');
  await replacing(page, `answer-${l.lang}.rhai`);
  await act('connect').click();
  await shows(page, 'off');
  // The list is still there; a script of a server that is gone is not.
  const kept = await page.locator('[data-line=error]').count();
  await page.locator('[data-pick]').selectOption(`file:answer-${l.lang}.rhai`);
  await page.waitForFunction((n) => document.querySelectorAll('[data-line=error]').length === n + 1, kept, { timeout: WAIT });
  await page.setViewportSize(PHONE.viewport);
  assert.ok(await overflow(page) <= 0, 'the editor page scrolls sideways');
  if (env.shots) await page.screenshot({ path: join(env.shots, `editor-${l.lang}-phone.png`), fullPage: true });

  // The site's page, once the reader has allowed it on the server and in the browser. A Chrome
  // without that question does not know the permission.
  await view.context.grantPermissions(['local-network-access']).catch((e) => assert.match(e.message, /Unknown permission/));
  await view.visit(`${l.prefix}topics/rhai-editor/`);
  await page.locator('#lab').scrollIntoViewIfNeeded();
  await page.locator('[data-address]').fill(`${env.live.replace('http', 'ws')}live`);
  await page.locator('[data-local]').fill(env.local);
  await act('connect').click();
  await shows(page, 'on');
  await act('run').click();
  await printed(page, 'result', '=');
  await view.close(`${l.lang} editor live`);
}

/** The console over the recorded scan (site/scan-recording.json), and what the page asked of anyone. */
function recorded(page) {
  const sent = [];
  page.on('request', (r) => { if (r.method() !== 'GET' || /\/live$/.test(r.url())) sent.push(`${r.method()} ${r.url()}`); });
  page.on('websocket', (socket) => sent.push(socket.url()));
  const at = (selector) => page.locator(`[data-console] ${selector}`);
  const wait = (selector, text) => at(selector).filter({ hasText: text }).first().waitFor({ timeout: WAIT });
  const said = (name, kind) => at(`[data-said=${name}][data-kind=${kind}]`).waitFor({ timeout: WAIT });
  const words = () => page.evaluate(() => JSON.parse(document.querySelector('[data-page-data]').textContent).words);
  return { sent, at, wait, said, words };
}

/** What a reader does in each lab. */
const LABS = {
  async recorded(page) {
    const { sent, at, wait, said, words } = recorded(page);
    const act = (name) => at(`[data-act=${name}]`).first().click();
    const say = await words();
    await said('engagement', 'valid');
    await wait('[data-engagement] [data-fact=targets]', '192.0.2.0/24');
    assert.equal(await at('[data-jobs] li').count(), 1, 'one job is over already');
    assert.ok(await at('[data-local]').evaluate((el) => el.readOnly), 'nobody shall type a real token here');

    // Outside the engagement: the server's own words, and nothing to start.
    const target = at('[data-new] [data-field=targets]');
    await target.fill('198.51.100.0/28');
    await act('plan');
    await wait('[data-new] [data-said=answer][data-kind=error]', 'outside the granted scope');
    assert.equal(await at('[data-act=start]').count(), 0);
    // What nobody recorded is not made up.
    await target.fill('192.0.2.7');
    await act('plan');
    await wait('[data-new] [data-said=answer][data-kind=error]', '192.0.2.0/28');
    // The page says this itself, and does not call it the server's words.
    const own = await at('[data-new] [data-said=answer]').innerText();
    assert.ok(own.startsWith(`${say.failed}: `) && !own.includes(say.refused), own);
    await target.fill('192.0.2.0/28');

    // Planned, started, followed. The connection goes, and the page is there again by itself.
    await act('plan');
    await wait('[data-new] [data-fact=ranges]', '192.0.2.0/28');
    await act('start');
    await said('follow', 'following');
    await page.locator('[data-cut]').click();
    await said('link', 'error');
    await said('follow', 'waiting');
    await said('link', 'on');
    await wait('[data-progress] [data-fact=percent]', '100');
    await wait('[data-progress] [data-fact=made]', '32'); // it is offline: none of them is sent
    // Left, and taken up again from the list; a second dial changes nothing.
    await act('unfollow');
    await said('follow', 'left');
    await act('follow');
    await said('follow', 'following');
    await act('connect');
    await said('link', 'off');
    await act('connect');
    await said('link', 'on');
    await wait('[data-end]', say.end_offline);
    await wait('[data-end]', say.ends.succeeded);
    assert.equal(await at('[data-table=records] tbody tr[data-at]').count(), 0, 'an offline scan finds nothing');

    // The same again, stopped after a question.
    await act('plan');
    await act('start');
    await wait('[data-watch] [data-act=stop]', say.stop);
    await act('stop');
    await act('stop-yes');
    await wait('[data-end]', say.ends.cancelled);
    await wait('[data-end]', say.end_partial);

    await at('[data-tab=compare]').click();
    const jobs = await at('[data-after] option').evaluateAll((all) => all.map((one) => one.value).filter(Boolean));
    assert.equal(jobs.length, 2);
    await at('[data-before]').selectOption(jobs[1]);
    await at('[data-after]').selectOption(jobs[0]);
    await act('compare');
    await wait('[data-caveats]', say.caveat.unfinished.replace('{job}', say.after));
    // The rest of the page still loads what it needs.
    assert.equal(await page.evaluate(() => fetch(location.href).then((answer) => answer.status)), 200);
    await accessible(page, 'the console lab');
    assert.deepEqual(sent, [], 'the lab sends nothing');
    await at('[data-tab=scan]').click();
  },
  async editor(page, view, path) {
    await page.locator('#lab').scrollIntoViewIfNeeded();
    await shows(page, 'off');
    await tokens(page);
    assert.ok(await page.locator('[data-act=run]').isDisabled(), 'run without a server');
    await page.keyboard.press('ControlOrMeta+Enter');
    await page.keyboard.press('ControlOrMeta+s');
    await page.locator('[data-pick]').selectOption('example:careful.rhai');
    await page.locator('[data-question] [data-act=replace]').click();
    await page.locator('.cm-line', { hasText: 'attempt' }).first().waitFor();
    await page.evaluate(() => document.querySelector('[data-rhai-editor]').editor.focus());
    // A new line after an opening brace is one step deeper; before a closing one it is not.
    await write(page, 'if x {');
    await page.keyboard.press('Enter');
    await page.keyboard.type('y');
    assert.equal(await page.evaluate(() => document.querySelector('[data-rhai-editor]').editor.state.doc.line(2).text), '    y');
    await write(page, 'invoke("');
    await page.keyboard.press('Control+Space');
    await write(page, '1 + ');
    await page.keyboard.press('Control+Space');
    await page.locator('[data-act=full]').click();
    await page.waitForSelector('.editor-full');
    await page.locator('[data-act=full]').press('Escape');
    await page.waitForSelector('.editor-full', { state: 'detached' });
    await page.locator('[data-address]').fill('ws://[');
    await page.locator('[data-act=connect]').click();
    await shows(page, 'off');
    // A server that never says hello is told once. Only one that has said it is dialled again.
    await page.routeWebSocket('ws://nobody.invalid/live', (socket) => socket.close());
    await view.visit(path);
    await page.locator('#lab').scrollIntoViewIfNeeded();
    await shows(page, 'off');
    await page.locator('[data-address]').fill('ws://nobody.invalid/live');
    await page.locator('[data-act=connect]').click();
    const closed = await page.evaluate(() => JSON.parse(document.querySelector('[data-page-data]').textContent).words.connection.closed);
    await page.locator('[data-said=link][data-kind=error]').filter({ hasText: closed }).waitFor({ timeout: WAIT });
    await shows(page, 'off');
  },
  async recipes(page) {
    await says(page, '[data-count]', '4');
    await page.locator('#lab-text').fill('one:\ntwo x:\nthree y="1":\nfour := "1"\n');
    await says(page, '[data-count]', '3');
    await page.locator('#lab-text').fill('');
    await says(page, '[data-count]', '0');
  },
  async calls(page) {
    await page.locator('#lab-id').selectOption('local-root-just-build');
    await page.locator('#lab-args').fill('--release  -v');
    await says(page, '[data-call=cli]', 'invokelocal-root-just-build----release-v');
    await says(page, '[data-call=mcp]', '"weapon_invoke"');
    await says(page, '[data-call=http]', '"args":["--release","-v"]');
  },
  async permission(page, view, path) {
    await red(page, '[data-answer]');
    await page.locator('#lab-read_only').selectOption('true');
    await green(page, '[data-answer]');
    await page.locator('#lab-read_only').selectOption('');
    await page.locator('#lab [type=checkbox]').check();
    await red(page, '[data-answer]');
    await page.locator('#lab-open_world').selectOption('false');
    await green(page, '[data-answer]');
    await page.locator('#lab-open_world').selectOption('');
    // The setting is in the address, and a reload keeps it.
    await page.waitForFunction(() => location.search === '?allowed=true');
    await view.visit(`${path}?allowed=true&open_world=false`);
    await green(page, '[data-answer]');
  },
  async rpc(page) {
    for (const [name, wanted] of [['method', '-32601'], ['tool', '"isError":true'], ['broken', '-32700'], ['ping', '"result":{}']]) {
      await page.locator(`[data-example=${name}]`).click();
      await says(page, '[data-reply]', wanted);
    }
    await page.locator('[data-example=note]').click();
    await gone(page.locator('[data-reply]'));
  },
  async scope(page, view, path) {
    await green(page, '[data-answer]');
    await says(page, '[data-answer]', '128');
    await page.locator('#lab-target').fill('192.0.2.0/23');
    await red(page, '[data-answer]');
    await page.locator('#lab-target').fill('nonsense');
    await gone(page.locator('[data-answer] dl'));
    await view.visit(`${path}?target=192.0.2.1&rate=0`);
    await says(page, '[data-answer]', '∞');
  },
  async reactions(page) {
    await page.waitForSelector('[data-verdict=duplicate]');
    await page.locator('#lab-once').fill('ip');
    await count(page.locator('[data-verdict=duplicate]'), 2);
    await page.locator('#lab-events').fill('masscan.record {');
    await count(page.locator('[data-verdict=invalid]'), 1);
  },
  async correlate(page) {
    await says(page, '[data-score]', '20');
    // The other maker joins nothing, a rehearsal beside the world is refused, an emptied field is no number.
    await page.locator('#lab-network_vendor').fill('globex');
    await page.locator('[data-score]').waitFor({ state: 'hidden' });
    await page.locator('#lab-network_vendor').fill('acme');
    await page.locator('#lab-gap').fill('0');
    await says(page, '[data-score]', '25');
    await page.locator('#lab-gap').fill('');
    await page.locator('[data-score]').waitFor({ state: 'hidden' });
  },
  async flow(page) {
    await count(page.locator('[data-verdict=job]'), 2);
    await count(page.locator('[data-verdict=ended]'), 1);
    // An excluded machine ends the flow earlier, before the second job.
    await page.locator('#lab-excluded').fill('192.0.2.12');
    await count(page.locator('[data-verdict=job]'), 1);
    // So does what is no IPv4 address.
    await page.locator('#lab-found').fill('192.0.2.10\nnas\nidle');
    await count(page.locator('[data-verdict=invalid]'), 1);
    await count(page.locator('[data-verdict=ended]'), 1);
    await count(page.locator('[data-verdict=job]'), 0);
    await page.locator('#lab-targets').fill('nonsense');
    await count(page.locator('[data-verdict]'), 0);
  },
  async guard(page) {
    await says(page, '[data-ran]', '25');
    await page.locator('#lab-limit').fill('60');
    await says(page, '[data-ran]', '60');
    await page.locator('#lab-fanout').fill('20');
    await says(page, '[data-cascade]', (168421).toLocaleString(await page.getAttribute('html', 'lang')).replace(/\s/g, ''));
  },
  async audit(page) {
    for (const [name, lines] of [['invoke', 2], ['script', 4], ['exec_bad', 5], ['list', 5], ['exec_ok', 7]]) {
      await page.locator(`[data-act=${name}]`).click();
      await page.waitForFunction((n) => document.querySelector('[data-lines]').textContent.split('\n').filter(Boolean).length === n, lines);
    }
    await page.locator('[data-restart]').click();
    await gone(page.locator('[data-restart]'));
  },
  async detection(page) {
    await says(page, '[data-alerts]', '4');
    await page.locator('#lab-parent').selectOption('zsh');
    await page.locator('#lab-hit').fill('0');
    await page.locator('#lab-noise').fill('0');
    await says(page, '[data-precision]', '0%');
  },
  async doors(page) {
    for (const door of ['exec', 'sh']) await red(page, `[data-door=${door}]`);
    await page.locator('#lab [type=checkbox]').last().check();
    for (const door of ['exec', 'sh']) await green(page, `[data-door=${door}]`);
  },
  async lookup(page) {
    const target = page.locator('#lab-target');
    await green(page, '[data-answer]');
    await says(page, '[data-answer]', 'whois example.com');
    await page.locator('#lab-tool').selectOption('dig');
    await says(page, '[data-answer]', 'dig +noall +comments +answer -q example.com');
    await target.fill('192.0.2.7');
    await red(page, '[data-answer]');
    await page.locator('#lab-tool').selectOption('whois');
    await says(page, '[data-answer]', 'whois 192.0.2.7');
    await target.fill('https://me:secret@example.com');
    await red(page, '[data-answer]');
    assert.ok(!(await page.locator('[data-answer]').innerText()).includes('secret'));
  },
  async cases(page) {
    await red(page, '[data-answer]');
    await page.locator('#lab-second').selectOption('nothing_found');
    await green(page, '[data-answer]');
    const found = await page.locator('[data-answer]').innerText();
    for (const id of ['first', 'third']) await page.locator(`#lab-${id}`).selectOption('nothing_found');
    // Green before and after: only the words tell that the new answer is drawn.
    await settled(page, async () => await page.locator('[data-answer]').innerText() !== found);
    await green(page, '[data-answer]');
    assert.notEqual(await page.locator('[data-answer]').innerText(), found);
    await page.locator('#lab-third').selectOption('denied');
    await red(page, '[data-answer]');
  },
  async export(page, view, path) {
    const pick = (name, value) => page.locator(`#lab-${name}`).selectOption(value);
    const open = () => page.waitForFunction(() => !/success|danger/.test(document.querySelector('[data-answer]').className), null, { timeout: WAIT });
    // Without a reference, a journal chained anew is not told from the first one.
    await open();
    await pick('reference', 'head');
    await red(page, '[data-answer]');
    await pick('change', 'none');
    await green(page, '[data-answer]');
    // The witness signed twelve lines of the twenty.
    await pick('reference', 'key');
    await open();
    await page.locator('#lab-signed').fill('20');
    await green(page, '[data-answer]');
    await pick('change', 'anew');
    await red(page, '[data-answer]');
    await view.visit(`${path}?change=anew&reference=key&at=13`);
    await open();
    await page.locator('#lab-at').fill('12');
    await red(page, '[data-answer]');
    // An emptied field stands for the first line, which the witness signed as well.
    await page.locator('#lab-at').fill('');
    await red(page, '[data-answer]');
  },
  async plugin(page) {
    await green(page, '[data-answer]');
    await says(page, '[data-answer]', 'plugin-acme-lint');
    await page.locator('#lab-abi').fill('2');
    await red(page, '[data-answer]');
  },
  async library(page, view, path) {
    const box = (name) => page.locator(`#lab [x-model=${name}]`);
    await green(page, '[data-answer]');
    await says(page, '[data-answer]', '"known":3');
    // The faults in the order of the loading: each one taken away shows the next.
    await box('answer').fill('{"error":{"message":"nobands"}}');
    await says(page, '[data-answer]', 'nobands');
    await red(page, '[data-answer]');
    await box('imports').fill('env.socket');
    // One verdict stands there at a time; the next one is waited for, not read at once.
    const verdict = (before) => page.waitForFunction((last) => {
      const shown = [...document.querySelectorAll('#lab [data-answer] p')].filter((p) => p.offsetParent).map((p) => p.innerText);
      return shown.length === 1 && shown[0] !== last && shown[0];
    }, before, { timeout: WAIT }).then((said) => said.jsonValue());
    const faults = [await verdict('')];
    for (const [change, ...names] of [['check', 'changed'], ['check', 'run'], ['uncheck', 'entry', 'alloc', 'free'], ['uncheck', 'run']]) {
      for (const name of names) await box(name)[change]();
      faults.push(await verdict(faults.at(-1)));
    }
    assert.equal(new Set(faults).size, 5, faults.join('; '));
    await view.visit(`${path}?changed=true`);
    await red(page, '[data-answer]');
  },
};

/** The table: filter, kinds, sort, pages, and a state that survives a reload. */
async function table(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang }, env);
  const { page } = view;
  await view.visit(`${l.prefix}c/`);
  const rows = page.locator('tbody tr');
  const total = Number(await page.locator('[data-found]').innerText());
  assert.ok(total > 10, 'the first page of the table');
  await count(rows, 10);
  await page.locator('[data-next]').click();
  await count(rows, Math.min(total - 10, 10));
  for (const order of ['ascending', 'descending']) {
    await page.locator('th button').first().click();
    await shown(page.locator(`th[aria-sort]:first-child[aria-sort=${order}]`));
  }
  const names = await rows.locator('th').allInnerTexts();
  assert.deepEqual(names, [...names].sort((a, b) => b.localeCompare(a, l.lang)));
  await page.locator('th button').last().click();
  await page.locator('#kind-button').click();
  await solid(page.locator('#kind-menu'), 'kind menu');
  await page.locator('#kind-menu input[value=script]').check();
  await page.keyboard.press('Escape');
  await page.locator('#filter').fill(l.query);
  await page.waitForFunction(() => location.search.includes('kind=script') && location.search.includes('q='));
  await count(rows, 1);
  await view.visit(`${l.prefix}c/${new URL(page.url()).search}&down`);
  await count(rows, 1);
  await page.locator('#filter').fill('zzzz');
  await page.locator('section p[role=status]').waitFor();
  await page.locator('[data-clear]').click();
  await count(rows, 10);
  // What holds a capability: the filter, and the page that says it, with a call for each surface.
  await page.locator('#held').selectOption('by_hand');
  await page.waitForFunction(() => location.search.includes('state=by_hand'));
  await settled(page, async () => Number(await page.locator('[data-found]').innerText()) < total);
  await page.locator('[data-clear]').click();
  await count(rows, 10);
  await accessible(page, `${l.lang} table`);
  if (env.shots) await page.screenshot({ path: join(env.shots, `list-${l.lang}-desktop.png`), fullPage: true });
  await view.close(`${l.lang} table`);
}

/** From a sentence to the test it rests on and back, the filters of both pages, and what is left
    of them without scripts. A build without results says so and offers no filter by them. */
async function evidence(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang }, env);
  const { page } = view;
  await view.visit(l.prefix);
  assert.equal(await page.locator(`#top a[href$="/${l.prefix}tests/"]`).count(), 1, 'the first screen leads to the tests');
  await view.visit(`${l.prefix}topics/exec-gate/`);
  const { results } = await page.evaluate(async (url) => (await fetch(url)).json(), `${env.base}data/build.json`);
  const rests = page.locator('[data-rests] a');
  // The menu and the foot of every page do too.
  for (const place of ['header nav #mega-menu', 'footer']) assert.equal(await page.locator(`${place} a[href$="/${l.prefix}tests/"]`).count(), 1, place);
  assert.ok(await rests.count() > 8, 'the sections of a topic name what they rest on');
  await shot(env, page.locator('[data-rests]').first(), `rests-${l.lang}-desktop`);
  // Every such list is among the contents of the page, below its section.
  const listed = page.locator('nav[aria-labelledby=toc] [data-to-rests]');
  assert.deepEqual(await listed.evaluateAll((all) => all.map((a) => a.hash.slice(1))), await page.locator('[data-rests]').evaluateAll((all) => all.map((e) => e.id)));
  await listed.last().click();
  await shown(page.locator('[data-rests]:target'));
  // The sentence and the list below its section lead to the same row.
  const target = await rests.first().getAttribute('href');
  await view.leave();
  await page.locator(`.prose a[href="${target}"], section a[href="${target}"]`).first().click();
  await page.waitForURL(`**${target}`);
  const row = page.locator('li:target');
  await shown(row);
  assert.equal(await row.locator('[data-state-label]').count(), 1);
  assert.match(await row.locator('a[href*="/blob/"]').getAttribute('href'), /\/blob\/[0-9a-f]{40}\/crates\/.*#L\d+$/);
  await view.leave();
  await row.locator(`[data-claims] a[href*="${l.prefix}topics/exec-gate/#"]`).first().click();
  await page.waitForURL(`**/${l.prefix}topics/exec-gate/#*`);

  // A suite: an address that names a test shows it whatever its filter says.
  const name = target.split('#')[1];
  await view.visit(`${l.prefix}tests/weapon/?q=zzzz&state=none#${name}`);
  await shown(page.locator('li:target'));
  await page.waitForFunction(() => !location.search && location.hash);
  const rows = page.locator('li.test:visible');
  const all = await rows.count();
  assert.ok(all > 50, `${all} tests of weapon`);
  await page.locator('#filter').fill('TOKEN');
  await page.waitForFunction(() => location.search === '?q=TOKEN');
  await settled(page, async () => await rows.count() < all);
  const some = await rows.count();
  assert.ok(some > 3 && some < all, `${some} of ${all}`);
  await view.visit(`${l.prefix}tests/weapon/?q=TOKEN`);
  await count(rows, some);
  await page.locator('#filter').fill('zzzz');
  await shown(page.locator('section p[role=status]'));
  await page.locator('#filter').fill('');
  await count(rows, all);
  await view.visit(`${l.prefix}tests/weapon/?state=none`);
  await count(rows, 0);
  // The address keeps both filters.
  await page.locator('#filter').fill('TOKEN');
  await page.waitForFunction(() => location.search === '?q=TOKEN&state=none');
  await count(rows, 0);
  await page.locator('#filter').fill('');
  await page.waitForFunction(() => location.search === '?state=none');
  assert.equal(await page.locator('#state').count(), results ? 1 : 0);
  assert.equal(await page.locator('[data-known]').getAttribute('data-known'), String(results));
  if (results) {
    await page.locator('#state').selectOption('stand_in');
    await page.waitForFunction(() => location.search === '?state=stand_in');
    const states = () => rows.evaluateAll((found) => found.map((r) => r.dataset.state));
    // The list was empty before, and an empty list holds no other state: it is waited for until it has rows.
    await settled(page, async () => new Set(await states()).size === 1 && (await states())[0] === 'stand_in');
    assert.deepEqual([...new Set(await states())], ['stand_in']);
  }

  // A part of this very suite is a test like the others: a claim leads to its row, which says how it was won.
  await view.visit(`${l.prefix}topics/scan-console/`);
  await view.leave();
  await page.locator('.prose a[href$="/tests/browser/#console-scans"]').first().click();
  await shown(row);
  assert.match(await row.locator('a[href*="/blob/"]').getAttribute('href'), /\/tests\/console-suite\.mjs#L\d+$/);
  assert.equal(await row.getAttribute('data-state'), results ? 'published' : 'unknown');
  const told = await rows.evaluateAll((all) => all.map((one) => one.id));
  assert.deepEqual(told.sort(), [...ONCE, ...EACH].map((part) => part.name).sort(), 'the site shows another list of parts than runs here');

  // The table of all tests, with the keyboard.
  await view.visit(`${l.prefix}tests/`);
  const found = async () => Number(await page.locator('[data-found]').innerText());
  const total = await found();
  assert.ok(total > 300, `${total} tests`);
  // The title is answered at a glance: how many, and with results how they ended and when.
  const ended = await page.locator('[data-ended]').allInnerTexts();
  assert.equal(ended.length, 1 + await page.locator('[data-suite-card]').count());
  assert.match(ended[0], new RegExp(`^${total} [^{]*$`));
  for (const said of ended) assert.match(said, results ? /^\d+ [^{]+, [^{]+$/ : /^\d+ [^,{]+(, [^\d{]+)?$/);
  if (results) assert.match(await page.locator('[data-known] time').getAttribute('datetime'), /^\d{4}-\d{2}-\d{2}$/);
  await page.locator('#kind-button').focus();
  await page.keyboard.press('Enter');
  await solid(page.locator('#kind-menu'), 'suite menu');
  await page.locator('#kind-menu input[value=proofs]').focus();
  await page.keyboard.press('Space');
  await page.waitForFunction(() => location.search === '?kind=proofs');
  await settled(page, async () => await found() < total);
  assert.ok(await found() < total);
  await page.keyboard.press('Escape');
  await page.locator('#filter').fill('exec');
  await page.waitForFunction(() => location.search.includes('q=exec'));
  await page.locator('[x-data=table] tbody th a').first().focus();
  await view.leave();
  await page.keyboard.press('Enter');
  await page.waitForURL(/tests\/proofs\/#/);
  await shown(page.locator('li:target'));
  await view.visit(`${l.prefix}tests/?state=none`);
  await shown(page.locator('section p[role=status]'));
  await page.locator('[data-clear]').click();
  await page.waitForFunction(() => !location.search);
  assert.equal(await found(), total);
  await view.close(`${l.lang} evidence`);

  for (const [size, options] of [['phone', PHONE], ['desktop', { viewport: { width: 1280, height: 900 } }]]) {
    for (const colorScheme of ['light', 'dark']) {
      const small = await open(browser, { ...options, locale: l.lang, colorScheme }, { ...env, coverage: null });
      for (const [id, path] of [['tests', 'tests/'], ['suite', 'tests/neighbours/'], ['scripts', 'tests/scripts/']]) {
        await small.visit(l.prefix + path);
        assert.ok(await overflow(small.page) <= 0, `${path} scrolls sideways`);
        await accessible(small.page, `${l.lang} ${path} ${size} ${colorScheme}`);
        await shot(env, small.page, `${id}-${l.lang}-${size}-${colorScheme}`);
      }
      await small.close(`${l.lang} evidence ${size}`);
    }
  }

  const bare = await browser.newContext({ ...PHONE, locale: l.lang, javaScriptEnabled: false });
  await env.prepare?.(bare, []);
  const still = await bare.newPage();
  await still.goto(`${env.base}${l.prefix}tests/weapon/#${name}`);
  assert.equal(await still.locator('li.test:visible').count(), all, 'without scripts a test is missing');
  await still.goto(`${env.base}${l.prefix}tests/`);
  assert.equal(await still.locator('[x-data=table] tbody tr:visible').count(), total);
  await bare.close();
}

/** Every page of the language, found by its links, on a phone. */
async function crawl(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang }, { ...env, coverage: null });
  const { page } = view;
  const home = env.base + l.prefix;
  const todo = [home];
  const seen = new Set(todo);
  while (todo.length) {
    const url = todo.shift();
    await view.visit(url.slice(env.base.length));
    assert.equal(await page.getAttribute('html', 'lang'), l.lang, url);
    assert.ok(await overflow(page) <= 0, `${url} scrolls sideways`);
    const links = await page.$$eval('a[href]:not([hreflang])', (all) => all.map((a) => a.href.split(/[?#]/)[0]));
    for (const next of links) {
      if (next.startsWith(home) && next.endsWith('/') && !seen.has(next)) {
        seen.add(next);
        todo.push(next);
      }
    }
  }
  assert.ok(seen.size > 20, `${l.lang}: only ${seen.size} pages found by links`);
  await view.close(`${l.lang} crawl`);
  return seen.size;
}

/** The site in a browser that stores nothing: a page of each kind and every lab open without an error,
    the look follows the system, and what the reader chooses holds on the page. */
async function unstored(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce', colorScheme: l.lang === 'cs' ? 'dark' : 'light' }, env);
  const { page } = view;
  await page.addInitScript(NO_STORAGE);
  const dark = () => page.evaluate(() => document.documentElement.classList.contains('dark'));
  const system = l.lang === 'cs';
  await view.visit(`${l.prefix}topics/`);
  const labs = await page.$$eval('[data-has-lab]', (all) => all.map((a) => a.href));
  const kinds = new Map();
  for (const url of await page.evaluate(async () => [...(await (await fetch(document.querySelector('link[rel=canonical]').href.replace(/(cs\/)?topics\/$/, 'sitemap.xml'))).text()).matchAll(/<loc>([^<]+)/g)].map((one) => one[1]))) {
    const path = url.slice(env.base.length);
    if (path.startsWith('cs/') === (l.lang === 'cs')) {
      const [kind, ...rest] = path.slice(l.prefix.length).split('/').filter(Boolean);
      kinds.set(`${kind} ${rest.length}`, path);
    }
  }
  assert.ok(kinds.size > 10, `only ${kinds.size} kinds of pages`);
  for (const path of [...kinds.values(), ...new Set(labs.map((url) => url.slice(env.base.length)))]) {
    await view.visit(path);
    assert.equal(await dark(), system, `${path}: not the look of the system`);
    // Alpine has started every part of it.
    assert.equal(await page.locator('[x-cloak]').count(), 0, path);
    await page.locator('#lab').scrollIntoViewIfNeeded({ timeout: 200 }).catch(() => {});
  }
  // The other language is offered, and the reader's choice leads there.
  await view.visit(l.otherPrefix);
  const offer = page.locator('[data-offer]');
  await shown(offer);
  await page.locator('[data-theme-toggle]').click();
  assert.equal(await dark(), !system, 'the button of the look does nothing');
  await offer.locator('a').click();
  await page.waitForURL(env.base + l.prefix);
  await gone(page.locator('[data-offer]'));
  await view.close(`${l.lang} unstored`);
}

/** What only a small touch screen shows, and the switch of language. */
async function phone(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang }, env);
  const { page } = view;
  await view.visit(`${l.prefix}c/local-root-just-build/`);
  await shown(page.locator('[data-held=by_hand] [data-reason]'));
  await view.visit(`${l.prefix}c/local-root-just-verify/`);
  await accessible(page, `${l.lang} capability`);
  assert.ok(await overflow(page) <= 0, 'a capability scrolls sideways');
  assert.equal(await page.locator('[data-calls] pre').count(), 3, 'a script, a program and an agent have their call');
  assert.ok(await page.locator('#held [data-kind=tests] a').count() > 0, 'the tests that name it');
  assert.equal(await page.locator('#held [data-kind=way] a').count(), 4);
  if (env.shots) await page.screenshot({ path: join(env.shots, `capability-${l.lang}-phone.png`), fullPage: true });
  await view.visit(l.prefix);
  await drawn(page);
  assert.ok(await overflow(page) <= 0, 'the drawn landing scrolls sideways');
  await readable(page, `${l.lang} landing`);
  await page.evaluate(() => scrollTo(0, 0));
  if (env.shots) await page.screenshot({ path: join(env.shots, `landing-${l.lang}-phone.png`), fullPage: true });
  // A button never lies over the text it copies.
  const covered = await page.evaluate(() => [...document.querySelectorAll('[x-data=code]')]
    .filter((box) => box.querySelector('pre').offsetWidth)
    .filter((box) => {
      const [text, button] = ['pre', 'button'].map((name) => box.querySelector(name).getBoundingClientRect());
      return button.top < text.bottom && button.bottom > text.top && button.left < text.right;
    }).length);
  assert.equal(covered, 0, 'a copy button covers its code');
  await page.locator('[data-collapse-toggle]').click();
  await shown(page.locator('#mega-button'));

  // The switch leads to the same page in the other language and is remembered.
  await view.visit(`${l.prefix}c/mcp-masscan/`);
  await page.locator('[data-language-switch]').click();
  await page.waitForURL(`${env.base}${l.otherPrefix}c/mcp-masscan/`);
  assert.equal(await page.getAttribute('html', 'lang'), l.other);
  assert.equal(await page.evaluate(() => localStorage.getItem('language')), l.other);
  await view.close(`${l.lang} phone`);
}

/** Every graph of a page goes down on a phone, but for the edge that closes a circle, and the letters of its cards are at least 10 px high. */
async function readable(page, what) {
  const graphs = await page.evaluate(() => [...document.querySelectorAll('[x-ref=box]')].filter((el) => el._cy).map((el) => ({
    down: el._cy.edges().every((e) => e.target().position('y') > e.source().position('y') || e.target().successors().contains(e.source())), font: el._cy.zoom() * Math.min(...el._cy.nodes().map((n) => n.data('font'))) })));
  assert.ok(graphs.length && graphs.every((g) => g.down && g.font >= 10), `${what}: ${JSON.stringify(graphs)}`);
}

/** What is wider than a phone: a graph reads, an address and an equation keep to one line, a table
    scrolls in its own place and is shaded where it is cut. */
async function narrow(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  const found = { addresses: 0, equations: 0, tables: 0 };
  const lists = [];
  for (const group of ['use-cases', 'topics']) {
    await view.visit(`${l.prefix}${group}/`);
    lists.push(...await page.$$eval('main > ul > li > a', (all) => all.map((a) => a.href)));
  }
  for (const url of lists) {
    await view.visit(url.slice(env.base.length));
    const wide = await page.evaluate(() => {
      const lines = (el) => { const range = document.createRange(); range.selectNodeContents(el); return new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size; };
      const plain = (el) => el.textContent.trim().slice(0, 40);
      const seen = (selector) => [...document.querySelectorAll(selector)].filter((el) => el.checkVisibility());
      const cut = seen('main .wide').filter((el) => el.scrollWidth > el.clientWidth);
      return {
        addresses: seen('main .whole').length, equations: seen('main .formula').length, tables: seen('main table').length,
        broken: seen('main .whole').filter((el) => lines(el) > 1).map(plain),
        // An equation of several lines has as many as it was written with.
        folded: seen('main .formula').map((el) => el.querySelector('.wide') ?? el).filter((el) => lines(el) > el.textContent.trim().split('\n').length).map(plain),
        // The console is a program of its own in the page: its lists scroll both ways in their boxes.
        bare: seen('main table').filter((el) => !el.closest('.wide, [data-console]')).map(plain),
        unshaded: cut.filter((el) => getComputedStyle(el).backgroundImage.split('gradient(').length !== 5 || getComputedStyle(el).overflowX !== 'auto').map(plain),
        out: document.documentElement.scrollWidth - innerWidth,
      };
    });
    for (const key of Object.keys(found)) found[key] += wide[key];
    assert.deepEqual([wide.broken, wide.folded, wide.bare, wide.unshaded], [[], [], [], []], url);
    assert.ok(wide.out <= 0, `${url}: ${wide.out} px too wide`);
    const boxes = page.locator('.figure [x-ref=box]');
    for (let i = 0; i < await boxes.count(); i += 1) {
      await boxes.nth(i).scrollIntoViewIfNeeded();
      const id = await boxes.nth(i).getAttribute('id');
      await page.waitForFunction((at) => document.getElementById(at)._cy, id).catch((e) => { throw new Error(`${url}: ${id} is never drawn`, { cause: e }); });
    }
    if (await boxes.count()) await readable(page, url);
    // Alpine writes a field that a part did not declare into the part around it, and parts then share it.
    const kept = await page.evaluate(() => { const paper = document.querySelector('[x-data=paper]'); return paper ? Object.keys(paper._x_dataStack[0]) : ['print']; });
    assert.deepEqual(kept, ['print'], `${url}: a part keeps its fields in the article around it`);
  }
  assert.ok(found.addresses > 5 && found.equations > 5 && found.tables > 20, JSON.stringify(found));
  await view.close(`${l.lang} narrow`);
}

/** Every script of examples/, by the kind of its folder. */
const EXAMPLES = ['pipelines', 'reactions'].flatMap((kind) => {
  const folder = new URL(`../examples/${kind}/`, import.meta.url);
  return readdirSync(folder).sort().map((name) => ({ kind, name, script: readFileSync(new URL(name, folder), 'utf8').trimEnd() }));
});
const WHERE = { pipelines: 'topics/rhai-editor/', reactions: 'topics/event-reactions/' };
const block = (page, name) => page.locator('figure.code', { has: page.locator(`figcaption a[href$="/${name}"]`) });

/** Each sign of a text that is no space, with the class of the token it stands in. */
const classes = (page, selector) => page.$$eval(selector, (all) => all.flatMap((root) => {
  const out = [];
  const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const token = texts.currentNode.parentElement.closest('[class^=tok-]')?.className || '';
    for (const sign of texts.currentNode.data.replace(/\s/g, '')) out.push(`${sign} ${token}`);
  }
  return out;
}));

/** The build marks each example as the editor does: one grammar, the same classes. */
async function highlight(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 2400 }, locale: l.lang }, env);
  const { page } = view;
  const built = new Map();
  for (const { kind, name, script } of EXAMPLES) {
    await view.visit(l.prefix + WHERE[kind]);
    const text = block(page, name).locator('pre code');
    assert.equal(await text.textContent(), script, `${name}: the page shows another text than the file`);
    await text.evaluate((el) => { el.dataset.asked = ''; });
    built.set(name, await classes(page, '[data-asked]'));
  }
  await view.visit(l.prefix + WHERE.pipelines);
  await page.addStyleTag({ content: '.editor .cm-editor { height: auto; }' }); // it draws only the lines in view
  await page.locator('#lab').scrollIntoViewIfNeeded();
  await shows(page, 'off');
  for (const { name, script } of EXAMPLES) {
    await write(page, script);
    await page.waitForFunction((n) => document.querySelectorAll('.cm-line').length === n, script.split('\n').length);
    const live = await classes(page, '.cm-line');
    assert.ok(new Set(live).size > 20, `${name}: the editor marks nothing`);
    assert.deepEqual(built.get(name), live, `${name}: the page and the editor mark it differently`);
  }
  await view.close(`${l.lang} highlight`);
}

/** The component Code, on a phone and on a desktop, in light and in dark. */
async function code(browser, l, env) {
  for (const [size, options] of Object.entries({ phone: PHONE, desktop: { viewport: { width: 1280, height: 900 } } })) {
    for (const colorScheme of ['light', 'dark']) {
      const view = await open(browser, { ...options, colorScheme, locale: l.lang, reducedMotion: 'reduce', permissions: ['clipboard-read', 'clipboard-write'] }, env);
      const { page } = view;
      const what = `${l.lang} code ${size} ${colorScheme}`;
      for (const path of [WHERE.pipelines, WHERE.reactions, 'topics/rhai-pipelines/']) {
        await view.visit(l.prefix + path);
        await accessible(page, `${what} ${path}`);
        assert.ok(await overflow(page) <= 0, `${what} ${path} scrolls sideways`);
      }
      const careful = block(page, 'careful.rhai');
      await careful.scrollIntoViewIfNeeded();
      if (env.shots) await page.screenshot({ path: join(env.shots, `code-${l.lang}-${size}-${colorScheme}.png`) });
      const small = await careful.locator('a, button').evaluateAll((all) => all.filter((e) => e.offsetWidth && e.offsetHeight < 44).map((e) => e.textContent));
      assert.deepEqual(small, [], `${what}: lower than a finger`);
      await view.close(what);
    }
  }
  await used(browser, l, env);
}

/** What a reader does with a block: scroll, wrap, copy, print, open it in the editor. */
async function used(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang, permissions: ['clipboard-read', 'clipboard-write'] }, env);
  const { page } = view;
  await view.visit(l.prefix + WHERE.reactions);
  const long = block(page, 'look-closer.rhai');
  const [pre, wrap] = [long.locator('pre'), long.locator('[data-wrap]')];
  const cut = () => pre.evaluate((el) => el.scrollWidth > el.clientWidth);
  await shown(wrap);
  assert.deepEqual(await pre.evaluate((el) => [el.tabIndex, el.role, el.ariaLabel]), [0, 'region', 'Rhai, look-closer.rhai']);
  await pre.focus();
  await page.keyboard.press('ArrowRight');
  await page.waitForFunction((el) => el.scrollLeft > 0, await pre.elementHandle());
  await wrap.click();
  await page.waitForFunction((el) => !el.hasAttribute('tabindex'), await pre.elementHandle());
  assert.equal(await wrap.getAttribute('aria-pressed'), 'true');
  assert.equal(await cut(), false, 'a wrapped line is still cut');
  await wrap.click();
  await page.waitForFunction((el) => el.role === 'region', await pre.elementHandle());
  await page.emulateMedia({ media: 'print' });
  assert.equal(await cut(), false, 'print cuts a line');
  assert.equal(await long.locator('button:visible').count(), 0, 'print shows a button');
  await page.emulateMedia({ media: 'screen' });

  // Copied, and told once; without the clipboard the text is selected for the reader's own keys.
  const { script } = EXAMPLES.find((e) => e.name === 'look-closer.rhai');
  await long.locator('[data-copy]').click();
  await shown(long.locator('[data-said=copied]'));
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), script);
  const told = await long.locator('[role=status]').textContent();
  assert.equal(told, await long.locator('[data-said=copied]').textContent());
  await page.evaluate(() => { navigator.clipboard.writeText = () => Promise.reject(new Error('refused')); });
  await gone(long.locator('[data-said=copied]'));
  assert.equal(await long.locator('[role=status]').textContent(), '');
  await long.locator('[data-copy]').click();
  await shown(long.locator('[data-said=refused]'));
  assert.equal(await page.evaluate(() => getSelection().toString().trimEnd()), script);

  // A block that fits is no stop for the keyboard and offers nothing to wrap.
  await page.setViewportSize({ width: 1280, height: 900 });
  await view.visit(`${l.prefix}topics/rhai-pipelines/`);
  const short = block(page, 'careful.rhai');
  await shown(short.locator('[data-copy]'));
  assert.equal(await short.locator('[data-wrap]').isVisible(), false);
  assert.equal(await short.locator('pre').getAttribute('tabindex'), null);

  // It opens in the editor by its name, and nothing connects or runs.
  await view.leave();
  await short.locator('[data-open]').click();
  await page.waitForURL(/rhai-editor\/\?example=careful\.rhai#lab$/);
  const starts = async (name) => {
    await page.locator('#lab').scrollIntoViewIfNeeded();
    await shows(page, 'off');
    const now = await page.evaluate(() => document.querySelector('[data-rhai-editor]').editor.state.doc.toString());
    assert.equal(now.trimEnd(), EXAMPLES.find((e) => e.name === name).script);
    assert.equal(await page.locator('[data-out]').textContent(), '');
    // The name stays free: saving must not write over a script of the example's name.
    assert.equal(await page.locator('[data-name]').inputValue(), 'scratch.rhai');
  };
  await starts('careful.rhai');
  await view.visit(`${l.prefix}${WHERE.pipelines}?example=${encodeURIComponent('sh("id")')}#lab`);
  await starts(EXAMPLES[0].name);
  await view.close(`${l.lang} code used`);
}

/** Without scripts a page still shows its code, and offers no button that would do nothing. */
async function plain(browser, l, env) {
  const context = await browser.newContext({ ...PHONE, locale: l.lang, javaScriptEnabled: false });
  await env.prepare?.(context, []);
  const page = await context.newPage();
  await page.goto(env.base + l.prefix);
  for (const id of ['cli', 'mcp', 'http', 'rhai']) await shown(page.locator(`#panel-${id} pre`));
  await shown(page.locator('#panel-rhai .tok-keyword').first());
  await gone(page.locator('#surfaces [role=tablist]'));
  await page.goto(env.base + l.prefix + WHERE.pipelines);
  for (const { name } of EXAMPLES.filter((e) => e.kind === 'pipelines')) await shown(block(page, name).locator('pre'));
  assert.equal(await page.locator('.code button:visible').count(), 0, 'a button that does nothing');
  if (env.shots) await page.screenshot({ path: join(env.shots, `code-${l.lang}-no-scripts.png`), fullPage: true });
  // Each lab says in its own words what is missing. Nothing that needs a script is offered on any
  // kind of page: a graph's tools are made by site/static/assets/parts.js, so they are not there.
  await page.goto(`${env.base}${l.prefix}topics/`);
  const labs = await page.$$eval('[data-has-lab]', (all) => all.map((a) => ({ url: a.href, lab: a.dataset.hasLab })));
  const said = new Map();
  const paper = await (async () => { await page.goto(`${env.base}${l.prefix}use-cases/`); return page.locator('main a.case').first().getAttribute('href'); })();
  const kinds = ['', 'c/', 'tests/', 'tests/proofs/', 'rules/', 'api/', 'services/', 'c/local-root-just-verify/'].map((at) => env.base + l.prefix + at);
  for (const url of [...kinds, new URL(paper, env.base).href, ...labs.map((one) => one.url)]) {
    await page.goto(url);
    const dead = await page.$$eval('button, input, select, textarea', (all) => all.filter((el) => el.checkVisibility()).map((el) => el.outerHTML.slice(0, 120)));
    assert.deepEqual(dead, [], `${url}: it cannot work without a script`);
    const lab = labs.find((one) => one.url === url)?.lab;
    if (!lab) continue;
    const note = await page.locator('#lab [data-no-script]').innerText();
    assert.ok(note.length > 60, `${url}: ${note}`);
    said.set(lab, note);
  }
  assert.ok(said.size > 12, `only ${said.size} labs`);
  assert.equal(new Set(said.values()).size, said.size, 'two labs say the same');
  // The questions of the landing are answered, and the menu opens, leads on and closes.
  await page.goto(env.base + l.prefix);
  assert.equal(await page.locator('#faq-list p:visible').count(), await page.locator('#faq-list > div').count());
  await gone(page.locator('#site-menu'));
  await page.locator('[data-menu-link]').click();
  await shown(page.locator('#site-menu'));
  if (env.shots) await page.screenshot({ path: join(env.shots, `menu-${l.lang}-no-scripts.png`) });
  await page.locator('#site-menu a:visible').last().click();
  await gone(page.locator('#site-menu'));
  await page.locator('[data-menu-link]').click();
  await page.locator('#site-menu a[href$="/services/"]:visible').click();
  await page.waitForURL(/\/services\/$/);
  await context.close();
}

/** An unknown address answers in both languages; an old one leads on. */
async function old(browser, env) {
  const context = await browser.newContext();
  if (env.prepare) await env.prepare(context, []);
  const page = await context.newPage();
  const answer = await page.goto(`${env.base}no-such-page/`);
  assert.equal(answer.status(), 404);
  assert.equal(await page.locator('section[lang=cs], section[lang=en]').count(), 2);
  await page.goto(`${env.base}c/mcp-majordomus.html`);
  await page.waitForURL(`${env.base}c/mcp-majordomus/`);
  for (const l of LANGS) {
    await page.goto(`${env.base}${l.prefix}c/mcp-algoglyph/`);
    await page.waitForURL(`${env.base}${l.prefix}c/`);
  }
  await context.close();
}

/**
 * The parts that run once, and those that run in each language. The site has a row for each, with the
 * comment above it, and the log of this run has to name the same (crates/weapon-site/src/scripts.rs).
 */
const ONCE = [old, firstScan];
const EACH = [shownCalls, live, ...consoles, topics, cases, papers, registers, articles, printing, offer, apiPage, rules, held, menus, labs, rehearsal, crawl, unstored, landing, graphs, undrawn, unloaded, fingers, phone, narrow, table, evidence, highlight, code, plain, ...readers];
/** These need the program, which only the run on the own build has. */
const PROGRAM = [firstScan, shownCalls];

/** Run everything; the parts are independent, so each language's run side by side. */
export async function suite(browser, env) {
  const here = (part) => env.console || !PROGRAM.includes(part);
  const parts = ONCE.filter(here).map((part) => [part.name, () => part(browser, env)]);
  for (const l of LANGS) parts.push(...EACH.filter(here).map((part) => [`${l.lang} ${part.name}`, () => part(browser, l, env, open)]));
  if (env.only?.length) {
    // A name that is no part would run nothing and pass.
    const unknown = env.only.filter((name) => !parts.some(([part]) => part === name));
    if (unknown.length) throw new Error(`no part is called ${unknown.join(', ')}; there are ${parts.map(([part]) => part).join(', ')}`);
    parts.splice(0, parts.length, ...parts.filter(([name]) => env.only.includes(name)));
  }
  const failed = [];
  const worker = async () => {
    for (let next = parts.shift(); next; next = parts.shift()) {
      const [name, run] = next;
      const from = Date.now();
      try {
        const pages = await run();
        console.log(`  ok    ${name}${pages ? `, ${pages} pages` : ''} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
      } catch (e) {
        failed.push(name);
        const at = [...e.stack.replace(e.message, '').matchAll(/(?:site|reader|console|desk)-suite\.mjs:\d+/g)].map((m) => m[0].replace('-suite.mjs', '')).join(' < ');
        console.error(`  FAIL  ${name}: ${e.message} ${at}`);
      }
    }
  };
  await Promise.all([worker(), worker(), worker(), worker()]);
  if (failed.length) throw new Error(`${failed.length} failed: ${failed.join(', ')}`);
}

/** A bundled Chromium, or the system's Chrome where this OS has none. */
export async function launch(chromium, args = []) {
  for (const options of [{ args }, { args, channel: 'chrome' }]) {
    try { return await chromium.launch(options); } catch (e) { console.error(`  --    ${e.message.split('\n')[0]}`); }
  }
  throw new Error('no Chromium: run node node_modules/playwright-core/cli.js install chromium-headless-shell');
}
