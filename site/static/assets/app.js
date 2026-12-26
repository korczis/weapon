/*
 * The site's behaviour, as Alpine components. Loaded before Alpine, which then finds them.
 * Flowbite drives the modal, dropdowns, tabs, accordion and menu; charts and graphs load
 * their libraries when they near the viewport. No text lives here: it is in the page.
 */
(function () {
  'use strict';

  const base = document.currentScript.src.replace(/app\.js.*$/, '');
  const root = document.documentElement;
  const isDark = () => root.classList.contains('dark');
  const scripts = {};

  function script(name) {
    scripts[name] = scripts[name] || new Promise((resolve, reject) => {
      const tag = document.createElement('script');
      tag.src = base + name;
      tag.onload = resolve;
      tag.onerror = reject;
      document.head.append(tag);
    });
    return scripts[name];
  }

  // Draw when the box nears the viewport, and again whenever the theme changes after that.
  function whenSeen(box, draw) {
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      draw();
      addEventListener('theme', draw);
    }, { rootMargin: '200px' });
    seen.observe(box);
  }

  const theme = () => ({
    toggle() {
      root.classList.toggle('dark');
      localStorage.setItem('color-theme', isDark() ? 'dark' : 'light');
      dispatchEvent(new Event('theme'));
    },
  });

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

  const copier = () => ({
    done: false,
    async copy(id) {
      await navigator.clipboard.writeText(document.getElementById(id).textContent);
      this.done = true;
      setTimeout(() => { this.done = false; }, 2000);
    },
  });

  const plain = (text) => text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '');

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
      const words = plain(this.query).split(/\s+/);
      return this.rows
        .filter((r) => words.every((w) => plain(r.name + ' ' + r.kind + ' ' + r.about).includes(w)))
        .slice(0, 12);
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
        && plain(this.q).split(/\s+/).every((w) => plain(row.dataset.text).includes(w));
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
    sort: '',
    down: false,
    page: 1,
    found: 0,
    init() {
      const state = new URLSearchParams(location.search);
      this.q = state.get('q') || '';
      this.kinds = state.getAll('kind');
      this.sort = state.get('sort') || '';
      this.down = state.has('down');
      this.rows = [...this.$refs.rows.children];
      this.$watch('q', () => this.first());
      this.$watch('kinds', () => this.first());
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
      this.q = '';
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
      const words = plain(this.q).split(/\s+/);
      const rows = this.rows.filter((r) => (!this.kinds.length || this.kinds.includes(r.dataset.kindId))
        && words.every((w) => plain(r.dataset.text).includes(w)));
      const key = (r) => (this.sort === 'danger' ? String(RISK.indexOf(r.dataset.danger)) : r.dataset[this.sort]);
      if (this.sort) rows.sort((a, b) => key(a).localeCompare(key(b), root.lang) * (this.down ? -1 : 1));
      this.found = rows.length;
      this.$refs.rows.replaceChildren(...rows.slice((this.page - 1) * SIZE, this.page * SIZE));
      const state = new URLSearchParams();
      if (this.q) state.set('q', this.q);
      this.kinds.forEach((k) => state.append('kind', k));
      if (this.sort) state.set('sort', this.sort);
      if (this.down) state.set('down', '');
      history.replaceState(null, '', location.pathname + (state.size ? '?' + state : ''));
    },
  });

  const token = (name) => getComputedStyle(root).getPropertyValue('--color-' + name).trim();

  const chart = () => ({
    init() {
      whenSeen(this.$refs.box, () => this.draw());
    },
    async draw() {
      await script('vendor/echarts.min.js');
      const links = [...this.$root.querySelectorAll('[data-kind-count]')];
      const ink = getComputedStyle(this.$root.querySelector('h3')).color;
      const view = window.echarts.getInstanceByDom(this.$refs.box) || window.echarts.init(this.$refs.box);
      new ResizeObserver(() => view.resize()).observe(this.$refs.box);
      view.off('click');
      view.on('click', (e) => { location.href = links[e.dataIndex].href; });
      view.setOption({
        animation: !matchMedia('(prefers-reduced-motion: reduce)').matches,
        color: [token('brand')],
        textStyle: { fontFamily: getComputedStyle(document.body).fontFamily },
        grid: { left: 0, right: 40, top: 0, bottom: 0, containLabel: true },
        xAxis: { type: 'value', show: false },
        yAxis: {
          type: 'category', inverse: true, axisLine: { show: false }, axisTick: { show: false },
          axisLabel: { color: ink, fontSize: 14 },
          data: links.map((a) => a.firstElementChild.textContent),
        },
        series: [{
          type: 'bar', barWidth: '55%',
          label: { show: true, position: 'right', color: ink, fontSize: 14 },
          data: links.map((a) => Number(a.dataset.kindCount)),
        }],
      });
    },
  });

  const graph = () => ({
    dir: '',
    full: false,
    init() {
      this.data = JSON.parse(this.$root.querySelector('[data-graph]').textContent);
      whenSeen(this.$refs.box, () => this.draw());
    },
    async draw() {
      await Promise.all(['vendor/cytoscape.min.js', 'vendor/elk.bundled.js', 'graph.js'].map(script));
      const box = this.$refs.box;
      window.weaponGraph.render(window.ELK, window.cytoscape, box, this.data, {
        dir: this.dir,
        full: this.full,
      });
    },
    flip() {
      this.dir = this.dir === 'DOWN' ? 'RIGHT' : 'DOWN';
      this.draw();
    },
    maximize() {
      this.full = !this.full;
      this.$nextTick(() => this.draw());
    },
    restore() {
      if (this.full) this.maximize();
    },
  });

  document.addEventListener('alpine:init', () => {
    Object.entries({ theme, language, copier, search, gate, registry, table, chart, graph })
      .forEach(([name, component]) => window.Alpine.data(name, component));
  });
})();
