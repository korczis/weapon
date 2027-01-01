# Due diligence: a constructed company, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper [services/due-diligence](../../../site/i18n/services/due-diligence.toml)
in exact fractions: which ownership entries pass the tests of origin and age, between which bounds the
share of a person then lies, what one more document would decide, at which limit of age a verdict turns,
and a sale that the rules cannot see.

```sh
node docs/experiments/service-due-diligence/run.mjs
```

The company is invented; its firms and people are letters. The script reads the paper, looks for each
number in the English and the Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
