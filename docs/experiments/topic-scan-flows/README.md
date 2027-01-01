# A flow and two scans in succession: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [scan-flows](../../../site/i18n/topics/scan-flows.toml):

- when the first and the last host found have been looked at, in three ranges;
- how many hosts are looked at within ten minutes;
- that twice the longer part is never less than both parts together.

```sh
node docs/experiments/topic-scan-flows/run.mjs
```

The ranges are invented and nothing is sent. Time is probes divided by the rate. Each step of the flow has half of
it, and an idle second step takes the hosts that wait, at most 256, as
[flow.rs](../../../crates/weapon-flow/src/flow.rs) does. The script does not run weapon.

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
