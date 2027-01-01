# Where weapon acts: starts of processes, connections and unchecked code

*[Česky](README.cs.md)*

Evidence for the topic [rust-architecture](../../../site/i18n/topics/rust-architecture.toml).

**What it measures.** `run.mjs` reads the Rust files of every crate and lists those whose shipped code starts
a process, opens or accepts a connection, or holds an `unsafe` block. It also lists which crate of weapon
takes which other one.

**Command**, in a checkout of the repository:

```sh
node docs/experiments/effect-places/run.mjs
```

It needs Node 22 and builds nothing. `--write` renews `published.json` after a change of the code.

**Published result.** Ten files start a process, two deal with connections, and one holds `unsafe` code.

**Limits.** The script looks for the words by which the code of today does these things, and it leaves out tests,
comments and texts. A new way to do the same, a macro, or a crate from outside that starts something would
stay unseen. It counts places and says nothing about what may reach them.
