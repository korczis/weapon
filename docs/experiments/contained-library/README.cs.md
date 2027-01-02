<!-- of: f7b0182b -->
# Uzavřená knihovna: co modul bez importů pořád může

*[English](README.md)*

Podklad pro téma [libraries](../../../site/i18n/topics/libraries.toml).

**Co měří.** `run.mjs` zapíše šest malých modulů WebAssembly, každý uvede ve vlastní konfiguraci a přes
`weapon library` se ho zeptá na součet dvou čísel. Jeden je poctivý. Jeden žádá o funkci hostitele. Jeden leží
pod otiskem jiného. Jeden nikdy neskončí. Jeden chce víc paměti, než smí mít. Poslední odpoví špatným součtem.

**Příkaz**, z kořene repozitáře po `cargo build`:

```sh
node docs/experiments/contained-library/run.mjs target/debug/weapon
```

Potřebuje Node 22 a žádný překladač, protože moduly skript zapisuje bajt po bajtu. Všechno je v dočasné
složce, která se smaže.

**Zveřejněný výsledek.** Poctivý modul odpoví svým součtem. Další čtyři weapon odmítne, každý s vlastním
důvodem. Špatný součet předá stejně jako správný. Skript skončí s kódem 0, jen když vyjde tohle.

**Meze.** Moduly používají první z obou způsobů dotazování. Žádný z nich neútočí na interpret.
