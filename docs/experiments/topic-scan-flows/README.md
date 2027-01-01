# A flow and two scans in succession: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [scan-flows](../../../site/i18n/topics/scan-flows.toml):

- when the first and the last host found have been looked at, in three ranges;
- the same with a wait at the end of each job of the first scanner;
- how many hosts are looked at within ten minutes;
- that the jobs of a flow never have more than the rate together, and that it is done no sooner than both scans.

```sh
node docs/experiments/topic-scan-flows/run.mjs
```

The ranges are invented and nothing is sent. Time is probes divided by the rate, and the wait of ten
seconds is an assumption. The script repeats the rules of [steps.rs](../../../crates/weapon-flow/src/steps.rs) in
JavaScript: a job gets the rate that no other step needs when it starts and takes at least a minute of work. An idle
second step takes the hosts that wait, at most 256, as in [flow.rs](../../../crates/weapon-flow/src/flow.rs). The script does not run weapon.

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
