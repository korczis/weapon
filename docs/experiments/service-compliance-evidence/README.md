# Evidence for compliance: a constructed file, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper
[compliance-evidence](../../../site/i18n/services/compliance-evidence.toml): the verdict on each of ten
requirements before and after a second pass, what the undecided ones leave open, how long a removal
near a deadline stays undecided under four schedules of captures, and which alterations of a chained
record show.

```sh
node docs/experiments/service-compliance-evidence/run.mjs
```

The agreement, the companies and the findings are invented. The script reads the paper, looks for each
result in the English and the Czech text, and exits with 1 when one is missing. It chains the entries
with SHA-256 by a number and the hash of the entry before, as weapon does with its log. It does not run
weapon and captures no page.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
