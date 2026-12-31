<!-- of: 23cf02c2 -->
# Kdo spouští recept

*[English](README.md)*

Měření, o které se opírá článek `site/i18n/use-cases/purple-flip.toml`. Jeden recept se spustí
patnácti způsoby, každým dvacetkrát. Zaznamená se rodič procesu `just` a to, zda byl k dispozici terminál,
a na výsledek se použijí tři pravidla.

```sh
cargo build -p weapon
node docs/experiments/parent-process/callers.mjs target/debug/weapon
```

Zveřejněný výsledek: jména uvedená v `demo/detect/weapon-lotl.bt` odpovídají všem 5 podmínkám se spuštěním přes
weapon a 5 z 10 ostatních; chybějící terminál odpovídá 3 a 4; obojí dohromady 3 a 2.
Skript skončí s kódem 1, když se rodič nebo terminál liší.

Běží jen na macOS, protože `script` má jinde jiné argumenty, a potřebuje Node 22 nebo novější,
`just`, `make`, `zsh` a `bash`. Pracuje v dočasné složce a na konci ji smaže. Zveřejněno na
macOS 26.5.1 s `just` 1.59.0, 27. prosince 2026. Samotná sonda se nespouští.
