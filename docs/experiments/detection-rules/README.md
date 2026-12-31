# Detection rules over a recorded run

*[Česky](README.cs.md)*

Evaluates the two detections of [`demo/detect`](../../../demo/detect/README.md) that the demo can run,
[`parent-name`](../../../demo/detect/parent-name.rhai) and
[`refused-calls`](../../../demo/detect/refused-calls.rhai), over two recorded runs of the
[synthetic lab](../../../demo/gen-lab.sh). The papers
[map-activity-to-attack](../../../site/i18n/use-cases/map-activity-to-attack.toml),
[derive-detections-from-recon](../../../site/i18n/use-cases/derive-detections-from-recon.toml) and
[purple-flip](../../../site/i18n/use-cases/purple-flip.toml) rest on its result.

```sh
node docs/experiments/detection-rules/run.mjs target/debug/weapon
```

A run is a list of [steps](../../../demo/rules/record.mjs): one run belongs to a simulated intruder, the
other to ordinary work. For each step the recording holds the lines weapon added to its audit log and
the lab's own record of what was started and by which parent. weapon does not write the second one. The
rules get the events without the step or its purpose; [a script in Rhai](../../../demo/rules/evaluate.rhai),
run by weapon, then compares what they reported with the steps.

| Step | Who | `parent-name` | `refused-calls` |
|---|---|---|---|
| Discovery | simulated intruder | not covered | not covered |
| Listing | simulated intruder | not covered | not covered |
| Recon pipeline | simulated intruder | not covered | not covered |
| Recipes through weapon | simulated intruder | seen | missed |
| The same recipes typed | simulated intruder | missed | not covered |
| Six refused requests | simulated intruder | not covered | seen |
| Developer types the recipes | ordinary work | quiet | not covered |
| Developer runs them through weapon | ordinary work | false alarm | quiet |
| Hook script starts a recipe | ordinary work | false alarm | not covered |
| Two names mistyped | ordinary work | false alarm | quiet |
| Script retries a missing recipe | ordinary work | not covered | false alarm |

"Not covered" means that the rule is not meant for the technique of the step, or that the step left
nothing in what the rule reads. The first three steps are covered by no rule, and they are gaps. The
recipes typed at a terminal are covered, and no rule saw them.

**The threshold.** `refused-calls` reports a refused request when at least three of the last ten
requests of its caller were refused. Both numbers are inputs. With one or two it raises a false alarm
in two ordinary steps, from three to five in one, and with six in none. With seven it misses the
simulated intruder, who asks six times. So six divides these two runs, because we chose how often each
side is refused. That says nothing about the threshold for a real log.

**The paired run.** Four steps start the same four recipes, each in a terminal, and differ in the caller
and the purpose. `parent-name` gives one answer for each caller: it reports weapon and keeps still for the
shell, whoever is meant to be behind it. It separates callers and not intentions, as
[the measurement of fifteen callers](../parent-process/README.md) found.

## What this does not show

- The lab is synthetic, and the same authors wrote the steps, the ordinary work and the rules. The
  counts are of these steps. They are no rate of detection or of false alarms.
- The parent is read by the recipe itself with `ps`, which names the program. The
  [probe for Linux](../../../demo/detect/weapon-lotl.bt) compares the name of a thread and was not run.
- The other files of `demo/detect` need a kernel or Windows. They are listed as not evaluated.
- `refused-calls` counts requests and reads no clock. Requests spread among many others pass below it.

The script exits with 1 when a verdict, a count or a parent differs. It waits for no time to pass. It
needs Node 22, bash, `script`, `ps` and [just](https://just.systems), and removes its folders. CI runs it
on macOS with the other experiments and on Linux in the [test of the demo](../../../demo/tests/e2e.test.sh).
