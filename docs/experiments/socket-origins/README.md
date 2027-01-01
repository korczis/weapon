# The script socket: who gets through, and what for

*[Česky](README.cs.md)*

Evidence for the topic [rhai-editor](../../../site/i18n/topics/rhai-editor.toml).

**What it measures.** `run.mjs` starts `weapon serve` on the loopback address and opens its socket `/live`
with real handshakes that differ in the headers `Origin` and `Host`: the page of the server, a foreign
page, a foreign name that leads to this machine, a listed page, another page of the same host, and a client
that names no page. Over a socket of the last kind it then checks a script and runs one, without the local
token and with it.

**Command**, from the root of the repository, after `cargo build`:

```sh
node docs/experiments/socket-origins/run.mjs target/debug/weapon
```

It needs Node 22. Everything is in a temporary folder and is removed, and nothing leaves the machine.

**Published result.** The foreign page and the foreign name get 403, the others get 101, which opens the
socket. Checking needs no token. Running does. The script exits 0 only if it obtains this.

**Limits.** No browser takes part: the script writes the headers itself, as the standard of WebSocket says a browser does.
