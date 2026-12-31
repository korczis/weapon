# Cases: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [cases](../../../site/i18n/topics/cases.toml) in five parts:

- how many combinations of the outcomes of three sources are whole, and in which of them "no record" may
  be said;
- the share of wrong sentences "no record" when a silent source counts as an empty one, by the number of
  sources and the chance of silence, with the equation compared with a sum over all states;
- one case at two reports, its states derived from its lines by the rules of a review;
- the journal of that case after five changes, read with and without a hash noted in a report;
- how well a shared name tells one person from the others in a register.

```sh
node docs/experiments/topic-cases/run.mjs
```

The companies, the people and the probabilities are invented; they describe no client and no real
register. The script imitates the rules of weapon and does not run it. It compares its rule of the hash
with a journal that weapon wrote, the one its tests keep in
[form-1](../../../crates/weapon-cases/tests/form-1/journal.jsonl). It looks for each number in the English
and the Czech text of the paper and exits with 1 when one is missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
