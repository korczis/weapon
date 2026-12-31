# Completion interval: a constructed project, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper
[operation-second-opinion](../../../site/i18n/use-cases/operation-second-opinion.toml): the points of
each deliverable, the interval after each pass, the highest upper bound when every weight may be
halved or doubled, the reduced scope, and the correction that shows in one row alone.

```sh
node docs/experiments/completion-interval/run.mjs
```

The project is invented; it describes no client. The script reads the paper, looks for each number in
the English and the Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
