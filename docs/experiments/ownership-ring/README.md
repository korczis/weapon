# Ownership ring: a constructed company, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper
[operation-paper-trail](../../../site/i18n/use-cases/operation-paper-trail.toml) in exact fractions:
direct shares, chains that pass each firm once, effective shares solved as equations, the votes that
follow a majority, and the states of the claims about the company.

```sh
node docs/experiments/ownership-ring/run.mjs
```

The company is invented; its firms and people are letters. The script reads the paper, looks for each
number in the English and the Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
