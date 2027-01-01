<!-- of: 9f5f2214 -->
# Zjišťování, které jen čte: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [read-only-discovery](../../../site/i18n/topics/read-only-discovery.toml): kolik položek
seznam v průměru ztratí, když mají složky na různých místech stejné jméno, a to pro jména stejně častá i pro
jména, z nichž je častých jen pár. Rovnice se porovnává s výčtem všech způsobů, jak pár složek pojmenovat.

```sh
node docs/experiments/topic-read-only-discovery/run.mjs
```

Obě rozdělení jmen jsou vymyšlená, nikdo neměřil, jak se složky jmenují. Skript weapon nespouští. Každé číslo
hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
