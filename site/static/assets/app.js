/*
 * The site's behaviour, as Alpine components. Loaded before Alpine, which then finds them.
 * Flowbite drives the modal, dropdowns, tabs, accordion and menu; charts and graphs load
 * their libraries when they near the viewport. No text lives here: it is in the page.
 */
(function () {
  'use strict';

  const base = document.currentScript.src.replace(/app\.js.*$/, '');
  const root = document.documentElement;
  const { isDark } = window.weaponParts;
  const scripts = {};

  function script(name) {
    scripts[name] = scripts[name] || new Promise((resolve, reject) => {
      const tag = document.createElement('script');
      tag.src = base + name;
      tag.onload = resolve;
      tag.onerror = () => {
        delete scripts[name]; // the next one who needs it asks again
        tag.remove();
        reject(new Error(`${name} did not load`));
      };
      document.head.append(tag);
    });
    return scripts[name];
  }

  // The reader's choice is remembered; without one, the browser's language is offered.
  const language = () => ({
    chosen: localStorage.getItem('language'),
    offered(lang) {
      return !this.chosen && navigator.language.slice(0, 2) === lang;
    },
    choose(lang) {
      this.chosen = lang;
      localStorage.setItem('language', lang);
    },
  });

  /** A block of code: it is copied, and wrapped when its lines are cut. */
  const code = () => ({
    ready: true,
    cut: false,
    wrapped: false,
    said: '',
    init() {
      // The width changes with the window, a tab that opens and a font that arrives.
      const seen = new ResizeObserver(() => this.measure());
      [this.$refs.box, this.$refs.text].forEach((el) => seen.observe(el));
    },
    measure() {
      const { box } = this.$refs;
      if (!this.wrapped) this.cut = box.scrollWidth > box.clientWidth;
    },
    async copy() {
      const { text, told } = this.$refs;
      try {
        await navigator.clipboard.writeText(text.textContent);
        this.said = 'copied';
      } catch {
        getSelection().selectAllChildren(text); // the reader's own keys still copy it
        this.said = 'refused';
      }
      told.textContent = this.$root.querySelector(`[data-said=${this.said}]`).textContent;
      clearTimeout(this.waits);
      this.waits = setTimeout(() => { this.said = told.textContent = ''; }, 4000);
    },
  });

  const { matches } = window.weaponShared;

  const search = (index) => ({
    query: '',
    at: 0,
    rows: [],
    ready: false,
    async load() {
      if (this.ready) return;
      this.rows = await (await fetch(index)).json();
      this.ready = true;
    },
    get hits() {
      return this.rows.filter((r) => matches(this.query, r.name + ' ' + r.kind + ' ' + r.about)).slice(0, 12);
    },
    move(by) {
      this.at = (this.at + by + this.hits.length) % (this.hits.length || 1);
      this.$nextTick(() => document.getElementById('hit-' + this.at)?.scrollIntoView({ block: 'nearest' }));
    },
    go() {
      const hit = this.hits[this.at];
      if (!hit) return;
      window.FlowbiteInstances.getInstance('Modal', 'search-modal').hide();
      location.href = hit.url;
    },
    shortcut(event) {
      if (event.key.toLowerCase() !== 'k' || !(event.ctrlKey || event.metaKey)) return;
      event.preventDefault();
      window.FlowbiteInstances.getInstance('Modal', 'search-modal').show();
      document.getElementById('search-input').focus();
    },
  });

  // crates/weapon-core/src/config.rs exec_allowed, then the caller's token.
  const gate = () => ({
    on: false,
    token: '',
    sent: '',
    get answer() {
      if (!this.on) return 'off';
      if (!this.token) return 'unset';
      return this.sent === this.token ? 'ok' : 'wrong';
    },
    // The server asks in this order and stops at the first that fails.
    step(at) {
      const failed = { off: 1, unset: 2, wrong: 3, ok: 4 }[this.answer];
      return at < failed ? 'holds' : at === failed ? 'fails' : 'waits';
    },
  });

  // The register on the landing. The entry chosen stands in the address.
  const registry = () => ({
    q: '',
    kind: '',
    at: '',
    init() {
      const ids = [...this.$refs.rows.querySelectorAll('[data-pick]')].map((a) => a.dataset.pick);
      const asked = new URLSearchParams(location.search).get('cap');
      this.at = ids.includes(asked) ? asked : ids[0];
    },
    shows(row) {
      return (!this.kind || row.dataset.kindId === this.kind)
        && matches(this.q, row.dataset.text);
    },
    get found() { return [...this.$refs.rows.children].some((row) => this.shows(row)); },
    pick(id) {
      this.at = id;
      history.replaceState(null, '', '?cap=' + id + location.hash);
    },
  });

  const SIZE = 10;
  const RISK = ['low', 'medium', 'high'];

  const table = () => ({
    q: '',
    kinds: [],
    state: '',
    sort: '',
    down: false,
    page: 1,
    found: 0,
    init() {
      const state = new URLSearchParams(location.search);
      this.q = state.get('q') || '';
      this.kinds = state.getAll('kind');
      this.state = state.get('state') || '';
      this.sort = state.get('sort') || '';
      this.down = state.has('down');
      this.rows = [...this.$refs.rows.children];
      this.$watch('q', () => this.first());
      this.$watch('kinds', () => this.first());
      this.$watch('state', () => this.first());
      this.$watch('page', () => this.show());
      this.show();
    },
    get pages() { return Math.ceil(this.found / SIZE); },
    get from() { return (this.page - 1) * SIZE + 1; },
    get to() { return Math.min(this.page * SIZE, this.found); },
    first() {
      this.page = 1;
      this.show();
    },
    clear() {
      this.q = this.state = '';
      this.kinds = [];
    },
    by(column) {
      this.down = this.sort === column && !this.down;
      this.sort = column;
      this.first();
    },
    sorted(column) {
      if (this.sort !== column) return 'none';
      return this.down ? 'descending' : 'ascending';
    },
    arrow(column) {
      return { none: '↕', ascending: '↑', descending: '↓' }[this.sorted(column)];
    },
    show() {
      const rows = this.rows.filter((r) => (!this.kinds.length || this.kinds.includes(r.dataset.kindId))
        && (!this.state || r.dataset.state === this.state)
        && matches(this.q, r.dataset.text));
      const key = (r) => (this.sort === 'danger' ? String(RISK.indexOf(r.dataset.danger)) : r.dataset[this.sort]);
      if (this.sort) rows.sort((a, b) => key(a).localeCompare(key(b), root.lang) * (this.down ? -1 : 1));
      this.found = rows.length;
      this.$refs.rows.replaceChildren(...rows.slice((this.page - 1) * SIZE, this.page * SIZE));
      const state = new URLSearchParams();
      if (this.q) state.set('q', this.q);
      this.kinds.forEach((k) => state.append('kind', k));
      if (this.state) state.set('state', this.state);
      if (this.sort) state.set('sort', this.sort);
      if (this.down) state.set('down', '');
      history.replaceState(null, '', location.pathname + (state.size ? '?' + state : ''));
    },
  });

  // The rows of one suite. All stay in the page, so an address with a test in it finds its row: the
  // filter in the address gives way to that.
  const suite = () => ({
    q: '',
    state: '',
    init() {
      const state = new URLSearchParams(location.search);
      this.q = state.get('q') || '';
      this.state = state.get('state') || '';
      const reach = () => {
        const row = document.getElementById(decodeURIComponent(location.hash.slice(1)));
        if (row && !this.shows(row)) this.q = this.state = '';
        this.$nextTick(() => row?.scrollIntoView());
      };
      addEventListener('hashchange', reach);
      this.$watch('q', () => this.keep());
      this.$watch('state', () => this.keep());
      if (location.hash) reach();
    },
    shows(row) {
      return (!this.state || row.dataset.state === this.state)
        && matches(this.q, row.dataset.text);
    },
    get found() { return [...this.$refs.rows.children].some((row) => this.shows(row)); },
    keep() {
      const state = new URLSearchParams();
      if (this.q) state.set('q', this.q);
      if (this.state) state.set('state', this.state);
      history.replaceState(null, '', location.pathname + (state.size ? '?' + state : '') + location.hash);
    },
  });

  // Every figure of the page, drawn on demand: a print needs those the reader never reached.
  const figures = [];

  /** A graph of parts.js in a figure of the site; a print also needs the ones nobody scrolled to. */
  const graph = () => ({
    ...window.weaponParts.graph(),
    init() {
      this.mount(this.$root, {
        box: this.$refs.box,
        data: JSON.parse(this.$root.querySelector('[data-graph]').textContent),
        words: JSON.parse(document.querySelector('[data-graph-words]').textContent),
        load: () => Promise.all(['vendor/cytoscape.min.js', 'vendor/elk.bundled.js', 'graph.js'].map(script)),
      });
      figures.push(this);
    },
    async picture() {
      await this.draw();
      if (!this.drawn) return;
      const image = this.figure.querySelector('.drawn') || new Image();
      image.className = 'drawn';
      image.alt = this.box.getAttribute('aria-label');
      image.src = this.box._cy.png({ full: true, scale: 3 });
      this.box.after(image);
      await image.decode();
    },
  });

  // A paper prints in the light theme with every figure that can be drawn, whatever the screen shows.
  const paper = () => ({
    async print() {
      const dark = isDark();
      root.classList.remove('dark');
      try {
        await Promise.allSettled(figures.map((figure) => figure.picture()));
        window.print();
      } finally {
        root.classList.toggle('dark', dark);
        dispatchEvent(new Event('theme'));
      }
    },
  });

  // What Flowbite's dropdown leaves out: it says whether it is open, Escape closes it and gives
  // the focus back, and it closes when the focus moves on, so it never covers what has it.
  function keyboard(button) {
    const menu = document.getElementById(button.dataset.dropdownToggle);
    const open = () => !menu.classList.contains('hidden');
    const close = () => window.FlowbiteInstances.getInstance('Dropdown', menu.id).hide();
    new MutationObserver(() => button.setAttribute('aria-expanded', open()))
      .observe(menu, { attributeFilter: ['class'] });
    for (const part of [button, menu]) {
      part.addEventListener('keydown', (event) => {
        if (event.key !== 'Escape' || !open()) return;
        close();
        button.focus();
      });
      part.addEventListener('focusout', ({ relatedTarget: next }) => {
        if (next && open() && next !== button && !menu.contains(next)) close();
      });
    }
  }
  document.addEventListener('DOMContentLoaded', () => {
    document.querySelectorAll('[data-dropdown-toggle]').forEach(keyboard);
  });

  document.addEventListener('alpine:init', () => {
    Object.entries({ language, code, search, gate, registry, table, suite, graph, paper })
      .forEach(([name, component]) => window.Alpine.data(name, component));
  });
})();
