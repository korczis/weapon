---
schema: feature/v1
id: federation
kind: feature
title: Tools of joined servers through one front
short_title: Federation
weight: 60
headline: A scanner and a radio are called through one tool that applies one rule to both.
summary: Lists and calls the tools of neighbouring MCP servers; one that changes something needs the operator's leave.
status: stable
docs: [README.md, docs/federation.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# Tools of joined servers through one front

## What it does

What a tool does is read from its server's contract. Silence counts as danger.

## What it does not do

It does not call a tool that may reach the network. Only a scan inside the engagement does that.

## Made of

- Commands: tools, call
- Routes: /tools, /call
- Tools: weapon_tools, weapon_call
- Functions: operate
- Topic: mcp-federation
