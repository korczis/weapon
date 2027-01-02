# The command line: what wins, and what a caller gets back

*[Česky](README.cs.md)*

Evidence for the topic [command-line](../../../site/i18n/topics/command-line.toml).

It starts the built weapon in an empty folder of its own, without the `WEAPON_` variables of whoever runs it, and
measures two things:

- which source of a setting is followed when the configuration file, a variable and an option disagree: for the
  directory in all seven combinations, and for the switches `elevated` and `exec` with three values in the file and
  three in the environment;
- what a caller receives in each kind of ending: the exit code, and whether standard output and standard error held
  nothing, one JSON value or other text. In two cases the reader closes the pipe before the answer comes.

```sh
node docs/experiments/topic-command-line/run.mjs target/debug/weapon
```

`published.json` is the published result. The script compares with it and exits with 1 when something differs;
`--write` after the program renews it. Two repairs belong to this experiment. Before the
first, a variable with `0` left open what the file had opened, for both switches. Before the second, the two cases
without a reader ended with the code 101 and a message about a panic.

Limits: one path and two switches stand for all settings. The commands `audit` and `drift`, which have exit codes of
their own, are not asked. The recipe that weapon refuses names `git push` and is never started.
