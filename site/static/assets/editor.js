/*
 * weapon — the Rhai editor: highlighting, completion, faults as you type, run and stop.
 *
 * One component for two pages: `/editor` of `weapon serve`, which talks to its own server, and
 * the site's topic, where the reader connects it to a server on their machine. It speaks the
 * protocol of crates/weapon/src/live.rs. CodeMirror loads when the editor comes near the view.
 * The grammar of Rhai comes with it (site/editor/rhai.mjs). live.js, which holds the socket, is
 * loaded before this file.
 */
(function () {
  'use strict';

  const { make, field, link, given, own: server } = window.weaponLive;
  const { load } = window.weaponParts;

  const PLAIN = 'btn';
  const BRAND = 'btn btn-main';
  const FIELD = 'control';
  const UNNAMED = 'scratch.rhai';
  const DRAFT = 'weapon-editor'; // of this tab: what is written outlives a reload, the other language and another page

  function mount(root, { words, examples, own }) {
    const cm = window.weaponCodeMirror;
    const button = (name, look) => make('button', { type: 'button', className: look, data: { act: name } }, words[name]);
    const run = button('run', BRAND);
    const stop = button('stop', PLAIN);
    const save = button('save', PLAIN);
    const full = button('full', PLAIN);
    const pick = make('select', { className: FIELD, data: { pick: '' } });
    const name = make('input', { className: FIELD, value: UNNAMED, spellcheck: false, autocomplete: 'off', data: { name: '' } });
    const token = make('input', { className: FIELD, type: 'password', autocomplete: 'off', data: { token: '' } });
    const state = make('p', { className: 'text-sm', data: { state: 'off' } });
    state.setAttribute('role', 'status');
    const code = make('div', { className: 'editor-code panel overflow-hidden', data: { code: '' } });
    const out = make('div', { className: 'well h-64 overflow-auto p-3 font-mono text-sm leading-6 text-heading', tabIndex: 0, data: { out: '' } });
    out.setAttribute('role', 'log');
    out.setAttribute('aria-label', words.output);
    const bar = 'flex flex-wrap items-end gap-3';
    const { el: connect, local, live, dial } = link({
      words: words.connection, own, url: own ? server() : `${words.server.replace('http', 'ws')}/live`, key: own ? given() : '', after: [field(words.token, token)], hear,
    });
    connect.classList.add('border-b', 'border-default', 'pb-4');
    const question = make('div', { className: 'flex flex-wrap items-center gap-3', hidden: true, data: { question: '' } });
    question.setAttribute('role', 'group');
    question.setAttribute('aria-label', words.unsaved);
    root.className = 'editor panel grid gap-4 p-4';
    root.replaceChildren(
      connect,
      make('div', { className: 'grid gap-3' }, make('div', { className: bar }, field(words.script, pick), field(words.name, name), run, stop, save, full), question),
      code,
      state,
      make('div', {}, make('h3', { className: 'mb-1 text-sm font-medium text-heading' }, words.output), out),
      make('p', { className: 'text-sm' }, words.keys),
    );

    // An address may name one of the shipped examples, never a script of its own.
    const wanted = new URLSearchParams(location.search).get('example');
    const first = examples.find((e) => e.name === wanted);
    const draft = JSON.parse(sessionStorage.getItem(DRAFT) || 'null');

    const greeted = cm.StateEffect.define();
    let hello = { functions: Object.keys(words.functions).map((n) => ({ name: n, signature: n })), capabilities: [], files: [] };
    let running = 0;
    let kept = ''; // the text as it was last filled in or saved
    let file = ''; // the script of the server the name stands for
    const note = () => sessionStorage.setItem(DRAFT, JSON.stringify({ script: text(), kept, file, name: name.value, wanted }));

    function show(kind, text) {
      state.dataset.state = kind;
      state.textContent = text;
      const on = kind !== 'off';
      run.disabled = !on || kind === 'running' || !hello.orchestrate;
      save.disabled = !on || !hello.orchestrate;
      stop.disabled = kind !== 'running';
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
        ...[...cm.KEYWORDS, ...cm.ATOMS].map((label) => ({ label, type: 'keyword' })),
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
      if (!live()?.open()) return []; // none, or still connecting; hello checks the text again
      const { items = [] } = await live().ask({ type: 'check', script: view.state.doc.toString() });
      return items.map((fault) => mark(view.state.doc, fault));
    }

    function start() {
      if (run.disabled) return;
      out.replaceChildren();
      running = live().send({ type: 'run', script: text(), local: local.value, token: token.value });
      show('running', words.running);
      view.focus(); // a disabled button would keep the focus and hear no key
    }

    async function store() {
      if (save.disabled) return;
      const script = text();
      const said = await live().ask({ type: 'save', local: local.value, name: name.value, script });
      if (said.type !== 'saved') {
        line('error', said.message || words.connection.closed);
        return;
      }
      [kept, file] = [script, said.name];
      note();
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
        running = 0;
        show('off', words.offline);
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

    /** An example brings no name: Save must not write it over a script of the server. */
    function fill(script, as) {
      question.hidden = true;
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: script } });
      kept = text();
      if (as || name.value === file) name.value = as || UNNAMED;
      file = as;
      note();
    }

    /** Text that is nowhere else is replaced only when the reader says so. */
    function replace(script, as, called) {
      if (text() === kept) {
        fill(script, as);
        return;
      }
      const [yes, no] = [button('replace', BRAND), button('keep', PLAIN)];
      const leave = () => {
        question.hidden = true;
        pick.value = '';
      };
      yes.onclick = () => {
        fill(script, as);
        view.focus();
      };
      no.onclick = () => {
        leave();
        view.focus();
      };
      question.onkeydown = (e) => {
        if (e.key !== 'Escape') return;
        e.preventDefault(); // and the screen stays filled
        leave();
        pick.focus();
      };
      question.replaceChildren(make('p', { className: 'text-sm font-medium text-heading' }, words.ask.replace('{name}', called)), yes, no);
      question.hidden = false;
      no.focus();
    }

    async function choose() {
      question.hidden = true;
      const chosen = pick.value;
      const [kind, wanted] = chosen.split(/:(.*)/);
      if (kind === 'example') replace(examples.find((e) => e.name === wanted).script, '', wanted);
      if (kind === 'file') {
        // The list outlives the connection it came by.
        const said = live()?.open() ? await live().ask({ type: 'open', name: wanted }) : {};
        if (said.type !== 'file') line('error', said.message || words.connection.closed);
        else if (pick.value === chosen) replace(said.script, wanted, wanted);
      }
    }

    const view = new cm.EditorView({
      parent: code,
      doc: draft ? draft.script : (first || examples[0]).script,
      extensions: [
        cm.keymap.of([cm.indentWithTab]),
        cm.basicSetup,
        cm.StreamLanguage.define(cm.RHAI),
        cm.indentUnit.of('    '),
        cm.syntaxHighlighting(cm.classHighlighter),
        cm.autocompletion({ override: [complete] }),
        cm.linter(faults, {
          delay: 250, needsRefresh: (u) => u.transactions.some((t) => t.effects.some((e) => e.is(greeted))),
        }),
        cm.lintGutter(),
        cm.EditorView.updateListener.of((u) => { if (u.docChanged) note(); }),
        cm.EditorView.lineWrapping,
        cm.EditorView.contentAttributes.of({ 'aria-label': words.editing, tabindex: '0' }),
      ],
    });
    const text = () => view.state.doc.toString();
    kept = text();
    if (draft) {
      ({ kept, file } = draft);
      name.value = draft.name;
      // An address that asks for an example asks once: a reload asks for what stood here.
      if (first && draft.wanted !== wanted) replace(first.script, '', first.name);
    }
    name.oninput = note;

    const grow = (on) => {
      root.classList.toggle('editor-full', on);
      full.textContent = on ? words.back : words.full;
    };
    run.onclick = start;
    save.onclick = store;
    stop.onclick = () => live().send({ type: 'stop' });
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
    pick.onchange = choose;
    choices();
    show('off', words.offline);
    if (own) dial();
    root.editor = view;
  }

  function begin() {
    const root = document.querySelector('[data-rhai-editor]');
    const own = root.dataset.own !== undefined;
    const { words, examples } = JSON.parse(document.querySelector('[data-page-data]').textContent);
    const near = new IntersectionObserver(async (seen) => {
      if (seen.some((s) => s.isIntersecting)) {
        near.disconnect();
        await load(root.dataset.codemirror);
        mount(root, { words, examples, own });
      }
    }, { rootMargin: '400px' });
    near.observe(root);
  }
  begin();
})();
