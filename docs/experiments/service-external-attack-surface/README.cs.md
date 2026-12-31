<!-- of: a5846909 -->
# Co uniklo dvěma seznamům a dva skeny: sestavené příklady, spočítané znovu

*[English](README.md)*

Počítá příklady z článku
[external-attack-surface](../../../site/i18n/services/external-attack-surface.toml):

- odhad počtu všech adres z překryvu dvou seznamů, pro několik předpokládaných poměrů šancí, pro každý
  druh stroje zvlášť a pro seznamy, které předpoklady porušují;
- rozdíl dvou skenů, jednou prostý a jednou s oddělenými porty, které neodpověděly.

```sh
node docs/experiments/service-external-attack-surface/run.mjs
```

Organizace i skeny jsou vymyšlené. Nepopisují žádného klienta ani skutečnou síť. Skript přečte článek, hledá
každé číslo v anglickém i českém textu a skončí s kódem 1, když některé chybí. weapon nespouští a nic
neposílá: pravidlo pro porty je stejné, jakým se řídí `weapon compare`, jen napsané znovu.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
