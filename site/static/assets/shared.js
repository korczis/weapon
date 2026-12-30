/*
 * weapon — what more than one page needs, once: the site, the pages of `weapon serve` and, through
 * scripts/calls.mjs, the build of the landing. tests/shown-calls.mjs runs what `calls` writes.
 */
(function () {
  'use strict';

  /** Where `weapon serve` listens unless it is told otherwise. */
  const SERVER = 'http://127.0.0.1:8787';
  const quoted = (text) => `'${text.replaceAll("'", "'\\''")}'`;
  const word = (text) => (/^[\w@%+=:,./-]+$/.test(text) ? text : quoted(text));

  /**
   * One call as a program sends it over HTTP and as an agent sends it over MCP. The server asks for
   * its local token; it writes one beside its log, unless WEAPON_LOCAL_TOKEN chose another.
   */
  const calls = (route, tool, input, server = SERVER) => ({
    http: `curl -H "authorization: Bearer \${WEAPON_LOCAL_TOKEN:-$(cat .weapon/local-token)}" \\\n  -H 'content-type: application/json' \\\n  ${server}/${route} -d ${quoted(JSON.stringify(input))}`,
    mcp: { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: input } },
  });

  /** A run of one capability, from the shell, from an agent and from a program. */
  function invocation(id, args = []) {
    const { http, mcp } = calls('invoke', 'weapon_invoke', args.length ? { id, args } : { id });
    // Without `--` the shell command would take an argument such as --release for its own.
    return { cli: ['weapon invoke', id, ...(args.length ? ['--', ...args.map(word)] : [])].join(' '), mcp: JSON.stringify(mcp), http };
  }

  window.weaponShared = { calls, invocation };
})();
