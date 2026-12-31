---
schema: context/v1
id: ai.repo.features
kind: context
title: Product features
description: What this repository's product does for a person, one feature per file, each made of things the other registries already own; every surface that presents a feature is derived from these files.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Product features

A **feature** is one thing this repository's product does for a person, stated once, in one
Markdown file here (`schema: feature/v1`). The front matter names what the feature is made
of — capability modules, commands, object kinds, rules, documents, decisions, claims, use
cases — each a typed reference the tool validates, and the presentation decisions nothing
can infer: the headline, the order, whether it is featured. Everything else a page or an
API says about a feature is derived from those references and never written here.

The contract is `share/schemas/majordomus/feature/feature.v1.schema.json` of the tool
distribution; a key it does not declare is an error, and a `schema:` version the tool does
not know is refused rather than guessed. The file name is the `id` is the route.

## Discovery

Nothing registers a feature. Declare the source class in `../knowledge/sources.yaml` and
every file here is discovered through the version-control index:

```yaml
  - id: feature
    kind: feature
    discovery: vcs
    pathspec: ':(glob).ai/repo/features/*.md'
    required: false
```

From then on, adding a file is the whole act: `majordomus product list` shows it,
`/api/v1/product/features` returns it, `majordomus://feature/<id>` serves it.

## Checking it

```bash
majordomus product validate     # schema, references with the nearest candidate, floors
```

## The matrix

`scripts/gates/existence.mjs` asks the program for its commands, routes, tools and Rhai functions,
and which of the tools the console offers to the agent of a browser (`webmcp`),
and the built site for its pages. It refuses an entry point that no file here names and a new gap in
this table. Under *Made of* a file names what belongs to the feature, its topic on the site, and why
a surface does not apply: `- mcp: not applicable, <reason>`. The gaps that are tolerated stand, with
their issue, in `scripts/gates/existence-baseline.json`, which only shrinks. Each pair that does not
apply also stands in `scripts/gates/not-applicable.json`. A new pair is a line there, and the run names
it; a pair that main has as a surface or as a gap is refused.

A `yes` is only as good as what its column looks at:

| Column | A `yes` proves | It does not prove |
| --- | --- | --- |
| command, http, mcp, rhai | the program itself lists the entry point | that it does what the feature says |
| tested | a test calls each entry point, in the form of a call; a named source has unit tests; an entry point that several features share counts only with a source | that the test asserts the right thing, or that it passes: the coverage gate and CI do |
| documented | a document of the repository says how to call it, outside the derived lists | that the text is right |
| enforced | a blocking project rule and the feature name each other | that the rule is kept: its own section *Failure behaviour* says what refuses a breach |
| explained, landing, lab | the page of its topic, the link to it and an element to try are in the built site, in both languages | that a reader understands them |
| production | the page is in the sitemap, every page of which the site audit opens after a deploy | that today's live site has it |

No check sees a reason that is untrue, or a feature that comes back under another name with fewer
surfaces: the reviewer reads the line in the list and the new file. After a change run `node scripts/gates/existence.mjs --write`.

<!-- matrix -->
| Feature | command | http | mcp | rhai | webmcp | tested | documented | enforced | explained | landing | lab | production |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [Arsenal](arsenal.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Audit log](audit-log.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Cases](cases.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Correlation](correlation.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Discovery](discovery.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Exec gate](exec-gate.md) | n/a | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Federation](federation.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Flows](flows.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [HTTP API](http-api.md) | yes | yes | n/a | n/a | n/a | yes | yes | yes | yes | yes | n/a | yes |
| [Invocation](invocation.md) | yes | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Libraries](libraries.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [MCP server](mcp-server.md) | yes | n/a | yes | n/a | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Native plugins](native-plugins.md) | yes | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Reactions](reactions.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| [Rhai editor](rhai-editor.md) | yes | yes | n/a | n/a | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Rhai pipelines](rhai-pipelines.md) | yes | yes | yes | yes | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Console](scan-console.md) | yes | yes | n/a | n/a | n/a | yes | yes | yes | yes | yes | yes | yes |
| [Scoped scan](scoped-scan.md) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
<!-- /matrix -->
