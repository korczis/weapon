# What two lists missed, and two scans: constructed examples, calculated again

*[Česky](README.cs.md)*

Calculates the examples of the paper
[external-attack-surface](../../../site/i18n/services/external-attack-surface.toml):

- the estimate of all addresses from the overlap of two lists, for several assumed odds ratios, for each
  kind of machine alone, and for lists that break the assumptions;
- the difference of two scans, once plainly and once with the ports that gave no answer set apart.

```sh
node docs/experiments/service-external-attack-surface/run.mjs
```

The organisation and the scans are invented. They describe no client and no real network. The script reads
the paper, looks for each number in the English and the Czech text, and exits with 1 when one is missing. It
does not run weapon and sends nothing: the rule it applies to the ports is the one `weapon compare` follows,
written again.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
