---
id: project.the-address-is-weaponized-dev
version: 1
kind: rule
title: The site is weaponized.dev and the repository korczis/weaponized, each named from one source
description: The address of the site comes from site/config.toml and that of the repository from Cargo.toml; no tracked file names an old one, and the program keeps the name weapon.
statement: Take the address of the site from `base_url` in `site/config.toml` and that of the repository from `repository` in `Cargo.toml`; write a page address without a folder before it; name no old address of either outside ADR 0022; and keep the name `weapon` for the program, the command, the crates, the tools and the settings.
status: active
class: blocking
depends_on: [project.site-is-zola-and-bilingual@1]
tags: [site]
---

# Rationale

The owner moved the site to a domain of its own on 2026-12-31 and renamed the repository
([ADR 0022](../../../../docs/adr/0022-the-address-is-weaponized-dev.md)). An old address still leads on for a
while, so a file that keeps one looks right until the day it does not.

# Required behaviour

- A script, gate or browser test asks `scripts/gates/address.mjs`, a template uses `d.origin` and `d.root`, and the
  generator uses `ORIGIN` and `ROOT`.
- A text that has to spell an address out, such as the README, spells the new one.
- The name `weapon` stays where it means the program.

# Failure behaviour

`crates/weapon/tests/rules.rs` fails when a tracked text names an old address, when the generator, `robots.txt` or the
crate's metadata disagree with their source, and when a script or template types the address.
The production check reads the live site at the address from `site/config.toml`, so a build for another one fails there.

It cannot see an old address in a picture, in another repository or in the settings of GitHub and of the DNS.

# Verification

```sh
cargo test -p weapon --test rules
```

```json
{
  "gates": ["coverage", "production"],
  "tests": [
    "crates/weapon/tests/rules.rs::the_address_of_the_site_stands_once",
    "crates/weapon/tests/rules.rs::no_file_names_an_old_address"
  ]
}
```
