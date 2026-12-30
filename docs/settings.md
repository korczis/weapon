# Every setting

Each key that `weapon.toml` may hold, and what weapon takes without it. The table is derived from the
program's own types: `just docs` renews it, and a test refuses a stale one. What each key is for stands
in the comments of [`weapon.example.toml`](../weapon.example.toml); how a neighbour is added,
in [federation.md](federation.md).

A key that has to be there belongs to a table you may leave out as a whole, such as a `[[library]]`.

The sizes under `[script]` hold for one value: `script.text_bytes` for its text and `script.items` for its
entries, with everything inside it. `script.variables` is for the script, and again for each of its functions
that runs. Its functions call each other 16 deep at most, and a call takes at most 32 arguments. What all of
it takes together, the names in a map included, is held by `script.memory_mib`, 1,024 MiB by default. weapon
has its own in place of those functions of Rhai that make a large value in one call, such as `replace`, or
gather what a function says about each entry, such as `map`: they know the size first, or measure after each
entry. Comparing two values and writing one as a text look at each part once, so one step is short also over
the largest value, and `script.seconds` ends the script soon after. A script that goes past one of these bounds ends, and the error names the setting. A value is counted
anew at each change, so to fill a very long list entry by entry takes long.

A script runs on a thread of its own, whose stack holds a value of `script.items` entries however deep they
nest. The more entries you allow, the more address space each script asks for; where the system refuses it, no
script starts and the error names `script.items`. A value that nests more than 128 deep stays inside the
script: `to_json`, `operate`, `invoke`, `tool` and `emit` refuse it.

A function that takes a variable from around it is written where it is asked: `list.map(|x| x + n)` works,
`let f = |x| x + n;` is refused, and so is `curry`. Kept in a variable, such functions could hold each other
without end.

<!-- settings -->
| Setting | Without it |
| --- | --- |
| `audit_log` | `".weapon/audit.jsonl"` |
| `bind` | `"127.0.0.1:8787"` |
| `engagement` | none |
| `exec_token` | none |
| `federation` | none |
| `federation.allow` | none |
| `federation.contract` | none |
| `federation.description` | none |
| `federation.effects` | none |
| `federation.name` | has to be there |
| `federation.scan.answer.fingerprint` | has to be there |
| `federation.scan.answer.ports` | has to be there |
| `federation.scan.answer.ranges` | has to be there |
| `federation.scan.answer.rate` | has to be there |
| `federation.scan.answer.refusal` | has to be there |
| `federation.scan.answer.transmits` | has to be there |
| `federation.scan.arguments.exclude` | has to be there |
| `federation.scan.arguments.key` | has to be there |
| `federation.scan.arguments.label` | none |
| `federation.scan.arguments.offline` | has to be there |
| `federation.scan.arguments.ports` | has to be there |
| `federation.scan.arguments.rate` | has to be there |
| `federation.scan.arguments.seconds` | has to be there |
| `federation.scan.arguments.targets` | has to be there |
| `federation.scan.cancel` | has to be there |
| `federation.scan.cancel_job` | has to be there |
| `federation.scan.events.after` | has to be there |
| `federation.scan.events.cursor` | has to be there |
| `federation.scan.events.data` | has to be there |
| `federation.scan.events.events` | has to be there |
| `federation.scan.events.finished` | has to be there |
| `federation.scan.events.job` | has to be there |
| `federation.scan.events.jobs.after` | has to be there |
| `federation.scan.events.jobs.id` | has to be there |
| `federation.scan.events.jobs.jobs` | has to be there |
| `federation.scan.events.jobs.label` | none |
| `federation.scan.events.jobs.limit` | has to be there |
| `federation.scan.events.jobs.next` | has to be there |
| `federation.scan.events.jobs.open` | has to be there |
| `federation.scan.events.jobs.page` | has to be there |
| `federation.scan.events.jobs.state` | has to be there |
| `federation.scan.events.jobs.tool` | has to be there |
| `federation.scan.events.kind` | has to be there |
| `federation.scan.events.kinds.progress` | none |
| `federation.scan.events.kinds.record` | none |
| `federation.scan.events.kinds.state` | none |
| `federation.scan.events.limit` | has to be there |
| `federation.scan.events.missed` | has to be there |
| `federation.scan.events.page` | has to be there |
| `federation.scan.events.partial` | none |
| `federation.scan.events.progress.found` | none |
| `federation.scan.events.progress.percent` | none |
| `federation.scan.events.progress.sent` | none |
| `federation.scan.events.progress.total` | none |
| `federation.scan.events.reason` | none |
| `federation.scan.events.state` | none |
| `federation.scan.events.tool` | has to be there |
| `federation.scan.events.wait` | has to be there |
| `federation.scan.events.wait_ms` | has to be there |
| `federation.scan.job` | has to be there |
| `federation.scan.job_plan` | has to be there |
| `federation.scan.plan` | has to be there |
| `federation.scan.records.banner` | has to be there |
| `federation.scan.records.closed` | has to be there |
| `federation.scan.records.count` | has to be there |
| `federation.scan.records.created` | has to be there |
| `federation.scan.records.done` | has to be there |
| `federation.scan.records.ip` | has to be there |
| `federation.scan.records.job` | has to be there |
| `federation.scan.records.job_tool` | has to be there |
| `federation.scan.records.limit` | has to be there |
| `federation.scan.records.next` | has to be there |
| `federation.scan.records.offset` | has to be there |
| `federation.scan.records.open` | has to be there |
| `federation.scan.records.page` | has to be there |
| `federation.scan.records.port` | has to be there |
| `federation.scan.records.presence` | has to be there |
| `federation.scan.records.proto` | has to be there |
| `federation.scan.records.records` | has to be there |
| `federation.scan.records.service` | has to be there |
| `federation.scan.records.state` | has to be there |
| `federation.scan.records.status` | has to be there |
| `federation.scan.records.steady` | has to be there |
| `federation.scan.records.tool` | has to be there |
| `federation.scan.records.total` | has to be there |
| `federation.scan.start` | has to be there |
| `federation.sources` | none |
| `federation.timeout_seconds` | `60` |
| `federation.token_env` | none |
| `federation.url` | has to be there |
| `groups.capability` | has to be there |
| `groups.library` | has to be there |
| `groups.most_edges` | has to be there |
| `groups.most_vertices` | has to be there |
| `library` | none |
| `library.alloc` | none |
| `library.begin` | none |
| `library.description` | none |
| `library.entry` | none |
| `library.free` | none |
| `library.fuel` | `2000000000` |
| `library.input` | none |
| `library.memory_mib` | `256` |
| `library.name` | has to be there |
| `library.output` | none |
| `library.path` | has to be there |
| `library.run` | none |
| `library.sha256` | has to be there |
| `live_origins` | none |
| `local_token` | none |
| `max_depth` | `4` |
| `modes.elevated` | `false` |
| `modes.exec` | `false` |
| `modes.introspect` | `true` |
| `modes.orchestrate` | `true` |
| `modules_dir` | `"external"` |
| `plugins_dir` | none |
| `rhai_dir` | `".weapon/scripts"` |
| `root` | `"~/dev"` |
| `script.items` | `100000` |
| `script.memory_mib` | `1024` |
| `script.operations` | `100000000` |
| `script.reaction_operations` | `1000000` |
| `script.reaction_seconds` | `120` |
| `script.seconds` | `3600` |
| `script.text_bytes` | `1048576` |
| `script.variables` | `64` |
<!-- /settings -->
