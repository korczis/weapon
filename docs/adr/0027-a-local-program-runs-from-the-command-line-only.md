---
schema: adr/v1
id: adr-0027
kind: adr
title: "A local program runs from the command line only; jq is the first"
status: accepted
date: 2027-01-01
tags:
  - arsenal
  - safety
provenance:
  origin: authored
---

# ADR 0027: a local program runs from the command line only

> 2027-01-02: [ADR 0030](0030-jq-answers-over-mcp-on-data-that-the-caller-sends.md) replaces one sentence of this record,
> that no caller reaches a local program, for jq and for MCP only, once the configuration opens it. HTTP,
> Rhai and every other local program stay closed.

The arsenal had two modes. A passive program asks registries, an active one sends packets to its target. jq does
neither: it has no target and no network, and works on what it is given. The owner decided on 2027-01-01,
through the question dialog, in which order such programs come. Issue #107 records the answer:

> jq, ffmpeg and git run from the command line first. HTTP, MCP and Rhai follow only after a decision of their
> own; ADR 0017 stays as it is.

## Decision

- **A third mode, `local`.** No target, no network, no permit of an engagement. A local program is `low`, so it needs
  `modes.orchestrate` and not elevated mode.
- **`weapon arsenal local` is the only way in.** It alone hands values to the gate, and the gate starts no
  local program without them. `lookup`, a scan, a job and `weapon arsenal run` have no place for values. The
  Lean model states it as `without_values_nothing_local_starts`.
- **A new mode is closed.** `lookup` refused only an active program until now, so a third mode would have been open over HTTP, MCP
  and Rhai on the day it was added. Now it takes only a mode that `Mode::answers_callers` names, which is the
  passive one.
- **The same gate, guard and log** as for the others, with a limit that nobody has to grant: 60 seconds, or less
  with `--seconds`, and 16 MiB of output.
- **The program gets bytes and no path.** weapon opens the file or its own stdin and passes the content on. This
  is how [ADR 0021](0021-a-document-is-read-by-a-program-that-gets-no-path.md) treats a document.
- **No environment at all**, not even `PATH` or a home. The folder it works in is empty.

## What a filter of jq could read

The filter may come from somebody else, so each way out of the input was tried with jq 1.8.2 and 1.7.1.

| Way | Decided |
| --- | --- |
| `-f`, `--from-file`, `--slurpfile`, `--rawfile` | left out: they read another file |
| `-L`, `--library-path` | weapon sets it to the empty folder; no value reaches it |
| `import`, `include`, `module` | refused before the start. `import "x" as $x {search: "/folder"}` reads any JSON file or module, whatever `-L` says. The grammar of jq has the three words only at the very beginning, so a filter that begins with one is refused |
| `modulemeta` | offered; it looks in the empty folder only and finds nothing |
| `~/.jq` | not read: there is no `HOME` |
| `env`, `$ENV` | offered; both are `{}` |
| `input_filename` | offered; it knows no file, since jq got none |
| `$__prog_args` | no name that these versions know; the filter does not start |
| `debug`, `stderr`, `input_line_number`, `now` | offered; they tell of the input or the clock |
| `--arg`, `--argjson`, `--args`, `--jsonargs` | left out: they need a parameter of a name and a value, which is not built |

The filter is one word behind `--`, so it is no option, and one that begins with `-` is refused as well. Write
`(-1)` for a negative number. It stands on one line of at most 4096 bytes.

jq before 1.7 does not take `--` before its filter. It ends with code 2 and runs nothing.

## Rejected

- **jq as a passive program.** It would have been open to every caller at once.
- **An option of `arsenal run`.** That command is what `lookup` starts, and it asks for a target.
- **A check that looks for `import` anywhere.** It would refuse `.import` and a text with that word, and protect no
  better.
- **The path as an argument of jq.** jq would then tell it to the filter, and a name could be read as an option.

## What it costs

- The filter stands on the command line of jq, which other users of the machine can list, and in the audit
  log. Put no password into it.
- Memory is not bounded. A filter can fill it until the 60 seconds are over; macOS has no limit that weapon could
  set for one program.
- The bounds hold for jq itself. A jq with a hole can read and send what your account can, as any program that
  you start.
- A filter can end jq with any code, `halt_error(3)` for one. What weapon says about a code is then not what
  happened.
- A line longer than 64 KiB is told in pieces, as with every program of the arsenal.

## Held by

`crates/weapon/tests/local.rs`, with the real jq; it is installed in CI, where a missing one is an error.
`gate.rs::a_local_program_runs_only_with_values_and_without_an_environment`,
`catalog.rs::a_caller_reaches_only_the_passive_mode` and `param.rs` in weapon-arsenal, and
[`Arsenal.lean`](../../lean/Weapon/Arsenal.lean).
