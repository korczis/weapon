# Weaponizing the Dev Workspace

**A case study of `weapon`: how a "developer convenience" tool becomes a
post-exploitation / living-off-the-land platform — and how to defend against it.**

> Talk outline for CEH coursework / a DEFCON-style session.
> Scope: research and demonstration on the presenter's **own machines and an
> authorized lab**. Nothing here targets a person or a system you do not own or
> are not explicitly authorized to test. Every ATT&CK reference is at the level
> of technique, for detection and defense.

---

## 0. TL;DR for the program committee

`weapon` is a small, pure-Rust tool that indexes every runnable capability in a
developer's workspace (`just` recipes, Cargo binaries, scripts, federated MCP
servers) and re-exposes them over MCP, an OpenAPI/Swagger API and a CLI, composed
with Rhai pipelines. It was built as a *convenience* layer for an AI agent.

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
                   audit log (JSONL)        ── every invoke + exec
                        ╎
                        ╌╌▶ federated MCP (majordomus, algoglyph, …)
```

**Capability kinds:** `JustRecipe`, `CargoBin`, `Script`, `RhaiPipeline`,
`Plugin` (native `.so`/`.dll`/`.dylib` via a stable C ABI), `McpServer` (federated,
informational), `Exec` (raw shell).

**Modes (the whole security model in three booleans):**

| Mode | Default | Meaning |
| --- | --- | --- |
| `introspect` | on | discover, list, describe; read-only, refused when off |
| `orchestrate` | on | run discovered capabilities + Rhai pipelines |
| `exec` | **off** | arbitrary shell; also requires a non-empty token |

A fourth switch came out of the audit in §6: `elevated` (off) permits capabilities marked `High`,
today those of native plugins.

The exec gate (`execAllowed = modes.exec && token != ""`) is the one invariant
proven in Lean4 and unit-tested in `config.rs`.

---

## 4. Offensive framing — mapped to MITRE ATT&CK (technique level)

The demo stays in the authorized lab; this table is for the **detection
engineering** half of the talk.

| ATT&CK | Technique | How the pattern manifests here |
| --- | --- | --- |
| TA0007 Discovery | T1083 File/Dir Discovery | `discover` walks the dev tree |
| | T1057 Process / T1518 Software Discovery | capability registry = installed-tooling inventory |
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
5. **Impact** (only if `exec` is on, or via the `sh()` bypass in §6): secret
   exfiltration, production access, build sabotage — cascading from one host.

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

Say the limits aloud: recipes are still all `Medium`, whatever they do; a successful read leaves no
line; a process of the same user can read the local token; the fixes are tested, not Lean-proven.

Lesson for the audience: a security model expressed as *defaults and prose*
decays; it has to be *enforced and tested*, or the next contributor re-opens the
door. (We show the attack fail on the fixed tree — see §8.)

---

## 7. Blue team: detection & mitigation

**Detect**
- Baseline the dev tool-chain; alert on `just`/`cargo`/script execution whose
  **parent is a network listener or an MCP/stdio broker**, not a shell/IDE.
- Treat the audit JSONL as telemetry: ship it, alert on `exec`, on runs of
  `refused`, on invokes outside working hours. A `discover` that succeeds writes no line.
- Credential-access canaries: a fake deploy token in a recipe that pages on use.
- Egress: an unexpected local listener answering MCP/HTTP on a dev box.

**Mitigate (the "safe by default" that actually holds)**
- `exec` off + token out-of-band; **the token enforced by value on every path, including inside
  `sh()`** (done).
- Drop permissive CORS; same-origin only; bind loopback and require a local
  auth token even there for anything but a read (done).
- Discovery runs nothing of the scanned tree: a plugin is loaded only from a folder the
  operator names outside it (done).
- Log *rejections*, make audit-write failure fail-closed for `invoke` and `exec` (done).
- Enforce `danger`: high-danger capabilities require elevated mode (done). A confirmation of each
  call and a level that reflects what a recipe does are not built.

---

## 8. Live demo plan (own lab only)

Two VMs you own, one static binary. Everything scoped, nothing external.

1. **Recon.** `weapon --root ~/lab discover` → show the capability catalog.
2. **Pivot map.** Point out the deploy/SSH recipes the catalog surfaced.
3. **The bypass.** On a build from before the fix, show `/rhai` + `sh()` defeating the exec token
   (§6, row 2).
4. **Blue flip.** Tail the audit log + a Sysmon/eBPF rule catching the LOTL
   parent-process anomaly.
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

The payoff slide: five controls that must be *architecture, not a promise* —
enforced authorization, isolation, an audit trail, human approval of risky
operations, and an immediate stop (kill switch) — each mapped to a mechanism and
to the §6 findings (PAPER §7.4). This is the bridge from "cool offensive demo" to
"why you should trust the safeguards": they are compiled onto the path, tested
against the violation, and observable — or they do not count.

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

- [ ] Fix the §6 findings with tests (the disclosure PR).
- [ ] `THREAT_MODEL.md` extracted from §4–§5.
- [ ] Sysmon + eBPF detection rules for the LOTL parent-process pattern.
- [ ] Lab provisioning script (two disposable VMs, synthetic recipes — no real
      credentials, no real hosts).
- [ ] Slides from this outline.
