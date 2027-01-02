/*
 * weapon — the cases of `weapon serve`: what a client handed over, what is said about it, who
 * reviewed that, and the report. The console (console.js) brings this script when somebody opens
 * the view, and gives it its elements, its forms and its way to ask the server.
 *
 * Nothing here knows a kind of statement, an outcome or a service. The server brings them with
 * their words (`words.case`, from weapon-cases) and every form comes from the schema of its operation.
 *
 * Every citation leads to its place in the material, and every place back to what cites it. The
 * address holds the case, the part and the place, so a link leads to the same view.
 */
(function () {
  'use strict';

  const { kept, keep } = window.weaponParts;
  const PARTS = ['overview', 'statements', 'timeline', 'relations', 'artifacts', 'runs', 'custody', 'report'];
  const MORE = 50; // entries drawn at once
  const BEFORE = 3; // lines shown above a cited one
  const LINES = { asserted: 'plain', derived: 'surface', candidate: 'peer' }; // how sure a relation is, as graph.js draws it
  const VERDICTS = { holds: 'holds', 'cannot tell': 'unknown', BROKEN: 'broken' }; // as weapon-verify says them
  const PLACE = /^(a\d+)(?:#L(\d+)(?:-(\d+))?|#P\d+)?$/;

  window.weaponDesk = (kit) => {
    const { make, write, say, number, note, under, button, row, status, tell, hold, moment, strangers, field, form, forget, operate, code, drawing, remember, asked, lang, inputs } = kit;
    const words = kit.words.desk;
    const told = kit.words.case;
    /** The case on the page: its answers are read once, until something in it changes. */
    const now = { id: '', part: PARTS[0], at: '', turn: 0, read: new Map(), texts: new Map(), orders: [], sealed: null };

    /* ---- Elements ---- */

    const list = (name, ...all) => make('ul', { className: 'grid min-w-0 gap-3', data: { [name]: '' } }, ...all);
    const badge = (text, bad) => make('span', { className: `rounded-base border px-2 py-0.5 text-sm font-medium ${bad ? 'border-danger-subtle text-fg-danger-strong' : 'border-default-medium text-heading'}` }, text);
    const id = (text) => make('span', { className: 'font-mono text-sm font-semibold text-heading' }, text);
    /** Name and value; a value is a text or elements, and what is empty is left out. */
    const pairs = (all) => make('dl', { className: 'grid grid-cols-[minmax(0,max-content)_minmax(0,1fr)] items-baseline gap-x-4 gap-y-1 text-sm' },
      ...all.filter(([, value]) => value && value.length !== 0).flatMap(([name, value]) => [make('dt', {}, name), make('dd', { className: 'min-w-0 text-heading [overflow-wrap:anywhere]' }, ...[value].flat())]));
    /** Closed it is one line; what it holds is made when it is opened. */
    function fold(name, title, build, open = false) {
      const body = make('div', { className: 'grid min-w-0 gap-4 border-t border-default p-4' });
      const el = make('details', { className: 'panel min-w-0', data: { fold: name } }, make('summary', { className: 'flex min-h-11 cursor-pointer items-center px-4 font-semibold text-heading' }, title), body);
      el.addEventListener('toggle', () => body.replaceChildren(...build()), { once: true });
      el.open = open;
      return el;
    }
    /** The first entries, up to the wanted one, and a button for the next. */
    function some(name, all, draw, wanted = -1) {
      const el = list(name);
      let shown = 0;
      const more = button('', 'more');
      function add(n) {
        el.append(...all.slice(shown, shown + n).map(draw));
        shown = Math.min(all.length, shown + n);
        more.hidden = shown === all.length;
        write(more, say(words.more, { n: number(all.length - shown) }));
      }
      more.onclick = () => {
        const first = shown;
        add(MORE);
        el.children[first].focus();
      };
      add(Math.max(MORE, wanted + 1));
      return [el, more];
    }
    const address = (part, at) => `${location.pathname}?${new URLSearchParams({ lang, view: 'cases', case: now.id, part, ...(at && { at }) })}`;
    /** A real link: it opens in another tab as well, and here it asks only for what it needs. */
    function link(part, at, text = at) {
      const el = make('a', { href: address(part, at), className: 'inline-flex min-h-11 min-w-11 items-center text-fg-brand underline [overflow-wrap:anywhere]', data: { to: at } }, text);
      el.onclick = (event) => {
        if (event.ctrlKey || event.metaKey || event.shiftKey) return;
        event.preventDefault();
        go(part, at);
      };
      return el;
    }
    const links = (part, all) => all.map((at) => make('span', { className: 'me-3 inline-block' }, link(part, at)));
    const both = (text) => text[lang];

    /* ---- Asking ---- */

    /** Everything of one kind that the case holds, page by page. */
    function all(view) {
      const { id: of, read } = now;
      if (!read.has(view)) {
        const whole = (async () => {
          const found = [];
          for (let offset = 0; offset !== null;) {
            const page = await operate('case', { case: of, view, offset });
            if (view === 'overview') return page.shown;
            found.push(...page.shown);
            offset = page.next;
          }
          if (view === 'statements') {
            now.texts = new Map(found.map((one) => [one.id, one.text]));
            now.orders = await all('orders');
          }
          return found;
        })();
        whole.catch(() => read.delete(view));
        read.set(view, whole);
      }
      return read.get(view);
    }

    /**
     * The form of an operation on this case. The names of the reader and the reviewer stay for the
     * next form; what was sent does not. `then` says where the answer is seen.
     */
    function ask(name, { schema = inputs[name], value = {}, without = [], fixed = {}, then }) {
      const draft = `cases/${now.id}/${name}/${Object.values(fixed).join('/')}`;
      return form({
        schema, value: { by: kept('weapon-by') || undefined, ...value }, op: name, draft, effect: 'change', without: ['case', ...without],
        async send(input) {
          if (input.by) keep('weapon-by', input.by);
          return operate(name, { ...(inputs[name].properties.case && { case: now.id }), ...fixed, ...input });
        },
        show(answer) {
          forget(draft);
          now.read.clear();
          then(answer);
          return [];
        },
      });
    }
    /** A path or a hash under its name; it breaks anywhere. */
    const long = (name, text) => make('p', { className: 'grid gap-1 text-sm' }, name, make('code', { className: 'font-mono text-heading [overflow-wrap:anywhere]' }, text));
    /** The same schema with other choices for some of its fields. */
    const narrow = (schema, properties, required = schema.required) => ({ ...schema, required, properties: { ...schema.properties, ...properties } });

    /* ---- One statement ---- */

    const word = (kind) => told.kinds[kind].word;
    const title = (one) => `${one.id} ${one.text}`;
    const gone = (one) => one.replaced_by || ['rejected', 'cancelled'].includes(one.state);
    /** A fact in the words of a report; one that names a statement leads to it. */
    function fact(one, { name, holds }) {
      const value = one.facts[name];
      if (holds === 'item') return link('statements', value, `${value} ${now.texts.get(value)}`);
      return holds.one_of ? told.values[value] : value;
    }

    function review(one, ways) {
      const { to } = inputs.review.properties;
      const schema = narrow(inputs.review, { to: { ...to, enum: ways, called: told.states } });
      return fold('review', words.review, () => [ask('review', { schema, without: ['item'], fixed: { item: one.id }, then: () => go('statements', one.id) })]);
    }

    /** What was sent for an action, what became of it, and the form that sends it once more. */
    function measures(one) {
      if (!one.facts.measure) return [];
      const sent = now.orders.filter((each) => each.item === one.id);
      // An order without any word is one whose answer was lost.
      const stage = (each) => told.stages[[{ stage: 'not_known' }, ...each.told].at(-1).stage];
      const order = (each) => {
        const said = status(each.id);
        const look = button(words.measure_state, 'measure-state');
        look.onclick = async () => {
          const free = hold(look);
          try {
            await operate('measure_state', { case: now.id, order: each.id });
            now.read.clear();
            go('statements', one.id);
          } catch (e) {
            tell(said, 'error', e);
          }
          free();
        };
        return make('li', { className: 'grid min-w-0 gap-2 border-s-2 border-default-strong ps-4', data: { order: each.id } },
          make('div', { className: 'flex flex-wrap items-center gap-2' }, id(each.id), badge(stage(each).word, stage(each).on), badge([each.system, each.simulated && words.simulated].filter(Boolean).join(', ')), make('span', { className: 'text-sm' }, `${each.by} (${words.token_of} ${each.who.id}), ${moment(each.at)}: ${each.why}`)),
          ...each.told.map((heard) => make('p', { className: 'text-sm' }, `${moment(heard.at)}: ${told.stages[heard.stage].word}. `, make('span', { lang: 'en' }, heard.why), ' ', ...links('artifacts', heard.answer ? [heard.answer] : []))),
          ...(stage(each).on ? [row(look), said] : []));
      };
      const may = one.state === 'authorized' && !one.replaced_by && (!sent.length || stage(sent.at(-1)).again);
      return [
        ...(sent.length ? [list('orders', ...sent.map(order))] : []),
        ...(may ? [fold('measure', words.measure, () => [note(words.measure_about, 'about'), ask('measure', { without: ['action'], fixed: { action: one.id }, then: () => go('statements', one.id) })])] : []),
      ];
    }

    function statement(one) {
      const kind = told.kinds[one.kind];
      const ways = one.replaced_by ? [] : kind.ways[one.state];
      const here = now.at === one.id;
      return make('li', { className: `panel grid min-w-0 gap-2 p-4 ${here ? 'border-s-4 border-s-brand' : ''}`, tabIndex: -1, data: { statement: one.id } },
        make('div', { className: 'flex flex-wrap items-center gap-2' }, id(one.id), badge(kind.word), badge(told.states[one.state], one.state === 'draft'), ...(one.replaced_by ? [make('span', { className: 'text-sm' }, `${words.replaced_by} `, link('statements', one.replaced_by))] : [])),
        make('p', { className: 'text-heading [overflow-wrap:anywhere]' }, one.text),
        pairs([
          ...kind.facts.filter(({ name }) => one.facts[name]).map((of) => [told.facts[of.name], fact(one, of)]),
          [words.supports, links('artifacts', one.supports)],
          [words.contradicts, links('artifacts', one.contradicts)],
          [words.replaces, one.replaces && link('statements', one.replaces)],
          [words.by, `${one.by}, ${moment(one.at)}`],
          ...one.reviews.map((each) => [told.states[each.to], [`${each.by}, ${moment(each.at)}: ${each.why} `, ...links('artifacts', each.supports)]]),
        ]),
        ...measures(one),
        ...(ways.length ? [review(one, ways)] : []));
    }

    /** First the kind, then a form that asks for the facts of that kind and offers what each may hold. */
    function stating(items, place) {
      const pick = make('select', { className: 'control', data: { kind: '' } }, make('option', { value: '' }, words.choose_kind), ...Object.keys(told.kinds).map((kind) => make('option', { value: kind }, word(kind))));
      const space = make('div', { className: 'min-w-0' });
      const { facts, replaces } = inputs.state.properties;
      const standing = items.filter((one) => !gone(one));
      const which = (those) => ({ enum: those.map((one) => one.id), called: Object.fromEntries(those.map((one) => [one.id, title(one)])) });
      pick.onchange = () => {
        const kind = told.kinds[pick.value];
        if (!kind) {
          space.replaceChildren();
          return;
        }
        const own = Object.fromEntries(kind.facts.map(({ name, holds }) => {
          const { description } = facts.properties[name];
          if (holds === 'item') return [name, { description, ...which(standing.filter((one) => one.kind !== 'event')) }];
          return [name, holds.one_of ? { description, enum: holds.one_of, called: told.values } : { type: 'string', description }];
        }));
        const needed = kind.facts.filter((one) => one.required).map((one) => one.name);
        const schema = narrow(inputs.state, {
          facts: { ...facts, properties: own, required: needed },
          replaces: { ...replaces, ...which(standing.filter((one) => one.kind === pick.value)) },
        }, [...inputs.state.required, ...(kind.cites ? ['supports'] : [])]);
        space.replaceChildren(ask('state', { schema, value: place && { supports: [place] }, without: ['kind'], fixed: { kind: pick.value }, then: (answer) => go('statements', answer.id) }));
      };
      return [field(words.kind, pick), space];
    }

    /* ---- The parts of a case ---- */

    const VIEW = {
      async overview() {
        const whole = await all('overview');
        const { steps, lacks, registers } = whole.stands;
        const beside = lacks.filter((one) => told.lacks[one]);
        const step = (one) => make('li', { className: 'flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-1 py-2', data: { step: one.id, done: String(one.done) } },
          badge(one.done ? words.step_done : one.optional ? words.step_optional : words.step_open, !one.done && !one.optional), make('span', { className: 'min-w-0 flex-1 [overflow-wrap:anywhere]' }, both(one.about)), make('span', { className: 'mark' }, `${number(one.have)}/${number(one.least)}`));
        const register = (one) => make('li', { className: 'flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-1 py-2', data: { register: one.id, done: String(one.done) } },
          badge(one.access === 'shown' ? words.access.shown : one.done ? words.register_asked : one.optional ? words.step_optional : words.step_open, !one.done && !one.optional),
          make('span', { className: 'min-w-0 flex-1 basis-40 [overflow-wrap:anywhere]' }, both(one.name), one.outcome ? `: ${told.outcomes[one.outcome].word}` : ''), make('span', { className: 'mark' }, `${number(one.have)}/${number(one.least)}`));
        return [
          ...(steps.length ? [under(words.steps), make('ul', { className: 'divide-y divide-default' }, ...steps.map(step))] : [note(words.no_service, 'free')]),
          ...(registers.length ? [under(words.registers), make('ul', { className: 'divide-y divide-default' }, ...registers.map(register))] : []),
          ...(beside.length ? [under(words.lacks), make('ul', { className: 'list-disc pl-5', data: { lacks: '' } }, ...beside.map((one) => make('li', {}, told.lacks[one])))] : []),
          pairs([
            [words.artifacts, link('artifacts', '', number(whole.artifacts))], [words.statements, link('statements', '', number(whole.statements))],
            [words.runs, link('runs', '', number(whole.runs))], [words.sources, whole.sources.together && told.outcomes[whole.sources.together].together],
            [words.head, [`${number(whole.lines)} · `, make('code', { className: 'font-mono' }, whole.head)]],
          ]),
          fold('forget', words.forget, () => [note(words.forget_about, 'last'), ask('forget_case', { then: () => leave() })]),
        ];
      },

      async statements(at) {
        const items = await all('statements');
        const place = PLACE.test(at) ? at : '';
        const groups = [
          ['all', words.every, () => true],
          ['draft', words.unreviewed, (one) => one.state === 'draft' && !one.replaced_by],
          ...told.parts.map(({ title: name, kinds }) => [kinds[0], name, (one) => kinds.includes(one.kind)]),
          ['event', word('event'), (one) => one.kind === 'event'],
        ].map(([name, label, fits]) => [name, label, items.filter(fits)]);
        const pick = make('select', { className: 'control', data: { only: '' } }, ...groups.map(([name, label, those]) => make('option', { value: name }, `${label} (${number(those.length)})`)));
        const space = make('div', { className: 'grid min-w-0 gap-3' });
        function draw() {
          const [, , those] = groups.find(([name]) => name === pick.value);
          space.replaceChildren(...(those.length ? some('statements', those, statement, those.findIndex((one) => one.id === at)) : [note(words.none, 'none')]));
        }
        pick.onchange = draw;
        draw();
        return [fold('state', words.state, () => stating(items, place), Boolean(place)), field(words.show, pick), space];
      },

      async timeline() {
        const events = await all('timeline');
        const event = (one) => make('li', { className: 'grid min-w-0 gap-1 border-s-2 border-default-strong ps-4', tabIndex: -1, data: { event: one.id } },
          make('p', { className: 'flex flex-wrap items-center gap-2' }, make('time', { className: 'font-mono text-sm text-heading', dateTime: one.facts.at }, one.facts.at), link('statements', one.id), badge(told.states[one.state], one.state === 'draft')),
          make('p', { className: 'text-heading [overflow-wrap:anywhere]' }, one.text),
          pairs([...told.kinds.event.facts.filter(({ name }) => name !== 'at' && one.facts[name]).map((of) => [told.facts[of.name], fact(one, of)]), [words.supports, links('artifacts', one.supports)]]));
        return events.length ? [note(words.timeline_about, 'about'), ...some('events', events, event)] : [note(words.timeline_none, 'none')];
      },

      async relations() {
        const items = (await all('statements')).filter((one) => !gone(one));
        const those = items.filter((one) => one.kind === 'relation');
        if (!those.length) return [note(words.relations_none, 'none')];
        const ends = new Set(those.flatMap((one) => [one.facts.from, one.facts.to]));
        const name = (one) => (one.text.length > 48 ? `${one.text.slice(0, 47)}…` : one.text);
        // An end that was corrected since still stands in the drawing: the relation names it.
        const nodes = (await all('statements')).filter((one) => ends.has(one.id)).map((one) => ({ id: one.id, label: name(one), role: 'core', href: address('statements', one.id) }));
        const edges = those.map((one) => ({ source: one.facts.from, target: one.facts.to, kind: LINES[one.facts.standing] }));
        const drawn = make('div', { className: 'min-w-0' });
        drawing({ nodes, edges }, drawn, { about: words.graph_about, instead: words.graph_instead });
        return [note(words.lines, 'legend'), drawn, ...some('statements', those, statement)];
      },

      async artifacts(at) {
        const [artifacts, items] = [await all('artifacts'), await all('statements')];
        const [, open] = PLACE.exec(at) || [];
        const cites = (one, of) => [...one.supports, ...one.contradicts, ...one.reviews.flatMap((each) => each.supports)].some((place) => place.split('#')[0] === of);
        const { kind } = inputs.take_over.properties;
        const taking = narrow(inputs.take_over, { kind: { ...kind, called: Object.fromEntries(Object.entries(told.acquisitions).map(([name, one]) => [name, one.word])) } });
        const artifact = (one) => {
          const said = items.filter((each) => cites(each, one.id));
          const made = artifacts.filter((each) => each.made?.from.includes(one.id));
          return make('li', { className: 'panel grid min-w-0 gap-2 p-4', tabIndex: -1, data: { artifact: one.id } },
            make('div', { className: 'flex flex-wrap items-center gap-2' }, id(one.id), make('span', { className: 'min-w-0 text-heading [overflow-wrap:anywhere]' }, one.name), badge(one.made ? words.derived : words.original)),
            pairs([
              [words.media, `${one.media}, ${number(one.bytes)} B`], [words.source, one.source], [words.acquired, one.acquired],
              [words.made_from, one.made && [...links('artifacts', one.made.from), link('runs', one.made.run)]], [words.gave, links('artifacts', made.map((each) => each.id))],
              [words.cited, links('statements', said.map((each) => each.id))], ['SHA-256', make('code', { className: 'font-mono' }, one.sha256)],
            ]),
            row(link('artifacts', one.id, words.open)),
            fold('copy', words.copy, () => [note(words.copy_about, 'about'), ask('working_copy', { without: ['artifact'], fixed: { artifact: one.id }, then(answer) {
              now.copied = answer;
              go('runs', answer.run);
            } })]),
            fold('read', words.read, () => [ask('read_evidence', { without: ['artifact'], fixed: { artifact: one.id }, then: (answer) => go('runs', answer.run) })]));
        };
        return [
          ...(open ? [await viewer(at, items)] : []),
          fold('add', words.add, adding),
          fold('take', words.take, () => [note(words.take_about, 'about'), ask('take_over', { schema: taking, then: (answer) => go('artifacts', answer.id) })]),
          ...(artifacts.length ? some('artifacts', artifacts, artifact) : [note(words.artifacts_none, 'none')]),
        ];
      },

      async runs(at) {
        const runs = await all('runs');
        const { sources, stands } = await all('overview');
        const run = (one) => {
          const outcome = told.outcomes[one.outcome];
          return make('li', { className: `panel grid min-w-0 gap-2 p-4 ${one.id === at ? 'border-s-4 border-s-brand' : ''}`, tabIndex: -1, data: { run: one.id, whole: String(outcome.whole) } },
            make('div', { className: 'flex flex-wrap items-center gap-2' }, id(one.id), make('span', { className: 'min-w-0 text-heading [overflow-wrap:anywhere]' }, `${one.tool} ${one.version}`), badge(outcome.word, !outcome.whole)),
            pairs([[words.scope, one.scope], [words.limits, one.limits], [words.material, links('artifacts', one.inputs)], [words.asked_by, one.by], [words.ended, moment(one.ended)]]));
        };
        const { outcome } = inputs.source.properties;
        // A service with registers offers them by name; any other source is still written by hand.
        const names = stands.registers.filter((one) => one.access !== 'shown').map((one) => both(one.name));
        const schema = narrow(inputs.source, { ...(names.length ? { source: { ...inputs.source.properties.source, list: 'registers' } } : {}), outcome: { ...outcome, called: Object.fromEntries(Object.entries(told.outcomes).map(([name, one]) => [name, one.word])) } });
        return [
          ...(sources.together ? [note(told.outcomes[sources.together].together, 'together')] : []),
          ...(now.copied?.folder ? [make('section', { className: 'panel grid min-w-0 gap-3 p-4', data: { copied: '' } }, under(words.copied), long(words.folder, now.copied.folder), ...now.copied.files.map((one) => long(one.name, one.sha256)))] : []),
          make('datalist', { id: 'registers' }, ...names.map((value) => make('option', { value }))),
          fold('source', words.ask_source, () => [note(words.ask_source_about, 'about'), ask('source', { schema, value: { at: new Date().toISOString() }, then: (answer) => go('runs', answer.id) })]),
          ...(runs.length ? some('runs', runs, run, runs.findIndex((one) => one.id === at)) : [note(words.runs_none, 'none')]),
        ];
      },

      /** The way of the material, who outside confirmed how much of it, and what a recipient gets. */
      async custody() {
        const [steps, whole] = [await all('custody'), await all('overview')];
        const { confirmed, lines } = whole;
        const leads = { a: 'artifacts', x: 'runs' };
        const step = ({ what, id: of, who, entered, handling: one }) => make('li', { className: 'grid min-w-0 gap-1 border-s-2 border-default-strong ps-4', data: { way: of, what } },
          make('p', { className: 'flex flex-wrap items-center gap-2' }, badge(told.steps[what]), leads[of[0]] ? link(leads[of[0]], of) : id(of), make('span', { className: 'text-sm' }, moment(entered))),
          pairs([
            [words.shown_by, who ? `${who.id}${who.for ? `, ${say(words.acts_for, { name: who.for })}` : ''}` : words.shown_none],
            ...(one ? [[words.done_by, one.by], [words.done_to, one.to], [words.done_at, one.at], [words.done_why, one.why], [words.confirms, one.of], [words.keep_days, one.keep_days && number(one.keep_days)], [words.material, links('artifacts', one.artifacts)]] : []),
          ]));
        const after = (answer) => {
          now.sealed = answer;
          go('custody');
        };
        const { act, of } = inputs.handle.properties;
        const handed = steps.filter((one) => one.what === 'handed_over');
        const handling = narrow(inputs.handle, { act: { ...act, called: told.steps }, of: { ...of, enum: handed.map((one) => one.id), called: Object.fromEntries(handed.map((one) => [one.id, `${one.id} ${one.handling.to}`])) } });
        const { statement: said, signature } = inputs.witness.properties;
        const long = { contentMediaType: 'text/plain' };
        const brought = narrow(inputs.witness, { statement: { ...said, ...long }, signature: { ...signature, ...long } }, ['case', 'statement', 'signature']);
        return [
          note(confirmed ? say(words.confirmed, { name: confirmed.by, n: number(confirmed.lines), all: number(lines), at: moment(confirmed.at) }) : words.confirmed_none, 'confirmed'),
          ...(confirmed && confirmed.lines < lines ? [note(say(words.unconfirmed, { n: number(lines - confirmed.lines) }), 'unconfirmed')] : []),
          ...(now.sealed ? [sealed(now.sealed)] : []),
          fold('handle', words.handle, () => [ask('handle', { schema: handling, without: handed.length ? [] : ['of'], then: () => go('custody') })]),
          fold('witness', words.witness, () => [note(words.witness_about, 'about'), ask('witness', { without: ['statement', 'signature'], then: after })]),
          fold('bring', words.bring, () => [note(words.bring_about, 'about'), ask('witness', { schema: brought, without: ['witness'], then: after })]),
          fold('export', words.export, () => [note(words.export_about, 'about'), ask('export_case', { then: after })]),
          under(words.way), ...(steps.length ? some('ways', steps, step) : [note(words.way_none, 'none')]),
        ];
      },

      async report() {
        const answer = await operate('report', { case: now.id, language: lang });
        const file = (name, text, type) => {
          const el = make('a', { className: 'btn', download: `${now.id}-${name}`, href: URL.createObjectURL(new Blob([text], { type })), data: { file: name } }, say(words.download, { name }));
          return el;
        };
        const save = button(words.keep, 'keep');
        const said = status('keep');
        save.onclick = async () => {
          const free = hold(save);
          try {
            const { kept: run } = await operate('report', { case: now.id, language: lang, keep: true });
            now.read.clear();
            go('artifacts', run.artifacts[0]);
          } catch (e) {
            tell(said, 'error', e);
          }
          free();
        };
        return [note(words.report_about, 'about'), row(file('report.md', answer.text, 'text/markdown'), file('manifest.json', JSON.stringify(answer.manifest, null, 2), 'application/json'), save), said, code(answer.text, words.report)];
      },
    };

    /** What witnesses answered, and the export as its recipient finds it: three results, each by itself. */
    function sealed({ witnesses, folder, head, verified }) {
      const foreign = (text) => make('span', { lang: 'en', className: '[overflow-wrap:anywhere]' }, text);
      const answers = witnesses.map((one) => make('li', { className: 'grid gap-1', data: { witness: one.witness } },
        make('p', { className: 'flex flex-wrap items-center gap-2' }, badge(one.error ? words.unsigned : words.signed, Boolean(one.error)), id(one.witness)), ...(one.error ? [foreign(one.error)] : [])));
      const verdict = (word) => badge(words.verdicts[VERDICTS[word]], word !== 'holds');
      return make('section', { className: 'panel grid min-w-0 gap-3 p-4', data: { sealed: '' } },
        ...(folder ? [under(words.export_made), long(words.folder, folder), long(words.last_hash, head), note(words.export_next, 'next')] : []),
        under(words.witnesses), answers.length ? make('ul', { className: 'grid gap-2' }, ...answers) : note(words.witnesses_none, 'unasked'),
        ...(verified ? [under(words.as_recipient), make('p', { data: { verdict: VERDICTS[verified.verdict] } }, verdict(verified.verdict)),
          make('ul', { className: 'grid gap-2', data: { checks: '' } }, ...verified.checks.map((one) => make('li', { className: 'flex min-w-0 flex-wrap items-baseline gap-2 text-sm' }, verdict(one.verdict), foreign(`${one.of}: ${one.why}`))))] : []));
    }

    /** A file brings its name and its type along; what the reader wrote before stays. */
    function adding() {
      const el = ask('add_evidence', { value: { media: 'text/plain' }, then: (answer) => go('artifacts', answer.id) });
      el.addEventListener('change', (event) => {
        const [file] = event.target.files || [];
        if (!file) return;
        const [name, media] = ['name', 'media'].map((of) => el.querySelector(`[data-field=${of}]`));
        name.value ||= file.name;
        media.value = file.type || 'application/octet-stream';
      });
      return [note(words.add_about, 'about'), el];
    }

    /** The lines around a place, each with the place to cite. */
    async function viewer(at, items) {
      const [, of, first, last = first] = PLACE.exec(at);
      const from = Number(first || 0);
      const offset = Math.max(0, from - 1 - BEFORE);
      const page = await operate('evidence', { case: now.id, artifact: of, offset });
      const line = (one, i) => {
        const n = offset + i + 1;
        const here = n >= from && n <= Number(last || 0);
        const on = items.filter((each) => [...each.supports, ...each.contradicts].some((place) => {
          const [, artifact, start, end = start] = PLACE.exec(place);
          return artifact === of && n >= Number(start) && n <= Number(end);
        }));
        return make('li', { className: `grid min-w-0 grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-3 px-2 ${here ? 'border-s-4 border-s-brand bg-brand-soft' : 'border-s-4 border-s-transparent'}`, tabIndex: -1, data: { line: one.place, ...(here && { here: '' }) } },
          make('span', { className: 'font-mono text-sm' }, link('artifacts', one.place, number(n))),
          make('span', { className: 'whitespace-pre-wrap font-mono text-sm text-heading [overflow-wrap:anywhere]' }, one.untrusted_text, ...(one.cut ? [make('em', {}, ` ${words.cut}`)] : []), ...(on.length ? ['  ', ...links('statements', on.map((each) => each.id))] : [])));
      };
      const { artifact, made_by: run } = page;
      const drawn = page.shown.map(line);
      return make('section', { className: 'panel grid min-w-0 gap-3 p-4', data: { viewer: of } },
        Object.assign(under(`${of} ${artifact.name}`), { tabIndex: -1 }), strangers(),
        ...(run ? [note(say(words.made_by, { tool: `${run.tool} ${run.version}`, outcome: told.outcomes[run.outcome].word }), 'maker')] : []),
        ...(page.is_text ? [
          note(say(words.lines_of, { n: number(page.lines) }), 'count'),
          ...(offset ? [row(link('artifacts', `${of}#L${Math.max(1, offset - MORE)}`, words.earlier))] : []),
          make('ol', { className: 'well max-h-[36rem] min-w-0 overflow-auto py-2', tabIndex: 0, ariaLabel: words.content }, ...drawn),
          ...(page.next ? [row(link('artifacts', `${of}#L${page.next + 1}`, words.later))] : []),
        ] : [note(words.no_text, 'bytes')]),
        row(link('statements', at, say(words.state_on, { place: at }))));
    }

    /* ---- The page of one case ---- */

    const top = make('div', { className: 'grid min-w-0 gap-3', data: { top: '' } });
    const tabs = PARTS.map((name) => {
      const el = make('button', { type: 'button', className: 'pickable min-h-11 px-3', data: { part: name } }, words[name]);
      el.onclick = () => go(name);
      return el;
    });
    const nav = make('nav', { className: 'flex flex-wrap gap-1 border-b border-default pb-2' }, ...tabs);
    nav.setAttribute('aria-label', words.parts);
    const heard = status('case');
    const body = make('div', { className: 'grid min-w-0 gap-4', tabIndex: -1, data: { body: '' } });
    const page = make('section', { className: 'panel grid min-w-0 gap-4 p-4', hidden: true, data: { opened: '' } }, top, nav, heard, body);

    async function head() {
      const { opened, since, stands, due } = await all('overview');
      const { pack } = opened;
      return [
        make('h3', { className: 'display text-xl [overflow-wrap:anywhere]', tabIndex: -1, data: { title: '' } }, opened.title),
        ...(opened.synthetic ? [note(words.synthetic, 'synthetic')] : []),
        note(told.ends[stands.end], 'end'), ...(due ? [note(words.due, 'due')] : []),
        pairs([[words.question, opened.question], [words.client, opened.client], [words.scope, opened.scope || words.scope_none], [words.service, pack && `${pack.id}, ${say(words.version, { n: pack.version })}`], [words.since, moment(since)], [words.id, now.id]]),
      ];
    }

    /** Shows a part, and in it the place that was asked for. The last one asked for wins. */
    async function go(part, at = '') {
      now.turn += 1;
      const mine = now.turn;
      const inside = body.contains(document.activeElement);
      Object.assign(now, { part, at });
      remember({ view: 'cases', case: now.id, part, at });
      tabs.forEach((tab) => (tab.dataset.part === part ? tab.setAttribute('aria-current', 'page') : tab.removeAttribute('aria-current')));
      page.hidden = false;
      page.setAttribute('aria-busy', 'true');
      if (inside) body.focus({ preventScroll: true });
      tell(heard, 'busy', kit.words.asking);
      try {
        const [above, below] = [await head(), await VIEW[part](at)];
        if (mine !== now.turn) return;
        top.replaceChildren(...above);
        body.replaceChildren(...below);
        tell(heard, 'done', '');
        const [of] = at.split('#');
        const place = body.querySelector('[data-here]') || body.querySelector('[data-viewer] h3') || (of && body.querySelector(`[data-statement="${of}"], [data-run="${of}"]`));
        if (place) {
          if (inside) place.focus({ preventScroll: true });
          place.scrollIntoView({ block: 'center' });
        }
      } catch (e) {
        if (mine !== now.turn) return;
        body.replaceChildren();
        tell(heard, 'error', e);
      } finally {
        if (mine === now.turn) page.removeAttribute('aria-busy');
      }
    }
    function show(which, part = PARTS[0], at = '') {
      Object.assign(now, { id: which, sealed: null, copied: null });
      now.read.clear();
      top.replaceChildren();
      body.replaceChildren();
      return go(PARTS.includes(part) ? part : PARTS[0], at);
    }
    /** The case is no longer there. */
    function leave() {
      now.turn += 1;
      now.id = '';
      page.hidden = true;
      remember({ case: '', part: '', at: '' });
      shelf.read();
      shelf.title.focus();
    }

    /* ---- The cases there are, and the services they can follow ---- */

    const shelf = (() => {
      const said = status('cases');
      const name = Object.assign(under(words.cases), { tabIndex: -1 });
      const again = button(kit.words.refresh, 'refresh');
      const shown = list('cases');
      const services = make('div', { className: 'grid min-w-0 gap-2' });
      const opening = make('div', { className: 'min-w-0' });

      const entry = (one) => {
        if (one.error) return make('li', { className: 'panel grid min-w-0 gap-1 p-4', data: { case: one.case } }, id(one.case), make('p', { className: 'text-sm font-semibold text-fg-danger-strong' }, words.broken), note(make('span', { lang: 'en' }, one.error), 'why'));
        const look = button(words.look, 'look');
        look.setAttribute('aria-label', `${words.look}: ${one.title}`);
        look.onclick = async () => {
          await show(one.case);
          page.querySelector('[data-title]')?.focus();
        };
        return make('li', { className: 'panel flex min-w-0 flex-wrap items-start justify-between gap-3 p-4', data: { case: one.case } },
          make('div', { className: 'grid min-w-0 flex-1 basis-60 gap-1' }, make('p', { className: 'font-semibold text-heading [overflow-wrap:anywhere]' }, one.title),
            make('p', { className: 'text-sm' }, told.ends[one.end], one.lacks ? ` ${say(words.lacking, { n: number(one.lacks) })}` : ''),
            pairs([[words.client, one.client], [words.service, one.service], [words.since, moment(one.since)]]),
            ...(one.synthetic ? [note(words.synthetic, 'synthetic')] : []), ...(one.due ? [note(words.due, 'due')] : [])), look);
      };
      const service = (one) => fold(one.id, both(one.title), () => [
        make('p', {}, both(one.question)), pairs([[words.output, both(one.output)], [words.limits, both(one.limits)], [words.version_of, String(one.version)], [words.needs, one.needs.join(', ')], [words.helps, one.helps.join(', ')]]),
        make('ol', { className: 'list-decimal pl-5' }, ...one.step.map((step) => make('li', {}, both(step.about), step.optional ? ` (${words.step_optional})` : ''))),
        ...(one.register ? [under(words.registers), make('ul', { className: 'grid min-w-0 gap-2' }, ...one.register.map((each) => make('li', { className: 'panel grid min-w-0 gap-1 p-3', data: { register: each.id } },
          make('p', { className: 'flex flex-wrap items-center gap-2 font-semibold text-heading' }, both(each.name), badge(words.access[each.access], false)),
          pairs([[words.asked_with, both(each.asked_by)], [words.shows, both(each.shows)], [words.hides, both(each.hides)], [words.after, each.after.map((id) => both(one.register.find((other) => other.id === id).name)).join(', ')]]))))] : []),
      ]);

      async function read() {
        const free = hold(again);
        tell(said, 'busy', kit.words.asking);
        try {
          const answer = await operate('cases', {});
          const { service: which } = inputs.open_case.properties;
          const schema = narrow(inputs.open_case, { service: { ...which, called: Object.fromEntries(answer.services.map((one) => [one.id, both(one.title)])) } });
          shown.replaceChildren(...answer.cases.map(entry));
          services.replaceChildren(...answer.services.map(service));
          opening.replaceChildren(fold('open', words.new, () => [ask('open_case', { schema, then: (made) => { read(); show(made.case); } })]));
          tell(said, 'done', answer.cases.length ? say(words.counted, { n: number(answer.cases.length) }) : words.cases_none);
        } catch (e) {
          tell(said, 'error', e);
        }
        free();
      }
      again.onclick = () => {
        read();
        if (now.id) show(now.id, now.part, now.at);
      };
      return {
        read,
        title: name,
        el: make('section', { className: 'grid min-w-0 gap-3' }, make('div', { className: 'flex flex-wrap items-center justify-between gap-3' }, name, again), said, strangers(), shown, opening),
        services: make('section', { className: 'grid min-w-0 gap-3' }, under(words.services), note(words.services_about, 'about'), services),
      };
    })();

    return {
      el: make('div', { className: 'grid min-w-0 gap-6' }, note(words.about, 'about'), shelf.el, page, shelf.services),
      open() {
        shelf.read();
        const wanted = asked.get('case');
        if (wanted) show(wanted, asked.get('part'), asked.get('at') || '');
      },
    };
  };
})();
