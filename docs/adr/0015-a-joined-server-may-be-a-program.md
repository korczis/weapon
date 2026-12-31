---
schema: adr/v1
id: adr-0015
kind: adr
title: "A joined server may be a program that weapon starts"
status: accepted
date: 2026-12-30
tags:
  - security
  - federation
  - mcp
provenance:
  origin: authored
---

# ADR 0015: a joined server may be a program that weapon starts

## Context

[ADR 0003](0003-one-federation-path.md) left out MCP over standard input and output. Most MCP servers know
nothing else: a command starts them, and they have no address. To join one, weapon has to run a program.

## Decision

An entry of `[[federation]]` names either a `url` or a `command`, a list of the program and its arguments.
With both or neither the configuration is refused.

1. **One path.** The program is one more transport below the checks of
   [`remote.rs`](../../crates/weapon-core/src/remote.rs). Effects, `allow`, the contract, the engagement and
   the log are the code that a server with an address passes. A tool whose server is silent stays closed.
2. **Only the operator chooses it.** The program, its arguments, its folder and its variables come from the
   configuration file. No field of a request, over HTTP, MCP, a script or the socket of the page, reaches
   them. A test sends such fields on each and finds that nothing started.
   A name that `PATH` finds in the examined tree is refused, because that tree would choose what runs. For the
   same reason the program gets `PATH` without the folders of that tree. Folders are compared by their number in
   the file system too, because on macOS one folder has two paths. A module that is a link counts where it leads. The
   folder of the configuration is where a program starts by default, unless it lies in the examined tree: then the
   entry has to write `folder`.
3. **No shell, no inherited variables.** The arguments go to the program as they stand. It gets the variables
   the entry names, and the absolute folders of `PATH`. The two tokens of weapon and every `token_env` cannot be
   named. A secret of the program stands in a list of its own, `secret_env`, and is kept from everything else
   that weapon starts, as weapon's own are. `pass_env` refuses a name that looks like a secret.
4. **The gate** is not that of `exec`, see below.
5. **It ends with weapon.** The program is put into a process group that a small second process leads. That one
   waits for the end of a pipe only weapon holds, so it notices also when weapon is killed, and ends the group.
   While weapon runs, it ends the group itself, and when weapon ends in an orderly way or by `SIGTERM` or
   `SIGINT`, it waits until its programs have ended. A program whose second process is gone is ended too.
6. **One caller ends nothing of another.** A question that runs out of time ends alone, and a start goes on when
   its first caller has left. The program is dead only when it leaves a `ping` unanswered for the time of its entry
   and says nothing else in that time, or takes nothing of what it is told for as long. Before that time is over,
   a younger question has its own; one that comes later does not prolong it, because a weapon that is asked all the
   time would keep a dead program for ever.
7. **Bounds.** The time of an answer, the length of a line, the lines and bytes that answer nobody, the lines and
   bytes that wait to be read, and what is kept of the error output are all limited. So are the starts, in a
   window: the bound is the one of the [reactions](../../lean/Weapon/Guard.lean), whose proof holds for it.
8. **What is told.** An answer that needs no token says that the server is a program and nothing more. Nor does the
   list of capabilities say which script is one. Who asks and gets no program hears that it cannot be started; the
   path, the folder or the variable stands in the log. The log has the start before it happens and the end with its
   reason, and a start that was turned down as `refused`.

## Why not the gate of `exec`

`exec` lets a caller write a command, so it is off by default and asks for a token of its own. The two do not fit
here:

- The caller of a joined server writes no command. The operator wrote it, for this program alone, and nothing in
  the default configuration has one. That entry is the explicit switch.
- `modes.exec` opens a shell to every holder of the exec token. Whoever wants to join one reading server would
  have to open that as well, which is the larger risk.
- `modes.elevated` opens every capability with `high` danger for the same small wish.
- An exec token with each question would give everybody who may read one server the key to the shell.

So a start needs what every question to a joined server needs. `orchestrate` is on, and `introspect` for the
operations. Over HTTP and the socket the caller shows the local token first; without it nothing starts. On the
command line the operator is the caller. An MCP client over standard input is a program that the operator
connected, and shows no token: it can cause a start, and cannot choose of what. The start is logged before it
happens, or does not happen.

What this gives up: with `exec` off, weapon still starts a program, the one that is in the file. An
operator who wants none leaves the `command` out, or turns `orchestrate` off.

## What a joined command may do

It runs as the user, with the user's files and network. weapon confines what it asks the program, and not what
the program does: a tool that says it only reads may do anything. weapon has no sandbox for it. An operator
joins only a program that they would start by hand.

## Limits

- What the program starts can leave the group, with `setsid`. It then goes on after the program and after weapon,
  and weapon does not notice. The program itself, when it does so, is ended by weapon, and goes on only when
  weapon is killed or its terminal is closed. Then `remote.end` is missing too. weapon leaves `SIGHUP` to the
  system, because it cannot tell whether `nohup` asked to ignore it.
- What it starts as another user, for example with `sudo`, cannot be ended by weapon. When it is still in the
  group, `remote.end` says that the group is not gone, and weapon starts no second one beside it. weapon refuses a program
  that itself runs as another user.
- A file that hides in an argument, such as `--script=x.sh`, stays a capability that `invoke` runs.
- One question at a time in the program means that a slow one holds up the others. weapon does not start a second
  process for them.
- The local token is kept from its variables, but the file that holds the token belongs to the same user, so the
  program can read it. It can read the variables weapon was started with as well, tokens among them, since the
  system shows them to the same user. [ADR 0004](0004-local-token-and-elevated-mode.md) says the same of every program.
- Whoever can change the configuration file, the program, or a folder of `PATH` before it chooses what runs. A
  script that weapon runs as the same user can do that; the file is read once, at the start of weapon.
- A launcher such as `npx` takes programs from the folder it starts in. An operator who writes a `folder` in the
  examined tree lets that tree choose them.
- The values of `secret_env` are taken out of the last words of the program as they stand and as JSON has them, not
  in another form. What
  a tool answers is handed on as it came.
- All callers of one weapon share the process, and so whatever it remembers of an earlier question.
- Joined programs are started one after another, because on macOS a program started at the same moment may
  inherit an end of a pipe. A capability or a scanner that weapon starts in that moment still can. The joined
  program may then notice the end of weapon only when that one ends too.
- A flow cannot have such a server as a step, since only the process that started it can stop its jobs.
- It needs a Unix system. Elsewhere the entry is read and the start fails.

## Not chosen

- **A program beside weapon that turns standard input and output into HTTP.** It needs no change here, but a
  second program holds the tokens and listens on a port that every user of the machine reaches.
- **One process for each question.** Nothing is shared, but a server that takes a minute to start could not be
  used, and one that runs jobs would lose them.
- **Passing the environment without the known secrets.** weapon knows the names of its own secrets only.
