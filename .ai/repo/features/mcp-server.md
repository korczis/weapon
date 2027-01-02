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
rules: [project.refusals-are-logged-and-doors-closed, project.agents-find-weapon]
---

# An MCP server for agents

## What it does

Each tool carries its schema and says whether it only reads. The tools that are operations are also
offered by the page `/console` to the agent of a browser that has WebMCP: a read runs at once, the rest
waits for the person at the page.

The tool `weapon_jq` is there and closed, until `jq = true` stands under `[mcp]` of the configuration.

This repository registers it in `.mcp.json`, so an agent that works here is offered the tools once the program is installed.

## What it does not do

It has no token. Whoever starts it is already your user. Over WebMCP it offers no `exec`, no Rhai, no jq and no
capability, and the public site offers nothing.

## Made of

- Commands: mcp
- Tools: weapon_list, weapon_invoke
- Topic: mcp-server
- http: not applicable, the same capabilities have routes of their own; MCP over HTTP is not served
- rhai: not applicable, a script calls the capabilities directly
- webmcp: not applicable, its other tools, those of the operations, are the ones a page offers
