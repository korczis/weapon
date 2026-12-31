---
id: project.documents-are-bilingual
version: 1
kind: rule
title: A document stands in English and in Czech, and the two say the same
description: Each document a reader meets has a Czech twin beside it, made from the English of today; a program compares what can be compared in two languages, and a list that only shrinks holds the documents without a twin.
statement: Write each document for readers as a pair, `a.md` in English and `a.cs.md` in Czech; change both in one commit, and never mark a Czech document as made from an English you have not compared it with.
status: active
class: blocking
depends_on: [project.documents-follow-the-code@1]
tags: [docs, i18n, quality]
---

# Rationale

The owner's order of 2026-12-26: "od ted si poznac ze vzdy musi byt dvojjazycny (cz+Eng)", repeated for
the Markdown on 2026-12-30. The site was whole in both languages by then and no document was. A
translation without a check is out of date after the first change of its English, and nobody sees it.

# Required behaviour

- The Czech twin of `docs/reactions.md` is `docs/reactions.cs.md`. Each links to the other below its title.
- A change of the English changes the Czech in the same commit. Then
  `node scripts/gates/translations.mjs --made docs/reactions.cs.md` writes the mark of the English into it.
- Names in code marks, numbers and commands are the same in both. A comment in a block of code is translated.
- A list that the program writes keeps its marks in both documents. `just docs` writes both.
- A new document comes with its twin.

Decision records, `.ai/` and the files Majordomus writes at the root stay in English: they are for those who
change weapon.

# Failure behaviour

`scripts/gates/translations.mjs` exits 1 and names the document: a twin whose first line does not hold the
mark of today's English; a name in code marks, a number, a heading or a block of code that only one of the
two has; a twin without its English; two that do not link to each other; and a document without a twin that
`scripts/gates/translations-baseline.json` does not list. That list only shrinks. The links, commands, options and variables of a
Czech document are judged with those of all the others by `scripts/docs.sh`.

It compares a set of names and numbers for the whole document, so one that stands in the wrong sentence passes, and so
does a number in words. The mark says that somebody ran `--made`, not that they read. Whether the Czech is right, the
reviewer reads.

# Verification

```sh
node scripts/gates/translations.mjs
```

```json
{
  "gates": ["translations", "documents", "gates-tested"],
  "tests": [
    "tests/gates.test.mjs",
    "crates/weapon/tests/docs.rs::the_documents_follow_the_code",
    "crates/weapon/tests/settings.rs::the_example_and_the_documents_name_every_setting"
  ]
}
```
