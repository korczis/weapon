/*
 * weapon — the Rhai editor: highlighting, completion, faults as you type, run and stop.
 *
 * One component for two pages: `/editor` of `weapon serve`, which talks to its own server, and
 * the site's topic, where the reader connects it to a server on their machine. It speaks the
 * protocol of crates/weapon/src/live.rs. CodeMirror loads when the editor comes near the view.
 */
(function () {
  'use strict';

  const set = (text) => new Set(text.split(' '));
  const KEYWORDS = set('let const if else switch do while until loop for in continue break return throw try catch fn private import export as');
  const ATOMS = set('true false this global');
  const OPERATOR = /[+\-*/%=<>!&|^~?:.]/;

  // Rhai for CodeMirror's stream parser. `stack` holds what is open: a nested comment, a
  // backtick string, or the code of a `${…}` in one, with the depth of its braces.
  const RHAI = {
    name: 'rhai',
    startState: () => ({ stack: [] }),
    copyState: (s) => ({ stack: structuredClone(s.stack) }),
    languageData: { commentTokens: { line: '//', block: { open: '/*', close: '*/' } }, closeBrackets: { brackets: ['(', '[', '{', '"', '`'] } },
    indent(state, after, cx) {
      const above = cx.state.doc.lineAt(Math.max(0, cx.pos - 1)).text;
      const deeper = Number(/[{([]\s*$/.test(above));
      const closing = Number(/^[})\]]/.test(after));
      return Math.max(0, /^\s*/.exec(above)[0].length + (deeper - closing) * cx.unit);
    },
    token(stream, state) {
      const open = state.stack.at(-1);
      if (open?.kind === 'comment') return comment(stream, state, open);
      if (open?.kind === 'text') return template(stream, state);
      if (stream.eatSpace()) return null;
      if (stream.match('//')) {
        stream.skipToEnd();
        return 'comment';
      }
      if (stream.match('/*')) {
        state.stack.push({ kind: 'comment', depth: 1 });
        return comment(stream, state, state.stack.at(-1));
      }
      if (stream.match('`')) {
        state.stack.push({ kind: 'text' });
        return template(stream, state);
      }
      if (stream.match(/^"(?:[^"\\]|\\.)*(?:"|\\?$)/) || stream.match(/^'(?:[^'\\]|\\.[^']*)'/)) return 'string';
      if (stream.match(/^(?:0x[\da-f_]+|0o[0-7_]+|0b[01_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:e[+-]?\d+)?)/i)) return 'number';
      if (stream.match(/^[\p{L}_][\p{L}\p{N}_]*/u)) return word(stream);
      const c = stream.next();
      if (open && c === '{') open.depth += 1;
      if (open && c === '}') {
        open.depth -= 1;
        if (!open.depth) state.stack.pop();
      }
      return OPERATOR.test(c) ? 'operator' : 'punctuation';
    },
  };

  function word(stream) {
    const text = stream.current();
    if (KEYWORDS.has(text)) return 'keyword';
    if (ATOMS.has(text)) return 'atom';
    return stream.match(/^\s*\(/, false) ? 'macroName' : 'variableName';
  }

  function comment(stream, state, open) {
    while (!stream.eol() && open.depth) {
      if (stream.match('/*')) open.depth += 1;
      else if (stream.match('*/')) open.depth -= 1;
      else stream.next();
    }
    if (!open.depth) state.stack.pop();
    return 'comment';
  }

  function template(stream, state) {
    while (!stream.eol()) {
      if (stream.match('${')) {
        state.stack.push({ kind: 'code', depth: 1 });
        return 'string';
      }
      if (stream.next() === '`') {
        state.stack.pop();
        return 'string';
      }
    }
    return 'string';
  }

  /** The socket: requests are numbered, and `ask` waits for the answer with its number. */
  function connection(url, hear) {
    const waiting = new Map();
    let last = 0;
    const socket = new WebSocket(url);
    const send = (request) => {
      last += 1;
      socket.send(JSON.stringify({ ...request, id: last }));
      return last;
    };
    socket.onmessage = (event) => {
      const frame = JSON.parse(event.data);
      const answer = waiting.get(frame.id);
      waiting.delete(frame.id);
      if (answer) answer(frame);
      else hear(frame);
    };
    socket.onclose = () => {
      waiting.forEach((answer) => answer({ type: 'closed' }));
      hear({ type: 'closed' });
    };
    return {
      send,
      ask: (request) => new Promise((answer) => { waiting.set(send(request), answer); }),
      open: () => socket.readyState === WebSocket.OPEN,
      close: () => socket.close(),
    };
  }

  const BUTTON = 'inline-flex min-h-11 items-center justify-center rounded-base border px-4 text-sm font-medium focus:outline-none focus-visible:ring-4 disabled:cursor-not-allowed disabled:opacity-60 ';
  const PLAIN = `${BUTTON}border-default bg-neutral-primary text-heading hover:bg-neutral-tertiary-medium focus-visible:ring-neutral-tertiary`;
  const BRAND = `${BUTTON}border-transparent bg-brand text-white hover:bg-brand-strong focus-visible:ring-brand-medium`;
  const FIELD = 'block min-h-11 w-full rounded-base border border-default-medium bg-neutral-secondary-medium px-3 text-base text-heading focus:border-brand focus:ring-brand';

  function make(tag, props, ...children) {
    const { data, ...rest } = props;
    const el = Object.assign(document.createElement(tag), rest);
    Object.assign(el.dataset, data);
    el.append(...children);
    return el;
  }

  const field = (label, control) => make('label', { className: 'block text-sm font-medium text-heading' },
    make('span', { className: 'mb-1 block' }, label), control);

  function mount(root, { words, examples, url }) {
    const cm = window.weaponCodeMirror;
    const button = (name, look) => make('button', { type: 'button', className: look, data: { act: name } }, words[name]);
    const run = button('run', BRAND);
    const stop = button('stop', PLAIN);
    const save = button('save', PLAIN);
    const full = button('full', PLAIN);
    const connect = button('connect', PLAIN);
    const pick = make('select', { className: FIELD, data: { pick: '' } });
    const name = make('input', { className: FIELD, value: 'scratch.rhai', spellcheck: false, autocomplete: 'off', data: { name: '' } });
    const address = make('input', { className: FIELD, value: url || 'ws://127.0.0.1:8787/live', spellcheck: false, data: { address: '' } });
    const token = make('input', { className: FIELD, type: 'password', autocomplete: 'off', data: { token: '' } });
    const state = make('p', { className: 'text-sm', data: { state: 'off' } });
    state.setAttribute('role', 'status');
    const code = make('div', { className: 'editor-code overflow-hidden rounded-base border border-default bg-neutral-primary', data: { code: '' } });
    const out = make('div', { className: 'h-64 overflow-auto rounded-base border border-default bg-neutral-secondary-soft p-3 font-mono text-sm leading-6 text-heading', tabIndex: 0, data: { out: '' } });
    out.setAttribute('role', 'log');
    out.setAttribute('aria-label', words.output);
    const bar = 'flex flex-wrap items-end gap-3';
    root.className = 'editor grid gap-4 rounded-base border border-default bg-neutral-primary p-4 shadow-xs';
    root.replaceChildren(
      make('div', { className: bar }, field(words.script, pick), field(words.name, name), run, stop, save, full),
      code,
      state,
      make('div', {}, make('h3', { className: 'mb-1 text-sm font-medium text-heading' }, words.output), out),
      make('div', { className: bar }, field(words.address, address), field(words.token, token), connect),
      make('p', { className: 'text-sm' }, words.keys),
    );

    const greeted = cm.StateEffect.define();
    let live = null;
    let hello = { functions: Object.keys(words.functions).map((n) => ({ name: n, signature: n })), capabilities: [], files: [] };
    let running = 0;

    function show(kind, text) {
      state.dataset.state = kind;
      state.textContent = text;
      const on = kind !== 'off';
      run.disabled = !on || kind === 'running' || !hello.orchestrate;
      save.disabled = !on || !hello.orchestrate;
      stop.disabled = kind !== 'running';
      connect.textContent = on ? words.disconnect : words.connect;
    }
    const ready = () => show('on', words.ready.replace('{n}', hello.capabilities.length));

    function line(kind, text) {
      const colour = { error: 'text-fg-danger-strong', result: 'text-fg-success-strong', call: 'text-fg-brand', done: 'text-body', log: 'text-body' }[kind] || '';
      out.append(make('div', { className: `whitespace-pre-wrap break-words ${colour}`, data: { line: kind } }, text));
      while (out.childElementCount > 500) out.firstChild.remove();
      out.scrollTop = out.scrollHeight;
    }

    function choices() {
      const group = (label, kind, names) => {
        const el = make('optgroup', { label }, ...names.map((n) => make('option', { value: `${kind}:${n}` }, n)));
        return names.length ? [el] : [];
      };
      pick.replaceChildren(make('option', { value: '' }, words.choose),
        ...group(words.files, 'file', hello.files), ...group(words.examples, 'example', examples.map((e) => e.name)));
    }

    function complete(context) {
      const inside = context.matchBefore(/invoke\(\s*"[^"]*/);
      if (inside) {
        return { from: inside.from + inside.text.indexOf('"') + 1, validFor: /^[\w-]*$/,
          options: hello.capabilities.map((label) => ({ label, type: 'constant' })) };
      }
      const before = context.matchBefore(/[\p{L}_][\p{L}\p{N}_]*/u);
      if (!before) return null;
      return { from: before.from, validFor: /^\w*$/, options: [
        ...hello.functions.map((f) => ({ label: f.name, type: 'function', detail: f.signature.slice(f.name.length), info: words.functions[f.name], apply: `${f.name}(`, boost: 1 })),
        ...[...KEYWORDS, ...ATOMS].map((label) => ({ label, type: 'keyword' })),
      ] };
    }

    /** A fault of the server as CodeMirror marks it: from its place to the end of the word or sign. */
    function mark(doc, fault) {
      const at = doc.line(Math.min(Math.max(fault.line, 1), doc.lines));
      const from = Math.min(at.from + Math.max(fault.column, 1) - 1, at.to);
      const rest = /^[\p{L}\p{N}_]*/u.exec(doc.sliceString(from, at.to))[0];
      return { from, to: Math.min(from + (rest.length || 1), at.to), severity: 'error', message: fault.message };
    }

    async function faults(view) {
      if (!live?.open()) return []; // none, or still connecting; hello checks the text again
      const { items = [] } = await live.ask({ type: 'check', script: view.state.doc.toString() });
      return items.map((fault) => mark(view.state.doc, fault));
    }

    function start() {
      if (run.disabled) return;
      out.replaceChildren();
      running = live.send({ type: 'run', script: text(), token: token.value });
      show('running', words.running);
      view.focus(); // a disabled button would keep the focus and hear no key
    }

    async function store() {
      if (save.disabled) return;
      const said = await live.ask({ type: 'save', name: name.value, script: text() });
      if (said.type !== 'saved') {
        line('error', said.message || words.closed);
        return;
      }
      Object.assign(hello, { files: said.names, capabilities: said.capabilities });
      choices();
      line('log', words.saved.replace('{name}', said.name));
      if (!running) ready();
    }

    const LINES = {
      print: (f) => f.text,
      log: (f) => `log ${f.message}`,
      call: (f) => `→ ${f.name} ${f.args.join(' ')}`,
      done: (f) => `← ${f.name}: exit ${f.exit}, ${f.duration_ms} ms`,
      result: (f) => `= ${f.value}`,
      error: (f) => f.message,
    };

    function hear(frame) {
      if (frame.type === 'closed') {
        live = null;
        running = 0;
        show('off', words.closed);
        return;
      }
      if (frame.type === 'hello') {
        hello = frame;
        choices();
        ready();
        view.dispatch({ effects: greeted.of(null) }); // what was written before is checked too
        return;
      }
      const kind = { refused: 'error' }[frame.type] || frame.type;
      line(kind, LINES[kind](frame));
      if (frame.id === running && ['result', 'error', 'refused'].includes(frame.type)) {
        running = 0;
        ready();
        if (frame.line) {
          view.dispatch({ selection: { anchor: mark(view.state.doc, frame).from }, scrollIntoView: true });
          view.focus();
        }
      }
    }

    function toggle() {
      if (live) {
        live.close();
        return;
      }
      show('off', words.connecting);
      try {
        live = connection(address.value, hear);
      } catch (e) {
        show('off', e.message);
      }
    }

    function fill(script, as) {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: script } });
      name.value = as;
    }

    async function choose() {
      const [kind, file] = pick.value.split(/:(.*)/);
      const example = examples.find((e) => e.name === file);
      if (kind === 'example') fill(example.script, file);
      if (kind === 'file') {
        const { script = '' } = await live.ask({ type: 'open', name: file });
        fill(script, file);
      }
    }

    const view = new cm.EditorView({
      parent: code,
      doc: examples[0].script,
      extensions: [
        cm.keymap.of([cm.indentWithTab]),
        cm.basicSetup,
        cm.StreamLanguage.define(RHAI),
        cm.indentUnit.of('    '),
        cm.syntaxHighlighting(cm.classHighlighter),
        cm.autocompletion({ override: [complete] }),
        cm.linter(faults, {
          delay: 250, needsRefresh: (u) => u.transactions.some((t) => t.effects.some((e) => e.is(greeted))),
        }),
        cm.lintGutter(),
        cm.EditorView.lineWrapping,
        cm.EditorView.contentAttributes.of({ 'aria-label': words.editing }),
      ],
    });
    const text = () => view.state.doc.toString();

    const grow = (on) => {
      root.classList.toggle('editor-full', on);
      full.textContent = on ? words.back : words.full;
    };
    run.onclick = start;
    save.onclick = store;
    stop.onclick = () => live.send({ type: 'stop' });
    full.onclick = () => grow(!root.classList.contains('editor-full'));
    root.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.defaultPrevented) grow(false); });
    // Ahead of CodeMirror, whose Ctrl/⌘ Enter opens a line, and wherever in the editor the focus is.
    root.addEventListener('keydown', (e) => {
      const act = (e.ctrlKey || e.metaKey) && { Enter: start, s: store }[e.key];
      if (!act) return;
      e.preventDefault();
      e.stopPropagation();
      act();
    }, true);
    connect.onclick = toggle;
    pick.onchange = choose;
    choices();
    show('off', words.offline);
    if (url) toggle();
    root.editor = view;
  }

  const load = (src) => new Promise((done, fail) => {
    document.head.append(Object.assign(document.createElement('script'), { src, onload: done, onerror: fail }));
  });

  function begin() {
    const root = document.querySelector('[data-rhai-editor]');
    const own = root.dataset.own !== undefined;
    if (own) document.documentElement.classList.toggle('dark', matchMedia('(prefers-color-scheme: dark)').matches);
    const { words, examples } = JSON.parse(document.querySelector('[data-editor-data]').textContent);
    const url = !own ? '' : `${location.protocol.replace('http', 'ws')}//${location.host}/live`;
    const near = new IntersectionObserver(async (seen) => {
      if (seen.some((s) => s.isIntersecting)) {
        near.disconnect();
        await load(root.dataset.codemirror);
        mount(root, { words, examples, url });
      }
    }, { rootMargin: '400px' });
    near.observe(root);
  }
  begin();
})();
