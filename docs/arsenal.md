# The arsenal: programs weapon runs on this machine

*[Česky](arsenal.cs.md)*

`weapon scan` asks a scanner that is a server ([`federation.md`](federation.md)). `weapon arsenal`
runs a program that is installed here, such as nmap, and tells what it does while it does it.

```sh
weapon arsenal tools                       # the table below
weapon arsenal run whois example.com       # a passive program
weapon arsenal local jq filter=.name input=people.json   # a local program
```

An active program, one that sends packets to its target, needs two things of you first: elevated mode, and
an engagement that says what the client agreed to. Copy the example from your clone of weapon and write
into it the addresses, ports, rate, longest time and end:

```sh
cp engagement.example.toml engagement.toml
```

Name it in a `weapon.toml` beside it, and turn the mode on there (`WEAPON_ELEVATED=1` does that for one
shell):

```toml
engagement = "engagement.toml"

[modes]
elevated = true
```

Then ask what is granted, and what nmap would do. The plan needs an installed nmap and sends nothing:

```sh
export WEAPON_CONFIG="$PWD/weapon.toml"
weapon engagement
weapon arsenal run nmap 192.0.2.0/28 --ports 80,443 --rate 100 --seconds 60 --plan
```

An active program is also a scanner, for everything weapon does with one: see
[nmap as a scanner](#nmap-as-a-scanner).

With `--plan` the run is judged and its command line is printed. Without it the program starts, and
every event is one JSON object on a line: `started`, `finding`, `line`, `unanswered` with
the number of ports that gave no answer when there are any, and at the end `exited` or `failed`. weapon does not install the programs. It looks them up on `PATH`, and one that is missing is
an error, also with `--plan`.

## The programs

<!-- derived:arsenal -->
| Tool | Mode | What it tells | Command |
| --- | --- | --- | --- |
| `whois` | passive | Who registered a domain or an address, from the registry | `whois TARGET` |
| `dig` | passive | The addresses of a name, from the configured name server | `dig +noall +comments +answer -q NAME` |
| `subfinder` | passive | Subdomains that public sources know | `subfinder -silent -duc -d NAME` |
| `gau` | passive | Addresses of pages that web archives know | `gau NAME` |
| `dnstwist` | passive | Registered domains that look like a name | `dnstwist --registered --format csv NAME` |
| `nmap` | active | Open TCP ports, by connecting to them | `nmap -sT -n -Pn --disable-arp-ping -p PORTS --max-rate RATE -oX - NETWORKS` |
| `jq` | local | What a filter makes of JSON, one value a line | `jq -c --unbuffered -L . [-r] [-R] [-s] [-n] [-S] [-e] -- FILTER < INPUT` |
<!-- /derived -->

The table is derived from `TOOLS` in
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs), `just docs` writes it, and a test refuses a stale one.

- **Passive** programs ask registries, web archives or a name server, and those learn what was
  asked. The target may be asked too, in two cases: a name server on this machine that resolves by itself
  asks the name servers of the target, and `whois` follows a registry's referral to the server that has
  the record, which the holder of the addresses can run. The second follows from how whois works; it was
  not tried.
- **Active** programs send packets to the target.
- **Local** programs have no target and send nothing. They work on what you give them, on the command line:
  see [jq, on what you give it](#jq-on-what-you-give-it). An agent reaches jq as well, once you
  [open it](#jq-over-mcp).

## What a run needs

| Check | Passive | Active | Local |
| --- | --- | --- | --- |
| `modes.orchestrate` is on | yes | yes | yes |
| `modes.elevated` is on, because the program is marked `high` | no | yes | no |
| Ports, rate and duration are given, and with the addresses lie inside the engagement | no | yes | no |
| The start can be written to the audit log | yes | yes | yes |

The engagement is the file that `weapon.toml` names, the same one `weapon scan` uses
([`engagement.example.toml`](../engagement.example.toml)). No option of `arsenal` names another.

- **Addresses.** An active program takes IPv4 addresses and no host name: an engagement names
  addresses, and whoever holds a name decides where it leads. Up to 256 addresses, networks and ranges
  can be given with commas between them, `192.0.2.4,192.0.2.6`. Each address is scanned once, and one
  outside the engagement refuses the whole list. Excluded addresses are cut out before the program sees them;
  a part of the list, as it was written, that is excluded as a whole refuses the list.
  An active program takes no URL: only its host would be asked, whatever else stands there.
- **Ports.** TCP only. `U:53,80` means other ports to nmap than to an engagement, so it is refused.
- **Rate.** weapon hands it to the program and counts nothing itself. nmap limits its probes with it. A
  probe is a TCP connection, and the kernel repeats the SYN of one that gets no answer; `--max-rate`
  does not see those packets. So there are more packets on the wire than the rate says, most of all
  towards silent ports.
- **One run at a time.** Every run may use the whole rate, so a second active program inside the same
  engagement is refused until the first is over and its program is dead. The turn belongs to the
  file of the engagement, also when two configurations name it, and it stays the same when the file is
  moved, linked or written anew in its place. Moved and written anew while a run goes on, or while the program
  of one that lost its guards does, it is a new engagement with a turn of its own. A copy of that file, another user of
  this machine and a scan by another scanner, such as masscan, are not held back by this turn, so together
  they can exceed the rate.
  The locks lie in `/tmp/weapon-UID`.
- **Duration.** A run ends at its limit by the clock of the machine or by the time it has run,
  whichever comes first, so a laptop that slept does not go on scanning. Both are read five times a
  second. A run may not outlast the engagement, and this is asked again at the start.
- **Log.** `arsenal.run` holds the command line with the full path of the program and the reference of
  the engagement, `arsenal.end` how the run ended (its exit code or a word such as `stopped`, not the text of the event) and with `of` which line it belongs to, `refused` what was turned down and why.

## What the program gets

A program reads more than its command line: `NMAP_ARGS` in the environment adds targets and options to
nmap, and a configuration file can do the same. So it starts with

- `PATH` without its relative entries, `LANG`, `LC_*` and `TMPDIR`, and no other variable of yours (`/bin/sh`,
  which holds the program back until it may start, adds `PWD`, `SHLVL` and `_`);
- an empty folder as its home, its configuration folder and its working directory, which is removed
  after the run.

A local program gets less: no variable at all, and no home.

**Your own configuration and API keys are not used**, by the passive programs either: subfinder and
gau ask only the sources that need no key. A proxy set in the environment is not used.

weapon takes the first program of that name in an absolute folder of `PATH`. It refuses one that runs
as another user (setuid or setgid), since it could not stop it. It does not check what the program is.
nmap finds the home of the account without `HOME` and may read its tables of names in `~/.nmap`; they
name ports in the output. A file that was open in the shell without close-on-exec stays open for the program
too, as for any other command.

## jq, on what you give it

```sh
weapon arsenal local jq filter=.name input=people.json
cat people.json | weapon arsenal local jq 'filter=.age > 17' exit-status=true
```

Each value is written as `NAME=VALUE`. Without `input`, weapon takes its own stdin:

<!-- derived:jq -->
| Value | Needed | What it is |
| --- | --- | --- |
| `raw-output` | no | Write a text without its quotes and escapes |
| `raw-input` | no | Take each line of the input as a text, not as JSON |
| `slurp` | no | Take all of the input as one list |
| `null-input` | no | Run the filter once, on `null`; `inputs` in it reads the input |
| `sort-keys` | no | Sort the keys of each object |
| `exit-status` | no | Say by the exit code whether the last value is false, null or missing |
| `filter` | yes | What to do with each JSON value, in the language of jq |
| `input` | no | The file to read; without it, what comes on stdin |
<!-- /derived -->

Each result of jq is an event `line` as soon as it is there, also while the input still comes.

- **The input.** weapon opens the file and passes its content on. jq learns no path, and a folder is refused. So is
  a terminal on stdin, where you would wait for jq and jq for you; `</dev/null` gives it nothing.
- **The filter** is one line of at most 4,096 bytes. One that begins with `-` is refused, so write `(-1)`. So is one
  that begins with `import`, `include` or `module`, because it can read any file of yours. `env` is empty in a
  filter.
- **The end.** The run is stopped after 60 seconds, or earlier with `--seconds`, and after 16 MiB of output.
  Its memory has no bound.
- **The exit code** is the one of jq, and `means` in the event `exited` says what it means: 0 it ended by itself, 2 it did
  not understand its command line, 3 the filter is not valid, 5 the input is not JSON or the filter failed on
  it. With `exit-status` a `1` says that the last value is false or null, and a `4` that there was none. A
  filter can choose its own with `halt_error`. When weapon stopped the run, the code is 1 and the event is `failed`.
- **The log** holds the filter, and the list of processes shows it to other users of this machine. Put no password into it.

jq 1.7 or newer is needed; an older one refuses the command line. Nobody asks a local program over HTTP or Rhai.
[ADR 0027](adr/0027-a-local-program-runs-from-the-command-line-only.md) says why, and what of jq is left out.

### jq over MCP

An agent that talks to `weapon mcp` may run jq too, with the tool `weapon_jq`, on JSON that it sends in the call. It is closed
until you write this into your `weapon.toml`:

```toml
[mcp]
jq = true
```

The agent sends `filter` and `input`, the JSON text itself, and may set the six switches above. The answer has the lines of
`stdout` and `stderr`, the exit `code` and what it `means`. When something is missing, `cut` says why. All of it but
`means` and `cut` is text that jq made of the data, so read it as untrusted.

- **No file.** There is no field for a path, and a file name as `input` is a text that is no JSON.
- **Small.** At most 256 KiB in and 256 KiB out, 10 seconds, and 1 GiB of memory.
- **One at a time** for your account on this machine, whatever number of agents there is. In each server two more wait, for at most 10
  seconds; any other is told to come later. Your own `weapon arsenal local` does not wait for them.
- **The log** says that jq ran, how many bytes came and went and how it ended. The filter, the input and the
  output are not in it.
- **A weapon that joined this one** refuses the tool, also when you approved it there.

What this does not solve: jq runs as you and without a sandbox. macOS has no bound on memory that weapon could set, so a
fast filter can pass 1 GiB for a moment before it is stopped. And other users of the machine see the filter in the
list of processes. [ADR 0030](adr/0030-jq-answers-over-mcp-on-data-that-the-caller-sends.md) has the reasons and the
measurements.

## Who stops it

`weapon arsenal run` and `weapon arsenal local` are two processes each. The one you start only passes the output on. It starts weapon
again as the guard, which judges the run, owns the process group of the program and kills that group

- when the time is over, also while nobody reads the output,
- when the program ends, since its children may go on,
- when the first process ends or gets HUP, INT, QUIT, USR1, USR2, PIPE or TERM. A socket between the two
  closes with it, so this covers SIGKILL too.

A first process that is suspended, with Ctrl-Z or SIGSTOP, changes nothing for the guard: the limit
holds. The first process stands in for the guard: when that is killed, or does not answer within three
seconds of a signal, the first process kills it and the program. The program starts only after the first
process knows its group, so this holds from the first moment. The empty home folder of a killed guard
stays in the temporary folder.

The end is told last and is in the log before that. A slow reader still gets it, and all output of the
program before it, up to what the program could write. Only after a signal weapon gives the reader one
second and then leaves; what was not read by then is lost, and the log has the end.

**What gets away:**

- A process that starts a session of its own (`setsid`) leaves the group. Nothing stops it. Whether
  one of the programs above does it was not examined.
- When both processes of weapon are killed with SIGKILL at the same moment, as by `killall -KILL weapon`,
  the program goes on.
- A guard that is stopped with SIGSTOP does not count the time. Ctrl-C still ends the run.
- A program that weapon failed to kill is named in the end of the run.
- When the guard is killed in the instant in which it ends a run, the log can hold two ends for it, which `weapon audit` tells, and
  the group can be killed twice. The second kill could meet a new group with the same number, but only
  one of the same user.

## When a scan is whole

An exit code of 0 is not enough for nmap: weapon also needs the element `finished` with `exit="success"` that
nmap writes last. Without it, when an element could not be read, or when nmap reports fewer addresses than it was
given, the exit code of `arsenal run` is 1 and a job has failed. What is missing would read as nothing found.
The event `exited` and the entry `arsenal.end` in the audit log say only how the program ended; the log then
gets another entry, `arsenal.cut`.

A port in the state `filtered` gave no answer of its own. That is not the same as closed: the machine may be gone, or
something on the way drops the packets. weapon counts those ports and tells which they are, as a finding
`no-answer` with the ports and ranges of ports of one host, `1-21,23-60/tcp`.
Since version 7.92 nmap says which they are when it tells many together. With an older one such a scan is not whole, and
weapon says so with the version it needs.

As root, nmap asks machines in a local network by ARP even with `-Pn` and leaves out the silent
ones. `--disable-arp-ping` turns that off, so every address is probed on every port.

Most tests start weapon with a shell script in the place of nmap. It speaks like the record of a real run,
`crates/weapon-arsenal/tests/nmap.xml`. `just neighbours` starts the real nmap against this machine
and refuses an output without an element or attribute that weapon reads in an ordinary scan; it names those that the record does not have.

## nmap as a scanner

The server `local:nmap` is a part of weapon. With the entry below, nmap is asked as masscan is: `weapon scan
nmap`, `jobs`, `events`, `records`, `compare` and `stop`, the same operations over HTTP, MCP and Rhai, and
`weapon react` on the command line ([`federation.md`](federation.md)).

```toml
[[federation]]
name = "nmap"
url = "local:nmap"
allow = ["nmap_scan_start", "nmap_jobs_cancel"]
```

Below it come the lines of [`federation/nmap.toml`](../federation/nmap.toml) as `[federation.scan]`.

A scan is a job of its own. weapon starts itself again as its keeper, in a session of its own, and the
keeper starts the guard. So a job goes on when the server or the terminal that asked for it ends, until
its time is over or somebody stops it. The gate judges it four times: for the plan, for the start, in the
keeper and in the guard. The keeper refuses when its configuration is not the one of the process that
asked, whether a file, a variable or an option makes the difference. The guard asks the same.

- **Where.** Each job is a folder in `<name of the audit log>.jobs/` beside that log, readable by you only: who asked for what,
  every event, and the end. They stay until you delete them. With `keep_jobs_days` in the
  configuration, the start of an nmap scan as a job, or of a flow, deletes the jobs of both that ended longer ago, and the
  log gets `jobs.forget` for each. A job of which something may still run stays, whatever its age.
  A key gives the same job only as long as that job is there.
- **States.** `running`, `succeeded`, `failed`, `cancelled` and `lost`. A job with missing events has failed,
  whatever nmap said: they would read as nothing found. A lost one has no keeper any more and left no end.
  When somebody killed the guard as well, with `kill -9`, nobody holds its program to the limit any more. The
  next run is refused while that program lives, and `weapon stop` with the lost job ends it.
- **Stop.** `weapon stop` waits three seconds for the end and tells the state after that. The log has
  `arsenal.stop`, and `arsenal.end` with the process group when the stop itself ended the program. A stop
  also ends the program that a failed job left. When a group is there and its record is gone, the stop kills
  nothing: it names the group, and you decide.
- **Size.** A job keeps 64 MiB of events. One that has more is stopped and has failed.
- **What differs from masscan.** No `offline`, since nmap cannot scan without sending. A job tells no closed
  ports and no banners, so `compare` groups hosts by their ports. `unanswered` in the answer of a job counts
  the ports without an answer: nobody knows whether they are open. When such a port is open in the other
  scan, `compare` lists it under `unanswered`, neither opened nor closed. There is no progress in percent.
- **Rate.** A second job of nmap is refused while one runs. A job of masscan beside it is not: together they
  can send twice the rate of the engagement.

weapon computes the plan itself: nmap is not asked what it would do. What is judged is the command line that
nmap gets.

## How it is built

- `weapon-arsenal` decides. `clear` gives a `Cleared`, which cannot be built elsewhere or copied; it
  holds the `Permit` of `weapon-core`, whose decision is proven on a model in
  [`Egress.lean`](../lean/Weapon/Egress.lean). The crate starts nothing.
- `weapon-flow` runs. `server.rs` answers as a scanner does, `keep.rs` keeps a job, `store.rs` is its folder.
  `guard` takes a `Cleared` and nothing else, and spends it; `follow` is the process
  in front of it. The guard is started with the same arguments and judges them itself, so starting it by
  hand is no way around the engagement.

## Asked over HTTP, MCP and Rhai

`lookup` asks one passive program about one target and waits for its answer: `weapon lookup whois example.com`,
`POST /lookup`, the MCP tool `weapon_lookup` and `operate("lookup", …)` in a script. An active program is
refused there; nmap is asked as a scanner, inside the engagement. A local one is refused as well.

- It needs `orchestrate` and, over HTTP, the local token. The run is judged and logged like one of
  `weapon arsenal run`, with the caller's name.
- The target is a host name or an address. A URL is refused, since it can hold a password.
- No other option of the program can be given.
- `dig` reports success also when the name server failed or refused. weapon reads the status that `dig` prints: a name
  that does not exist is an answer, and a server that failed leaves the reason in `cut`.
- After 60 seconds or 1 MiB the program is stopped, and `cut` in the answer says why it is not whole.
  It is also stopped when the caller goes or weapon is killed. When weapon stopped it, `arsenal.cut` in the
  log says why, unless weapon itself was killed.
- When weapon cannot start again, as with a configuration that somebody has just broken, the caller learns only
  that. The reason is on the error output of weapon, because it can hold a part of the configuration.
- `lookups` in `weapon.toml` says how many programs each process of weapon runs at once, 4 programs unless set. Those
  that read documents for a case count too. Zero closes both.
- Whoever the program asks, a registry, a name server or an archive, learns the target and your address. weapon
  cannot take that back, and no engagement is asked for it.
- The answer is what a third party wrote. Treat it as data, also when an agent reads it.

[ADR 0017](adr/0017-a-caller-may-ask-passive-programs.md) says why only these programs are open.

## Not built

- **naabu.** It was here and was taken out. It merges the configuration file in the home of the user
  into its options, also when `-config` names another file, so extra ports, hosts and a command to run
  came from there. And it sends in bursts: at a rate of 20 it opened 39 connections in a second.
- **httpx, nuclei, katana, nikto.** Their limits count requests and not packets, or they open
  connections to ports and hosts that nobody named. An engagement cannot bound them today.
- **Host names in an engagement**, which web tools need.
- **masscan** as a local program: `weapon scan` runs it through its server.
- **amass** 5 works through a separate engine process that weapon could not stop.
- Everything [ADR 0002](adr/0002-composable-streaming-box-engine.md) lists as planned.
