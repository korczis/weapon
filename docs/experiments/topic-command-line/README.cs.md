<!-- of: 196903ce -->
# Příkazová řádka: co vyhraje a co se vrátí volajícímu

*[English](README.md)*

Podklad k tématu [command-line](../../../site/i18n/topics/command-line.toml).

Spouští sestavený weapon v prázdné vlastní složce, bez proměnných `WEAPON_` toho, kdo ho pouští, a měří dvě věci:

- kterým zdrojem se nastavení řídí, když se konfigurační soubor, proměnná a volba rozcházejí: u složky ve všech
  sedmi kombinacích, u přepínačů `elevated` a `exec` se třemi hodnotami v souboru a třemi v prostředí;
- co dostane volající při každém druhu konce: návratový kód a zda na standardním a chybovém výstupu nebylo nic,
  jedna hodnota JSON, nebo jiný text. Ve dvou případech zavře čtenář rouru dřív, než odpověď přijde.

```sh
node docs/experiments/topic-command-line/run.mjs target/debug/weapon
```

Zveřejněný výsledek je v `published.json`. Skript s ním měření porovná a skončí s kódem 1, když se něco liší;
`--write` za programem ho obnoví. Před opravou, která k tomuto experimentu patří, končily oba případy bez čtenáře
s kódem 101 a zprávou o panice.

Omezení: jedna cesta a dva přepínače zastupují všechna nastavení. Na příkazy `audit` a `drift`, které mají vlastní
návratové kódy, se skript neptá. Recept, který weapon odmítne, obsahuje `git push` a nikdy se nespustí.
