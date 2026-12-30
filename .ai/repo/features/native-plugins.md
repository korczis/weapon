---
schema: feature/v1
id: native-plugins
kind: feature
title: Native plugins describe more capabilities
short_title: Native plugins
weight: 130
headline: A shared library can teach weapon tools that no file describes.
summary: Loads a manifest of capabilities from a library in a folder the operator named.
status: stable
docs: [README.md]
rules: [project.discovery-runs-nothing]
---

# Native plugins describe more capabilities

## What it does

A plugin only describes. Its capabilities are listed and started like all others and are marked `high`.

## What it does not do

It is no sandbox. Loading a library runs its code with your rights, so no plugin loads by default.
No test opens a real library: `crates/weapon-core/src/plugin_ffi.rs` is outside the coverage floor.

## Made of

- Commands: invoke
- Routes: /invoke
- Tools: weapon_invoke
- Functions: invoke
- Source: crates/weapon-core/src/plugin.rs
- Topic: native-plugins
- webmcp: not applicable, a plugin is invoked, and invoking is not offered to a page
