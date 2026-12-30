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
- A list written inside a text, such as the theorems of a paper or the tools of a page, stands in
  `docs/claims.toml` as a `[[list]]` with its section and its source. A new name then has to enter the text,
  in both languages of the site. What the text leaves out on purpose is listed there with the reason.
- A setting stands in `weapon.example.toml` with its default, switched on or in a comment. A value there
  that is only an example has `Default: …` in the comment above it. `just docs` renews the table of
  `docs/settings.md`.
- Every file and region that a program writes stands in `scripts/gates/generated.json` with its source, the
  command that writes it, the check that refuses a stale one and the gate that runs the check.
  `just generate` writes them again, `just generate --check` asks the checks. The pre-commit hook writes
  the quick ones again when a source is staged, and stages them by path.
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
a TOML example the program refuses, a stale derived list, and a name that the section of a `[[list]]` in
`docs/claims.toml` leaves out. It also refuses an entry whose section is gone, that speaks of a name its
source no longer has, or whose source gives fewer than two names. It does not find a list that nobody
declared. The OpenAPI document needs no comparison: it, the router
and the list at `/` are made from the one table in `crates/weapon/src/routes.rs`, and a test refuses an address
served beside it. `crates/weapon/tests/rules.rs` refuses a port of this machine that is neither the default of
the server nor one of `weapon.example.toml`, in `README.md`, `docs/` and the texts of the site. The hooks run
`docs.rs` before each commit and push, and CI runs it with the tests, so a clone without
the hooks is judged too. Decision records are held to their links only.

`crates/weapon/tests/examples.rs` fails when a script under `examples/` is run by no test, when one says
something else than its table, and when the page about Rhai leaves out a function in either language. That page, the editor and the matrix of
features know the functions of `FUNCTIONS`: `crates/weapon-core/tests/rhai_functions.rs` refuses one that the
engine gives to a script beside that list. The functions of a reaction (`reactor.rs`) are not in it.

`crates/weapon/tests/settings.rs` asks serde for every key of the configuration, at every depth. It fails
when `weapon.example.toml` leaves one out, or shows another default without saying so; when the table of
`docs/settings.md` is stale; and when a document or a text of the site names, in code marks, a setting
below a table of the configuration that does not exist.

`scripts/gates/generated.mjs` refuses a listed file, region or source that is gone, a check that its gate
does not run, and what the list leaves out: a marked region, a file of any kind that says it is generated, a
script that takes `--write` or `--check`. A check counts only as a whole command that a gate or its shell script
always runs and stops at: in a comment, in a block or before `|| true` it asks nothing. It does not find a generated file without a mark whose program takes
neither option. The list says which entries need Lean or the real neighbours: `just generate` names them
and leaves them to CI. The hook refuses a generated file with changes that are not staged, and one that it
wrote from a listed source with such changes, because the commit would not hold what the file says.

Commands are read in code marks and in blocks marked `sh`, `bash`, `zsh`, `shell`, `console` or not
marked at all; a drawing is marked `text`. A setting named without its table, such as
`max_depth`, is not checked in a sentence, nor is the default a sentence gives it, nor a default in the example
of a neighbour, a library or the grouping. The hook reads the working tree, not the staged one; CI reads the commit. No check can
tell whether a sentence is true. The author reads the documents a change touches, and the reviewer asks
for it. An independent reader does so before each release: `project.texts-are-read-before-a-release`.

# Verification

```sh
just hooks        # once per clone
just docs-check
cargo test -p weapon --test examples
```

```json
{
  "gates": ["documents", "coverage", "existence", "generated", "renewed", "gates-tested"],
  "tests": [
    "crates/weapon/tests/docs.rs::the_documents_follow_the_code",
    "crates/weapon/tests/docs.rs::a_list_that_leaves_a_name_out_is_refused",
    "crates/weapon/tests/docs.rs::a_changed_limit_and_a_list_without_its_marks_are_refused",
    "crates/weapon/tests/rules.rs::a_text_names_no_other_port_of_this_machine",
    "crates/weapon/src/routes.rs::every_method_that_is_served_stands_in_the_table",
    "crates/weapon/src/routes.rs::no_address_is_served_beside_the_table",
    "tests/gates.test.mjs",
    "crates/weapon/tests/settings.rs::the_example_and_the_documents_name_every_setting",
    "crates/weapon/tests/examples.rs::every_example_says_what_it_is_for",
    "crates/weapon/tests/examples.rs::the_page_about_rhai_names_every_function",
    "crates/weapon-core/tests/rhai_functions.rs::a_script_gets_no_function_that_the_list_does_not_name"
  ]
}
```
