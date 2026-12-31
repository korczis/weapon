/*
 * weapon — plays a recorded scan to the console's own script (crates/weapon/assets/console.js).
 *
 * The console speaks to its server in two ways: operations go over HTTP, the events of a job over a
 * WebSocket. Both are answered here from site/scan-recording.json, which tests/console-record.mjs takes
 * from the real programs. Nothing leaves the page. What was not recorded is refused, never made up.
 */
(function () {
  'use strict';

  const live = window.weaponLive;
  const root = document.querySelector('[data-console]');
  const { recording, refusal, words, missing, bringing } = JSON.parse(document.querySelector('[data-page-data]').textContent);
  const asked = JSON.parse(JSON.stringify(recording.hello.operations.find((one) => one.name === 'scan').input.examples[0]));
  const EARLY = 20; // a timer and the clock may differ by a little

  /** The one job a reader starts: when it began, and when it was stopped. */
  let job = null;
  /** The open connection of the console. */
  let link = null;

  const since = () => performance.now() - job.begun;
  /** The pages of events as they come: those of the whole run, or up to the stop and then its end. */
  const pages = () => (job.stopped === null ? recording.run : [
    ...recording.run.filter((page) => page.ms <= job.stopped),
    ...recording.stopped.map((page) => ({ ...page, ms: page.ms + job.stopped })),
  ]);
  function phase() {
    if (!job) return 'none';
    if (since() + EARLY < pages().at(-1).ms) return 'running';
    return job.stopped === null ? 'succeeded' : 'cancelled';
  }

  /** The fields of a value in one order, so that two ways to write it are equal. */
  const plain = (value) => JSON.stringify(value, (_, one) => (one && typeof one === 'object' && !Array.isArray(one)
    ? Object.fromEntries(Object.entries(one).sort(([a], [b]) => (a < b ? -1 : 1))) : one));

  function play(id, after) {
    link.follows = id;
    link.cursor = after;
    link.timers.forEach(clearTimeout);
    const last = pages().at(-1);
    link.timers = pages().filter((page) => page.cursor > after || page === last).map((page) => setTimeout(() => {
      link.cursor = page.cursor;
      page.frames.forEach((frame) => link.hear({ id, ...frame }));
    }, page.ms - since()));
  }

  function connection(_, hear) {
    const mine = { hear, timers: [], follows: 0, cursor: 0, open: true };
    let last = 0;
    const close = () => {
      mine.open = false;
      mine.timers.forEach(clearTimeout);
    };
    link = mine;
    setTimeout(() => mine.open && hear(recording.hello));
    return {
      send(request) {
        last += 1;
        if (request.type === 'follow') play(last, request.after);
        else {
          mine.timers.forEach(clearTimeout);
          mine.follows = 0;
          setTimeout(() => hear({ ...recording.unfollowed, id: request.id, cursor: mine.cursor }));
        }
        return last;
      },
      open: () => mine.open,
      close,
    };
  }

  /** An operation: the recorded answer to exactly this, at this point of the job. */
  function answer(name, input) {
    const now = phase();
    const fits = ({ when }) => !when || when === now || (when === 'idle' && now !== 'running');
    const found = recording.answers.find((one) => one.name === name && fits(one) && plain(one.input) === plain(input));
    if (!found) {
      const { targets, ports } = asked.action;
      return [400, { page: true, error: refusal.replace('{targets}', targets.join(', ')).replace('{ports}', ports) }];
    }
    if (found.when === 'idle') job = { begun: performance.now(), stopped: null };
    if (name === 'stop') {
      job.stopped = since();
      play(link.follows, link.cursor);
    }
    return [found.status, found.told];
  }

  const real = window.fetch;
  window.fetch = async (url, options) => {
    if (options?.method !== 'POST') return real(url, options);
    const [status, told] = answer(url.slice(1), JSON.parse(options.body));
    return new Response(JSON.stringify(told), { status });
  };
  // `recorded` tells the console that no server stands behind it.
  window.weaponLive = { ...live, recorded: true, connection, own: () => '', given: () => 'recording' };

  const { load, gap: hole } = window.weaponParts;
  const gap = hole(words.graph.again, () => {
    gap.say(bringing);
    bring();
  });
  root.before(gap.el);
  async function bring() {
    try {
      await load(root.dataset.console);
    } catch {
      gap.say(missing);
      return;
    }
    const token = root.querySelector('[data-local]');
    token.readOnly = true;
    if (gap.leave()) token.focus();
    cut.disabled = false;
  }
  const cut = document.querySelector('[data-cut]');
  cut.onclick = () => {
    const { hear } = link;
    link.open = false;
    link.timers.forEach(clearTimeout);
    hear({ type: 'closed' });
  };
  bring();
})();
