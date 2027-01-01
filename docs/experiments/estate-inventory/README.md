# Estate inventory: a constructed estate, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper
[operation-last-ledger](../../../site/i18n/use-cases/operation-last-ledger.toml): what the heirs see
after each step, the coverage of assets and debts, and what creditors can demand from one heir with
and without the reservation of inventory.

```sh
node docs/experiments/estate-inventory/run.mjs
```

The estate is invented. The script reads the paper, looks for each number in the English and the
Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
