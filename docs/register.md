# Editorial register

*[Česky](register.cs.md)*

The voice every weapon surface is written in: the site, `PAPER.md`, the READMEs, the
use-cases and the applications. It binds every text, but no program checks it: a reviewer does. A line that breaks it is a defect. It exists because the reader is not a hobbyist. They are an
operator, a responder, a defender or an assurance reviewer, often arriving from a bad day — a
breach, ransomware, extortion, a compromised internal system — and they can tell in one sentence
whether the author has stood where they stand. Gravity is the credibility signal. We earn it by
naming the failure and proving the control, never by adjectives.

## The through-line

**Name the failure. Prove the control. State the limit.** Every claim on every surface is one of
those three moves. A claim that is none of them is cut.

## Rules

1. **State the mechanism, not the mood.** What it does and what it refuses — not "powerful",
   "robust", "enterprise-grade", "comprehensive". A claim with a Lean file path behind it
   outranks ten adjectives.
2. **Name the failure plainly.** breach, compromise, bypass, blast radius, lateral movement,
   dwell time, exfiltration, confused deputy. Not "incident", "situation", "challenge",
   "journey". The true name reads hard, and that is the point.
3. **Prove or qualify — never assert bare.** Every security claim is either linked to its proof,
   test or source, or marked plainly as not yet done ("in progress", "tracked", "tested, not
   proven"). An honest "not yet" is more credible than a confident "yes". This is the
   paper's own method (§6, §7.4); it is the house style everywhere.
4. **State the limit beside the claim.** A refused `exec` is logged; a `list` that succeeds is not.
   A request that is more than a read needs the local token; a process of the same user can read it.
   On the remote `/rhai` and live-editor surface the `sh()` token is compared by value, tested in the
   doors lab but not Lean-proven. Federation calls a neighbour's tools live; it does not yet re-expose them as
   weapon's own invocable capabilities. Say so in the same breath as the capability, not in a footnote.
5. **Short declaratives, verb first.** "Discovery parses your files. It runs none of them." One idea per
   sentence. The period does the work an exclamation mark pretends to.
6. **Second person for consequence, third for mechanism.** "What an adversary who can read your
   workspace already has" (them) vs. "the permit's single constructor grants only when the check
   has run" (the system). The tool has no feelings; do not narrate them.
7. **Numbers are load-bearing and dated.** "five classes of latent abuse".
   Never "comprehensive". A figure derived from the build is cited; a figure typed by hand is a
   defect. Do not claim a coverage number as reached if the gate has not reached it.
8. **Ethics is a boundary, not an apology.** "Authorized systems only. `exec` ships off and needs a token. A scan you ask weapon for starts only inside the engagement." Flat and final. No hand-wringing paragraph, no disclaimer wall.
9. **Lead with the adversarial reading where it is true.** "Your `justfile` is a pre-authored
   map of lateral movement." Reframe the familiar as the threat. Use it where it is accurate,
   not for effect.
10. **Every hard term links to its page.** egress chokepoint, exec gate, `EgressPermit`, ATT&CK
    T1059. Plain-naming only works when the hard word is one click from its definition.

## Ban list (kill on sight)

- Superlatives and hype: awesome, powerful, robust, magic, effortless, seamless, delightful,
  supercharge, unleash, level up, next-gen, military-grade, enterprise-grade, unstoppable.
- Reassurance theatre: "don't worry", "peace of mind", "simply", "just", "easy", "no setup
  needed", "one click". Minimizing language around security reads as a red flag to this reader.
- Toy framing: a cozy/personal "your dev workspace", friendly tile verbs ("Explore!", "Play",
  "Try", "Discover magic"), mascots, emoji, exclamation marks, gradient hero blobs for their own
  sake, hacker-cosplay (skulls, terminal-green, "pwn").
- Hollywood: the lone-genius hacker, the dramatic countdown. The real adversary model is "a
  capable system that acts faster than people can supervise it and mistakes probability for
  proof" (§5.2). Economics change; the exploit does not.
- Hedge-stacking: "might possibly help you potentially".

## Claims you may not make

These would be fabrication or overclaim. weapon is a capability broker and a research artifact,
not a service.

- A breach-response, containment, decryption, forensic-acquisition or SOC service. weapon does
  **discovery, gated invocation, scans inside an engagement, the comparison of two scans, reactions to
  their events, an audit log,
  calls to joined servers and libraries, runs of a few installed programs such as nmap, and Rhai
  composition**.
  It does **not** acquire evidence, contain, remediate or decrypt. A use-case that touches a live
  incident must say which step weapon does and which it does not.
- A shipped detection/SIEM rule pack. The detections and the ATT&CK map are the paper's content
  and separate files in `demo/detect/`: a method and a demonstration, not a product feature.
- Re-exposing a neighbour's tools as weapon's own first-class invocable capabilities. weapon calls
  a neighbour's tools live (`weapon call`, `weapon react`); it does not yet proxy them through its
  own `invoke` surface.
- That a capability marked `medium` is safe, or that weapon finds every dangerous script. The mark is
  help for the operator, read from the text. `medium` means: no listed sign in a text that weapon could
  follow. That is no proof that it does no harm. Code that weapon does not read is named and not judged,
  so whoever can write a program into the workspace is not stopped by it. The boundaries are the exec
  token, elevated mode and the engagement.
- Authorization of reads, a confirmation of each risky call, an audit log that shows every later change by itself, a kill switch — none of these exists.
  The log is a chain of hashes and shows a rewritten file only against a hash that was kept elsewhere. The self-audit findings
  F1–F5 are closed by tests; the origin rule of F1, the settling of danger in F4 and the rule of the log's chain are also proven, on models. Claim each only
  with its limit from `PAPER.md` §6.
- Invented clients, incidents, quotes, figures, certificates, or any response time or saving that
  nothing in the repository measures.

## Services

The services (`site/i18n/services/`) are work people do under a written mandate; weapon and
prismatic are tools they use for it. The claims above still bind what a page says of the tools.

- A service page names what the client brings, what they receive, the lawful basis and where the
  service ends. `weapon-site data` refuses one that lacks any of them.
- It promises a finding with its source, never an outcome: no "prevented", no "protects", no
  promise that a third party will remove something.
- Private sources, a mailbox or a closed profile, are read only with the consent of their holder.
- A client's words appear only from a real client who agreed to it. A sample quote is an invented
  quote.
- The contact is one address, written once in `site/i18n/site.toml` (`[services.contact]`); every
  page and its JSON-LD read it from there. It promises no reply time.

## The home page

The top of the home page speaks for the people, not for the software (owner, 2026-12-30: "delame
veci, kdyz je pruser, umime, neptame se, nemluvime o tom"). It says that we take the problems
others will not, that we know what to do, that we do not ask and that we do not talk.

- The rule `project.home-page-speaks-for-the-cell` binds it: identity theft, ransomware and
  extortion are named, and the operations stand right below, before the services and the tools.
- It names no tool: no scanner, no radio, no scripts. They stand further down the page. A test
  refuses their names in the title, the lead and the description of the page.
- "We don't ask" is discretion about how the client got there. The signed mandate and the lawful
  basis are always asked for, and the same block says so.
- It names the kinds of trouble that the operations describe, and promises no outcome.

## A worked rewrite

Before: "A CEH & purple-team toolkit for your dev workspace. Safe by default! 🔒"

After: "Your developer workspace is an attack surface. weapon indexes what it finds on it — recipes, binaries and scripts your team wrote — and puts the controls that bound their use on
the execution path: the exec gate and the egress chokepoint, proven in Lean 4 and tested against
their own bypass. 'Safe by default' decays when it lives in prose; here it is in code, and we name what is not done yet."
