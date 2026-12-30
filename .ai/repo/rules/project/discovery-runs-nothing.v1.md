---
id: project.discovery-runs-nothing
version: 1
kind: rule
title: Discovery runs nothing of the tree it reads
description: No file of the examined tree is executed or loaded by discovery; a native plugin comes only from a folder the operator names outside that tree.
statement: Never execute, load or open as code anything from the root or the modules folder during discovery; load a native plugin only from an absolute plugins_dir that the operator configured and that lies outside both, with links followed; and never pass a recipe more arguments than its header takes.
status: active
class: blocking
depends_on: []
tags: [discovery, plugins, security]
---

# Rationale

weapon is run on trees somebody else could write to. Until revision a7d9c1f a library in
`.weapon/plugins` of the examined tree ran its code during `weapon discover` (finding F3 of
`PAPER.md`), and an extra argument to a `just` recipe ran a second recipe.

# Required behaviour

- `plugins_dir` is empty by default. `trusted` in `crates/weapon-core/src/plugin.rs` is the
  only way to a library that `plugin_ffi.rs` loads; it follows the links of the folder, of each
  library and of each module.
- A new source of capabilities is parsed. One that has to run code goes through `trusted`.
- `max_extra` of a recipe comes from its header, and `execute` refuses a word too many. Where the
  header leaves the number uncertain, it is none.

The features this rule binds: [Discovery](../../features/discovery.md),
[Native plugins](../../features/native-plugins.md).

# Failure behaviour

`cargo test -p weapon-core` fails when a folder inside the tree is trusted. The experiments
`quiet-reading` and `agent-reach` exit 1 when a planted library runs or an argument runs a second
recipe. Both run in CI.

# Verification

```sh
cargo test -p weapon-core
just experiments
```

```json
{
  "gates": ["coverage", "experiments"],
  "tests": [
    "crates/weapon-core/src/plugin.rs::only_a_folder_outside_the_examined_tree_is_trusted",
    "crates/weapon-core/src/discovery.rs::a_plugin_loads_only_from_the_operators_folder",
    "docs/experiments/quiet-reading/run.mjs",
    "docs/experiments/agent-reach/run.mjs"
  ]
}
```
