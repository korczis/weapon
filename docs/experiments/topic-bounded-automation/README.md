# One event against all limits: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [bounded-automation](../../../site/i18n/topics/bounded-automation.toml):

- how many firings the bound on the depth alone allows from one event;
- how many run and how many are refused when the rate holds as well, by how long a firing takes;
- the time of a firing from which the rate refuses nothing.

```sh
node docs/experiments/topic-bounded-automation/run.mjs
```

The handler is invented: it takes every event and emits as many as it may. The script does not run weapon and
assumes that a refused event takes no time.
It puts its rule to the cases `guard` of [lab-vectors.json](../../../tests/lab-vectors.json), which the Rust
tests answer as well.

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
