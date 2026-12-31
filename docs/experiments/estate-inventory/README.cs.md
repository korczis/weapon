<!-- of: 47b37765 -->
# Soupis pozůstalosti: sestavená pozůstalost, spočítaná znovu

*[English](README.md)*

Počítá příklad z článku
[operation-last-ledger](../../../site/i18n/use-cases/operation-last-ledger.toml): co dědicové vidí
po každém kroku, pokrytí majetku a dluhů a co mohou věřitelé žádat po jednom dědici s výhradou
soupisu a bez ní.

```sh
node docs/experiments/estate-inventory/run.mjs
```

Pozůstalost je vymyšlená. Skript přečte článek, hledá každé číslo v anglickém i českém
textu a skončí s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
