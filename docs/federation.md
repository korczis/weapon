# Joining another tool to weapon

*[Česky](federation.cs.md)*

weapon drives other programs. Each stays its own process or its own module, with its own licence
and its own rules. Joining one is configuration; weapon is not built again. ADR
[0003](adr/0003-one-federation-path.md) has the reasons.

The commands below need your configuration: `export WEAPON_CONFIG="$PWD/weapon.toml"`.

## A server with tools

A `[[federation]]` entry in `weapon.toml` names an MCP server: by its `url`, or by the `command` that
[starts it](#a-server-that-is-a-program). An entry with both or with neither is refused. Of addresses only
`http://` is supported; reach another host through a tunnel. `token_env` names the variable that holds the server's
token, never the token itself. A `url` with a user or a password in it is refused when the
configuration is read, because callers see the address. `timeout_seconds` (60) ends a call that does not answer.

```toml
[[federation]]
name = "waveglass"
url = "http://127.0.0.1:8073/mcp"
allow = ["tune"]
effects = { spectrum = "read", tune = "change" }
```

Every tool waits until you approve it as it is. Read what the server offers, and paste the lines that you agree
with at the end of its entry, above any other table of it:

```bash
weapon tools waveglass --approve
```

```toml
[[federation]]
name = "waveglass"
url = "http://127.0.0.1:8073/mcp"
# and the other lines of the entry, as they were

[federation.approved]
# waits, read: The band as power over frequency
# {"declared":{"readOnlyHint":true},"inputSchema":{…},"outputSchema":null}
"spectrum" = "1f0c…"
```

```bash
weapon call waveglass spectrum '{"points":128}'
```

Above each line stands the contract that it approves. A tool gets no line when its contract is longer than about 24 KiB
or its name holds signs that are not seen. The hash covers the tool as its server tells it, with its description and schemas, its effect, and who publishes it.
For a server that is a program, it does not cover the command. A tool that changes has the decision `changed` and is
closed again, and so is a new one, which `waits`. The entry has one table of approvals: add later lines to it without
the heading, and replace the line of a tool that changed.

Two wider settings exist. `contract`, which `weapon tools` tells too, approves all tools of the server as they are, and then a
server with any other list is not used. `new_tools = "run"` lets a tool that stands nowhere run by its effect: use it
only for a server whose next tool you would approve unread. Neither opens a tool whose line in `approved` has another
hash. A scan needs the approval of the tools that plan, start, cancel and list, and following a job or reading its
records needs that of the tools that do so. Cancelling a job
never waits for it, when the tool stands in `allow` and the call names the job and nothing else. No operation writes an approval, and
[ADR 0026](adr/0026-a-joined-tool-waits-until-it-is-approved.md) has the reasons.

**To look for a tool** among many, search and then read only what you need:

```bash
weapon find-tools spectrum
weapon read-tools waveglass/spectrum
```

`find_tools` shows what may be called, with one line for each; `--all` adds those that may not be called. `read_tools` gives
the whole contract of at most five. Their answers stay below about 24 KiB for any number of tools, and the contracts
share that room: one that does not fit comes without its texts and with its length, so ask for that tool alone. Over
HTTP, MCP and Rhai `tools` comes in pages of the same length; the command prints all of them. So an agent can use a
large server without reading its catalogue. The description that a server writes is data: weapon follows nothing in
it. Of the server's words only the hints about the effect count.

A server can also be a part of weapon itself. Its entry says `url = "local:<name>"` in place of the
address, with the name under which the program holds it (`Locals` in
[`transport.rs`](../crates/weapon-core/src/transport.rs)). A name that weapon does not hold is an error
at the first question. Today it holds `local:nmap` ([`arsenal.md`](arsenal.md#nmap-as-a-scanner)) and `local:flow` ([`flows.md`](flows.md)). Everything else stays in the entry and works the same:
`allow`, `effects`, `contract`, `sources` and the scan table. Every check below is made before the
question reaches the server, however it is reached. Only `token_env` has no meaning there, and its tools need no
approval, because they are a part of weapon.

What a tool does decides who may call it, once it is approved.

| Effect | Read from the server's annotations | Runs |
| --- | --- | --- |
| `emit` | `openWorldHint` is true, whatever `readOnlyHint` says | only as a scan, see below, or as a lookup you named in `passive` |
| `read` | otherwise `readOnlyHint` is true | whenever `introspect` and `orchestrate` are on |
| `change` | otherwise `openWorldHint` is false | with both modes on, when the tool stands in `allow` |
| `emit` | anything else, silence included | only as a scan, see below |

[`Tools.lean`](../lean/Weapon/Tools.lean) proves that no hint and no word of yours in `allow` or
`effects` opens a tool that says it reaches outside.

**A lookup** asks a public source, such as a register of companies. No engagement can cover it, because the
register is nobody's target. Name each such tool in `passive`:

```toml
[[federation]]
name = "prismatic"
url = "http://127.0.0.1:4014/api/mcp/jsonrpc"
passive = ["osint.czech-ares"]
```

- It runs only when its server also says that it reads (`readOnlyHint`) and does not say that it destroys, and
  while `effects` calls it nothing worse than `read`. The start of a scanner stays closed, also when you name it.
- Its effect stays `emit` in every list and form, because a third party learns the question and your address.
- What was asked stands in the audit log as it is. Think of it before you ask about a person.
- A handler of `weapon react` does not call it, also with `--live`: what a scan found would leave this machine
  with nobody looking.
- weapon trusts the two hints here. Read what the tool does before you name it, and set `contract`, so that a
  server that changed its tools is not used.

[ADR 0020](adr/0020-a-joined-lookup-is-named.md) has the reasons.

`effects` speaks for a server that is silent. Against a server that is not, it can only raise. A tool
with the name that some scanner has as its `start` is always `emit`, on every configured server,
whatever that server or `effects` says.

A server may answer a call against MCP, with neither `content` nor `structuredContent`. weapon then hands on
its result as it came.

The tools that weapon reads a scanner with, named in `[federation.scan.events]`, its `jobs` and
`[federation.scan.records]`, must have the effect `read`. `allow` does not help one that has not.

## A server that is a program

Many MCP servers have no address. A command starts them, and they speak over their standard input and
output. Such an entry has a `command` in place of the `url`:

```toml
[[federation]]
name = "notes"
command = ["notes-server", "--read-only"]
folder = "notes"
pass_env = ["PATH", "HOME"]
secret_env = ["NOTES_TOKEN"]
```

- `command`: the program, then its arguments, each as it stands. No shell reads them, so `~`, `$HOME` and
  `*` mean nothing there. A program named with a `/` is looked for from the folder of the configuration
  file, any other in the absolute folders of `PATH`. A name that `PATH` finds in the folder weapon examines
  is refused, also by way of a link: write the whole path if you mean it. A program that runs as another user
  (setuid) is refused.
- `folder`: where it starts. A relative path counts from the folder of the configuration file, which is also
  the folder when you name none. When that one lies in the tree weapon examines, name it: otherwise nothing
  starts, because a launcher such as `npx` takes programs from the folder it starts in.
- `pass_env`: the names of the variables it gets, such as `PATH` and `HOME`. It gets no others. Of `PATH` it
  gets the absolute folders, without those that lie in the folder weapon examines. A name that is not set is an
  error.
- `secret_env`: the names of the variables that hold a secret of this program. weapon keeps them from
  everything else it starts: recipes, scripts, shell commands and other servers.

Two entries cannot share a secret. `pass_env` refuses a name with TOKEN, SECRET, PASSWORD, KEY or CREDENTIAL in
it. Neither list may hold `WEAPON_LOCAL_TOKEN`, `WEAPON_EXEC_TOKEN` or a `token_env` of the configuration.
Do not write a secret among the arguments: every user of the machine can read those of a running program. What
weapon tells without a token, such as `/summary`, says that the server is a program, and not which one, where,
or with what variables. The log holds the program, the number of its arguments, its folder and the names of the
variables. When the program ends, its last words go to weapon's error output, and the values of `secret_env` are
taken out of them, as they stand and as a JSON text has them; another form, such as Base64, is not recognised.
When weapon itself had no more need of it and its whole group is gone, that is no warning, and only
`RUST_LOG=weapon_core=debug` shows it.

**What is as for a server with an address.** Effects, `allow`, `contract` and the engagement are judged by the
same code, before the question reaches the program. A server that is silent about a tool has it closed. The entry
can be a scanner too.

**What is not.** Everybody shares one process and what it remembers, so a question can wait behind that of
another. The entry is no step of a [flow](flows.md): nobody but the flow itself could stop its jobs. The program,
and each argument that is a file, stays in the list of capabilities like any other, and `invoke` refuses it, so
nobody runs it past these checks. A file named inside an argument, as in `--script=x.sh`, is not seen.

**Who starts it.** You choose the program, in your configuration file and nowhere else: no request, script or
page can add, change or pick one. The entry is the switch, and it opens this one program. A question to it
needs `orchestrate`, and `introspect` for the operations; over HTTP it also needs the local token. `exec` is
not needed, because the caller chooses no command. Whoever may ask the server may therefore cause its start,
an agent joined over MCP too. Listing the capabilities, `weapon summary` and reading the configuration start
nothing; the first question does.

**In the log.** `remote.start` stands there before the program runs. If that line cannot be written, nothing
starts. `remote.end` has the reason of the end, also when the program could not be run at all. A start that
weapon turns down leaves `refused`. Whoever asked then hears only that the program cannot be started: a path, the
folder and the name of a variable go to the log and to weapon's error output.

**Time.** A start and an answer each have `timeout_seconds`. A caller that leaves earlier, such as a page that
follows a job, ends only its own wait: the start goes on, and the next caller finds it. A question that runs out
of time is taken back when the program has not read it yet. Otherwise the program is told that nobody waits any
more. Either way it is asked with a `ping` whether it lives, and while it says anything at all, it stays for the
others and their jobs. A program that closes its input while a question lies there unread is found by that
`ping` too, so this one question waits for its whole time.

**What ends it.** weapon ends the process group of a program that

- says nothing for `timeout_seconds` after such a `ping`. A question asked before that time was over still has
  its own; a later one does not prolong it;
- takes nothing of what it is told for `timeout_seconds`;
- does not answer the greeting in that time;
- sends a line longer than 16 MiB, or, within a minute, more than 10,000 lines or 16 MiB that answer nobody;
- has lost the small process that watches over it.

The program also ends when weapon does: after one command, when the input of `weapon mcp` closes (at once, or
after five seconds while a call is still open), and when a signal
(`SIGTERM`, `SIGINT`) ends weapon, which waits for it, a few seconds at most. When weapon is killed
(`SIGKILL`) or its terminal is closed (`SIGHUP`), that second process ends the group. A program that has left the
group is then missed, and the log lacks its `remote.end`. A program
that hangs, and one that is no longer needed, is first asked to end and has two seconds; the others are killed
at once. At most 8 MiB of questions wait for a program.

The next question starts it again, five times in 10 minutes at most. Then an error says to look at what it said
last, which stands on weapon's own error output. A question that was under way is not repeated, because it may
have been carried out. Text that is no JSON, answers nobody asked for and notices are dropped. `remote.end` in the
log says why it ended and, as `group_gone`, whether its whole group did; what left the group before is not seen.
When something of the group is left, weapon starts no second one beside it, and the line has the number of the
`group` for you to end.
A command such as `weapon call` starts its own program and ends it with itself, together with any job that runs
in it.

**What the server asks of weapon** (`sampling/createMessage`, `roots/list`, `elicitation/create` and anything
else) is refused with the error -32601. The log names each of the three once for each start, and all others
together once. Only `ping` is answered.

**What this does not do.** The program runs as you, with your files, weapon's token file among them, and your
network. It can also read the variables weapon itself was started with, its tokens among them, because the
system shows those to every program of the same user. weapon confines what it asks the program, not what the
program does. Join only one that you would
start by hand. What it starts as another user, for example with `sudo`, is out of reach and goes on. So is
what leaves the process group on purpose, with `setsid`. ADR
[0015](adr/0015-a-joined-server-may-be-a-program.md) has the reasons. It needs a Unix system.

[`federation/prismatic.toml`](../federation/prismatic.toml) has such an entry for prismatic. Its MCP
server was asked by hand on 2026-12-31. [What it answered](../crates/weapon/tests/recorded/prismatic.json) is
recorded, and a test asks for it through the command line, HTTP, MCP and a script. The Czech register behind it
gave the errors 502 and 504 for most of that day. At 19:48:29 UTC it answered: one record for the number 00006947, the Ministry of Finance.
At 21:07:16 the same record came through `weapon call prismatic osint.czech-ares`.
This is one number of one register on one day, and says nothing about the other sources of prismatic.

A lookup of prismatic answers at once or with `"status": "running"` and a `run_id`. Ask `osint.run.get` with that
id until the status is another one. `failed` with a `reason` means that the source was not read. It does not mean
that the source holds nothing.

## A scanner

A server that scans also gets `[federation.scan]`. The lines for masscan are in
[`federation/masscan.toml`](../federation/masscan.toml) and in `weapon.example.toml`, those
for nmap in [`federation/nmap.toml`](../federation/nmap.toml), for a flow in
[`federation/flow.toml`](../federation/flow.toml).

- `plan`, `start`, `cancel`: the names of the tools. weapon scans only when `start` stands in `allow`, and
  `weapon stop` works only when `cancel` does. A job that is not what was planned is cancelled without
  asking.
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
- `[federation.scan.events]`: which tool tells a job's events, and where they stand in its answer. Its
  `kinds`, `state`, `reason`, `partial` and `progress` say what a page shows of an event; each may be
  left out, and the page then leaves that part out. A page that tells events has to move the cursor;
  one that does not is an error, because the same events would be told again.
- `[federation.scan.events.jobs]`: which tool lists the jobs, which states mean that one is
  open, and where a job tells its `label`. `weapon jobs` and `weapon stop` need it, and
  `weapon react` to follow every job; without it, `--job` names one. `weapon scan` needs it to find a
  job whose answer was lost. `next` leads to the text that asks for the next page, or to null after
  the last one. A list that says neither, or that names the same page twice, is an error.
- `[federation.scan.records]`: which tools tell a job and its records, and where a record holds its
  address, port and banner. It also names the statuses that mean open and closed and, for a scanner that
  tells them, those of ports without an answer (`unanswered`, with `ports` for the place of their
  list), the services that
  send a text that stays the same (`steady`), and the protocols that say only that a host is up and
  so link no hosts (`presence`). A table that lacks one of these is refused, and the error names it,
  except `unanswered` and `ports`: a scanner without them tells nothing of such ports, which never means
  that all of them answered.
  `weapon compare`, `weapon records` and every follow need it.
- `[federation.scan.answer]`: where in the plan the ranges, ports, rate, `transmits`, fingerprint
  and refusal stand, as JSON pointers. `steps` is for a scanner that hands the work to others, as a flow
  does: the place of a list with the `scanner`, `ports` and `rate` of each, and with its `share` when `rate` is only the most
  that it gets.

A scan needs an engagement: copy [`engagement.example.toml`](../engagement.example.toml), write
what the client agreed to, name the file in `weapon.toml`, and put the starting and the cancelling tool
in `allow`: `allow = ["masscan_scan_start", "masscan_jobs_cancel"]`. `weapon engagement` tells what is
granted and until when, or why there is nothing. Every operation needs `orchestrate`. All but
`library`, `lookup` and `correlate` answer with something of a neighbour or of the engagement, so they need `introspect` as well, on
every surface: a plan names the addresses that the engagement leaves out, and a refused `call` names the
servers. Asked for a library that is not there, `library` names those of the configuration only with
`introspect` on. A follow and `weapon react` need both too.

`tools` leaves its line in the audit log before the server is asked, and a call before the tool is called.

```bash
weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}' --plan
```

With `--plan` the scanner only says what it would do. To its ranges, ports and rate weapon adds
`seconds`, the longest the scan may take, and `exclude`, the addresses that the engagement and the
request leave out. Without it the scan runs, in this order:

1. The action is judged against the engagement: addresses, ports, rate, duration, end.
2. The scanner plans. The planned addresses, ports and rate are compared with the permit, and with
   `offline` the plan has to say that it transmits nothing.
3. weapon looks whether the caller still waits. When an MCP client cancelled the request, an HTTP client
   hung up or the script was stopped, nothing starts, and the log says so. Then the intent is written to
   the audit log. If that fails, nothing starts.
4. The scan starts, once. When the answer is lost, is an error or names no job, the start is not sent
   again. weapon looks for the job by its label: once when the tool itself answered with an error,
   otherwise up to three times. After 10 seconds it asks nothing more; a question under way may take
   `timeout_seconds`.
   When it finds none, the error names the run's key, which masscan shows as the job's label. After a
   lost answer the scan may still start.
5. The job, answered or found, is compared with the plan. A job of the list is read with `id` of
   `[federation.scan.events.jobs]` and with `job_plan` of the scanner. When a job differs, weapon asks
   the scanner to cancel it and reports what the scanner answered. It does not wait for the job to
   end. More than one job with the key is an error that names them all: weapon asks the
   scanner to cancel every one but the first, and says which goes on.
6. The log names the job (`remote.emit.started`). A caller that went away after the start finds it there;
   the scan goes on.

The engagement's `rate` holds for one run. Two runs at the same time may send twice as much, and weapon
does not add them up. Whether a joined scanner runs jobs side by side is its own setting.
Of nmap one run goes on at a time in an engagement, and so does one flow.

`"offline": true` in the action does everything except transmit. A scanner that cannot do that, such as
nmap or a flow, refuses it.

## The first scan, step by step

Two programs take part and each has its own limit. masscan's server has the range its operator allows,
and weapon has the engagement. A scan runs only where both agree.

1. Install masscan with its server, `masscand`: its
   [README](https://github.com/korczis/masscan#readme) says how. Start it in a terminal of its own, with
   the network you may scan:

   ```bash
   masscand --api --mcp --allow 192.0.2.0/24 --max-rate 100
   ```

2. In your clone of weapon, whose folder `external/masscan` the example names, copy the two example files,
   and write into them what was agreed:

   ```bash
   cp weapon.example.toml weapon.toml
   cp engagement.example.toml engagement.toml
   export WEAPON_CONFIG="$PWD/weapon.toml"
   ```

   In `engagement.toml`: the addresses, ports, rate, longest time and end. In `weapon.toml`:
   `engagement = "engagement.toml"`, and at masscan
   `allow = ["masscan_scan_start", "masscan_jobs_cancel"]`. Without `allow` weapon only plans;
   without an engagement it refuses the plan too.

3. Every tool of masscan waits until you approve it. Print the lines, read them, and paste those you agree with
   into `weapon.toml`, with their heading, above `[federation.scan]` of masscan:

   ```bash
   weapon tools masscan --approve
   ```

   The steps below need `masscan_scan_plan`, `masscan_scan_start`, `masscan_jobs_cancel`, `masscan_jobs_list`,
   `masscan_jobs_events`, `masscan_jobs_get` and `masscan_jobs_results`.

4. Ask first, then scan. The answer of the third command holds the job's `id`:

   ```bash
   weapon engagement
   weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}' --plan
   weapon scan masscan '{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}'
   ```

5. Follow the job to its end, and read what it found:

   ```bash
   weapon events masscan <job> --follow
   weapon records masscan <job>
   ```

6. Later, when the first job is over, scan again and compare the two:

   ```bash
   weapon compare masscan <earlier job> <later job>
   ```

Sending needs masscan's own rights on your system; its README says which. `"offline": true` in the action
tries all of it without sending a packet.

## Following a scan

```bash
weapon jobs masscan                      # which jobs there are, in the scanner's order
weapon events masscan <job> --follow     # every event until the job is over, one JSON line each
weapon records masscan <job>             # what it found, page by page, also of an old job
weapon stop masscan <job>                # ask the scanner to cancel it
```

`stop` needs the cancelling tool in `allow`, because the job may be another client's. Its answer says
that the scanner accepted the cancellation: `state` is what the scanner tells then, and the job is over
only when it says so itself.

Over the WebSocket `/live` a program sends the server's local token and gets the events as they come:

```json
{ "type": "follow", "id": 1, "local": "<token>", "remote": "masscan", "job": "<job>", "after": 0 }
```

| Answer | Says |
| --- | --- |
| `event` {name, data} | one event; `masscan.missed` counts those the scanner no longer has |
| `at` {cursor, held} | everything before this cursor was told, and `held` of it were records; it comes after every page, also an empty one |
| `followed` {job, cursor, held, state, records, partial, missed, lost, unsure, stopped} | the end; `state` is asked from the job itself, `lost` is true when events are gone that `missed` does not count, and `unsure` when that cannot be known |
| `error` {message, cursor, held} | the scanner was lost or answered something incomplete |
| `refused` {message} | the follow never began |

Exactly one of the last three ends an `id`. After a lost connection, drop the events that came after the
last `at`, and follow again with `after` set to its cursor and `held` to its number of records: no event is
missing and none comes twice, as long as the scanner's log keeps its numbers. masscan numbers the events
of a job anew when it is started again. The end then says `lost`: you were told fewer records than the job
counts, or the log ends before the cursor. A log that has grown past the cursor again is noticed only by
that count. Without `held` weapon has to take every event before the cursor for a record, so a loss can stay
unseen, and the end says `unsure`. No scanner that we know tells whether it was started again in between.
One that also counted the records of the job anew would hide a loss from this rule.

`weapon events --follow` says the same on stderr and names the command that reads the records. When it breaks
off, it names the `--after` and the `--held` to go on with.
A living follow is never silent for long: `hello`, the first frame of the socket, names for each scanner in
`scanners` the milliseconds as `silence_ms`, from its `timeout_seconds`. After that the link is dead. The
number holds for a scanner that cuts its list of tools into many pages: the pages together have the time
of one question, everywhere in weapon.
`{ "type": "unfollow", "id": 1 }` ends a follow after the page it is at.
One socket follows 4 jobs at most, and the server 16. A scanner that does not answer a follow within 10
seconds has failed, also when `timeout_seconds` is longer. The server keeps 64 sockets at most, and closes
one that never showed the token when nothing was said on it for 10 minutes. What waits for a reader is
bounded in frames and in bytes, so one that does not read holds its follows back, and a socket that does
not take a frame within 30 seconds is closed. masscan keeps the last 10,000 events of a job in
memory only; after its restart `records` still has what was found. ADR
[0007](adr/0007-a-scan-is-followed-over-one-socket.md) has the reasons.

[`follow-scan.rhai`](../examples/pipelines/follow-scan.rhai) does the same as a script, in the editor or
with `weapon rhai`. [`plan-scan.rhai`](../examples/pipelines/plan-scan.rhai) asks what a scan of the whole engagement
would do, and [`compare-scans.rhai`](../examples/pipelines/compare-scans.rhai) compares the last two that ended.

## In the browser

`weapon serve` prints an address after `console:`. The page behind it does what this document describes,
through the same operations and the same socket:

- The configured scanners are offered by name. Where `allow` lacks the starting or the cancelling tool,
  the page says which line is missing.
- The engagement stands above the form. **Plan** asks the scanner what it would do; **Start** exists only
  while the form still holds what was planned.
- A running job is followed, and after a lost connection from the last `at`. A finished one is read with
  `records`, and so is a job whose events the scanner no longer has. The end says whether the scan sent
  nothing, found nothing, covered only a part or was stopped.
- **Stop** asks first, because the job may be another client's. The job stays as running until it says
  itself that it is over.
- The scanner, the job, the two compared jobs and the view are in the address, the token is not.

The page knows no scanner. Where the address, the port, the state or the progress stand in an event is
told by `[federation.scan.records]` and `[federation.scan.events]`; a part the table does not name is
left out.

## Comparing two scans

```bash
weapon compare masscan <earlier job> <later job>
```

| Field | Says |
| --- | --- |
| `opened`, `closed` | the ports open in one scan and not in the other, at most 10,000 of each, with one port of every host before a second one of any; a host that answered ARP or ICMP stands here as `arp` or `icmp` port 0 |
| `unanswered` | the ports open in one scan that gave no answer in the other, so nobody knows whether they changed; `open_in` is `before` or `after`, the scan that saw the port open. The bound is that of `opened` |
| `caveats` | why the difference may say less than it seems to: each a `code`, its `values` and, in `says`, the same in English |
| `groups` | hosts of the later scan that answered alike, and what they share |
| `not_grouped` | why there are no groups, else null |

A caveat names a scan that did not end, that sent nothing or that tells no open port, scans that
asked other addresses or ports or may have run with other options (a resumed scan covers only the rest), jobs given in the wrong order,
records of a status the configuration does not know, and a list that was cut.

Only a scanner whose table names `unanswered` tells which ports gave no answer: nmap does, masscan does
not. `silent` points to the count of them in a job; null there means that this job cannot tell them. With masscan a lost packet therefore still looks like a closed port, and a caveat says so.

weapon reads the records page by page and answers an error, not a shorter difference, when a page is
missing, when the count does not match the server's `total` or the job's own number, or when a job has more than 200,000
records or 1,000 pages. A job with more than 20,000,000 ranges of ports without an answer is an error too. Reading both scans may take ten minutes; a page already asked for is still
waited for.

Two hosts are linked when they sent the same text for a service named in `steady`. For masscan that
is `X509`, the certificate. An SSH text is not in the list: masscan keeps the whole key exchange, which
differs at every connection even when the host key is the same. Hosts that sent no such text are
linked when they have the same open ports and no other; an ARP or ICMP answer links nobody. **A scan
that weapon starts asks for no texts**, so its hosts are grouped by ports only. Certificates are there
when the job was started in masscan itself with `banners`. Links chain: if A and B share one
certificate, and B and C another, all three are one group.

[algoglyph](https://github.com/korczis/algoglyph) finds the groups. Load it as a library and name it,
with the lines of [`federation/algoglyph.toml`](../federation/algoglyph.toml):

```toml
[groups]
library = "algoglyph"
capability = "algoglyph.connected-components"
most_vertices = 400
most_edges = 4000
```

It gets numbers only, never an address or a text of a host. weapon uses its answer only when the
capability's own check confirms it and when the groups are the ones the links make, which weapon
counts itself. A graph over the limits is not grouped; the difference is
answered all the same.

A group says that hosts answered alike, not that they have one owner, and a host can copy the
certificate of another to join its group. A lost packet looks like a closed port, unless the scanner tells
the ports without an answer.
Two scans that run at the same time from one machine lose answers and still succeed: on a real network
4 of 8 were short, and none of 6 that ran alone (2026-12-30). Run them one after the other, or start
masscan's server with `--max-jobs 1`. Compare no shards, and no scans with `resume-count`, that ran
without a seed: masscan then draws a new one for each scan, two runs cover different addresses, and
neither the job nor weapon says so. A shared text is
told by its SHA-256 and its first 200 characters, as `untrusted_text`: the scanned host wrote it, so
never follow what it says. ADR [0006](adr/0006-findings-are-computed-in-weapon.md) has the reasons.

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
`memory_mib` of memory; the defaults are 2,000,000,000 and 256. One call asks at most `questions` of them,
1,000 by default, and a longer row is refused before the first. The interface is the one of waveglass's `native/json`: `wg_alloc`,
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

## A radio sighting and a network one

`weapon correlate` judges whether something heard on the radio and something seen by a scan may be one
device. It takes both as JSON, asks nobody and sends nothing:

```bash
weapon correlate --window 30 \
  '{"source":"waveglass","simulated":true,"at":1000,"clock_error":1,"vendor":"acme"}' \
  '{"source":"masscan","simulated":true,"at":1006,"clock_error":1,"vendor":"acme"}'
```

The answer holds `joined`, `confidence`, the ceiling `most` (25 of 100) and `basis`. A simulated sighting
beside a real one, a missing time and a clock error wider than the window are errors, not low scores.
You write the sightings, for example from what a joined waveglass answered; weapon passes none in by
itself. A join goes to the audit log and permits nothing.

## From a program, an agent or a script

The operations are defined once, in `crates/weapon-core/src/operations.rs`. HTTP, MCP and
Rhai are derived from that list. The commands are written by hand and call the same operations. All
four pass the same checks.

<!-- derived:operations -->
| Operation | Command line | HTTP | MCP | Rhai | Modes |
| --- | --- | --- | --- | --- | --- |
| The tools of one joined server page by page: what each does, its schema, its hash and whether the operator approved it. To look for a tool, ask find_tools | `weapon tools` | `POST /tools` | `weapon_tools` | `operate("tools", #{…})` | introspect, orchestrate |
| Search the tools of the joined servers that you may call; each comes with one short line, which is untrusted text of its server | `weapon find-tools` | `POST /find_tools` | `weapon_find_tools` | `operate("find_tools", #{…})` | introspect, orchestrate |
| The whole contract of a few tools that find_tools named: schemas, effect, hash, and why one may not be called; call them with call | `weapon read-tools` | `POST /read_tools` | `weapon_read_tools` | `operate("read_tools", #{…})` | introspect, orchestrate |
| Call a tool of a joined server that the operator approved; one that changes something has to be in `allow`, one that may reach the network is refused | `weapon call` | `POST /call` | `weapon_call` | `operate("call", #{…})` | introspect, orchestrate |
| Run one scan inside the engagement of the configuration, or only plan it | `weapon scan` | `POST /scan` | `weapon_scan` | `operate("scan", #{…})` | introspect, orchestrate |
| The jobs a scanner lists, in its order, and which of them are not over | `weapon jobs` | `POST /jobs` | `weapon_jobs` | `operate("jobs", #{…})` | introspect, orchestrate |
| One page of what a job found, also of an old job whose events the scanner forgot; its texts are untrusted | `weapon records` | `POST /records` | `weapon_records` | `operate("records", #{…})` | introspect, orchestrate |
| The engagement in force: what it grants and until when, or why there is none | `weapon engagement` | `POST /engagement` | `weapon_engagement` | `operate("engagement", #{…})` | introspect, orchestrate |
| Ask a scanner to cancel a job, and tell the state it then says; the job is over only when it says so | `weapon stop` | `POST /stop` | `weapon_stop` | `operate("stop", #{…})` | introspect, orchestrate |
| One page of what a scan found, after a cursor | `weapon events` | `POST /events` | `weapon_events` | `operate("events", #{…})` | introspect, orchestrate |
| What opened, closed or gave no answer between two scans, and which hosts of the later answered alike (their texts are untrusted) | `weapon compare` | `POST /compare` | `weapon_compare` | `operate("compare", #{…})` | introspect, orchestrate |
| Ask a library that runs inside weapon; the questions share its memory | `weapon library` | `POST /library` | `weapon_library` | `operate("library", #{…})` | orchestrate |
| Ask a passive program on this machine, such as whois or dig, about a name; registries, archives or name servers learn the name, and the answer is untrusted text | `weapon lookup` | `POST /lookup` | `weapon_lookup` | `operate("lookup", #{…})` | orchestrate |
| Whether a radio sighting and a network one may be of one device: the score never passes 25 of 100, and nothing is sent | `weapon correlate` | `POST /correlate` | `weapon_correlate` | `operate("correlate", #{…})` | orchestrate |
| Rehearse handlers on what a job has told so far: which would run and what they would call. What only reads is asked, nothing is changed | `weapon react` | `POST /react` | `weapon_react` | `operate("react", #{…})` | introspect, orchestrate |
| Check the audit log: whether its chain is whole, what began and has no end, and whether it still holds a line that you noted. Without a hash that was noted elsewhere, a cut end, a deleted file, a rewritten file and a changed last line do not show. | `weapon audit` | `POST /audit` | `weapon_audit` | `operate("audit", #{…})` | introspect, orchestrate |
| Who does the work: the programs, libraries and joined servers, whether each is installed, configured, pinned and allowed, and when it last answered or failed; nobody is asked | `weapon providers` | `POST /providers` | `weapon_providers` | `operate("providers", #{…})` | introspect, orchestrate |
| Every capability with its danger, the code that weapon does not read and the hash of what defines it, and one hash over all; it reads and runs nothing | `weapon manifest` | `POST /manifest` | `weapon_manifest` | `operate("manifest", #{…})` | introspect, orchestrate |
| What was added, removed, changed or not read whole since a manifest, against the tree as it is now or a second manifest | `weapon drift` | `POST /drift` | `weapon_drift` | `operate("drift", #{…})` | introspect, orchestrate |
| The cases on this machine and the services they can follow, each with what the client gets, its steps and its limits | `weapon case list` | `POST /cases` | `weapon_cases` | `operate("cases", #{…})` | introspect, orchestrate |
| Open a case for a question of a client. It gets a folder of its own on this machine, and nothing of it is found from another case | `weapon case open` | `POST /open_case` | `weapon_open_case` | `operate("open_case", #{…})` | introspect, orchestrate |
| What a case holds and what it still lacks: its artifacts, statements, runs or timeline. Its texts are untrusted | `weapon case show` | `POST /case` | `weapon_case` | `operate("case", #{…})` | introspect, orchestrate |
| Hand a document, mail or export over to a case. The exact bytes are kept with their SHA-256; the same ones are taken once | `weapon case add` | `POST /add_evidence` | `weapon_add_evidence` | `operate("add_evidence", #{…})` | introspect, orchestrate |
| Read an artifact of a case line by line, each line with the place to cite. The text is untrusted, and known forms of secrets are left out | `weapon case text` | `POST /evidence` | `weapon_evidence` | `operate("evidence", #{…})` | introspect, orchestrate |
| Read a mail, a table, the audit export of a service, a document, a picture, an image of a disk or a packet recording into new artifacts of the case; the original stays as it was, and no service is asked | `weapon case read` | `POST /read_evidence` | `weapon_read_evidence` | `operate("read_evidence", #{…})` | introspect, orchestrate |
| Take an image of a disk, an export, a snapshot or a packet recording over into a case from the folder that `intake` names, and keep what somebody says of how it came to be | `weapon case take` | `POST /take_over` | `weapon_take_over` | `operate("take_over", #{…})` | introspect, orchestrate |
| Copy a file of a case, or the content of an image that was verified as whole, into a folder outside the case, compare its hash and enter that it was made | `weapon case copy` | `POST /working_copy` | `weapon_working_copy` | `operate("working_copy", #{…})` | introspect, orchestrate |
| Keep in a case that a source was asked and how it answered, also when it did not. weapon asks nobody here | `weapon case source` | `POST /source` | `weapon_source` | `operate("source", #{…})` | introspect, orchestrate |
| Add a statement to a case: a claim, an event, an entity, a relation, a finding, an open question, a decision or an action. A place it cites has to exist | `weapon case state` | `POST /state` | `weapon_state` | `operate("state", #{…})` | introspect, orchestrate |
| Judge a statement or move an action on. What was judged stays; carried out and verified need a place that shows it | `weapon case review` | `POST /review` | `weapon_review` | `operate("review", #{…})` | introspect, orchestrate |
| Write the report of a case with the source of every statement, what contradicts it, what nobody reviewed and what is missing | `weapon case report` | `POST /report` | `weapon_report` | `operate("report", #{…})` | introspect, orchestrate |
| Run a call or a lookup for a case and keep its whole answer there, with the run, the contract and what is not known of it. The answer is untrusted | `weapon case gather` | `POST /gather` | `weapon_gather` | `operate("gather", #{…})` | introspect, orchestrate |
| Enter what happened to the material of a case: verified again, copied, handed over, received, kept longer, or a copy destroyed | `weapon case handle` | `POST /handle` | `weapon_handle` | `operate("handle", #{…})` | introspect, orchestrate |
| Have a witness elsewhere sign how many lines a case or the audit log has and the hash of the last, or take what somebody signed. A witness learns nothing of what stands in them | `weapon case witness` | `POST /witness` | `weapon_witness` | `operate("witness", #{…})` | introspect, orchestrate |
| Write a case to a folder that a recipient verifies without weapon. It holds the originals as they are, with every name and secret in them; each witness is asked first | `weapon case export` | `POST /export_case` | `weapon_export_case` | `operate("export_case", #{…})` | introspect, orchestrate |
| Delete a case with all it holds, for good. The title has to be repeated | `weapon case forget` | `POST /forget_case` | `weapon_forget_case` | `operate("forget_case", #{…})` | introspect, orchestrate |
<!-- /derived -->

```bash
curl -H "authorization: Bearer $(cat .weapon/local-token)" \
  -H 'content-type: application/json' http://127.0.0.1:8787/scan -d '{"remote":"masscan",
  "plan":true,"action":{"targets":["192.0.2.0/28"],"ports":"80,443","rate":100,"seconds":60}}'
```

An agent or a program can therefore ask weapon for a scan, which starts only inside the engagement that you wrote. No
request can carry or widen one. Whoever has the local token of the HTTP server has that right,
and a process of your user can read it. Keep the server on loopback. To take it away from everybody, leave
`engagement` empty: then neither this scan nor an active program of the [arsenal](arsenal.md) starts.
Leaving the starting tool out of `allow` stops only the scan here, and nmap still runs if
`modes.elevated` is on.

## Holding a server to its tools

`weapon tools masscan` also answers `contract`, a hash of everything the server says about its
tools. Copy it to `contract` in the `[[federation]]` entry. From then on a server with other tools,
other descriptions or other annotations is refused until you look at it again and copy the new hash.

## The proof that it works

A second weapon and Majordomus are also joined as programs, asked to read only.
`just neighbours` starts the real masscan, waveglass and majordomus servers, loads the libraries of
waveglass and algoglyph, and runs the paths above against them. CI does it on each change:
masscan, waveglass and algoglyph come from the pinned submodules, majordomus is a pinned release and nmap
is the package of the system.
nmap is asked for the machine itself, and on Linux masscan and nmap also scan as one flow in a closed
network inside it. No packet of a scan leaves the machine. The results of masscan's scans are kept in [`site/runs.json`](../site/runs.json) and
compared on every run. One of the tests runs the built `weapon` itself and
asks each operation through all four ways in: the answers agree, each scan is logged with its
engagement, and a target outside it is refused everywhere.

## Limits

IPv4 only.

weapon passes the duration on to a joined scanner such as masscan and cannot check it, because the plan
does not state it. For nmap and for a flow weapon holds the time itself. The end of
the engagement is checked at the start, so a job that waits in the scanner's queue can begin later.
And the engagement binds the operation `scan` and the active programs of the [arsenal](arsenal.md) only: a
script or a recipe of yours that runs a scanner by itself is not judged by it.
