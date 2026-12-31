# Host inventory: recall on a constructed host

*[Česky](README.cs.md)*

Evidence for the paper [What a host offers an intruder](../../../site/i18n/use-cases/inventory-host-reachability.toml).

**What it measures.** `tree.shared.mjs` builds 18 files with 24 entry points that were listed by hand.
`run.mjs` counts how many of them `weapon discover` reports, how many `just --summary` reports, and
what a capture-recapture estimate makes of the two lists. Nothing in the tree is executed. The tree
contains every loss we knew of, so the ratio describes the tree and not a typical host.

**Command**, from the root of the repository, after `cargo build`:

```sh
node docs/experiments/host-inventory/run.mjs target/debug/weapon
```

It needs Node 22 and [just](https://just.systems) on the path. The tree is built in a temporary
folder and removed.

**Published result.** weapon reports 15 of 24 and nothing false, 16 with a depth of six. The second
list has 10, of which 8 are in both; the union has 17. The estimate is 18.6 with a standard error of
1.7. The script exits 0 only if it obtains these numbers.

At revision a7d9c1f, before recipes with a default value were recognised, the same script gave 13,
14, 6 in both, 17, and an estimate of 21 with an error of 3.3. The paper reports both runs.

**Platform.** macOS 26.5.1 on arm64, Node 22.20, just 1.59; under a second.
