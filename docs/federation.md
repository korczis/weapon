# Joining another tool to weapon

weapon drives other programs. Each stays its own process or its own module, with its own licence
and its own rules. Joining one is configuration; weapon is not built again. ADR
[0003](adr/0003-one-federation-path.md) has the reasons.

The commands below need your configuration: `export WEAPON_CONFIG="$PWD/weapon.toml"`.

## A server with tools

A `[[federation]]` entry in `weapon.toml` names an MCP server over HTTP. Only `http://` is
supported; reach another host through a tunnel. `token_env` names the variable that holds the server's
token, never the token itself, and `timeout_seconds` (60) ends a call that does not answer.

```toml
[[federation]]
name = "waveglass"
url = "http://127.0.0.1:8073/mcp"
allow = ["tune"]
effects = { spectrum = "read", tune = "change" }
```

```bash
weapon tools waveglass
weapon call waveglass spectrum '{"points":128}'
```

What a tool does decides who may call it.

| Effect | Read from the server's annotations | Runs |
| --- | --- | --- |
| `read` | `readOnlyHint` is true | whenever `orchestrate` is on |
| `change` | `openWorldHint` is false | when the tool stands in `allow` |
| `emit` | anything else, silence included | only as a scan, see below |

`effects` speaks for a server that is silent. Against a server that is not, it can only raise. A tool
with the name that some scanner has as its `start` is always `emit`, on every configured server,
whatever that server or `effects` says.

## A scanner

A server that scans also gets `[federation.scan]`. The lines for masscan are in
[`federation/masscan.toml`](../federation/masscan.toml) and in `weapon.example.toml`.

- `plan`, `start`, `cancel`: the names of the tools.
- `sources` (in `[[federation]]` itself): folders with the scanner's own programs. weapon lists what
  it finds there and does not run it, so `invoke` does not start the scanner past the engagement. A
  relative path starts at the folder of the configuration file, and a folder that is not there is an
  error. Name every copy of the scanner under `root`: only a copy with the same id is closed with
  the one you named. A script of yours that starts the scanner is not closed.
- `[federation.scan.arguments]`: what this scanner calls the targets, the ports, the rate and the
  other parts of a scan. The tool that starts scans has to take the targets,
  the ports, the rate, a duration and a key, the exclusions when there are any, and `offline` for an
  offline scan; otherwise nothing starts. `label` is optional: it takes the key once more, for a
  scanner that shows it in its list of jobs.
- `[federation.scan.events]`: which tool tells a job's events, and where they stand in its answer.
- `[federation.scan.events.jobs]`: which tool lists the jobs, which states mean that one is
  open, and where a job tells its `label`. `weapon react` needs it to follow every job; without it,
  `--job` names one. `weapon scan` needs it to find a job whose answer was lost.
- `[federation.scan.answer]`: where in the plan the ranges, ports, rate, `transmits`, fingerprint
  and refusal stand, as JSON pointers.

A scan needs an engagement: copy [`engagement.example.toml`](../engagement.example.toml), write
what the client agreed to, name the file in `weapon.toml`, and put the starting tool in `allow`.

```bash
weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}' --plan
```

With `--plan` the scanner only says what it would do. Without it the scan runs, in this order:

1. The action is judged against the engagement: addresses, ports, rate, duration, end.
2. The scanner plans. The planned addresses, ports and rate are compared with the permit, and with
   `offline` the plan has to say that it transmits nothing.
3. The intent is written to the audit log. If that fails, nothing starts.
4. The scan starts, once. When the answer is lost, is an error or names no job, the start is not sent
   again. weapon looks for the job by its label: once when the tool itself answered with an error,
   otherwise up to three times. After 10 seconds it asks nothing more; a question under way may take
   `timeout_seconds`.
   When it finds none, the error names the run's key, which masscan shows as the job's label. After a
   lost answer the scan may still start.
5. The job, answered or found, is compared with the plan. A job of the list is read with `id` of
   `[federation.scan.events.jobs]` and with `job_plan` of the scanner. When a job differs, weapon asks
   the scanner to cancel it and reports what the scanner answered. It does not wait for the job to
   end. More than one job with the key is an error that names them all.

`"offline": true` in the action does everything except transmit.

## A library

A `[[library]]` is a WebAssembly module of another project, asked in JSON.

```toml
[[library]]
name = "survey"
path = "survey.wasm"
sha256 = "..."            # shasum -a 256 survey.wasm
entry = "wg_call"
alloc = "wg_alloc"
free = "wg_free"
begin = { op = "begin", bands = [] }
```

```bash
weapon library survey '{"op":"ask","question":"emissions","args":{},"here":0}'
```

The module must import nothing, so it reaches no file, no network and no clock. Only the file with
this hash is loaded. One question may cost `fuel` instructions and the module may hold
`memory_mib` of memory; the defaults are 2,000,000,000 and 256. The interface is the one of waveglass's `native/json`: `wg_alloc`,
`wg_free` and an entry that takes the place and length of a JSON text and answers the place of a
length (u32, little endian) followed by JSON.

A library may instead name `input`, `run` and `output`, as algoglyph's lab does: `input(length)` gives
the place for the question, `run(length)` answers the length of the answer, and `output()` its place.
Give one set, complete. `weapon.example.toml` has both.

waveglass's `survey` is built so:

```bash
cargo rustc --release --manifest-path external/waveglass/native/survey/Cargo.toml \
    --lib --crate-type cdylib --target wasm32-unknown-unknown
```

## From a program, an agent or a script

The operations are defined once, in `crates/weapon-core/src/operations.rs`. HTTP, MCP and
Rhai are derived from that list. The commands are written by hand and call the same operations. All
four pass the same checks.

<!-- derived:operations -->
| Operation | Command line | HTTP | MCP | Rhai |
| --- | --- | --- | --- | --- |
| The tools a joined server publishes, what each does, and the hash of that contract | `weapon tools` | `POST /tools` | `weapon_tools` | `operate("tools", #{…})` |
| Call a tool of a joined server; one that may reach the network is refused | `weapon call` | `POST /call` | `weapon_call` | `operate("call", #{…})` |
| Run one scan inside the engagement of the configuration, or only plan it | `weapon scan` | `POST /scan` | `weapon_scan` | `operate("scan", #{…})` |
| One page of what a scan found, after a cursor | `weapon events` | `POST /events` | `weapon_events` | `operate("events", #{…})` |
| Ask a library that runs inside weapon; the questions share its memory | `weapon library` | `POST /library` | `weapon_library` | `operate("library", #{…})` |
<!-- /derived -->

```bash
curl -H "authorization: Bearer $(cat .weapon/local-token)" \
  -H 'content-type: application/json' http://127.0.0.1:8787/scan -d '{"remote":"masscan",
  "plan":true,"action":{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}}'
```

An agent or a program can therefore start a scan, but only inside the engagement that you wrote. No
request can carry or widen one. Whoever has the local token of the HTTP server has that right,
and a process of your user can read it. Keep the server on loopback. To take it away from everybody, leave `engagement` empty or the starting tool out of
`allow`.

## Holding a server to its tools

`weapon tools masscan` also answers `contract`, a hash of everything the server says about its
tools. Copy it to `contract` in the `[[federation]]` entry. From then on a server with other tools,
other descriptions or other annotations is refused until you look at it again and copy the new hash.

## The proof that it works

`just neighbours` starts the real masscan, waveglass and majordomus servers, loads the libraries of
waveglass and algoglyph, and runs the paths above against them. CI does it on each change, from the pinned submodules.
Nothing is transmitted. Its scan results are kept in [`site/runs.json`](../site/runs.json) and
compared on every run. One of the tests runs the built `weapon` itself and
asks each operation through all four ways in: the answers agree, each scan is logged with its
engagement, and a target outside it is refused everywhere.

## Limits

IPv4 only.

weapon passes the duration on and cannot check it, because the plan does not state it. The end of
the engagement is checked at the start, so a job that waits in the scanner's queue can begin later.
And the engagement binds the operation `scan` only: a script or a recipe of yours that runs a scanner by
itself is not judged by it.
