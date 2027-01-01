<!-- of: 221109e2 -->
# Dvě kola cvičení a slepý detektor: sestavené příklady, spočítané znovu

*[English](README.md)*

Počítá příklady z článku
[purple-team-exercise](../../../site/i18n/applications/purple-team-exercise.toml):

- dvanáct domluvených kroků ve dvou kolech: kolik se jich zapsalo, vyvolalo poplach a bylo včas přečteno
  a jak různě tutéž změnu vypráví průměrná doba a medián přes všechny kroky;
- jak pravděpodobná je jednostranná změna náhodou a co s intervalem udělají opakování, která nejsou
  nezávislá;
- kolik kroků se připíše detektoru, který nevidí nic, při třech pravidlech přiřazování poplachů ke krokům.

```sh
node docs/experiments/application-purple-team-exercise/run.mjs
```

Kroky, časy i poplachy jsou vymyšlené a nepopisují žádnou firmu ani tým. Skript žádný krok nehraje a nic
neposílá. Přečte článek, hledá každé číslo v anglickém i českém textu a skončí s kódem 1, když některé
chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
