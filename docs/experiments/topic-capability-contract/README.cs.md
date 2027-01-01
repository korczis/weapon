<!-- of: 7754ad54 -->
# Jeden kontrakt: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [capability-contract](../../../site/i18n/topics/capability-contract.toml): v kolika
kombinacích faktů volání začne, kolik jich začne navíc, když se jedna ze sedmi kontrol vynechá, co pokazí
nové rozhraní, které zapomene na obě své, a na kolika místech kontroly stojí.

```sh
node docs/experiments/topic-capability-contract/run.mjs
```

Skript pravidla weaponu napodobuje a sám ho nespouští. Počítá kombinace, neříká, jak často která nastane.
Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
