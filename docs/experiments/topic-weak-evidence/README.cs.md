<!-- of: 31036fc6 -->
# Jakou cenu má spojení rádia a sítě: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [weak-evidence](../../../site/i18n/topics/weak-evidence.toml):

- jak často se v okně náhodou ozve cizí zařízení téhož výrobce;
- podíl správných spojení v okolí, kde je takových zařízení málo a kde hodně;
- skóre jedné dvojice, když se na ni zeptáte s různými okny.

```sh
node docs/experiments/topic-weak-evidence/run.mjs
```

Budova i šance jsou vymyšlené. Cizí zařízení se ozývají v náhodných chvílích a pevná posloupnost losů se
porovnává s rovnicí. Skript weapon nespouští.
Své pravidlo ověřuje na případech `correlate` v souboru [lab-vectors.json](../../../tests/lab-vectors.json), na které
odpovídají i testy v Rustu.

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
