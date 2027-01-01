---
schema: feature/v1
id: federation
kind: feature
title: Tools of joined servers through one front
short_title: Federation
weight: 60
headline: A scanner and a radio are called through one tool that applies one rule to both.
summary: Finds and calls the tools of neighbouring MCP servers; each waits until the operator approves it as it is.
status: stable
docs: [README.md, docs/federation.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# Tools of joined servers through one front

## What it does

What a tool does is read from its server's contract. Silence counts as danger, and a
tool that says it reaches outside its server is never called as one that reads. Asking a server for its
tools passes the same gate as a call and is logged.

A server is named by its address or by the command that starts it. One that is a program gets no variable but
those its entry names, starts at the first question and ends with weapon.

`providers` lists the joined servers with the programs and libraries, says of each whether it is installed,
configured, pinned and allowed, and when it last answered or failed by the audit log. It asks none of them.

Each tool has an entry with a hash of its own. It waits until the operator writes that hash into the configuration, and
again when its server changes it. `find_tools` and `read_tools` show an agent what it needs, however many tools
there are.

## What it does not do

It does not call a tool that may reach the network. Only a scan inside the engagement does that. It does
not confine a program that it starts as a server: that one runs as the user.

## Made of

- Commands: tools, find-tools, read-tools, call, providers
- Routes: /tools, /find_tools, /read_tools, /call, /providers
- Tools: weapon_tools, weapon_find_tools, weapon_read_tools, weapon_call, weapon_providers
- Functions: operate
- Topic: mcp-federation
