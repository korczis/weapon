---
schema: feature/v1
id: http-api
kind: feature
title: An HTTP API that describes itself
short_title: HTTP API
weight: 100
headline: A program finds every route, its input and an example in one document.
summary: Serves the capabilities and operations over HTTP on loopback, with OpenAPI and Swagger.
status: stable
docs: [README.md]
rules: [project.refusals-are-logged-and-doors-closed]
---

# An HTTP API that describes itself

## What it does

A request that names a foreign web page as its origin is refused, and anything but a read needs the local
token. A read without `Origin` is answered.

## What it does not do

The token does not keep out a program that runs as you.

## Made of

- Commands: openapi, serve
- Routes: /healthz, /capabilities
- Topic: http-openapi
- mcp: not applicable, an agent has tools/list, which describes the MCP tools in the same way
- rhai: not applicable, a script runs inside weapon and needs no HTTP
- lab: not applicable, the API page of the site already shows each route with its summary, and a recording would add one fixed answer to it; a real request needs a running weapon, which refuses every foreign page, so it is tried on its own /swagger
- webmcp: not applicable, WebMCP calls these routes; it is not one of them
