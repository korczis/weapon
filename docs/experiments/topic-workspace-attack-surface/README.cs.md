<!-- of: 22ed5801 -->
# Workspace jako plocha útoku: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [workspace-attack-surface](../../../site/i18n/topics/workspace-attack-surface.toml):
kam přes osm receptů dosáhne ten, kdo spouští kód na jednom notebooku, co zbude, když jeden nebo dva z nich
začnou chtít něco, co notebook nemá, a které dvojice zavřou produkci.

```sh
node docs/experiments/topic-workspace-attack-surface/run.mjs
```

Recepty i místa jsou vymyšlené, ničí workspace jsme nezkoumali. Skript weapon nespouští a weapon takový dosah
nepočítá. Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
