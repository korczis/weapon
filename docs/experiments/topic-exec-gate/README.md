# The exec gate: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [exec-gate](../../../site/i18n/topics/exec-gate.toml) in three parts:

- in how many states of the flag, the configured token and the token shown each way to a shell opens;
- the chance that guessing finds a token that was drawn evenly, by its length and its alphabet, for an
  assumed speed and for the limit of wrong attempts, which is read from the source of weapon;
- the most guesses that are needed when the time of a comparison shows each right sign.

```sh
node docs/experiments/topic-exec-gate/run.mjs
```

The speed and the patience of the guesser are invented. The script does not run weapon and guesses nothing. It
puts its rule to the cases `doors` of [lab-vectors.json](../../../tests/lab-vectors.json), which the Rust tests
answer as well. It looks for each number in the English and the Czech text of the paper and exits with 1 when
one is missing.

`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the
example.
