# Imported recipes: what just names and weapon does not

*[Česky](README.cs.md)*

Evidence for the topic [read-only-discovery](../../../site/i18n/topics/read-only-discovery.toml).

**What it measures.** A `justfile` with one recipe takes in a second file with another. `just --summary`
names both recipes. weapon lists only the one in the `justfile`. The script then changes the body of the
imported recipe and compares the definition hash of the listed one, which changes. So weapon does not
list what is imported, and it does notice that the import changed.

```sh
node docs/experiments/imported-recipes/run.mjs target/debug/weapon
```

It needs Node 22 and [just](https://just.systems) on the path. The tree is built in a temporary folder and
removed, and no recipe runs. The script exits with 1 when the result is another one than
`published.json` says.

Measured on macOS, arm64, with Node 22.20.0 and just 1.59.0.
