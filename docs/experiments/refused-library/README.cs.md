<!-- of: d4ce1220 -->
# Odmítnutá knihovna: kdy se spustí kód pluginu

*[English](README.md)*

Podklad pro téma [native-plugins](../../../site/i18n/topics/native-plugins.toml).

**Co měří.** `run.mjs` přeloží `library.c`, neškodný plugin, který při otevření systémem zanechá jeden soubor,
a uloží ho do složky, kterou uvádí konfigurace. Pak zjišťuje, při kterých příkazech se spustila knihovna a při
kterých program, který jmenuje její popis: při výpisu seznamu, při volání bez režimu `elevated`, při volání
v něm, při volání knihovny, vedle níž leží jiný popis, a při volání knihovny s jinou verzí rozhraní.

**Příkaz**, z kořene repozitáře po `cargo build`:

```sh
node docs/experiments/refused-library/run.mjs target/debug/weapon
```

Potřebuje Node 22 a **překladač C** dostupný jako `cc`. Všechno je v dočasné složce, která se smaže.

**Zveřejněný výsledek.** Seznam ani volání bez režimu `elevated` nic neotevřou. Každé volání v tomto režimu
knihovnu spustí. Když nesedí popis nebo verze, weapon volání odmítne a uvedený program nespustí, knihovna ale
i tak běžela. Skript skončí s kódem 0, jen když vyjde tohle.

**Platforma.** macOS 26.5 na arm64, Node 22.20, Apple clang 21.
