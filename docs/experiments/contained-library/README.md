# A contained library: what a module without imports can still do

*[Česky](README.cs.md)*

Evidence for the topic [libraries](../../../site/i18n/topics/libraries.toml).

**What it measures.** `run.mjs` writes six small WebAssembly modules, names each in a configuration of its
own and asks it for the sum of two numbers through `weapon library`. One is honest. One asks for a function
of the host. One lies under the hash of another. One never ends. One wants more memory than it may hold.
The last one answers a wrong sum.

**Command**, from the root of the repository, after `cargo build`:

```sh
node docs/experiments/contained-library/run.mjs target/debug/weapon
```

It needs Node 22 and no compiler, since the script writes the modules byte by byte. Everything is in a
temporary folder and is removed.

**Published result.** The honest module is answered with its sum. The next four are refused, each with its
own reason. The wrong sum is handed over like the right one. The script exits 0 only if it obtains this.

**Limits.** The modules use the first of the two ways of asking. None of them attacks the interpreter.
