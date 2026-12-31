# Scope gate: exhaustive comparison and planted faults

*[Česky](README.cs.md)*

Evidence for the paper [Proving to a third party that a scan stayed in scope](../../../site/i18n/use-cases/prove-scope-containment.toml).

**What it measures.** `exhaustive.rs` compares the gate in `egress.rs` and `engagement.rs` with a
decision on plain sets of addresses, for every small case over five addresses. `run.mjs` then plants
25 single faults, one at a time, and records whether the unit tests and the comparison detect each.
All of it happens in temporary copies that are removed at the end. The checkout is only read.

**Command**, from the root of the repository:

```sh
node docs/experiments/scope-gate/run.mjs
```

It takes no weapon binary, because it compiles the two source files itself. It needs Node 22, the
Rust toolchain of `rust-toolchain.toml`, and the crates `serde`, `chrono` and `toml` in the local
cargo cache (`cargo fetch` in this repository puts them there). It uses no network.

**Published result.** 54,000 requests, 24,208 denied, 29,792 granted, 6,703,200 plans compared,
187,904 accepted, no disagreement. Of 25 faults the unit tests detect 22 and the comparison 12; one
harmless fault passes both. The script exits 0 only if it obtains these numbers. When a new unit test closes one of the two gaps of the unit tests, the counts change and the paper has to follow.

**Platform.** macOS 26.5.1 on arm64, Rust 1.90.0, Node 22.20; 54 seconds. The result does not depend
on the platform.
