<!-- of: 6fe4714d -->
# Prázdné hledání na vývojářském stroji: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad z článku
[authorized-compromise-assessment](../../../site/i18n/applications/authorized-compromise-assessment.toml):

- pravděpodobnost, že pět zdrojů ukáže průnik, podle jeho stáří, i s mezemi pro jakoukoli závislost mezi nimi;
- co zbývá z pravděpodobnosti kompromitace, když se nic nenašlo, a po jedné neověřené stopě;
- pravděpodobnost, že se mezi dvanácti stroji najde jeden ze dvou kompromitovaných.

```sh
node docs/experiments/application-authorized-compromise-assessment/run.mjs
```

Stroj, okna i všechny šance jsou vymyšlené. Nepopisují žádného klienta, incident ani vlastnost nějakého nástroje.
Skript nespouští weapon ani skener. Přečte článek, hledá každé číslo v anglickém i českém textu a skončí s kódem 1,
když některé chybí.

Co zjednodušuje: průnik má jedno stáří, čistý stroj nedá žádný potvrzený nález a šance zdroje se uvnitř jeho okna
nemění.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
