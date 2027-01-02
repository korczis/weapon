<!-- of: 2fbbb799 -->
# Kterých nasazených chyb si všimnou tři soudci

*[English](README.md)*

Podklad k tématu [proofs-and-measurements](../../../site/i18n/topics/proofs-and-measurements.toml).

Každá chyba mění jedno místo v kopii souboru [guard.rs](../../../crates/weapon-core/src/guard.rs) a `rustc` kopii přeloží
se třemi soudci:

- `statements`: co tvrdí věty `firings_bounded` a `chain_bounded`, položené jako otázka kódu pro každou pojistku se
  třemi čísly do 2 a každou historii pěti událostí;
- `cases`: případy `guard`, `depth`, `firings` a `chain` ze souboru [proof-cases.json](../../../tests/proof-cases.json), na
  které odpověděl model v Leanu;
- `units`: jednotkové testy, které stojí v souboru.

```sh
node docs/experiments/topic-proofs-and-measurements/run.mjs
```

Potřebuje `rustc`, sestavený weapon ne, a z checkoutu jen čte. Zveřejněný výsledek je v `published.json`. Skript s ním
měření porovná a skončí s kódem 1, když se něco liší; `--write` ho obnoví. Zastaví se, když původní pojistka neprojde
u všech tří soudců a když text, který chyba mění, není v souboru právě jednou.

Omezení: chyby jsou vybrané ručně, v jediném souboru a lidmi, kteří jeho testy znají. Tvrzení se kladou jen pro malá
čísla, což důkaz není. V kopii chybí kód, který zapisuje verdikt jako JSON.
