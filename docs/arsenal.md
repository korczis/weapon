# The arsenal: programs weapon runs on this machine

*[Česky](arsenal.cs.md)*

`weapon scan` asks a scanner that is a server ([`federation.md`](federation.md)). `weapon arsenal`
runs a program that is installed here, such as nmap, and tells what it does while it does it.

```sh
weapon arsenal tools                       # the table below
weapon arsenal run whois example.com       # a passive program
weapon arsenal local jq filter=.name input=people.json   # a local program
weapon arsenal local git-log repo=some/clone              # another one
weapon arsenal local ffmpeg-probe input=film.mov          # and one more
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
| `git-log` | local | The commits of a repository, one a line: hash, time, author and subject | `git --no-lazy-fetch -C REPO log --format=%H%x09%cI%x09%an%x09%s --no-show-signature --fixed-strings --max-count COUNT --author AUTHOR --grep MESSAGE [--first-parent] --end-of-options AT ^WITHOUT -- PATH` |
| `git-show` | local | One commit with its message and the files it changed, or one file as it was | `git --no-lazy-fetch -C REPO show --pretty=fuller --date=iso-strict --no-show-signature --no-notes --no-mailmap --diff-merges=dense-combined --no-ext-diff --no-textconv --no-color --submodule=short -O/dev/null --numstat [-p] --end-of-options WHAT -- PATH` |
| `git-diff` | local | What changed between two commits, with the added and removed lines of each file | `git --no-lazy-fetch -C REPO diff --no-ext-diff --no-textconv --no-color --submodule=short -O/dev/null --numstat [-p] --end-of-options ^FROM TO -- PATH` |
| `git-files` | local | The files of a commit, one a line: mode, type, hash and path | `git --no-lazy-fetch -C REPO ls-tree -r --end-of-options AT PATH` |
| `git-blame` | local | Each line of a file with the commit, author and time that it comes from | `git --no-lazy-fetch -C REPO blame --no-textconv --date=iso-strict AT -- FILE` |
| `git-refs` | local | The branches, tags and other refs of a repository, one a line: hash, type and name | `git --no-lazy-fetch -C REPO for-each-ref --format=%(objectname)%09%(objecttype)%09%(refname) --end-of-options UNDER` |
| `ffmpeg-probe` | local | What a film or recording holds, as JSON: format, length, pictures and sound | `ffprobe -hide_banner -loglevel warning -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -show_format -show_streams -of json=compact=1 -i fd: < INPUT` |
| `ffmpeg-convert` | local | A film as an MP4 that plays nearly everywhere (H.264 and AAC), smaller if you like | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -map 0:V:0 -map 0:a:0? -vf scale=-2:2*trunc(min(ih\,HEIGHT)/2) -c:v libx264 -pix_fmt yuv420p -crf QUALITY -c:a aac -threads 2 -f mp4 fd: > OUTPUT` |
| `ffmpeg-cut` | local | A part of a film or recording as it is, without loss, as Matroska | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -ss FROM -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -t LENGTH -map 0:V? -map 0:a? -c copy -f matroska fd: > OUTPUT` |
| `ffmpeg-audio` | local | The first sound track alone, as AAC in an M4A file | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -map 0:a:0 -c:a aac -f mp4 fd: > OUTPUT` |
| `ffmpeg-picture` | local | One still picture of a film, as PNG | `ffmpeg -nostdin -hide_banner -nostats -loglevel warning -filter_threads 1 -protocol_whitelist fd -format_whitelist mov,matroska,avi,mpegts,ogg,mp3,flac,wav,aac -max_pixels 67108864 -threads 2 -ss AT -i fd: < INPUT -map_metadata -1 -map_chapters -1 -sn -dn -map 0:V:0 -vf scale=-2:2*trunc(min(ih\,HEIGHT)/2) -frames:v 1 -c:v png -f image2pipe fd: > OUTPUT` |
<!-- /derived -->

The table is derived from `TOOLS` in
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs), `just docs` writes it, and a test refuses a stale one.

- **Passive** programs ask registries, web archives or a name server, and those learn what was
  asked. The target may be asked too, in two cases: a name server on this machine that resolves by itself
  asks the name servers of the target, and `whois` follows a registry's referral to the server that has
  the record, which the holder of the addresses can run. The second follows from how whois works; it was
  not tried.
- **Active** programs send packets to the target.
- **Local** programs have no target and send nothing. They work on what you give them, on the command line only:
  see [jq, on what you give it](#jq-on-what-you-give-it),
  [git, on a repository you do not trust](#git-on-a-repository-you-do-not-trust) and
  [ffmpeg, on a film you do not trust](#ffmpeg-on-a-film-you-do-not-trust).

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

A local program gets less: no variable of yours and no home. jq and ffmpeg get no variable at all, and git only
those that weapon sets to shut it in.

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

jq 1.7 or newer is needed; an older one refuses the command line. Nobody asks a local program over HTTP, MCP or Rhai.
[ADR 0027](adr/0027-a-local-program-runs-from-the-command-line-only.md) says why, and what of jq is left out.

## git, on a repository you do not trust

```sh
weapon arsenal local git-log repo=some/clone count=20
weapon arsenal local git-diff repo=some/clone from=v1.0 to=main patch=true
weapon arsenal local git-show repo=some/clone what=HEAD:README.md
```

A repository that somebody sent you is input like any other, but git takes orders from it: its configuration and its
attributes can name programs, and a plain `git log` starts one of them to check a signature. These six reads start
none, fetch nothing and change nothing.

<!-- derived:git -->
| Program | Value | Needed | What it is |
| --- | --- | --- | --- |
| all | `repo` | no | The folder of the repository, or one inside it; without it, the folder you are in |
| `git-log` | `count` | no | How many commits at most; without it, 100 |
| `git-log` | `author` | no | Only commits with this text in the name or address of the author |
| `git-log` | `message` | no | Only commits with this text in the message |
| `git-log` | `first-parent` | no | Follow only the first parent of a merge |
| `git-log` | `at` | no | The commit to start from: a hash, a branch, a tag or `HEAD~2`; without it, `HEAD` |
| `git-log` | `without` | no | Leave out what this commit already holds, such as `main` |
| `git-log` | `path` | no | Only this file or folder, as the repository names it; it can be given more than once |
| `git-show` | `patch` | no | Show the changed lines too, not only how many there are in each file |
| `git-show` | `what` | no | The commit or tag, or a file in a commit as `HEAD:README.md`; without it, `HEAD` |
| `git-show` | `path` | no | Only this file or folder, as the repository names it; it can be given more than once |
| `git-diff` | `patch` | no | Show the changed lines too, not only how many there are in each file |
| `git-diff` | `from` | yes | The commit to compare with, the older one as a rule |
| `git-diff` | `to` | no | The commit that is compared; without it, `HEAD` |
| `git-diff` | `path` | no | Only this file or folder, as the repository names it; it can be given more than once |
| `git-files` | `at` | no | The commit whose files are listed; without it, `HEAD` |
| `git-files` | `path` | no | Only this file or folder, as the repository names it; it can be given more than once |
| `git-blame` | `at` | no | The commit in which the file is read; without it, `HEAD` |
| `git-blame` | `file` | yes | The file, as the repository names it |
| `git-refs` | `under` | no | Only refs under this name, such as `refs/tags`; it can be given more than once |
<!-- /derived -->

- **What is closed.** The programs for signatures, comparisons, conversions and merges, the pager, the hooks, the file
  monitor and every way to a remote. Your own configuration of git is not read either. A part that a partial clone
  lacks stays missing.
- **What is not there.** `status`, `ls-files` and a comparison with the work tree or the index. git starts the filters
  of the repository for the work tree, no switch stops that, and only to read a split index changes the time of
  its file. So nothing here tells of changes that are not committed.
- **Values.** A revision names one commit: `main..side`, `^main` and `:file` are refused. Leave out what `main`
  already holds with `without=main`. A path, an author and a message are texts and no patterns.
- **What stays open.** A repository can keep its objects, its work tree or a part of its configuration in
  another folder, as a linked work tree does. git follows that and reads there, as you; it has no switch against it.
  So a repository can show you another one of yours. Look at the output before you pass it on.
- **The end** is the same as for jq: 60 seconds and 16 MiB.
- **The exit code** is the one of git: 0 it ended by itself, 128 it gave up, because this is no repository, it belongs to
  another user or lacks what was asked for, 129 it did not understand its command line.

git 2.45 or newer is needed; an older one ends with 129 before it looks at the repository.
[ADR 0028](adr/0028-git-only-reads-and-trusts-no-repository.md) names the switch for each of these.

## ffmpeg, on a film you do not trust

```sh
weapon arsenal local ffmpeg-probe input=film.mov
weapon arsenal local ffmpeg-convert input=film.mov output=small.mp4 height=720 --seconds 900
weapon arsenal local ffmpeg-cut input=film.mov output=part.mkv from=90 length=30
```

A media file can be a list in disguise: it names other files or addresses, and ffmpeg opens them and puts what it finds
into the new film. ffmpeg goes by the content, so the list can be called `film.mp4`. These five jobs open the one file
that you name and nothing else.

<!-- derived:ffmpeg -->
| Program | Value | Needed | What it is |
| --- | --- | --- | --- |
| all | `input` | no | The film or recording; without it, the file that stdin comes from, never a pipe |
| `ffmpeg-convert` | `height` | no | The most lines of pixels in the picture, which is never enlarged; without it, 2160 |
| `ffmpeg-convert` | `quality` | no | How much is lost: 16 little and a large file, 40 much; without it, 23 |
| `ffmpeg-convert` | `output` | yes | The new file, which ends with `.mp4`; one that exists is refused |
| `ffmpeg-cut` | `from` | no | The second where the part begins; a film begins at the key picture before it. Without it, at the start |
| `ffmpeg-cut` | `length` | yes | How many seconds the part has |
| `ffmpeg-cut` | `output` | yes | The new file, which ends with `.mkv`; one that exists is refused |
| `ffmpeg-audio` | `output` | yes | The new file, which ends with `.m4a`; one that exists is refused |
| `ffmpeg-picture` | `at` | no | The second of the film that the picture shows; without it, the first picture |
| `ffmpeg-picture` | `height` | no | The most lines of pixels in the picture, which is never enlarged; without it, 2160 |
| `ffmpeg-picture` | `output` | yes | The new file, which ends with `.png`; one that exists is refused |
<!-- /derived -->

- **What is made.** `ffmpeg-convert` makes H.264 and AAC in an MP4, `ffmpeg-cut` copies what is there without loss
  into Matroska, `ffmpeg-audio` makes an M4A and `ffmpeg-picture` a PNG. Title, place, chapters and subtitles of the film are
  left out. `ffmpeg-probe` tells its JSON as events `line`.
- **The film** has to be a file, since ffmpeg jumps back and forth in it. A pipe is refused. It may be MP4, MOV, Matroska,
  WebM, AVI, MPEG-TS, Ogg, MP3, FLAC, WAV or AAC. A playlist is refused, also a harmless one.
- **The new file** is made by weapon, and one that exists is never written over. When the run fails or is stopped,
  weapon removes it, unless weapon itself was killed by force.
- **What is closed.** The network, every other file, devices, filters of your own, reports, and every variable of your
  environment.
- **The end.** A job that makes a file is stopped after a minute, or after as long as you say with `--seconds`, at
  most an hour, and when the file grows over 4 GiB. Two threads decode and two encode. Its memory has no bound.
- **The exit code** is the one of ffmpeg, and `means` explains it. 0 does not say that the film was whole: what
  ffmpeg could not read of a damaged one is missing, and only its error output tells.

ffmpeg 6.0 or newer is needed; an older one ends before it reads the film. `ffmpeg-convert` needs one that was built with x264.
[ADR 0029](adr/0029-ffmpeg-opens-the-one-file-it-is-handed.md) names the switch for each of these.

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
