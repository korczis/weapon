/*
 * The labs of the topic pages: small models of the Rust code, and an Alpine component for each.
 * tests/lab-vectors.json holds cases that both sides must answer alike: the Rust tests run the
 * real functions on them, the browser suite these models. No text lives here.
 */
(function () {
  'use strict';

  const slug = (parts) => parts.join('-').replace(/[^A-Za-z0-9]+/g, '-').toLowerCase().replace(/^-|-$/g, '');

  // discovery.rs, fold: one logical line and what follows it. Every string, command and
  // parenthesis becomes the letter x, so that a default is one word, and carries the line on.
  function fold(text) {
    let folded = '';
    let depth = 0;
    let at = 0;
    while (at < text.length) {
      const c = text[at++];
      if ('\'"`'.includes(c)) {
        const mark = text.startsWith(c.repeat(3), at - 1) ? c.repeat(3) : c;
        at += mark.length - 1;
        while (at < text.length && !text.startsWith(mark, at)) at += c === '"' && text[at] === '\\' ? 2 : 1;
        at += mark.length;
      } else if (c === '(') {
        folded = folded.trimEnd();
        depth++;
      } else if (c === ')' && depth) depth--;
      else if (c === '#') {
        while (at < text.length && text[at] !== '\n') at++;
        continue;
      } else if (c === '\n' && !depth && !/^\[[^\]]*$/.test(folded)) break;
      else if (c === '\\' && text[at] === '\n') {
        at++;
        folded += ' ';
        continue;
      } else {
        if (!depth) folded += c;
        continue;
      }
      if (!depth) folded += 'x';
    }
    return [folded, text.slice(at)];
  }

  // discovery.rs, discover_just: the names of a justfile's recipes, as capability ids. The
  // indented lines after a header are the shell's and are not read.
  const RESERVED = ['set', 'export', 'alias', 'import', 'mod'];
  const HEADER = /^@?([A-Za-z0-9_][\w-]*)(?:\s+[*+]?\$?[A-Za-z_][\w-]*(?:\s*=\s*[\w-]+)?)*\s*:(?:$|[^=])/;
  function recipes(text) {
    const seen = new Map();
    let body = false;
    let line;
    while (text) {
      if (body && /^\s/.test(text)) {
        text = text.replace(/^.*\n?/, '');
        continue;
      }
      [line, text] = fold(text);
      body = line.replaceAll(':=', '').includes(':');
      const found = HEADER.exec(line);
      if (!found || RESERVED.includes(found[1])) continue;
      const id = slug(['local', 'repo', 'just', found[1]]);
      if (!seen.has(id)) seen.set(id, { id, name: found[1] });
    }
    return [...seen.values()].sort((a, b) => (a.id < b.id ? -1 : 1));
  }

  // remote.rs, danger_of, effect_of and runs.
  function permission({ read_only, destructive, open_world, allowed }) {
    let danger = 'high';
    if (read_only === 'true') danger = 'low';
    else if (destructive === 'false') danger = 'medium';
    let effect = 'emit';
    if (read_only === 'true' && open_world !== 'true') effect = 'read';
    else if (open_world === 'false') effect = 'change';
    return { danger, effect, permitted: effect === 'read' || (effect === 'change' && allowed) };
  }

  // mcp.rs, run and handle: the reply to one line, or null.
  // Their names come from the program, through the site's data (templates/base.html).
  const TOOLS = document.currentScript.dataset.mcpTools.split(' ');
  const CASES = JSON.parse(document.currentScript.dataset.cases);
  function rpc(line) {
    if (!line.trim()) return null;
    const error = (id, code, message) => ({ jsonrpc: '2.0', id, error: { code, message } });
    let request;
    try { request = JSON.parse(line); } catch { return error(null, -32700, 'parse error'); }
    const { id, method, params, jsonrpc } = request ?? {};
    const named = typeof method === 'string';
    if (named && id === undefined) return null;
    if (!named || jsonrpc !== '2.0') return error(['string', 'number'].includes(typeof id) ? id : null, -32600, 'invalid request');
    const result = (value) => ({ jsonrpc: '2.0', id, result: value });
    if (method === 'ping') return result({});
    if (method === 'initialize') {
      return result({
        protocolVersion: '2024-11-05',
        capabilities: { tools: { listChanged: false } },
        serverInfo: { name: 'weapon' },
      });
    }
    if (method === 'tools/list') return result({ tools: TOOLS.map((name) => ({ name })) });
    if (method !== 'tools/call') return error(id, -32601, 'method not found: ' + method);
    const name = params?.name || '';
    const known = TOOLS.includes(name);
    return result({
      content: [{ type: 'text', text: known ? '…' : 'unknown tool: ' + name }],
      isError: !known,
    });
  }

  // egress.rs, Ipv4Range::parse: [first, last] or null.
  function address(text) {
    const bytes = text.trim().split('.');
    if (bytes.length !== 4 || !bytes.every((b) => /^\+?\d+$/.test(b) && Number(b) < 256)) return null;
    return bytes.reduce((sum, b) => sum * 256 + Number(b), 0);
  }
  function range(text) {
    if (text.includes('/')) {
      const [base, ...rest] = text.split('/');
      const [at, bits] = [address(base), rest.join('/').trim()];
      if (at === null || !/^\+?\d+$/.test(bits) || Number(bits) > 32) return null;
      const size = 2 ** (32 - Number(bits));
      const first = Math.floor(at / size) * size;
      return [first, first + size - 1];
    }
    const [low, ...rest] = text.split('-');
    const first = address(low);
    const last = rest.length ? address(rest.join('-')) : first;
    return first === null || last === null || last < first ? null : [first, last];
  }

  // A rate, a time and a count are whole and never below zero: u64 in Rust.
  const whole = (value) => Number.isSafeInteger(value) && value >= 0;

  // egress.rs, authorize: the first condition that fails, in its order.
  function scope(asked) {
    const [granted, target] = [range(asked.granted), range(asked.target)];
    if (!granted || !target) return 'invalid';
    if (![asked.rate_max, asked.rate, asked.time_max, asked.time].every(whole)) return 'invalid';
    if (asked.expired) return 'is_expired';
    if (asked.other) return 'nonce_mismatch';
    if (asked.rate > asked.rate_max) return 'rate_exceeded';
    if (asked.time > asked.time_max) return 'deadline_exceeded';
    return granted[0] <= target[0] && target[1] <= granted[1] ? 'permit' : 'out_of_scope';
  }

  // steps.rs, Line: what becomes of each host the first scanner names, and the jobs of the second.
  // flow.rs, asked_for: a host that nobody permitted ends the flow, and so does what is no IPv4
  // address as Ipv4Addr reads one: four plain numbers, no leading zero. Nothing after it counts.
  const dotted = (at) => [24, 16, 8, 0].map((bits) => (at / 2 ** bits) & 255).join('.');
  function flow({ targets, excluded, most, found }) {
    const [asked, hole] = [range(targets), range(excluded)];
    if (!asked || (excluded.trim() && !hole)) return [];
    const inside = (of, at) => of && of[0] <= at && at <= of[1];
    const known = new Set();
    let waiting = [];
    let over = false;
    return found.split('\n').map((line) => line.trim()).filter(Boolean).map((line) => {
      if (over) return { text: line, verdict: 'ended' };
      if (line === 'idle') {
        const job = waiting.slice(0, Math.max(most, 0)).sort((a, b) => a - b);
        waiting = waiting.slice(job.length);
        const parts = [];
        for (const at of job) {
          if (parts.at(-1)?.[1] === at - 1) parts.at(-1)[1] = at;
          else parts.push([at, at]);
        }
        const text = parts.map(([low, high]) => (low === high ? dotted(low) : dotted(low) + '-' + dotted(high))).join(', ');
        return job.length ? { text, verdict: 'job' } : { text: line, verdict: 'nothing' };
      }
      const at = address(line);
      over = at === null || dotted(at) !== line;
      if (over) return { text: line, verdict: 'invalid' };
      over = !inside(asked, at) || inside(hole, at);
      if (over) return { text: line, verdict: 'outside' };
      if (known.has(at)) return { text: line, verdict: 'known' };
      known.add(at);
      waiting.push(at);
      return { text: line, verdict: 'waits' };
    });
  }

  // correlation.rs, correlate and score: a number, or why the pair has none.
  const MOST = 25;
  function correlate({ radio_vendor, network_vendor, radio_model, network_model, gap, window, error, replay, mixed }) {
    if (![gap, window, error].every(whole)) return 'invalid';
    if (mixed) return 'mixed';
    if (replay) return 'replay';
    if (error > window) return 'clock';
    const match = (one, other) => one.trim() !== '' && one === other;
    if (gap > window || !match(radio_vendor, network_vendor)) return 'none';
    const base = match(radio_model, network_model) ? MOST : Math.floor(MOST / 2);
    return base - Math.floor((gap * base) / Math.max(window, 1));
  }

  // guard.rs, Guard::admit without keys: which of `count` events run.
  function guard({ limit, window, every, count }) {
    let recent = [];
    return Array.from({ length: Math.min(count, 200) }, (_, i) => {
      const now = i * every;
      recent = recent.filter((t) => now < t + window);
      const runs = recent.length < limit;
      if (runs) recent.push(now);
      return runs;
    });
  }

  // reactor.rs, matches and key, then the guard, for events within one window. An event without a field
  // of `once` has no key, so it is no duplicate.
  function reactions({ pattern, once, limit, events }) {
    const fields = once.split(',').map((f) => f.trim()).filter(Boolean);
    const seen = new Set();
    let ran = 0;
    return events.split('\n').filter((line) => line.trim()).map((line) => {
      const [, name, json] = /^\s*(\S+)\s*(.*)$/.exec(line);
      const fits = pattern.endsWith('*') ? name.startsWith(pattern.slice(0, -1)) : name === pattern;
      let data;
      try { data = JSON.parse(json || '{}'); } catch { return { line, verdict: 'invalid' }; }
      if (!fits) return { line, verdict: 'ignored' };
      const has = (f) => data !== null && typeof data === 'object' && !Array.isArray(data) && Object.hasOwn(data, f);
      const without = fields.filter((f) => !has(f));
      const key = fields.length && !without.length ? JSON.stringify(fields.map((f) => data[f])) : null;
      if (key && seen.has(key)) return { line, without, verdict: 'duplicate' };
      if (ran >= Math.min(limit, 60)) return { line, without, verdict: 'rate_limited' };
      ran += 1;
      if (key) seen.add(key);
      return { line, without, verdict: 'run' };
    });
  }

  // app.rs and rhai_engine.rs: the records one action leaves, as [action, detail], and
  // demo/detect/weapon-lotl.bt: the callers it reports. Both come from the cases the Rust tests judge.
  const audit = (action) => CASES.records[action];
  const detect = (parent) => CASES.callers.includes(parent);

  // Bayes: of the alerts a rule raises in a day, how many are real.
  function odds({ events, share, hit, noise }) {
    const real = events * (share / 10000) * (hit / 100);
    const alerts = real + events * (1 - share / 10000) * (noise / 100);
    return { alerts, precision: alerts ? real / alerts : 0 };
  }

  // app.rs, exec and cfg_for: the endpoint and sh() in a script ask for the same three things.
  const doors = ({ on, set, sent }) => ({ exec: on && set && sent, sh: on && set && sent });

  // plugin.rs, abi_ok and parse_manifest.
  function plugin({ abi, json }) {
    if (abi !== 1) return { error: 'abi' };
    const texts = (value, keys) => keys.every((k) => typeof value?.[k] === 'string');
    try {
      const manifest = JSON.parse(json);
      const list = manifest.capabilities ?? [];
      if (!texts(manifest, ['name']) || !list.every((c) => texts(c, ['id', 'name', 'program']))) throw json;
      return { ids: list.map((c) => slug(['plugin', manifest.name, c.id])) };
    } catch {
      return { error: 'manifest' };
    }
  }

  // lookup.rs of weapon-core and of weapon-flow, then target.rs and catalog.rs: the first thing that is
  // wrong ends the question. A command line has the place of a NAME, or of ANY target.
  const PROGRAMS = {
    whois: 'whois ANY', dig: 'dig +noall +comments +answer -q NAME', subfinder: 'subfinder -silent -duc -d NAME', gau: 'gau NAME',
    dnstwist: 'dnstwist --registered --format csv NAME',
  };
  function lookup({ tool, target, orchestrate, lookups }) {
    if (!orchestrate) return { refused: 'mode' };
    if (/[^A-Za-z0-9._/-]/.test(target) || target.length > 253) return { refused: 'url' };
    if (!lookups) return { refused: 'closed' };
    const line = PROGRAMS[tool];
    if (!line) return { refused: tool === 'jq' ? 'local' : 'active' };
    const addresses = range(target);
    const labels = target.split('.');
    const name = !/^\d/.test(labels.at(-1))
      && labels.every((label) => label.length <= 63 && /^[A-Za-z0-9_][A-Za-z0-9_-]*$/.test(label));
    if (!addresses && !name) return { refused: 'target' };
    if (!addresses) return { runs: line.replace(/ANY|NAME/, target.toLowerCase()) };
    if (line.endsWith('NAME')) return { refused: 'name' };
    const [first, last] = addresses;
    const bits = Math.log2(last - first + 1);
    const block = Number.isInteger(bits) && first % 2 ** bits === 0;
    const written = first === last ? dotted(first) : block ? `${dotted(first)}/${32 - bits}` : `${dotted(first)}-${dotted(last)}`;
    return { runs: line.replace('ANY', written) };
  }

  // library.rs, convention, load and the two envelopes: the first fault ends the loading.
  const WAYS = [['entry', 'alloc', 'free'], ['input', 'run', 'output']];
  function library(asked) {
    const { changed, imports, answer } = asked;
    const [first, second] = WAYS.map((way) => way.filter((name) => asked[name]).length);
    if (!first && !second) return { refused: 'nothing' };
    if (first && second) return { refused: 'both' };
    if (first + second < 3) return { refused: 'part' };
    if (changed) return { refused: 'changed' };
    if (imports.trim()) return { refused: 'imports' };
    let told;
    try { told = JSON.parse(answer); } catch { return { refused: 'no_json' }; }
    const has = (key) => told !== null && typeof told === 'object' && Object.hasOwn(told, key);
    if (second && told?.ok === true) return { value: has('result') ? told.result : told };
    if (first && !has('error')) return { value: has('ok') ? told.ok : told };
    const error = has('error') ? told.error : told;
    const words = (first ? [error?.message] : [error?.code, error?.reason]).filter((word) => typeof word === 'string');
    return { error: words.join(': ') || JSON.stringify(error) };
  }

  // outcome.rs of weapon-cases, together: the answer is whole only when every run is.
  function together(all) {
    const whole = (outcome) => outcome === 'found' || outcome === 'nothing_found';
    if (!all.length) return 'not_verified_live';
    if (!all.every(whole)) return all.length === 1 ? all[0] : 'partial';
    return all.includes('found') ? 'found' : 'nothing_found';
  }

  // weapon-verify over a case of 20 lines: what its recipient can say with the reference they have.
  function received({ change, at, reference, signed }) {
    const outside = { none: 0, head: 20, key: signed }[reference];
    // Whoever chains the journal anew contradicts a reference to that line or to a later one.
    if (change === 'original' || change === 'line' || (change === 'anew' && outside >= at)) return 'broken';
    return change === 'left' || outside < 20 ? 'unknown' : 'holds';
  }

  window.weaponLabs = { received, together, lookup, recipes, permission, rpc, scope, correlate, flow, guard, reactions, audit, detect, odds, doors, plugin, library };

  /** What an address says of a number: null when it is none, as an emptied field gives. */
  const read = (said) => (said.trim() && Number.isFinite(Number(said)) ? Number(said) : null);

  const number = (value) => value.toLocaleString(document.documentElement.lang, { maximumFractionDigits: 1 });

  /** A component whose starting fields live in the address, so that a setting can be shared. */
  const lab = (start, rest) => () => Object.defineProperties({
    ...start,
    init() {
      const state = new URLSearchParams(location.search);
      const kept = { ...start, ...this.preset?.(this.$root.dataset.preset) };
      for (const [name, first] of Object.entries(kept)) {
        const said = state.get(name);
        if (said === null) this[name] = first;
        else if (typeof first === 'boolean') this[name] = said === 'true';
        else this[name] = typeof first === 'number' ? read(said) : said;
        this.$watch(name, (value) => {
          const next = new URLSearchParams(location.search);
          if (value === first) next.delete(name);
          else next.set(name, value ?? '');
          history.replaceState(null, '', location.pathname + (next.size ? '?' + next : '') + location.hash);
        });
      }
    },
    number,
  }, Object.getOwnPropertyDescriptors(rest));

  const EXAMPLES = {
    ping: '{"jsonrpc":"2.0","id":1,"method":"ping"}',
    note: '{"jsonrpc":"2.0","method":"notifications/initialized"}',
    method: '{"jsonrpc":"2.0","id":2,"method":"resources/list"}',
    tool: '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nmap"}}',
    broken: '{"jsonrpc":"2.0","id":4,',
  };

  const labs = {
    recipesLab: lab({ text: '' }, {
      preset: (text) => ({ text }),
      get found() { return recipes(this.text); },
    }),
    callsLab: lab({ id: 'local-root-just-test', args: '' }, {
      get calls() { return window.weaponShared.invocation(this.id, this.args.split(/\s+/).filter(Boolean)); },
    }),
    permissionLab: lab({ read_only: '', destructive: '', open_world: '', allowed: false }, {
      get answer() { return permission(this); },
    }),
    rpcLab: lab({ line: EXAMPLES.ping }, {
      get reply() { return JSON.stringify(rpc(this.line)).replace(/^null$/, ''); },
      example(name) { this.line = EXAMPLES[name]; },
    }),
    scopeLab: lab({
      granted: '192.0.2.0/24', target: '192.0.2.128/25', rate_max: 1000, rate: 100, time_max: 600, time: 60,
      ports: 100, expired: false, other: false,
    }, {
      get answer() { return whole(this.ports) ? scope(this) : 'invalid'; },
      get addresses() {
        const target = range(this.target);
        return target ? target[1] - target[0] + 1 : 0;
      },
      get seconds() { return this.rate ? this.addresses * this.ports / this.rate : Infinity; },
    }),
    correlateLab: lab({
      radio_vendor: 'acme', network_vendor: 'acme', radio_model: 'gate-9', network_model: 'gate-9',
      gap: 6, window: 30, error: 2, replay: false, mixed: false,
    }, {
      most: MOST,
      get answer() { return correlate(this); },
      get joined() { return typeof this.answer === 'number'; },
    }),
    flowLab: lab({ targets: '192.0.2.0/27', excluded: '192.0.2.20', most: 256, found: '' }, {
      preset: (found) => ({ found }),
      get told() { return flow(this); },
    }),
    reactionsLab: lab({ pattern: 'masscan.record', once: 'ip, port', limit: 5, events: '' }, {
      preset: (events) => ({ events }),
      get verdicts() { return reactions(this); },
    }),
    guardLab: lab({ limit: 5, window: 60, every: 5, count: 60, fanout: 2, depth: 4 }, {
      get fired() { return guard(this); },
      get ran() { return this.fired.filter(Boolean).length; },
      get cascade() {
        let [sum, level] = [0, 1];
        for (let d = 0; d <= Math.min(this.depth, 20); d++, level *= this.fanout) sum += level;
        return sum;
      },
      // reactor.rs counts everything one event leads to, and ends it here.
      get counted() { return Math.min(this.cascade, 500); },
    }),
    auditLab: () => ({
      lines: [],
      last: '',
      act(name) {
        // The hashes are not reckoned here.
        const wrote = audit(name).map(([action, detail], i) => {
          const n = this.lines.length + i + 1;
          const of = action === 'end' ? '…' : undefined;
          return JSON.stringify({ action, caller: 'http', detail, n, of, prev: n > 1 ? '…' : null, salt: '…', ts: new Date().toISOString() });
        });
        this.lines.push(...wrote);
        this.last = wrote.length ? 'wrote' : 'silent';
      },
    }),
    detectionLab: lab({ parent: 'weapon', events: 2000, share: 5, hit: 90, noise: 2 }, {
      get flagged() { return detect(this.parent); },
      get odds() { return odds(this); },
    }),
    lookupLab: lab({ tool: 'whois', target: 'example.com', orchestrate: true, lookups: 4 }, {
      get said() { return lookup(this); },
    }),
    doorsLab: lab({ on: true, set: true, sent: false }, {
      get doors() { return doors(this); },
    }),
    casesLab: lab({ first: 'found', second: 'unavailable', third: 'found' }, {
      get said() { return together([this.first, this.second, this.third]); },
    }),
    exportLab: lab({ change: 'anew', at: 8, reference: 'none', signed: 12 }, {
      get said() {
        const within = (value, least) => Math.min(20, Math.max(least, Math.trunc(Number(value)) || least));
        return received({ change: this.change, reference: this.reference, at: within(this.at, 1), signed: within(this.signed, 0) });
      },
    }),
    libraryLab: lab({ entry: true, alloc: true, free: true, input: false, run: false, output: false, changed: false, imports: '', answer: '' }, {
      preset: (answer) => ({ answer }),
      get said() { return library(this); },
      get told() { return this.said.error ?? JSON.stringify(this.said.value, null, 2); },
    }),
    pluginLab: lab({ abi: 1, json: '' }, {
      preset: (json) => ({ json }),
      get answer() { return plugin(this); },
    }),
  };

  document.addEventListener('alpine:init', () => {
    Object.entries(labs).forEach(([name, component]) => window.Alpine.data(name, component));
  });
})();
