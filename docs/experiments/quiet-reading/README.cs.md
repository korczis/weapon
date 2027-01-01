<!-- of: 273c1a32 -->
# Tiché čtení: stopa zjišťování a podstrčená knihovna

*[English](README.md)*

Podklad pro článek [Přečíst živý stroj, než se ho někdo dotkne](../../../site/i18n/use-cases/quiet-preassessment.toml).

**Co se měří.** Na stromu z [host-inventory](../host-inventory/README.cs.md) porovná `run.mjs`
obsah, velikost a tři časy každé položky před spuštěním `weapon discover` a `weapon serve` a po něm.
Pak vloží do `.weapon/plugins` v tom stromu knihovnu, spustí `discover` znovu a podívá se, zda
se knihovna spustila, také když konfigurace uvádí tuto složku nebo složku mimo strom. `planted.c` je neškodný: jeho inicializace zapíše jeden soubor jako značku a knihovna
ohlásí špatnou verzi rozhraní.

**Příkaz**, z kořene repozitáře, po `cargo build`:

```sh
node docs/experiments/quiet-reading/run.mjs target/debug/weapon
```

Potřebuje Node 22, `lsof` a **překladač C** dostupný jako `cc`, který sestaví `planted.c`. Server
chvíli naslouchá na adrese loopback. Všechno je v dočasné složce, která se na konci smaže.

**Zveřejněný výsledek.** `discover` a `serve` nezmění žádný obsah, velikost, čas úpravy ani čas
změny a změní 12 časů přístupu u 38 položek. `serve` otevře jeden socket a `exec` odmítne. Skript
předá serveru jeho lokální token; bez něj `serve` zapíše vedle auditního logu soubor `local-token`.
Podstrčená
knihovna se nespustí a konfigurace, která uvádí její složku, se odmítne. Zkopírovaná do složky
mimo strom, kterou konfigurace uvádí, se vypíše jako knihovna bez popisu a také se
nespustí: knihovnu otevře jen volání v režimu elevated. V revizi
a7d9c1f se podstrčená knihovna spouštěla ve výchozím nastavení.
`discover` funguje v sandboxu bez sítě, zápisu do souborů a nových procesů; `serve` se bez sítě
nespustí. Skript skončí s kódem 0, jen když vyjdou tato čísla.

**Platforma.** macOS 26.5.1 na arm64 s APFS, Node 22.20, Apple clang 21; méně než sekunda. Časy
přístupu závisejí na souborovém systému a volbách jeho připojení, takže jiný systém může dát jiný počet a
skript pak řekne, že se výsledek liší. Krok v sandboxu potřebuje `sandbox-exec` z macOS a
jinde se přeskočí.
