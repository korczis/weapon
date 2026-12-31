# Teaching with repeatable exercises: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the application
[security-research-teaching](../../../site/i18n/applications/security-research-teaching.toml) in two parts:

- the chance that a student without the skill passes a course, for several numbers of lab variants, with
  one lab for the whole module or a new variant for each task; the same for a capable student, for an
  agent and with one watched change;
- a small gate over sixteen addresses ([gate.shared.mjs](gate.shared.mjs)) with eight planted faults, and
  how many of them four sets of tests notice. The script runs the gate, its faults and every request.

```sh
node docs/experiments/application-security-research-teaching/run.mjs
```

The course, its students and the probabilities are invented. The gate is a teaching model and not the
gate of weapon, whose faults are planted by [another experiment](../scope-gate/README.md). The script
reads the paper, looks for each number in the English and the Czech text, and exits with 1 when one is
missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
