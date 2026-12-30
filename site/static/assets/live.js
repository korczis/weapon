/*
 * weapon — what the pages that speak to `weapon serve` share: elements, the socket of
 * crates/weapon/src/live.rs, and the server's local token.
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

  /** A page of the server follows the light or dark of the system. */
  const theme = () => document.documentElement.classList.toggle('dark', matchMedia('(prefers-color-scheme: dark)').matches);
  const own = () => `${location.protocol.replace('http', 'ws')}//${location.host}/live`;

  window.weaponLive = { make, field, connection, given, load, theme, own };
})();
