# An empty search of a developer host: a constructed example, calculated again

*[Česky](README.cs.md)*

Calculates the example of the paper
[authorized-compromise-assessment](../../../site/i18n/applications/authorized-compromise-assessment.toml):

- the chance that five sources show an intrusion, by its age, with bounds for any dependence between them;
- what remains of the probability of a compromise after nothing was found, and after one unverified sign;
- the chance of finding one of two compromised hosts among twelve.

```sh
node docs/experiments/application-authorized-compromise-assessment/run.mjs
```

The host, the windows and all chances are invented. They describe no client, no incident and no property of a
tool. The script runs neither weapon nor a scanner. It reads the paper, looks for each number in the English and
the Czech text, and exits with 1 when one is missing.

What it leaves out: an intrusion has one age, a clean host gives no confirmed finding, and the chance of a source
does not change inside its window.

`numbers.json` lists the numbers it holds for the paper, and [the gate of the numbers](../../../scripts/gates/numbers.mjs)
accepts those there and nowhere else. `--write` renews the list after a change of the example.
