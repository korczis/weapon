---
schema: adr/v1
id: adr-0028
kind: adr
title: "git only reads, and trusts no repository"
status: accepted
date: 2027-01-02
tags:
  - arsenal
  - safety
provenance:
  origin: authored
---

# ADR 0028: git only reads, and trusts no repository

git is the second local program of the arsenal ([ADR 0027](0027-a-local-program-runs-from-the-command-line-only.md)).
The owner decided on 2027-01-01 that it runs from the command line only, like jq and ffmpeg, and that it only reads and
only locally: no network, no write to the repository, no hook.

A repository is input from somebody else, and git takes orders from it. Its configuration and its attributes can name
programs for signatures, comparisons, conversions, filters, merges, the pager and the file monitor. A missing object of a
partial clone is fetched on demand, over a transport that the configuration chooses.

## Decision

- **Six reads, each an entry of the catalog**: `git-log`, `git-show`, `git-diff`, `git-files`, `git-blame` and
  `git-refs`. Each has typed values and a fixed command line. Nobody names an option.
- **They read commits, trees and refs, and never the index or the work tree.** That is where git runs what no switch
  stops. A command is offered only if a test shows that a hostile repository starts nothing with it and stays
  as it is, to the time of every file.
- **The environment of git is part of its entry** and is the whole of it. This widens ADR 0027, where a local program
  has no variable: the switches that git has only as variables need one. None comes from the user.
- **git learns a path**, the folder of the repository. This too differs from jq, which gets bytes.

## What closes what

| What a repository can do | What closes it |
| --- | --- |
| `log.showSignature`, or `%G?` in `format.pretty`, starts `gpg.program` | `--no-show-signature`, and a `--format` or `--pretty` of ours; a repository cannot define a form anew that git defines |
| `diff.external`, `diff.NAME.command` | `--no-ext-diff` |
| `diff.NAME.textconv`, which can also write a cache | `--no-textconv` |
| `log.diffMerges = remerge` starts `merge.NAME.driver` | `--diff-merges=dense-combined` |
| `diff.submodule` starts a git in the submodule | `--submodule=short` |
| `filter.NAME.clean`, `filter.NAME.process` | no switch: no read of the work tree |
| `core.fsmonitor` | no read of the index, and `core.fsmonitor=false` |
| hooks, in a folder or in the configuration | nothing is written that has one |
| `core.pager`, `pager.NAME` | the output is no terminal |
| `alias.NAME` | git takes no alias with the name of a command of its own |
| a promisor remote, `protocol.NAME.allow`, `core.sshCommand`, credential helpers | `--no-lazy-fetch`, and `GIT_ALLOW_PROTOCOL=none`, which wins over the configuration |
| `core.alternateRefsCommand` | `--alternate-refs` is not offered |
| `diff.orderFile`, `mailmap.file`, which can name a file that never ends | `-O/dev/null`, `mailmap.file=/dev/null` |
| a replaced commit | `GIT_NO_REPLACE_OBJECTS=1` |
| the configuration of the machine and of the user | `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, and no home |

The settings reach git with `GIT_CONFIG_COUNT`, which wins over every file.

**Values.** A revision is one commit. `^a`, `a..b`, `a^@`, `a^{…}` and `:a` are refused, as is one that begins with `-`
or `/`. This is more than form: `git blame ^HEAD` has no commit left and reads the work tree through the filters. Revisions
stand behind `--end-of-options` and paths behind `--`. `git blame` does not know the first of the two, and `git ls-tree`
takes the second for a path; there the kind of the value holds, which never begins with `-`. Paths, authors and
messages are texts (`GIT_LITERAL_PATHSPECS`, `--fixed-strings`).

**Whose repository.** weapon hands the folder over with `-C`. git then refuses one that belongs to another user, and with
`--git-dir` it would not ask.

**Version.** git 2.45 or newer, the first with `--no-lazy-fetch`. That switch stands first, and git ends with 129 at
one it does not know before it looks for a repository. So weapon asks for no version. The manual of 2.56.1 and the source of
2.43, 2.44 and 2.45 were read, and the tests ran with 2.56.1 and with the 2.50.1 of Apple.

## Left out

- **`status`, and `diff` with the work tree.** git runs the `clean` filter of the attributes over a file whose time
  changed. An attribute file can be replaced (`--attr-source`), but not `info/attributes`, and a filter can have any name.
- **`ls-files`, and `diff --cached`.** To read a split index sets the time of its shared file, which is a write.
  `git-files` lists the files of a commit instead. `git diff-tree` reads the index as well, so `git-diff` is `git diff`.
- **`rev-parse`.** `git-log count=1` and `git-refs` tell the hash of a name.

## What stays open

- **Other folders.** Alternates, a linked work tree, a `.git` file and `include.path` lead outside, and git has no
  switch against them. A linked work tree is an ordinary thing, so they are followed. git only reads there, as the
  user, and the output goes to the user.
- **`blame.ignoreRevsFile`** cannot be taken back. If it names a file that is missing or something else, `git-blame`
  ends with 128. A file without an end keeps a read until its time is over.
- **The configuration forms some of the output**, such as the prefixes of a comparison. Nobody should take a line of it
  for a fact about anything but that repository.
- **Memory** is not bounded, as with jq.

## Rejected

- **One program `git` with a parameter that names the read.** Each read takes other values, and the schema could not say
  which.
- **A list of options that are refused.** The next version of git has more of them.
- **A copy of the repository with a clean configuration.** It costs the size of the repository, and making one runs git on
  the hostile one first.
