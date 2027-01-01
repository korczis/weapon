/*
 * weapon — the parts of a page that the site, the console and the editor have in common: light and
 * dark, a script brought on demand, and a graph in its figure with the controls that move it.
 *
 * It is the first script of every page and runs before the page is drawn, so that a dark page is
 * dark from the start. No text lives here: the page gives the words. graph.js draws; this only
 * decides when, how large and in which direction.
 */
(function () {
  'use strict';

  const root = document.documentElement;
  const isDark = () => root.classList.contains('dark');

  /* ---- What a page remembers ---- */

  /** What the reader chose for every visit. Everything else is of this tab. */
  const CHOICES = ['color-theme', 'language'];
  const room = (name) => (CHOICES.includes(name) ? localStorage : sessionStorage);
  /** What the browser did not take: it may let no page store anything, or have no room left. */
  const held = new Map();
  /** What was kept under a name, otherwise null. */
  function kept(name) {
    if (held.has(name)) return held.get(name);
    try {
      return room(name).getItem(name);
    } catch {
      return null;
    }
  }
  /** Keeps a text, at least as long as the page stands. Without room for it a reload finds the one
      before: an older draft is more than none, and a server says that a token is not of this start. */
  function keep(name, value) {
    try {
      room(name).setItem(name, value);
      held.delete(name);
    } catch {
      held.set(name, value);
    }
  }

  /* ---- Light and dark: as the reader chose, otherwise as the system has it. ---- */

  const chosen = kept('color-theme');
  root.classList.toggle('dark', chosen ? chosen === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches);
  // The button is templates/partials/theme-button.html on every page.
  document.addEventListener('click', (event) => {
    if (!event.target.closest('[data-theme-toggle]')) return;
    root.classList.toggle('dark');
    keep('color-theme', isDark() ? 'dark' : 'light');
    dispatchEvent(new Event('theme'));
  });

  /* ---- A script brought when it is needed ---- */

  const brought = new Map();
  /** Once for each address. One that did not come is forgotten, so that asking again asks the server. */
  function load(src) {
    if (!brought.has(src)) {
      brought.set(src, new Promise((done, fail) => {
        const tag = Object.assign(document.createElement('script'), { src, onload: done });
        tag.onerror = () => {
          brought.delete(src);
          tag.remove();
          fail(new Error(src));
        };
        document.head.append(tag);
      }));
    }
    return brought.get(src);
  }

  /* ---- A graph ---- */

  /** What moves a graph: its name for graph.js, its word and its sign. */
  const MOVES = [['out', 'zoom_out', 'M5 12h14'], ['in', 'zoom_in', 'M12 5v14m-7-7h14'], ['fit', 'fit', 'M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5M9 9h6v6H9z']];
  const FULL = ['fixed', 'inset-0', 'z-50', 'flex', 'flex-col', 'overflow-y-auto'];
  const FRAME = ['flex', 'min-h-64', 'flex-1', 'flex-col'];

  function sign(path) {
    const [svg, line] = ['svg', 'path'].map((tag) => document.createElementNS('http://www.w3.org/2000/svg', tag));
    for (const [name, value] of Object.entries({ class: 'h-5 w-5', fill: 'none', viewBox: '0 0 24 24', 'aria-hidden': 'true' })) svg.setAttribute(name, value);
    for (const [name, value] of Object.entries({ d: path, stroke: 'currentColor', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })) line.setAttribute(name, value);
    svg.append(line);
    return svg;
  }

  function button(look, data, act) {
    const el = Object.assign(document.createElement('button'), { type: 'button', className: look, onclick: act });
    Object.assign(el.dataset, data);
    return el;
  }

  /** Calls `near` once, when the box nears the viewport. */
  function whenSeen(box, near) {
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      near();
    }, { rootMargin: '200px' });
    seen.observe(box);
  }

  /** Tab goes round inside a part that covers the page, and never to what lies behind it. */
  function stay(box, event) {
    if (event.key !== 'Tab') return;
    const all = [...box.querySelectorAll('a[href], button:enabled, input, summary, [tabindex="0"]')]
      .filter((el) => el.checkVisibility());
    const [end, next] = event.shiftKey ? [all[0], all.at(-1)] : [all.at(-1), all[0]];
    const at = document.activeElement; // the box itself takes the focus when its text is clicked
    if (at !== box && at !== end && box.contains(at)) return;
    event.preventDefault();
    next.focus();
  }

  /**
   * What stands where something could not be loaded: a sentence, and a button that calls `retry`.
   * `again` is the word on the button.
   */
  function gap(again, retry) {
    const told = document.createElement('p');
    told.setAttribute('role', 'status');
    const ask = button('btn', { again: '' }, retry);
    ask.textContent = again;
    const el = Object.assign(document.createElement('div'), { hidden: true, className: 'well grid justify-items-start gap-3 p-4' });
    el.dataset.missing = '';
    el.append(told, ask);
    return {
      el,
      say(text) {
        el.hidden = false;
        told.textContent = text;
      },
      /** Takes it away, and answers whether the keyboard stood there and needs another place. */
      leave() {
        const had = el.contains(document.activeElement);
        el.hidden = true;
        told.textContent = '';
        return had;
      },
    };
  }

  /**
   * A graph in its figure. The figure holds a `[data-graph-tools]` for the controls and a
   * `[data-graph-frame]` around the box that is drawn in. The site adds this to an Alpine component,
   * the console uses it as it is.
   */
  const graph = () => ({
    dir: '',
    full: false,
    drawing: null,
    drawn: false,
    // Every field stands here from the start. Alpine writes one that a component does not have into
    // the component around it, so two graphs of one article would share it and only one be drawn.
    ...Object.fromEntries(['figure', 'box', 'data', 'words', 'files', 'moves', 'turn', 'fill',
      'hint', 'frame', 'gap', 'quiet', 'wait', 'width'].map((name) => [name, null])),
    /** Whether something lies over the figure and has the keys. */
    covered: () => false,
    /** `files` are ELK, Cytoscape and graph.js; `words` are those of the site's `ui`. */
    mount(figure, { box, data, words, files }) {
      Object.assign(this, { figure, box, data, words, files });
      this.moves = MOVES.map(([name, word, path]) => {
        const el = button('btn w-11 px-0', { act: name }, () => this.act(name));
        el.setAttribute('aria-label', words[word]);
        el.title = words[word];
        el.append(sign(path));
        return el;
      });
      this.turn = button('btn text-sm', { flip: '' }, () => this.flip());
      this.turn.textContent = words.flip;
      this.fill = button('btn text-sm', { maximize: '' }, () => this.maximize());
      this.hint = Object.assign(document.createElement('p'), { hidden: true, textContent: words.wheel_hint,
        className: 'panel-medium pointer-events-none absolute inset-x-2 top-2 mx-auto w-fit px-3 py-2 text-center text-sm font-semibold text-heading' });
      this.hint.dataset.hint = '';
      figure.querySelector('[data-graph-tools]').append(...this.moves, this.turn, this.fill);
      this.frame = figure.querySelector('[data-graph-frame]');
      this.gap = gap(words.again, () => this.draw());
      this.frame.append(this.hint, this.gap.el);
      // A plain wheel scrolls the page past the graph; a note says what zooms it.
      this.frame.addEventListener('wheel', (event) => {
        this.hint.hidden = !this.drawn || event.ctrlKey || event.metaKey;
        clearTimeout(this.quiet);
        this.quiet = setTimeout(() => { this.hint.hidden = true; }, 1500);
      }, { passive: true });
      addEventListener('keydown', (event) => {
        if (!this.full || this.covered()) return;
        if (event.key === 'Escape') this.maximize();
        else stay(figure, event);
      });
      this.update();
      whenSeen(box, () => {
        this.draw();
        addEventListener('theme', () => { if (box.isConnected) this.draw(); });
      });
      // A box that is being dragged wider changes many times: only where it stops counts.
      new ResizeObserver(() => {
        clearTimeout(this.wait);
        this.wait = setTimeout(() => this.resized(), 150);
      }).observe(box);
    },
    /** The controls say what they do now, and rest while there is nothing to move. */
    update() {
      [...this.moves, this.turn].forEach((el) => { el.disabled = !this.drawn; });
      this.fill.textContent = this.full ? this.words.restore : this.words.maximize;
      this.fill.setAttribute('aria-pressed', String(this.full));
      FULL.forEach((name) => this.figure.classList.toggle(name, this.full));
      FRAME.forEach((name) => this.frame.classList.toggle(name, this.full));
      for (const name of ['flex-1', 'touch-none']) this.box.classList.toggle(name, this.full);
      this.box.classList.toggle('touch-pan-y', !this.full);
    },
    // Another width needs another layout, another height only another fit. A drawing sets the height
    // of its box itself, so what counts is whether the last one was made for the width there is now:
    // one still to come is waited for, and then there is nothing left to do.
    async resized() {
      for (let last; last !== this.drawing;) {
        last = this.drawing;
        await Promise.allSettled([last]);
      }
      const width = this.box.clientWidth;
      if (!this.width || !width) return; // not reached yet, or hidden by a print
      if (width === this.width) window.weaponGraph.refit(this.box);
      else this.draw();
    },
    act(name) { window.weaponGraph.act(this.box, name); },
    /** Without its libraries there is no drawing: the figure says so, and where the same is found. */
    missing(is) {
      const had = !is && this.gap.leave();
      if (is) this.gap.say(`${this.words.missing} ${this.words.instead}`);
      // How a drawing is moved is no help while there is none.
      for (const el of [this.box, document.getElementById(this.box.getAttribute('aria-describedby'))]) el.hidden = is;
      if (had) this.box.focus();
    },
    // One drawing after another: some take two layouts, so side by side an older one could end last.
    // One that failed is waited for too, and does not stop the next.
    draw() {
      if (!this.gap.el.hidden) this.gap.say(this.words.bringing);
      this.drawing = Promise.all([Promise.allSettled([this.drawing]), ...this.files.map(load)]).then(async () => {
        this.missing(false);
        this.width = this.box.clientWidth;
        await window.weaponGraph.render(window.ELK, window.cytoscape, this.box, this.data, { dir: this.dir, full: this.full });
        this.drawn = !!this.box._cy;
        this.update();
      }, () => this.missing(true));
      return this.drawing;
    },
    // From the direction on the screen: until the first flip the drawing chooses its own.
    flip() {
      this.dir = (this.dir || this.box._dir) === 'DOWN' ? 'RIGHT' : 'DOWN';
      this.draw();
    },
    maximize() {
      this.full = !this.full;
      document.documentElement.classList.toggle('overflow-hidden', this.full); // the page behind it stands still
      this.update();
      this.draw();
    },
  });

  window.weaponParts = { isDark, kept, keep, load, gap, stay, graph };
})();
