<!-- of: c491964a -->
# Socket pro skripty: kdo projde a k čemu

*[English](README.md)*

Podklad pro téma [rhai-editor](../../../site/i18n/topics/rhai-editor.toml).

**Co měří.** `run.mjs` spustí `weapon serve` na adrese smyčky a otevírá jeho socket `/live` skutečnými
handshaky, které se liší hlavičkami `Origin` a `Host`: stránka serveru, cizí stránka, cizí jméno, které vede
na tento stroj, povolená stránka, jiná stránka téhož hostitele a klient, který žádnou stránku neuvede. Přes
socket posledního druhu pak skript zkontroluje a spustí, bez místního tokenu i s ním.

**Příkaz**, z kořene repozitáře po `cargo build`:

```sh
node docs/experiments/socket-origins/run.mjs target/debug/weapon
```

Potřebuje Node 22. Všechno je v dočasné složce, která se smaže, a nic neopouští stroj.

**Zveřejněný výsledek.** Cizí stránka a cizí jméno dostanou 403, ostatní 101, což socket otevře. Kontrola
skriptu token nepotřebuje, spuštění ano. Skript skončí s kódem 0, jen když vyjde tohle.

**Meze.** Žádný prohlížeč se neúčastní: hlavičky zapisuje skript tak, jak to podle normy WebSocket dělá prohlížeč.
