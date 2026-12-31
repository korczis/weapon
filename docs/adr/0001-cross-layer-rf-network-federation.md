---
schema: adr/v1
id: adr-0001
kind: adr
title: "Cross-layer RF↔network recon: weapon federates and correlates, waveglass decodes, algoglyph computes"
status: accepted
date: 2026-12-25
tags:
  - federation
  - correlation
  - rf
  - recon
  - safety
provenance:
  origin: authored
---

# ADR 0001: cross-layer RF↔network recon — weapon federates and correlates, waveglass decodes, algoglyph computes

> **Note, 2026-12-29.** ADR 0003 replaces the transport (HTTP, not stdio) and the list of emitting
> tools. The scope is an operator's file, and weapon does not verify a signature on it. Not built: RF
> bands, the full Observation, ingest from waveglass's schemas, deduplication of frames and the
> correlation gate. A clock error can refuse a join but never widens its window. Since 2026-12-30
> `weapon correlate` and the operation behind it ask for a join; no neighbour feeds one.

- Inputs: the owner's brainstorm of 2026-12-25 ("port Flipper Zero decoders, hook up masscan,
  a bit of genetic algorithms, nmap") and the owner's scoping decision the same day: Flipper /
  sub-GHz / RFID / NFC / IR decoders belong in `waveglass`, not `weapon`. A three-lens synthesis
  (federation architecture, evolutionary algorithms, red-team / paper) produced the boundaries
  below. This decision stands on, and does not restate, `waveglass` ADR 0009 (a device protocol
  is a receive-only Rhai record read by one decoder) and ADR 0002 (the DSP and burst detector
  live in algoglyph).

## Context

`weapon` is today penetration-testing software with a narrow, defensible safety story: it binds
loopback, its discovery is read-only (it parses `justfile`, `Cargo.toml` and scripts), and the
one native / emitting path — arbitrary `exec` — is off by default and gated behind a token, with
the gate proven in Lean4. It does not touch targets.

The brainstorm proposes to grow a capability that no single tool has: query the **physical** attack
surface (radio: gate remotes, badges, sensors) and the **network** attack surface (IP, ports,
services) through one language, one registry and one audit trail, and to **correlate** across them.
That is genuinely novel and genuinely larger in blast radius. It drags three concerns into one
place that must be kept apart:

- RF decoding is signal processing over other people's emissions; it is `waveglass`'s domain and is
  already settled there as receive-only records (ADR 0009).
- Active network scanning (masscan, nmap) is egress, is a write to the target's observable state,
  and is the `exec` path wearing a different hat — it breaks all three of `weapon`'s current claims
  at once.
- Correlation is the dangerous composition: joining an RF identity to a network host is agent-driven
  cross-layer living-off-the-land.

The engine to "port Flipper decoders" already exists in `waveglass` (`protocols/<id>.rhai` compose
`base("modulation/…") + base("coding/…") + base("framing/…")`; EV1527 ships). Porting a protocol is
a new record, not a new engine. This ADR is therefore **not** about decoders; it is about the
federation and correlation layer and the safety envelope around it.

## Decision

### 1. Repository boundaries (one owner per concern)

- **algoglyph** owns compute kernels: DSP / demod / burst detection (ADR 0002), and — new — a
  generic, radio-and-network-agnostic evolutionary engine `algoglyph::evolve` ((μ+λ) / NSGA-II,
  RNG injected, deterministic under a seed) plus a `algoglyph::grammar` domain that consumes it.
  algoglyph knows nothing of radios or networks; fitness is a host-supplied callback.
- **waveglass** owns the RF domain end to end: capture → demod → protocol match → decoded frame,
  the protocol registry (`protocols/`), and the frame schema it publishes. It is receive-only by
  construction (ADR 0009). It exposes decoded frames over its existing HTTP + MCP.
- **weapon** owns network / workspace recon and the **correlation registry**. It **never decodes
  RF** and never parses IQ: the moment it does, the two repositories have duplicated the boundary
  this decision draws. It federates `waveglass`'s MCP exactly as it already federates `masscan`, and
  it runs the cross-layer Rhai pipeline and writes the one audit record.

Flow: `waveglass: IQ/.sub → algoglyph demod → protocol match → decoded frame (JSON)` →
`weapon: ingest frame as a physical-layer Observation` + `weapon: masscan/nmap Observations` →
`weapon: Rhai correlation pipeline → one audit record`.

**Transport and trust.** `weapon` federates waveglass via **static MCP config** — `waveglass mcp`
is a stdio server taking `WAVEGLASS_URL` / `WAVEGLASS_BRIDGE`, so weapon runs it like `masscan`
with no listener. It does **not** reimplement waveglass's UDP 8074 bridge beacon: the beacon
announces an HTTP API port (not an MCP server), is opt-in, unauthenticated, LAN-only and
source-forgeable. For a tool that joins targets, **discovered never means trusted** — at most
"found, operator confirms"; if discovery is wanted at all, point `WAVEGLASS_URL` at a waveglass web
server and use its own `bridges` tool, which already dedups and verifies. NDA: the beacon payload
carries no address or host name, but the listener learns the address and the station `name` may be
private (`WAVEGLASS_STATION`); the URL and name live in ignored local config, are never published,
and are kept out of the audit record's public projection (hashing a short name does not hide it).

### 2. The Observation model (the one real change to weapon's core)

`weapon`'s registry is built for *capabilities* (recipes, binaries, MCP tools), not for *observations*
with units and time. Correlation needs a first-class `Observation`. One timestamp and one `geo` hide
too much (the RF peer's review): time is an interval, geo belongs to the receiver, and the decoder's
own certainty is not the join's.

```
Observation {
  kind: physical | network,
  time: { observed_at, received_at, clock_error_s, start, end, clock_source },  // interval + cross-clock error
  source: { capability_id, bridge_id, run, frame_seq, schema_version, simulated },  // which RADIO, not just which tool
  confidence: 0.0..1.0,             // the JOIN's confidence; shown, never asserted
  coverage?: { band_hz, span },     // what was actually listened to — so "no RF" ≠ absence

  // physical (RF):
  receiver: { driver, station_id, serial_or_pseudonym, antenna, gains, sample_rate, centre_hz },
  receiver_geo?: cell,              // the RECEIVER's cell, never the emitter's
  measured_hz, freq_uncertainty_hz, // separate from the protocol's nominal band_hz
  quality: { snr_db, rows_n_of_m, checksum_present, checksum_passed, overflow, clipping },
  power_dbfs?,                      // dBFS, NOT dBm; never derive distance or geo from it
  protocol: { id, revision },
  fields{},                         // units/kinds + personal-field flag from server/kinds.json

  // network:
  ip, port, service, banner, vendor?, model?
}
```

- **Time carries both clocks and their error.** `observed_at` is the radio machine's wall clock
  (waveglass stamps `time.time()`, with no sync check and a monotonic expiry not comparable across
  machines); `received_at` is weapon's clock; `clock_error_s` is bounded by `received_at −
  observed_at` (offset + latency). Join on interval overlap widened by both errors, never on
  equality; **refuse a time join when `observed_at` is unknown** (a `.sub`/IQ replay) or the error
  exceeds the window.
- **Provenance keys on the radio, not the tool.** `source` carries `bridge_id` (random per process
  unless `WAVEGLASS_BRIDGE_ID` is set — require a configured id for anything persisted), `run`,
  `frame_seq` and `schema_version`. `bridge_id` is self-asserted: a label, not an authenticated
  identity, and waveglass has no per-bridge key, so the audit record records origin as *asserted*,
  never *proven*. Dedup the same frame arriving over two paths by `(bridge_id, frame_seq,
  observed_at)`, or one emission counts as two confirmations. Carry `simulated` through and **refuse
  sim-to-real joins**.
- **Decode quality is kept apart from `confidence`.** `quality` (SNR, row agreement, checksum) is
  how sure the *decode* is; `confidence` is how sure the *join* is — not the same number.
- **Receiver identity keys on station + serial**, because generic-dongle serials are not unique.
- **Power is dBFS, not dBm**, is not comparable across gain/antenna/dongle (the RF peer measured a
  ~20 dB noise-floor shift from an antenna change at one gain), and yields no distance or geo.

Ingest of physical Observations is **schema-driven from waveglass's published `*.schema.json`**;
`weapon` must not hard-code a frame shape, or every new protocol breaks it.

### 3. The correlation contract (join on identity-through-device, scored against chance)

The join is almost never `raw_code == ip`. It is a device identity resolved from both sides:
`join_on: [vendor, model, time_window, receiver_geo]`. Example: an EM4100 badge id infers a
reader/panel vendor; an nmap banner infers a door-controller vendor/model; the correlation asserts
"these belong to one access system", with a confidence, never a certainty. Weak evidence is treated
as weak, by rule:

- **Score every join against the chance rate.** 433 MHz sensors repeat periodically and scans run
  long, so time coincidences are common; a join's confidence is its lift over coincidence, not a
  flat weight.
- **`vendor` + a single `time_window` is capped at low confidence.** A high-confidence join needs
  repeated co-occurrence or an identity key, never one timed coincidence.
- **Time joins on interval overlap**, each interval widened by both clocks' error; a join is
  refused when the error exceeds the window or `observed_at` is unknown. Time proximity can only
  **lower** confidence, never raise it alone — a sensor that transmits every minute matches almost
  any scan. `geo_cell` is not in waveglass frames; it is operator-supplied or absent.
- The pipeline **shows confidence and provenance for every join** and invents no link it cannot
  source.

### 4. Gates (fail-closed)

The existing `exec` gate is the template, but a decision function is not an enforcement: the packet
leaves from `masscan` (a federated external process), not from Lean-checked code, so a gate that is
only a checked predicate is advisory. The structural guarantee comes first; the proof is about the
predicate inside it.

- **Egress chokepoint (no ambient authority) — structural, proved like TX-absence.** Every emitting
  path (masscan, nmap, raw sockets) is reachable ONLY through the scope gate: one typed chokepoint,
  and no capability to emit exists outside it. This is what makes scope-binding real rather than a
  checklist; without it every gate below is advisory. It carries a **negative test**, not only the
  Lean lemma: a static (grep/AST) check that the emit capability's only constructor sits behind the
  scope check, and a runtime test that an un-tokened emit path refuses — proven against the build it
  must refuse (the negative-auth discipline), or the gate silently rots.
- **Scope-binding gate.** No emitting capability runs without a non-expired, signed scope token
  enumerating permitted IP ranges and RF bands. The check runs on the **resolved** targets (the
  actual argv), never the requested ones — closing the confused-deputy hole where a correlation
  infers an IP from an RF frame and that observed datum then drives egress. The token is bound to
  the request (nonce) so it cannot be replayed, and the trust root is explicit: who signs, where the
  key lives, how revocation and the expiry clock work. Lean-provable: the lemma `request ⊆ token ⇒
  permit` with totality. NOT claimed: that no packet ever leaves out of scope — Lean cannot prove
  the I/O layer calls the decision, that masscan honours its argv, or the absence of TOCTOU.
  End-to-end containment rests on the chokepoint (type level), exactly as TX-absence does.
- **Rate / deadline budget gate.** A token carries a packet-rate ceiling and a deadline, not only a
  spatial scope: a /8 "in scope" at masscan line rate is a DoS. Spatial scope ≠ safe. (The fleet's
  own resource-budget / deadline doctrine; the masscan dangerous-class security model.)
- **Correlation gate.** An RF↔network join is refused unless both domains lie inside one scope.
  Lean-provable: a set-containment lemma. A join never emits by itself (see §5).
- **Provenance gate.** Every Observation is immutably tagged with its source and time; the audit log
  stays append-only. (Append-only invariant provable; capture provenance operational.)
- **TX-refusal.** No waveglass code path requests transmit; a gate refuses TX symbols and modes.
  This is NOT "no TX compiles in by construction" for waveglass as a whole: its default driver is
  HackRF, which transmits, and libhackrf / SoapySDR carry TX code in the same process (RF peer's
  reading of `radio.py` and `src/usb.js` — RX-only streams today, but TX is one constant away). Lean
  proves the refusal over the capability TYPE, not over the linked driver or firmware. For a hard
  TX-absence claim, a joint RF↔network scope is bound to RX-only hardware (e.g. RTL2832U) and that
  hardware is recorded in `receiver{}`.

**Ownership attestation is distinct from the scope token.** Legal authorization — the operator
attests they own or are cleared for these IP ranges and RF bands — is a separate human attestation,
not the per-run signed scope token. The run token says "permitted for this run"; the attestation
says "lawful to do at all". Both are required; neither substitutes for the other.

### 5. Out of scope, deliberately and permanently

- **RF transmit / replay / jamming** — the step from observation to forgery (rolling-code replay,
  de-auth). No waveglass code path requests TX; where the driver can physically transmit (HackRF,
  SoapySDR) a gate refuses TX symbols/modes, and a hard-absence claim binds the run to RX-only
  hardware (see §4 TX-refusal, reinforcing waveglass ADR 0009).
- **Active exploitation** after recon. `weapon` stops at "here is the surface."
- **Closed-loop correlation → scan autotargeting in the shipped binary.** Correlation output feeding
  a scan without a FRESH human-signed scope token on the resolved target is the autonomous
  cross-layer living-off-the-land the weapon CEH catalog flags as dangerous (AI-agent-hijacking /
  autonomous-agent-abuse). `correlate → scan` stays human-gated, attested and offline-demo'd. A
  general RF-identity→network-target engine that auto-scans inferred hosts is the one thing that
  would cross a line to ship.
- **Un-provenanced passive RF feeding correlation.** Passive RF is confined to signals the operator
  attests they own or are cleared to receive; a capture without provenance cannot be joined to a
  network target. (Decoding a neighbour's key fob or tyre sensor is interception — waveglass ADR
  0009 already refuses sensors that follow people.)
- **Genetic optimisation of scan strategy against a hand-built detection model.** The stealth axis
  has no ground truth without a real detector in the loop; evolving against one's own assumptions is
  theatre. Permitted only lab-only with a real IDS (e.g. Suricata) scoring the traffic as fitness;
  otherwise not claimed.

## Alternatives rejected

- **weapon grows its own RF decoder.** Rejected: duplicates waveglass's engine and the boundary the
  owner drew; collapses the one-owner-per-concern rule.
- **A single merged "weapon+radio" binary.** Rejected: fuses the receive-only RF safety story with
  the active-scan egress story into one blast radius, and makes the gates un-auditable.
- **Genetics on scan tuning as a headline feature.** Rejected as headline; the real evolutionary
  contribution is grammar induction over *unknown* RF captures (MDL + checksum-closes + field-
  stability fitness), which lives in algoglyph/waveglass, not on the network side.
- **Correlation without a confidence/provenance requirement.** Rejected: weak vendor/time joins
  asserted as fact are exactly the "invented a 404" failure the fleet already learned to refuse.

## Consequences

- `weapon`'s public safety claim must be re-narrowed and re-defended: from "safe because it never
  emits" to "every emitting capability is inert until an operator binds a scope token that is
  cryptographically checked before a single packet leaves, and no RF↔network join exists without a
  joint attestation." PAPER.md must carry this reframing, the dark scenario, and — as responsible
  disclosure — the blue-team joint signature (an RF SDR on a segment that then originates a narrow
  scan at a single IoT controller).
- `weapon` gains an Observation kind, time as a first-class join dimension, and schema-driven
  ingest; the federation plumbing itself is already there.
- The schema-driven ingest (§2) needs a schema that does not yet exist: waveglass publishes beacon,
  band, driver, protocol and remote-radio schemas, but not one for the `devices` MCP result — that
  contract is authored in waveglass first. waveglass's `devices` tool deliberately never returns a
  device's address, which caps join precision by design; the ADR keeps it that way.
- `waveglass` gains new `protocols/*.rhai` records as needed (Princeton, CAME, EM4100 via a
  `coding/manchester` base); KeeLoq / NFC-crypto need a native kernel and stay receive-only.
- `algoglyph` gains `evolve` and `grammar` kernels, seeded and tested by invariant (recover a known
  CRC poly / grammar from synthetic ground-truth frames), not by exact genome.
- The smallest slice that proves the whole contract, synthetic and offline: a seeded EV1527 frame
  from waveglass's `sim` → decoded JSON → weapon ingests it as a physical Observation → one Rhai
  pipeline joins it with a static synthetic masscan result on `vendor + time_window` → one audit
  record spanning both layers. No radio, no network, no TX. **Plus a negative fixture**: an
  unrelated periodic sensor whose window overlaps the scan must NOT join above the low-confidence
  cap — the test that proves the chance-rate rule bites. This end-to-end test stays offline by rule
  (no radio, no network, no TX); the day it needs a real interface to pass, the chokepoint has
  regressed.

## Review log

Multi-AI mesh review, 2026-12-25 (owner practice: consult the others before ratifying).

- **Security / pen-test peer — folded in.** Gate set strengthened: added the **egress chokepoint**
  (structural, no ambient authority) and the **rate / deadline budget** gate; the scope check now
  runs on **resolved** targets (confused-deputy closure); **ownership attestation** separated from
  the per-run scope token; token bound to the request (nonce) with an explicit trust root; the
  "Lean-provable" claim narrowed to the decision function (end-to-end containment rests on the
  chokepoint). Added the closed-loop autotargeting prohibition to §5. **Ratification is blocked
  until the egress chokepoint and the confused-deputy closure are in the gate set.**
- **RF / SDR peer — folded in** (read waveglass `radio.py`, `src/usb.js`). Observation envelope
  enriched: time as an interval with clock source/uncertainty, a `receiver{}` block, measured vs
  nominal frequency with uncertainty, decode `quality` kept apart from join `confidence`, power in
  dBFS, `receiver_geo`, `coverage`. Correlation scored against the chance rate with a low-confidence
  cap on `vendor` + a single `time_window`. **TX-absence corrected to TX-refusal** — HackRF (the
  default driver) can transmit, so the hard claim needs RX-only hardware recorded in `receiver{}`.
  Negative fixture added to the smallest slice.
- **Federation / discovery peer — folded in** (read waveglass `discovery.py`, `gateway.py`,
  `bridge-beacon.schema.json`, `radio.py`). Transport pinned to **static MCP config** (`waveglass
  mcp` stdio); the UDP 8074 beacon rejected as untrusted and forgeable (**discovered ≠ trusted**).
  Observation time split into `observed_at` / `received_at` / `clock_error_s`, with time joins
  refused on unknown time or over-wide error and able only to lower confidence. Provenance keyed on
  `bridge_id` — self-asserted label, not an authenticated identity (no origin claim; no per-bridge
  key in waveglass) — deduped by `(bridge_id, frame_seq, observed_at)`, sim-to-real joins refused.
  NDA note added on the beacon URL / station name. Flagged that the `devices` result schema must be
  authored in waveglass before ingest is real.
- **Security peer follow-up — folded in.** The egress chokepoint carries a static + runtime negative
  test proven against the build it must refuse; the EV1527-sim → static-masscan slice stays offline
  as the chokepoint's regression guard.
