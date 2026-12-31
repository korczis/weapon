<!-- of: 0ff70054 -->
# Interval dokončení: sestavený projekt, spočítaný znovu

*[English](README.md)*

Počítá příklad z článku
[operation-second-opinion](../../../site/i18n/use-cases/operation-second-opinion.toml): body
každého výstupu, interval po každém průchodu, nejvyšší horní mez, když se každá váha smí
zmenšit na polovinu nebo zdvojnásobit, zmenšený rozsah a opravu, která se projeví v jediném řádku.

```sh
node docs/experiments/completion-interval/run.mjs
```

Projekt je vymyšlený a nepopisuje žádného klienta. Skript přečte článek, hledá každé číslo
v anglickém i českém textu a skončí s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
