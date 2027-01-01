<!-- of: 8005a04b -->
# Pipeline v Rhai: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [rhai-pipelines](../../../site/i18n/topics/rhai-pipelines.toml): jak dlouho po své
časové mezi skript skončí, když spouští jeden program za druhým a na poslední z nich se čeká. Přesný výpočet
jde sekundu po sekundě přes všechny průběhy programů a rovnice se s ním porovnává pro dlouhé běhy.

```sh
node docs/experiments/topic-rhai-pipelines/run.mjs
```

Doby běhu programů jsou vymyšlené, nikdo neměřil, jak dlouho recepty trvají. Skript weapon nespouští. Každé
číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
