# Joining another tool to weapon

weapon drives other programs. Each stays its own process or its own module, with its own licence
and its own rules. Joining one is configuration; weapon is not built again. ADR
[0003](adr/0003-one-federation-path.md) has the reasons.

## A server with tools

A `[[federation]]` entry in `weapon.toml` names an MCP server over HTTP.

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
| `read` | `readOnlyHint` is true | always |
| `change` | `openWorldHint` is false | when the tool stands in `allow` |
| `emit` | anything else, silence included | only as a scan, see below |

`effects` speaks for a server that is silent. Against a server that is not, it can only raise.

## A scanner

A server that scans also gets `[federation.scan]`. The lines for masscan are in
[`federation/masscan.toml`](../federation/masscan.toml) and in `weapon.example.toml`.

- `plan`, `start`, `cancel`: the names of the tools.
- `sources` (in `[[federation]]` itself): folders with the scanner's own programs. weapon lists what
  it finds there and does not run it, so `invoke` cannot start the scanner past the engagement.
- `[federation.scan.arguments]`: what this scanner calls the targets, the ports, the rate and the
  other parts of a scan. A tool that starts scans without taking a duration and a key is refused. Of
  the other parts, one the tool does not take is left out, and the plan has to match without it.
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
4. The scan starts, once. A start whose answer is lost is not sent again.
5. The job is compared with the plan. A job that differs is cancelled.

`"offline": true` in the action does everything except transmit.

## A library

A `[[library]]` is a WebAssembly module of another project, asked in JSON.

```toml
[[library]]
name = "survey"
path = "survey.wasm"
sha256 = "..."            # shasum -a 256 survey.wasm
entry = "wg_call"
begin = { op = "begin", bands = [] }
```

```bash
weapon library survey '{"op":"ask","question":"emissions","args":{},"here":0}'
```

The module must import nothing, so it reaches no file, no network and no clock. Only the file with
this hash is loaded. One question may cost `fuel` instructions and the module may hold
`memory_mib` of memory. The interface is the one of waveglass's `native/json`: `wg_alloc`,
`wg_free` and an entry that takes the place and length of a JSON text and answers the place of a
length (u32, little endian) followed by JSON.

waveglass's `survey` is built so:

```bash
cargo rustc --release --manifest-path external/waveglass/native/survey/Cargo.toml \
    --lib --crate-type cdylib --target wasm32-unknown-unknown
```

## The proof that it works

`just neighbours` starts the real masscan server and the real waveglass server and runs every path
above against them, the library included. CI does it on each change, from the pinned submodules.
Nothing is transmitted. Its scan results are kept in [`site/runs.json`](../site/runs.json) and
compared on every run.

## Limits

IPv4 only. `scan` and `library` are commands of the shell; HTTP, MCP and Rhai do not have them yet.
A server's contract is read when it is connected and is not pinned.

weapon passes the duration on and cannot check it, because the plan does not state it. The end of
the engagement is checked at the start, so a job that waits in the scanner's queue can begin later.
And the engagement binds `weapon scan` only: a script or a recipe of yours that runs a scanner by
itself is not judged by it.
