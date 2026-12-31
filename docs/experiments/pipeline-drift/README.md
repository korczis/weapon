# Pipeline drift: five changes against four signals

*[Česky](README.cs.md)*

Measures which signals differ when something behind an unchanged
[pipeline](../../../demo/pipelines/pivot-map.rhai) changes, and whether a [pipeline that reads exit
codes](strict.rhai) stops. Used by the paper
[repeatable-recon-pipeline](../../../site/i18n/use-cases/repeatable-recon-pipeline.toml).

```sh
node docs/experiments/pipeline-drift/run.mjs target/debug/weapon
```

| Drift | Message | Log | Catalog | File hash | Strict pipeline |
|---|---|---|---|---|---|
| Recipe body edited | no | no | no | yes | completed |
| Recipe fails with code 3 | no | no | no | yes | stopped |
| Recipe renamed | yes | yes | yes | yes | stopped |
| Script of the same name found first | no | no | yes | yes | completed |
| Unrelated script added | no | no | yes | yes | completed |
| Noticed | 1 of 5 | 1 of 5 | 3 of 5 | 5 of 5 | 2 of 5 |

The column of the log compares the lines that say what was asked, as the paper did. Since 30 December 2026 a second line
says how each call ended. With those the log also notices the recipe that fails, so 2 of 5.

The script takes a debug or release build (`cargo build -p weapon`) and needs Node 22, bash and
[just](https://just.systems). It works in a temporary directory, deletes it at the end, and exits
with 1 when a result differs from the paper. The recipes of the lab only print text.

Measured on macOS, arm64, with Node 22.20.0 and just 1.59.0. Other platforms are untested.
