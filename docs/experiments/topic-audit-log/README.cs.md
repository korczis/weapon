<!-- of: 4292a16d -->
# Devět změn jednoho logu: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [audit-log](../../../site/i18n/topics/audit-log.toml):

- vznikne log o dvaceti řádcích, každý se svým číslem a otiskem SHA-256 řádku před sebou;
- změní se devíti způsoby, od jednoho upraveného řádku po log zapsaný celý znovu;
- na každou změnu se podívají tři čtenáři: jeden má jen řetěz, druhý otisk posledního řádku, třetí to, co podepsal svědek.

```sh
node docs/experiments/topic-audit-log/run.mjs
```

Log je vymyšlený. Pravidla odpovídají souboru [chain.rs](../../../crates/weapon-core/src/chain.rs), jsou tu zapsaná
podruhé a skript weapon nespouští. Co najde sám weapon, měří
[invocation-log](../invocation-log/README.cs.md).

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
