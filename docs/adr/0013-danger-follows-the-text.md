---
schema: adr/v1
id: adr-0013
kind: adr
title: "A capability is defined by a hash, and its danger follows what its text shows"
status: accepted
date: 2026-12-30
tags:
  - security
  - capabilities
  - discovery
provenance:
  origin: authored
---

# ADR 0013: definitions, signs and the operator's word

Closes what ADR 0004 left open of findings F3 and F4 in `PAPER.md` §6.

## The owner's answer

The owner decided on 2026-12-31 (asked with AskUserQuestion, session 38d05894-d093-47a5-9d43-5cee1bf4e3f2) how strict
point 5 is.

- Question: "weapon nově čte obsah skriptů a receptů a vysoké riziko odmítne, dokud ho nepovolíte. Někdy ale text
  nedokáže sledovat do konce (neznámý přepínač, cesta z proměnné). Má odmítat i to? Dnes jsou všechny vaše skripty
  střední a spustí se."
- Answer: "I to, co nepřečte". Its text: "Přísnější: odmítne se 76 % položek v [velkém repozitáři], 66 % v [menším],
  32 % ve weaponu. Cena: většinu vlastních receptů budete povolovat jeden po druhém, nebo necháte trvale zapnutý
  režim elevated, který pustí všechno."

In brackets: the names of two other repositories, left out here. In English: what weapon cannot follow is refused as well, at the price of opening most own recipes one by one. The
way to lower that price is to teach `grammar.rs` more commands, never to let an unread text pass.

## What the mark is

The danger of a capability is help for the operator, read from the text. It is not a boundary, and weapon does
not promise to find every dangerous script. The boundaries are the exec token, elevated mode and the
engagement. The mark says which entries deserve a look before they run, and why.

## Decision

1. **A definition is a hash.** A saved Rhai script, or a script that runs no other file of the workspace, is its file, so `shasum -a 256` tells the same
   hash. A recipe is four parts: its text with its attributes, its parameters, its dependencies with their
   own texts, and the settings of its file with the place and hash of every file taken in by `import`, in
   their order; one that may be missing and is counts as missing. A Cargo binary is its `Cargo.toml`, its
   sources and `build.rs`, those of each crate that it takes from a folder of the tree, the files that they take
   in with `include!` or `#[path]`, `Cargo.lock`, and the settings of `cargo` and the manifests above it, each by
   place and hash. A script or a recipe that runs files of the workspace has them as a part `started`. The
   settings of a recipe hold the file of variables that the justfile loads as well. A plugin is its
   description and the bytes of its library. The hash of several parts is the SHA-256 of the lines
   `part hash`, sorted.
2. **`manifest` and `drift`** are operations like any other. They read, run nothing and log nothing when
   they succeed. The same files at the same places give the same bytes: files are walked by name, places are
   told from the root on, and a justfile in the root is always `root` in an identifier, whatever the folder
   is called.
3. **What was not read is never the same.** An entry without a hash, or with a part that was not read, stands
   in a list `unread` of its own, and `drifted` is then `null` and not `false`. `expect` refuses it, and no
   rule lowers it. A link or an import that leaves the workspace is such a part, and no hash of what lies
   there is published. A justfile, a `Cargo.toml`, a saved script or a folder that could not be opened stands in
   `unread_files`, and `drifted` is `null` then as well. Three more parts count as not read: what `cargo`,
   `make`, `npm` and the like start in the workspace, because only they know which files that is, an
   `include!` whose file the text does not tell, and dependencies without a `Cargo.lock`.
4. **A call reads the files again.** `Registry::judge` takes the danger, the number of arguments and the hash
   from the files of now, so a server that listed them long ago does not judge an old text. `expect` in the
   input of `invoke` refuses another definition, on every surface.
5. **High means one of two things**: weapon saw a listed sign, or it could not follow a text in a language that it
   reads, which are the shell and `just`. A saved Rhai script is always medium, because it gets no shell and each
   call that it makes is judged on its own. Medium means: no listed sign in a text that weapon could
   follow; that is no proof that it does no harm. One table, `SIGNS` in
   `crates/weapon-core/src/signs.rs`, says what else counts: deleting outside a build or temporary folder,
   writing outside the workspace, changing something on another machine, taking another user's rights, running
   a download, working on a disk. A listed program is understood only with the verbs and options that
   `grammar.rs` knows for it: any other verb, option, short form or cluster of letters is a sign. A program that is
   not listed is itself code that weapon does not read, and stands in `unread_code`. Its words are looked
   through: a file of the workspace that can be run and stands among them is followed, also behind
   `--option=`, and a listed program, also one in quotes, is judged as that command.
6. **The text is followed, not searched.** `shell.rs` reads the grammar of `sh` and `bash` and stops at the first
   thing that it does not know. `trace.rs` gives each variable the values that the text can give it, follows
   every branch, function and wrapper such as `env`, `timeout` or `xargs`, and leaves a mark for what the
   text does not tell. `just_words.rs` does the same for the lines of a justfile and for `{{ }}`. The program
   that a recipe names for its text (`set shell`, `[script(…)]`, the first line `#!`) is judged as a command.
   A recipe has the signs of every recipe it leads to, and of every file of the workspace that it runs
   (`chase.rs`), with "through `scripts/deploy.sh`" before them. The file is
   followed with the words that it is given there, and a pattern such as `tests/*.sh` means each file that fits
   it. A path before the name of a program is that file, whatever it is called: `./bin/node x.mjs` runs two files
   of the workspace. A text read in by `source` is followed where it stands.
   A text that brings something into the workspace from elsewhere and afterwards runs or builds anything
   there is high, and so is one that writes a file and then runs it, or writes a `Makefile` or
   `package.json` and then starts the program that reads it. A new text over a file that is there, outside a build
   folder, counts as deleting it. A variable that a program takes orders from, such as `GOFLAGS` or `GIT_DIR`,
   is a sign when a text sets it for others; `steers` in `trace.rs` has the names and the harmless ones.
7. **Code that weapon does not read is named and is medium.** A program in no list, a `.mjs`, a Cargo binary,
   code in quotes behind `python -c`, and what `cargo test`, `docker build`, `make` or `npm test` start stand in the field
   `unread_code` of the list, the manifest and the log, and `why` says "it starts code that weapon does not
   read". A `.mjs` that is called and the same one through a recipe get one answer. Such a text
   is still looked through for commands in quotes, so `exec('git push')` is high. `[danger]` with
   `unread_code = "high"` closes all such entries by one line, so that what is left open then holds only programs that
   the tables know. Two facts share no word here: were nearly every
   recipe high, everybody would leave elevated mode on, and the refusal would protect nobody. Code from
   elsewhere stays a sign: a path outside the workspace, a download that is run (`npx`, `go run` with a
   remote module, `npm install` with a name), or a call with an option that `grammar.rs` does not know.
8. **The operator has the last word**, by one identifier at a time under `[danger."<id>"]`, with a reason that
   callers see and the log keeps. A rule may raise anything. It lowers only the definition whose `sha256` it
   names, and never a native plugin.
9. **A list opens no library.** The description lies beside it as `<library>.json`, the same JSON that
   `weapon_plugin_manifest` returns; the C interface did not change. A library without the file, or with one
   that names nothing, is listed as one capability that answers the text to save. At a call the library is
   opened, and nothing runs when it tells something else than the file.

## What it costs

- A recipe that ran yesterday, such as your own `just deploy`, is refused until it is opened. The refusal
  names the line and the ways that are open to it: `WEAPON_ELEVATED=1` for one start and, for what was read
  whole and is no plugin, a rule in the configuration with the hash to put there. Elevated mode opens everything
  that is high, so the rule is the better one where there is a choice.
  After each change of the recipe the rule needs the new hash.
- A recipe that starts what only `cargo`, `make` or `npm` finds has no hash for that code. Its definition says so
  in `unread`, `expect` refuses it, and `drifted` is `null`.
- An existing plugin is not usable until its description is saved beside it once.
- With an absolute `--root`, identifiers of recipes and binaries that lie in the root itself change from
  the folder's name to `root`.
- Each call reads its files once more.
- Following every text of a folder with many repositories takes longer than a client waits for a server. So a
  server starts after three seconds at the latest: what is not judged by then is listed as high with "it is not
  judged yet", and the judged list takes its place when it is done. A call never goes by the list, because it
  judges the files itself. `weapon list` shows no danger and judges nothing.

## Limits

- **Whoever can write a program into the workspace is not stopped by this.** A line in a `.mjs`, in a test or in
  `build.rs` runs with a danger of medium. The answer names that code and does not judge it. The operator who
  wants it closed sets `unread_code = "high"`.
- **Between the check and the start.** `just`, `bash`, `node` and `cargo` open the file themselves after weapon
  has read it, and `bash` goes on reading while it runs. Whoever can write there in that moment runs
  something else. Only a saved Rhai script runs exactly the text that was checked. For a plugin the library
  and its program can be exchanged in the same way.
- **The table is never complete.** weapon can call a script medium that does harm. The answer names a program
  that it does not know, and not what that program does. `>>`, `touch` and `mkdir` inside the workspace are no
  sign, and neither is a task that a program such as `make` runs, unless its name is `deploy`, `publish`,
  `release`, `install`, `drop` or `reset`. The test `what_escapes_is_known` holds such texts, and
  `crates/weapon-core/tests/danger-cases.txt` holds a few hundred texts of three reviews with the mark and the
  reason that each must get.
- **What the reading takes for granted**: that git keeps no hook and no setting of its own that harms, that `mktemp` makes a new folder when it succeeds, that no path of a
  temporary folder has a space, that the grammar says of an option what the installed version of a program
  does with it, and that a link which other programs make while the text runs is not there.
- **A false alarm is common**, since a sign is also what weapon merely cannot tell.
- **A hash is no signature.** Who can change the tree and the kept manifest can make them agree.
- The two operations need `introspect` and `orchestrate`, as others that show something do, although they
  run nothing.
- A request over HTTP takes at most 2 MB, so a larger manifest is compared on the command line, which takes
  64 MiB.
- The work has bounds that are counted: the length of a text, the steps of one text and of one justfile, its
  recipes and its files. What lies behind a bound is a sign.

## Not chosen

- *Running a copy of the script that was checked.* A script finds its neighbours by its own path, and a
  recipe its folder, so a copy would break honest ones.
- *A parser of the shell from another project.* It would be a new dependency, and what follows a variable to
  its value would still be ours.
- *An exemption for `--dry-run`.* Which of several such options counts differs between programs, so it closed
  less than it promised. Such a command is high, and a rule can lower it.
- *Asking `just --dump`.* It evaluates nothing, but it would run a program for a list.
