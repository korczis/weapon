<!-- of: 72986720 -->
# Inventář stroje: úplnost na sestaveném stroji

*[English](README.md)*

Podklad pro článek [Co stroj vetřelci už nabízí](../../../site/i18n/use-cases/inventory-host-reachability.toml).

**Co se měří.** `tree.shared.mjs` sestaví 18 souborů s 24 vstupními body, které byly vypsány ručně.
`run.mjs` spočítá, kolik jich ohlásí `weapon discover`, kolik `just --summary` a co z obou seznamů
vyvodí odhad metodou zpětného odchytu. Nic ze stromu se nespouští. Strom
obsahuje každou ztrátu, o které jsme věděli, takže poměr popisuje tento strom, ne typický stroj.

**Příkaz**, z kořene repozitáře, po `cargo build`:

```sh
node docs/experiments/host-inventory/run.mjs target/debug/weapon
```

Potřebuje Node 22 a [just](https://just.systems) v cestě. Strom vznikne v dočasné
složce a na konci se smaže.

**Zveřejněný výsledek.** weapon ohlásí 15 z 24 a nic navíc, s hloubkou šest 16. Druhý
seznam jich má 10, z toho 8 je v obou; sjednocení má 17. Odhad je 18,6 se směrodatnou chybou
1,7. Skript skončí s kódem 0, jen když vyjdou tato čísla.

V revizi a7d9c1f, než weapon začal rozpoznávat recepty s výchozí hodnotou, dal tentýž skript 13,
14, 6 v obou, 17 a odhad 21 s chybou 3,3. Článek uvádí oba běhy.

**Platforma.** macOS 26.5.1 na arm64, Node 22.20, just 1.59; méně než sekunda.
