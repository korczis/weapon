# Two rounds of an exercise and a blind detector: constructed examples, calculated again

*[Česky](README.cs.md)*

Calculates the examples of the paper
[purple-team-exercise](../../../site/i18n/applications/purple-team-exercise.toml):

- twelve agreed steps in two rounds: how many were recorded, raised an alert and were read in time, and how
  the mean time and the median over all steps tell the same change differently;
- how likely a one-sided change is by chance, and what repeats that are not independent do to an interval;
- how many steps a detector that sees nothing is credited with, for three rules that match alerts to steps.

```sh
node docs/experiments/application-purple-team-exercise/run.mjs
```

The steps, times and alerts are invented and describe no company and no team. The script plays no step and
sends nothing. It reads the paper, looks for each number in the English and the Czech text, and exits with 1
when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
