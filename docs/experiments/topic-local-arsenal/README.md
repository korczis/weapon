# The local arsenal: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the topic [local-arsenal](../../../site/i18n/topics/local-arsenal.toml): how many
opening packets of TCP leave per second when a program limits its connections and the system repeats the
first packet of each that gets no answer. Every packet of a minute is counted and compared with the equation.

```sh
node docs/experiments/topic-local-arsenal/run.mjs
```

The shares of silent ports and the time for which a connection is held are invented, and the waits are those
of RFC 6298; systems may choose others. Nobody measured nmap here, and the script sends nothing. It looks
for each number in the English and the Czech text of the paper and exits with 1 when one is missing.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
