<!-- of: c95d80a3 -->
# Jednou na klíč: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [event-reactions](../../../site/i18n/topics/event-reactions.toml):

- kolikrát obsluha běží, když se každý port ohlásí dvakrát, podle počtu portů;
- kolik ze tří set portů zpracuje a kolik odmítne, podle rychlosti skenu a své meze;
- co s klíčem udělá překlep v názvu pole a hodnota jiného typu.

```sh
node docs/experiments/topic-event-reactions/run.mjs
```

Skeny jsou vymyšlené a nic se neodesílá. Skript weapon nespouští.
Své pravidlo ověřuje na případech `reactions` v souboru [lab-vectors.json](../../../tests/lab-vectors.json), na které
odpovídají i testy v Rustu.

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
