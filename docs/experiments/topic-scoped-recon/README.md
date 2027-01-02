# A target and its slips: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [scoped-recon](../../../site/i18n/topics/scoped-recon.toml) in three parts:

- every slip of one sign in a target (left out, doubled, swapped with the next, another digit, dot or slash in
  its place), sorted by what the gate does with it, for four pairs of a target and an engagement;
- the same slips in the engagement, sorted by what they then allow;
- addresses whose last part has a leading zero, read as decimal and as octal.

```sh
node docs/experiments/topic-scoped-recon/run.mjs
```

All networks are reserved for documentation and nothing is sent. The script reads a target by the rule of
[egress.rs](../../../crates/weapon-core/src/egress.rs), written a second time, and does not run weapon. It puts
that rule to the cases `scope` of [lab-vectors.json](../../../tests/lab-vectors.json), which the Rust tests
answer as well. The counts say what can happen and not how often it does. It looks for each number in the
English and the Czech text of the paper and exits with 1 when one is missing.

`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the
example.
