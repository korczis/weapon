<!-- of: ee816af5 -->
# Dva lidé před svatbou: dluh a prázdná odpověď, spočítáno znovu

*[English](README.md)*

Počítá dva příklady textu
[premarital-review](../../../site/i18n/services/premarital-review.toml): na kolik ze společného jmění
dosáhne věřitel kvůli dluhu, který jeden z dvojice udělal před svatbou, a jak pravděpodobný je neznámý
dluh, když žádný zdroj nic neukázal.

```sh
node docs/experiments/service-premarital-review/run.mjs
```

Dvojice, dluh i podíly jsou vymyšlené a nepopisují žádného klienta. Kolik který registr opravdu ukáže,
nikdo nezveřejňuje. Skript přečte text, hledá každé číslo v anglické i české verzi a skončí s kódem 1, když
některé chybí. Nespouští weapon a žádného registru se neptá.

`numbers.json` uvádí čísla, za která v textu ručí, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uznává tam a nikde jinde. `--write` seznam obnoví, když se příklad změní.
