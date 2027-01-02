# Is the rule usable? A constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [purple-team-detection](../../../site/i18n/topics/purple-team-detection.toml):

- how many alerts a day a rule raises, how many are real, and how that changes with each of its numbers;
- how many false alarms it may raise if half of the alerts are to be real;
- what two signals gain by agreeing when they share none, some or all of their mistakes;
- how often a modest rule sees at least one of ten starts.

```sh
node docs/experiments/topic-purple-team-detection/run.mjs
```

All rates are assumed. They are no measurement, and nothing is started. The script also checks that the lab on the
page has the names of the [probe](../../../demo/detect/weapon-lotl.bt).

It looks for each number in the English and the Czech text of the paper and exits with 1 when one is missing.
`numbers.json` lists the numbers it holds for the paper. `--write` renews the list after a change of the example.
