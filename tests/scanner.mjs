// A scanner for the browser tests. It is reached through federation/masscan.toml like the real
// one, and every answer has the form recorded from it (tests/scanner.json); a test says what the
// jobs find and when they end. scripts/neighbours.sh asks the real one whether the record holds.
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { table } from './scanner-real.mjs';

const KEPT = JSON.parse(readFileSync(new URL('scanner.json', import.meta.url), 'utf8'));
const at = table();
const { events, records } = at;
const copy = (name) => structuredClone(KEPT[name].structuredContent);
/** Set what stands at a pointer; one that leads nowhere in the record is a fault of the test. */
function put(value, place, now) {
  const keys = place.split('/').slice(1);
  const last = keys.pop();
  const into = keys.reduce((v, key) => v[key], value);
  if (!(last in into)) throw new Error(`the scanner tells no ${place}`);
  into[last] = now;
  return value;
}
const seen = copy('events').events;
const event = (kind, fits = () => true) => structuredClone(seen.find((one) => one.type === kind && fits(one.data)));

/** What a scan finds, as events of the scanner. */
export const open = (ip, port) => {
  const one = event('record', (data) => data.kind === 'status');
  Object.assign(one.data, { ip, port });
  return one;
};
export const banner = (ip, port, service, text) => {
  const one = event('record', (data) => data.kind === 'banner');
  Object.assign(one.data, { ip, port, service, banner: text });
  return one;
};
export const progress = (percent) => {
  const one = event('progress');
  Object.assign(one.data, { percent, sent: Math.round((one.data.total * percent) / 100) });
  return one;
};
export const log = () => event('log');
const turned = (state, reason, partial) => {
  const one = event('state');
  Object.assign(one.data, { state, reason, partial });
  return one;
};

/**
 * The addresses a scan covers, as the scanner tells them: sorted, joined, without the exclusions, a
 * whole block as a network and one address alone. tests/scanner-record.mjs compares it with the real one.
 */
export function covered(targets, exclude = []) {
  const number = (ip) => ip.split('.').reduce((n, part) => n * 256 + Number(part), 0);
  const address = (n) => [24, 16, 8, 0].map((by) => Math.floor(n / 2 ** by) % 256).join('.');
  const read = (text) => {
    const [first, bits] = text.split('/');
    const [from, to = from] = first.split('-').map(number);
    if (bits === undefined) return [from, to];
    const size = 2 ** (32 - bits);
    const start = Math.floor(from / size) * size;
    return [start, start + size - 1];
  };
  const joined = [];
  for (const [from, to] of targets.map(read).sort(([a], [b]) => a - b)) {
    const last = joined.at(-1);
    if (last && from <= last[1] + 1) last[1] = Math.max(last[1], to);
    else joined.push([from, to]);
  }
  const parts = ([a, b], [from, to]) => [[a, Math.min(b, from - 1)], [Math.max(a, to + 1), b]].filter(([x, y]) => x <= y);
  const rest = exclude.map(read).reduce((left, cut) => left.flatMap((one) => parts(one, cut)), joined);
  return rest.map(([from, to]) => {
    const size = to - from + 1;
    if (size === 1) return address(from);
    const bits = Math.log2(size);
    return Number.isInteger(bits) && from % size === 0 ? `${address(from)}/${32 - bits}` : `${address(from)}-${address(to)}`;
  });
}

export async function scanner() {
  const jobs = [];
  const calls = [];
  const state = { failing: 0, refusing: false, page: Infinity };
  const find = (id) => jobs.find((job) => job.view.id === id);
  const found = (job) => job.events.filter((one) => one.type === events.kinds.record).map((one) => one.data);

  function add(input = {}, all = []) {
    const n = jobs.length + 1;
    const view = copy('start');
    view.id = `202612300000${String(n % 60).padStart(2, '0')}-${n.toString(16).padStart(12, '0')}`;
    view.created += n * 1000;
    plan(view.plan, input);
    const job = { view, events: [], forgotten: 0 };
    jobs.unshift(job);
    tell(job, [turned('queued', null, false), turned('running', null, false), ...all]);
    return job;
  }
  function plan(told, input) {
    const names = at.arguments;
    if (input[names.targets]) put(told, at.answer.ranges, covered(input[names.targets], input[names.exclude]));
    put(told, at.answer.ports, input[names.ports] || told.ports);
    put(told, at.answer.rate, input[names.rate] || told.rate);
    return put(told, at.answer.transmits, !input[names.offline]);
  }
  function tell(job, all) {
    for (const one of all) {
      one.seq = job.events.length + 1;
      job.events.push(one);
      // masscan counts the ports it found open, not the texts they sent, and only up to its report.
      if (one.type === events.kinds.progress) one.data.found = found(job).filter((record) => record.status === 'open').length;
      if (one.type === events.kinds.state) Object.assign(job.view, one.data);
    }
    job.view.records = found(job).length;
  }
  const end = (job, word = records.done, reason = null, partial = false) => tell(job, [turned(word, reason, partial)]);

  const TOOLS = {
    [at.plan]: (input) => plan(copy(state.refusing ? 'refused' : 'plan'), input),
    [at.start]: (input) => add(input).view,
    [at.cancel]: (input) => {
      const { view } = find(input[at.cancel_job]);
      view.cancelling = true;
      return copyOf(view);
    },
    [events.jobs.tool]: () => put(put(copy('jobs'), events.jobs.jobs, jobs.map((job) => ({ ...job.view, ...job.listed }))), events.jobs.next, null),
    [records.job_tool]: (input) => find(input[records.job]).view,
    [records.tool]: (input) => {
      const all = found(find(input[records.job]));
      const from = input[records.offset];
      const page = all.slice(from, from + Math.min(input[records.limit], state.page));
      const next = from + page.length;
      const told = put(put(copy('records'), records.records, page), records.total, all.length);
      return put(told, records.next, next < all.length ? next : null);
    },
    async [events.tool](input) {
      const job = find(input[events.job]);
      const over = () => !events.jobs.open.includes(job.view.state);
      const after = input[events.after];
      for (const until = Date.now() + input[events.wait]; job.events.length <= after && !over() && Date.now() < until;) await new Promise((done) => { setTimeout(done, 20); });
      const from = Math.max(after, job.forgotten);
      const page = job.events.slice(from, from + input[events.limit]);
      const told = put(put(copy('events'), events.events, page), events.cursor, from + page.length);
      put(told, events.missed, from - after);
      return put(told, events.finished, over() && from + page.length === job.events.length);
    },
  };
  const copyOf = ({ cancelling, ...view }) => structuredClone(view);

  async function answer({ method, params }) {
    if (method === 'initialize') return { protocolVersion: '2025-03-26', capabilities: { tools: {} }, serverInfo: { name: 'stand-in', version: '0' } };
    if (method === 'tools/list') return { tools: KEPT.tools };
    const { name, arguments: input } = params;
    calls.push(name);
    const { properties } = KEPT.tools.find((tool) => tool.name === name).inputSchema;
    const odd = Object.keys(input).filter((key) => !(key in properties));
    if (odd.length) throw new Error(`${name} takes no ${odd}`);
    const job = input[events.job] && !find(input[events.job]);
    if (job) return KEPT.unknown;
    if (name === events.tool && state.failing > 0) {
      state.failing -= 1;
      return KEPT.unknown;
    }
    const told = await TOOLS[name](input);
    return { content: [{ type: 'text', text: JSON.stringify(told) }], structuredContent: told, isError: false };
  }

  const server = createServer((asked, reply) => {
    let body = '';
    asked.on('data', (part) => { body += part; });
    asked.on('end', async () => {
      const { id, ...rest } = JSON.parse(body);
      if (id === undefined) return reply.writeHead(202).end();
      const told = await answer(rest).then((result) => ({ result }), (e) => ({ error: { code: -32602, message: e.message } }));
      return reply.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ jsonrpc: '2.0', id, ...told }));
    });
  });
  await new Promise((done) => { server.listen(0, '127.0.0.1', done); });
  return {
    url: `http://127.0.0.1:${server.address().port}/mcp`,
    state, jobs, calls, add, tell, end,
    /** The scanner keeps only its last events: what came before `n` is gone. */
    forget: (job, n) => { job.forgotten = n; },
    close: () => { server.closeAllConnections(); server.close(); },
  };
}
