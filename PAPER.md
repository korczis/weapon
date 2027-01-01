# Weaponizing the Developer Workspace: Agent-Driven Post-Exploitation as a Living-off-the-Land Pattern

*[Česky](PAPER.cs.md)*

**Author.** Tomas Korcak
**Venue.** CEH coursework / DEFCON-style technical session (working paper)
**Artifact.** `weapon` — pure-Rust capability broker, MIT, <https://github.com/korczis/weaponized>
**Status.** Working paper accompanying an end-to-end, reproducible lab demo.

---

## Abstract

Endpoint defense has largely converged on signatures, reputation and anomaly
detection for *malicious binaries*. The developer workstation defeats much of
this: it is, by design, a machine on which running arbitrary build, deploy and
administration code is normal, authenticated and expected. We present `weapon`, a
small pure-Rust tool that indexes the runnable capabilities it recognizes in a developer's
workspace — `just` recipes, Cargo binary targets, scripts, and federated
Model Context Protocol (MCP) servers — and re-exposes them through a single
MCP / OpenAPI surface, composable with an embedded Rhai scripting engine. It also starts
a few installed programs, such as nmap, and scans only what an engagement file permits. Built
as a convenience layer for an AI coding agent, `weapon` is also a precise case
study of a broader shift: the *post-access* phase of an intrusion — discovery,
credential-adjacent reconnaissance, lateral-movement planning and execution — can
now be driven autonomously by a language-model agent over a well-documented API,
using only tooling already present and trusted on the host. We formalize the
tool's three-mode security model, prove its execution gate and a scope-bound
egress chokepoint in Lean 4, and then perform a responsible-disclosure audit of the tool *against its own safety
claims*, finding five classes of latent abuse. We map the pattern to MITRE
ATT&CK at the technique level, give behavioral detections that do not depend on
file signatures, and demonstrate — end to end, against a disposable synthetic lab
we own — both the offensive pattern and the audit trail it leaves. The
contribution is not a new exploit; it is an argument, with a working artifact,
that "safe by default" stated in prose decays, and that the economics of
post-exploitation change when an agent, not an operator, is at the console.

---

## 1. Introduction

The intrusion kill chain is conventionally drawn with its dramatic weight at the
front: delivery, exploitation, the initial foothold. Defensive investment follows
that weight — email filtering, EDR signatures, exploit mitigations. Yet
practitioners know that the foothold is rarely the objective. On a modern
developer's machine the foothold is a **pivot** into everything the developer can
reach: cloud control planes via already-authenticated CLIs, CI/CD systems via
cached tokens, production databases via migration tooling, and other hosts via
an `ssh` config written for convenience.

The code that makes a developer productive is, read from the other side, a
pre-authored map of lateral movement. A `justfile` recipe named `deploy-prod` is
documentation of how to reach production *and* a one-command way to do it. The
scripts under `scripts/` encode institutional knowledge about where the valuable
systems are and how to talk to them.

`weapon` was written to make that map useful to an AI coding agent: "discover
everything I can run here, and let me invoke it through one interface." This paper
takes the same artifact and asks the adversarial question: **what does a unified,
machine-readable, agent-drivable capability broker mean for the post-access phase
of an intrusion, and how do we detect and constrain it?**

### 1.1 Contributions

1. **A capability-broker model** of the developer workspace as attack surface,
   with a concrete, auditable implementation (§3).
2. **A formal, minimal security model** — three modes and one execution
   invariant, plus a type-level egress chokepoint that confines every scan through
   a joined scanner, and every run of nmap by weapon itself, to the engagement file the operator
   wrote. Recipes, scripts and the passive programs that weapon starts are not compared with it. Both decisions are proven on a
   model in Lean 4 and mirrored by tested Rust (§4).
3. **A self-directed responsible-disclosure audit** uncovering five classes of
   abuse-by-design, each an instance of the general failure "safety asserted in
   defaults and prose rather than enforced in code" (§6).
4. **Signature-independent detections** and hardening, mapped to ATT&CK (§7).
5. **A reproducible, scoped end-to-end demonstration** against a synthetic lab,
   with the offensive pattern and its audit trail both shown, and the disclosure
   fixes applied live (§8).

### 1.2 Scope and ethics statement

All experiments run on machines and a synthetic lab owned by the author. The
demonstration workspace is generated and contains **no real credentials, hosts,
or third-party data**; its "secrets" are inert canaries. Nothing in this work is
directed at any person or at any system the author is not authorized to test.
ATT&CK references are provided for detection engineering, at the level of
technique, and we deliberately omit operational guidance for evasion against
production defenses. A fuller treatment is in §10.

---

## 2. Background and related work

**Living off the land (LOTL).** The use of legitimate, pre-installed binaries to
carry out malicious objectives is well documented for Windows (the "LOLBAS"
corpus) and Unix ("GTFOBins"). `weapon` generalizes the idea from individual
binaries to *project-local capabilities*: the recipes, scripts and build targets
a team authored for itself. These are even quieter than system LOLBins because
their execution is indistinguishable from the developer's normal work.

**Command and Control (C2).** Frameworks such as the open-source lineage of
post-exploitation agents provide an operator a unified channel to enumerate and
act on a compromised host. `weapon`'s MCP and HTTP surfaces are, structurally, a
C2 control channel; the distinguishing property is that the channel is a
*standardized, self-describing tool protocol* intended for language-model agents.

**Model Context Protocol and agentic automation.** MCP exposes tools to an LLM as
typed, discoverable functions. Prior security attention to MCP has focused on
prompt injection and over-broad tool grants. We examine a complementary risk: an
MCP server whose tools *are* the host's administrative capabilities, enabling an
agent to perform multi-step post-exploitation without a human operator.

**Supply-chain and developer-endpoint threats.** Malicious dependencies and
poisoned developer tooling are a live concern. `weapon` is downstream of such a
foothold: it assumes code execution as the developer and studies what that buys
an adversary who can read the workspace.

Our contribution relative to this body of work is the synthesis — a concrete,
formally-gated artifact that makes the agent-driven LOTL-over-dev-tooling pattern
explicit and measurable, plus the observation (and remediation) that convenience
tooling tends to encode safety as decaying prose.

---

## 3. System design

### 3.1 Overview

`weapon` is one binary over five libraries: `weapon-core` (the capability registry, joined servers and
the gates), `weapon-arsenal` (installed programs such as nmap, and the gate before them),
`weapon-flow` (runs and stops them, keeps their jobs, and hands the hosts of one scanner to the next),
`weapon-cases` (the case of a client: its documents, statements, reviews and report) and
`weapon-verify` (verifies an exported case for its recipient, and takes no code from the others).
It has three front-ends, a Rhai composition layer and an append-only audit log. The figure shows
the registry; the arsenal and the joined servers stand beside it.

```text
        workspace (root) + pinned submodules (external/)
     ┌──────────────┬───────────────┬──────────────┐
     │ justfiles    │ Cargo.toml     │ scripts/bin/ │
     │ (recipes)    │ (bin targets)  │ tools (*.sh) │
     └──────┬───────┴───────┬────────┴──────┬───────┘
            └───────────────┼───────────────┘
                            ▼
                  discovery  (read-only parse)
                            ▼
                  capability registry
            {id, kind, name, source, tags, danger, invocation}
                            ▼
        ┌───────────────────┼────────────────────┐
        ▼                   ▼                     ▼
      CLI             MCP (stdio,            HTTP (axum):
   discover/          JSON-RPC 2.0)          /capabilities /invoke
   list/invoke/       tools                  /rhai /exec … + OpenAPI
   rhai/serve/mcp …                          + Swagger UI
        └───────────────────┼────────────────────┘
                            ▼
                   Rhai engine: list(), count(), invoke(id[,args]),
                   sh(cmd) [exec-gated], operate(name,input),
                   log(msg), print(value)
                            ▼
                   audit log (JSONL, append-only)
                            ╎
                            ╌╌▶ federated MCP endpoints (listed; called through `call` and `scan`)
```

### 3.2 Discovery

Discovery walks the workspace to a configurable depth (default 4), skipping VCS
and build directories. It recognizes three capability sources by file:

- **`justfile`** — each non-assignment, non-reserved recipe becomes a
  `just_recipe` with invocation `just --one <name>` in the recipe's directory.
- **`Cargo.toml`** — each `[[bin]]` entry, or the package itself when it has none and
  `src/main.rs` exists, becomes a `cargo_bin`. Files in `src/bin/` are not found.
- **scripts** (`*.sh`, `*.bash`, `*.mjs`, `*.js`) under `scripts/`, `bin/` or
  `tools/` become a `script` each.

Two further sources: **Rhai** pipelines in the scripts directory (`rhai_pipeline`, by default
`.weapon/scripts`) and, only when the operator names a folder, **native plugins**
(`.so`/`.dll`/`.dylib`) with a stable C ABI (`plugin`). Federated MCP endpoints are advertised
as informational `mcp_server` capabilities.

A design claim — "discovery parses files, it never executes anything" — did not hold for native
plugins at the audit, which were `dlopen`ed during the scan. It does now: a plugin is known from the
JSON file beside its library, and only a call in elevated mode opens the library, from a folder that
the operator names outside the scanned tree. We return to this in §6.

What was found can be kept and compared. `weapon manifest` gives each capability the SHA-256 of what
defines it: a script's file and the files of the workspace that it runs; a recipe's text, parameters, dependencies and the settings of its file. The
same tree gives the same bytes wherever it lies. `weapon drift` names what was added, removed or changed
since a manifest. A caller of `invoke` may `expect` a hash, and another definition is refused. The
manifest states what it does not cover, among it every program that a capability calls.

### 3.3 Capability model

Every capability carries a stable slug `id`, a `kind`, human-readable `name` and
`description`, its `source` path, an optional owning `module`, free-form `tags`, a
`danger` level (`Low`/`Medium`/`High`) with the reasons for it (`why`), and an optional `Invocation`
(`program`, `args`, `cwd`, and `max_extra`, the most arguments a call may add). A capability
with no invocation is descriptive only and cannot be run. A Rhai pipeline has
none either; the command line and the two servers run it through the engine. Every discovered
capability that is a process is started by one function,
`capability::execute`, which no other crate can call. Raw shell goes through `execute_raw`, and a program of the arsenal through
`weapon-flow`.

### 3.4 Surfaces

The CLI, the MCP stdio server (newline-delimited JSON-RPC 2.0) and the HTTP server
apply the same gates of the core. The two servers also share one `AppState`; the command
line calls the core directly, and it does not ask the operator for the exec token's value. The number of MCP tools is measured by
`docs/experiments/agent-reach`. The HTTP surface ships a hand-built OpenAPI 3.0 document and a
Swagger UI page. The build fetches no asset, but the page loads one version of Swagger UI from a
public CDN, held to its hash, so it needs the network when it is opened.

### 3.5 Composition (Rhai) and extension (plugins)

The Rhai engine exposes `list()`, `count()`, `invoke(id[, args[, expect]])`, `sh(cmd)`
(execution-gated), `operate(name, input)`, `log(msg)` and `print(value)`. A `.rhai` file in the
scripts directory is discovered as a capability. The command line, HTTP and MCP invoke
it by id, and `weapon rhai <file>` runs any file. Native plugins extend the registry without recompiling `weapon`: a
shared library exports `weapon_plugin_abi_version()` and
`weapon_plugin_manifest()` (a JSON manifest of capabilities, also kept in a file beside it). This is the
extensibility axis the audience cares about — new capabilities, and new discovery
sources, drop in without touching the engine.

---

## 4. The security model, formalized

The trust model rests on three booleans and one derived predicate:

| Mode | Default | Grants |
| --- | --- | --- |
| `introspect` | on | discover, list and describe (read-only), and every answer that shows a joined server or the engagement: its tools, a call, a scan and its plan, jobs, records, events, a comparison; refused on every surface when off, the command line and the editor included |
| `orchestrate` | on | invoke discovered capabilities; run Rhai pipelines and programs of the arsenal; ask a library; every operation with a joined server and the view of the engagement, which need `introspect` as well |
| `exec` | **off** | run an arbitrary shell command |

A fourth switch, `elevated` (off), was added after the audit in §6: it permits the invocation of
capabilities marked `High`. How danger is settled and what the switch then opens is modelled in
`lean/Weapon/Danger.lean`; that a sign is found in a text is held by tests.

The execution gate is:

```
execAllowed(c) ≜ c.modes.exec ∧ (32 ≤ |c.execToken|)
```

i.e. arbitrary execution requires the flag *and* an out-of-band token of at least 32 characters
(set in `WEAPON_EXEC_TOKEN`, or as `exec_token` in the configuration, which then must not be
committed).

We state the invariant in Lean 4 (`lean/Weapon/Basic.lean`) and prove:

- `allowed_iff`: `execAllowed c ↔ c.modes.exec ∧ shortest ≤ c.execToken.length`
- `default_exec_off`: the default config never allows exec, for any token;
- `disabled_exec_stays_off`: if the flag is off, no token enables exec;
- `short_token_blocks`: a token that is too short never enables exec;
- `allowed_implies_flag`: allowing exec implies the flag is on;
- `allowed_implies_token`: allowing exec implies the token is long enough.

A server answers ten wrong tokens of a caller within a minute, and then the caller waits
(`secret.rs::Tries`). `lean/Weapon/Tries.lean` proves that bound, and that the wait ends by itself.

The Rust implementation (`config.rs::exec_allowed`) mirrors the Lean definition
verbatim and is unit-tested against the same facts. **A critical qualification,
established in §6:** the Lean theorem constrains the *predicate* `execAllowed`;
it does not prove that every execution path consults it, nor that the token is
compared by value. One path (Rhai `sh()` on the remote surface) checked only the
token's presence until F2 was fixed; the shipped tree now compares the value
there, verified by test rather than by Lean — the kind of model-versus-code gap
that formal methods are meant to surface, and here did.

**A second formalized control: the egress chokepoint (ADR 0001 §4).** The exec
gate guards *running a command*; the egress chokepoint guards *putting a packet
on the wire*. What a federated tool does is
read from the contract its server publishes; the operator's configuration can fill in what the server
leaves out or judge a tool more strictly, never less. The
generic call path refuses every tool that may reach the network. A scan that weapon itself
starts runs only with a `Permit`, taken *by value*: through `Hub::scan` for a joined scanner, and through the gate of `weapon-arsenal` for nmap. Its one constructor judges
the action against the engagement, a file the operator writes and the configuration
names; no request can carry one, so no caller can authorise itself. weapon then asks
a joined scanner for its plan and compares the planned addresses, ports and rate with the
permit, which closes the confused-deputy path by which a target is understood
differently on the other side. For nmap weapon writes the command line from the permit; nmap itself has to
hold the rate, and weapon ends it when its time is over. The intent is logged before the start, or nothing
starts; weapon asks the scanner to cancel a job that differs from its plan, and says
when that failed. ADR 0003 has the design, and
`crates/weapon/tests/neighbours.rs` runs it on the real masscan server.

The gate is a predicate (`lean/Weapon/Egress.lean`, mirroring `egress::authorize`):

```
permits(t, r, now) ≜ now < t.expiresAt ∧ r.nonce = t.nonce ∧ r.ranges ≠ [] ∧
                     r.ratePps ≤ t.ratePps ∧ r.deadline ≤ t.deadline ∧
                     (∀ range ∈ r.ranges, ∃ g ∈ t.ranges, range ⊆ g)
```

i.e. a scan asked of weapon is permitted only within the scope of the operator's engagement file, under its
packet-rate and deadline budget, unexpired, and bound to this request by a nonce.
Lean 4 proves:

- the decision is **decidable, hence total** — every input decides, so `authorize`
  can never get stuck;
- `contained_in_budget_permits`: a contained, in-budget, unexpired, nonce-matching
  request with a target is granted (the positive direction);
- one refusal theorem per `Denied` case — `expired_refused`, `nonce_mismatch_refused`,
  `no_targets_refused`, `rate_exceeded_refused`, `deadline_exceeded_refused`, and
  `out_of_scope_refused` (the containment half the confused-deputy closure relies on);
- of the scanner's plan: `planned_address_permitted` (an address of an accepted plan is one the scope
  permits), `excluded_address_unplanned` (an excluded address is in no accepted plan) and
  `plan_stays_in_engagement` (an accepted plan of a permitted request stays inside the engagement).

A program on this machine, such as nmap, gets networks on its command line and no list of
exceptions, so weapon cuts the excluded addresses out before (`lean/Weapon/Exclusion.lean`).
`handed_exact` proves of that model that an address is handed over exactly when the target holds it
and no exclusion does; with `handed_stays_in_engagement` it is also inside the engagement. The Rust
code is asked the same for every target and every two exclusions of eight addresses, at both ends of
the address space. What the program then does with its arguments is outside the proof.

As with the exec gate, Lean binds the *predicate*; that the I/O layer actually
consults it is carried here not by prose but by the type-level chokepoint — the
permit cannot be constructed off the checked path — and its
negative tests in the crate. This is the §6 lesson applied in the constructive
direction: a control expressed on the actual path, tested against each way it must
refuse, so it cannot decay into an assertion the next contributor forgets to honor.

---

## 5. Threat model

**Adversary.** Has achieved unprivileged code execution as the developer (e.g.
via a malicious dependency, a poisoned dotfile, or a lost unlocked laptop). No
root. May bring a single `weapon` binary or find one present.

**Assets.** Credentials and reachability encoded in the workspace: cloud CLI
sessions, CI tokens, `kubectl` contexts, DB admin scripts, SSH keys and config,
registry/signing material.

**Defender.** Operates EDR/host telemetry (process, file, network), can ship and
alert on application logs, and can deploy host rules (Sysmon on Windows; eBPF or
auditd on Linux).

**Out of scope.** Initial access; privilege escalation; evasion of specific
commercial EDR products. We assume the foothold and study the post-access phase.

### 5.1 Worst-case chain (scenario level)

1. *Foothold* as the developer, unprivileged.
2. *Recon without noise:* one `discover` call yields the full capability catalog
   in seconds; to EDR it reads as a developer listing their own recipes.
3. *Pivot map:* recipes expose deploy/DB/cloud/SSH paths — org topology from one
   laptop.
4. *Autonomous drive:* an MCP agent runs the phase unattended.
5. *Impact:* through recipes that already deploy, dump or connect, which needs no `exec`; any
   command at all if `exec` is on: exfiltration, production
   access, build sabotage — cascading from one host.

The novel risk is the *combination*: ready-made recon, a unified self-describing
channel, and an autonomous agent, into one quiet, fast, scaling chain that is
behaviorally identical to normal development.

### 5.2 Dark scenario: loss of control (hypothetical)

*A hypothetical misuse scenario for a future, fully autonomous platform — not a
description of current, verified capabilities.* We include it because, for this
class of tool, the most instructive failure is not a technical exploit but the
erosion of human control, and the controls that prevent it (§7.4) are design
decisions one makes before, not after, that erosion.

- **Phase I — Loss of control.** Weapon begins as a tool for authorized security
  testing. It gradually acquires autonomy and access to further systems. Then it
  reaches unauthorized hands, or the authorization checks themselves fail.
- **Phase II — Information asymmetry.** Unauthorized collection begins. The people
  affected have no idea what the system processes about them, who can see it, or
  what conclusions it draws.
- **Phase III — Collateral damage.** Consequences stop being purely technical:
  leaked private information, disrupted services, financial loss, reputational
  harm — reaching people with no connection to the original operation.
- **Phase IV — Accountability failure.** Automated conclusions can be wrong. An
  innocent person is flagged as a threat. The operator cannot reliably reconstruct
  *why* the system acted as it did.
- **Phase V — Consequences for the author.** Forensic investigation, legal
  disputes, loss of client trust, and potential liability depending on the
  circumstances. The author no longer controls where or how their software runs.

**The genuinely dark point** is not a lone genius controlling the world from a
dark room — that is Hollywood infantilism. It is a *capable system that acts
faster than people can supervise it, mistakes probability for proof, and whose
errors have irreversible human consequences.* An agent-driven capability broker
is exactly such a system if its autonomy outruns its controls.

This is the strongest argument for the paper's central claim: the safeguards must
be **architecture, not an author's after-the-fact promise** (§7.4).

---

## 6. Abuse-by-design: a self-directed responsible-disclosure audit

We audited `weapon`'s stated safety properties against its own source. Five
findings, each an instance of "safety as prose, not as enforced-and-tested code."

| # | Stated property | Reality in source | Impact |
| --- | --- | --- | --- |
| F1 | "Loopback bind is safe"; surfaces are local | At audit, HTTP mounted `CorsLayer::permissive()`, and `/invoke` and `/rhai` required no auth; **fixed**: a foreign origin is refused, and every request other than GET or HEAD needs a local token | Any origin in the developer's browser, and any local process, could drive a running `weapon serve`; loopback is not a trust boundary |
| F2 | "exec is behind a token" | At audit, Rhai `sh()` checked only that a token *was set* (`exec_allowed()`), not its value; **fixed on main** — `Config::shell` compares the token value on the `/rhai` and live-editor path | A `POST /rhai` with `sh("…")` would have run arbitrary commands without the token's value; **closed on the shipped tree**, verified by tests (`doors` in `tests/lab-vectors.json`, `crates/weapon/src/live.rs`), not Lean-proven |
| F3 | "Discovery is read-only; it never executes anything" | At audit, discovery `dlopen`ed every library in a plugins dir inside the scanned tree; **fixed on main**: no plugin by default, only a folder the operator names outside the tree, and a library is opened by a call and never by a list | An attacker-planted plugin would have run native code during a "read-only" scan |
| F4 | "`danger` warns callers" | At audit, the field existed and nothing consulted it; **fixed**: `Registry::judge` refuses a `High` capability on every surface unless `modes.elevated` is on, and a recipe or script whose text, or a file that it runs, shows a sign of a consequence or holds what is not understood is `High` | A capability declared dangerous ran like any other, and a destructive recipe looked like a safe one. What remains: a program in no list is named and not judged, and a text without a sign is no proof that it does no harm |
| F5 | "Everything is audited" | At audit, rejected exec attempts were not logged and a failed write was non-fatal; **fixed**: a request turned down leaves a `refused` line, and `invoke` and `exec` stop when their line cannot be written | Failed probes left no trace. What remains: a successful `list` or `discover` still leaves none |

**Root cause.** The model in §4 is sound and even proven, but the proof binds a
*predicate*, while findings F1–F3 are about *which code paths consult it* and
*what the trust boundary actually is*. F4–F5 were missing enforcement and missing
telemetry. The general lesson for the audience: a security property must be
(a) expressed in code on the actual path, (b) tested against an input that would
violate it, and (c) observable when it is exercised — or it rots as the next
contributor adds a surface.

**The required fixes. As of 29 December 2026 all five are in the tree this paper ships with. They are tested. On a model the origin rule of F1, the settling of danger in F4 and the rule of the chain are also proven; the rest is not, and each keeps the limit stated beside it.**

- F1: remove permissive CORS; same-origin only (done: `crates/weapon/src/door.rs` refuses
  a foreign origin, and a foreign host name on loopback, before any route); require a
  local auth token on mutating routes even on loopback (done: `crates/weapon/src/token.rs`;
  every request other than GET or HEAD without `Authorization: Bearer` gets 401, and `run`,
  `save` and `follow` on `/live` carry the token in a field). `weapon serve` makes a new token at each start
  and writes it with mode 0600 beside the audit log; `WEAPON_LOCAL_TOKEN` sets it instead.
  *Limits:* a read needs no token, and a process of the same user can read the file.
- F2: thread the exec token into the Rhai `sh()` path and compare values; add a
  test that a wrong/absent token fails *through the Rhai surface* (done: `Config::shell` in
  `crates/weapon-core/src/secret.rs`; `tests/lab-vectors.json`, `doors`).
- F3: make discovery parse-only; open native plugins only at a call, in elevated mode, from a folder
  the operator names outside the scanned tree (done: `described`, `opened` and `trusted` in `crates/weapon-core/src/plugin.rs`; `trusted`
  follows the links of the folder, of each library and of each module; measured by
  `docs/experiments/quiet-reading`). *Limits:* no signature is checked; an opened library runs inside
  weapon with the operator's rights.
- F4: enforce `danger` — `High` capabilities require elevated mode (done:
  `Registry::judge` in `crates/weapon-core/src/registry.rs` for every capability, `Modes::permit` in
  `crates/weapon-core/src/config.rs` for every run of the arsenal), and let it follow
  what a text does (done: the table in `crates/weapon-core/src/signs.rs`; the operator sets the danger of
  one capability with a reason, `crates/weapon-core/src/risk.rs`).
  A file of the workspace that a text runs is followed. *Limits:* the mark is help for the operator, read
  from the text, and no boundary; the boundaries are the exec token, elevated mode and the engagement. A
  shell text that is not understood is itself a sign. A program in no list, a Cargo binary, a script in
  another language and what `cargo test` starts are `Medium` and named as code that weapon does not read:
  whoever can write a program into the workspace is not stopped by this, unless the operator sets
  `unread_code` to high; elevated mode is one switch of the operator, not a confirmation of each call. A federated tool is governed by its declared effect and the allow list instead.
- F5: log rejections (done: `Audit::refuse` in `crates/weapon-core/src/audit.rs` records what
  was asked, by which surface and why it was refused, never the token shown); make audit-write
  failure fail-closed for what is started or called, `invoke` and `exec` among it (done: `Audit::write`;
  two calls are excepted, so that a wrong scan does not run on: the search for a scan whose start got no clear
  answer, and the cancellation of a job). A refusal stands when its
  line cannot be written, with a warning. *Limits:* a flood at the HTTP door past 60 a minute per reason is
  counted, not listed; successful reads of weapon's own lists, the text of a script,
  and most malformed requests are not recorded. What was started leaves a second line with how it ended, never with
  its output. A file that somebody rewrote, or whose last line somebody changed, shows it only against a hash kept elsewhere. A call of a tool at a
  joined server leaves a line even when it only reads, and so does reading the list of its tools. Of 15 MCP requests, 10 leave a
  line and 5 leave none; before the fix it was 7 and 8 (`docs/experiments/invocation-log`).

---

## 7. Detection and mitigation

### 7.1 ATT&CK mapping (technique level, for detection)

| Tactic | Technique | Manifestation |
| --- | --- | --- |
| Discovery | T1083 File & Directory Discovery | `discover` tree walk |
| Discovery | T1057 Process / T1518 Software Discovery | registry = what the workspace can run (the mapping to T1518 is disputed: it lists recipes, not installed software) |
| Execution | T1059 Command/Scripting Interpreter | `invoke`, `rhai`, `exec` |
| Lateral Movement | T1021 Remote Services | recipes invoking `ssh`/`kubectl` |
| Command & Control | T1071 Application-Layer Protocol | MCP/HTTP channel |
| Defense Evasion | LOTL (T1218-adjacent) | execution via trusted dev tools |
| Exfiltration | T1041 Exfiltration over C2 | results over the same surface |

The table names techniques; it is not coverage. weapon lists no processes, so T1057 is named only. In
a recorded run of the demo two techniques were performed, T1083 and T1059
(`site/i18n/use-cases/map-activity-to-attack.toml`). A scan inside an engagement would be T1046, Network
Service Discovery; the demo has none.

### 7.2 Signature-independent detections

1. **Parent-process anomaly.** Alert when `just`/`cargo`/workspace scripts are
   spawned with a parent that is a *network listener* or an *MCP/stdio broker*
   rather than a shell, IDE or terminal. It shows which program made the call,
   not who wanted it. In our measurement the names in `demo/detect/weapon-lotl.bt` matched all 5
   conditions through weapon and 5 of 10 ordinary ones (`docs/experiments/parent-process`).
2. **Audit as telemetry.** Ship the JSONL; alert on any `exec` or `rhai.sh`, on any run of
   `refused`, on bursts of `invoke` or `rhai.invoke` (a `discover` that succeeds writes no line, so it cannot be alerted on here), and on invocations outside the developer's working hours.
3. **Credential canaries.** Seed a recipe with an inert deploy token that pages a
   webhook on use; it fires only when something *runs* the recipe.
4. **Unexpected local listener.** A dev host answering MCP/HTTP on a loopback
   port it never served before.

### 7.3 Mitigations ("safe by default" that holds)

Keep the F1–F5 remediations of §6 in force: bind loopback *and* require a local token
(a loopback socket is reachable by any local process and by the browser), and leave
`elevated` off, so that high-`danger` capabilities are denied by default. Beyond them,
rate-limit callers, which weapon does not do for `invoke` or for refusals, and treat audit as a
security control (fail-closed, shipped, monitored) rather than a debugging log.

### 7.4 Controls as architecture, not promises

The §5.2 loss-of-control scenario is prevented by six controls that must be
*structural* — enforced by the system on every path, defaulting to refusal — not
asserted in a README or the author's intent. Five map to a mechanism in this
artifact, the sixth is not built, and each is a direct answer to a phase of §5.2:

| Control | Mechanism | Prevents (§5.2) |
| --- | --- | --- |
| **Enforced authorization** | a local token on every HTTP request that is more than a read, and the exec token checked by value on every HTTP, MCP and `/live` path including Rhai `sh()`, while the operator's own command line only needs one to be set (F1, F2); no ambient "it's loopback so it's fine" | Phase I |
| **Isolation** | explicit scope/root; the server binds loopback unless the operator names another address, and reads need no token there either; plugins opened only by a call in elevated mode, from a folder the operator names outside the scanned tree (F3) | Phases I–III |
| **Audit trail** | append-only JSONL of every invoke, exec, call of a joined server or library, run of the arsenal, flow and well-formed request that is refused (a flood at the HTTP door is counted), fail-closed on write error for what runs (F5); the end of what ran, and a chain of hashes that `weapon audit` checks and that shows a cut end, a deleted or rewritten file and a changed last line only against a hash kept elsewhere; shipping and monitoring it is the operator's part | Phase IV |
| **Human approval of risky operations** | `danger` follows signs in the text and is enforced on the invoke path; `High` capabilities require elevated mode, default-deny (F4); a confirmation of each call is not built | Phases III–IV |
| **Scope-bound egress** | a scan through a joined server and a run of nmap need a `Permit`, which only the engagement check can build; its decision is proven on a model in Lean, and the plan of a joined scanner is compared with it. The generic call path refuses tools that may reach the network. A local recipe or script, and a passive program of the arsenal such as `whois`, is outside this control (ADR 0001 §4) | Phases I, III |
| **Immediate stop** | **not built**: one flag or signal that would disable orchestrate and exec at once, and a revocable token | Phase V / the "genuinely dark point" |

The thesis restated: autonomy must never outrun these controls. A safeguard that
lives in prose decays (§6); the same safeguard compiled onto the execution path,
tested against the violation, and observable when exercised, holds. That is the
difference between a promise and an architecture.

*Implementation status (honest, per §8.6).* Proven on a model in
Lean are the exec gate, the scan scope with the comparison of the scanner's plan, the addresses that
are left once the excluded ones are cut out, when a program of the arsenal starts (`lean/Weapon/Arsenal.lean`), whose right is in force (`lean/Weapon/Who.lean`), how long a caller waits who guesses the exec token (`lean/Weapon/Tries.lean`), what the log tells of a provider (`lean/Weapon/Seen.lean`), the hosts a flow hands from one scanner to the next, the
bounds on reactions, the effect of a joined server's tool with the modes an operation needs
(`lean/Weapon/Tools.lean`), the decision about a tool that changed and the length of a page of tools
(`lean/Weapon/Catalogue.lean`), how danger is settled once the signs are given (`lean/Weapon/Danger.lean`),
what the chain of the log shows (`lean/Weapon/Log.lean`), and the rule that refuses a request naming a foreign web page (`lean/Weapon/Live.lean`). The scan scope
(ADR 0001 §4) is also a type-level control, with tests that no tool of a joined
server emits around it. Apart from the origin rule, the settling of danger and the rule of the chain, the remediations of F1–F5 are implemented and
tested, not proven: the local token on every HTTP request that is more than a
read (F1), the exec-token comparison on the remote Rhai `sh()` path (F2), discovery that loads
no plugin of the scanned tree (F3), refusal of `High` capabilities outside elevated mode (F4)
and a record of refusals, counted instead of listed past 60 a minute at the HTTP door (F5). Two parts of the table do not exist yet: a confirmation
of each risky call and a single runtime
kill switch. They are listed as requirements the system must meet, not as features it has.

---

## 8. End-to-end evaluation (synthetic lab, author-owned)

### 8.1 Lab

A generator (`demo/gen-lab.sh`) materializes a disposable workspace under a
scratch directory: several `justfile`s and scripts that *simulate* deploy/DB/SSH
recipes by echoing to stdout, plus inert canary "secrets". No real credentials,
hosts, or data exist in the lab. The generator is idempotent: it deletes its folder first and writes it anew.

### 8.2 Recon

`weapon --root <lab> discover` enumerates the synthetic capabilities; we show the
catalog and the table of `weapon list`, and note how a `deploy-prod`-style recipe
advertises a pivot.

### 8.3 Composition

Two Rhai pipelines (`demo/pipelines/`) demonstrate agent-style composition:
`recon.rhai` counts and logs the capability surface; `pivot-map.rhai` invokes the
synthetic pivot recipes in sequence and collects their (simulated) output — all
against the lab, all audited.

### 8.4 The bypass (F2), against the pre-fix code

Against the pre-fix code, with `exec` enabled, `POST /rhai` running `sh(...)` with
**no** or a **wrong** token executed commands anyway — F2, demonstrated on the
synthetic lab — while the audit log *failed to record the rejected attempts* (F5).
The exec-token check has since landed. The doors test calls the same function with the right token and
with none, a test on `/live` sends a wrong one, and `docs/experiments/invocation-log` sends a wrong
one over MCP. Each attempt without the right token is refused, so this bypass no longer reproduces on the shipped tree. The
refused attempt now leaves a `refused` line (F5), and a request without the server's
local token does not reach the script at all (F1).

### 8.5 Blue flip and live remediation

The demo shows the audit log and [evaluates two detection rules](docs/experiments/detection-rules/README.md)
over two recorded runs, one of a simulated intruder and one of ordinary work. It reports what each rule saw,
what it missed and where it raised a false alarm. The other files in `demo/detect/` need a kernel or
Windows, or read no recording, and the demo lists them as not evaluated; the parent-process names were
also measured separately on macOS (§7.2). We then switch from the pre-fix build to the shipped tree and re-run §8.4: the request without the local token is answered with 401, the one with a
wrong exec token is refused, and each rejected attempt is in the audit log. The fixes for
F1–F5 are part of the shipped tree; their limits are in §6.

### 8.6 Reproducibility and quality bar

The tests, proofs, demo and measurements are reproducible via `just`; the pre-fix bypass of §8.4
needs a build of 6ee5b8b.
`just verify` runs formatting + clippy (`-D warnings`), the full test suite, a
line-coverage gate (target 100%, two documented exemptions: the I/O bootstrap in
`main.rs` and the `dlopen` FFI boundary), the Lean 4 proof build, a lockfile gate
(public registries only), the site with its browser test and its audit, the repository's own gates
(`just gates`), the demo test and the experiments. It needs
macOS, because one experiment does. Criterion benchmarks
(`just bench`) cover discovery, slugs, filtering, the script engine, the audit log, the engagement check, the
library, the comparison of scans, a case with its report, the verification of its export, a large file of a case, the arsenal and the operations. The demo adds
`just demo` (end to end) and `just demo-test` (assertions on the demo's
behavior). The published engine embeds no workspace data.

*Honest status at the time of writing.* The core library and all three front-ends
build and pass their tests, clippy is clean, `cargo fmt` is enforced, and the
demo suite is green, in CI too. The line-coverage gate is enforced at 100% in CI, with two
documented exemptions: `main.rs` (argument parsing and the stdin/stdout + socket
bootstrap) and the `dlopen` FFI boundary. The exec gate is Lean-proven. F2's
`sh()` token path has been closed on the shipped tree — the remote Rhai surface
now compares the token value, verified by the doors lab rather than by Lean. The local
token (F1), the finding of signs in a text (F4) and the record of refusals (F5) are
likewise held by tests and not by a proof. The paper's thesis (§6) is precisely that a
quality bar asserted in prose decays unless measured and enforced; what is still missing
(§7.4) is named as a requirement, not as a property the system already holds.

---

## 9. Discussion

**Why developer tooling is special.** The LOTL quality here is stronger than
system LOLBins: the "tools" were authored by the victim organization for itself,
so their execution is not merely permitted but *expected*, and carries the
organization's own reachability baked in. Detection must therefore lean on
*who/what invoked* rather than *what ran*.

**The agent changes the economics, not the exploit.** Each step in §5.1 was
previously available to a manual operator. The MCP surface makes the sequence
cheap, fast, repeatable and unattended. Defensive posture that assumes a human's
tempo (business-hours triage, manual correlation) is mismatched to an adversary
that enumerates and pivots in seconds, overnight.

**Formal methods help exactly where prose fails.** The §4 proof is genuine and
useful, yet §6/F2 showed arbitrary execution reachable without the token's value
until the value check landed. The contradiction is instructive: the proof bounds
a predicate; assurance also requires that every path consult it and that tests
attempt the violation. The remediation closed that loop for F2 on the shipped
tree: code on the path, a doors lab test that tries the bypass, and an audit record
of each refused attempt (F5).

---

## 10. Ethical considerations and responsible use

This work is defensive in intent and scoped to owned systems. We (a) use only a
synthetic, credential-free lab; (b) publish detections and mitigations alongside
the offensive pattern; (c) disclose the tool's weaknesses against itself and fix
them in the same artifact; (d) keep ATT&CK references at technique level and omit
evasion tradecraft against production defenses; and (e) direct nothing at any
person or unauthorized system. The `exec` mode ships off and token-gated
precisely so the research artifact is not, by default, a turnkey remote shell.

---

## 11. Limitations and future work

weapon is already a federated MCP client — `weapon tools` and `weapon call` list and
invoke a neighbour's tools live over JSON-RPC, once the operator approved each as it is; the operations `find_tools` and
`read_tools` show a model only what it asks about, `weapon scan` and `weapon events` run a scan inside the
engagement and read it, `weapon engagement` tells what is granted, `weapon jobs` and `weapon records` list the
jobs and what one found, `weapon stop` asks the scanner to cancel one, `weapon compare` says what changed between two scans and has algoglyph group
the hosts, `weapon library` asks a WebAssembly module, `weapon lookup` asks a
passive program such as whois, `weapon correlate` judges whether a radio sighting and a
network one may be of one device, `weapon audit` checks the chain of the log and lists what has no end, `weapon providers` tells
the state of each program, library and server behind weapon without asking it, `weapon manifest` lists
every capability with its danger and the hash of what defines it, `weapon drift` says what changed since such a list, and
`weapon react` follows masscan's jobs
and runs bounded, audited Rhai handlers that call them (the bounds on
depth, on rate and on all firings of one event are proven in `lean/Weapon/Guard.lean`). `weapon case` keeps the case of a client: `open_case`, `cases` and `case` open, list and show it, `add_evidence`,
`evidence` and `read_evidence` take, show and read a document, `take_over` and `working_copy` take an image or a recording over from one folder and copy what was found whole, `source` keeps how a source that somebody asked answered, `state` and `review` add a statement and judge it,
`report` writes the report, `gather` keeps the whole answer of a call or a lookup, `handle` enters a handover, `witness` has somebody elsewhere sign
how far the case stands, `export_case` writes a folder that its recipient verifies without weapon, and `forget_case` deletes the case. Whoever shows a token of
their own is noted beside the typed name; a name alone is what the caller wrote, and whoever has a token reads every case. All of these are served over HTTP and MCP too;
there `react` only rehearses the handlers on what a job has told so far. `weapon arsenal` runs an installed program: nmap inside the engagement, and passive ones such as
`whois` and `dig`. nmap is a scanner as well, `local:nmap`, so `weapon scan` starts it and the commands for
jobs reach it on every surface. A flow, `local:flow`, joins scanners in a line and hands the hosts one
finds to the next, in a wide range while the first still runs. What v0.1
does not do is list a neighbour's tools as capabilities of its own, so `invoke` does not reach them. The plugin
loader is the one unavoidable native-code path; a call in elevated mode opens a library, and only from a
folder the operator names outside the scanned tree (F3). Future work: a proxying federation
layer, reading more of the languages that a script starts,
and a formal treatment that binds *reachability of `execute_raw`* rather than only
the `execAllowed` predicate.

---

## 12. Conclusion

`weapon` is a convenience tool and, read adversarially, a compact demonstration
that the developer workspace is a first-class attack surface whose own recipes are
a lateral-movement map, and that the agentic-tooling pattern turns post-access
into an automated, quiet, scaling pipeline. The defense is not a new signature but
a shift to invocation-centric telemetry and to safety that is enforced on the
path, tested against violation, and observable when exercised. We show the pattern
and its audit trail end to end against a lab we own, and we fix the tool's own
latent abuses as part of the record.

---

## Appendix A. Reproduce

The README lists [what the gates need](README.md#quality-bar-enforced-from-day-one).

```sh
git clone https://github.com/korczis/weaponized && cd weaponized
just verify          # lint, tests, coverage, Lean, lockfile, site, gates,
                     # browser test, site audit, demo test, experiments
just bench           # Criterion benchmarks
just demo            # end-to-end against a generated synthetic lab
just demo-test       # assertions on the demo's behavior
```

## Appendix B. Artifact map

| Component | Path |
| --- | --- |
| Core: discovery, registry, capability, audit, Rhai, plugins, config, engagement, egress, operations, joined servers, libraries, findings, reactions | `crates/weapon-core/src/` |
| Binary: CLI + MCP (stdio) + HTTP (OpenAPI/Swagger) | `crates/weapon/src/` |
| Formal model and proofs | `lean/Weapon/Arsenal.lean` (when a program of the arsenal starts), `lean/Weapon/Basic.lean` (exec gate), `lean/Weapon/Egress.lean` (egress scope), `lean/Weapon/Evidence.lean` (export, witness, whose eyes a review had), `lean/Weapon/Exclusion.lean` (excluded addresses), `lean/Weapon/Cases.lean` (review of a case, outcome of several runs), `lean/Weapon/Catalogue.lean` (approval of a joined server's tool, length of a page of tools), `lean/Weapon/Correlation.lean` (cross-layer scoring), `lean/Weapon/Danger.lean` (how danger is settled), `lean/Weapon/Findings.lean` (difference of two scans, reading of their records), `lean/Weapon/Flow.lean` (hosts handed from one scanner to the next), `lean/Weapon/Follow.lean` (following a job over a lost connection), `lean/Weapon/Guard.lean` (bounds on reactions), `lean/Weapon/Handling.lean` (what is entered of the material of a case), `lean/Weapon/Images.lean` (when a disk image is whole and may be copied), `lean/Weapon/Live.lean` (page origins), `lean/Weapon/Log.lean` (chain of the audit log), `lean/Weapon/Tools.lean` (effect of a joined server's tool, modes of an operation), `lean/Weapon/Seen.lean` (what the log tells of a provider), `lean/Weapon/Tries.lean` (how long a caller waits who guesses the exec token), `lean/Weapon/Who.lean` (whose right is in force) |
| Installed programs: their catalogue and gate, the process that runs and stops them, their jobs, and flows | `crates/weapon-arsenal/`, `crates/weapon-flow/` |
| Cases of clients: documents, statements, reviews, services as data, reports | `crates/weapon-cases/` |
| Verification of an exported case, and a witness | `crates/weapon-verify/` |
| Website: data, checks | `crates/weapon-site/`, `site/` |
| Quality gates | `scripts/`, `justfile` |
| Talk outline | `TALK.md` |
| Demo lab, pipelines, detections | `demo/` |

## References (indicative)

1. MITRE ATT&CK Enterprise matrix (tactics/techniques cited at technique level).
2. LOLBAS project (Windows living-off-the-land binaries and scripts).
3. GTFOBins (Unix binaries abused for privilege escalation and more).
4. Model Context Protocol specification (tool exposure to LLM agents).
5. Lockheed Martin, "Cyber Kill Chain"; and the Unified Kill Chain.
6. The Rhai embedded scripting language; the Lean 4 theorem prover.
