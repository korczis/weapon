---
id: project.nothing-private-is-published
version: 1
kind: rule
title: Nothing of a real network or person stands in this repository
description: The repository is public, so its examples, tests, records and evidence use the addresses reserved for documentation, and what was seen on a real network is told in counts.
statement: Never write a private address, a host name of a real network, a home folder or a text a scanned host sent into a tracked file, a commit message, a pull request or an issue.
status: active
class: blocking
depends_on: []
tags: [security, privacy, docs]
---

# Rationale

weapon is tested on real networks and its evidence is published. A scan's result names somebody's
machines, and what was once public stays public.

# Required behaviour

- Examples and tests use 192.0.2.0/24, 198.51.100.0/24 and 203.0.113.0/24, or loopback.
- Evidence from a real network is told as counts and outcomes: how many hosts, which ports, what agreed.
- An address, a host name, a certificate or a banner of a real machine stays outside the repository,
  its pull requests and its issues. So does a hash of one, because a short word is found again.
- A gate that finds such a word names the file and does not print the word.

# Failure behaviour

`crates/weapon/tests/rules.rs` fails on a private IPv4 address, a name that ends in `.local` or
`.ts.net` and a home folder in any tracked text file, in code and its comments as well. The fields of
our code that are called `local` are listed there. It knows no names of clients, people or hosts,
and it does not see commit messages, pull requests or pictures: the author reads those before sending.

# Verification

```sh
cargo test -p weapon --test rules
```

```json
{
  "gates": ["coverage", "lockfiles"],
  "tests": [
    "crates/weapon/tests/rules.rs::nothing_private_is_published",
    "scripts/lockfile-public.sh"
  ]
}
```
