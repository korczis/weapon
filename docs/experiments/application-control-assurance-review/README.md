# A clean sample of an unclean year: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper
[control-assurance-review](../../../site/i18n/applications/control-assurance-review.toml):

- the highest share of releases without approval that fits a sample of the recorded ones, and the same
  share when the releases without a record are counted in;
- the chance that each of four ways of selecting meets twelve deviations, once in a row and once at the
  end of each month;
- how often a fault of two weeks lies between two snapshots of the settings and shows in neither.

```sh
node docs/experiments/application-control-assurance-review/run.mjs
```

The releases are invented and describe no company. Nothing is drawn at random: the script adds the exact
probabilities, so it gives the same result every time. It reads the paper, looks for each number in the
English and the Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
