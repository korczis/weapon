# One contract: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic
[capability-contract](../../../site/i18n/topics/capability-contract.toml): in how many combinations of the
facts behind a call it begins, how many more begin when one of the seven checks is left out, what a new
surface breaks that forgets both of its own, and in how many places the checks stand.

```sh
node docs/experiments/topic-capability-contract/run.mjs
```

The script imitates the rules of weapon and does not run it. It counts combinations. It does not say how
often one of them occurs. It looks for each number in the English and the Czech text of the paper and exits
with 1 when one is missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
