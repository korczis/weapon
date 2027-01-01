---
id: project.a-capability-shows-what-holds-it
version: 1
kind: rule
title: A capability shows its calls and what holds it, derived from the repository
description: The page of every capability shows how to call it over each surface and which tests, gates, hooks, workflows and rules use it, all read from the files; a gate refuses a capability that nothing runs.
statement: Let `crates/weapon-site/src/uses.rs` derive what uses a capability from the files that name it, and never type such a list; have a test, a gate, a hook or a workflow run every capability, or give the reason in `scripts/gates/uses-baseline.json`, which only shrinks.
status: active
class: blocking
depends_on: [project.a-claim-shows-its-test@1]
tags: [site, capabilities, discovery, evidence]
---

# Rationale

The owner's words of 2026-12-31 on the pages under `/c/`: "tohle nenid derived, infered, dynamic, generic,
generated,tested, mcp, api, rhai, lean ... nor enforced". A page named the capability and one shell call, and
nothing on it said whether anything ran it.

# Required behaviour

- **Every surface.** The page shows the call from the shell, in Rhai, over HTTP and over MCP. A federated MCP
  server is called by its own tools, and its page says so.
- **What holds it is read.** Gates come from `.ai/repo/ci/gates.yaml`, the rest from the hooks, the workflows,
  the scripts, the `justfile`, the rules and the bodies of the tests. A name in a comment is no use.
- **What all share is shown as shared.** The theorems and the benchmark of discovery and of the exec gate hold
  for every capability, and the page says that they are not about this one alone.
- **What it does stands in its file.** The English is the first comment of the script, the comment above the
  recipe or the description of the crate, and every surface tells it. The site holds only the Czech, with the mark of the
  English that it was made from, so a comment that changed stops the build until the Czech is read again.
- **A reason is on the page.** Where only a hand runs a capability, its page shows why.

# Failure behaviour

`node scripts/gates/uses.mjs` exits 1 on a capability that nothing runs and the baseline does not list, and on
an entry that something runs by now. A name found in a test does not prove that the test judges the
capability well; that a person reads.

# Verification

```sh
cargo test -p weapon-site
node scripts/gates/uses.mjs
just site-e2e
```

```json
{
  "gates": ["uses", "site", "site-browser", "gates-tested", "coverage"],
  "tests": [
    "crates/weapon-site/tests/uses.rs::what_uses_a_capability_is_read_from_the_files_that_name_it",
    "crates/weapon-core/src/discovery.rs::a_capability_tells_what_its_file_says_of_itself",
    "crates/weapon-site/src/model.rs::the_english_of_a_capability_is_the_comment_of_its_file",
    "tests/site-suite.mjs",
    "tests/gates.test.mjs"
  ]
}
```
