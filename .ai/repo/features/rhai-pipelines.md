---
schema: feature/v1
id: rhai-pipelines
kind: feature
title: Rhai scripts join capabilities into a pipeline
short_title: Rhai pipelines
weight: 30
headline: Several steps become one script that can be checked before it runs.
summary: Runs and checks Rhai scripts that have only the functions weapon gives them.
status: stable
docs: [README.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# Rhai scripts join capabilities into a pipeline

## What it does

A script calls capabilities and operations, prints values and stops at its limits.

## What it does not do

A script has no file and no network functions of its own, and `import` is refused.

## Made of

- Commands: rhai, functions
- Routes: /rhai, /rhai/check, /rhai/functions
- Tools: weapon_rhai, weapon_rhai_check, weapon_rhai_functions
- Functions: print, operate
- Topic: rhai-pipelines
- webmcp: not applicable, a script may start programs, so no agent of a browser is offered one
