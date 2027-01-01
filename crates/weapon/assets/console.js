/*
 * weapon — the console of `weapon serve`: every operation as a form, a scan planned, started and
 * followed while it runs, and two scans compared.
 *
 * Nothing here names a scanner, a tool or an argument. `hello` of /live brings the operations with
 * their schemas, and for each scanner where its words stand (`places`); `tools` brings the tools of
 * a joined server. An operation goes over HTTP; only what happens in a scan comes over /live
 * (crates/weapon/src/live.rs).
 *
 * Banners, job names and errors are written by strangers. They enter the page as text only, never
 * as markup, and stand under a line that says so.
 */
(function () {
  'use strict';

  const { field, given, own, pause } = window.weaponLive;
  const { load, kept: stored, keep: put } = window.weaponParts;
  const { words, lang } = JSON.parse(document.querySelector('[data-page-data]').textContent);
  const root = document.querySelector('[data-console]');
  const ROW = 44; // the height of a line of the table, a finger wide
  const MOST = 100000; // records the page keeps
  const DRAWN = 80; // cards a graph can hold and still be read
  const TRIES = 8; // to follow a job again after an error
  /**
   * A follow tells its cursor after every page; without a word for this long the link is dead. The
   * server says how long its scanner may take for a page.
   */
  const silence = (scanner) => scanner.silence_ms;
  /** After so long without an answer the page says that there is none; it goes on asking. */
  const QUIET = 5000;
  const NEWS = 5000; // how often a screen reader hears how many records there are
  // The lab of the public site plays a recorded scan and holds no case.
  const VIEWS = ['scan', 'compare', ...(window.weaponLive.recorded ? [] : ['cases']), 'operations'];
  const HEAD = 'px-3 py-2 text-left font-semibold text-heading';
  const CELL = 'max-w-64 truncate px-3';
  const PRE = 'well max-h-96 overflow-auto whitespace-pre-wrap p-3 font-mono text-sm leading-6 text-heading [overflow-wrap:anywhere]';
  const say = (text, values) => text.replace(/\{(\w+)\}/g, (_, key) => values[key]);
  const number = (n) => n.toLocaleString(lang);
  let numbered = 0;
  const fresh = () => `f${numbered += 1}`;

  /**
   * What draws nothing itself but changes how the text around it is drawn (a turn of the direction,
   * a control character, a mark without width) stands as its number. A line break stays.
   */
  const shown = (text) => text.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, (one) => ('\n\r\t'.includes(one) ? one : `\\u{${one.codePointAt(0).toString(16).toUpperCase()}}`));
  // Text enters the page through these two and nowhere else.
  const drawn = (children) => children.map((one) => (typeof one === 'string' ? shown(one) : one));
  const make = (tag, props, ...children) => window.weaponLive.make(tag, props, ...drawn(children));
  const write = (el, ...children) => el.replaceChildren(...drawn(children));

  /** The page's own words, with what stands between backticks as code. */
  const rich = (text) => text.split('`').map((part, i) => (i % 2 ? make('code', { className: 'font-mono text-heading' }, part) : part));

  /** The value at a JSON pointer; a place the configuration does not name has none. */
  const at = (value, pointer) => (pointer ? pointer.split('/').slice(1).reduce((v, key) => v?.[key], value) : undefined);

  function plain(value) {
    if (typeof value === 'boolean') return value ? words.yes : words.no;
    if (Array.isArray(value)) return value.map(plain).join(', ');
    return shown(typeof value === 'object' ? JSON.stringify(value) : String(value));
  }

  /** Whether somebody wrote this: a value in it is more than numbers, addresses and ports. */
  function written(value) {
    if (value && typeof value === 'object') return Object.values(value).some(written);
    return typeof value === 'string' && !value.split(/[\s,]+/).every((one) => /^(?:[A-Z]:)?[\da-f.:/-]*\d[\da-f.:/-]*$|^$/i.test(one));
  }

  /** A time as the reader writes it, with its zone, whether it came as a text or as a number. */
  const TIMES = ['created', 'expires'];
  function when(value) {
    const time = new Date(value);
    return Number.isNaN(time.getTime()) ? plain(value) : time.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'long' });
  }

  /** The same where there is little room: another year is said, and the seconds make way for it. */
  function moment(value) {
    const time = new Date(value);
    if (Number.isNaN(time.getTime())) return plain(value);
    const rest = time.getFullYear() === new Date().getFullYear() ? { second: '2-digit' } : { year: 'numeric' };
    return time.toLocaleString(lang, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', ...rest });
  }

  /* ---- The address holds the settings, so a link leads to the same view. ---- */

  const asked = new URLSearchParams(location.search);
  function remember(values) {
    for (const [key, value] of Object.entries(values)) {
      if (value) asked.set(key, value);
      else asked.delete(key);
    }
    history.replaceState(null, '', `${location.pathname}?${asked}`);
    document.querySelectorAll('[data-lang]').forEach((a) => {
      const there = new URLSearchParams(asked);
      there.set('lang', a.lang);
      a.href = `${location.pathname}?${there}`;
    });
  }

  /* ---- Elements ---- */

  const heading = (text) => make('h2', { className: 'display text-xl' }, text);
  const under = (text) => make('h3', { className: 'font-semibold text-heading' }, text);
  const note = (text, name) => make('p', { className: 'text-sm [overflow-wrap:anywhere]', data: { [name]: '' } }, ...(typeof text === 'string' ? rich(text) : [text]));
  const button = (label, act, look = 'btn') => make('button', { type: 'button', className: look, data: { act } }, label);
  const row = (...children) => make('div', { className: 'flex flex-wrap items-center gap-3' }, ...children);
  const strangers = () => note(words.untrusted, 'untrusted');
  function status(name) {
    const el = make('p', { className: 'text-sm', data: { said: name } });
    el.setAttribute('role', 'status');
    return el;
  }
  /** What the server says it says in English, on a Czech page too. */
  const quoted = (text) => make('span', { lang: 'en' }, text);
  const refusal = (message) => Object.assign(new Error(message), { server: true });
  /** `what` is a text of the page or an error; one the server told stands as the server's own words. */
  function tell(el, kind, what, { bad = kind === 'error', more = '' } = {}) {
    el.dataset.kind = kind;
    el.className = `text-sm [overflow-wrap:anywhere] ${bad ? 'font-semibold text-fg-danger-strong' : 'text-body'}`;
    const { message = what, server } = what;
    if (kind !== 'error') write(el, ...rich(message));
    else write(el, `${server ? words.refused : words.failed}: `, server ? quoted(message) : message, more);
  }
  /** No second press while the first is answered. The focus comes back, unless the reader went on. */
  function hold(el, within = el) {
    const had = within.contains(document.activeElement);
    el.disabled = true;
    return () => {
      el.disabled = false;
      if (had && [document.body, el].includes(document.activeElement)) el.focus();
    };
  }
  /** Name and value, side by side. What nobody told is left out. */
  const facts = (value) => make('dl', { className: 'grid grid-cols-[minmax(0,max-content)_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm' },
    ...Object.entries(value).filter(([, one]) => one !== null && one !== undefined && one.length !== 0).flatMap(([name, one]) => [
      make('dt', {}, words.facts[name] || name),
      make('dd', { className: 'text-heading [overflow-wrap:anywhere]', data: { fact: name } }, TIMES.includes(name) ? when(one) : name === 'why' ? quoted(one) : plain(one)),
    ]));
  function code(value, label = words.answer) {
    const el = make('pre', { className: PRE, tabIndex: 0 }, typeof value === 'string' ? value : JSON.stringify(value, null, 2));
    el.setAttribute('role', 'region');
    el.setAttribute('aria-label', label);
    return el;
  }

  /* ---- A form from a JSON Schema ---- */

  /**
   * What a reader changed in a form stays in this tab until it is changed back: another language,
   * another scanner and a reload bring it back. Only a plan does not outlive them.
   */
  const drafts = {
    read: (name) => JSON.parse(stored(`weapon-form:${name}`) || '{}'),
    write: (name, values) => put(`weapon-form:${name}`, JSON.stringify(values)),
  };
  /** What stands in a control, before anybody reads a value out of it. */
  const raw = (el) => (el.type === 'checkbox' ? el.checked : el.value);
  /**
   * Fills the controls of a form, by their place in its schema, from its draft and keeps the draft
   * up to date. Gives what this form does not take: it is told, and stays in the draft for one that does.
   */
  function keep(form, draft, controls) {
    const kept = drafts.read(draft);
    const first = new Map([...controls].map(([place, el]) => [place, raw(el)]));
    const left = Object.entries(kept).filter(([place, was]) => {
      const el = controls.get(place);
      if (el) el[typeof was === 'boolean' ? 'checked' : 'value'] = was;
      const taken = el && raw(el) === was;
      if (el && !taken) el[el.type === 'checkbox' ? 'checked' : 'value'] = first.get(place);
      return !taken && was;
    });
    form.addEventListener('input', () => {
      for (const [place, el] of controls) {
        if (raw(el) === first.get(place)) delete kept[place];
        else kept[place] = raw(el);
      }
      drafts.write(draft, kept);
    });
    return left.map(([place, was]) => `${place}: ${plain(was)}`);
  }

  /** The control of each kind of value: the element, and how to read it. */
  const CONTROLS = {
    boolean(schema, value) {
      const el = make('input', { type: 'checkbox', className: 'size-6 shrink-0 rounded-base border border-default-medium bg-neutral-secondary-medium text-brand', checked: value === true });
      return [el, () => el.checked || undefined];
    },
    choice(schema, value) {
      const el = make('select', { className: 'control' }, ...['', ...schema.enum].map((one) => make('option', { value: one }, schema.called?.[one] || String(one))));
      el.value = value ?? '';
      return [el, () => el.value];
    },
    lines(schema, value) {
      const el = make('textarea', { className: 'control py-2 font-mono', rows: 2, value: (value || []).join('\n') });
      // A comma parts the values too where the schema says that no value holds one.
      const { pattern } = schema.items;
      const apart = pattern && !new RegExp(pattern).test('a,b') ? /[\s,]+/ : /\s+/;
      return [el, () => el.value.split(apart).filter(Boolean)];
    },
    number(schema, value, name) {
      const el = make('input', { type: 'number', className: 'control', value: value ?? '', step: schema.type === 'integer' ? 1 : 'any' });
      return [el, () => {
        // The browser gives no value for `1e`, as for nothing at all.
        if (el.validity.badInput) throw new Error(say(words.not_number, { name }));
        return el.value === '' ? '' : Number(el.value);
      }];
    },
    string(schema, value) {
      const el = make('input', { className: 'control', value: value ?? '', autocomplete: 'off', spellcheck: false });
      if (schema.list) el.setAttribute('list', schema.list);
      return [el, () => el.value];
    },
    script(schema, value) {
      const el = make('textarea', { className: 'control py-2 font-mono', rows: 8, spellcheck: false, value: value ?? '' });
      return [el, () => el.value];
    },
    /** A file is read when it is sent. Nobody but the reader can choose one, so no draft keeps it. */
    file() {
      const el = make('input', { type: 'file', className: 'block w-full cursor-pointer rounded-base border border-default-medium bg-neutral-secondary-medium text-sm text-heading file:me-4 file:min-h-11 file:border-0 file:bg-neutral-tertiary file:px-4 file:font-semibold file:text-heading' });
      return [el, () => el.files[0]];
    },
    json(schema, value, name) {
      const el = make('textarea', { className: 'control py-2 font-mono', rows: 3, spellcheck: false, value: value === undefined ? '' : JSON.stringify(value) });
      return [el, () => {
        try {
          return el.value && JSON.parse(el.value);
        } catch {
          throw new Error(say(words.not_json, { name }));
        }
      }];
    },
  };
  function kindOf(schema) {
    const type = [schema.type].flat().find((t) => t !== 'null');
    if (schema.enum) return 'choice';
    if (schema.contentMediaType) return 'script';
    if (schema.contentEncoding === 'base64') return 'file';
    if (type === 'array' && schema.items?.type === 'string') return 'lines';
    if (type === 'integer') return 'number';
    return CONTROLS[type] ? type : 'json';
  }

  /** What weapon calls a field of its own operation. A joined server names and describes its fields itself. */
  const word = (kind, op, name) => op && (words[kind][`${op}_${name}`] || words[kind][name]);
  /** The reader's word, and beside it the name the schema has. */
  const named = (op, name, required) => {
    const label = word('labels', op, name);
    const star = required ? ' *' : '';
    return label ? [`${label}${star} `, make('span', { className: 'font-mono text-xs font-normal text-body' }, name)] : [make('span', { className: 'font-mono' }, name + star)];
  };

  /** `{ el, read }`: `read` gives the value, undefined when the reader left it out, or throws. */
  function control(name, schema, value, required, op, controls, place) {
    if (schema.properties) {
      const inner = fields(schema, value, op, [], controls, `${place}.`);
      return { el: make('fieldset', { className: 'well grid min-w-0 gap-4 p-4 sm:col-span-2 sm:grid-cols-2' }, make('legend', { className: 'px-1 text-sm font-medium text-heading' }, ...named(op, name)), ...inner.els), read: inner.read };
    }
    const id = fresh();
    const kind = kindOf(schema);
    const called = word('labels', op, name) || name;
    const [el, read] = CONTROLS[kind](schema, value ?? schema.default, called);
    const told = word('fields', op, name);
    const about = told || schema.description || '';
    if (op && name === 'remote') el.setAttribute('list', 'scanners');
    Object.assign(el, { id, required });
    el.dataset.field = name;
    if (kind !== 'file') controls.set(place, el);
    el.setAttribute('aria-describedby', `${id}-about`);
    const label = make('label', { htmlFor: id, className: 'text-sm font-medium text-heading' }, ...named(op, name, required));
    const top = kind === 'boolean' ? make('div', { className: 'flex min-h-11 items-center gap-3' }, el, label) : make('div', { className: 'grid gap-1' }, label, el);
    return {
      el: make('div', { className: 'min-w-0' }, top, make('p', { id: `${id}-about`, className: 'mt-1 text-sm' }, ...(told ? rich(about) : [about]), kind === 'lines' ? `${about.endsWith('.') ? '' : '.'} ${words.lines}.` : '')),
      read: () => {
        const now = read();
        const none = now === undefined || now === '' || (kind === 'lines' && !now.length);
        if (none && required) throw new Error(say(words.missing, { name: called }));
        return none ? undefined : now;
      },
    };
  }

  /** Every control is told to `controls` by its place in the schema, such as `action.targets`. */
  function fields(schema, value, op, without, controls, within = '') {
    // What has to be filled in comes first, in the order the schema asks for it.
    const first = (name) => (schema.required || []).indexOf(name) >>> 0;
    const all = Object.entries(schema.properties || {}).filter(([name]) => !without.includes(name)).sort(([a], [b]) => first(a) - first(b));
    const parts = all.map(([name, one]) => [name, control(name, one, value?.[name], !!schema.required?.includes(name), op, controls, within + name)]);
    return {
      els: parts.map(([, part]) => part.el),
      read: () => Object.fromEntries(parts.map(([name, part]) => [name, part.read()]).filter(([, now]) => now !== undefined)),
    };
  }

  /** What is sent: a chosen file as its bytes in base64, and the rest as it is. */
  async function carried(input) {
    const bytes = (file) => new Promise((done, fail) => {
      const reader = new FileReader();
      reader.onload = () => done(reader.result.slice(reader.result.indexOf(',') + 1));
      reader.onerror = () => fail(reader.error);
      reader.readAsDataURL(file);
    });
    return Object.fromEntries(await Promise.all(Object.entries(input).map(async ([name, value]) => [name, value instanceof File ? await bytes(value) : value])));
  }

  /**
   * A form that sends what it reads and shows the answer. Where `emits` is set the first button
   * only plans: the second exists for a plan of exactly these values, and any edit takes it away.
   * What does more than read and has no plan is asked for twice. `draft` names it among the drafts.
   */
  function form({ schema, value, op, name = op, effect, send, show, emits, without = [], closed, draft }) {
    const controls = new Map();
    const part = fields(schema, value, op, emits ? [...without, 'plan'] : without, controls);
    const sure = !emits && effect !== 'read';
    const act = words.acts[name] || say(words.run, { name });
    const go = make('button', { type: 'submit', className: 'btn btn-main', data: { act: emits ? 'plan' : 'send' } }, emits ? words.plan : sure ? act : words.send);
    const said = status('answer');
    const out = make('div', { className: 'grid min-w-0 gap-3', data: { answer: '' } });
    const acts = row(go);
    const el = make('form', { className: 'grid min-w-0 gap-4', noValidate: true }, make('div', { className: 'grid gap-4 sm:grid-cols-2' }, ...part.els), acts, said, out);
    const left = keep(el, draft, controls);
    if (left.length) el.prepend(note(say(words.not_taken, { values: left.join('; ') }), 'left'));
    let turn = 0;
    const clear = () => {
      turn += 1;
      acts.replaceChildren(go);
      out.replaceChildren();
    };
    async function ask(input, plans, then) {
      const free = hold(go, acts);
      clear();
      const mine = turn;
      tell(said, 'busy', words.asking);
      try {
        const answer = await send(await carried(input));
        // The reader went on writing: a plan of what stood there before opens nothing.
        const late = plans && mine !== turn;
        tell(said, late ? 'changed' : 'done', late ? words.changed : words[plans ? 'planned' : 'answered']);
        if (!late) then(answer);
      } catch (e) {
        tell(said, 'error', e);
      }
      free();
    }
    const run = (input, plan) => ask(input, false, (answer) => out.replaceChildren(...show(answer, plan)));
    /** The question stands on the harmless answer, so a second Enter does nothing. */
    function confirm(input) {
      clear();
      tell(said, 'none', '');
      const [yes, no] = [button(say(words.sure_yes, { act }), 'sure', 'btn btn-main'), button(words.sure_no, 'unsure')];
      yes.addEventListener('click', () => run(input), { once: true });
      no.onclick = () => {
        clear();
        go.focus();
      };
      acts.replaceChildren(note(words.sure, 'sure'), yes, no);
      no.focus();
    }
    function planned(input, plan) {
      out.replaceChildren(facts(plan));
      const why = closed?.();
      if (why) {
        out.append(note(words.start_closed, 'closed'), note(quoted(why), 'why'));
        return;
      }
      const start = button(words.start, 'start');
      // One press starts one scan, whatever a second one hits.
      start.addEventListener('click', () => run({ ...input, plan: false }, plan), { once: true });
      acts.append(start);
    }
    el.oninput = () => {
      if (!emits && !sure) return;
      clear();
      tell(said, 'changed', '');
    };
    el.onsubmit = (event) => {
      event.preventDefault();
      try {
        const input = part.read();
        if (emits) ask({ ...input, plan: true }, true, (plan) => planned(input, plan));
        else (sure ? confirm : run)(input);
      } catch (e) {
        clear();
        tell(said, 'error', e);
      }
    };
    return el;
  }

  /* ---- The server ---- */

  const pick = make('select', { className: 'control', data: { remote: '' } });
  const chooser = make('div', { className: 'min-w-48 flex-1', hidden: true }, field(words.scanner, pick));
  const { el: linked, local: key, dial, live } = window.weaponLive.link({ words: words.connection, own: true, url: own(), key: given(), before: [chooser], hear });
  const token = status('token');

  /** One operation over HTTP. A refusal is an error with the server's own words. */
  async function operate(name, input, caller) {
    if (!key.value) {
      tell(token, 'missing', words.no_token);
      throw new Error(words.needs_token);
    }
    const headers = { 'content-type': 'application/json', authorization: `Bearer ${key.value}` };
    if (caller) headers['x-weapon-caller'] = caller; // for the audit log
    const answer = await fetch(`/${name}`, { method: 'POST', headers, body: JSON.stringify(input) })
      .catch(() => { throw new Error(words.unreachable); });
    if (answer.status === 401) {
      tell(token, 'stale', words.stale);
      throw new Error(words.needs_token);
    }
    tell(token, 'good', '');
    if (answer.status === 413) throw new Error(words.too_large);
    // Something between the page and weapon answers in a form of its own.
    const told = await answer.json().catch(() => ({ page: true, error: `HTTP ${answer.status}` }));
    // The lab answers for itself what nobody recorded.
    if (!answer.ok) throw told.page ? new Error(told.error) : refusal(told.error);
    return told;
  }

  const link = { hello: null };
  /**
   * What the server says of a scanner now, and nothing when it has it no more. Everybody else keeps
   * its name: every `hello` brings the scanners anew, and maybe others.
   */
  const scannerOf = (name) => link.hello.scanners.find((one) => one.name === name);

  function hear(frame) {
    if (frame.type === 'closed') {
      agent.stop();
      watch.lost();
    } else if (frame.type === 'hello') {
      const first = !link.hello;
      link.hello = frame;
      agent.start();
      if (first) begin();
      else {
        jobs.offer();
        refresh();
        watch.again();
      }
    } else watch.hear(frame);
  }

  /* ---- The agent of the browser (webmcp.js): what is more than a read waits here for the person ---- */

  const agent = (() => {
    // The lab of the public site plays a recording: it has no server, so it offers no agent anything.
    const { recorded } = window.weaponLive;
    const said = status('agent');
    said.tabIndex = -1; // the keyboard stands here when the button beside it goes
    const gap = window.weaponParts.gap(words.graph.again, () => {
      gap.say(words.agent_bringing);
      start();
    });
    // Resolved once webmcp.js is there; the rest of the page never waits for it.
    let arrived;
    const here = new Promise((done) => { arrived = done; });
    const calls = make('div', { className: 'grid min-w-0 gap-4', data: { agent: '' } });
    calls.setAttribute('aria-live', 'assertive');
    let mine = new AbortController();

    const consent = ({ tool, effect, input, planned, until }) => new Promise((done, refuse) => {
      const [yes, no] = [button(words.agent_allow, 'agent-allow', 'btn btn-main'), button(words.agent_refuse, 'agent-refuse')];
      const one = make('section', { className: 'panel grid min-w-0 gap-3 p-4', data: { asks: tool } }, under(say(words.agent_asks, { tool })),
        make('p', { className: 'text-sm' }, words.effects[effect]), code(input, words.agent_input), ...(planned ? [facts(planned)] : []), row(yes, no));
      const end = (how, why) => {
        one.remove();
        how(why && new Error(why));
      };
      // The panel comes unasked and moves the page: a press meant for what stood here must not allow it.
      yes.disabled = true;
      setTimeout(() => { yes.disabled = false; }, 1000);
      // A press that a script makes is not the person's.
      yes.onclick = (event) => event.isTrusted && end(done);
      no.onclick = () => end(refuse, words.agent_refused);
      until.addEventListener('abort', () => end(refuse, words.agent_gone), { once: true });
      calls.append(one);
      one.scrollIntoView({ block: 'nearest' });
    });
    const send = async (name, input) => {
      const told = await operate(name, input, 'webmcp');
      if (name === 'scan' && !input.plan) jobs.read();
      return told;
    };
    function stop() {
      if (recorded) return;
      mine.abort();
      if (gap.leave()) said.focus();
      if (said.dataset.kind !== 'off') tell(said, 'off', words.agent_off);
    }
    /** Offered while the page is connected, and to nobody else than this browser. */
    async function start() {
      if (recorded) return;
      mine.abort();
      mine = new AbortController();
      const { signal } = mine;
      const { page_tools: tools, operations: all } = link.hello;
      try {
        await load('/editor/webmcp.js');
      } catch {
        if (!signal.aborted) gap.say(words.agent_missing);
        return;
      }
      arrived();
      // The connection may have ended meanwhile, before the script came or before the browser answered.
      const told = !signal.aborted && await window.weaponTools.offer({ tools, operations: all, send, consent, words, signal });
      if (signal.aborted) return;
      if (gap.leave()) said.focus();
      if (!told) tell(said, 'none', words.agent_none);
      else if (told.refused.length) tell(said, 'error', told.refused.join('; '));
      else tell(said, 'on', say(words.agent_on, { n: number(tools.length), api: told.api }));
    }
    return { here, said, gap: gap.el, calls, start, stop };
  })();

  /* ---- A table that draws only the lines in view ---- */

  function table(name, label) {
    let all = [];
    let shown = [];
    let columns = [];
    let chosen = -1;
    let dropped = 0;
    let due = false;
    const head = make('tr', {});
    const body = make('tbody', { className: 'text-heading' });
    const grid = make('table', { className: 'w-full text-sm', tabIndex: 0 }, make('thead', { className: 'sticky top-0 bg-neutral-secondary-medium' }, head), body);
    grid.setAttribute('role', 'grid');
    grid.setAttribute('aria-label', label);
    const box = make('div', { className: 'well relative max-h-96 overflow-auto', data: { table: name } }, grid);
    const filter = make('input', { className: 'control', type: 'search', autocomplete: 'off', data: { filter: '' } });
    const count = note('', 'count');
    const beside = note('', 'beside');
    const edge = make('div', { className: 'relative min-w-0', data: { edge: '' } }, box);
    const detail = make('div', { className: 'grid gap-2', data: { detail: '' } });

    const line = (one, i) => {
      const tr = make('tr', { id: `${name}-${i}`, className: 'pickable h-11 cursor-pointer border-t border-default', data: { at: i } },
        ...columns.map((column) => make('td', { className: CELL }, plain(one[column] ?? ''))));
      tr.setAttribute('aria-rowindex', i + 2);
      tr.setAttribute('aria-selected', String(i === chosen));
      return tr;
    };
    const space = (lines) => make('tr', { ariaHidden: 'true' }, Object.assign(make('td', { colSpan: columns.length || 1 }), { height: lines * ROW }));

    function draw() {
      due = false;
      const first = Math.max(0, Math.floor(box.scrollTop / ROW) - 5);
      const last = Math.min(shown.length, first + 20);
      head.replaceChildren(...columns.map((column) => make('th', { className: HEAD, scope: 'col' }, words.facts[column] || column)));
      body.replaceChildren(space(first), ...shown.slice(first, last).map((one, i) => line(one, first + i)), space(shown.length - last));
      grid.setAttribute('aria-rowcount', shown.length + 1);
      if (chosen >= first && chosen < last) grid.setAttribute('aria-activedescendant', `${name}-${chosen}`);
      else grid.removeAttribute('aria-activedescendant');
      // What a narrow screen cuts off is named, and a shade stands where the line goes on.
      const cut = [...head.children].filter((th) => th.offsetLeft + th.offsetWidth > box.clientWidth + 1).map((th) => th.textContent);
      beside.hidden = !cut.length;
      write(beside, say(words.beside, { names: cut.join(', ') }));
      edge.toggleAttribute('data-more', box.scrollLeft + box.clientWidth < box.scrollWidth - 1);
      count.textContent = say(dropped ? words.dropped : words.counted, { shown: number(shown.length), all: number(all.length + dropped), kept: number(MOST) });
    }
    const later = () => {
      if (!due) requestAnimationFrame(draw);
      due = true;
    };
    const wanted = (one) => window.weaponShared.matches(filter.value, Object.values(one).map((value) => plain(value ?? '')).join(' '));

    function pick(i) {
      chosen = Math.max(0, Math.min(i, shown.length - 1));
      const top = chosen * ROW;
      if (top < box.scrollTop) box.scrollTop = top;
      if (top + 3 * ROW > box.scrollTop + box.clientHeight) box.scrollTop = top + 3 * ROW - box.clientHeight;
      detail.replaceChildren(facts(shown[chosen]));
      later();
    }
    function reset() {
      chosen = -1;
      box.scrollTop = 0;
      detail.replaceChildren();
      later();
    }
    box.onscroll = later;
    new ResizeObserver(later).observe(box);
    filter.oninput = () => {
      shown = all.filter(wanted);
      reset();
    };
    body.onclick = (event) => {
      const { at: i } = event.target.closest('tr').dataset;
      if (i) pick(Number(i));
    };
    grid.onkeydown = (event) => {
      const step = { ArrowDown: 1, ArrowUp: -1, PageDown: 7, PageUp: -7, Home: -MOST, End: MOST }[event.key];
      if (!step || !shown.length) return;
      event.preventDefault();
      pick(chosen + step);
    };
    draw();
    return {
      el: make('div', { className: 'grid min-w-0 gap-3' }, field(words.filter, filter), count, beside, edge, detail),
      size: () => all.length + dropped,
      add(more) {
        all = all.concat(more);
        dropped += all.splice(0, all.length - MOST).length;
        if (!columns.length && all.length) columns = Object.keys(all[0]);
        shown = all.filter(wanted);
        later();
      },
      clear() {
        [all, shown, columns, dropped] = [[], [], [], 0];
        reset();
      },
    };
  }

  /* ---- One job: followed while it runs, read from its records when it is over ---- */

  const watch = (() => {
    // A page of events waits in `news` for its cursor: what a dropped socket cut off comes again.
    const now = { job: '', remote: '', scanner: null, cursor: 0, held: 0, id: 0, news: [], over: true, tries: 0, timer: 0, silent: 0, quiet: 0, mute: false, missed: 0, lost: false, unsure: false, told: 0, turn: 0, state: '', word: '', done: false, transmits: null };
    const title = Object.assign(under(words.no_job), { tabIndex: -1 });
    const said = status('follow');
    const ended = note('', 'end');
    const bar = make('progress', { max: 100, value: 0, className: 'h-3 w-full', hidden: true });
    bar.setAttribute('aria-label', words.progress);
    const numbers = make('div', { className: 'grid gap-2', data: { progress: '' } });
    const warning = strangers();
    warning.hidden = true;
    const others = make('div', { className: 'grid gap-3', data: { others: '' } });
    const records = table('records', words.records);
    const stopping = make('div', { className: 'grid gap-3', data: { stopping: '' } });
    const stopped = status('stop');
    const leave = button(words.unfollow, 'unfollow');
    const acts = row(leave);
    leave.hidden = true;
    const el = make('section', { className: 'panel grid min-w-0 gap-4 p-4', data: { watch: '' } }, title, said, ended, bar, numbers, acts, stopping, stopped, warning, others, records.el);
    /** Records enter here, so that the warning stands exactly when a stranger's text does. */
    function found(all) {
      records.add(all);
      if (all.some((one) => one.untrusted_text)) warning.hidden = false;
    }

    const patience = { n: QUIET / 1000 };
    const known = () => (now.word ? say(words.last_known, { state: now.word }) : '');
    /** Nobody is waited for. */
    function rest() {
      clearTimeout(now.silent);
      clearTimeout(now.quiet);
    }
    function wait() {
      rest();
      now.silent = setTimeout(dial, silence(now.scanner));
      now.quiet = setTimeout(() => {
        now.mute = true;
        tell(said, 'mute', say(words.no_word, patience), { bad: true });
        write(ended, known());
      }, QUIET);
    }
    /** A word after a silence: it is followed again. */
    function speaks() {
      if (!now.mute) return;
      now.mute = false;
      tell(said, 'following', words.following);
      write(ended, now.word);
    }
    function ask() {
      if (!now.scanner) {
        fail(words.scanner_gone);
        return;
      }
      now.news = [];
      now.id = live().send({ type: 'follow', local: key.value, remote: now.remote, job: now.job, after: now.cursor, held: now.held });
      if (!now.mute) tell(said, 'following', words.following);
      wait();
    }
    /** The buttons go. A reader who stood on one of them stands on the job. */
    function quiet() {
      rest();
      clearTimeout(now.timer);
      if (acts.contains(document.activeElement) || stopping.contains(document.activeElement)) title.focus();
      leave.hidden = true;
      stopping.replaceChildren();
      now.over = true;
      jobs.renew(now.job);
    }
    /** Nobody listens any more: what was heard last is not what is. */
    function deaf() {
      quiet();
      bar.hidden = true;
      write(ended, known());
    }

    /** Stop is asked twice: the job may be another client's. What the operator closed is told. */
    function offerStop() {
      if (now.scanner.stop) {
        stopping.replaceChildren(note(words.stop_closed, 'closed'), note(quoted(now.scanner.stop), 'why'));
        return;
      }
      const stop = button(words.stop, 'stop');
      stop.onclick = () => {
        const [yes, no] = [button(words.stop_yes, 'stop-yes', 'btn btn-main'), button(words.stop_no, 'stop-no')];
        no.onclick = () => {
          offerStop();
          stopping.querySelector('button').focus();
        };
        yes.onclick = cancel;
        stopping.replaceChildren(note(words.stop_ask, 'ask'), row(yes, no));
        no.focus();
      };
      stopping.replaceChildren(row(stop));
    }
    async function cancel() {
      const mine = now.turn;
      title.focus();
      stopping.replaceChildren();
      tell(stopped, 'busy', words.asking);
      const slow = setTimeout(() => {
        if (mine === now.turn && !now.done) tell(stopped, 'mute', say(words.stop_no_word, patience), { bad: true });
      }, QUIET);
      try {
        // Accepted is not over: the job stands as running until it says itself that it ended.
        await operate('stop', { remote: now.remote, job: now.job });
        if (mine === now.turn && !now.done) tell(stopped, 'done', words.stopping);
      } catch (e) {
        if (mine !== now.turn || now.done) return;
        tell(stopped, 'error', e);
        if (!now.over) offerStop();
      } finally {
        clearTimeout(slow);
      }
    }

    /** The scanner comes with the job: the one chosen above may be another by now. */
    function choose(remote, job) {
      if (!now.over && live()?.open()) live().send({ type: 'unfollow', id: now.id });
      quiet();
      Object.assign(now, { remote, scanner: scannerOf(remote), job, cursor: 0, held: 0, id: 0, tries: 0, missed: 0, lost: false, unsure: false, told: Date.now(), turn: now.turn + 1, mute: false, state: '', word: '', done: false });
      write(title, say(words.job, { job, scanner: remote }));
      records.clear();
      warning.hidden = true;
      [others, numbers].forEach((one) => one.replaceChildren());
      bar.hidden = true;
      ended.textContent = '';
      tell(stopped, 'none', '');
      // The two compared jobs in the address are of the scanner in the address.
      remember({ remote, job, ...(remote !== jobs.pick.value && { before: '', after: '' }) });
      el.scrollIntoView({ block: 'nearest' });
    }
    function follow(remote, job, transmits) {
      choose(remote, job);
      now.transmits = transmits;
      now.over = false;
      jobs.renew(job);
      leave.hidden = false;
      offerStop();
      if (live()?.open()) ask();
    }

    /** All records of a job, page by page, as long as the reader stays with it. */
    async function whole() {
      const mine = now.turn;
      records.clear();
      tell(said, 'reading', words.reading);
      for (let offset = 0; offset !== null;) {
        const page = await operate('records', { remote: now.remote, job: now.job, offset });
        if (mine !== now.turn) return false;
        found(page.records);
        offset = page.next;
      }
      return true;
    }
    /** How it ended, in words: the state, and what a reader might take for something else. */
    function sum(job) {
      const found = records.size();
      const parts = [words.ends[job.state] || say(words.ended, { state: job.state })];
      if (job.transmits === false) parts.push(words.end_offline);
      else parts.push(found ? say(words.end_found, { n: number(found) }) : words.end_nothing);
      if (job.partial) parts.push(words.end_partial);
      if (now.missed) parts.push(say(words.end_missed, { n: number(now.missed) }));
      if (now.lost) parts.push(words.end_lost);
      if (now.unsure) parts.push(words.end_unsure);
      write(ended, parts.join(' '));
      tell(said, 'over', words.over);
    }
    async function open(remote, job, known) {
      choose(remote, job);
      const mine = now.turn;
      try {
        if (await whole()) sum(known);
      } catch (e) {
        if (mine === now.turn) tell(said, 'error', e);
      }
    }

    const KINDS = {
      record(all) {
        const place = now.scanner.places.record;
        const names = { ip: 'ip', port: 'port', proto: 'proto', status: 'status', service: 'service', untrusted_text: 'banner' };
        found(all.map((data) => Object.fromEntries(Object.entries(names).map(([name, from]) => [name, at(data, place[from])]))));
      },
      state(all) {
        const data = all[all.length - 1];
        const word = at(data, now.scanner.places.state);
        const why = at(data, now.scanner.places.reason);
        now.state = word;
        now.word = (words.states[word] || word) + (why ? `: ${why}` : '');
        write(ended, now.word);
      },
      progress(all) {
        // An offline scan counts its probes too, and sends none.
        const called = (name) => (name === 'sent' && now.transmits === false ? 'made' : name);
        const seen = Object.fromEntries(Object.entries(now.scanner.places.progress).map(([name, place]) => [called(name), at(all[all.length - 1], place)]));
        bar.hidden = false;
        bar.value = seen.percent ?? 0;
        numbers.replaceChildren(facts(seen), note(words.two_counts, 'counts'));
      },
    };
    /** What happened, once its cursor is here. A kind the page does not know shows its last data. */
    function commit(frame) {
      // A frame that knows its cursor also knows how many records stand before it, or that nobody counted.
      if (frame.cursor !== undefined) [now.cursor, now.held] = [frame.cursor, frame.held];
      const kinds = Object.entries(now.scanner.places.kinds);
      const heard = Map.groupBy(now.news, (event) => event.name.slice(now.remote.length + 1));
      now.news = [];
      for (const [kind, events] of heard) {
        const [known] = kinds.find(([, word]) => word === kind) || [];
        const all = events.map((event) => event.data);
        // weapon itself says what the scanner had already dropped.
        if (kind === 'missed') now.missed += all.reduce((n, one) => n + one.count, 0);
        if (known) KINDS[known](all);
        else {
          [...others.children].find((one) => one.dataset.kind === kind)?.remove();
          if (written(all[all.length - 1])) warning.hidden = false;
          others.append(make('div', { data: { kind } }, make('p', { className: 'mark' }, kind), facts(all[all.length - 1])));
        }
      }
      jobs.renew(now.job);
      if (Date.now() - now.told > NEWS) {
        now.told = Date.now();
        tell(said, 'following', say(words.so_far, { n: number(records.size()) }));
      }
    }
    function fail(why) {
      deaf();
      tell(said, 'error', why);
      jobs.read(now.remote);
    }
    const HEARD = {
      event: (frame) => now.news.push(frame),
      at(frame) {
        now.tries = 0;
        commit(frame);
      },
      async followed(frame) {
        commit(frame);
        quiet();
        tell(stopped, 'none', '');
        Object.assign(now, { done: true, lost: frame.lost, unsure: frame.unsure });
        const mine = now.turn;
        try {
          // What the scanner forgot, or numbered anew, before it was read still stands in its records.
          if ((now.missed || now.lost || now.unsure) && !await whole()) return;
          const known = (await jobs.read(now.remote)).find((one) => one.id === frame.job);
          if (mine === now.turn) sum({ ...known, state: frame.state, partial: frame.partial });
        } catch (e) {
          if (mine === now.turn) tell(said, 'error', e);
        }
      },
      error(frame) {
        commit(frame);
        now.tries += 1;
        if (now.tries > TRIES) {
          fail(refusal(frame.message));
          return;
        }
        rest();
        tell(said, 'error', refusal(frame.message), { more: `. ${say(words.again, { n: pause(now.tries) })}` });
        now.timer = setTimeout(() => { if (live()?.open()) ask(); }, pause(now.tries) * 1000);
      },
      refused: (frame) => fail(refusal(frame.message)),
    };
    /** This holds at once, whether the server hears it or is gone. */
    leave.onclick = () => {
      if (live()?.open()) live().send({ type: 'unfollow', id: now.id });
      deaf();
      tell(said, 'left', words.left);
    };
    return {
      el,
      follow,
      open,
      has: (job) => job === now.job,
      /** What the followed job tells of itself, which is newer than any list; nothing of another one. */
      telling: (of, job) => (now.over || of !== now.remote || job !== now.job ? null : { state: now.state, records: records.size() }),
      again() {
        clearTimeout(now.timer);
        const closed = now.scanner?.stop;
        now.scanner = scannerOf(now.remote);
        if (now.over) return;
        if (now.scanner && now.scanner.stop !== closed) offerStop();
        ask();
      },
      lost() {
        rest();
        if (!now.over) tell(said, 'waiting', words.resumes);
      },
      hear(frame) {
        if (frame.id !== now.id || now.over) return;
        speaks();
        wait();
        HEARD[frame.type]?.(frame);
      },
    };
  })();

  /* ---- The jobs of a scanner ---- */

  const jobs = (() => {
    const said = status('jobs');
    const list = make('ul', { className: 'max-h-[36rem] divide-y divide-default overflow-y-auto', data: { jobs: '' } });
    const again = button(words.refresh, 'refresh');
    const warning = note('', 'open');
    const foreign = strangers();
    foreign.hidden = true;
    const readers = [];
    let turn = 0;
    let listed = [];
    let from = '';
    /** The scanners there are; the chosen one stays, also when the server has it no more. */
    function offer(first = pick.value) {
      const names = link.hello.scanners.map(({ name }) => name);
      if (pick.value && !names.includes(pick.value)) names.push(pick.value);
      pick.replaceChildren(...names.map((name) => make('option', { value: name }, name)));
      if (first) pick.value = first;
    }

    /** A job stays with the scanner that listed it. */
    function entry(job, of) {
      const told = watch.telling(of, job.id);
      const go = told ? make('p', { className: 'flex min-h-11 items-center text-sm font-semibold text-heading', tabIndex: -1, data: { followed: '' } }, words.followed) : button(job.open ? words.follow : words.show, job.open ? 'follow' : 'show');
      if (!told) go.setAttribute('aria-label', shown(`${go.textContent} ${job.id}`));
      if (!told) go.onclick = () => (job.open ? watch.follow(of, job.id, job.transmits) : watch.open(of, job.id, job));
      // The scanner counts in its list with a delay; what the table already has is there.
      const { id, state: word, open, created, ...rest } = told ? { ...job, state: told.state || job.state, records: Math.max(told.records, job.records || 0) } : job;
      return make('li', { className: 'flex flex-wrap items-start justify-between gap-3 py-3', data: { job: id, live: open } },
        make('div', { className: 'grid min-w-0 flex-1 gap-1' }, make('p', { className: 'font-mono text-sm text-heading [overflow-wrap:anywhere]' }, id),
          make('p', { className: 'text-sm font-semibold text-heading' }, words.states[word] || word), facts({ created, ...rest })), go);
    }
    /** One job of the list anew, because it is followed, tells news or is no longer followed. */
    function renew(id) {
      const i = listed.findIndex((one) => one.id === id);
      if (i < 0) return;
      const [old, now] = [list.children[i], entry(listed[i], from)];
      const had = old.contains(document.activeElement);
      old.replaceWith(now);
      // Whoever pressed its button stands on the job still.
      if (had) now.lastElementChild.focus();
    }
    function draw(all, of) {
      [listed, from] = [all, of];
      // The list is made anew; the reader's place in it is not lost.
      const here = document.activeElement.closest('[data-jobs] [data-job]')?.dataset.job;
      list.replaceChildren(...all.map((job) => entry(job, of)));
      if (here) ([...list.children].find((one) => one.dataset.job === here)?.lastElementChild || again).focus();
      foreign.hidden = !all.some(({ state: word, ...rest }) => !words.states[word] || written(rest));
      warning.textContent = all.some((job) => job.open) ? words.one_at_a_time : '';
      readers.forEach((one) => one(all));
    }
    /**
     * Gives the jobs of a scanner; none when they cannot be read, and then says why. Only the last
     * answer for the chosen scanner is shown.
     */
    async function read(of = pick.value) {
      if (of !== pick.value) return operate('jobs', { remote: of }).then((told) => told.jobs, () => []);
      turn += 1;
      const mine = turn;
      const free = hold(again);
      let told = { jobs: [] };
      let failed = null;
      try {
        if (!scannerOf(of)) throw new Error(words.scanner_gone);
        told = await operate('jobs', { remote: of });
      } catch (e) {
        failed = e;
      }
      const all = told.jobs;
      if (mine !== turn) return all;
      free();
      draw(all, of);
      const text = told.more ? words.jobs_more : words.jobs_all;
      if (failed) tell(said, 'error', failed);
      else tell(said, 'done', all.length ? say(text, { n: number(all.length) }) : words.jobs_none);
      return all;
    }
    /** What the scanner before this one told goes at once. */
    function clear() {
      turn += 1;
      draw([], pick.value);
      tell(said, 'busy', words.asking);
    }
    again.onclick = () => read();
    const el = make('section', { className: 'panel grid min-w-0 content-start gap-4 p-4' },
      make('div', { className: 'flex flex-wrap items-center justify-between gap-3' }, under(words.jobs), again), said, foreign, list);
    return { el, pick, offer, read, clear, readers, warning, renew, listed: () => listed };
  })();

  /* ---- The views ---- */

  const engagement = (() => {
    const said = status('engagement');
    const out = make('div', {});
    async function read() {
      out.replaceChildren();
      try {
        const { state: word, ...rest } = await operate('engagement', {});
        // Whatever it is but valid, no scan starts.
        tell(said, word, words.engagements[word] || word, { bad: word !== 'valid' });
        out.replaceChildren(facts(rest));
      } catch (e) {
        tell(said, 'error', e);
      }
    }
    return { el: make('section', { className: 'panel grid min-w-0 gap-3 p-4', data: { engagement: '' } }, under(words.engagement), said, out), read };
  })();

  /** A plan names its scanner first. */
  async function ask(name, input) {
    const answer = await operate(name, input);
    return input.plan ? { remote: input.remote, ...answer } : answer;
  }
  /** What the server would refuse whatever is asked, because a mode is off, is told and not offered. */
  const shut = ({ needs }) => {
    const off = needs.find((mode) => link.hello[mode] === false);
    return off && note(say(words.mode_off, { mode: off }), 'shut');
  };

  function scan(operation) {
    const place = make('div', { className: 'min-w-0' });
    /** A form belongs to one scanner, from the plan to the job it starts. */
    function draw() {
      const remote = jobs.pick.value;
      place.replaceChildren(shut(operation) || form({
        schema: operation.input, value: operation.input.examples[0], op: operation.name, draft: operation.name, emits: true, without: ['remote'], closed: () => scannerOf(remote)?.start,
        async send(input) {
          // While a scan starts its form stays, so that the answer is read where it was asked for.
          const free = input.plan ? () => {} : hold(jobs.pick);
          try {
            return await ask(operation.name, { ...input, remote });
          } finally {
            free();
          }
        },
        show(answer, plan) {
          watch.follow(remote, answer.id, plan.transmits);
          jobs.read();
          return [note(say(words.started, { job: answer.id }), 'started')];
        },
      }));
    }
    draw();
    jobs.pick.addEventListener('change', draw);
    return [engagement.el, make('div', { className: 'grid gap-4 lg:grid-cols-2' },
      make('section', { className: 'panel grid min-w-0 content-start gap-4 p-4', data: { new: '' } }, under(words.new_scan), make('p', { className: 'text-sm' }, words.scan_about), jobs.warning, place), jobs.el), watch.el];
  }

  /** What hosts share, in a few words: ports, or a text by its service, its hash and its start. */
  const title = (one) => one.ports?.join(' ') || `${one.banner.service} ${one.banner.sha256.slice(0, 8)}`;
  const inCommon = (one) => (one.banner ? `${title(one)}: ${one.banner.untrusted_text}` : title(one));

  /** The groups as a drawing: a card for each host and each thing they share. */
  function projection(groups) {
    const nodes = [];
    const edges = [];
    groups.forEach((group, g) => {
      nodes.push(...group.hosts.map((host) => ({ id: `h${host}`, label: shown(host), role: 'core' })));
      nodes.push(...group.shared.map((one, i) => ({ id: `s${g}.${i}`, label: shown(title(one)), role: 'surface' })));
      group.hosts.forEach((host) => group.shared.forEach((_, i) => edges.push({ source: `h${host}`, target: `s${g}.${i}`, kind: 'peer' })));
    });
    return { nodes, edges };
  }

  /** The drawing stands beside the table, never in its place; too many cards say nothing. */
  function drawing(drawn, out, { about, instead }) {
    if (drawn.nodes.length > DRAWN) {
      out.append(note(say(words.too_many, { n: number(drawn.nodes.length) }), 'crowded'));
      return;
    }
    const id = fresh();
    const box = make('div', { className: 'h-96 w-full touch-pan-y overflow-hidden rounded-base bg-neutral-primary', tabIndex: 0, data: { graph: '' } });
    for (const [name, value] of Object.entries({ role: 'application', 'aria-label': about, 'aria-describedby': id })) box.setAttribute(name, value);
    const figure = make('figure', { className: 'panel p-4' },
      make('div', { className: 'flex flex-wrap justify-end gap-2', data: { graphTools: '' } }),
      make('div', { className: 'relative mt-3', data: { graphFrame: '' } }, box),
      make('p', { id, className: 'mt-2 text-sm' }, `${words.graph.light} ${words.graph.help}`));
    // It fills the screen, so the place beside the table is its parent's.
    out.append(make('div', { className: 'min-w-0 self-start' }, figure));
    window.weaponParts.graph().mount(figure, { box, data: drawn, words: { ...words.graph, instead }, files: ['elk.js', 'cytoscape.js', 'graph.js'].map((file) => `/editor/${file}`) });
  }

  function groups(all) {
    const line = (group) => make('tr', { className: 'border-t border-default align-top' },
      make('td', { className: 'p-3 font-mono' }, ...group.hosts.map((host) => make('div', {}, host))),
      make('td', { className: 'p-3 [overflow-wrap:anywhere]' }, ...group.shared.map((one) => make('div', {}, inCommon(one)))));
    const grid = make('table', { className: 'w-full text-sm text-heading', data: { groups: '' } },
      make('thead', {}, make('tr', {}, ...[words.hosts, words.share].map((text) => make('th', { className: HEAD, scope: 'col' }, text)))), make('tbody', {}, ...all.map(line)));
    return make('div', { className: 'well min-w-0 self-start' }, grid);
  }

  /** A caveat in the page's words, with the names its fields have here; one it has no words for in the server's. */
  function caveat({ code: name, values, says }) {
    const sides = { before: words.before, after: words.after, opened: words.opened, closed: words.closed };
    if (!words.caveat[name]) return quoted(says);
    const named = Object.entries(values).map(([key, value]) => [key, sides[value] || number(value)]);
    return say(words.caveat[name], { ...sides, ...Object.fromEntries(named) });
  }

  function compare() {
    const choose = (name) => make('select', { className: 'control', data: { [name]: '' } });
    const sides = { before: choose('before'), after: choose('after') };
    const go = button(words.compare, 'compare', 'btn btn-main');
    const said = status('compare');
    const out = make('div', { className: 'grid min-w-0 gap-6', data: { compared: '' } });
    // An answer is about the two jobs that were chosen when it was asked for, and about no others.
    let turn = 0;
    const clear = () => {
      turn += 1;
      out.replaceChildren();
      tell(said, 'none', '');
    };
    jobs.pick.addEventListener('change', clear);
    for (const [name, el] of Object.entries(sides)) {
      el.onchange = () => {
        clear();
        remember({ [name]: el.value });
      };
      jobs.readers.push((all) => {
        const kept = asked.get(name) || '';
        const label = (job) => [job.created && moment(job.created), words.states[job.state] || job.state, plain(job.ranges ?? ''), job.id].filter(Boolean).join(' · ');
        const listed = all.map((job) => make('option', { value: job.id }, label(job)));
        // A linked job may be older than the list.
        const old = kept && !all.some((job) => job.id === kept) ? [make('option', { value: kept }, kept)] : [];
        el.replaceChildren(make('option', { value: '' }, words.choose), ...old, ...listed);
        el.value = kept;
      });
    }
    go.onclick = async () => {
      const free = hold(go);
      const input = { remote: jobs.pick.value, before: sides.before.value, after: sides.after.value };
      clear();
      if (!input.before || !input.after) {
        tell(said, 'error', words.choose_both);
        free();
        return;
      }
      const mine = turn;
      tell(said, 'busy', words.asking);
      try {
        const answer = await operate('compare', input);
        if (mine !== turn) return;
        tell(said, 'done', words.answered);
        const parts = [make('h3', { className: 'font-semibold text-heading [overflow-wrap:anywhere]', data: { pair: '' } }, say(words.compared, input))];
        if (answer.caveats.length) parts.push(under(words.caveats), make('ul', { className: 'list-disc pl-5', data: { caveats: '' } }, ...answer.caveats.map((one) => make('li', { data: { caveat: one.code } }, caveat(one)))));
        if (answer.not_grouped) parts.push(note(make('span', {}, `${words.not_grouped}: `, quoted(answer.not_grouped)), 'ungrouped'));
        // Only some scanners tell that a port gave no answer.
        for (const name of ['opened', 'closed', ...(answer.unanswered.length ? ['unanswered'] : [])]) {
          const ports = table(name, words[name]);
          ports.add(name === 'unanswered' ? answer[name].map((one) => ({ ...one, open_in: words[one.open_in] })) : answer[name]);
          parts.push(under(`${words[name]}: ${number(answer[name].length)}`), answer[name].length ? ports.el : note(words.none_changed, 'none'));
        }
        const both = make('div', { className: 'grid min-w-0 gap-4 lg:grid-cols-2' });
        out.append(...parts, under(words.groups), note(answer.groups.length ? words.groups_about : words.groups_none, 'grouped'), both);
        if (answer.groups.length) {
          if (answer.groups.some((group) => group.shared.some((one) => one.banner))) both.before(strangers());
          both.append(groups(answer.groups));
          drawing(projection(answer.groups), both, { about: words.graph_about, instead: words.graph_instead });
        }
      } catch (e) {
        if (mine === turn) tell(said, 'error', e);
      } finally {
        free();
      }
    };
    return [make('section', { className: 'panel grid min-w-0 gap-4 p-4' }, make('p', { className: 'text-sm' }, words.compare_about),
      make('div', { className: 'grid gap-4 sm:grid-cols-2' }, field(words.before, sides.before), field(words.after, sides.after)), row(go), said, out)];
  }

  /** One thing that can be asked: closed, it says its name and effect; its form is made on opening. */
  function entry(name, effect, about, build) {
    const body = make('div', { className: 'grid min-w-0 gap-4 border-t border-default p-4' });
    const el = make('details', { className: 'panel min-w-0', data: { entry: name } },
      make('summary', { className: 'flex min-h-11 cursor-pointer flex-wrap items-center gap-x-3 px-4 py-2' },
        make('span', { className: 'font-mono font-semibold text-heading [overflow-wrap:anywhere]' }, name), make('span', { className: 'text-sm' }, words.effects[effect] || effect)), body);
    el.addEventListener('toggle', () => body.replaceChildren(make('p', { className: 'text-sm' }, ...about), ...build()), { once: true });
    return el;
  }

  function operations(all) {
    /** What can be done with a tool: a form when it may be called, otherwise the reason. */
    function using(tool) {
      const { remote, name, effect } = tool;
      const undecided = { waits: words.tool_waits, changed: words.tool_changed }[tool.decision];
      if (undecided) return [note(say(undecided, { remote }), 'closed')];
      if (!tool.permitted) return [note(words.not_permitted, 'closed')];
      if (tool.too_long) return [note(say(words.tool_too_long, { bytes: number(tool.too_long) }), 'closed')];
      if (tool.inputSchema) return [form({ schema: tool.inputSchema, name, draft: `${remote}/${name}`, effect, send: (args) => operate('call', { remote, tool: name, args }), show: (told) => [strangers(), code(told)] })];
      // A search tells no schema.
      const place = make('div', { className: 'grid min-w-0 gap-4' });
      const said = status('contract');
      const read = button(words.tool_read, 'contract');
      read.onclick = async () => {
        const free = hold(read);
        tell(said, 'busy', words.asking);
        try {
          const [whole] = (await operate('read_tools', { tools: [tool.id] })).tools;
          place.replaceChildren(make('p', { className: 'text-sm' }, whole.description || ''), ...using(whole));
        } catch (e) {
          tell(said, 'error', e);
        }
        free();
      };
      place.append(row(read), said);
      return [place];
    }
    /** What an answer with tools shows: each as an entry, and a button for the page after it. */
    function tools(answer, input, name) {
      const one = (tool) => entry(answer.remote ? tool.name : tool.id, tool.effect, [tool.description ?? tool.about ?? ''], () => using(tool));
      const els = answer.tools.map(one);
      if (answer.found === 0) els.push(note(say(words.tools_none, { all: words.labels.all }), 'none'));
      for (const { remote } of answer.unanswered || []) els.push(note(say(words.tools_unanswered, { remote }), 'unanswered'));
      if (answer.next) {
        const said = status('more');
        const more = button(words.tools_more, 'more');
        const line = make('div', { className: 'grid gap-2' }, row(more), said);
        more.onclick = async () => {
          const free = hold(more);
          tell(said, 'busy', words.asking);
          try {
            const next = { ...input, after: answer.next };
            line.replaceWith(...tools(await operate(name, next), next, name));
          } catch (e) {
            tell(said, 'error', e);
          }
          free();
        };
        els.push(line);
      }
      return els;
    }
    /**
     * The example with what this server has: its scanner and its jobs. An example that names
     * anything else, a tool or a library, is not one that could be sent here, and stays out.
     */
    function known(example) {
      const [last, earlier] = jobs.listed().map((job) => job.id);
      const here = { remote: jobs.pick.value, job: last, after: last, before: earlier };
      const names = Object.keys(example).filter((key) => typeof example[key] === 'string');
      const found = Object.fromEntries(names.filter((key) => here[key]).map((key) => [key, here[key]]));
      return names.every((key) => key in found) ? { ...example, ...found } : found;
    }
    /** The same call on every surface, as webmcp.js writes it: shown as soon as that is there. */
    function calls(name, value) {
      const el = make('details', { className: 'well min-w-0', hidden: true, data: { calls: '' } }, make('summary', { className: 'flex min-h-11 cursor-pointer items-center px-4' }, words.calls));
      agent.here.then(() => {
        const tool = link.hello.page_tools.find((one) => one._meta['weapon/operation'] === name);
        if (!tool) return; // no agent is offered it, so there are no calls to show
        el.append(...Object.entries(window.weaponTools.samples(name, tool.name, value)).map(([surface, text]) => make('div', { className: 'grid min-w-0 gap-1 border-t border-default p-4', data: { call: surface } },
          make('p', { className: 'mark' }, surface), code(text, `${surface}: ${name}`))));
        el.hidden = false;
      });
      return el;
    }
    const every = make('a', { className: 'inline-flex min-h-11 items-center font-medium text-fg-brand underline', href: root.dataset.api, data: { api: '' } }, words.operations_every);
    return [make('p', { className: 'text-sm' }, say(words.operations_about, { n: number(all.length) })), row(every), agent.said, agent.gap, ...all.map((one) => entry(one.name, one.effect, rich(words.asks[one.name] || one.about), () => {
      const { properties = {}, examples: [example = {}] = [] } = one.input;
      const value = known(example);
      let sent = {};
      return [shut(one) || form({
        schema: one.input, value, op: one.name, draft: `operations/${one.name}`, effect: one.effect, emits: one.effect === 'emit' && 'plan' in properties, send: (input) => { sent = input; return ask(one.name, input); },
        // What asks for nothing is told by weapon itself; the rest brings answers of other programs.
        show: (told) => [...(Object.keys(properties).length ? [strangers()] : []), ...(Array.isArray(told.tools) ? tools(told, sent, one.name) : [code(told)])],
      }), calls(one.name, { ...example, ...value })];
    }))];
  }

  /** The cases have a script of their own (desk.js), brought when somebody opens them. */
  const cases = (() => {
    const place = make('div', { className: 'grid min-w-0 gap-4', tabIndex: -1 });
    const gap = window.weaponParts.gap(words.graph.again, () => open());
    let desk = null;
    async function open() {
      if (!link.hello || bodies.cases.hidden) return;
      const { introspect, operations: all } = link.hello;
      if (!introspect) {
        place.replaceChildren(note(words.no_look, 'none'));
        return;
      }
      try {
        await load('/editor/desk.js');
      } catch {
        gap.say(words.desk.unbrought);
        return;
      }
      if (gap.leave()) place.focus();
      desk ||= window.weaponDesk({ make, write, say, number, note, under, button, row, status, tell, hold, moment, strangers, field, form, forget: (draft) => drafts.write(draft, {}), operate, code, drawing, remember, asked, words, lang, inputs: Object.fromEntries(all.map((one) => [one.name, one.input])) });
      place.replaceChildren(desk.el);
      desk.open();
    }
    return { el: make('div', { className: 'grid min-w-0 gap-4' }, gap.el, place), open };
  })();

  /* ---- The page ---- */

  const bodies = Object.fromEntries(VIEWS.map((name) => [name, make('div', { className: 'grid min-w-0 gap-4', hidden: true, data: { view: name } })]));
  const tabs = VIEWS.map((name) => make('button', { type: 'button', className: 'pickable min-h-11 px-4', data: { tab: name } }, words[name]));
  function turn(view) {
    tabs.forEach((tab) => {
      const here = tab.dataset.tab === view;
      if (here) tab.setAttribute('aria-current', 'page');
      else tab.removeAttribute('aria-current');
      bodies[tab.dataset.tab].hidden = !here;
    });
    remember({ view });
    if (view === 'cases') cases.open();
  }
  tabs.forEach((tab) => { tab.onclick = () => turn(tab.dataset.tab); });

  async function refresh() {
    if (!link.hello?.scanners.length) return [];
    engagement.read();
    return jobs.read();
  }

  /** The job in the address, opened as soon as the server lets this page read, and once. */
  async function arrive() {
    const [remote, wanted] = [jobs.pick.value, asked.get('job')];
    const listed = await refresh();
    // Whoever chose something else in the meantime keeps it.
    if (!remote || !wanted || ['missing', 'stale'].includes(token.dataset.kind) || remote !== jobs.pick.value || wanted !== asked.get('job') || watch.has(wanted)) return;
    const known = listed.find((one) => one.id === wanted);
    if (known?.open) watch.follow(remote, wanted, known.transmits);
    else watch.open(remote, wanted, known || { state: words.unlisted });
  }

  /** The first `hello` says what there is; the page is made from it once. */
  async function begin() {
    const { operations: all, scanners, introspect } = link.hello;
    const none = () => [note(introspect ? words.no_scanner : words.no_look, 'none')];
    jobs.offer(scannerOf(asked.get('remote'))?.name);
    root.append(make('datalist', { id: 'scanners' }, ...scanners.map(({ name }) => make('option', { value: name }))));
    chooser.hidden = !scanners.length;
    bodies.scan.append(heading(words.scan), ...(scanners.length ? scan(all.find((one) => one.name === 'scan')) : none()));
    bodies.compare.append(heading(words.compare), ...(scanners.length ? compare() : none()));
    bodies.cases?.append(heading(words.cases), cases.el);
    bodies.operations.append(heading(words.operations_title), ...operations(all));
    if (!key.value) tell(token, 'missing', words.no_token);
    if (bodies.cases) cases.open();
    await arrive();
  }

  const nav = make('nav', { className: 'flex flex-wrap gap-2' }, ...tabs);
  nav.setAttribute('aria-label', words.views);
  root.append(make('section', { className: 'panel grid gap-3 p-4' }, linked, token), agent.calls, nav, ...Object.values(bodies));
  key.addEventListener('change', () => {
    arrive();
    if (bodies.cases) cases.open();
  });
  jobs.pick.addEventListener('change', () => {
    remember({ remote: jobs.pick.value, job: '', before: '', after: '' });
    jobs.clear();
    refresh();
  });
  turn(VIEWS.includes(asked.get('view')) ? asked.get('view') : 'scan');
  dial();
})();
