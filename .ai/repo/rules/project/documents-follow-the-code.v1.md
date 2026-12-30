---
id: project.documents-follow-the-code
version: 1
kind: rule
title: The documents follow the code
description: A change that alters what weapon does changes the documents that describe it in the same commit; what a program can compare is compared on every commit, every push and in CI.
statement: Never land a change of behaviour without the documents that describe it, never type a list that the program can print, and never leave a link, path, command, option, recipe or variable in a document that does not exist.
status: active
class: blocking
depends_on: []
tags: [docs, quality]
---

# Rationale

In December 2026 four independent readers compared every document with the code. None had to go, and
two in three were wrong somewhere: an install command that cargo refuses, a configuration file that
nothing reads, seven MCP tools where there are fourteen, a scope promised for programs it does not
cover. Each had been true once.

# Required behaviour

- A change of a command, route, tool, setting, limit or guarantee corrects every document that states
  it, in the same change. Search for the old wording before the commit: `git grep`.
- A list that the program can print stands between `<!-- derived:NAME -->` and `<!-- /derived -->`.
  `just docs` writes it; a hand never does.
- A sentence about safety says what enforces it and where it ends (`docs/register.md`, rules 3 and 4).
- An example under `examples/` starts nothing the reader did not name, says what came of it, and is run by a
  test the way a reader runs it. One that asks a neighbour is also run against the real one.
- A decision record in `docs/adr/` keeps its history. What became of it goes in a dated note.
- A document is deleted only when nothing links to it and its content stands elsewhere.

# Sentences no program can compare

Decided and not built yet. On 2026-12-30, in session 730cd223-8743-41b1-8f6d-3d73c69ada43, the owner
was asked through the question dialog:

> Jak má pravidlo "vždy synced" hlídat běžné věty v dokumentech a na webu? Čísla a seznamy odvozené
> z kódu (příkazy, funkce, cesty API) budou blokovat vždy. U ostatních vět jsem zkusil kontrolu "kód
> se změnil, projdi text" na historii: v 16 posouzených případech změna ani jednou neudělala z textu
> nepravdu a ve 2 v něm po ní něco chybělo.

Answer: **"Čtení před vydáním (Recommended)"**. In English: before each release a reader who did not
write the texts compares them with the code, and without a dated record of that reading there is no release. Cost:
between releases a sentence can be out of date for a while. Turned down: a confirmation of every text that names
changed code, which would have stopped 13 of the last 26 merges, and no check of prose at all.

# Failure behaviour

`crates/weapon/tests/docs.rs` fails and names the file and the words: a link or anchor that leads
to nothing git tracks, a path in code marks that starts with a folder of this repository and does not
exist, a `weapon` command or long option, a `just` recipe or a `WEAPON_` variable that nothing reads,
a TOML example the program refuses, a stale derived list, and a crate, submodule, proof, script
function or workflow that its document leaves out. The hooks run it before each commit and push, and CI
runs it with the tests, so a clone without the hooks is judged too. Decision records are held to their links only.

`crates/weapon/tests/examples.rs` fails when a script under `examples/` is run by no test, when one says
something else than its table, and when the page about Rhai leaves out a function in either language.

Commands are read in code marks and in blocks marked `sh`, `bash`, `zsh`, `shell`, `console` or not
marked at all; a drawing is marked `text`. A setting named in a sentence is not checked, only one in a
TOML example. The hook reads the working tree, not the staged one; CI reads the commit. No check can
tell whether a sentence is true. The author reads the documents a change touches, and the reviewer asks
for it.

# Verification

```sh
just hooks        # once per clone
just docs-check
cargo test -p weapon --test examples
```
