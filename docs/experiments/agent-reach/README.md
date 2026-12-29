# Agent reach: probes over MCP

Measures what MCP calls do on a [generated workspace](../../../demo/gen-lab.sh) and how many
lines each adds to the audit log. Orchestrate mode is on, exec mode is off, no
engagement is configured, and the introspect flag is false for the last probe only. Used by the paper
[audit-mcp-agent-reach](../../../site/i18n/use-cases/audit-mcp-agent-reach.toml).

```sh
node docs/experiments/agent-reach/run.mjs target/debug/weapon
```

| Probe | Result | New log lines |
|---|---|---:|
| list, introspect set to false | refused | 0 |
| list, filter on scripts | 1 script, as over HTTP | 0 |
| list, filter on an unknown kind | refused | 0 |
| raw command, exec mode off | refused | 0 |
| shell inside a script, exec mode off | refused | 0 |
| scan without an engagement | refused | 0 |
| invoke an unknown name | error | 1 |
| invoke `staging` with the argument `prod` | refused | 1 |

The server advertises 14 tools. At revision a7d9c1f the first two probes returned all 6
capabilities and the last ran both recipes; the paper reports both states.

The script takes a debug or release build (`cargo build -p weapon`) and needs Node 22, bash and
[just](https://just.systems). It works in a temporary directory, deletes it at the end, and exits
with 1 when a result differs from the paper. The recipes of the lab only print text.
The HTTP server listens on a free loopback port, and no scan is sent.

Measured on macOS, arm64, with Node 22.20.0 and just 1.59.0. Other platforms are untested.
