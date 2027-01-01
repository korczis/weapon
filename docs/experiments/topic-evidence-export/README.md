# Export of a case: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [evidence-export](../../../site/i18n/topics/evidence-export.toml) in three parts:

- what three recipients find in one export after seven changes, with real SHA-256 hashes and Ed25519 signatures;
- how many lines of a journal no signature protects yet, by the distance between two signatures;
- the chance that every witness signs a false past, when their failures have a common cause in none, a tenth
  or a half of the cases. A fixed sequence of draws is compared with the equation.

```sh
node docs/experiments/topic-evidence-export/run.mjs
```

The case, the changes and the probabilities are invented; they describe no client. The script is a second
implementation of the rules and does not run weapon. The same changes are put to `weapon-verify` by
[its tests](../../../crates/weapon-verify/tests/verify.rs). The script looks for each number in the English and the
Czech text of the paper and exits with 1 when one is missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
