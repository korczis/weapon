# Weaponizing the Dev Workspace

*[Česky](TALK.cs.md)*

**A case study of `weapon`: how a "developer convenience" tool becomes a
post-exploitation / living-off-the-land platform — and how to defend against it.**

> Talk outline for CEH coursework / a DEFCON-style session.
> Scope: research and demonstration on the presenter's **own machines and an
> authorized lab**. Nothing here targets a person or a system you do not own or
> are not explicitly authorized to test. Every ATT&CK reference is at the level
> of technique, for detection and defense.

---

## 0. TL;DR for the program committee

`weapon` is a small, pure-Rust tool that indexes the runnable capabilities it recognizes in
a developer's workspace (`just` recipes, Cargo binaries, scripts, federated MCP
servers) and re-exposes them over MCP, an OpenAPI/Swagger API and a CLI, composed
with Rhai pipelines. It also starts a few installed programs, such as nmap, and scans only what an
engagement file permits. It was built as a *convenience* layer for an AI agent.

The talk uses it as a worked example of a broader thesis: **the developer machine
is now a first-class attack surface, and the "AI agent orchestration" pattern
turns the manual post-exploitation phase into an automated, quiet, scalable
pipeline.** We then flip to the blue side: what telemetry catches it, and what
"safe by default" actually has to mean.

---

## 1. Thesis

Three things are each individually old:

1. **Living off the land (LOTL).** Use the tools already on the box.
2. **A unified command channel (C2).** One interface to list and run actions.
3. **Automation / orchestration.** Scripted, hands-off execution.

`weapon` happens to combine all three over a *developer* workspace, and the novel
part is the **orchestration surface is an MCP server** — i.e. an AI agent can
drive the whole post-exploitation phase through a single, well-documented API.
The point of the talk is not "new exploit"; it is "the economics and speed of the
post-access phase just changed."

---

## 2. Why a developer machine is a high-value target

A dev laptop is rarely the goal; it is the **pivot**. It routinely holds, in
plaintext or one `just` recipe away:

- deploy credentials (cloud CLIs already authenticated: `gcloud`, `aws`, `az`),
- CI/CD tokens and `kubectl` contexts,
- database migration and admin scripts,
- SSH config and keys to other hosts,
- package registry and signing credentials.

The recipes and scripts that make a developer productive are, from the attacker's
side, a **pre-written map of lateral movement**. `weapon` just reads that map and
hands it over through one call.

---

## 3. The tool, as architecture

```
         workspace + submodules
      ┌───────────┬───────────┬──────────┐
      │ just      │ cargo     │ scripts  │
      │ recipes   │ binaries  │          │
      └─────┬─────┴─────┬─────┴────┬─────┘
            └───────────┼──────────┘
                        ▼
              discovery (read-only)        ── parses files, never executes
                        ▼
              capability registry          ── id, kind, source, tags, danger
                        ▼
        ┌───────────────┼────────────────┐
        ▼               ▼                 ▼
   CLI            MCP (stdio)      HTTP / OpenAPI / Swagger
        └───────────────┼────────────────┘
                        ▼
                  Rhai pipelines           ── compose capabilities
                        ▼
                   audit log (JSONL)        ── every invoke, exec, call, arsenal run, flow, refusal
                        ╎
                        ╌╌▶ federated MCP (masscan, waveglass, majordomus)
                        ╌╌▶ libraries, WebAssembly (algoglyph, waveglass's survey)
```

**Capability kinds:** `just_recipe`, `cargo_bin`, `script`, `rhai_pipeline`,
`plugin` (native `.so`/`.dll`/`.dylib` via a stable C ABI), `mcp_server` (federated;
its tools are called through `call` and `scan`, and two of its scans joined by `compare`). Raw shell is not a capability; it is the separate
`exec` call.

**Modes (the whole security model in three booleans):**

| Mode | Default | Meaning |
| --- | --- | --- |
| `introspect` | on | discover, list, describe, and see joined servers and the engagement; refused when off |
| `orchestrate` | on | run capabilities, Rhai and the arsenal; ask a library; with `introspect`, everything with a joined server |
| `exec` | **off** | arbitrary shell; also requires a token of at least 32 characters |

A fourth switch came out of the audit in §6: `elevated` (off) permits capabilities marked `High`,
those of native plugins, the active program of the arsenal, nmap, and every recipe or script whose text shows a sign such as `git push` or `sudo`.

The exec gate (`execAllowed = modes.exec && token != ""`) is proven on a model in Lean 4 and
unit-tested in `config.rs`. So are the scan scope, the addresses left after the exclusions, the hosts a
flow hands on, the bounds on reactions and the refusal of foreign web pages, each tested beside its code.

---

## 4. Offensive framing — mapped to MITRE ATT&CK (technique level)

The demo stays in the authorized lab; this table is for the **detection
engineering** half of the talk.

| ATT&CK | Technique | How the pattern manifests here |
| --- | --- | --- |
| TA0007 Discovery | T1083 File/Dir Discovery | `discover` walks the dev tree |
| | T1518 Software Discovery (disputed) | the capability registry lists recipes, not installed software |
| TA0002 Execution | T1059 Command/Scripting Interpreter | `invoke`, `rhai`, `exec` |
| TA0008 Lateral Movement | T1021 Remote Services | invoking recipes that `ssh`/`kubectl` to other hosts |
| TA0011 Command & Control | T1071 App-Layer Protocol | MCP/HTTP as the control channel |
| TA0005 Defense Evasion | T1218-style LOTL | execution rides legitimate dev tools, not new binaries |
| TA0010 Exfiltration | T1041 Exfil over C2 | results stream back over the same MCP/HTTP surface |

The teaching point: **none of these fire a classic "malware" signature.** The
blue-team half is about behavioral and credential telemetry, not hashes.

---

## 5. The worst-case narrative (threat model, not a playbook)

Used in the talk to motivate the mitigations — kept at scenario level.

1. **Foothold** on a dev box as an unprivileged user (stolen laptop, malicious
   dependency, poisoned dotfile). No root needed.
2. **Instant recon, no noise.** One `discover` call returns the full capability
   catalog in seconds. To an EDR it looks like a developer listing their own
   `just` recipes.
3. **Pivot map.** Recipes reveal deploy/DB/cloud/SSH paths — the topology of the
   org, seen from one laptop.
4. **Autonomous drive.** An AI agent on the MCP surface runs the phase that used
   to take an operator hours — overnight, unattended.
5. **Impact**: through recipes that already deploy or dump data, without `exec`; any command if
   `exec` is on: secret exfiltration, production access, build sabotage — cascading from one host.

"Darkest" = the *combination* (ready-made recon + unified channel + autonomous
agent) into one quiet, fast, scaling chain that looks like normal development.

---

## 6. Abuse-by-design: when "safe by default" isn't

The strongest part of the talk — a live audit of the tool's own README promises
against its code. Present as **responsible disclosure against my own project.**

All five are fixed since; the table shows the tree at the time of the audit.

| Promise | Reality at the audit | Consequence |
| --- | --- | --- |
| "Loopback bind is safe" | HTTP used `CorsLayer::permissive()` and `/invoke` + `/rhai` needed no auth | A web page in the dev's browser could drive a running `weapon serve` |
| "exec is behind a token" | Rhai `sh()` only checked the token was *set*, not that the caller knew it | `/rhai` with `sh("...")` bypassed the exec token |
| "Discovery is read-only" | Discovery `dlopen`ed plugins from a folder of the scanned tree | Native plugin code ran during "read-only" discovery |
| "`danger` level warns callers" | Field existed; nothing enforced it; every recipe was `Medium` | A destructive recipe looked like any other |
| "Everything is audited" | Rejected exec attempts weren't logged; write failures were non-fatal | Probing left no trace |

Say the limits aloud: the mark is help for the operator and no boundary; a recipe is `High` for the signs in its text and in the files it runs, or for what weapon does
not understand there; a program that it starts from the workspace is named as code that nobody read and stays
`Medium`; a text without a sign is no proof that it does no harm; a successful read of weapon's own lists leaves no
line; a process of the same user can read the local token; the fixes are tested; the
refusal of foreign pages, the settling of danger and the rule of the chain are also proven on models.

Lesson for the audience: a security model expressed as *defaults and prose*
decays; it has to be *enforced and tested*, or the next contributor re-opens the
door. (We show the attack fail on the fixed tree — see §8.)

---

## 7. Blue team: detection & mitigation

**Detect**
- Baseline the dev tool-chain; alert on `just`/`cargo`/script execution whose
  **parent is a network listener or an MCP/stdio broker**, not a shell/IDE. This also matches hooks and
  `node` programs: 5 of 10 ordinary conditions in our measurement.
- Treat the audit JSONL as telemetry: ship it, alert on `exec` and `rhai.sh`, on runs of
  `refused`, on invokes outside working hours. A `discover` that succeeds writes no line.
- Credential-access canaries: a fake deploy token in a recipe that pages on use.
- Egress: an unexpected local listener answering MCP/HTTP on a dev box.

**Mitigate (the "safe by default" that actually holds)**
- `exec` off + token out-of-band; **the token enforced by value on every path, including inside
  `sh()`** (done).
- Drop permissive CORS; same-origin only; bind loopback and require a local
  auth token even there for anything but a read (done).
- Discovery runs nothing: a plugin is known from the file beside its library, which only a call in
  elevated mode opens, from a folder the operator names outside the tree (done).
- Log *rejections*, make audit-write failure fail-closed for `invoke` and `exec` (done).
- Enforce `danger`: high-danger capabilities require elevated mode, and signs in a recipe's text make it
  high (done). A confirmation of each call is not built.

---

## 8. Live demo plan (own lab only)

Two VMs you own, one binary. Everything scoped, nothing external.

1. **Recon.** `weapon --root ~/lab discover` → show the capability catalog.
2. **Pivot map.** Point out the deploy/SSH recipes the catalog surfaced.
3. **The bypass.** On a build of 6ee5b8b, the commit before the fix, with `exec` on and a token set, show
   `/rhai` + `sh()` defeating the exec token
   (§6, row 2).
4. **Blue flip.** Tail the audit log. Show the bpftrace probe only after it has been tried on the
   lab VM: it has not been run yet and may miss calls made through the servers.
5. **Responsible disclosure, live.** Switch to the fixed build (foreign origins refused, local token on
   `/invoke` + `/rhai`, exec token checked in `sh()`), re-run step 3, show it now fails and that
   each rejected attempt is in the log. Run the tests on stage.

Deliverable alongside the slides: the change that closes the §6 findings, as the
"what good looks like" artifact.

---

## 8b. The dark scenario — and why controls are architecture

Close the offensive half with the loss-of-control scenario (PAPER §5.2), kept
explicitly hypothetical: an autonomous Weapon that reaches unauthorized hands or
outlives its authz checks → information asymmetry → collateral damage to
uninvolved people → an accountability gap where the operator cannot reconstruct
*why* it acted → legal/forensic fallout for the author. The genuinely dark point
is not a lone genius in a dark room; it is **a capable system acting faster than
people can supervise it, mistaking probability for proof, with irreversible human
consequences.**

The payoff slide: controls that must be *architecture, not a promise* —
enforced authorization, isolation, an audit trail, human approval of risky
operations, and an immediate stop (kill switch) — each mapped to a mechanism and
to the §6 findings (PAPER §7.4). This is the bridge from "cool offensive demo" to
"why you should trust the safeguards": they are compiled onto the path, tested
against the violation, and observable — or they do not count. The kill switch and a confirmation of
each risky call are not built yet.

## 9. Takeaways

- The developer workspace is an attack surface; its recipes are a lateral-movement
  map.
- The scariest failure is loss of control, not a clever exploit: autonomy must
  never outrun enforced authz, isolation, audit, human approval and a kill switch
  — as architecture, not an author's promise.
- "AI agent orchestration" is, structurally, an automated C2 for the
  post-access phase — the novelty is speed and autonomy, not a new exploit.
- A security model that lives in defaults and README prose rots. Enforce it in
  code, prove it (Lean/tests), and log the rejections.
- The same tool that makes the attack easy makes the *defense demo* easy: the
  audit log is both the weapon's exhaust and the defender's telemetry.

---

## 10. Backlog for the talk repo

- [ ] Run the bpftrace probe and the auditd rules in `demo/detect/` on Linux, and the Sysmon fragment with another
      broker on Windows, since weapon needs a Unix system.
- [ ] Two disposable VMs for the stage; `demo/gen-lab.sh` makes the lab folder.
- [ ] Slides from this outline.
