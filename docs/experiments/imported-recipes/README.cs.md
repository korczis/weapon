<!-- of: 3b438d1f -->
# Importované recepty: co uvede just a weapon ne

*[English](README.md)*

Doklad k tématu [read-only-discovery](../../../site/i18n/topics/read-only-discovery.toml).

**Co měří.** `justfile` s jedním receptem přebírá druhý soubor s dalším. `just --summary` uvede oba recepty,
weapon jen ten, který je v `justfile`. Skript pak změní tělo importovaného receptu a porovná otisk definice
toho uvedeného, a ten se změní. weapon tedy importované neuvádí, ale změny v importu si všimne.

```sh
node docs/experiments/imported-recipes/run.mjs target/debug/weapon
```

Potřebuje Node 22 a [just](https://just.systems) v cestě. Strom vznikne v dočasné složce a smaže se a žádný
recept se nespustí. Skript skončí s kódem 1, když je výsledek jiný, než uvádí `published.json`.

Měřeno na macOS, arm64, s Node 22.20.0 a just 1.59.0.
