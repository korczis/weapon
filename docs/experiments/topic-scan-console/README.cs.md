<!-- of: 2975f00f -->
# Tiše ztracený nález: sestavený příklad, spočítaný znovu

*[English](README.md)*

Počítá příklad tématu [scan-console](../../../site/i18n/topics/scan-console.toml):

- že čtenář přerušený na kterékoli stránce slyší každou událost jednou, nebo ji má započítanou mezi zapomenuté;
- v kolika průbězích se ztratí nález, když někdo skener spustí znovu, a kolik z nich weapon neohlásí;
- kolik toho skener zapomněl, když se čtenář po nějaké době vrátí.

```sh
node docs/experiments/topic-scan-console/run.mjs
```

Zkoušejí se všechny průběhy do určité délky. Skript weapon nespouští. Drží se funkcí `page` a `end` v
[jobs.rs](../../../crates/weapon-core/src/jobs.rs).

Každé číslo hledá v anglickém i českém textu článku a skončí s kódem 1, když některé chybí.
`numbers.json` uvádí čísla, která dokládá pro tento článek. `--write` seznam po změně příkladu obnoví.
