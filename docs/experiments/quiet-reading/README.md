# Quiet reading: the footprint of discovery and a planted library

*[Česky](README.cs.md)*

Evidence for the paper [Reading a live host before touching it](../../../site/i18n/use-cases/quiet-preassessment.toml).

**What it measures.** On the tree of [host-inventory](../host-inventory/README.md), `run.mjs` compares
content, size and three times of every entry before and after `weapon discover` and `weapon serve`.
It then puts a library into `.weapon/plugins` of the tree, runs `discover` again and looks whether
the library ran, also when the configuration names that folder or one outside the tree. `planted.c` is harmless: its initialiser writes one marker file and the library
reports a wrong interface version.

**Command**, from the root of the repository, after `cargo build`:

```sh
node docs/experiments/quiet-reading/run.mjs target/debug/weapon
```

It needs Node 22, `lsof` and a **C compiler** available as `cc`, which builds `planted.c`. The server
listens on the loopback address for a moment. Everything is in a temporary folder and is removed.

**Published result.** `discover` and `serve` change no content, size, modification time or change
time, and 12 access times of 38 entries. `serve` opens one socket and refuses `exec`. The script
gives the server its local token; without one, `serve` writes the file `local-token` beside the audit
log. The planted
library does not run, and a configuration that names its folder is refused. Copied to a folder
outside the tree that the configuration names, it is listed as a library without a description, and it
does not run either: only a call in elevated mode opens a library. At revision a7d9c1f the planted
library ran by default.
`discover` works in a sandbox without network, file writes and new processes; `serve` does not start
without network. The script exits 0 only if it obtains these numbers.

**Platform.** macOS 26.5.1 on arm64 with APFS, Node 22.20, Apple clang 21; under a second. Access
times depend on the file system and its mount options, so another system can give another count, and
the script then says that the result differs. The sandbox step needs `sandbox-exec` of macOS and is
skipped elsewhere.
