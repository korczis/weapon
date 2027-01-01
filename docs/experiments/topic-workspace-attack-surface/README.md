# The workspace as an attack surface: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic
[workspace-attack-surface](../../../site/i18n/topics/workspace-attack-surface.toml): what somebody who runs
code on one laptop can reach through eight recipes, what is left after one or two of them ask for something
that the laptop does not hold, and which pairs close production.

```sh
node docs/experiments/topic-workspace-attack-surface/run.mjs
```

The recipes and the places are invented; no workspace of anybody was examined. The script does not run
weapon and weapon does not calculate such a reach. It looks for each number in the English and the Czech
text of the paper and exits with 1 when one is missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
