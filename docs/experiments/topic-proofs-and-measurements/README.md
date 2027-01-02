# Which planted faults three judges notice

*[Česky](README.cs.md)*

Evidence for the topic [proofs-and-measurements](../../../site/i18n/topics/proofs-and-measurements.toml).

Each fault changes one place in a copy of [guard.rs](../../../crates/weapon-core/src/guard.rs), and `rustc` builds the copy
with three judges:

- `statements`: what the theorems `firings_bounded` and `chain_bounded` state, asked of the code for every guard with
  three numbers up to 2 and every history of five events;
- `cases`: the cases `guard`, `depth`, `firings` and `chain` of [proof-cases.json](../../../tests/proof-cases.json), which the
  model in Lean answered;
- `units`: the unit tests that stand in the file.

```sh
node docs/experiments/topic-proofs-and-measurements/run.mjs
```

It needs `rustc` and no build of weapon, and only reads the checkout. `published.json` is the published result. The script
compares with it and exits with 1 when something differs; `--write` renews it. It stops when the guard as it is does not
pass all three judges, and when the text that a fault changes is not in the file exactly once.

Limits: the faults were chosen by hand, in one file, by people who know its tests. The statements are asked for small
numbers only, which is no proof. In the copy the code that writes a verdict as JSON is left out.
