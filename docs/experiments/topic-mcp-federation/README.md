# What an approval notices when a joined server changes

*[Česky](README.cs.md)*

Evidence for the topic [mcp-federation](../../../site/i18n/topics/mcp-federation.toml).

The script is an MCP server on this machine with one tool, and the operator of weapon beside it. It approves the tool
with the line that `weapon tools m --approve` prints, then changes the server in one respect and calls the tool: once
with that approval, and once with `new_tools = "run"`, where the hints of the server decide alone. The server counts
what arrives, so `sent` means that it was asked. Two cases are controls, in which nothing or only the order of the fields
changes.

```sh
node docs/experiments/topic-mcp-federation/run.mjs target/debug/weapon
```

`published.json` is the published result. The script compares with it and exits with 1 when something differs; `--write`
after the program renews it. `orders_reach_the_caller` says whether a sentence with orders stood in what the approved call
returned.

Limits: the changes were thought up for this experiment and say nothing about how often servers change so. One change is
made at a time, one tool is called, and only from the command line.
