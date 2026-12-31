# Supplier vetting: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the service
[supplier-vetting](../../../site/i18n/services/supplier-vetting.toml) in three parts:

- what four checks of one statement are worth in three situations, the certificate and the restore
  together, and the range of the assumed chance in which the restore pays for itself;
- the weighted sums of three suppliers beside the must-pass list, with equal weights and with every
  weight halved or doubled;
- what a repeated reading reports, and a slow decline that it misses.

```sh
node docs/experiments/service-supplier-vetting/run.mjs
```

The suppliers, the probabilities and the costs are invented; they describe no client and no real
supplier. The script reads the paper, looks for each number in the English and the Czech text, and exits
with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
