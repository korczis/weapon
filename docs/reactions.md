# Federated tools and reactions

weapon calls the tools of neighbouring MCP servers and runs Rhai handlers on their events.
Each neighbour stays a separate process with its own licence, scope and policy.

## Calling a tool

```sh
weapon tools masscan
weapon call masscan masscan_scan_plan --json '{"range": ["192.0.2.0/30"], "ports": "80"}'
```

A tool runs when its server marks it read-only, or when the endpoint lists it in `allow`
(see `weapon.example.toml`). A tool without annotations counts as one that may destroy.
Only `http://` endpoints are supported; reach another host through a tunnel.

## Reacting to a scan

```sh
weapon react examples/reactions/look-closer.rhai --job <id>          # rehearse
weapon react examples/reactions/look-closer.rhai --job <id> --live   # act
```

Each firing is printed as a line of JSON and written to the audit log. Without `--live`,
read-only tools are called, and a call that could change something is only recorded.

| Function | Does |
|---|---|
| `on(name, handler)` | runs the handler for events of that name; a final `*` matches any ending |
| `on(name, #{ once: [...], limit: n }, handler)` | once per value of those fields, at most `n` times a minute |
| `tool(remote, tool, args)` | calls a federated tool and returns its answer |
| `emit(type, data)` | causes the event `local.<type>` |
| `log(message)` | writes to the audit log |

masscan's events are `masscan.state`, `masscan.progress`, `masscan.record`, `masscan.log` and
`masscan.missed`. A handler gets `event.name`, `event.depth` and `event.data`.

## Bounds

- Events cause events at most 4 deep, and a handler fires at most 60 times a minute.
  `lean/Weapon/Guard.lean` proves both bounds on a model of `guard.rs`.
- One firing makes at most 20 calls and emits at most 20 events, within 120 seconds of script
  time. A remote call that is under way ends by the endpoint's `timeout_seconds`.
- A handler has no shell, file or network access, no `import` and no `eval`.
- Banners and names come from scanned hosts. Treat `event.data` as untrusted text.
