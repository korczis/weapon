<!-- of: e9be40f8 -->
# Důkazy pro compliance: sestavený spis, spočítaný znovu

*[English](README.md)*

Počítá příklad z článku
[compliance-evidence](../../../site/i18n/services/compliance-evidence.toml): výrok o každém z deseti
požadavků před druhým průchodem a po něm, co nechávají otevřené ty nerozhodnuté, jak dlouhé období kolem
lhůty zůstane nerozhodnuté při čtyřech rozvrzích pořizování záznamů a které úpravy zřetězeného
soupisu se poznají.

```sh
node docs/experiments/service-compliance-evidence/run.mjs
```

Dohoda, firmy i zjištění jsou vymyšlené. Skript přečte článek, hledá každý výsledek v anglickém
i českém textu a skončí s kódem 1, když některý chybí. Položky řetězí funkcí SHA-256 pomocí čísla
a otisku předchozí položky, stejně jako weapon svůj log. weapon nespouští a žádnou stránku nezachytává.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
