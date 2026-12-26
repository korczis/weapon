// What a reader of the site must be able to do, in Czech and in English, in a real browser.
// `site.e2e.mjs` runs it on the build under its production address, `verify-production.mjs`
// on production itself.

import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const AXE = createRequire(import.meta.url).resolve('axe-core/axe.min.js');
const VECTORS = JSON.parse(readFileSync(new URL('lab-vectors.json', import.meta.url), 'utf8'));
const SECTIONS = ['surfaces', 'what', 'instrument', 'gate', 'capabilities', 'ecosystem',
  'architecture', 'stack', 'extend', 'faq'];
const PHONE = { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
export const LANGS = [
  { lang: 'en', other: 'cs', prefix: '', otherPrefix: 'cs/', query: 'coverage', word: 'capabilities' },
  { lang: 'cs', other: 'en', prefix: 'cs/', otherPrefix: '', query: 'vyjimky', word: 'schopností' },
];

/** A page that remembers every error, and `visit`, which keeps coverage across loads. */
async function open(browser, options, env) {
  const context = await browser.newContext(options);
  const errors = [];
  if (env.prepare) await env.prepare(context, errors);
  const page = await context.newPage();
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(e.message));
  const keep = async () => env.coverage?.push(...await page.coverage.stopJSCoverage());
  const start = () => env.coverage && page.coverage.startJSCoverage({ reportAnonymousScripts: false });
  await start();
  return {
    context,
    page,
    keep,
    async visit(path) {
      await keep();
      await start();
      const answer = await page.goto(env.base + path, { waitUntil: 'load' });
      assert.ok(answer === null || answer.ok(), `${path}: HTTP ${answer?.status()}`);
      await page.waitForFunction(() => window.Alpine?.version && window.FlowbiteInstances);
    },
    async close(what) {
      await keep();
      await context.close();
      assert.deepEqual(errors, [], `${what}: errors in the console`);
    },
  };
}

// Alpine draws after the event, so what an action changes is awaited, never read at once.
const shown = (locator) => locator.waitFor({ timeout: 5000 });
const gone = (locator) => locator.waitFor({ state: 'hidden', timeout: 5000 });
async function count(rows, wanted) {
  for (let i = 0; i < 50 && await rows.count() !== wanted; i++) await rows.page().waitForTimeout(100);
  assert.equal(await rows.count(), wanted);
}

const overflow = (page) => page.evaluate(() =>
  document.documentElement.scrollWidth - document.documentElement.clientWidth);

async function accessible(page, what) {
  await page.addScriptTag({ path: AXE });
  const found = await page.evaluate(async () => (await window.axe.run(document, {
    runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'],
  })).violations.map((v) => `${v.id}: ${v.nodes.slice(0, 3).map((n) => n.target).join(' | ')}`));
  assert.deepEqual(found, [], `${what}: axe`);
}

async function drawn(page) {
  for (const id of ['kind-graph', 'ecosystem-graph', 'architecture-graph']) {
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
  await page.locator('[data-chart]').scrollIntoViewIfNeeded();
  await page.waitForSelector('[data-chart] canvas');
}

/** The landing on a desktop: every component does what it says. */
async function landing(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: `${l.other}-XX`,
    permissions: ['clipboard-read', 'clipboard-write'], reducedMotion: 'reduce', colorScheme: 'light' }, env);
  const { page } = view;
  await view.visit(l.prefix);
  assert.equal(await page.getAttribute('html', 'lang'), l.lang);
  for (const id of SECTIONS) assert.equal(await page.locator(`section#${id}, div#${id}`).count(), 1, `#${id}`);
  const stats = await page.locator('dl').first().innerText();
  assert.ok(stats.includes(l.word) && /[1-9]/.test(stats), stats);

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

  // Tabs, copy, accordion.
  await page.locator('#tab-mcp').click();
  await shown(page.locator('#panel-mcp'));
  await gone(page.locator('#panel-cli'));
  await page.locator('#panel-mcp button').click();
  await page.locator('#panel-mcp [role=status]').waitFor();
  assert.match(await page.evaluate(() => navigator.clipboard.readText()), /weapon_list/);
  await page.locator('#panel-mcp [role=status]').waitFor({ state: 'hidden' });
  await page.locator('#q-2 button').click();
  await shown(page.locator('#a-2'));

  // The gate answers as the server does.
  const answer = page.locator('[data-gate-answer]');
  const says = (code) => answer.locator('span:visible', { hasText: new RegExp(`^\\s*${code}`) }).waitFor({ timeout: 5000 });
  await says('403');
  await page.locator('#gate label').first().click();
  await says('403');
  await page.locator('#gate-token').fill('secret');
  await says('403');
  await page.locator('#gate-sent').fill('secret');
  await says('200');

  // Mega menu, then search by keyboard, diacritics or not.
  await page.locator('#mega-button').click();
  await shown(page.locator('#mega-menu a').first());
  await page.keyboard.press('Escape');
  await page.keyboard.press('k');
  await page.keyboard.press('Control+k');
  const input = page.locator('#search-input');
  await input.blur();
  await input.focus();
  await input.fill('zzzz');
  await page.locator('#search-modal p[role=status]').waitFor();
  await input.press('ArrowDown');
  await input.press('Enter');
  await input.fill(l.query);
  await shown(page.locator('#search-results [role=option]').first());
  await accessible(page, `${l.lang} search`);
  await input.fill('exec');
  await input.press('ArrowDown');
  await input.press('ArrowUp');
  await input.press('Enter');
  await page.waitForURL(/#/);
  await gone(page.locator('#search-modal'));

  // A graph flips, fills the screen and gives it back.
  const figure = page.locator('figure', { has: page.locator('#ecosystem-graph') });
  await figure.locator('[data-flip]').click();
  await figure.locator('[data-flip]').click();
  await figure.locator('[data-maximize]').click();
  await page.waitForFunction(() => document.getElementById('ecosystem-graph').clientWidth > 1100);
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.getElementById('ecosystem-graph').clientWidth < 1100);
  await page.keyboard.press('Escape');

  // A bar leads to its kind.
  const box = await page.locator('[data-chart]').boundingBox();
  await page.locator('[data-chart]').scrollIntoViewIfNeeded();
  await page.route('**/kind/**', (route) => route.abort('aborted')); // leaving would drop the coverage
  const kind = page.waitForRequest((r) => r.isNavigationRequest() && r.url().includes('/kind/'));
  await page.locator('[data-chart]').click({ position: { x: box.width / 2, y: 40 } });
  assert.ok((await kind).url().startsWith(`${env.base}${l.prefix}kind/`));
  await view.close(`${l.lang} landing`);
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
      guard: labs.guard,
      reactions: (x) => labs.reactions(x).map((e) => e.verdict),
      audit: (x) => labs.audit(x).map(([action]) => action),
      doors: labs.doors,
      plugin: labs.plugin,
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
  assert.ok(tiles.length > 20, `only ${tiles.length} tiles`);
  // The whole box of a tile is the target, not only its title.
  const tile = page.locator('#what [data-tile]').first();
  await tile.scrollIntoViewIfNeeded();
  const box = await tile.boundingBox();
  const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y).closest('a')?.pathname, [box.x + 12, box.y + box.height - 12]);
  assert.equal(hit, tiles.find((t) => t.includes('/topics/read-only-discovery/')));

  await view.visit(`${l.prefix}topics/`);
  const list = await page.$$eval('main ul a', (all) => all.map((a) => a.href));
  for (const path of tiles) assert.ok(path.endsWith('/c/') || list.some((h) => h.endsWith(path)), `${path} is not in the list`);
  await accessible(page, `${l.lang} topics`);
  for (const url of list) {
    await view.visit(url.slice(env.base.length));
    const facts = await page.evaluate(() => ({
      words: document.querySelector('article').innerText.split(/\s+/).length,
      sections: document.querySelectorAll('article .paper').length,
      article: JSON.parse(document.querySelector('script[type="application/ld+json"]').textContent)['@graph'].some((g) => g['@type'] === 'TechArticle'),
      marks: /\[@|\]\((topic|src):/.test(document.body.innerText),
    }));
    assert.ok(facts.words > 300 && facts.sections >= 4 && facts.article && !facts.marks, `${url}: ${JSON.stringify(facts)}`);
    await accessible(page, url);
  }
  if (env.shots) await page.screenshot({ path: join(env.shots, `topic-${l.lang}-desktop.png`), fullPage: true });
  await view.close(`${l.lang} topics`);
}

/** Every lab does what it says. The list of topics says where each one is. */
async function labs(browser, l, env) {
  const view = await open(browser, { viewport: { width: 1280, height: 900 }, locale: l.lang, reducedMotion: 'reduce' }, env);
  const { page } = view;
  await view.visit(`${l.prefix}topics/`);
  const listed = await page.$$eval('[data-has-lab]', (all) => all.map((a) => [a.dataset.hasLab, a.href]));
  const at = new Map(listed.reverse().map(([name, url]) => [name, url.slice(env.base.length)]));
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

const says = (page, selector, wanted) => page.waitForFunction(
  ([at, text]) => document.querySelector(at)?.innerText.replace(/[\s\u00a0]/g, '').includes(text),
  [selector, wanted], { timeout: 5000 });
const green = (page, at) => page.waitForFunction((s) => document.querySelector(s).className.includes('success'), at, { timeout: 5000 });
const red = (page, at) => page.waitForFunction((s) => document.querySelector(s).className.includes('danger'), at, { timeout: 5000 });

/** What a reader does in each lab. */
const LABS = {
  async recipes(page) {
    await says(page, '[data-count]', '3');
    await page.locator('#lab-text').fill('one:\ntwo x:\nthree y="1":\n');
    await says(page, '[data-count]', '2');
    await page.locator('#lab-text').fill('');
    await says(page, '[data-count]', '0');
  },
  async calls(page) {
    await page.locator('#lab-id').selectOption('local-root-just-build');
    await page.locator('#lab-args').fill('--release  -v');
    await says(page, '[data-call=cli]', 'invokelocal-root-just-build--release-v');
    await says(page, '[data-call=mcp]', '"weapon_invoke"');
    await says(page, '[data-call=http]', '"args":["--release","-v"]');
  },
  async permission(page, view, path) {
    await red(page, '[data-answer]');
    await page.locator('#lab-read_only').selectOption('true');
    await green(page, '[data-answer]');
    await page.locator('#lab-read_only').selectOption('');
    await page.locator('#lab [type=checkbox]').check();
    await green(page, '[data-answer]');
    // The setting is in the address, and a reload keeps it.
    await page.waitForFunction(() => location.search === '?allowed=true');
    await view.visit(`${path}?allowed=true`);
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
  async guard(page) {
    await says(page, '[data-ran]', '25');
    await page.locator('#lab-limit').fill('60');
    await says(page, '[data-ran]', '60');
    await page.locator('#lab-fanout').fill('20');
    await says(page, '[data-cascade]', (168421).toLocaleString(await page.getAttribute('html', 'lang')).replace(/\s/g, ''));
  },
  async audit(page) {
    for (const [name, lines] of [['invoke', 1], ['script', 2], ['exec_bad', 2], ['exec_ok', 3]]) {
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
    await green(page, '[data-door=sh]');
    await red(page, '[data-door=exec]');
    await page.locator('#lab [type=checkbox]').last().check();
    await green(page, '[data-door=exec]');
  },
  async plugin(page) {
    await green(page, '[data-answer]');
    await says(page, '[data-answer]', 'plugin-acme-lint');
    await page.locator('#lab-abi').fill('2');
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
  await accessible(page, `${l.lang} table`);
  if (env.shots) await page.screenshot({ path: join(env.shots, `list-${l.lang}-desktop.png`), fullPage: true });
  await view.close(`${l.lang} table`);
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

/** What only a small touch screen shows, and the switch of language. */
async function phone(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang }, env);
  const { page } = view;
  await view.visit(`${l.prefix}c/local-root-just-verify/`);
  await accessible(page, `${l.lang} capability`);
  if (env.shots) await page.screenshot({ path: join(env.shots, `capability-${l.lang}-phone.png`), fullPage: true });
  await view.visit(l.prefix);
  await drawn(page);
  assert.ok(await overflow(page) <= 0, 'the drawn landing scrolls sideways');
  await page.evaluate(() => scrollTo(0, 0));
  if (env.shots) await page.screenshot({ path: join(env.shots, `landing-${l.lang}-phone.png`), fullPage: true });
  await page.locator('[data-collapse-toggle]').click();
  await shown(page.locator('#mega-button'));

  // The switch leads to the same page in the other language and is remembered.
  await view.visit(`${l.prefix}c/mcp-algoglyph/`);
  await page.locator('[data-language-switch]').click();
  await page.waitForURL(`${env.base}${l.otherPrefix}c/mcp-algoglyph/`);
  assert.equal(await page.getAttribute('html', 'lang'), l.other);
  assert.equal(await page.evaluate(() => localStorage.getItem('language')), l.other);
  await view.close(`${l.lang} phone`);
}

/** An unknown address answers in both languages; an old one leads on. */
async function old(browser, env) {
  const context = await browser.newContext();
  if (env.prepare) await env.prepare(context, []);
  const page = await context.newPage();
  const answer = await page.goto(`${env.base}no-such-page/`);
  assert.equal(answer.status(), 404);
  assert.equal(await page.locator('section[lang=cs], section[lang=en]').count(), 2);
  await page.goto(`${env.base}c/mcp-algoglyph.html`);
  await page.waitForURL(`${env.base}c/mcp-algoglyph/`);
  await context.close();
}

/** Run everything; the parts are independent, so each language's run side by side. */
export async function suite(browser, env) {
  const parts = [['old addresses', () => old(browser, env)]];
  for (const l of LANGS) {
    for (const part of [topics, labs, crawl, landing, phone, table]) parts.push([`${l.lang} ${part.name}`, () => part(browser, l, env)]);
  }
  if (env.only?.length) parts.splice(0, parts.length, ...parts.filter(([name]) => env.only.includes(name)));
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
        console.error(`  FAIL  ${name}: ${e.message}`);
      }
    }
  };
  await Promise.all([worker(), worker(), worker(), worker()]);
  if (failed.length) throw new Error(`${failed.length} failed: ${failed.join(', ')}`);
}

/** A bundled Chromium, or the system's Chrome where this OS has none. */
export async function launch(chromium) {
  for (const options of [{}, { channel: 'chrome' }]) {
    try { return await chromium.launch(options); } catch (e) { console.error(`  --    ${e.message.split('\n')[0]}`); }
  }
  throw new Error('no Chromium: run node node_modules/playwright-core/cli.js install chromium-headless-shell');
}
