<!-- of: 28c1a76c -->
# Vlastnický kruh: sestavená společnost, spočítaná znovu

*[English](README.md)*

Počítá příklad z článku
[operation-paper-trail](../../../site/i18n/use-cases/operation-paper-trail.toml) v přesných zlomcích:
přímé podíly, řetězce, které každou firmou projdou jednou, skutečné podíly jako řešení rovnic, hlasy,
které plynou z většiny, a stavy tvrzení o společnosti.

```sh
node docs/experiments/ownership-ring/run.mjs
```

Společnost je vymyšlená, její firmy a lidé jsou písmena. Skript přečte článek, hledá každé
číslo v anglickém i českém textu a skončí s kódem 1, když některé chybí. weapon nespouští.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
