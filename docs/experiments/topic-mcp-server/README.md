# What a strict client of MCP gets

*[Česky](README.cs.md)*

Evidence for the topic [mcp-server](../../../site/i18n/topics/mcp-server.toml).

For each message it starts `weapon mcp` in a folder with three recipes, writes one line to it and then a `ping` of its
own. What comes back is judged by the rules of JSON-RPC 2.0 and of the Model Context Protocol: one answer, a result or
an error, and the `id` of the request, or null where it cannot be known. The published words are a result, a tool error,
a protocol error with its code, silence, or the end of the server.

```sh
node docs/experiments/topic-mcp-server/run.mjs target/debug/weapon
```

`published.json` is the published result. The script compares with it and exits with 1 when something differs; `--write`
after the program renews it. Before the repairs that belong to this experiment, a list of requests and a bare number
were met with silence, a line that is not in UTF-8 ended the server, a request without a method was told as an
unknown method, and one without the version of JSON-RPC was served.

Limits: the messages are chosen by hand and are no sample of what real clients send. Each process gets one of them. The
recipe marked `high` names `git push`, is refused and never started.
