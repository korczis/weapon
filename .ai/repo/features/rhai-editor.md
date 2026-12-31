---
schema: feature/v1
id: rhai-editor
kind: feature
title: An editor for Rhai in the browser
short_title: Rhai editor
weight: 40
headline: A script is written, checked, run and stopped in one page of the local server.
summary: Serves a CodeMirror editor and a WebSocket that checks, runs, stops and saves scripts.
status: stable
docs: [README.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# An editor for Rhai in the browser

## What it does

The editor marks faults as you type and completes the ids of the capabilities found.
When CodeMirror cannot be loaded, the page says so, and a plain box writes, runs and saves instead.

## What it does not do

It accepts no foreign web page unless the operator names its origin. Only `/live` saves a script, because the
editor has no file of its own. On the command line a script is a file that you save yourself, and no tool of
MCP and no route of HTTP is there to write one.

## Made of

- Commands: serve
- Routes: /editor, /live
- Topic: rhai-editor
- mcp: not applicable, the editor is a page for a person; an agent runs and checks the same scripts with weapon_rhai and weapon_rhai_check
- rhai: not applicable, a script does not open the page it is written in
- webmcp: not applicable, a script may start programs, so no agent of a browser is offered one
