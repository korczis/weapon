/*
 * weapon — what the pages that speak to `weapon serve` share: elements, the socket of
 * crates/weapon/src/live.rs, the server's local token, and the box where a reader connects.
 */
(function () {
  'use strict';

  function make(tag, props, ...children) {
    const { data, ...rest } = props;
    const el = Object.assign(document.createElement(tag), rest);
    Object.assign(el.dataset, data);
    el.append(...children);
    return el;
  }

  const field = (label, control) => make('label', { className: 'block text-sm font-medium text-heading' },
    make('span', { className: 'mb-1 block' }, label), control);

  /** The socket: requests are numbered unless they name one, and `ask` waits for the answer with its number. */
  function connection(url, hear) {
    const waiting = new Map();
    let last = 0;
    const socket = new WebSocket(url);
    const send = (request) => {
      last += 1;
      socket.send(JSON.stringify({ id: last, ...request }));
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

  /** The server's token, from the address `weapon serve` printed. This tab keeps it over a reload,
      and the address loses it, so that it is not copied with a link. */
  function given() {
    const [, fresh] = /^#local=(\w+)$/.exec(location.hash) || [];
    if (fresh) {
      sessionStorage.setItem('weapon-local', fresh);
      history.replaceState(null, '', location.pathname + location.search);
    }
    return sessionStorage.getItem('weapon-local') || '';
  }

  const load = (src) => new Promise((done, fail) => {
    document.head.append(Object.assign(document.createElement('script'), { src, onload: done, onerror: fail }));
  });

  const own = () => `${location.protocol.replace('http', 'ws')}//${location.host}/live`;

  /** The seconds before a try after so many that failed. */
  const pause = (tries) => Math.min(2 ** (tries - 1), 30);

  /**
   * Where a reader connects and sees whether the page is connected: the same on every page. On a
   * page of the server itself there is no address to fill in (`own`). A connection that once stood
   * is dialled again until the reader ends it. `before` and `after` are fields of the page's own.
   */
  function link({ words, url, own: fixed, key, before = [], after = [], hear }) {
    const address = make('input', { className: 'control', value: url, spellcheck: false, data: { address: '' } });
    const local = make('input', { className: 'control', type: 'password', autocomplete: 'off', value: key, data: { local: '' } });
    const state = make('p', { data: { said: 'link' } });
    state.setAttribute('role', 'status');
    const act = make('button', { type: 'button', className: 'btn', data: { act: 'connect' } });
    let live = null;
    let stood = fixed;
    let tries = 0;
    let timer = 0;

    function tell(kind, text) {
      state.dataset.kind = kind;
      state.className = `text-sm ${kind === 'error' ? 'font-semibold text-fg-danger-strong' : 'text-body'}`;
      state.textContent = text;
      act.textContent = live ? words.disconnect : words.connect;
    }
    function drop() {
      clearTimeout(timer);
      const old = live;
      live = null;
      old?.close();
    }
    function dial() {
      drop();
      try {
        const mine = window.weaponLive.connection(address.value, (frame) => { if (live === mine) heard(frame); });
        live = mine;
        tell('busy', words.connecting);
      } catch (e) {
        tell('error', e.message);
      }
    }
    function heard(frame) {
      if (frame.type === 'hello') {
        [stood, tries] = [true, 0];
        tell('on', words.connected.replace('{version}', frame.version));
      } else if (frame.type === 'closed') {
        live = null;
        if (stood) {
          tries += 1;
          timer = setTimeout(dial, pause(tries) * 1000);
        }
        tell('error', stood ? words.lost.replace('{n}', pause(tries)) : words.closed);
      }
      hear(frame);
    }
    act.onclick = () => {
      if (!live) {
        dial();
        return;
      }
      drop();
      tell('off', words.offline);
      hear({ type: 'closed' });
    };
    local.addEventListener('change', () => { if (fixed) sessionStorage.setItem('weapon-local', local.value); });
    tell('off', words.offline);
    const wide = (el) => make('div', { className: 'min-w-48 flex-1' }, el);
    const el = make('div', { className: 'grid gap-3', data: { link: '' } },
      make('div', { className: 'flex flex-wrap items-end gap-3' }, ...before, ...(fixed ? [] : [wide(field(words.address, address))]), wide(field(words.local, local)), ...after.map(wide), act), state);
    return { el, local, dial, live: () => live };
  }

  window.weaponLive = { make, field, connection, link, pause, given, load, own };
})();
