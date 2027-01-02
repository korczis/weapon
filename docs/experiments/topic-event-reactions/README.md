# Once per key: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [event-reactions](../../../site/i18n/topics/event-reactions.toml):

- how often a handler runs when every port is reported twice, by the number of ports;
- how many of three hundred ports it handles and how many it refuses, by the pace of the scan and its limit;
- what a misspelt field and a value of another type do to the key.

```sh
node docs/experiments/topic-event-reactions/run.mjs
```

The scans are invented and nothing is sent. The script does not run weapon.
It puts its rule to the cases `reactions` of [lab-vectors.json](../../../tests/lab-vectors.json), which the Rust
tests answer as well.

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
