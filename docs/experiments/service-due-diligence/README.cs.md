<!-- of: 58509f55 -->
# Due diligence: sestavená firma, spočítaná znovu

*[English](README.md)*

Počítá příklad z článku [services/due-diligence](../../../site/i18n/services/due-diligence.toml)
v přesných zlomcích: které údaje o vlastnictví projdou zkouškou původu a stáří, v jakých mezích pak
leží podíl jednoho člověka, co by rozhodla jedna další listina, při jaké hranici stáří se závěr obrátí,
a prodej, který pravidla nevidí.

```sh
node docs/experiments/service-due-diligence/run.mjs
```

Firma je vymyšlená, její společnosti a lidé jsou písmena. Skript přečte článek, hledá každé
číslo v anglickém i českém textu a skončí s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
