<!-- of: fe5d3e4f -->
# Kdy dva záznamy mluví o jedné osobě: sestavené záznamy, zvážené znovu

*[English](README.md)*

Počítá příklad z článku
[applications/osint-due-diligence](../../../site/i18n/applications/osint-due-diligence.toml):

- váhu každého údaje, ve kterém se dva záznamy shodují, a na kolik dalších lidí sedí jméno a datum narození;
- tři záznamy čtené třemi způsoby: každá stránka se počítá, každý údaj jednou a bez opisů;
- co by ještě mohl změnit zdroj, který neodpověděl;
- otce a syna, které pravidlo pokládá za jednu osobu.

```sh
node docs/experiments/application-osint-due-diligence/run.mjs
```

Záznamy jsou vymyšlené a podíly lidí se stejným jménem, obcí nebo adresou jsme zvolili, ne změřili. Skript
přečte článek, hledá každé číslo v anglickém i českém textu a skončí s kódem 1, když některé chybí. weapon
nespouští, ten lidi nepáruje, a nic neodesílá.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
