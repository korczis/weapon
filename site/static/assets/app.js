/*
 * The site's behaviour, as Alpine components. Loaded before Alpine, which then finds them.
 * Flowbite drives the modal, dropdowns, tabs, accordion and menu; charts and graphs load
 * their libraries when they near the viewport. No text lives here: it is in the page.
 */
(function () {
  'use strict';

  const base = document.currentScript.src.replace(/app\.js.*$/, '');
  const root = document.documentElement;
  const { isDark, kept, keep, stay } = window.weaponParts;

  // The reader's choice is remembered; without one, the browser's language is offered.
  const language = () => ({
    chosen: kept('language'),
    offered(lang) {
      return !this.chosen && navigator.language.slice(0, 2) === lang;
    },
    choose(lang) {
      this.chosen = lang;
      keep('language', lang);
    },
    /** The other language opens at the same place: its filter, its settings, its section. */
    carry(link) {
      link.search = location.search;
      link.hash = location.hash;
    },
  });

  /** A block of code: it is copied, and wrapped when its lines are cut. */
  const code = () => ({
    waits: null,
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

  // The search can lie over a full-screen graph. A key belongs to what lay on top when it was pressed,
  // also when that is closed before the key has reached everybody.
  let covered = false;
  addEventListener('keydown', () => {
    covered = document.getElementById('search-modal')?.classList.contains('hidden') === false;
  }, true);

  const search = (index) => ({
    from: null,
    query: '',
    at: 0,
    rows: [],
    ready: false,
    failed: false,
    busy: false,
    open: false,
    init() {
      // However it is opened, the field has the focus; closed, it goes back to where it was.
      new MutationObserver(() => {
        const open = !this.$root.classList.contains('hidden');
        if (open === this.open) return;
        this.open = open;
        if (open) this.from = document.activeElement;
        (open ? document.getElementById('search-input') : this.from).focus({ preventScroll: true });
      }).observe(this.$root, { attributeFilter: ['class'] });
    },
    async load() {
      if (this.ready || this.busy) return;
      this.busy = true;
      this.failed = false;
      try {
        this.rows = await (await fetch(index)).json();
        this.ready = true;
      } catch {
        this.failed = true; // the page says so and offers to try again
      }
      this.busy = false;
    },
    // The button goes away, so the focus goes to the field first.
    retry() {
      document.getElementById('search-input').focus();
      this.load();
    },
    get hits() {
      // The last part of the address is English in both languages, and so are many terms people type.
      const text = (r) => [r.name, r.kind, r.about, r.url.split('/').filter(Boolean).at(-1)].join(' ');
      return this.rows.filter((r) => matches(this.query, text(r))).slice(0, 12);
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
      land(hit.url);
    },
    shortcut(event) {
      if (this.open) stay(this.$root, event);
      if (event.key.toLowerCase() !== 'k' || !(event.ctrlKey || event.metaKey)) return;
      event.preventDefault();
      window.FlowbiteInstances.getInstance('Modal', 'search-modal').show();
    },
  });

  // crates/weapon-core/src/config.rs exec_allowed, then the caller's token.
  const gate = () => ({
    on: false,
    token: '',
    sent: '',
    make() {
      const bytes = crypto.getRandomValues(new Uint8Array(16));
      this.token = [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');
    },
    get answer() {
      if (!this.on) return 'off';
      if (!this.token) return 'unset';
      if ([...this.token].length < 32) return 'short';
      return this.sent === this.token ? 'ok' : 'wrong';
    },
    // The server asks in this order and stops at the first that fails.
    step(at) {
      const failed = { off: 1, unset: 2, short: 2, wrong: 3, ok: 4 }[this.answer];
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
    rows: [],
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
      this.down = state.has('down');
      this.page = Math.max(1, Math.trunc(state.get('page')) || 1);
      this.rows = [...this.$refs.rows.children];
      const sort = state.get('sort');
      this.sort = Object.hasOwn(this.rows[0].dataset, sort) ? sort : ''; // an address can say anything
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
      this.page = Math.min(this.page, this.pages || 1);
      this.$refs.rows.replaceChildren(...rows.slice((this.page - 1) * SIZE, this.page * SIZE));
      const state = new URLSearchParams();
      if (this.q) state.set('q', this.q);
      this.kinds.forEach((k) => state.append('kind', k));
      if (this.state) state.set('state', this.state);
      if (this.sort) state.set('sort', this.sort);
      if (this.down) state.set('down', '');
      if (this.page > 1) state.set('page', this.page);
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
        files: ['vendor/cytoscape.min.js', 'vendor/elk.bundled.js', 'graph.js'].map((name) => base + name),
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
    // The text of a figure that has no picture for a print.
    write() {
      const text = this.$root.querySelector('details');
      const plain = !this.$root.querySelector('.drawn');
      text.toggleAttribute('data-printed', plain);
      if (plain) text.open = true;
    },
    // A search that lies over the figure has the keys.
    covered: () => covered,
  });

  // A print that did not start here has no time to draw: it gets the light ink, the figures that
  // are drawn, and the text of the others.
  let dimmed = false;
  addEventListener('beforeprint', () => {
    dimmed = isDark();
    root.classList.remove('dark');
    for (const figure of figures) figure.write();
  });
  addEventListener('afterprint', () => { if (dimmed) root.classList.add('dark'); });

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

  // A figure or the editor above a section takes its height only when it is drawn, after the jump
  // to that section. So the section is kept in its place until the reader does something.
  let holds;
  let held;
  let until;
  const release = () => holds?.disconnect();
  // Before anybody else: the same key may choose the next section.
  ['wheel', 'touchstart', 'pointerdown', 'keydown'].forEach((type) => addEventListener(type, release, { passive: true, capture: true }));
  // Back and Forward come without a key or a pointer on the page.
  addEventListener('popstate', () => { if (location.hash !== held) release(); });
  const section = (hash) => {
    try {
      return document.getElementById(decodeURIComponent(hash.slice(1)));
    } catch {
      return null; // no address of ours
    }
  };
  /** Whether an address is a section of this page; if so, it stays where the jump puts it. */
  function land(url) {
    const { origin, pathname, hash } = new URL(url, location.href);
    const target = section(hash);
    if (origin + pathname !== location.origin + location.pathname || !target) return false;
    release();
    held = hash;
    figures.filter((figure) => figure.full).forEach((figure) => figure.maximize());
    let tall = document.body.offsetHeight;
    holds = new ResizeObserver(() => {
      if (document.body.offsetHeight === tall) return;
      tall = document.body.offsetHeight;
      target.scrollIntoView({ behavior: 'instant' });
    });
    holds.observe(document.body);
    clearTimeout(until);
    until = setTimeout(release, 15000);
    return true;
  }

  /** A choice that stays on the page leaves no menu over the section it leads to. */
  function shut() {
    for (const [name, attribute, close] of [['Dropdown', 'data-dropdown-toggle', 'hide'], ['Collapse', 'data-collapse-toggle', 'collapse']]) {
      document.querySelectorAll(`[${attribute}]`).forEach((button) => window.FlowbiteInstances.getInstance(name, button.getAttribute(attribute))[close]());
    }
  }

  // What Flowbite's tabs leave out: one Tab stop for all of them, and the arrow keys between them.
  function tabs(list) {
    const all = [...list.querySelectorAll('[role=tab]')];
    const only = (chosen) => all.forEach((tab) => { tab.tabIndex = tab === chosen ? 0 : -1; });
    only(all[0]);
    all.forEach((tab) => tab.addEventListener('click', () => only(tab)));
    list.addEventListener('keydown', (event) => {
      const at = all.indexOf(event.target);
      const to = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: -1 }[event.key];
      if (to === undefined || event.ctrlKey || event.metaKey || event.altKey) return;
      event.preventDefault();
      const next = all[(to + all.length) % all.length];
      next.click();
      next.focus();
    });
  }

  document.addEventListener('DOMContentLoaded', () => {
    document.querySelectorAll('[data-dropdown-toggle]').forEach(keyboard);
    document.querySelectorAll('[role=tablist]').forEach(tabs);
    // Back and a reload return to where the reader was, not to the section.
    if (performance.getEntriesByType('navigation')[0].type === 'navigate') land(location.href);
  });
  document.addEventListener('click', (event) => {
    // A click that opens another tab, or that somebody else has answered, leaves this page as it is.
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const link = event.target.closest('a[href]');
    if (link && land(link.href)) shut();
  });

  /** The registers of a service: who answers, and what is left unasked when one is silent. Both stand in the address. */
  const registers = () => ({
    access: '',
    silent: '',
    lost: [],
    init() {
      const state = new URLSearchParams(location.search);
      const all = [...this.$root.querySelectorAll('[data-register]')].map((el) => el.dataset);
      const offered = (name, id) => this.$root.querySelector(`#register-${name} option[value="${CSS.escape(id)}"]`);
      const follow = () => {
        const lost = new Set([this.silent]);
        // Each stands after those it follows from, so one way through the list finds them all.
        for (const { register, after } of all) if (after.split(' ').some((id) => id && lost.has(id))) lost.add(register);
        this.lost = this.silent ? all.filter(({ register }) => register !== this.silent && lost.has(register)).map(({ name }) => name) : [];
      };
      for (const name of ['access', 'silent']) {
        const said = state.get(name) || '';
        if (offered(name, said)) this[name] = said;
        this.$watch(name, (value) => {
          const next = new URLSearchParams(location.search);
          if (value) next.set(name, value);
          else next.delete(name);
          history.replaceState(null, '', location.pathname + (next.size ? '?' + next : '') + location.hash);
          follow();
        });
      }
      follow();
    },
    shows(el) { return !this.access || el.dataset.access === this.access; },
  });

  document.addEventListener('alpine:init', () => {
    Object.entries({ language, code, search, gate, registry, table, suite, graph, paper, registers })
      .forEach(([name, component]) => window.Alpine.data(name, component));
  });
})();
