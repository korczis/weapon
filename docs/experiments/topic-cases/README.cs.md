<!-- of: ed2f1ea7 -->
# Případy: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [cases](../../../site/i18n/topics/cases.toml) v pěti částech:

- kolik kombinací výsledků tří zdrojů je úplných a ve kterých se smí říct „záznam není“;
- podíl mylných vět „záznam není“, když se zdroj, který mlčí, počítá jako prázdný, podle počtu zdrojů
  a pravděpodobnosti mlčení; rovnice se porovnává se součtem přes všechny stavy;
- jeden případ ve dvou zprávách, jehož stavy se odvozují z řádků podle pravidel revize;
- journal toho případu po pěti změnách, čtený s otiskem poznamenaným ve zprávě i bez něj;
- jak dobře společné jméno odliší jednoho člověka od ostatních v rejstříku.

```sh
node docs/experiments/topic-cases/run.mjs
```

Firmy, lidé i pravděpodobnosti jsou vymyšlené a nepopisují žádného klienta ani skutečný rejstřík. Skript
pravidla weaponu napodobuje a sám ho nespouští. Své pravidlo pro otisk porovnává s journalem, který zapsal
weapon a který jeho testy uchovávají ve
[form-1](../../../crates/weapon-cases/tests/form-1/journal.jsonl). Každé číslo hledá v anglickém i českém
textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
