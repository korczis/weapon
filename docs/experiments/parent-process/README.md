# Who starts the recipe

*[Česky](README.cs.md)*

The measurement behind the paper `site/i18n/use-cases/purple-flip.toml`. One recipe is started in
fifteen ways, twenty times each. It records the parent of `just` and whether there was a terminal,
and three rules are applied to the result.

```sh
cargo build -p weapon
node docs/experiments/parent-process/callers.mjs target/debug/weapon
```

Published result: the names listed in `demo/detect/weapon-lotl.bt` match all 5 conditions through
weapon and 5 of the 10 others; a missing terminal matches 3 and 4; both together match 3 and 2.
The script exits 1 when a parent or a terminal differs.

It runs on macOS only, because `script` takes other arguments elsewhere, and needs Node 22 or later,
`just`, `make`, `zsh` and `bash`. It works in a temporary folder and removes it. Published on
macOS 26.5.1 with `just` 1.59.0, 27 December 2026. The probe itself is not run.
