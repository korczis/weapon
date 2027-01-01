# A couple before the wedding: a debt and an empty answer, calculated again

*[Česky](README.cs.md)*

Calculates the two examples of the paper
[premarital-review](../../../site/i18n/services/premarital-review.toml): how much of their joint property a
creditor can reach for a debt that one of the two made before the wedding, and how likely an unknown debt
still is when no source showed one.

```sh
node docs/experiments/service-premarital-review/run.mjs
```

The couple, the debt and the shares are invented; they describe no client. How much a register really shows
is not published. The script reads the paper, looks for each number in the English and the Czech text, and
exits with 1 when one is missing. It does not run weapon and asks no register.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
