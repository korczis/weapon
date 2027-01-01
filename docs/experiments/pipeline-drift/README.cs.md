<!-- of: 9c6e3e97 -->
# Posun pipeline: pět změn proti čtyřem signálům

*[English](README.md)*

Měří, které signály se liší, když se za nezměněnou
[pipeline](../../../demo/pipelines/pivot-map.rhai) něco změní, a zda se zastaví [pipeline, která čte návratové
kódy](strict.rhai). Používá ho článek
[repeatable-recon-pipeline](../../../site/i18n/use-cases/repeatable-recon-pipeline.toml).

```sh
node docs/experiments/pipeline-drift/run.mjs target/debug/weapon
```

| Posun | Hlášení | Log | Katalog | Hash souboru | Přísná pipeline |
|---|---|---|---|---|---|
| Upravené tělo receptu | ne | ne | ne | ano | doběhla |
| Recept skončí chybou s kódem 3 | ne | ne | ne | ano | zastavila se |
| Přejmenovaný recept | ano | ano | ano | ano | zastavila se |
| Dřív nalezený skript téhož jména | ne | ne | ano | ano | doběhla |
| Přidaný nesouvisející skript | ne | ne | ano | ano | doběhla |
| Zaznamenáno | 1 z 5 | 1 z 5 | 3 z 5 | 5 z 5 | 2 z 5 |

Sloupec logu porovnává řádky, které říkají, o co se žádalo, stejně jako článek. Od 30. prosince 2026 říká druhý
řádek, jak každé volání skončilo. S ním log pozná i recept, který skončí chybou, tedy 2 z 5.

Skript přijme ladicí i ostré sestavení (`cargo build -p weapon`) a potřebuje Node 22, bash a
[just](https://just.systems). Pracuje v dočasné složce, na konci ji smaže a skončí
s kódem 1, když se výsledek liší od článku. Recepty laboratoře jen vypisují text.

Měřeno na macOS, arm64, s Node 22.20.0 a just 1.59.0. Jiné platformy vyzkoušené nejsou.
