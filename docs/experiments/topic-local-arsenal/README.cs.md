<!-- of: 5c17089b -->
# Místní arzenál: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [local-arsenal](../../../site/i18n/topics/local-arsenal.toml): kolik úvodních paketů
TCP odejde za sekundu, když program omezuje počet spojení a systém opakuje první paket každého, na které
nikdo neodpoví. Spočítá se každý paket jedné minuty a výsledek se porovná s rovnicí.

```sh
node docs/experiments/topic-local-arsenal/run.mjs
```

Podíly mlčících portů i doba, po kterou se spojení drží, jsou vymyšlené a čekání odpovídá RFC 6298; systémy
mohou mít jiné. nmap tu nikdo neměřil a skript nic neposílá. Každé číslo hledá v anglickém i českém textu
článku a skončí s kódem 1, když některé chybí.

`numbers.json` uvádí čísla, která dokládá pro tento článek, a [kontrola čísel](../../../scripts/gates/numbers.mjs)
je uzná tam a nikde jinde. `--write` seznam po změně příkladu obnoví.
