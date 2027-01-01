# Online presence: a constructed footprint, calculated again

*[Česky](README.cs.md)*

Calculates the two examples of the paper
[online-presence-review](../../../site/i18n/services/online-presence-review.toml): how many people fit what
five pages under one nickname say, for every set of pages that could be removed, and how likely a profile
under a client's name is the client's.

```sh
node docs/experiments/service-online-presence-review/run.mjs
```

The person, the pages and the shares are invented; they describe no client. The script goes through all sets
of pages under three assumptions and looks for the smallest plan that is enough. It reads the paper, looks for
each number in the English and the Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
