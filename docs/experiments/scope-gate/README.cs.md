<!-- of: add16810 -->
# Kontrola rozsahu: úplné porovnání a podstrčené chyby

*[English](README.md)*

Podklad pro článek [Jak třetí straně doložit, že sken zůstal v rozsahu](../../../site/i18n/use-cases/prove-scope-containment.toml).

**Co se měří.** `exhaustive.rs` porovnává kontrolu v `egress.rs` a `engagement.rs` s rozhodnutím
nad prostými množinami adres, pro každý malý případ nad pěti adresami. `run.mjs` pak po jedné podstrčí
25 jednotlivých chyb a zaznamená, zda každou odhalí jednotkové testy a zda porovnání.
Všechno se děje v dočasných kopiích, které se na konci smažou. Z pracovní kopie se jen čte.

**Příkaz**, z kořene repozitáře:

```sh
node docs/experiments/scope-gate/run.mjs
```

Sestavený weapon nepotřebuje, oba zdrojové soubory si přeloží sám. Potřebuje Node 22, toolchain
Rustu z `rust-toolchain.toml` a crates `serde`, `chrono` a `toml` v místní
cache cargo (dostane je tam `cargo fetch` v tomto repozitáři). Síť nepoužívá.

**Zveřejněný výsledek.** 54 000 žádostí, 24 208 zamítnutých, 29 792 povolených, 6 703 200 porovnaných plánů,
187 904 přijatých, žádný rozpor. Z 25 chyb jich jednotkové testy odhalí 22 a porovnání 12; jedna
neškodná chyba projde oběma. Skript skončí s kódem 0, jen když vyjdou tato čísla. Když nový jednotkový test zaplní jednu ze dvou mezer jednotkových testů, počty se změní a článek se jim musí přizpůsobit.

**Platforma.** macOS 26.5.1 na arm64, Rust 1.90.0, Node 22.20; 54 sekund. Výsledek na platformě
nezávisí.
