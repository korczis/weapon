# The arsenal: programs weapon runs on this machine

`weapon scan` asks a scanner that is a server ([`federation.md`](federation.md)). `weapon arsenal`
runs a program that is installed here, such as nmap, and tells what it does while it does it.

```sh
weapon arsenal tools                       # the table below
weapon arsenal run whois example.com       # a passive program
weapon arsenal run nmap 192.0.2.0/28 --ports 80,443 --rate 100 --seconds 60 --plan
```

With `--plan` the run is judged and its command line is printed. Without it the program starts, and
every event is one JSON object on a line: `started`, `finding`, `line`, and at the end `exited` or
`failed`. weapon does not install the programs; it looks them up on `PATH`.

## The programs

| Tool | Mode | What it tells | Command |
| --- | --- | --- | --- |
| `whois` | passive | Who registered a domain or an address, from the registry | `whois TARGET` |
| `dig` | passive | The addresses of a name, from the configured name server | `dig +short NAME` |
| `subfinder` | passive | Subdomains that public sources know | `subfinder -silent -duc -d NAME` |
| `gau` | passive | Addresses of pages that web archives know | `gau NAME` |
| `dnstwist` | passive | Registered domains that look like a name | `dnstwist --registered --format csv NAME` |
| `nmap` | active | Open TCP ports, by connecting to them | `nmap -sT -n -Pn -p PORTS --max-rate RATE -oX - NETWORKS` |
| `naabu` | active | Open TCP ports, by connecting to them | `naabu -silent -duc -no-stdin -config /dev/null -Pn -s c -p PORTS -rate RATE -host NETWORKS` |

The table is derived from `TOOLS` in
[`catalog.rs`](../crates/weapon-arsenal/src/catalog.rs), and a test refuses this page when it differs.

- **Passive** programs ask registries, web archives or a name server, and those learn what was
  asked. A name server on this machine that resolves by itself does ask the name servers of the
  target.
- **Active** programs send packets to the target.

## What a run needs

| Check | Passive | Active |
| --- | --- | --- |
| `modes.orchestrate` is on | yes | yes |
| `modes.elevated` is on, because the program is marked `high` | no | yes |
| Ports, rate and duration are given, and with the addresses lie inside the engagement | no | yes |
| The start can be written to the audit log | yes | yes |

The engagement is the file that `weapon.toml` names, the same one `weapon scan` uses
([`engagement.example.toml`](../engagement.example.toml)). No option of `arsenal` names another.

- **Addresses.** An active program takes IPv4 addresses and no host name: an engagement names
  addresses, and whoever holds a name decides where it leads. Excluded addresses are cut out of the
  target before the program sees it.
- **Ports.** TCP only. `U:53,80` means other ports to nmap than to an engagement, so it is refused.
- **Rate.** It is handed to the program, which has to hold it. It counts probes; the answers of this
  machine's own TCP stack to an open port are not counted.
- **Duration.** weapon kills the program and the programs it started when the time is over, also
  while nobody reads the output. A run may not outlast the engagement, and this is asked again at
  the start.
- **Log.** `arsenal.run` holds the command line and the reference of the engagement, `arsenal.end`
  how the run ended, `refused` what was turned down and why.

Limits: when weapon itself is killed with SIGKILL, nobody stops the program. weapon trusts the
program that `PATH` finds. Whether a program holds its rate was tried on the loopback address with
nmap 7.993 and naabu 2.8.0 and is not tested in CI, which has neither.

## How it is built

- `weapon-arsenal` decides. `clear` gives a `Cleared`, which cannot be built elsewhere or copied; it
  holds the `Permit` of `weapon-core`, whose decision is proven on a model in
  [`Egress.lean`](../lean/Weapon/Egress.lean). The crate starts nothing.
- `weapon-flow` runs. `stream` takes a `Cleared` and nothing else, and spends it.

## Not built

- **httpx, nuclei, katana, nikto.** Their limits count requests and not packets, or they open
  connections to ports and hosts that nobody named. An engagement cannot bound them today.
- **Host names in an engagement**, which web tools need.
- **masscan** as a local program: `weapon scan` runs it through its server.
- **amass** 5 works through a separate engine process that weapon could not stop.
- **HTTP, MCP, Rhai and the editor.** The arsenal is on the command line only.
- Everything [ADR 0002](adr/0002-composable-streaming-box-engine.md) lists as planned.
