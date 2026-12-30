---
schema: feature/v1
id: mcp-server
kind: feature
title: An MCP server for agents
short_title: MCP server
weight: 110
headline: An agent finds and calls the same tools as a person, under the same rules.
summary: Speaks the Model Context Protocol over standard input and output.
status: stable
docs: [docs/ARCHITECTURE.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# An MCP server for agents

## What it does

Each tool carries its schema and says whether it only reads.

## What it does not do

It has no token. Whoever starts it is already your user.

## Made of

- Commands: mcp
- Tools: weapon_list, weapon_invoke
- Topic: mcp-server
- http: not applicable, the same capabilities have routes of their own; MCP over HTTP is not served
- rhai: not applicable, a script calls the capabilities directly
