# Nine changes of one log: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [audit-log](../../../site/i18n/topics/audit-log.toml):

- a log of twenty lines is made, each with its number and the SHA-256 of the line before it;
- it is changed in nine ways, from one edited line to a log that is written anew;
- three readers look at each: one has the chain alone, one a hash of the last line, one what a witness signed.

```sh
node docs/experiments/topic-audit-log/run.mjs
```

The log is invented. The rules are those of [chain.rs](../../../crates/weapon-core/src/chain.rs), written a second
time, and the script does not run weapon. What weapon itself finds is measured in
[invocation-log](../invocation-log/README.md).

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
