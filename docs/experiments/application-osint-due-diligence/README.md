# When two records mean one person: constructed records, weighed again

*[Česky](README.cs.md)*

Calculates the example of the paper
[applications/osint-due-diligence](../../../site/i18n/applications/osint-due-diligence.toml):

- the weight of each feature that two records share, and how many other people a name and a date of birth fit;
- three records read in three ways: every page counted, each feature once, and without copies;
- what an unanswered source could still change;
- a father and a son whom the rule takes for one person.

```sh
node docs/experiments/application-osint-due-diligence/run.mjs
```

The records are invented, and the shares of people with a name, a town or an address were chosen, not
measured. The script reads the paper, looks for each number in the English and the Czech text, and exits with
1 when one is missing. It does not run weapon, which matches no people, and it sends nothing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
