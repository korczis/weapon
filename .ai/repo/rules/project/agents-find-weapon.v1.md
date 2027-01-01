---
id: project.agents-find-weapon
version: 1
kind: rule
title: An agent that works here finds weapon
description: The repository registers its own MCP server in .mcp.json with the defaults of weapon, so an agent that works here has the tools the documents speak of, and the registration opens nothing.
statement: Never ship an MCP server that no client in this repository is told of; keep the entry weapon in .mcp.json starting `weapon --root . mcp`, without a configuration, a variable, a token or a path of one machine, and never widen its root beyond this repository.
status: active
class: blocking
depends_on: []
tags: [mcp, agents, security]
---

# Rationale

On 2027-01-01 the owner asked why the MCP tooling that `.ai/` speaks of was still not there. The server
worked and answered with all its tools, but the program was not installed and no client was told of it. The
owner decided the reach the same day: this repository only, not the folder with every project, whose
recipes and scripts belong also to others.

# Required behaviour

- `.mcp.json` names the program `weapon` and the folder `.`. What an operator wants beyond the defaults
  stands in their own configuration, which git ignores.
- `exec` and `elevated` stay off. An agent can still start a recipe or a script that is not marked `high`,
  and each start leaves a line in the audit log.
- `cargo install --locked --path crates/weapon` puts the program where the client finds it. After a change of the
  server it is run again: the client starts the installed program, not the one in `target`.

The feature this rule binds: [MCP server](../../features/mcp-server.md).

# Failure behaviour

`cargo test -p weapon` fails when the registration names something else, when weapon started that way does
not answer with its tools, or when a mode is open. Whether the program is installed on a machine, and how
old it is, no gate can see.

# Verification

```sh
cargo test -p weapon --test registration
```

```json
{
  "gates": ["coverage"],
  "tests": [
    "crates/weapon/tests/registration.rs::an_agent_in_this_repository_finds_the_tools_of_weapon",
    "crates/weapon/tests/registration.rs::the_registration_opens_nothing_that_is_closed"
  ]
}
```
