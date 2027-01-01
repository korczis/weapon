# Missing a finding in silence: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [scan-console](../../../site/i18n/topics/scan-console.toml):

- that a reader who is cut off at any page hears each event once or has it counted as forgotten;
- in how many histories a scanner that is started again loses a finding, and how many of them weapon does not tell;
- how much a scanner has forgotten when a reader comes back after a while.

```sh
node docs/experiments/topic-scan-console/run.mjs
```

All histories up to a length are tried. The script does not run weapon. It follows `page` and `end` in
[jobs.rs](../../../crates/weapon-core/src/jobs.rs).

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
