---
schema: feature/v1
id: scan-console
kind: feature
title: A console for scans in the browser
short_title: Console
weight: 75
headline: A scan is planned, started, followed, stopped and compared in one page of the local server.
summary: Serves a page with a form for every operation and a live view of a scan.
status: stable
docs: [README.md, docs/federation.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# A console for scans in the browser

## What it does

It starts a scan only from a plan of exactly the values in the form, and follows it again after a lost connection from the last page it had whole.

## What it does not do

It cannot widen the engagement, and it does not delete a job. The public site plays a recorded scan to it and sends nothing.

## Made of

- Commands: serve
- Routes: /console
- Topic: scan-console
- mcp: not applicable, the console is a page for a person; an agent uses the operations behind it, such as weapon_scan and weapon_jobs
- rhai: not applicable, a script calls the operations behind the page with operate
- webmcp: not applicable, each operation it offers to the agent of a browser stands with the feature it is a tool of
