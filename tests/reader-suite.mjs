// What a reader does besides clicking the right thing: types at once, uses only the keyboard, comes
// by a deep link, changes the language half way, reads a graph on a phone. Each part here failed on
// the site of December 2026.

import assert from 'node:assert/strict';
import { accessible, open, PHONE, WAIT } from './site-suite.mjs';

const DESK = { viewport: { width: 1280, height: 900 }, reducedMotion: 'reduce', colorScheme: 'light' };
const focus = (page) => page.evaluate(() => document.activeElement.id);
const until = (page, what, arg) => page.waitForFunction(what, arg, { timeout: WAIT });

/** The search has the focus however it is opened, keeps it, gives it back, and says when it fails. */
async function finding(browser, l, env) {
  const view = await open(browser, { ...DESK, locale: l.lang }, env);
  const { page } = view;
  await view.visit(l.prefix);
  const button = page.locator('[data-modal-toggle=search-modal]');
  const input = page.locator('#search-input');
  let broken = true;
  await page.route('**/data/search.*.json', (route) => (broken ? route.fulfill({ status: 200, body: 'no index' }) : route.fallback()));
  await button.click();
  await page.keyboard.type('nmap');
  assert.equal(await input.inputValue(), 'nmap', 'what is typed after a click goes into the field');
  const again = page.locator('[data-search-retry]');
  await again.waitFor({ timeout: WAIT });
  assert.deepEqual(await input.evaluate((el) => [el.getAttribute('aria-expanded'), el.hasAttribute('aria-activedescendant')]), ['false', false]);
  broken = false;
  await again.focus();
  await page.keyboard.press('Enter');
  assert.equal(await focus(page), 'search-input', 'trying again keeps the focus');
  await page.locator('#hit-0').waitFor({ timeout: WAIT });
  await again.waitFor({ state: 'hidden', timeout: WAIT });

  assert.equal(await input.getAttribute('aria-activedescendant'), 'hit-0');
  for (const key of ['Tab', 'Tab', 'Shift+Tab', 'Shift+Tab', 'Shift+Tab', 'text', 'Shift+Tab', 'text', 'Tab']) {
    if (key === 'text') await page.locator('#search-modal p').last().click();
    else await page.keyboard.press(key);
    assert.ok(await page.evaluate(() => document.getElementById('search-modal').contains(document.activeElement)), `${key} leaves the open search`);
  }
  for (const [words, url] of [['openapi', '/openapi.json'], ['http api', `/weapon/${l.prefix}api/`], ['licen', '/LICENSE'], ['arsenal', `/weapon/${l.prefix}topics/local-arsenal/`], ['@contact', `/weapon/${l.prefix}services/#contact`]]) {
    const rows = await page.evaluate(async (index) => (await fetch(index)).json(), `${env.base}data/search.${l.lang}.json`);
    const found = rows.filter((r) => r.url.endsWith(url));
    assert.equal(found.length, 1, `${words}: one entry leads to ${url}`);
    if (words.startsWith('@')) continue;
    await input.fill(words);
    await page.locator('[role=option]', { hasText: found[0].name }).first().waitFor({ timeout: WAIT });
  }
  await accessible(page, 'open search');
  await page.keyboard.press('Escape');
  await until(page, () => document.activeElement.dataset.modalToggle === 'search-modal');

  // Opened and used by keys only.
  await page.keyboard.press('Enter');
  await until(page, () => document.activeElement.id === 'search-input');
  await page.keyboard.press('Escape');

  // Over a full-screen graph the search has the keys, and a section chosen in it is seen.
  const box = page.locator('#tools-graph');
  await box.scrollIntoViewIfNeeded();
  await until(page, () => document.getElementById('tools-graph')._cy);
  await page.locator('figure', { has: box }).locator('[data-maximize]').click();
  const full = () => page.evaluate(() => document.documentElement.classList.contains('overflow-hidden'));
  const closed = () => page.locator('#search-modal').waitFor({ state: 'hidden', timeout: WAIT });
  await page.keyboard.press('Control+k');
  await until(page, () => document.activeElement.id === 'search-input');
  await page.keyboard.press('Tab');
  assert.equal(await page.evaluate(() => document.activeElement.dataset.modalHide), 'search-modal', 'Tab goes on in the search');
  await page.keyboard.press('Escape');
  await closed();
  assert.ok(await full(), 'one Escape closes one layer');
  await page.keyboard.press('Control+k');
  await until(page, () => document.activeElement.id === 'search-input');
  const sections = await page.evaluate(async (index) => (await (await fetch(index)).json()).filter((r) => r.url.startsWith(location.pathname + '#')), `${env.base}data/search.${l.lang}.json`);
  await input.fill(sections[0].name);
  await page.locator('#hit-0', { hasText: sections[0].name }).waitFor({ timeout: WAIT });
  await page.keyboard.press('Enter');
  await closed();
  await until(page, () => !document.documentElement.classList.contains('overflow-hidden'));
  await arrived(page, 'chosen in the search');
  // It is held although a key has chosen it.
  await page.evaluate(() => { document.documentElement.style.overflowAnchor = 'none'; document.querySelector('main').style.paddingTop = '400px'; });
  await arrived(page, 'chosen by a key');
  await view.close('finding');
}

/** Where a section is, once nothing moves any more: its top is under the bar and in the window. */
async function arrived(page, what) {
  let last;
  for (let same = 0; same < 6;) {
    const top = await page.evaluate(() => Math.round(document.getElementById(location.hash.slice(1)).getBoundingClientRect().top));
    same = top === last ? same + 1 : 0;
    last = top;
    await page.waitForTimeout(150);
  }
  const [low, high] = await page.evaluate(() => [document.querySelector('header nav').getBoundingClientRect().bottom - 1, innerHeight / 3]);
  assert.ok(last >= low && last <= high, `${what}: the section is at ${last}, not between ${low} and ${high}`);
}

/** A deep link, and a choice in the menu, end at their section with nothing over it. */
async function arriving(browser, l, env) {
  for (const [device, options] of [['desk', DESK], ['phone', { ...PHONE, reducedMotion: 'reduce', colorScheme: 'light' }]]) {
    const view = await open(browser, { ...options, locale: l.lang }, env);
    const { page } = view;
    for (const path of ['use-cases/scope-gated-recon/#references', 'topics/rhai-editor/#references', '#gate', '#start']) {
      await view.visit(l.prefix + path);
      await arrived(page, `${device} ${path}`);
    }
    // The reader takes over: nothing pulls the page back.
    await view.visit(`${l.prefix}topics/rhai-editor/#references`);
    await arrived(page, device);
    await page.keyboard.press('Home');
    await until(page, () => scrollY < 50);
    await page.evaluate(() => { document.querySelector('main').style.paddingTop = '300px'; });
    await page.waitForTimeout(300);
    assert.ok(await page.evaluate(() => scrollY < 50), 'the page is not pulled back');

    // So does the Back button, which sends the page no key.
    await view.visit(l.prefix);
    await page.evaluate(() => { location.hash = 'start'; document.querySelector('a[href$="#start"]').click(); });
    await arrived(page, `${device} before Back`);
    await page.evaluate(() => { history.back(); });
    await until(page, () => location.hash === '' && scrollY < 50);
    await page.evaluate(() => { document.querySelector('main').style.paddingTop = '300px'; });
    await page.waitForTimeout(300);
    assert.ok(await page.evaluate(() => scrollY < 50), 'Back is not undone');
    // A click for another tab, and an address that is none, move nothing.
    await page.evaluate(() => {
      addEventListener('click', (event) => event.preventDefault(), { once: true });
      document.querySelector('a[href$="#start"]').dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ctrlKey: true }));
      document.querySelector('main').style.paddingTop = '0px';
    });
    await page.waitForTimeout(300);
    assert.ok(await page.evaluate(() => scrollY < 50), 'a click for another tab moves this one');
    await view.visit(`${l.prefix}topics/rhai-editor/#%E0`);

    await view.visit(l.prefix);
    if (device === 'phone') await page.locator('[data-collapse-toggle=site-menu]').click();
    await page.locator('#mega-button').click();
    await page.locator('#mega-menu a[href$="#start"]').click();
    await page.locator('#mega-menu').waitFor({ state: 'hidden', timeout: WAIT });
    if (device === 'phone') await page.locator('#site-menu').waitFor({ state: 'hidden', timeout: WAIT });
    await arrived(page, `${device} by the menu`);
    await view.close(`arriving ${device}`);
  }
}

/** The other language opens where the reader is, and a page of the table is an address. */
async function keeping(browser, l, env) {
  const view = await open(browser, { ...DESK, locale: l.lang }, env);
  const { page } = view;
  for (const path of ['c/?q=just&kind=recipe', 'topics/scoped-recon/?rate=5000#references']) {
    await view.visit(l.prefix + path);
    // Once without going there: the counts of a page are lost when another one loads.
    await page.evaluate(() => addEventListener('click', (event) => event.preventDefault(), { once: true }));
    await page.locator('[data-language-switch]').click();
    assert.equal(await page.locator('[data-language-switch]').evaluate((a) => a.href), env.base + l.otherPrefix + path);
    await view.leave();
    await page.locator('[data-language-switch]').click();
    await page.waitForURL(env.base + l.otherPrefix + path, { timeout: WAIT });
    await until(page, () => window.Alpine?.version);
  }
  await view.visit(`${l.prefix}c/?page=2`);
  const names = () => page.locator('tbody tr th').allInnerTexts();
  const second = await names();
  await view.visit(`${l.prefix}c/`);
  assert.notDeepEqual(await names(), second);
  await view.visit(`${l.prefix}c/?page=999`);
  assert.ok((await names()).length > 0, 'a page past the end is the last one');
  assert.ok(Number(new URL(page.url()).searchParams.get('page')) > 1);
  await view.visit(`${l.prefix}c/?sort=x`);
  assert.equal((await names()).length, 10, 'a sort that does not exist is none');

  await view.visit(`${l.prefix}topics/scoped-recon/`);
  const refused = page.locator('[data-answer] :visible', { hasText: l.lang === 'cs' ? 'nebo číslo nelze' : 'or a number cannot' });
  for (const [field, value] of [['rate', '-5'], ['rate', ''], ['ports', '-3']]) {
    const input = page.locator(`#lab-${field}`);
    // The page fills the field after its load; a value read before that would be put back empty.
    await until(page, (id) => document.getElementById(id).value !== '', `lab-${field}`);
    const before = await input.inputValue();
    await input.fill(value);
    await refused.first().waitFor({ timeout: WAIT });
    await input.fill(before);
    await refused.first().waitFor({ state: 'hidden', timeout: WAIT });
  }
  // A number that cannot be read stays one in the address.
  await page.locator('#lab-rate').fill('');
  await until(page, () => new URLSearchParams(location.search).get('rate') === '');
  await view.leave();
  await page.reload();
  await refused.first().waitFor({ timeout: WAIT });
  await view.close('keeping');
}

/** The tabs of the landing are one Tab stop, and the arrow keys choose among them. */
async function tabbing(browser, l, env) {
  const view = await open(browser, { ...DESK, locale: l.lang }, env);
  const { page } = view;
  await view.visit(l.prefix);
  const ids = await page.$$eval('#surfaces [role=tab]', (all) => all.map((t) => t.id));
  await page.locator(`#${ids[0]}`).focus();
  for (const [key, at] of [['ArrowRight', 1], ['ArrowLeft', 0], ['ArrowLeft', ids.length - 1], ['Home', 0], ['End', ids.length - 1], ['a', ids.length - 1], ['Alt+Home', ids.length - 1]]) {
    await page.keyboard.press(key);
    assert.equal(await focus(page), ids[at], key);
    const state = await page.$$eval('#surfaces [role=tab]', (all) => all.map((t) => [t.tabIndex, t.getAttribute('aria-selected')].join()));
    assert.deepEqual(state, ids.map((_, i) => (i === at ? '0,true' : '-1,false')), key);
  }
  await view.close('tabbing');
}

/** Every graph can be read on a phone, says only what its nodes do, and keeps the keyboard inside. */
async function reading(browser, l, env) {
  const view = await open(browser, { ...PHONE, locale: l.lang, reducedMotion: 'reduce', colorScheme: 'light' }, env);
  const { page } = view;
  const warned = [];
  page.on('console', (m) => { if (m.type() === 'warning') warned.push(m.text()); });
  await view.visit(l.prefix + 'use-cases/');
  const cases = await page.$$eval('main ul li a.case', (all) => all.map((a) => a.pathname));
  const small = [];
  for (const path of [`/weapon/${l.prefix}`, ...cases]) {
    await view.visit(path.replace('/weapon/', ''));
    for (const figure of await page.locator('figure[x-data=graph]').all()) {
      const box = figure.locator('[role=application]');
      await box.scrollIntoViewIfNeeded();
      const id = await box.getAttribute('id');
      await until(page, (at) => document.getElementById(at)._cy, id).catch((e) => { throw new Error(`${path}: ${id} is never drawn`, { cause: e }); });
      const seen = await box.evaluate((el) => {
        return { size: el._cy.zoom() * el._cy.nodes()[0].data('font'), linked: el._cy.nodes().some((n) => n.data('href')) };
      });
      if (seen.size < 9.5) small.push(`${path}: ${seen.size.toFixed(1)} px`);
      const help = await page.locator(`#${await box.getAttribute('aria-describedby')}`).innerText();
      assert.equal(/opens the page|otevřete stránku/.test(help), seen.linked, `${path}: ${help}`);
    }
  }
  assert.deepEqual(small, [], 'labels too small to read');
  assert.deepEqual(warned, [], 'warnings of the drawing');
  await view.close('reading');

  const desk = await open(browser, { ...DESK, locale: l.lang }, env);
  await desk.visit(l.prefix);
  const figure = desk.page.locator('figure', { has: desk.page.locator('#tools-graph') });
  await desk.page.locator('#tools-graph').scrollIntoViewIfNeeded();
  await until(desk.page, () => document.getElementById('tools-graph')._cy);
  await figure.locator('[data-maximize]').click();
  assert.equal(await desk.page.evaluate(() => getComputedStyle(document.documentElement).overflowY), 'hidden');
  for (let i = 0; i < 30; i++) {
    await desk.page.keyboard.press(i < 15 ? 'Tab' : 'Shift+Tab');
    assert.ok(await figure.evaluate((el) => el.contains(document.activeElement)), `stop ${i} is behind the full screen`);
  }
  await desk.page.keyboard.press('Escape');
  await until(desk.page, () => getComputedStyle(document.documentElement).overflowY !== 'hidden');
  await until(desk.page, () => !document.getElementById('tools-graph')._full);
  const node = await desk.page.evaluate(() => {
    const box = document.getElementById('tools-graph');
    box.scrollIntoView({ block: 'center', behavior: 'instant' });
    const { x, y } = box._cy.nodes().filter((n) => n.data('href')).first().renderedPosition();
    const at = box.getBoundingClientRect();
    return [at.x + x, at.y + y, at.x + 2, at.y + 2];
  });
  await desk.page.mouse.move(node[0], node[1]);
  await until(desk.page, () => document.getElementById('tools-graph').style.cursor === 'pointer');
  await desk.page.mouse.move(node[2], node[3]);
  await until(desk.page, () => document.getElementById('tools-graph').style.cursor === '');
  await desk.close('reading at the desk');
}

export const readers = [finding, arriving, keeping, tabbing, reading];
