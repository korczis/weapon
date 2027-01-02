<!-- of: 141767c3 -->
# Kde weapon jedná: spouštění procesů, spojení a nekontrolovaný kód

*[English](README.md)*

Podklad pro téma [rust-architecture](../../../site/i18n/topics/rust-architecture.toml).

**Co měří.** `run.mjs` čte soubory v Rustu ze všech částí workspace a vypíše ty, jejichž vydávaný kód spouští
proces, otevírá nebo přijímá spojení nebo obsahuje blok `unsafe`. Vypíše také, která část weaponu přebírá kterou.

**Příkaz**, v pracovní kopii repozitáře:

```sh
node docs/experiments/effect-places/run.mjs
```

Potřebuje Node 22 a nic nepřekládá. `--write` po změně kódu obnoví `published.json`.

**Zveřejněný výsledek.** Proces spouští deset souborů, se spojeními pracují dva a kód `unsafe` je v jednom.

**Meze.** Skript hledá slova, kterými to dnešní kód dělá, a vynechává testy, komentáře a texty. Nový způsob,
makro nebo cizí knihovna, která něco spouští, by mu unikly. Počítá místa a neříká nic o tom, co se k nim
může dostat.
