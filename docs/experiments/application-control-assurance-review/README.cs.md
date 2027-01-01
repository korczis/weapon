<!-- of: d039f796 -->
# Čistý vzorek z nečistého roku: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad z článku
[control-assurance-review](../../../site/i18n/applications/control-assurance-review.toml):

- nejvyšší podíl vydání bez schválení, který odpovídá vzorku zapsaných vydání, a tentýž podíl, když se
  započítají i vydání bez záznamu;
- pravděpodobnost, že každý ze čtyř způsobů výběru zachytí dvanáct odchylek, jednou za sebou a jednou na
  konci každého měsíce;
- jak často dvoutýdenní porucha padne mezi dva snímky nastavení a neukáže se v žádném z nich.

```sh
node docs/experiments/application-control-assurance-review/run.mjs
```

Vydání jsou vymyšlená a nepopisují žádnou firmu. Nic se nelosuje: skript sčítá přesné pravděpodobnosti,
takže dává pokaždé stejný výsledek. Přečte článek, hledá každé číslo v anglickém i českém textu a skončí
s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
