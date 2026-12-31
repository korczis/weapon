# What the audit log records

*[Česky](README.cs.md)*

The measurements behind the paper `site/i18n/use-cases/invocation-timeline.toml`. Node 22 or
later and `just` are needed. Each script works in a temporary folder and removes it.

```sh
cargo build -p weapon
node docs/experiments/invocation-log/requests.mjs target/debug/weapon
node docs/experiments/invocation-log/parallel.mjs target/debug/weapon
```

| Script | Measures | Published result |
|---|---|---|
| `requests.mjs` | lines left by 15 MCP requests, the same with a log that cannot be written, and what a hash chain detects | 9 requests leave a line, 6 leave none (7 and 8 before refusals were logged); without a log nothing is run: every `invoke`, command and script that calls something is refused, while reads and a script that only logs go through; the chain misses a cut end and a recomputed chain |
| `parallel.mjs` | records sharing a line after 2,000 HTTP calls with 1, 4, 8 and 16 clients | none; a build from before the single write had 0, 67, 266 and 564 of 6,000 (three repetitions) |

A script exits 1 when its result differs. The number of times out of file order depends on the
machine, so it is shown and not compared. Published on macOS 26.5.1, Apple silicon with 18 cores,
27 December 2026; `requests.mjs` measured again on 29 December 2026, after refusals were logged.
