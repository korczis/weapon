# Discovery that only reads: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic
[read-only-discovery](../../../site/i18n/topics/read-only-discovery.toml): how many entries a list loses on
average when folders in different places have one name, for names that are all equally common and for names
of which a few are common. The equation is compared with a count over every way to name a few folders.

```sh
node docs/experiments/topic-read-only-discovery/run.mjs
```

Both distributions of names are invented; nobody measured how folders are called. The script does not run
weapon. It looks for each number in the English and the Czech text of the paper and exits with 1 when one is
missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
