# A detection lab: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the application
[detection-engineering-lab](../../../site/i18n/applications/detection-engineering-lab.toml) in three parts:

- the false alarm rate of a broad rule, weighted from the lab's mixture of ordinary work to that of a
  network, with an interval for the class that nobody played, and the share of its alerts that are real;
- what a rule without a false alarm guarantees, how many quiet steps it would need at three shares of
  hostile starts, and what remains when the steps are repetitions of a few scripts;
- three cases in which the lab misleads or gives no answer: paired steps, the best of twenty rules, and
  hostile steps that left no event.

```sh
node docs/experiments/application-detection-engineering-lab/run.mjs
```

The lab, the network, the rates and the shares are invented. They describe no company and are no estimate
of any rule in this repository. The script reads the paper, looks for each number in the English and the
Czech text, and exits with 1 when one is missing. It does not run weapon.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
