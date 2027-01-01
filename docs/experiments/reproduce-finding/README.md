# Reproduce a finding: twenty labs and four seeded changes

*[Česky](README.cs.md)*

Measures whether twenty [generated labs](../../../demo/gen-lab.sh) give equal artifacts once the lab
folder is renamed and time stamps, durations and, in the log, the hashes that cover them are removed, and which artifacts reveal a change
made on purpose. Used by the paper
[reproduce-a-finding](../../../site/i18n/use-cases/reproduce-a-finding.toml).

```sh
node docs/experiments/reproduce-finding/run.mjs target/debug/weapon
```

| Artifact | Distinct raw | Distinct normalized |
|---|---:|---:|
| Lab files | 1 | 1 |
| Catalog | 20 | 1 |
| Audit log | 20 | 1 |
| Output of the two pipelines | 1 | 1 |
| Result of the production recipe | 3 | 1 |

The raw count of the last row depends on timing and is printed without being compared: the published
series had 3 groups, and later runs gave between 2 and 14. In a pair of catalogs 18 of 150 lines differ.
The first series had 19 of 121, before weapon called a script by its name in its own folder and `just`
with `--one`. The latest six lines say what a capability does in the words of its own file, and they are
the same in every copy.

| Change | Catalog | Audit log | Lab files |
|---|---|---|---|
| Script added | differs | differs | differ |
| Script of the same name found earlier | differs | equal | differ |
| Recipe renamed | differs | differs | differ |
| Recipe body edited | equal | equal | differ |

The script takes a debug or release build (`cargo build -p weapon`) and needs Node 22, bash and
[just](https://just.systems). It works in a temporary directory, deletes it at the end, and exits
with 1 when a result differs from the paper. The recipes of the lab only print text.

Measured on macOS, arm64, with Node 22.20.0 and just 1.59.0. CI repeats it on an x86_64 Mac; other platforms are untested.
