# Rhai pipelines: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [rhai-pipelines](../../../site/i18n/topics/rhai-pipelines.toml): how long
after its bound of time a script ends when it starts one program after another and the last one is waited
for. The exact count goes second by second over every course of the programs, and the equation is compared
with it for runs that are long.

```sh
node docs/experiments/topic-rhai-pipelines/run.mjs
```

The durations of the programs are invented; nobody measured how long recipes take. The script does not run
weapon. It looks for each number in the English and the Czech text of the paper and exits with 1 when one is
missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
