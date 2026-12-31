---
schema: feature/v1
id: native-plugins
kind: feature
title: Native plugins describe more capabilities
short_title: Native plugins
weight: 130
headline: A shared library can teach weapon tools that no file describes.
summary: Reads a manifest of capabilities from the file beside a library in a folder the operator named, and opens the library when one is called.
status: stable
docs: [README.md]
rules: [project.discovery-runs-nothing]
---

# Native plugins describe more capabilities

## What it does

A plugin only describes. Its capabilities are listed and started like all others and are marked `high`.

## What it does not do

It is no sandbox. Opening a library runs its code with your rights, so a list never does, and a call only in
elevated mode. `crates/weapon-core/src/plugin_ffi.rs` is outside the coverage floor; the test
`crates/weapon-core/tests/native_plugin.rs` builds a real library and opens it.

## Made of

- Commands: invoke
- Routes: /invoke
- Tools: weapon_invoke
- Functions: invoke
- Source: crates/weapon-core/src/plugin.rs
- Topic: native-plugins
- webmcp: not applicable, a plugin is invoked, and invoking is not offered to a page
