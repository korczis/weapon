/*
 * weapon — what more than one page needs, once: the site, the pages of `weapon serve` and, through
 * scripts/calls.mjs, the build of the landing. tests/shown-calls.mjs runs what `calls` writes.
 */
(function () {
  'use strict';

  /** A text without case and accents, as a reader types it in a hurry. */
  const plain = (text) => text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '');

  /** Whether `text` holds every word of `query`, in any order. Nothing asked finds everything. */
  const matches = (query, text) => plain(query).split(/\s+/).every((word) => plain(text).includes(word));

  /** Where `weapon serve` listens unless it is told otherwise: the site says it on this script's element. */
  const SERVER = globalThis.document?.currentScript?.dataset.server;
  const quoted = (text) => `'${text.replaceAll("'", "'\\''")}'`;
  const word = (text) => (/^[\w@%+=:,./-]+$/.test(text) ? text : quoted(text));

  /**
   * One call as a program sends it over HTTP and as an agent sends it over MCP. The server asks for
   * its local token; it writes one beside its log, unless WEAPON_LOCAL_TOKEN chose another. `more` is
   * another line of the command, such as one more header.
   */
  const calls = (route, tool, input, server = SERVER, more = '') => ({
    http: `curl -H "authorization: Bearer \${WEAPON_LOCAL_TOKEN:-$(cat .weapon/local-token)}" \\\n  -H 'content-type: application/json' \\\n${more}  ${server}/${route} -d ${quoted(JSON.stringify(input))}`,
    mcp: { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: input } },
  });

  /** A run of one capability, from the shell, from an agent and from a program. */
  function invocation(id, args = [], server = SERVER) {
    const { http, mcp } = calls('invoke', 'weapon_invoke', args.length ? { id, args } : { id }, server);
    // Without `--` the shell command would take an argument such as --release for its own.
    return { cli: ['weapon invoke', id, ...(args.length ? ['--', ...args.map(word)] : [])].join(' '), mcp: JSON.stringify(mcp), http };
  }

  window.weaponShared = { matches, calls, invocation };
})();
