# What a join of radio and network is worth: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [weak-evidence](../../../site/i18n/topics/weak-evidence.toml):

- how often an unrelated device of the same maker is heard within the window by chance;
- the share of joins that are right, in surroundings with few and with many such devices;
- the score of one pair when it is asked with different windows.

```sh
node docs/experiments/topic-weak-evidence/run.mjs
```

The building and the odds are invented. Strangers are heard at random moments, and a fixed sequence of draws is
compared with the equation. The script does not run weapon.
It puts its rule to the cases `correlate` of [lab-vectors.json](../../../tests/lab-vectors.json), which the Rust
tests answer as well.

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
