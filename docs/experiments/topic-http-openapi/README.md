# The OpenAPI document and the running server

*[Česky](README.cs.md)*

Evidence for the topic [http-openapi](../../../site/i18n/topics/http-openapi.toml).

It starts `weapon serve` on a free port of this machine, reads `/openapi.json` and asks every operation in it: once as
the document says, and then spoiled in one place at a time. For each kind of request it counts how many were sent, how
many were answered with a status that the document lists for the operation, and how many answers say why in the field
`error`. It also counts the successful answers that have a schema, and lists the addresses that are served beside the
document.

```sh
node docs/experiments/topic-http-openapi/run.mjs target/debug/weapon
```

`published.json` is the published result. The script compares with it and exits with 1 when something differs. Its counts
follow the table of routes, so a new route changes them; `--write` after the program renews them, and the tables of the
topic then follow `docs/claims.toml`.

Limits: the server finds no program to start and has no joined server, so nothing leaves this machine and no operation
does real work. One fault is tried at a time. A status that the document lists and the server never gives is not noticed.
