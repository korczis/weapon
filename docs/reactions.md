# Federated tools and reactions

*[Česky](reactions.cs.md)*

weapon calls the tools of neighbouring MCP servers and runs Rhai handlers on their events.
The commands below need your configuration: `export WEAPON_CONFIG="$PWD/weapon.toml"`.

## Calling a tool

`weapon tools` and `weapon call` are described in [Joining another tool](federation.md). A handler
follows the same rule: a tool that reads runs, one that changes its server has to stand in `allow`,
and one that may reach the network is refused, listed or not.

## Reacting to a scan

```sh
weapon react examples/reactions/look-closer.rhai               # rehearse, on every job
weapon react examples/reactions/look-closer.rhai --job <id>    # one job, to its end
weapon react my-handlers.rhai --live                           # make the changing calls too
```

Without `--job`, weapon follows every job that is open or starts later, until it is interrupted.
Jobs that were over before are left alone. An open one is followed from its first event, so a
watch that is started again repeats the events of the jobs still open. `once` remembers over all
jobs, the last 10,000 values of each handler: add `"job"` to its fields to run once per job. An event that
lacks a field of `once` is no duplicate of anything: its handler runs, and `without` in the firing names
the field. So a misspelt name shows in the first line and hides nothing. The configuration says how the jobs are
listed, in `[federation.scan.events.jobs]` (see `weapon.example.toml`).

With more than one scanner configured, `--remote <name>` says which one to follow.

Each firing is printed as a line of JSON and written to the audit log. Without `--live`, a
tool is called only when its server marks it read-only and `effects` does not say that it does more.
Every other call is only recorded, also when `effects` says `read`. With `--live` it is made, if the tool may run. A tool that may reach the network is
refused in a handler either way: a scan starts only through `weapon scan`, inside the engagement.

HTTP, MCP, WebMCP and `operate` in a script can only rehearse: `POST /react` and `weapon_react` take
`remote`, `job` and the text of the `script`, run the handlers on what the job has told so far, and
answer the `firings`. They follow nothing and have no `--live`. One request begins no further firing after
30 seconds, tells at most 500 firings and gives each 10 seconds, also in the middle of what one event
causes; `cut` says that it stopped early.

## What was refused

An event that is refused does not come again by itself. So a reaction ends with a `sum`: the command says it
on stderr, also when Ctrl-C ends a watch, and a rehearsal has it in its answer.

| Number | Counts |
|---|---|
| `run`, `failed` | the firings that ran, and those of them that ended with an error |
| `too_deep`, `duplicate`, `rate_limited` | events that a handler was refused, by the rule that refused it |
| `too_many` | firings that were due when their event had led to the most it may |
| `without_a_field` | events that lack a field of `once` |
| `forgotten_keys` | values of `once` that were forgotten for newer ones; one that comes again runs again |

A list made by a handler is complete only if `too_many` and `rate_limited` are 0. The records of the job are
complete either way: `weapon records <remote> <job>`.

## Functions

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
- One event leads to at most 500 firings, with everything the handlers cause and whatever refuses them, and
  however long each of them takes. What is still due then is not made: one last line with the verdict
  `too_many` says in `dropped` how many that were. `script.reaction_firings` changes the bound.
  `lean/Weapon/Guard.lean` proves these three bounds on a model of `guard.rs` and `reactor.rs`.
- When a reaction starts a job on the watched scanner and the answer names it, the job's events
  count as one deeper, so jobs that cause jobs end too. weapon knows only what its own run
  started: a job whose start was not answered, or one from before a restart, counts as depth 0. Each event
  of such a job may lead to 500 firings of its own.
- A watch looks at the list about every 5 seconds (`wait_ms`). Each look and each read of a job is
  a call of the scanner, which leaves two lines in the audit log: about 35,000 a day with no job open.
- A scanner that does not answer is asked again after 10 seconds, then less often, up to once a
  minute. After 10 failed looks in a row, at least 7 minutes, or a failed first look, weapon ends with
  the error. A job that cannot be read three times in a row is left, and the others go on. masscan
  numbers the events of a job anew when it restarts, so the end of a job that the restart
  interrupted is not told.
- One firing makes at most 20 calls and emits at most 20 events, within 120 seconds of script
  time and 1,000,000 script steps. A remote call that is under way ends by the endpoint's `timeout_seconds`. A handler that
  waits in `sleep` ends in time too.
- `script.reaction_seconds` and `script.reaction_operations` change these two bounds. The size of a value
  and the number of variables are bounded as in every script (`script.text_bytes`, `script.items`,
  `script.variables`).
- A handler has no shell, file or network access, no `import` and no `eval`.
- What a handler prints, with `print` or `debug`, stands in `printed` of its firing and never on a line
  of its own, so a banner with a line break cannot pass for a firing. A firing keeps a bounded part of it
  and counts the lines it left out in `left_out`. What the script prints while it is loaded goes to stderr.
- Banners and names come from scanned hosts. Treat `event.data` as untrusted text.
