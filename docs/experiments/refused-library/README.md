# A refused library: when the code of a plugin runs

*[Česky](README.cs.md)*

Evidence for the topic [native-plugins](../../../site/i18n/topics/native-plugins.toml).

**What it measures.** `run.mjs` builds `library.c`, a harmless plugin that leaves one file when the system
opens it, and puts it into a folder that the configuration names. Then it looks during which commands the
library ran and the program that its description names ran: the list, a call without `elevated` mode, a call
in it, one whose description beside the library says something else, and one of a library with
another interface version.

**Command**, from the root of the repository, after `cargo build`:

```sh
node docs/experiments/refused-library/run.mjs target/debug/weapon
```

It needs Node 22 and a **C compiler** available as `cc`. Everything is in a temporary folder and is removed.

**Published result.** The list and the call without `elevated` mode open nothing. Each call in this mode
runs the library. When the description or the version does not fit, weapon refuses the call and the named
program does not run, but the library ran all the same. The script exits 0 only if it obtains this.

**Platform.** macOS 26.5 on arm64, Node 22.20, Apple clang 21.
